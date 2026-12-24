use super::Result;
use chrono::{Days, NaiveDate};
use momoni_core::{Activity, merchant, parse_eur};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const BOOKED: &str = "BOOK";
const PENDING: &str = "PDNG";
const INVALID: &str = "Unexpected transaction data. Previous history kept.";

fn text(v: &Value) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn iban(v: &Value) -> Option<String> {
    let iban = text(v)?
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    ((15..=34).contains(&iban.len()) && iban.bytes().all(|c| c.is_ascii_alphanumeric()))
        .then_some(iban)
}

pub(crate) fn iban_hash(v: &Value) -> Option<String> {
    use sha2::{Digest, Sha256};
    Some(format!("{:x}", Sha256::digest(iban(v)?.as_bytes())))
}

// Trade Republic never shares an account number with Momoni, so its German bank
// code (100 123 45) is the only proof that a transfer went there.
pub(crate) fn iban_bank(v: &Value) -> Option<String> {
    let iban = iban(v)?;
    (iban.len() == 22 && iban.starts_with("DE") && &iban[4..12] == "10012345")
        .then(|| "trade-republic".into())
}

fn parse(row: &Value, status: &str, from: NaiveDate, to: NaiveDate) -> Result<Option<Activity>> {
    if text(&row["status"]).ok_or(INVALID)? != status {
        return Ok(None);
    }
    let settled = status == BOOKED;
    let amount = &row["transaction_amount"];
    if text(&amount["currency"]).ok_or(INVALID)? != "EUR" {
        return Ok(None);
    }
    let date = ["booking_date", "transaction_date", "value_date"]
        .into_iter()
        .find_map(|k| text(&row[k])?.parse::<NaiveDate>().ok());
    // A pending payment may have no date yet, or the day it will be booked.
    let date = if settled {
        date.ok_or(INVALID)?
    } else {
        date.unwrap_or(to).min(to)
    };
    if date < from || date > to {
        return Ok(None);
    }
    let value = text(&amount["amount"])
        .and_then(parse_eur)
        .and_then(i64::checked_abs)
        .ok_or(INVALID)?;
    let (kind, cents, party) = match text(&row["credit_debit_indicator"]) {
        Some("DBIT") => ("Debit", -value, "creditor"),
        Some("CRDT") => ("Credit", value, "debtor"),
        _ => return Err(INVALID),
    };
    let notes = || {
        row["remittance_information"]
            .as_array()
            .into_iter()
            .flatten()
    };
    // OTP names the terminal of a pending card payment. A note can name the shop.
    let title = text(&row[party]["name"])
        .filter(|name| !merchant::is_card_payment(name))
        .or_else(|| notes().filter_map(text).find(|s| !merchant::is_nameless(s)))
        .or_else(|| text(&row[party]["name"]))
        .or_else(|| notes().find_map(text))
        .or_else(|| text(&row["bank_transaction_code"]["description"]))
        .unwrap_or(kind)
        .chars()
        .filter(|c| !c.is_control())
        .take(140)
        .collect();
    let id = text(&row["entry_reference"])
        .or_else(|| text(&row["transaction_id"]))
        .map(|s| format!("ref:{s}"))
        .unwrap_or_default();
    Ok(Some(Activity {
        mcc: row["merchant_category_code"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| row["merchant_category_code"].as_u64()?.try_into().ok()),
        counterparty: iban_hash(&row[format!("{party}_account")]["iban"]),
        counterparty_bank: iban_bank(&row[format!("{party}_account")]["iban"]),
        id,
        timestamp: date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp(),
        title,
        kind: kind.into(),
        cents,
        settled,
    }))
}

/// Booked payments, and those the bank still calls pending. A bank's own app can
/// show the latter as done, so leaving them out looks like a missing payment.
///
/// `all` asks for everything the bank has, which works right after an approval.
pub(super) fn fetch(
    uid: Uuid,
    to: NaiveDate,
    all: bool,
    mut request: impl FnMut(&str) -> Result<Value>,
) -> Result<Vec<Activity>> {
    let mut rows = list(uid, BOOKED, to, all, &mut request)?;
    // Not every bank shares these. That is no reason to lose the booked ones.
    for mut row in list(uid, PENDING, to, false, &mut request).unwrap_or_default() {
        // It can be booked between the two requests.
        if row.id.starts_with("ref:") && rows.iter().any(|r| r.id == row.id) {
            continue;
        }
        row.id.insert_str(0, "pending:");
        rows.push(row);
    }
    rows.sort_by_key(|r| (std::cmp::Reverse(r.timestamp), r.settled));
    Ok(rows)
}

/// A complete answer, or an error. Keep separate, identical purchases when the bank provides no reference.
fn list(
    uid: Uuid,
    status: &str,
    to: NaiveDate,
    all: bool,
    request: &mut impl FnMut(&str) -> Result<Value>,
) -> Result<Vec<Activity>> {
    let from = if all {
        NaiveDate::MIN
    } else {
        to - Days::new(89)
    };
    let most = if all { 1000 } else { 100 };
    let mut keys = HashSet::new();
    let mut cursor = None::<String>;
    let mut rows: Vec<Activity> = vec![];
    let mut refs = HashMap::<String, usize>::new();
    for _ in 0..most {
        let mut query =
            reqwest::Url::parse("https://api.enablebanking.com/").map_err(|_| INVALID)?;
        if all {
            query.query_pairs_mut().append_pair("strategy", "longest");
        } else {
            query
                .query_pairs_mut()
                .append_pair("date_from", &from.to_string())
                .append_pair("date_to", &to.to_string());
        }
        query
            .query_pairs_mut()
            .append_pair("transaction_status", status);
        if let Some(key) = &cursor {
            query.query_pairs_mut().append_pair("continuation_key", key);
        }
        let page = request(&format!(
            "accounts/{uid}/transactions?{}",
            query.query().ok_or(INVALID)?
        ))?;
        for entry in page["transactions"].as_array().ok_or(INVALID)? {
            let Some(mut item) = parse(entry, status, from, to)? else {
                continue;
            };
            if item.id.is_empty() {
                item.id = format!("row:{}", rows.len());
            } else if let Some(&index) = refs.get(&item.id) {
                if all && rows[index].timestamp != item.timestamp {
                    // Over the years a bank can use a reference again.
                    item.id = format!("{}:{}:{}", item.id, item.timestamp, item.cents);
                    if refs.insert(item.id.clone(), rows.len()).is_none() {
                        rows.push(item);
                    }
                    continue;
                }
                if rows[index] != item {
                    return Err("Conflicting transaction references. Previous history kept.");
                }
                continue;
            } else {
                refs.insert(item.id.clone(), rows.len());
            }
            rows.push(item);
        }
        match &page["continuation_key"] {
            Value::Null => break,
            Value::String(key) if key.is_empty() => break,
            Value::String(key) if keys.insert(key.clone()) && keys.len() < most => {
                cursor = Some(key.clone())
            }
            _ => return Err("Incomplete transaction history. Previous history kept."),
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn date() -> NaiveDate {
        "2026-12-21".parse().unwrap()
    }
    fn debit() -> Value {
        json!({"booking_date":"2026-12-20","credit_debit_indicator":"DBIT","status":"BOOK","transaction_amount":{"amount":"12.34","currency":"EUR"},"creditor":{"name":"Cafe"}})
    }
    #[test]
    fn inr_deposits_match_the_published_account() {
        let hash = iban_hash(&serde_json::json!("SI56 0451 5000 2425 702"));
        assert_eq!(hash.as_deref(), Some(momoni_core::investments::INR_ACCOUNT));
    }

    #[test]
    fn pages_and_signs() {
        let mut a = debit();
        a["entry_reference"] = json!("1");
        let mut b = debit();
        b["credit_debit_indicator"] = json!("CRDT");
        b["remittance_information"] = json!(["Refund"]);
        let mut pages = 0;
        let rows = fetch(Uuid::nil(), date(), false, |url| {
            assert!(url.contains("date_from=2026-09-23"));
            if url.contains("transaction_status=PDNG") {
                return Err("Not shared.");
            }
            pages += 1;
            if pages == 1 {
                Ok(json!({"transactions":[a],"continuation_key":"a&b+"}))
            } else {
                assert!(url.contains("continuation_key=a%26b%2B"));
                Ok(json!({"transactions":[a,b,b]}))
            }
        })
        .unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[0].title.as_str(), rows[0].cents), ("Cafe", -1234));
        assert_eq!((rows[1].title.as_str(), rows[1].cents), ("Refund", 1234));
        assert_ne!(rows[1].id, rows[2].id);
    }
    #[test]
    fn keeps_the_other_bank_but_not_its_account_number() {
        for (iban, bank) in [
            ("DE00 1001 2345 0000 0000 00", Some("trade-republic")),
            ("DE00 1001 2346 0000 0000 00", None),
            ("LT00 1001 2345 0000 0000", None),
        ] {
            let mut row = debit();
            row["creditor_account"] = json!({ "iban": iban });
            let parsed = parse(&row, BOOKED, date() - Days::new(9), date())
                .unwrap()
                .unwrap();
            assert_eq!(parsed.counterparty_bank.as_deref(), bank);
            assert!(!format!("{parsed:?}").contains("10012345"));
        }
    }
    #[test]
    fn no_partial_snapshot() {
        let page = json!({"transactions":[debit()],"continuation_key":"loop"});
        assert!(fetch(Uuid::nil(), date(), false, |_| Ok(page.clone())).is_err());
        assert!(
            fetch(Uuid::nil(), date(), false, |_| Ok(
                json!({"transactions":[{"status":"BOOK"}]})
            ))
            .is_err()
        );
        let mut pending = debit();
        pending["status"] = json!("PDNG");
        let mut usd = debit();
        usd["transaction_amount"]["currency"] = json!("USD");
        let booked = |url: &str| {
            assert!(url.contains("transaction_status=BOOK"));
            Ok(json!({"transactions":[pending,usd]}))
        };
        assert!(
            list(Uuid::nil(), BOOKED, date(), false, &mut { booked })
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_full_history_has_no_first_day() {
        let row = |id: &str, day: &str| {
            let mut row = debit();
            row["entry_reference"] = json!(id);
            row["booking_date"] = json!(day);
            row
        };
        let mut pages = 0;
        let rows = fetch(Uuid::nil(), date(), true, |url| {
            if url.contains("transaction_status=PDNG") {
                assert!(url.contains("date_from=2026-09-23"));
                return Ok(json!({"transactions":[]}));
            }
            assert!(url.contains("strategy=longest") && !url.contains("date_"));
            pages += 1;
            Ok(match pages {
                // An empty page is not the end.
                1 => json!({"transactions":[],"continuation_key":"a"}),
                2 => json!({"transactions":[row("1", "2023-01-05")],"continuation_key":"b"}),
                // The reference of 2023 again, once per page.
                3 => json!({"transactions":[row("1", "2026-12-20")],"continuation_key":"c"}),
                _ => json!({"transactions":[row("1", "2026-12-20"), row("2", "2026-12-21")]}),
            })
        })
        .unwrap();
        let ids: std::collections::HashSet<_> = rows.iter().map(|r| &r.id).collect();
        assert_eq!((rows.len(), ids.len()), (3, 3));
        assert!(fetch(Uuid::nil(), date(), true, |_| Err("Limit.")).is_err());
    }

    #[test]
    fn a_note_names_the_shop_behind_a_terminal() {
        for (name, note, title) in [
            ("POS terminal", "NAKUP HOFER 12", "NAKUP HOFER 12"),
            ("POS terminal", "NAKUP 23.12.2026", "POS terminal"),
            ("Cafe", "NAKUP HOFER 12", "Cafe"),
        ] {
            let mut row = debit();
            row["creditor"] = json!({ "name": name });
            row["remittance_information"] = json!([note]);
            let parsed = parse(&row, BOOKED, date() - Days::new(9), date()).unwrap();
            assert_eq!(parsed.unwrap().title, title);
        }
    }

    #[test]
    fn pending_payments_join_the_booked_ones_once() {
        let row = |status: &str, id: &str, day: Option<&str>| {
            let mut row = debit();
            row["status"] = json!(status);
            row["entry_reference"] = json!(id);
            row["booking_date"] = json!(day);
            row
        };
        let rows = fetch(Uuid::nil(), date(), false, |url| {
            Ok(if url.contains("transaction_status=PDNG") {
                json!({"transactions":[
                    row("PDNG", "1", Some("2026-12-20")),
                    row("PDNG", "2", Some("2026-12-23")),
                    row("PDNG", "3", None),
                ]})
            } else {
                json!({"transactions":[row("BOOK", "1", Some("2026-12-21"))]})
            })
        })
        .unwrap();
        let seen: Vec<_> = rows.iter().map(|r| (r.id.as_str(), r.settled)).collect();
        // The first was booked meanwhile. No date, or a later one, means today.
        assert_eq!(
            seen,
            [
                ("pending:ref:2", false),
                ("pending:ref:3", false),
                ("ref:1", true)
            ]
        );
        assert!(rows.iter().all(|r| r.timestamp == rows[0].timestamp));
    }
}
