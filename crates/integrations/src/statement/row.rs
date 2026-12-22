//! One transaction: which words belong to it and what it means.
use super::{Columns, Problem, Word, money, unreadable};
use crate::enable_banking::{iban_bank, iban_hash};
use chrono::NaiveDate;
use momoni_core::Activity;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// English, German, Italian and Spanish month names, with or without a dot.
fn month(name: &str) -> Option<u32> {
    const STARTS: [&str; 12] = [
        "jan|ene|gen",
        "feb",
        "mar|mär|mrz",
        "apr|abr",
        "may|mai|mag",
        "jun|giu",
        "jul|lug",
        "aug|ago",
        "sep|set",
        "oct|okt|ott",
        "nov",
        "dec|dez|dic",
    ];
    let name = name.to_lowercase();
    let start = name.chars().take(3).collect::<String>();
    let index = STARTS
        .iter()
        .position(|s| s.split('|').any(|s| s == start))?;
    name.trim_end_matches('.')
        .chars()
        .all(char::is_alphabetic)
        .then_some(index as u32 + 1)
}

fn date(words: &[&str]) -> Option<NaiveDate> {
    let [day, name, year] = words else {
        return None;
    };
    (year.len() == 4).then_some(())?;
    let day = day.trim_end_matches('.').parse().ok()?;
    NaiveDate::from_ymd_opt(year.parse().ok()?, month(name)?, day)
}

/// `01 Dec 2026 - 31 Dec 2026`, anywhere on the line.
pub(super) fn period(line: &[Word]) -> Option<(NaiveDate, NaiveDate)> {
    let words = line.iter().map(|w| w.text.as_str()).collect::<Vec<_>>();
    words.windows(7).find_map(|w| {
        let (from, to) = (date(&w[..3])?, date(&w[4..])?);
        (matches!(w[3], "-" | "–") && from <= to).then_some((from, to))
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Card,
    Transfer,
    DirectDebit,
    Trade,
    Interest,
    Dividend,
    Reward,
    Tax,
    Fee,
}

/// The statement names the type in the customer's language. An unknown one
/// stops the import, because a guess could count an investment as spending.
fn kind(name: &str) -> Option<Kind> {
    let name = name.to_lowercase();
    [
        (
            Kind::DirectDebit,
            "lastschrift|direct debit|addebito|domiciliación",
        ),
        (Kind::Card, "karte|card|carta|tarjeta"),
        (
            Kind::Transfer,
            "überweisung|transfer|bonifico|transferencia|deposit|withdrawal",
        ),
        (
            Kind::Trade,
            "handel|trade|trading|commercio|comercio|ausführung",
        ),
        (Kind::Interest, "zins|interes"),
        (
            Kind::Dividend,
            "ertrag|erträge|earning|dividend|proventi|rendimi",
        ),
        (
            Kind::Reward,
            "bonus|prämie|reward|premio|recompensa|referral|empfehlung|saveback",
        ),
        (Kind::Tax, "steuer|tax|tasse|impost|impuesto"),
        (Kind::Fee, "gebühr|fee|commission|comisi"),
    ]
    .into_iter()
    .find_map(|(kind, words)| words.split('|').any(|w| name.contains(w)).then_some(kind))
}

/// An account number or ISIN. Neither belongs in a title.
fn code(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    word.len() >= 12
        && word.is_ascii()
        && word.bytes().all(|c| c.is_ascii_alphanumeric())
        && word.bytes().filter(u8::is_ascii_digit).count() >= 6
        && word.as_bytes()[..2].iter().all(u8::is_ascii_alphabetic)
}

fn after<'a>(text: &'a str, starts: &[&str]) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    let start = starts.iter().find(|s| lower.starts_with(**s))?;
    Some(&text[start.len()..])
}

fn plain(text: &str) -> String {
    text.split_whitespace()
        .filter(|w| !code(w))
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(140)
        .collect()
}

fn activity(kind: Kind, text: &str, cents: i64) -> Activity {
    let mut row = Activity {
        cents,
        settled: true,
        ..Default::default()
    };
    let (kind, title) = match kind {
        Kind::Card if cents < 0 => ("Purchase", plain(text)),
        Kind::Card => ("Refund", plain(text)),
        Kind::Transfer | Kind::DirectDebit => {
            let side = if cents < 0 { "Debit" } else { "Credit" };
            let name = after(
                text,
                &[
                    "incoming transfer from ",
                    "outgoing transfer for ",
                    "outgoing transfer to ",
                    "sepa direct debit transfer to ",
                ],
            );
            let iban = text.split_whitespace().rfind(|w| code(w));
            let iban = json!(iban.map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())));
            let name = name.map(plain).filter(|s| !s.is_empty());
            let lower = text.to_lowercase();
            if let Some(name) = name {
                row.counterparty = iban_hash(&iban);
                row.counterparty_bank = iban_bank(&iban);
                (side, name)
            } else if ["payout to transit", "top up", "accepted", "akzeptiert"]
                .iter()
                .any(|s| lower.contains(s))
            {
                // Money from or to the owner's own account at another bank.
                (
                    "Move",
                    if cents < 0 { "Withdrawal" } else { "Deposit" }.into(),
                )
            } else {
                (side, plain(text))
            }
        }
        Kind::Trade => {
            let asset = after(
                text,
                &["savings plan execution ", "buy trade ", "sell trade "],
            )
            .unwrap_or(text);
            let asset = asset.split(", quantity:").next().unwrap_or(asset);
            ("Trade", plain(asset))
        }
        Kind::Interest => ("Interest", "Interest".into()),
        Kind::Dividend => ("Dividend", "Dividend".into()),
        Kind::Reward if text.to_lowercase().contains("saveback") => ("Reward", "Saveback".into()),
        Kind::Reward => ("Reward", plain(text)),
        Kind::Tax => ("Tax", "Taxes on investments".into()),
        Kind::Fee => ("Fee", plain(text)),
    };
    row.kind = kind.into();
    row.title = if title.is_empty() { kind.into() } else { title };
    row
}

/// Two lines can overlap in height, so the reading order puts them in order.
fn text<'a>(cell: &[&'a Word]) -> Vec<&'a str> {
    let mut cell = cell.to_vec();
    cell.sort_by_key(|w| w.order);
    cell.iter().map(|w| w.text.as_str()).collect()
}

struct Cells<'a> {
    date: Vec<&'a Word>,
    kind: Vec<&'a Word>,
    description: Vec<&'a Word>,
}

/// Cells wrap over several lines and sit in the middle of their row, so a row
/// reaches as far below its amounts as above them.
fn cells<'a>(words: &[&'a Word], columns: &Columns, anchors: &[f64]) -> Option<Vec<Cells<'a>>> {
    let text = words
        .iter()
        .filter(|w| w.x < columns.amounts - 2. && money(&w.text).is_none())
        .copied()
        .collect::<Vec<_>>();
    let mut heights = text.iter().map(|w| w.height).collect::<Vec<_>>();
    heights.sort_by(f64::total_cmp);
    let height = heights.get(heights.len() / 2).copied().unwrap_or(0.);
    let mut next = 0;
    anchors
        .iter()
        .map(|&y| {
            let bottom = 2. * y - text.get(next)?.y;
            let mut row = Cells {
                date: vec![],
                kind: vec![],
                description: vec![],
            };
            let mut last = f64::MIN;
            while let Some(word) = text.get(next).filter(|w| w.y < bottom + height * 0.5) {
                let cell = if word.x < columns.kind - 2. {
                    &mut row.date
                } else if word.x < columns.description - 2. {
                    &mut row.kind
                } else {
                    &mut row.description
                };
                cell.push(word);
                last = last.max(word.y);
                next += 1;
            }
            // Anything else is a layout this does not know.
            ((last - bottom).abs() <= height).then_some(row)
        })
        .collect()
}

pub(super) fn read(
    words: &[&Word],
    columns: &Columns,
    anchors: &[f64],
    signed: &[i64],
    (from, to): (NaiveDate, NaiveDate),
) -> Result<Vec<Activity>, Problem> {
    let Some(rows) = cells(words, columns, anchors) else {
        return unreadable("The layout is new.");
    };
    rows.iter()
        .zip(signed)
        .map(|(cells, &cents)| {
            let Some(date) = date(&text(&cells.date)).filter(|d| (from..=to).contains(d)) else {
                return unreadable("The payment dates could not be read.");
            };
            let name = text(&cells.kind).join(" ");
            let Some(kind) = kind(&name) else {
                let name = name.chars().take(40).collect::<String>();
                return unreadable(&format!("“{name}” is a new kind of payment."));
            };
            let text = text(&cells.description).join(" ");
            let mut row = activity(kind, &text, cents);
            row.timestamp = date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp();
            let same = text.to_lowercase();
            let same = same.chars().filter(|c| c.is_alphanumeric());
            row.id = format!("{date}|{cents}|{}", same.collect::<String>());
            Ok(row)
        })
        .collect()
}

/// Turn the raw text of each row into an id without keeping that text. Equal
/// payments on one day are counted, so another statement that covers the same
/// day gives them the same ids in any order.
pub(super) fn number(rows: &mut [Activity]) {
    let mut seen = HashMap::<String, usize>::new();
    for row in rows {
        let hash = format!("{:x}", Sha256::digest(row.id.as_bytes()));
        let count = seen.entry(hash.clone()).or_default();
        row.id = format!("statement:{}:{count}", &hash[..32]);
        *count += 1;
    }
}
