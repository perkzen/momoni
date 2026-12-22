//! Closing prices from EODHD. Only ISINs and the owner's key are sent.
use super::Result;
use chrono::NaiveDate;
use momoni_core::investments::parse_micros;
use reqwest::blocking::Client;
use serde_json::Value;
use std::time::Duration;

pub const SETUP_URL: &str = "https://eodhd.com/cp/dashboard";
pub const KEY_REJECTED: &str = "EODHD did not accept this key. Copy it again from your dashboard.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub name: String,
    pub price: i64,
    pub date: NaiveDate,
}

/// Look up each ISIN with one request. `None` means no price in EUR. The first
/// failure ends the batch, because the next request would fail the same way.
pub fn quotes(key: &str, isins: &[String]) -> (Vec<(String, Option<Quote>)>, Result<()>) {
    // The key becomes part of the address, so never show a reqwest error.
    let client = match Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(_) => return (vec![], Err("Could not start HTTPS client.")),
    };
    collect(isins, |isin| {
        let response = client
            .get(format!("https://eodhd.com/api/search/{isin}"))
            .query(&[("api_token", key), ("fmt", "json"), ("limit", "100")])
            .send()
            .map_err(|_| "EODHD could not be reached. Showing the last known prices.")?;
        match response.status().as_u16() {
            200 => response
                .json()
                .map(Some)
                .map_err(|_| "Unexpected price data. Showing the last known prices."),
            404 => Ok(None),
            status => Err(refused(status)),
        }
    })
}

fn collect(
    isins: &[String],
    mut request: impl FnMut(&str) -> Result<Option<Value>>,
) -> (Vec<(String, Option<Quote>)>, Result<()>) {
    let mut found = vec![];
    for isin in isins {
        match request(isin) {
            Ok(body) => found.push((isin.clone(), body.and_then(|b| pick(isin, &b)))),
            Err(error) => return (found, Err(error)),
        }
    }
    (found, Ok(()))
}

fn refused(status: u16) -> &'static str {
    match status {
        401 => KEY_REJECTED,
        402 => "Today’s EODHD limit is used up. Prices continue tomorrow.",
        403 => "Your EODHD plan does not allow this. Type prices in instead.",
        429 => "Too many price requests. Try again in a minute.",
        _ => "EODHD could not answer. Showing the last known prices.",
    }
}

/// The newest close in EUR. Xetra first, so the exchange does not change daily.
fn pick(isin: &str, body: &Value) -> Option<Quote> {
    body.as_array()?
        .iter()
        .filter(|row| row["ISIN"] == isin && row["Currency"] == "EUR")
        .filter_map(|row| {
            let quote = Quote {
                name: row["Name"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(80)
                    .collect::<String>()
                    .trim()
                    .to_owned(),
                price: price(&row["previousClose"])?,
                date: row["previousCloseDate"].as_str()?.parse().ok()?,
            };
            let xetra = row["Exchange"] == "XETRA";
            Some((quote.date, xetra, row["isPrimary"] == true, quote))
        })
        .max_by_key(|(date, xetra, primary, _)| (*date, *xetra, *primary))
        .map(|(.., quote)| quote)
}

/// A JSON number prints as the shortest decimal that means the same value.
fn price(value: &Value) -> Option<i64> {
    let text = value.as_number()?.to_string();
    parse_micros(&text).or_else(|| {
        let exact = value.as_f64().filter(|n| *n > 0.)?;
        parse_micros(&format!("{exact:.6}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ISIN: &str = "IE00B4L5Y983";

    fn listing(exchange: &str, currency: &str, close: Value, date: &str) -> Value {
        json!({"Code": "TEST", "Exchange": exchange, "Name": "World ETF", "Type": "ETF",
            "Country": "Germany", "Currency": currency, "ISIN": ISIN, "isPrimary": false,
            "previousClose": close, "previousCloseDate": date})
    }

    #[test]
    fn picks_the_newest_close_in_eur() {
        let body = json!([
            listing("LSE", "USD", json!(120.5), "2026-12-21"),
            listing("AS", "EUR", json!(101.11), "2026-12-21"),
            listing("XETRA", "EUR", json!(101.255), "2026-12-21"),
            listing("F", "EUR", json!(99), "2026-12-18"),
        ]);
        let quote = pick(ISIN, &body).unwrap();
        assert_eq!(
            (quote.price, quote.name.as_str()),
            (101_255_000, "World ETF")
        );
        // An exchange that stopped trading it does not win.
        let stale = json!([
            listing("XETRA", "EUR", json!(5), "2025-01-01"),
            listing("AS", "EUR", json!(101.11), "2026-12-21"),
        ]);
        assert_eq!(pick(ISIN, &stale).unwrap().price, 101_110_000);
    }

    #[test]
    fn anything_unclear_is_not_a_price() {
        let mut other = listing("XETRA", "EUR", json!(5), "2026-12-21");
        other["ISIN"] = json!("US0378331005");
        for body in [
            json!([]),
            json!({"error": "x"}),
            json!([other]),
            json!([listing("LSE", "USD", json!(5), "2026-12-21")]),
            json!([listing("XETRA", "EUR", json!(0), "2026-12-21")]),
            json!([listing("XETRA", "EUR", json!(-5), "2026-12-21")]),
            json!([listing("XETRA", "EUR", json!("5"), "2026-12-21")]),
            json!([listing("XETRA", "EUR", Value::Null, "2026-12-21")]),
            json!([listing("XETRA", "EUR", json!(5), "today")]),
        ] {
            assert_eq!(pick(ISIN, &body), None, "{body}");
        }
        assert_eq!(price(&json!(12.123456789)), Some(12_123_457));
    }

    #[test]
    fn a_failure_keeps_earlier_prices_and_stops() {
        let isins = ["a", "b", "c", "d"].map(String::from);
        let mut asked = 0;
        let (found, result) = collect(&isins, |_| {
            asked += 1;
            match asked {
                1 => Ok(Some(json!([]))),
                2 => Ok(None),
                _ => Err(refused(402)),
            }
        });
        assert_eq!((found.len(), asked), (2, 3));
        assert!(result.unwrap_err().contains("limit"));
        assert_eq!(refused(401), KEY_REJECTED);
    }
}
