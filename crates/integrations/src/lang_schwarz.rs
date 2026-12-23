//! Prices from Lang & Schwarz, the exchange that Trade Republic trades on. It
//! needs no key, answers in EUR and finds an investment by its ISIN. These are
//! the addresses its own website uses, so they can change without notice.
use super::Result;
use chrono::{DateTime, Datelike, NaiveDate, Weekday};
use momoni_core::investments::parse_micros;
use reqwest::blocking::Client;
use serde_json::Value;
use std::time::Duration;

const HOST: &str = "https://www.ls-tc.de/_rpc/json";
const UNREADABLE: &str = "Unexpected price data. Showing the last known prices.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    /// What Lang & Schwarz calls this investment, to ask for it next time.
    pub id: i64,
    pub name: String,
    /// Millionths of a euro, between what buyers and sellers offer.
    pub price: i64,
    /// Seconds since 1970.
    pub at: i64,
}

/// An ISIN, and its number and name once they are known.
pub type Wanted = (String, Option<(i64, String)>);

/// `None` means that there is no price for this ISIN. The first failure ends
/// the batch, because the next request would fail the same way.
pub fn quotes(wanted: &[Wanted]) -> (Vec<(String, Option<Quote>)>, Result<()>) {
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build();
    let Ok(client) = client else {
        return (vec![], Err("Could not start HTTPS client."));
    };
    collect(wanted, |path| {
        let response = client
            .get(format!("{HOST}{path}"))
            .send()
            .map_err(|_| "Lang & Schwarz could not be reached. Showing the last known prices.")?;
        match response.status().as_u16() {
            200 => response.json().map_err(|_| UNREADABLE),
            403 | 429 => Err("Lang & Schwarz asked for a pause. Showing the last known prices."),
            _ => Err("Lang & Schwarz could not answer. Showing the last known prices."),
        }
    })
}

fn collect(
    wanted: &[Wanted],
    mut ask: impl FnMut(&str) -> Result<Value>,
) -> (Vec<(String, Option<Quote>)>, Result<()>) {
    let mut found = vec![];
    for (isin, known) in wanted {
        match quote(isin, known.clone(), &mut ask) {
            Ok(quote) => found.push((isin.clone(), quote)),
            Err(error) => return (found, Err(error)),
        }
    }
    (found, Ok(()))
}

fn quote(
    isin: &str,
    known: Option<(i64, String)>,
    ask: &mut impl FnMut(&str) -> Result<Value>,
) -> Result<Option<Quote>> {
    let known = match known {
        Some(known) => Some(known),
        None => {
            let path = format!("/.lstc/instrument/search/main?q={isin}&localeId=2");
            instrument(isin, &ask(&path)?)?
        }
    };
    let Some((id, name)) = known else {
        return Ok(None);
    };
    // Today has a price for every minute. Without trading there are only days.
    for series in ["intraday", "history"] {
        let body = ask(&format!(
            "/instrument/chart/dataForInstrument?container=chart1&instrumentId={id}&marketId=1&quotetype=mid&series={series}&localeId=2"
        ))?;
        // A number that now means something else must not price this one.
        if body["info"]["isin"] != isin {
            return Ok(None);
        }
        let rows = body["series"][series]["data"].as_array();
        if let Some(row) = rows.ok_or(UNREADABLE)?.last() {
            let (at, price) = point(row).ok_or(UNREADABLE)?;
            return Ok(Some(Quote {
                id,
                name,
                price,
                at,
            }));
        }
    }
    Ok(None)
}

/// The search also finds certificates on a share, so compare the ISIN.
fn instrument(isin: &str, body: &Value) -> Result<Option<(i64, String)>> {
    let rows = body.as_array().ok_or(UNREADABLE)?;
    let Some(row) = rows.iter().find(|row| row["isin"] == isin) else {
        return Ok(None);
    };
    let id = row["instrumentId"].as_i64().ok_or(UNREADABLE)?;
    let name = row["displayname"].as_str().unwrap_or_default();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.chars().filter(|c| !c.is_control()).take(80);
    Ok(Some((id, name.collect())))
}

fn point(row: &Value) -> Option<(i64, i64)> {
    let at = berlin(row[0].as_i64()? / 1000)?;
    // A JSON number prints as the shortest decimal that means the same value.
    let text = row[1].as_number()?.to_string();
    let price = parse_micros(&text).or_else(|| {
        let exact = row[1].as_f64().filter(|n| *n > 0.)?;
        parse_micros(&format!("{exact:.6}"))
    })?;
    Some((at, price))
}

/// Their times are the clock in Berlin, written as if it were UTC. Nobody
/// trades in the night when that clock changes, so the day is enough.
fn berlin(clock: i64) -> Option<i64> {
    let day = DateTime::from_timestamp(clock, 0)?.date_naive();
    let last_sunday = |month| {
        let end = NaiveDate::from_ymd_opt(day.year(), month, 31)?;
        Some(end.week(Weekday::Sun).first_day())
    };
    let summer = (last_sunday(3)?..last_sunday(10)?).contains(&day);
    Some(clock - if summer { 7200 } else { 3600 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ISIN: &str = "IE00B4L5Y983";

    fn search(isin: &str) -> Value {
        json!([
            {"displayname": "CERTIFICATE", "isin": "DE000TEST001", "instrumentId": 1},
            {"displayname": "WORLD ETF      DL-,001", "isin": isin, "instrumentId": 7},
        ])
    }
    fn chart(series: &str, rows: Value) -> Value {
        json!({"info": {"isin": ISIN}, "series": {series: {"data": rows}}})
    }
    fn wanted(isins: &[&str]) -> Vec<Wanted> {
        isins.iter().map(|isin| (isin.to_string(), None)).collect()
    }

    #[test]
    fn reads_the_last_price_and_asks_by_number_the_next_time() {
        let mut asked = vec![];
        let mut answer = |path: &str| {
            asked.push(path.to_owned());
            Ok(match path.contains("/search/") {
                true => search(ISIN),
                false => chart(
                    "intraday",
                    json!([
                        [1_798_009_980_000i64, 125.21],
                        [1_798_018_800_000i64, 101.255]
                    ]),
                ),
            })
        };
        let (found, result) = collect(&wanted(&[ISIN]), &mut answer);
        let quote = found[0].1.clone().unwrap();
        assert!(result.is_ok());
        // 09:40 in Berlin is 08:40 UTC.
        assert_eq!((quote.price, quote.at), (101_255_000, 1_798_015_200));
        assert_eq!((quote.id, &*quote.name), (7, "WORLD ETF DL-,001"));
        let known = [(ISIN.to_owned(), Some((quote.id, quote.name.clone())))];
        assert_eq!(collect(&known, &mut answer).0[0].1, Some(quote));
        assert_eq!(asked.len(), 3);
        assert!(asked[0].contains(ISIN) && asked[2].contains("instrumentId=7&"));
    }

    #[test]
    fn a_day_without_trading_uses_the_last_close() {
        let (found, _) = collect(&wanted(&[ISIN]), |path| {
            Ok(if path.contains("/search/") {
                search(ISIN)
            } else if path.contains("intraday") {
                chart("intraday", json!([]))
            } else {
                chart("history", json!([[1_797_897_600_000i64, 99]]))
            })
        });
        assert_eq!(found[0].1.as_ref().unwrap().price, 99_000_000);
    }

    #[test]
    fn anything_unclear_is_not_a_price() {
        let other = || search("US0378331005");
        let (found, result) = collect(&wanted(&[ISIN]), |_| Ok(other()));
        assert_eq!((found, result), (vec![(ISIN.into(), None)], Ok(())));
        // The number belongs to another investment now.
        let known = [(ISIN.to_owned(), Some((7, String::new())))];
        let mut moved = chart("intraday", json!([[1_798_018_800_000i64, 5]]));
        moved["info"]["isin"] = json!("US0378331005");
        assert_eq!(collect(&known, |_| Ok(moved.clone())).0[0].1, None);
        for price in [json!(0), json!(-5), json!("5"), Value::Null] {
            let body = chart("intraday", json!([[1_798_018_800_000i64, price]]));
            let (found, result) = collect(&known, |_| Ok(body.clone()));
            assert!(found.is_empty() && result.is_err(), "{body}");
        }
        assert!(collect(&known, |_| Ok(json!({}))).0[0].1.is_none());
        assert_eq!(point(&json!([0, 12.123456789])).unwrap().1, 12_123_457);
    }

    #[test]
    fn a_failure_keeps_earlier_prices_and_stops() {
        let mut asked = 0;
        let (found, result) = collect(&wanted(&["a", "b", "c"]), |_| {
            asked += 1;
            if asked == 1 {
                Ok(json!([]))
            } else {
                Err("pause")
            }
        });
        assert_eq!((found.len(), asked, result), (1, 2, Err("pause")));
    }

    #[test]
    fn the_clock_in_berlin_changes_with_summer() {
        let clock = |text: &str| {
            let time = format!("{text}T12:00:00Z").parse::<DateTime<chrono::Utc>>();
            let clock = time.unwrap().timestamp();
            (clock - berlin(clock).unwrap()) / 3600
        };
        let days = ["2026-03-28", "2026-03-29", "2026-10-24", "2026-10-25"];
        assert_eq!(days.map(clock), [1, 2, 2, 1]);
        assert_eq!(clock("2027-03-28"), 2);
    }

    #[test]
    #[ignore = "asks Lang & Schwarz for the price of a well-known share"]
    fn the_real_service_answers() {
        let (found, result) = quotes(&wanted(&["US0378331005"]));
        assert_eq!(result, Ok(()));
        let quote = found[0].1.as_ref().unwrap();
        let age = chrono::Utc::now().timestamp() - quote.at;
        assert!(quote.name.to_uppercase().contains("APPLE") && (-600..5 * 86_400).contains(&age));
    }
}
