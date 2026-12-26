use crate::core::CurrencyRates;

use super::format::{format_fixed, format_number, NumberFormat};

pub const DIM_COUNT: usize = 7;
pub const TIME: usize = 2;
pub const ANGLE: usize = 5;
pub const CURRENCY: usize = 6;

pub type Dims = [i8; DIM_COUNT];

pub const fn dims(
    length: i8,
    mass: i8,
    time: i8,
    temperature: i8,
    data: i8,
    angle: i8,
    currency: i8,
) -> Dims {
    [length, mass, time, temperature, data, angle, currency]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemperatureScale {
    Celsius,
    Fahrenheit,
    Kelvin,
    Rankine,
}

impl TemperatureScale {
    pub fn symbol(self) -> &'static str {
        match self {
            TemperatureScale::Celsius => "°C",
            TemperatureScale::Fahrenheit => "°F",
            TemperatureScale::Kelvin => "K",
            TemperatureScale::Rankine => "°R",
        }
    }

    pub fn to_celsius(self, value: f64) -> f64 {
        match self {
            TemperatureScale::Celsius => value,
            TemperatureScale::Fahrenheit => (value - 32.0) * 5.0 / 9.0,
            TemperatureScale::Kelvin => value - 273.15,
            TemperatureScale::Rankine => (value - 491.67) * 5.0 / 9.0,
        }
    }

    pub fn from_celsius(self, value: f64) -> f64 {
        match self {
            TemperatureScale::Celsius => value,
            TemperatureScale::Fahrenheit => value * 9.0 / 5.0 + 32.0,
            TemperatureScale::Kelvin => value + 273.15,
            TemperatureScale::Rankine => (value + 273.15) * 9.0 / 5.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub dims: Dims,
    pub factor: f64,
    pub currency: Option<String>,
    pub symbol: String,
    pub temperature: Option<TemperatureScale>,
}

impl Unit {
    pub fn scalar() -> Self {
        Self {
            dims: dims(0, 0, 0, 0, 0, 0, 0),
            factor: 1.0,
            currency: None,
            symbol: String::new(),
            temperature: None,
        }
    }

    pub fn is_dimensionless(&self) -> bool {
        self.dims.iter().all(|exponent| *exponent == 0)
    }

    pub fn is_pure_currency(&self) -> bool {
        self.dims[CURRENCY] == 1
            && self
                .dims
                .iter()
                .enumerate()
                .all(|(index, exponent)| index == CURRENCY || *exponent == 0)
    }

    pub fn currency_code(&self) -> Option<&str> {
        self.currency.as_deref()
    }

    pub fn per_suffix(&self) -> Option<String> {
        self.symbol
            .split_once('/')
            .map(|(_, suffix)| format!("/{}", humanize_time_suffix(suffix)))
    }
}

struct UnitDef {
    aliases: &'static [&'static str],
    dims: Dims,
    factor: f64,
    symbol: &'static str,
}

const fn length(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(1, 0, 0, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn mass(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(0, 1, 0, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn volume(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(3, 0, 0, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn time(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(0, 0, 1, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn data(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(0, 0, 0, 0, 1, 0, 0),
        factor,
        symbol,
    }
}

const fn area(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(2, 0, 0, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn speed(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(1, 0, -1, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn energy(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(2, 1, -2, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn pressure(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(-1, 1, -2, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn power(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(2, 1, -3, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn angle(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(0, 0, 0, 0, 0, 1, 0),
        factor,
        symbol,
    }
}

const fn frequency(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(0, 0, -1, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

const fn flow(factor: f64, symbol: &'static str, aliases: &'static [&'static str]) -> UnitDef {
    UnitDef {
        aliases,
        dims: dims(3, 0, -1, 0, 0, 0, 0),
        factor,
        symbol,
    }
}

static UNIT_DEFS: &[UnitDef] = &[
    length(1e-9, "nm", &["nm", "nanometer", "nanometers", "nanometre", "nanometres"]),
    length(1e-6, "µm", &["µm", "um", "micron", "microns", "micrometer", "micrometers", "micrometre", "micrometres"]),
    length(0.001, "mm", &["mm", "millimeter", "millimeters", "millimetre", "millimetres"]),
    length(0.01, "cm", &["cm", "centimeter", "centimeters", "centimetre", "centimetres"]),
    length(0.1, "dm", &["dm", "decimeter", "decimeters", "decimetre", "decimetres"]),
    length(1.0, "m", &["m", "meter", "meters", "metre", "metres"]),
    length(10.0, "dam", &["dam", "decameter", "decameters"]),
    length(100.0, "hm", &["hm", "hectometer", "hectometers"]),
    length(1000.0, "km", &["km", "kilometer", "kilometers", "kilometre", "kilometres"]),
    length(0.0254, "in", &["in", "inch", "inches", "\"", "″"]),
    length(0.3048, "ft", &["ft", "foot", "feet", "'", "′"]),
    length(0.9144, "yd", &["yd", "yard", "yards"]),
    length(1609.344, "mi", &["mi", "mile", "miles"]),
    length(1852.0, "nmi", &["nmi", "nautical mile", "nautical miles"]),
    length(201.168, "fur", &["furlong", "furlongs"]),
    length(20.1168, "chain", &["chain", "chains"]),
    length(5.0292, "rod", &["rod", "rods"]),
    length(1e-10, "Å", &["angstrom", "angstroms", "å"]),
    length(149_597_870_700.0, "AU", &["au", "astronomical unit", "astronomical units"]),
    length(9.4607e15, "ly", &["ly", "light year", "light years", "lightyear", "lightyears"]),
    length(3.0857e16, "pc", &["pc", "parsec", "parsecs"]),
    mass(1e-9, "µg", &["µg", "ug", "microgram", "micrograms"]),
    mass(1e-6, "mg", &["mg", "milligram", "milligrams"]),
    mass(0.001, "g", &["g", "gram", "grams"]),
    mass(1.0, "kg", &["kg", "kilogram", "kilograms", "kilo", "kilos"]),
    mass(1000.0, "t", &["t", "tonne", "tonnes", "metric ton", "metric tons"]),
    mass(0.028349523125, "oz", &["oz", "ounce", "ounces"]),
    mass(0.45359237, "lb", &["lb", "lbs", "pound", "pounds"]),
    mass(6.35029318, "st", &["st", "stone", "stones"]),
    mass(907.18474, "ton", &["ton", "tons", "short ton", "short tons"]),
    mass(1016.0469088, "long ton", &["long ton", "long tons"]),
    mass(0.0002, "ct", &["carat", "carats"]),
    mass(0.00006479891, "gr", &["grain", "grains"]),
    volume(0.001, "ml", &["ml", "milliliter", "milliliters", "millilitre", "millilitres"]),
    volume(0.01, "cl", &["cl", "centiliter", "centiliters", "centilitre", "centilitres"]),
    volume(0.1, "dl", &["dl", "deciliter", "deciliters", "decilitre", "decilitres"]),
    volume(1.0, "L", &["l", "liter", "liters", "litre", "litres"]),
    volume(1000.0, "m³", &["m3", "cubic meter", "cubic meters", "cubic metre", "cubic metres"]),
    volume(0.001, "cm³", &["cm3", "cc", "cubic centimeter", "cubic centimeters", "cubic centimetre", "cubic centimetres"]),
    volume(1e-6, "mm³", &["mm3", "cubic millimeter", "cubic millimeters"]),
    volume(28.316846592, "ft³", &["ft3", "cubic foot", "cubic feet"]),
    volume(0.016387064, "in³", &["in3", "cubic inch", "cubic inches"]),
    volume(764.554857984, "yd³", &["yd3", "cubic yard", "cubic yards"]),
    volume(0.00492892159375, "tsp", &["tsp", "teaspoon", "teaspoons"]),
    volume(0.01478676478125, "tbsp", &["tbsp", "tablespoon", "tablespoons"]),
    volume(0.0295735295625, "fl oz", &["fl oz", "floz", "fluid ounce", "fluid ounces"]),
    volume(0.2365882365, "cup", &["cup", "cups"]),
    volume(0.24, "US legal cup", &["us legal cup", "us legal cups"]),
    volume(0.25, "metric cup", &["metric cup", "metric cups"]),
    volume(0.473176473, "pt", &["pt", "pint", "pints"]),
    volume(0.946352946, "qt", &["qt", "quart", "quarts"]),
    volume(3.785411784, "gal", &["gal", "gallon", "gallons", "us gallon", "us gallons"]),
    volume(4.54609, "imp gal", &["imperial gallon", "imperial gallons", "uk gallon", "uk gallons"]),
    volume(0.56826125, "imp pt", &["imperial pint", "imperial pints", "uk pint", "uk pints"]),
    volume(158.987294928, "bbl", &["barrel", "barrels", "bbl"]),
    time(1e-9, "ns", &["ns", "nanosecond", "nanoseconds"]),
    time(1e-6, "µs", &["µs", "us", "microsecond", "microseconds"]),
    time(0.001, "ms", &["ms", "millisecond", "milliseconds"]),
    time(1.0, "s", &["s", "sec", "secs", "second", "seconds"]),
    time(60.0, "min", &["min", "mins", "minute", "minutes"]),
    time(3600.0, "h", &["h", "hr", "hrs", "hour", "hours"]),
    time(86_400.0, "d", &["d", "day", "days"]),
    time(604_800.0, "wk", &["wk", "wks", "week", "weeks"]),
    time(1_209_600.0, "fortnight", &["fortnight", "fortnights"]),
    time(2_629_800.0, "mo", &["mo", "month", "months"]),
    time(31_557_600.0, "yr", &["yr", "yrs", "year", "years"]),
    time(315_576_000.0, "decade", &["decade", "decades"]),
    time(3_155_760_000.0, "century", &["century", "centuries"]),
    data(0.125, "bit", &["bit", "bits", "b"]),
    data(0.5, "nibble", &["nibble", "nibbles"]),
    data(1.0, "B", &["byte", "bytes"]),
    data(1000.0, "KB", &["kb", "kilobyte", "kilobytes"]),
    data(1e6, "MB", &["mb", "megabyte", "megabytes"]),
    data(1e9, "GB", &["gb", "gigabyte", "gigabytes"]),
    data(1e12, "TB", &["tb", "terabyte", "terabytes"]),
    data(1e15, "PB", &["pb", "petabyte", "petabytes"]),
    data(1024.0, "KiB", &["kib", "kibibyte", "kibibytes"]),
    data(1_048_576.0, "MiB", &["mib", "mebibyte", "mebibytes"]),
    data(1_073_741_824.0, "GiB", &["gib", "gibibyte", "gibibytes"]),
    data(1_099_511_627_776.0, "TiB", &["tib", "tebibyte", "tebibytes"]),
    data(1_125_899_906_842_624.0, "PiB", &["pib", "pebibyte", "pebibytes"]),
    area(1.0, "m²", &["m2", "sqm", "square meter", "square meters", "square metre", "square metres"]),
    area(1e6, "km²", &["km2", "sqkm", "square kilometer", "square kilometers", "square kilometre", "square kilometres"]),
    area(1e-4, "cm²", &["cm2", "square centimeter", "square centimeters", "square centimetre", "square centimetres"]),
    area(1e-6, "mm²", &["mm2", "square millimeter", "square millimeters"]),
    area(0.09290304, "ft²", &["ft2", "sqft", "square foot", "square feet"]),
    area(0.00064516, "in²", &["in2", "sqin", "square inch", "square inches"]),
    area(0.83612736, "yd²", &["yd2", "sqyd", "square yard", "square yards"]),
    area(2_589_988.110336, "mi²", &["mi2", "sqmi", "square mile", "square miles"]),
    area(10_000.0, "ha", &["ha", "hectare", "hectares"]),
    area(4046.8564224, "acre", &["acre", "acres"]),
    area(100.0, "a", &["are", "ares"]),
    speed(1.0, "m/s", &["m/s", "mps", "meters per second", "metres per second"]),
    speed(0.2777777777777778, "km/h", &["km/h", "kph", "kmh", "kilometers per hour", "kilometres per hour"]),
    speed(0.44704, "mph", &["mph", "mi/h", "miles per hour"]),
    speed(0.3048, "ft/s", &["ft/s", "fps", "feet per second"]),
    speed(0.5144444444444445, "kn", &["kn", "kt", "knot", "knots"]),
    energy(1.0, "J", &["j", "joule", "joules"]),
    energy(1000.0, "kJ", &["kj", "kilojoule", "kilojoules"]),
    energy(1e6, "MJ", &["mj", "megajoule", "megajoules"]),
    energy(1e9, "GJ", &["gj", "gigajoule", "gigajoules"]),
    energy(4.184, "cal", &["cal", "calorie", "calories"]),
    energy(4184.0, "kcal", &["kcal", "kilocalorie", "kilocalories"]),
    energy(3600.0, "Wh", &["wh", "watt hour", "watt hours"]),
    energy(3.6e6, "kWh", &["kwh", "kilowatt hour", "kilowatt hours"]),
    energy(3.6e9, "MWh", &["mwh", "megawatt hour", "megawatt hours"]),
    energy(1055.05585262, "BTU", &["btu", "btus"]),
    energy(1.602176634e-19, "eV", &["ev", "electronvolt", "electronvolts"]),
    energy(1e-7, "erg", &["erg", "ergs"]),
    energy(1.3558179483314, "ft·lb", &["ft-lb", "ftlb", "foot-pound", "foot-pounds"]),
    pressure(1.0, "Pa", &["pa", "pascal", "pascals"]),
    pressure(100.0, "hPa", &["hpa", "hectopascal", "hectopascals"]),
    pressure(1000.0, "kPa", &["kpa", "kilopascal", "kilopascals"]),
    pressure(1e6, "MPa", &["mpa", "megapascal", "megapascals"]),
    pressure(100_000.0, "bar", &["bar", "bars"]),
    pressure(100.0, "mbar", &["mbar", "millibar", "millibars"]),
    pressure(101_325.0, "atm", &["atm", "atmosphere", "atmospheres"]),
    pressure(6894.757293168, "psi", &["psi"]),
    pressure(133.322368421, "mmHg", &["mmhg", "torr"]),
    pressure(3386.389, "inHg", &["inhg"]),
    power(1.0, "W", &["w", "watt", "watts"]),
    power(1000.0, "kW", &["kw", "kilowatt", "kilowatts"]),
    power(1e6, "MW", &["mw", "megawatt", "megawatts"]),
    power(1e9, "GW", &["gw", "gigawatt", "gigawatts"]),
    power(745.699871582, "hp", &["hp", "horsepower"]),
    power(735.49875, "PS", &["ps", "metric horsepower"]),
    power(0.29307107017, "BTU/h", &["btu/h"]),
    angle(1.0, "rad", &["rad", "radian", "radians"]),
    angle(0.017453292519943295, "°", &["deg", "degree", "degrees", "°"]),
    angle(0.015707963267948967, "grad", &["grad", "gradian", "gradians", "gon"]),
    angle(6.283185307179586, "turn", &["turn", "turns", "revolution", "revolutions", "rev"]),
    angle(0.0002908882086657216, "arcmin", &["arcmin", "arcminute", "arcminutes"]),
    angle(4.84813681109536e-6, "arcsec", &["arcsec", "arcsecond", "arcseconds"]),
    frequency(1.0, "Hz", &["hz", "hertz"]),
    frequency(1000.0, "kHz", &["khz", "kilohertz"]),
    frequency(1e6, "MHz", &["mhz", "megahertz"]),
    frequency(1e9, "GHz", &["ghz", "gigahertz"]),
    flow(1.0, "L/s", &["l/s", "liters per second", "litres per second"]),
    flow(1.0 / 60.0, "L/min", &["l/min", "liters per minute", "litres per minute"]),
    flow(1.0 / 3600.0, "L/h", &["l/h", "liters per hour", "litres per hour"]),
    flow(0.0630901964, "gpm", &["gpm", "gallons per minute"]),
    flow(1000.0, "m³/s", &["m3/s", "cubic meters per second"]),
    flow(1000.0 / 3600.0, "m³/h", &["m3/h", "cubic meters per hour"]),
    flow(0.4719474432, "cfm", &["cfm", "cubic feet per minute"]),
];

const CURRENCY_CODES: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "INR", "CNY", "CAD", "AUD", "NZD", "CHF", "SEK", "NOK", "DKK",
    "PLN", "CZK", "HUF", "RON", "BGN", "TRY", "RUB", "UAH", "ILS", "AED", "SAR", "QAR", "KWD",
    "BHD", "OMR", "EGP", "ZAR", "NGN", "KES", "GHS", "MAD", "TND", "DZD", "XOF", "XAF", "ETB",
    "TZS", "UGX", "PKR", "BDT", "LKR", "NPR", "IDR", "MYR", "SGD", "THB", "PHP", "VND", "TWD",
    "HKD", "KRW", "MXN", "BRL", "ARS", "CLP", "COP", "PEN", "UYU", "BOB", "PYG", "CRC", "DOP",
    "GTQ", "HNL", "NIO", "PAB", "CUP", "JMD", "TTD", "BBD", "BSD", "BZD", "XCD", "HTG", "ISK",
    "RSD", "BAM", "MKD", "ALL", "MDL", "GEL", "AMD", "AZN", "KZT", "UZS", "KGS", "TJS", "TMT",
    "MNT", "BND", "KHR", "LAK", "MMK", "MOP", "FJD", "PGK", "WST", "TOP", "VUV", "SBD", "BTC",
    "ETH", "SOL", "XRP", "ADA", "DOGE", "LTC", "BCH", "DOT", "AVAX", "LINK", "USDT", "USDC",
];

const CURRENCY_ALIASES: &[(&str, &str)] = &[
    ("$", "USD"),
    ("us$", "USD"),
    ("dollar", "USD"),
    ("dollars", "USD"),
    ("buck", "USD"),
    ("bucks", "USD"),
    ("us dollar", "USD"),
    ("us dollars", "USD"),
    ("€", "EUR"),
    ("euro", "EUR"),
    ("euros", "EUR"),
    ("£", "GBP"),
    ("gbp", "GBP"),
    ("sterling", "GBP"),
    ("quid", "GBP"),
    ("british pound", "GBP"),
    ("british pounds", "GBP"),
    ("¥", "JPY"),
    ("yen", "JPY"),
    ("₹", "INR"),
    ("rupee", "INR"),
    ("rupees", "INR"),
    ("cny", "CNY"),
    ("yuan", "CNY"),
    ("rmb", "CNY"),
    ("renminbi", "CNY"),
    ("cn¥", "CNY"),
    ("c$", "CAD"),
    ("ca$", "CAD"),
    ("canadian dollar", "CAD"),
    ("canadian dollars", "CAD"),
    ("a$", "AUD"),
    ("au$", "AUD"),
    ("aud", "AUD"),
    ("australian dollar", "AUD"),
    ("australian dollars", "AUD"),
    ("nz$", "NZD"),
    ("nzd", "NZD"),
    ("chf", "CHF"),
    ("swiss franc", "CHF"),
    ("swiss francs", "CHF"),
    ("sek", "SEK"),
    ("swedish krona", "SEK"),
    ("nok", "NOK"),
    ("norwegian krone", "NOK"),
    ("dkk", "DKK"),
    ("danish krone", "DKK"),
    ("zł", "PLN"),
    ("zl", "PLN"),
    ("pln", "PLN"),
    ("zloty", "PLN"),
    ("zlotys", "PLN"),
    ("kč", "CZK"),
    ("czk", "CZK"),
    ("koruna", "CZK"),
    ("huf", "HUF"),
    ("forint", "HUF"),
    ("ron", "RON"),
    ("leu", "RON"),
    ("лв", "BGN"),
    ("bgn", "BGN"),
    ("lev", "BGN"),
    ("₺", "TRY"),
    ("try", "TRY"),
    ("lira", "TRY"),
    ("₽", "RUB"),
    ("rub", "RUB"),
    ("ruble", "RUB"),
    ("rubles", "RUB"),
    ("rouble", "RUB"),
    ("₴", "UAH"),
    ("uah", "UAH"),
    ("hryvnia", "UAH"),
    ("₪", "ILS"),
    ("ils", "ILS"),
    ("shekel", "ILS"),
    ("shekels", "ILS"),
    ("aed", "AED"),
    ("dirham", "AED"),
    ("dirhams", "AED"),
    ("sar", "SAR"),
    ("riyal", "SAR"),
    ("riyals", "SAR"),
    ("qar", "QAR"),
    ("kwd", "KWD"),
    ("bhd", "BHD"),
    ("omr", "OMR"),
    ("e£", "EGP"),
    ("egp", "EGP"),
    ("egyptian pound", "EGP"),
    ("zar", "ZAR"),
    ("rand", "ZAR"),
    ("₦", "NGN"),
    ("ngn", "NGN"),
    ("naira", "NGN"),
    ("ksh", "KES"),
    ("kes", "KES"),
    ("shilling", "KES"),
    ("shillings", "KES"),
    ("₵", "GHS"),
    ("ghs", "GHS"),
    ("cedi", "GHS"),
    ("mad", "MAD"),
    ("moroccan dirham", "MAD"),
    ("tnd", "TND"),
    ("dzd", "DZD"),
    ("cfa", "XOF"),
    ("xof", "XOF"),
    ("fcfa", "XAF"),
    ("xaf", "XAF"),
    ("etb", "ETB"),
    ("birr", "ETB"),
    ("tsh", "TZS"),
    ("tzs", "TZS"),
    ("ush", "UGX"),
    ("ugx", "UGX"),
    ("₨", "PKR"),
    ("pkr", "PKR"),
    ("pakistani rupee", "PKR"),
    ("৳", "BDT"),
    ("bdt", "BDT"),
    ("taka", "BDT"),
    ("lkr", "LKR"),
    ("npr", "NPR"),
    ("rp", "IDR"),
    ("idr", "IDR"),
    ("rupiah", "IDR"),
    ("myr", "MYR"),
    ("ringgit", "MYR"),
    ("s$", "SGD"),
    ("sgd", "SGD"),
    ("singapore dollar", "SGD"),
    ("singapore dollars", "SGD"),
    ("฿", "THB"),
    ("thb", "THB"),
    ("baht", "THB"),
    ("₱", "PHP"),
    ("php", "PHP"),
    ("peso", "PHP"),
    ("pesos", "PHP"),
    ("₫", "VND"),
    ("vnd", "VND"),
    ("dong", "VND"),
    ("nt$", "TWD"),
    ("twd", "TWD"),
    ("taiwan dollar", "TWD"),
    ("hk$", "HKD"),
    ("hkd", "HKD"),
    ("hong kong dollar", "HKD"),
    ("₩", "KRW"),
    ("krw", "KRW"),
    ("won", "KRW"),
    ("mx$", "MXN"),
    ("mxn", "MXN"),
    ("mexican peso", "MXN"),
    ("mexican pesos", "MXN"),
    ("r$", "BRL"),
    ("brl", "BRL"),
    ("real", "BRL"),
    ("reais", "BRL"),
    ("ar$", "ARS"),
    ("ars", "ARS"),
    ("argentine peso", "ARS"),
    ("clp$", "CLP"),
    ("clp", "CLP"),
    ("chilean peso", "CLP"),
    ("col$", "COP"),
    ("cop", "COP"),
    ("colombian peso", "COP"),
    ("s/", "PEN"),
    ("pen", "PEN"),
    ("$u", "UYU"),
    ("uyu", "UYU"),
    ("uruguayan peso", "UYU"),
    ("cuban peso", "CUP"),
    ("rd$", "DOP"),
    ("dop", "DOP"),
    ("dominican peso", "DOP"),
    ("j$", "JMD"),
    ("jmd", "JMD"),
    ("jamaican dollar", "JMD"),
    ("tt$", "TTD"),
    ("ttd", "TTD"),
    ("bds$", "BBD"),
    ("bbd", "BBD"),
    ("b$", "BSD"),
    ("bsd", "BSD"),
    ("bz$", "BZD"),
    ("bzd", "BZD"),
    ("ec$", "XCD"),
    ("xcd", "XCD"),
    ("htg", "HTG"),
    ("gourde", "HTG"),
    ("isk", "ISK"),
    ("icelandic krona", "ISK"),
    ("rsd", "RSD"),
    ("serbian dinar", "RSD"),
    ("bam", "BAM"),
    ("convertible mark", "BAM"),
    ("ден", "MKD"),
    ("mkd", "MKD"),
    ("denar", "MKD"),
    ("lek", "ALL"),
    ("mdl", "MDL"),
    ("moldovan leu", "MDL"),
    ("₾", "GEL"),
    ("gel", "GEL"),
    ("lari", "GEL"),
    ("֏", "AMD"),
    ("amd", "AMD"),
    ("dram", "AMD"),
    ("₼", "AZN"),
    ("azn", "AZN"),
    ("manat", "AZN"),
    ("₸", "KZT"),
    ("kzt", "KZT"),
    ("tenge", "KZT"),
    ("uzs", "UZS"),
    ("sum", "UZS"),
    ("kgs", "KGS"),
    ("som", "KGS"),
    ("tjs", "TJS"),
    ("somoni", "TJS"),
    ("tmt", "TMT"),
    ("₮", "MNT"),
    ("mnt", "MNT"),
    ("tugrik", "MNT"),
    ("bnd", "BND"),
    ("៛", "KHR"),
    ("khr", "KHR"),
    ("riel", "KHR"),
    ("₭", "LAK"),
    ("lak", "LAK"),
    ("kip", "LAK"),
    ("mmk", "MMK"),
    ("kyat", "MMK"),
    ("mop$", "MOP"),
    ("mop", "MOP"),
    ("pataca", "MOP"),
    ("fj$", "FJD"),
    ("fjd", "FJD"),
    ("pgk", "PGK"),
    ("kina", "PGK"),
    ("ws$", "WST"),
    ("wst", "WST"),
    ("tala", "WST"),
    ("t$", "TOP"),
    ("paanga", "TOP"),
    ("vuv", "VUV"),
    ("vatu", "VUV"),
    ("si$", "SBD"),
    ("sbd", "SBD"),
    ("₿", "BTC"),
    ("btc", "BTC"),
    ("bitcoin", "BTC"),
    ("bitcoins", "BTC"),
    ("xbt", "BTC"),
    ("ξ", "ETH"),
    ("eth", "ETH"),
    ("ethereum", "ETH"),
    ("ether", "ETH"),
    ("sol", "SOL"),
    ("solana", "SOL"),
    ("xrp", "XRP"),
    ("ripple", "XRP"),
    ("ada", "ADA"),
    ("cardano", "ADA"),
    ("ð", "DOGE"),
    ("doge", "DOGE"),
    ("dogecoin", "DOGE"),
    ("ł", "LTC"),
    ("ltc", "LTC"),
    ("litecoin", "LTC"),
    ("bch", "BCH"),
    ("bitcoin cash", "BCH"),
    ("dot", "DOT"),
    ("polkadot", "DOT"),
    ("avax", "AVAX"),
    ("avalanche", "AVAX"),
    ("link", "LINK"),
    ("chainlink", "LINK"),
    ("usdt", "USDT"),
    ("tether", "USDT"),
    ("usdc", "USDC"),
    ("usd coin", "USDC"),
];

pub fn currency_symbol(code: &str) -> Option<&'static str> {
    match code {
        "USD" => Some("$"),
        "EUR" => Some("€"),
        "GBP" => Some("£"),
        "JPY" => Some("¥"),
        "INR" => Some("₹"),
        "CNY" => Some("CN¥"),
        "CAD" => Some("C$"),
        "AUD" => Some("A$"),
        "NZD" => Some("NZ$"),
        "CHF" => Some("CHF"),
        "SEK" => Some("kr"),
        "NOK" => Some("kr"),
        "DKK" => Some("kr"),
        "PLN" => Some("zł"),
        "CZK" => Some("Kč"),
        "HUF" => Some("Ft"),
        "RON" => Some("lei"),
        "BGN" => Some("лв"),
        "TRY" => Some("₺"),
        "RUB" => Some("₽"),
        "UAH" => Some("₴"),
        "ILS" => Some("₪"),
        "AED" => Some("د.إ"),
        "SAR" => Some("﷼"),
        "QAR" => Some("﷼"),
        "KWD" => Some("KD"),
        "BHD" => Some("BD"),
        "OMR" => Some("ر.ع."),
        "EGP" => Some("E£"),
        "ZAR" => Some("R"),
        "NGN" => Some("₦"),
        "KES" => Some("KSh"),
        "GHS" => Some("₵"),
        "MAD" => Some("DH"),
        "TND" => Some("DT"),
        "DZD" => Some("DA"),
        "XOF" => Some("CFA"),
        "XAF" => Some("FCFA"),
        "ETB" => Some("Br"),
        "TZS" => Some("TSh"),
        "UGX" => Some("USh"),
        "PKR" => Some("₨"),
        "BDT" => Some("৳"),
        "LKR" => Some("Rs"),
        "NPR" => Some("Rs"),
        "IDR" => Some("Rp"),
        "MYR" => Some("RM"),
        "SGD" => Some("S$"),
        "THB" => Some("฿"),
        "PHP" => Some("₱"),
        "VND" => Some("₫"),
        "TWD" => Some("NT$"),
        "HKD" => Some("HK$"),
        "KRW" => Some("₩"),
        "MXN" => Some("MX$"),
        "BRL" => Some("R$"),
        "ARS" => Some("AR$"),
        "CLP" => Some("CLP$"),
        "COP" => Some("COL$"),
        "PEN" => Some("S/"),
        "UYU" => Some("$U"),
        "CUP" => Some("₱"),
        "DOP" => Some("RD$"),
        "JMD" => Some("J$"),
        "TTD" => Some("TT$"),
        "BBD" => Some("Bds$"),
        "BSD" => Some("B$"),
        "BZD" => Some("BZ$"),
        "XCD" => Some("EC$"),
        "HTG" => Some("G"),
        "ISK" => Some("kr"),
        "RSD" => Some("дин"),
        "BAM" => Some("KM"),
        "MKD" => Some("ден"),
        "ALL" => Some("L"),
        "MDL" => Some("L"),
        "GEL" => Some("₾"),
        "AMD" => Some("֏"),
        "AZN" => Some("₼"),
        "KZT" => Some("₸"),
        "UZS" => Some("so'm"),
        "KGS" => Some("с"),
        "TJS" => Some("SM"),
        "TMT" => Some("m"),
        "MNT" => Some("₮"),
        "BND" => Some("B$"),
        "KHR" => Some("៛"),
        "LAK" => Some("₭"),
        "MMK" => Some("K"),
        "MOP" => Some("MOP$"),
        "FJD" => Some("FJ$"),
        "PGK" => Some("K"),
        "WST" => Some("WS$"),
        "TOP" => Some("T$"),
        "VUV" => Some("VT"),
        "SBD" => Some("SI$"),
        "BTC" => Some("₿"),
        "ETH" => Some("Ξ"),
        "SOL" => Some("◎"),
        "XRP" => Some("XRP"),
        "ADA" => Some("₳"),
        "DOGE" => Some("Ð"),
        "LTC" => Some("Ł"),
        "BCH" => Some("BCH"),
        "DOT" => Some("DOT"),
        "AVAX" => Some("AVAX"),
        "LINK" => Some("LINK"),
        "USDT" => Some("USDT"),
        "USDC" => Some("USDC"),
        _ => None,
    }
}

pub fn is_crypto(code: &str) -> bool {
    matches!(
        code,
        "BTC" | "ETH" | "SOL" | "XRP" | "ADA" | "DOGE" | "LTC" | "BCH" | "DOT" | "AVAX" | "LINK"
    )
}

pub fn lookup_currency(token: &str) -> Option<Unit> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    let code: &'static str = CURRENCY_ALIASES
        .iter()
        .find(|(alias, _)| *alias == lower)
        .map(|(_, code)| *code)
        .or_else(|| {
            let upper = trimmed.to_ascii_uppercase();
            if trimmed.chars().all(|ch| !ch.is_alphabetic() || ch.is_uppercase()) {
                if let Some(code) = CURRENCY_CODES.iter().copied().find(|code| *code == upper) {
                    return Some(code);
                }
            }
            if upper == "CUP" || upper == "ALL" {
                return None;
            }
            CURRENCY_CODES.iter().copied().find(|code| *code == upper)
        })?;
    let symbol = currency_symbol(code).unwrap_or(code).to_string();
    Some(Unit {
        dims: dims(0, 0, 0, 0, 0, 0, 1),
        factor: 1.0,
        currency: Some(code.to_string()),
        symbol,
        temperature: None,
    })
}

pub fn lookup_temperature(token: &str) -> Option<Unit> {
    let lower = token.trim().to_lowercase();
    let scale = match lower.as_str() {
        "c" | "°c" | "celsius" | "centigrade" | "degc" | "degree celsius" | "degrees celsius" => {
            TemperatureScale::Celsius
        }
        "f" | "°f" | "fahrenheit" | "degf" | "degree fahrenheit" | "degrees fahrenheit" => {
            TemperatureScale::Fahrenheit
        }
        "k" | "kelvin" | "°k" => TemperatureScale::Kelvin,
        "r" | "rankine" | "°r" => TemperatureScale::Rankine,
        _ => return None,
    };
    Some(Unit {
        dims: dims(0, 0, 0, 1, 0, 0, 0),
        factor: 1.0,
        currency: None,
        symbol: scale.symbol().to_string(),
        temperature: Some(scale),
    })
}

pub fn lookup_unit(token: &str) -> Option<Unit> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(unit) = lookup_temperature(trimmed) {
        return Some(unit);
    }
    if trimmed.chars().all(|ch| !ch.is_alphabetic() || ch.is_uppercase()) {
        let upper = trimmed.to_ascii_uppercase();
        if CURRENCY_CODES.contains(&upper.as_str()) {
            if let Some(unit) = lookup_currency(trimmed) {
                return Some(unit);
            }
        }
    }
    if let Some(def) = find_unit_def(trimmed) {
        return Some(Unit {
            dims: def.dims,
            factor: def.factor,
            currency: None,
            symbol: def.symbol.to_string(),
            temperature: None,
        });
    }
    lookup_currency(trimmed)
}

fn find_unit_def(token: &str) -> Option<&'static UnitDef> {
    if token == "B" {
        return UNIT_DEFS.iter().find(|def| def.symbol == "B");
    }
    if token == "b" {
        return UNIT_DEFS.iter().find(|def| def.symbol == "bit");
    }
    let lower = token.to_lowercase();
    if let Some(def) = UNIT_DEFS
        .iter()
        .find(|def| def.aliases.iter().any(|alias| *alias == lower))
    {
        return Some(def);
    }
    if let Some(stripped) = lower.strip_suffix("es") {
        if let Some(def) = UNIT_DEFS
            .iter()
            .find(|def| def.aliases.iter().any(|alias| *alias == stripped))
        {
            return Some(def);
        }
    }
    if let Some(stripped) = lower.strip_suffix('s') {
        if let Some(def) = UNIT_DEFS
            .iter()
            .find(|def| def.aliases.iter().any(|alias| *alias == stripped))
        {
            return Some(def);
        }
    }
    None
}

pub fn same_dims(a: &Unit, b: &Unit) -> bool {
    a.dims == b.dims
}

pub fn convert_value(
    value: f64,
    from: &Unit,
    to: &Unit,
    rates: &CurrencyRates,
) -> Option<(f64, Unit)> {
    if from.temperature.is_some() || to.temperature.is_some() {
        let from_scale = from.temperature?;
        let to_scale = to.temperature?;
        let celsius = from_scale.to_celsius(value);
        return Some((to_scale.from_celsius(celsius), to.clone()));
    }
    if let (Some(from_code), Some(to_code)) = (from.currency_code(), to.currency_code()) {
        let converted = rates.convert(value, from_code, to_code)?;
        if same_dims(from, to) {
            return Some((converted, to.clone()));
        }
        if to.is_pure_currency() && from.dims[CURRENCY] == 1 {
            let mut adjusted = to.clone();
            adjusted.dims = from.dims;
            if let Some(suffix) = from.per_suffix() {
                adjusted.symbol = format!("{}{}", to.symbol, suffix);
            }
            return Some((converted, adjusted));
        }
        return None;
    }
    if from.currency.is_some() || to.currency.is_some() {
        return None;
    }
    if same_dims(from, to) {
        let converted = value * from.factor / to.factor;
        return Some((converted, to.clone()));
    }
    None
}

pub fn multiply_units(a: &Unit, b: &Unit) -> Option<Unit> {
    if a.temperature.is_some() || b.temperature.is_some() {
        return None;
    }
    let mut result_dims = [0i8; DIM_COUNT];
    for index in 0..DIM_COUNT {
        result_dims[index] = a.dims[index].checked_add(b.dims[index])?;
    }
    let currency = match (&a.currency, &b.currency) {
        (Some(left), Some(right)) if left != right => return None,
        (Some(left), _) => Some(left.clone()),
        (None, Some(right)) => Some(right.clone()),
        (None, None) => None,
    };
    let symbol = combine_symbols(&a.symbol, &b.symbol, "·");
    Some(Unit {
        dims: result_dims,
        factor: a.factor * b.factor,
        currency,
        symbol,
        temperature: None,
    })
}

pub fn divide_units(a: &Unit, b: &Unit) -> Option<Unit> {
    if a.temperature.is_some() || b.temperature.is_some() {
        return None;
    }
    let mut result_dims = [0i8; DIM_COUNT];
    for index in 0..DIM_COUNT {
        result_dims[index] = a.dims[index].checked_sub(b.dims[index])?;
    }
    let currency = match (&a.currency, &b.currency) {
        (Some(left), Some(right)) if left != right => return None,
        (Some(_), Some(_)) => None,
        (Some(left), None) => Some(left.clone()),
        (None, Some(right)) => Some(right.clone()),
        (None, None) => None,
    };
    let symbol = if b.is_dimensionless() {
        a.symbol.clone()
    } else if a.is_dimensionless() {
        format!("1/{}", b.symbol)
    } else {
        format!("{}/{}", a.symbol, b.symbol)
    };
    Some(Unit {
        dims: result_dims,
        factor: a.factor / b.factor,
        currency,
        symbol,
        temperature: None,
    })
}

pub fn power_unit(unit: &Unit, exponent: i32) -> Option<Unit> {
    if unit.temperature.is_some() {
        return None;
    }
    if exponent == 1 {
        return Some(unit.clone());
    }
    if unit.currency.is_some() && exponent != 1 {
        return None;
    }
    let mut result_dims = [0i8; DIM_COUNT];
    for index in 0..DIM_COUNT {
        result_dims[index] = unit.dims[index].checked_mul(exponent as i8)?;
    }
    let symbol = if exponent == 1 {
        unit.symbol.clone()
    } else {
        format!("{}^{}", unit.symbol, exponent)
    };
    Some(Unit {
        dims: result_dims,
        factor: unit.factor.powi(exponent),
        currency: None,
        symbol,
        temperature: None,
    })
}

fn combine_symbols(a: &str, b: &str, separator: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else if b.is_empty() {
        a.to_string()
    } else {
        format!("{a}{separator}{b}")
    }
}

fn humanize_time_suffix(suffix: &str) -> String {
    match suffix {
        "h" => "hour".to_string(),
        "min" => "minute".to_string(),
        "s" => "second".to_string(),
        "d" => "day".to_string(),
        "wk" => "week".to_string(),
        "mo" => "month".to_string(),
        "yr" => "year".to_string(),
        other => other.to_string(),
    }
}

pub fn format_unit_value(value: f64, unit: &Unit, format: NumberFormat) -> String {
    if let Some(code) = unit.currency_code() {
        let (symbol, suffix) = match unit.symbol.split_once('/') {
            Some((symbol, suffix)) => (symbol, format!("/{}", humanize_time_suffix(suffix))),
            None => (unit.symbol.as_str(), String::new()),
        };
        let amount = if is_crypto(code) {
            format_fixed(value, 8, format, true)
        } else {
            format_fixed(value, 2, format, false)
        };
        let prefix = if symbol.chars().all(|ch| ch.is_alphabetic()) {
            format!("{symbol} ")
        } else {
            symbol.to_string()
        };
        return format!("{prefix}{amount}{suffix}");
    }
    if let Some(scale) = unit.temperature {
        let amount = format_number(value, format);
        return format!("{amount} {}", scale.symbol());
    }
    let amount = format_number(value, format);
    if unit.symbol.is_empty() {
        amount
    } else {
        format!("{amount} {}", unit.symbol)
    }
}

pub fn parse_compound_unit(token: &str) -> Option<Unit> {
    let token = token.trim();
    if let Some((numerator, denominator)) = token.split_once('/') {
        let numerator = numerator.trim();
        let denominator = denominator.trim();
        if numerator.is_empty() || denominator.is_empty() {
            return None;
        }
        let numerator_unit = lookup_unit(numerator)?;
        let denominator_unit = lookup_unit(denominator)?;
        if numerator_unit.temperature.is_some() || denominator_unit.temperature.is_some() {
            return None;
        }
        return divide_units(&numerator_unit, &denominator_unit);
    }
    lookup_unit(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> CurrencyRates {
        let mut rates = CurrencyRates::default();
        rates.rates.insert("USD".into(), 1.0);
        rates.rates.insert("GBP".into(), 0.5);
        rates.rates.insert("JPY".into(), 100.0);
        rates.rates.insert("INR".into(), 50.0);
        rates
    }

    #[test]
    fn converts_length_and_volume() {
        let format = NumberFormat::DOT_COMMA;
        let inches = lookup_unit("inches").unwrap();
        let cm = lookup_unit("cm").unwrap();
        let (value, unit) = convert_value(29.0, &inches, &cm, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "73.66 cm");

        let feet = lookup_unit("feet").unwrap();
        let (value, unit) = convert_value(4.0, &feet, &cm, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "121.92 cm");

        let tsp = lookup_unit("teaspoon").unwrap();
        let ml = lookup_unit("ml").unwrap();
        let (value, unit) = convert_value(3.0, &tsp, &ml, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "14.786765 ml");
    }

    #[test]
    fn converts_temperature() {
        let format = NumberFormat::DOT_COMMA;
        let c = lookup_unit("C").unwrap();
        let f = lookup_unit("F").unwrap();
        let (value, unit) = convert_value(23.0, &c, &f, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "73.4 °F");
        let (value, unit) = convert_value(-40.0, &c, &f, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "-40 °F");
    }

    #[test]
    fn converts_currency() {
        let format = NumberFormat::DOT_COMMA;
        let usd = lookup_unit("usd").unwrap();
        let gbp = lookup_unit("gbp").unwrap();
        let (value, unit) = convert_value(10.0, &usd, &gbp, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "£5.00");

        let jpy = lookup_unit("jpy").unwrap();
        let inr = lookup_unit("inr").unwrap();
        let (value, unit) = convert_value(45.0, &jpy, &inr, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "₹22.50");
    }

    #[test]
    fn converts_currency_per_hour() {
        let format = NumberFormat::DOT_COMMA;
        let per_hour = parse_compound_unit("dollars/hour").unwrap();
        let gbp = lookup_unit("gbp").unwrap();
        let (value, unit) = convert_value(8.0, &per_hour, &gbp, &rates()).unwrap();
        assert_eq!(format_unit_value(value, &unit, format), "£4.00/hour");
    }

    #[test]
    fn multiplies_and_divides_units() {
        let kg = lookup_unit("kg").unwrap();
        let m = lookup_unit("m").unwrap();
        let combined = multiply_units(&kg, &m).unwrap();
        assert_eq!(combined.symbol, "kg·m");
        let speed = divide_units(&m, &lookup_unit("s").unwrap()).unwrap();
        assert_eq!(speed.symbol, "m/s");
        assert_eq!(speed.dims, dims(1, 0, -1, 0, 0, 0, 0));
    }
}
