use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CurrencyRates {
    #[serde(default)]
    pub rates: HashMap<String, f64>,
    #[serde(default)]
    pub updated_at: Option<f64>,
}

const FALLBACK_RATES: &[(&str, f64)] = &[
    ("USD", 1.0),
    ("EUR", 0.92),
    ("GBP", 0.79),
    ("JPY", 150.0),
    ("INR", 83.0),
    ("CNY", 7.2),
    ("CAD", 1.36),
    ("AUD", 1.52),
    ("NZD", 1.64),
    ("CHF", 0.88),
    ("SEK", 10.5),
    ("NOK", 10.8),
    ("DKK", 6.9),
    ("PLN", 4.0),
    ("CZK", 23.0),
    ("HUF", 360.0),
    ("RON", 4.6),
    ("BGN", 1.8),
    ("TRY", 32.0),
    ("RUB", 92.0),
    ("UAH", 41.0),
    ("ILS", 3.7),
    ("AED", 3.67),
    ("SAR", 3.75),
    ("QAR", 3.64),
    ("KWD", 0.31),
    ("BHD", 0.38),
    ("OMR", 0.38),
    ("EGP", 48.0),
    ("ZAR", 18.5),
    ("NGN", 1500.0),
    ("KES", 130.0),
    ("GHS", 15.0),
    ("MAD", 10.0),
    ("TND", 3.1),
    ("DZD", 135.0),
    ("XOF", 600.0),
    ("XAF", 600.0),
    ("ETB", 57.0),
    ("TZS", 2500.0),
    ("UGX", 3800.0),
    ("PKR", 278.0),
    ("BDT", 110.0),
    ("LKR", 300.0),
    ("NPR", 133.0),
    ("IDR", 15800.0),
    ("MYR", 4.7),
    ("SGD", 1.35),
    ("THB", 36.0),
    ("PHP", 56.0),
    ("VND", 25000.0),
    ("TWD", 32.0),
    ("HKD", 7.8),
    ("KRW", 1350.0),
    ("MXN", 17.0),
    ("BRL", 5.0),
    ("ARS", 900.0),
    ("CLP", 950.0),
    ("COP", 4000.0),
    ("PEN", 3.7),
    ("UYU", 40.0),
    ("BOB", 6.9),
    ("PYG", 7300.0),
    ("CRC", 520.0),
    ("DOP", 58.0),
    ("GTQ", 7.8),
    ("HNL", 24.5),
    ("NIO", 36.5),
    ("PAB", 1.0),
    ("CUP", 24.0),
    ("JMD", 155.0),
    ("TTD", 6.8),
    ("BBD", 2.0),
    ("BSD", 1.0),
    ("BZD", 2.0),
    ("XCD", 2.7),
    ("HTG", 132.0),
    ("ISK", 140.0),
    ("RSD", 108.0),
    ("BAM", 1.8),
    ("MKD", 56.5),
    ("ALL", 93.0),
    ("MDL", 18.0),
    ("GEL", 2.7),
    ("AMD", 390.0),
    ("AZN", 1.7),
    ("KZT", 450.0),
    ("UZS", 12600.0),
    ("KGS", 89.0),
    ("TJS", 10.9),
    ("TMT", 3.5),
    ("MNT", 3400.0),
    ("BND", 1.35),
    ("KHR", 4100.0),
    ("LAK", 21000.0),
    ("MMK", 2100.0),
    ("MOP", 8.0),
    ("FJD", 2.25),
    ("PGK", 3.8),
    ("WST", 2.7),
    ("TOP", 2.4),
    ("VUV", 120.0),
    ("SBD", 8.4),
    ("BTC", 1.0 / 95_000.0),
    ("ETH", 1.0 / 3_300.0),
    ("SOL", 1.0 / 180.0),
    ("XRP", 1.0 / 2.2),
    ("ADA", 1.0 / 0.9),
    ("DOGE", 1.0 / 0.35),
    ("LTC", 1.0 / 100.0),
    ("BCH", 1.0 / 450.0),
    ("DOT", 1.0 / 7.0),
    ("AVAX", 1.0 / 35.0),
    ("LINK", 1.0 / 22.0),
    ("USDT", 1.0),
    ("USDC", 1.0),
];

impl CurrencyRates {
    pub fn fallback() -> Self {
        Self {
            rates: FALLBACK_RATES
                .iter()
                .map(|(code, rate)| (code.to_string(), *rate))
                .collect(),
            updated_at: None,
        }
    }

    pub fn merge(&mut self, other: &CurrencyRates) {
        for (code, rate) in &other.rates {
            if rate.is_finite() && *rate > 0.0 {
                self.rates.insert(code.clone(), *rate);
            }
        }
        if other.updated_at.is_some() {
            self.updated_at = other.updated_at;
        }
    }

    pub fn rate(&self, from: &str, to: &str) -> Option<f64> {
        let from = from.to_ascii_uppercase();
        let to = to.to_ascii_uppercase();
        if from == to {
            return Some(1.0);
        }
        let from_rate = *self.rates.get(&from)?;
        let to_rate = *self.rates.get(&to)?;
        if !from_rate.is_finite() || !to_rate.is_finite() || from_rate <= 0.0 || to_rate <= 0.0 {
            return None;
        }
        Some(to_rate / from_rate)
    }

    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        Some(amount * self.rate(from, to)?)
    }

    pub fn apply_open_er_api_json(&mut self, json: &str) -> Result<usize, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|error| error.to_string())?;
        let rates = value
            .get("rates")
            .and_then(|rates| rates.as_object())
            .ok_or_else(|| "missing rates object".to_string())?;
        let mut updated = 0usize;
        for (code, rate) in rates {
            let Some(rate) = rate.as_f64() else {
                continue;
            };
            if rate.is_finite() && rate > 0.0 {
                self.rates.insert(code.to_ascii_uppercase(), rate);
                updated += 1;
            }
        }
        if let Some(timestamp) = value.get("time_last_update_unix").and_then(|v| v.as_f64()) {
            self.updated_at = Some(timestamp);
        }
        if updated == 0 {
            return Err("no currency rates found".to_string());
        }
        Ok(updated)
    }

    pub fn apply_coingecko_json(&mut self, json: &str) -> Result<usize, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|error| error.to_string())?;
        let object = value
            .as_object()
            .ok_or_else(|| "missing crypto object".to_string())?;
        let mut updated = 0usize;
        for (id, entry) in object {
            let Some(code) = crypto_code(id) else {
                continue;
            };
            let Some(price) = entry.get("usd").and_then(|price| price.as_f64()) else {
                continue;
            };
            if price.is_finite() && price > 0.0 {
                self.rates.insert(code.to_string(), 1.0 / price);
                updated += 1;
            }
        }
        if updated == 0 {
            return Err("no crypto rates found".to_string());
        }
        Ok(updated)
    }
}

fn crypto_code(id: &str) -> Option<&'static str> {
    match id {
        "bitcoin" => Some("BTC"),
        "ethereum" => Some("ETH"),
        "solana" => Some("SOL"),
        "ripple" => Some("XRP"),
        "cardano" => Some("ADA"),
        "dogecoin" => Some("DOGE"),
        "litecoin" => Some("LTC"),
        "bitcoin-cash" => Some("BCH"),
        "polkadot" => Some("DOT"),
        "avalanche-2" => Some("AVAX"),
        "chainlink" => Some("LINK"),
        "tether" => Some("USDT"),
        "usd-coin" => Some("USDC"),
        "tron" => Some("TRX"),
        "stellar" => Some("XLM"),
        "monero" => Some("XMR"),
        "uniswap" => Some("UNI"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_with_rates_per_usd() {
        let mut rates = CurrencyRates::default();
        rates.rates.insert("USD".into(), 1.0);
        rates.rates.insert("GBP".into(), 0.5);
        rates.rates.insert("JPY".into(), 100.0);
        assert_eq!(rates.convert(10.0, "USD", "GBP"), Some(5.0));
        assert_eq!(rates.convert(50.0, "JPY", "USD"), Some(0.5));
        assert_eq!(rates.convert(2.0, "GBP", "GBP"), Some(2.0));
        assert_eq!(rates.convert(1.0, "GBP", "XXX"), None);
    }

    #[test]
    fn parses_open_er_api_payload() {
        let mut rates = CurrencyRates::default();
        let updated = rates
            .apply_open_er_api_json(
                r#"{"result":"success","time_last_update_unix":1700000000,"rates":{"USD":1,"EUR":0.9}}"#,
            )
            .unwrap();
        assert_eq!(updated, 2);
        assert_eq!(rates.rates.get("EUR"), Some(&0.9));
        assert_eq!(rates.updated_at, Some(1_700_000_000.0));
    }

    #[test]
    fn parses_coingecko_payload() {
        let mut rates = CurrencyRates::default();
        let updated = rates
            .apply_coingecko_json(r#"{"bitcoin":{"usd":50000},"ethereum":{"usd":2500}}"#)
            .unwrap();
        assert_eq!(updated, 2);
        assert_eq!(rates.rates.get("BTC"), Some(&(1.0 / 50000.0)));
        assert_eq!(rates.rates.get("ETH"), Some(&(1.0 / 2500.0)));
    }
}
