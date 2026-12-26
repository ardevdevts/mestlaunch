use crate::core::settings::DecimalSeparator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberFormat {
    pub decimal: char,
    pub grouping: char,
}

impl NumberFormat {
    pub const DOT_COMMA: Self = Self {
        decimal: '.',
        grouping: ',',
    };
    pub const COMMA_DOT: Self = Self {
        decimal: ',',
        grouping: '.',
    };

    pub fn from_separator(separator: DecimalSeparator) -> Self {
        match separator {
            DecimalSeparator::System => {
                let (decimal, grouping) = crate::platform::locale_number_format();
                Self { decimal, grouping }
            }
            DecimalSeparator::Dot => Self::DOT_COMMA,
            DecimalSeparator::Comma => Self::COMMA_DOT,
        }
    }
}

impl Default for NumberFormat {
    fn default() -> Self {
        Self::DOT_COMMA
    }
}

pub fn format_number(value: f64, format: NumberFormat) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let abs = value.abs();
    if abs >= 1e15 || abs < 1e-9 {
        return format_scientific(value, format);
    }
    let rounded = (abs * 1e6).round() / 1e6;
    if rounded == 0.0 {
        return "0".to_string();
    }
    let mut text = format!("{rounded:.6}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (text.as_str(), None),
    };
    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    out.push_str(&group_digits(integer, format.grouping));
    if let Some(fraction) = fraction {
        out.push(format.decimal);
        out.push_str(fraction);
    }
    out
}

fn format_scientific(value: f64, format: NumberFormat) -> String {
    let raw = format!("{value:.6e}");
    let (mantissa, exponent) = raw.split_once('e').unwrap_or((raw.as_str(), "0"));
    let mut mantissa = mantissa.to_string();
    while mantissa.ends_with('0') {
        mantissa.pop();
    }
    if mantissa.ends_with('.') {
        mantissa.pop();
    }
    let mantissa = mantissa.replace('.', &format.decimal.to_string());
    format!("{mantissa}e{exponent}")
}

fn group_digits(integer: &str, grouping: char) -> String {
    if integer.len() <= 3 {
        return integer.to_string();
    }
    let mut out = String::with_capacity(integer.len() + integer.len() / 3);
    let first = integer.len() % 3;
    let mut index = 0usize;
    if first > 0 {
        out.push_str(&integer[..first]);
        index = first;
    }
    while index < integer.len() {
        if !out.is_empty() {
            out.push(grouping);
        }
        out.push_str(&integer[index..index + 3]);
        index += 3;
    }
    out
}

pub fn format_fixed(value: f64, places: usize, format: NumberFormat, trim: bool) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let rounded = if value == 0.0 { 0.0 } else { value };
    let mut text = format!("{rounded:.places$}");
    if trim && text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    let negative = text.starts_with('-');
    if negative {
        text.remove(0);
    }
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (text.as_str(), None),
    };
    let mut out = String::new();
    if negative && text.chars().any(|ch| ch != '0' && ch != '.') {
        out.push('-');
    }
    out.push_str(&group_digits(integer, format.grouping));
    if let Some(fraction) = fraction {
        out.push(format.decimal);
        out.push_str(fraction);
    }
    out
}

pub fn format_percent(value: f64, format: NumberFormat) -> String {
    format!("{}%", format_number(value, format))
}

pub fn format_timespan(seconds: f64) -> String {
    if !seconds.is_finite() {
        return String::new();
    }
    let negative = seconds < 0.0;
    let total = seconds.abs().round() as i64;
    if total == 0 {
        return "0 seconds".to_string();
    }
    let days = total / 86_400;
    let hours = (total % 86_400) / 3_600;
    let minutes = (total % 3_600) / 60;
    let secs = total % 60;
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days} {}", plural(days, "day", "days")));
    }
    if hours > 0 {
        parts.push(format!("{hours} {}", plural(hours, "hour", "hours")));
    }
    if minutes > 0 {
        parts.push(format!("{minutes} {}", plural(minutes, "minute", "minutes")));
    }
    if secs > 0 {
        parts.push(format!("{secs} {}", plural(secs, "second", "seconds")));
    }
    let text = parts.join(" ");
    if negative {
        format!("-{text}")
    } else {
        text
    }
}

fn plural<'a>(count: i64, singular: &'a str, plural: &'a str) -> &'a str {
    if count == 1 { singular } else { plural }
}

pub fn month_name(month: i8) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}

pub fn format_date(date: jiff::civil::Date, include_year: bool) -> String {
    let base = format!("{} {}", date.day(), month_name(date.month()));
    if include_year {
        format!("{base} {}", date.year())
    } else {
        base
    }
}

pub fn format_time(hour: i8, minute: i8) -> String {
    format!("{hour:02}:{minute:02}")
}

pub fn format_fraction(value: f64, improper: bool) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let negative = value < 0.0;
    let abs = value.abs();
    let whole = abs.floor();
    let frac = abs - whole;
    let (mut numerator, denominator) = if frac < 1e-9 {
        (whole as i64, 1i64)
    } else {
        let (num, den) = best_fraction(frac, 10_000);
        ((whole as i64) * den + num, den)
    };
    if denominator == 0 {
        return None;
    }
    let sign = if negative { "-" } else { "" };
    if improper {
        return Some(format!("{sign}{numerator}/{denominator}"));
    }
    if denominator == 1 {
        return Some(format!("{sign}{numerator}"));
    }
    let whole_part = numerator / denominator;
    let remainder = numerator % denominator;
    if whole_part == 0 {
        if let Some(vulgar) = vulgar_fraction(remainder, denominator) {
            return Some(format!("{sign}{vulgar}"));
        }
        return Some(format!("{sign}{numerator}/{denominator}"));
    }
    if remainder == 0 {
        return Some(format!("{sign}{whole_part}"));
    }
    if let Some(vulgar) = vulgar_fraction(remainder, denominator) {
        return Some(format!("{sign}{whole_part} {vulgar}"));
    }
    numerator = remainder;
    Some(format!("{sign}{whole_part} {numerator}/{denominator}"))
}

fn best_fraction(value: f64, max_denominator: i64) -> (i64, i64) {
    let mut best_num = 0i64;
    let mut best_den = 1i64;
    let mut best_error = f64::INFINITY;
    for den in 1..=max_denominator {
        let num = (value * den as f64).round() as i64;
        let error = (value - num as f64 / den as f64).abs();
        if error < best_error {
            best_error = error;
            best_num = num;
            best_den = den;
            if error < 1e-9 {
                break;
            }
        }
    }
    let divisor = gcd(best_num.abs(), best_den);
    if divisor > 1 {
        (best_num / divisor, best_den / divisor)
    } else {
        (best_num, best_den)
    }
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a.max(1)
}

fn vulgar_fraction(numerator: i64, denominator: i64) -> Option<&'static str> {
    match (numerator, denominator) {
        (1, 2) => Some("½"),
        (1, 3) => Some("⅓"),
        (2, 3) => Some("⅔"),
        (1, 4) => Some("¼"),
        (3, 4) => Some("¾"),
        (1, 5) => Some("⅕"),
        (2, 5) => Some("⅖"),
        (3, 5) => Some("⅗"),
        (4, 5) => Some("⅘"),
        (1, 6) => Some("⅙"),
        (5, 6) => Some("⅚"),
        (1, 8) => Some("⅛"),
        (3, 8) => Some("⅜"),
        (5, 8) => Some("⅝"),
        (7, 8) => Some("⅞"),
        _ => None,
    }
}

pub fn format_base(value: f64, base: u32) -> Option<String> {
    if !value.is_finite() || !(2..=36).contains(&base) {
        return None;
    }
    let rounded = value.round();
    if (value - rounded).abs() > 1e-9 {
        return None;
    }
    let negative = rounded < 0.0;
    let mut number = rounded.abs() as u64;
    if number == 0 {
        return Some("0".to_string());
    }
    let digits = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut out = Vec::new();
    while number > 0 {
        out.push(digits[(number % base as u64) as usize] as char);
        number /= base as u64;
    }
    if negative {
        out.push('-');
    }
    out.reverse();
    Some(out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_with_grouping() {
        let format = NumberFormat::DOT_COMMA;
        assert_eq!(format_number(4096.0, format), "4,096");
        assert_eq!(format_number(134.0, format), "134");
        assert_eq!(format_number(0.1 + 0.2, format), "0.3");
        assert_eq!(format_number(-1234.5, format), "-1,234.5");
        assert_eq!(format_number(0.0, format), "0");
    }

    #[test]
    fn formats_numbers_with_comma_decimal() {
        let format = NumberFormat::COMMA_DOT;
        assert_eq!(format_number(4096.0, format), "4.096");
        assert_eq!(format_number(73.4, format), "73,4");
    }

    #[test]
    fn formats_currency_fixed() {
        let format = NumberFormat::DOT_COMMA;
        assert_eq!(format_fixed(7.9, 2, format, false), "7.90");
        assert_eq!(format_fixed(1234.5, 2, format, false), "1,234.50");
        assert_eq!(format_fixed(0.0, 2, format, false), "0.00");
    }

    #[test]
    fn formats_timespans() {
        assert_eq!(format_timespan(145.0 * 60.0), "2 hours 25 minutes");
        assert_eq!(format_timespan(60.0), "1 minute");
        assert_eq!(format_timespan(0.0), "0 seconds");
        assert_eq!(format_timespan(90_000.0), "1 day 1 hour");
    }

    #[test]
    fn formats_fractions() {
        assert_eq!(format_fraction(1.75, false).as_deref(), Some("1 ¾"));
        assert_eq!(format_fraction(1.75, true).as_deref(), Some("7/4"));
        assert_eq!(format_fraction(0.5, false).as_deref(), Some("½"));
        assert_eq!(format_fraction(2.0, false).as_deref(), Some("2"));
    }

    #[test]
    fn formats_bases() {
        assert_eq!(format_base(255.0, 7).as_deref(), Some("513"));
        assert_eq!(format_base(255.0, 16).as_deref(), Some("FF"));
        assert_eq!(format_base(10.0, 2).as_deref(), Some("1010"));
    }
}
