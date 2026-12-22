//! The OTP INR: what is in it, and the only changes an assistant can make.
use super::answers::{date, eur};
use chrono::NaiveDate;
use momoni_core::investments::{micros, parse_amount, parse_isin, parse_micros};
use momoni_services::{Finance, investments::Shown};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, JsonSchema)]
pub struct Inr {
    /// False when the owner does not follow an INR in Momoni.
    tracking: bool,
    currency: &'static str,
    /// Holdings at their last known price plus cash.
    value: String,
    /// Deposits minus withdrawals.
    paid_in: String,
    gain: String,
    cash: String,
    holdings: Vec<Held>,
    /// Everything the figures are worked out from, newest first.
    entries: Vec<Entry>,
}

#[derive(Serialize, JsonSchema)]
struct Held {
    isin: String,
    name: String,
    units: String,
    /// Purchase cost of the units still held, with fees.
    cost: String,
    price: String,
    price_date: NaiveDate,
    value: String,
}

#[derive(Serialize, JsonSchema)]
pub struct Entry {
    /// Pass this to `remove_inr_entry`.
    id: String,
    date: NaiveDate,
    /// Buy, Sell, Deposit, Withdrawal, Dividend, Fee or Correction.
    kind: &'static str,
    /// Change in cash, including a trade fee.
    amount: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    units: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<String>,
    /// Found in bank activity, rather than added by the owner or an assistant.
    from_bank: bool,
}

#[derive(Clone, Copy)]
enum Row {
    Trade(i64),
    Cash(i64),
}

/// The date is part of the id. SQLite can give a number out again, and an old
/// id must not remove a newer entry.
fn entries(finance: &Finance) -> Vec<(Row, Entry)> {
    let data = finance.investments();
    let trades = data.trades.iter().map(|t| {
        let entry = Entry {
            id: format!("trade-{}-{}", t.id, t.date),
            date: t.date,
            kind: if t.units < 0 { "Sell" } else { "Buy" },
            amount: eur(-t.amount() - i128::from(t.fee)),
            isin: Some(t.isin.clone()),
            units: Some(micros(t.units.abs())),
            price: Some(micros(t.price)),
            from_bank: false,
        };
        (Row::Trade(t.id), entry)
    });
    let cash = data.cash.iter().map(|c| {
        let entry = Entry {
            id: format!("cash-{}-{}", c.id, c.date),
            date: c.date,
            kind: c.kind.name(),
            amount: eur(c.cents),
            isin: None,
            units: None,
            price: None,
            from_bank: c.detected,
        };
        (Row::Cash(c.id), entry)
    });
    let mut rows: Vec<_> = trades.chain(cash).collect();
    rows.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.date));
    rows
}

pub fn inr(finance: &Finance) -> Inr {
    let data = finance.investments();
    let p = data.portfolio();
    Inr {
        tracking: data.tracking,
        currency: "EUR",
        value: eur(p.value),
        paid_in: eur(p.paid_in),
        gain: eur(p.gain()),
        cash: eur(p.cash),
        holdings: p
            .holdings
            .into_iter()
            .map(|h| Held {
                isin: h.isin,
                name: h.name,
                units: micros(h.units),
                cost: eur(h.cost),
                price: micros(h.price),
                price_date: h.priced,
                value: eur(h.value),
            })
            .collect(),
        entries: entries(finance).into_iter().map(|(_, e)| e).collect(),
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InrUpdate {
    /// Every holding OTP shows. One that is left out stays as it is.
    #[serde(default)]
    holdings: Vec<NewHolding>,
    /// Uninvested cash OTP shows, such as "120.50".
    cash: Option<String>,
    /// Where a difference in cash comes from. `deposit` is money the owner paid in or took out.
    /// `correction` is anything else, such as dividends and fees, and counts as gain or loss.
    /// Defaults to `deposit` before the first trade and to `correction` after it. New deposits
    /// from a connected bank are added by Momoni itself, so do not add them here.
    cash_difference: Option<Difference>,
    /// The day OTP showed this, as YYYY-MM-DD. Defaults to today.
    date: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Difference {
    Deposit,
    Correction,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NewHolding {
    /// The 12-character ISIN. Never guess it from the name.
    isin: String,
    name: Option<String>,
    /// All units held now, not only new ones. "0" when everything was sold.
    units: String,
    /// Average purchase price per unit in EUR. Needed for units that are new to Momoni.
    average_price: Option<String>,
    /// Current price per unit in EUR.
    price: Option<String>,
}

fn price(text: &Option<String>) -> Result<Option<i64>, String> {
    text.as_deref()
        .map(|t| parse_micros(t).ok_or(format!("“{t}” is not a price. Use a form like 84.25.")))
        .transpose()
}

pub fn update(finance: &mut Finance, new: InrUpdate, today: NaiveDate) -> Result<Inr, String> {
    if new.holdings.is_empty() && new.cash.is_none() {
        return Err("Pass the holdings, the cash or both.".into());
    }
    let mut shown = vec![];
    for h in new.holdings {
        let units = match h.units.trim() {
            "0" => 0,
            text => parse_micros(text).ok_or(format!(
                "“{text}” is not a number of units. Use a form like 2.5."
            ))?,
        };
        shown.push(Shown {
            isin: parse_isin(&h.isin).ok_or(format!("“{}” is not a valid ISIN.", h.isin))?,
            name: h
                .name
                .map(|name| name.trim().chars().take(80).collect::<String>())
                .filter(|name| !name.is_empty()),
            units,
            average: price(&h.average_price)?,
            price: price(&h.price)?,
        });
    }
    let cash = new
        .cash
        .map(|t| parse_amount(&t).ok_or(format!("“{t}” is not an amount. Use a form like 120.50.")))
        .transpose()?;
    let paid_in = new
        .cash_difference
        .map(|d| matches!(d, Difference::Deposit));
    let day = date(&new.date)?.unwrap_or(today);
    finance.match_investments(&shown, cash, paid_in, day, today)?;
    Ok(inr(finance))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntryId {
    /// The `id` of an entry from `inr`.
    id: String,
}

#[derive(Serialize, JsonSchema)]
pub struct Removed {
    removed: Entry,
    /// The INR without it.
    inr: Inr,
}

pub fn remove(finance: &mut Finance, wanted: &EntryId) -> Result<Removed, String> {
    let (row, removed) = entries(finance)
        .into_iter()
        .find(|(_, entry)| entry.id == wanted.id)
        .ok_or("No entry has this id. Read `inr` again.")?;
    match row {
        Row::Trade(id) => finance.remove_trade(id)?,
        Row::Cash(id) => finance.remove_cash(id)?,
    }
    Ok(Removed {
        removed,
        inr: inr(finance),
    })
}

#[derive(Serialize, JsonSchema)]
pub struct Deleted {
    /// What was deleted, so the owner can still have it added again.
    deleted: Inr,
}

pub fn delete(finance: &mut Finance) -> Result<Deleted, String> {
    let deleted = inr(finance);
    finance.delete_investments()?;
    Ok(Deleted { deleted })
}
