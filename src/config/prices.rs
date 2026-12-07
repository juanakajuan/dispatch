//! Token prices from the `prices` table of the config, in dollars per
//! million tokens. dispatch ships no prices, because they change.
//!
//! ```json
//! "prices": {
//!   "claude-opus-5-5": { "input": 5, "output": 25, "cache_read": 0.5, "cache_write": 6.25 }
//! }
//! ```

use super::ConfigError;
use crate::transcript::{Tokens, Usage};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Millionths of a dollar. Whole numbers keep `Config` `Eq` and the sums exact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Micros(pub u64);

impl Micros {
    /// `$4.10`, rounded to the cent.
    pub fn dollars(self) -> String {
        let cents = self.0.saturating_add(5_000) / 10_000;
        format!("${}.{:02}", cents / 100, cents % 100)
    }
}

impl std::iter::Sum for Micros {
    fn sum<I: Iterator<Item = Micros>>(iter: I) -> Micros {
        Micros(iter.map(|m| m.0).fold(0, u64::saturating_add))
    }
}

/// The price of one model, each in `Micros` per million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Price {
    pub input: Micros,
    pub output: Micros,
    pub cache_read: Micros,
    pub cache_write: Micros,
}

impl Price {
    fn cost(self, t: Tokens) -> Micros {
        let part = |tokens: u64, per_million: Micros| u128::from(tokens) * u128::from(per_million.0);
        let sum = part(t.input, self.input)
            + part(t.output, self.output)
            + part(t.cache_read, self.cache_read)
            + part(t.cache_write, self.cache_write);
        Micros(u64::try_from(sum / 1_000_000).unwrap_or(u64::MAX))
    }
}

/// Prices by model name, as the transcript names the model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prices(BTreeMap<String, Price>);

impl Prices {
    /// `None` when a model in `usage` has no price: a part of the cost is
    /// not a cost.
    pub fn cost(&self, usage: &Usage) -> Option<Micros> {
        usage.by_model.iter().map(|(model, tokens)| Some(self.0.get(model)?.cost(*tokens))).sum()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PriceFile {
    input: serde_json::Number,
    output: serde_json::Number,
    cache_read: serde_json::Number,
    cache_write: serde_json::Number,
}

pub(super) fn parse(file: BTreeMap<String, PriceFile>) -> Result<Prices, ConfigError> {
    file.into_iter()
        .map(|(model, p)| {
            let field = |name: &'static str, n: &serde_json::Number| {
                micros(&n.to_string()).ok_or_else(|| ConfigError::BadPrice { model: model.clone(), field: name })
            };
            let price = Price {
                input: field("input", &p.input)?,
                output: field("output", &p.output)?,
                cache_read: field("cache_read", &p.cache_read)?,
                cache_write: field("cache_write", &p.cache_write)?,
            };
            Ok((model, price))
        })
        .collect::<Result<_, _>>()
        .map(Prices)
}

/// `"3"` or `"0.375"` dollars to `Micros`: at most six decimals, not
/// negative, no exponent.
fn micros(text: &str) -> Option<Micros> {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(frac) || frac.len() > 6 {
        return None;
    }
    let frac: u64 = format!("{frac:0<6}").parse().ok()?;
    whole.parse::<u64>().ok()?.checked_mul(1_000_000)?.checked_add(frac).map(Micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prices(json: &str) -> Result<Prices, ConfigError> {
        parse(serde_json::from_str(json).unwrap())
    }

    #[test]
    fn dollars_parse_to_whole_micros() {
        assert_eq!(micros("3"), Some(Micros(3_000_000)));
        assert_eq!(micros("0.3"), Some(Micros(300_000)));
        assert_eq!(micros("6.25"), Some(Micros(6_250_000)));
        assert_eq!(micros("0.000001"), Some(Micros(1)));
        for bad in ["-1", "1e-7", "0.0000001", ".5", ""] {
            assert_eq!(micros(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_bad_price_names_its_model_and_field() {
        let err = prices(r#"{"m": {"input": -1, "output": 1, "cache_read": 1, "cache_write": 1}}"#).unwrap_err();
        assert_eq!(err.to_string(), "invalid config: prices.m.input must be a dollar amount with at most 6 decimals");
    }

    #[test]
    fn the_cost_sums_each_kind_of_token_at_its_price() {
        let prices = prices(
            r#"{"claude-opus-5-5": {"input": 5, "output": 25, "cache_read": 0.5, "cache_write": 6.25},
                "claude-haiku-5-5": {"input": 1, "output": 5, "cache_read": 0.1, "cache_write": 1.25}}"#,
        )
        .unwrap();
        let mut usage = Usage::default();
        let tokens = Tokens { input: 1_000_000, output: 100_000, cache_read: 2_000_000, cache_write: 200_000 };
        usage.by_model.insert("claude-opus-5-5".to_string(), tokens);
        assert_eq!(prices.cost(&usage), Some(Micros(5_000_000 + 2_500_000 + 1_000_000 + 1_250_000)));
        assert_eq!(prices.cost(&usage).unwrap().dollars(), "$9.75");

        usage.by_model.insert("claude-sonnet-5-5".to_string(), Tokens { input: 1, ..Tokens::default() });
        assert_eq!(prices.cost(&usage), None, "a model with no price gives no cost");
        assert_eq!(Prices::default().cost(&Usage::default()), Some(Micros(0)));
    }

    #[test]
    fn dollars_round_to_the_cent() {
        assert_eq!(Micros(4_104_999).dollars(), "$4.10");
        assert_eq!(Micros(4_105_000).dollars(), "$4.11");
        assert_eq!(Micros(0).dollars(), "$0.00");
    }
}
