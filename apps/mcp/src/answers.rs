//! The answers, built from the same reports the app shows. Hidden accounts,
//! account hashes and bank references are never included.
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, SecondsFormat, Utc};
use momoni_core::insights::{CATEGORIES, Entry, Kind, Summary, pretty, ranked};
use momoni_core::investments::{INR, INR_NAME};
use momoni_services::{BANKS, Finance};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const PAGE: usize = 50;
const MOST: usize = 200;
const MERCHANTS: usize = 20;

/// Exact decimals as text. A float could change a cent.
pub(crate) fn eur(cents: impl Into<i128>) -> String {
    let cents = cents.into();
    let sign = if cents < 0 { "-" } else { "" };
    let n = cents.unsigned_abs();
    format!("{sign}{}.{:02}", n / 100, n % 100)
}

fn bank(id: &str) -> String {
    if id == INR {
        return INR_NAME.into();
    }
    let known = BANKS.iter().find(|b| b.id == id);
    known.map_or(id, |b| b.name).to_owned()
}

pub(crate) fn date(value: &Option<String>) -> Result<Option<NaiveDate>, String> {
    value
        .as_deref()
        .map(|v| {
            v.parse()
                .map_err(|_| format!("“{v}” is not a date. Use YYYY-MM-DD."))
        })
        .transpose()
}

pub(crate) fn ordered(from: Option<NaiveDate>, to: Option<NaiveDate>) -> Result<(), String> {
    match (from, to) {
        (Some(from), Some(to)) if from > to => Err("`from` is after `to`.".into()),
        _ => Ok(()),
    }
}

/// Where a page that starts at `offset` ends.
pub(crate) fn page_end(limit: Option<usize>, offset: usize) -> usize {
    offset.saturating_add(limit.unwrap_or(PAGE).clamp(1, MOST))
}

/// A moment on the clock of this Mac.
pub(crate) fn moment(time: DateTime<Utc>) -> String {
    time.with_timezone(&Local)
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

#[derive(Serialize, JsonSchema)]
pub struct Accounts {
    /// Total of every listed account. Null when a balance is missing.
    total: Option<String>,
    currency: &'static str,
    accounts: Vec<Account>,
}

#[derive(Serialize, JsonSchema)]
struct Account {
    bank: &'static str,
    name: String,
    balance: Option<String>,
    /// Booked balances leave out pending payments. Available balances include them.
    /// Calculated balances are the sum of all imported payments.
    balance_type: Option<String>,
    /// When Momoni last read this balance from the bank or imported it.
    updated_at: Option<String>,
}

pub fn accounts(finance: &Finance) -> Accounts {
    let accounts = finance
        .connections()
        .iter()
        .zip(BANKS)
        .flat_map(|(link, bank)| link.accounts.iter().map(move |a| (a, bank.name)))
        .filter(|(a, _)| !a.hidden)
        .map(|(a, bank)| Account {
            bank,
            name: a.label.clone(),
            balance: a.balance.as_ref().map(|b| eur(b.cents)),
            balance_type: a.balance.as_ref().map(|b| b.kind.clone()),
            updated_at: a
                .updated_at
                .and_then(|time| DateTime::from_timestamp(time, 0))
                .map(moment),
        })
        .collect();
    Accounts {
        total: finance.total_cents().map(eur),
        currency: "EUR",
        accounts,
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    In,
    Out,
    #[default]
    Any,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TransactionQuery {
    /// First day, as YYYY-MM-DD.
    from: Option<String>,
    /// Last day, as YYYY-MM-DD.
    to: Option<String>,
    /// Text in the merchant or person's name. Upper and lower case match.
    search: Option<String>,
    /// One of: Groceries, Dining, Transport, Fuel, Shopping, Bills, Taxes, Subscriptions, Travel,
    /// Health, Entertainment, Cash, People, Bank, Other, Transfer, Income, Refund.
    category: Option<String>,
    /// Bank name, such as Revolut or OTP banka.
    bank: Option<String>,
    /// Money in, money out or any.
    direction: Direction,
    /// How many to return. 50 unless set, at most 200.
    limit: Option<usize>,
    /// How many matches to skip. Use `next_offset` from the previous answer.
    offset: usize,
}

#[derive(Serialize, JsonSchema)]
pub struct Transactions {
    /// How many transactions match, including those on other pages.
    matches: usize,
    /// All matches added up. Money out is negative.
    net: String,
    transactions: Vec<Transaction>,
    /// Pass this as `offset` to read on. Null on the last page.
    next_offset: Option<usize>,
    /// The oldest saved transaction of any bank. Nothing before this day can be found. Other banks
    /// can start later.
    data_from: Option<NaiveDate>,
}

#[derive(Serialize, JsonSchema)]
struct Transaction {
    date: NaiveDate,
    name: String,
    /// Money out is negative.
    amount: String,
    category: String,
    /// What the bank calls the payment, such as Debit, Credit, Trade, Dividend or Interest.
    kind: String,
    bank: &'static str,
    account: String,
    /// False while the payment is pending.
    booked: bool,
    /// For a transfer between the owner's own accounts, as “from → to”.
    #[serde(skip_serializing_if = "Option::is_none")]
    transfer: Option<String>,
}

fn data_from(entries: &[Entry<'_>]) -> Option<NaiveDate> {
    entries.iter().map(|e| e.date).min()
}

pub fn transactions(finance: &Finance, query: &TransactionQuery) -> Result<Transactions, String> {
    let (from, to) = (date(&query.from)?, date(&query.to)?);
    ordered(from, to)?;
    let category = query.category.as_deref().map(str::trim);
    if let Some(name) = category
        && !CATEGORIES.iter().any(|c| c.eq_ignore_ascii_case(name))
    {
        return Err(format!(
            "“{name}” is not a category. Use one of: {}.",
            CATEGORIES.join(", ")
        ));
    }
    let wanted = query.bank.as_deref().map(|b| b.trim().to_lowercase());
    if let Some(name) = &wanted
        && !BANKS
            .iter()
            .any(|b| b.id == name || b.name.to_lowercase().contains(name.as_str()))
    {
        let names = BANKS.iter().map(|b| b.name).collect::<Vec<_>>().join(", ");
        return Err(format!(
            "“{name}” is not a bank in Momoni. Use one of: {names}."
        ));
    }
    let search = query.search.as_deref().map(|s| s.trim().to_lowercase());
    let entries = finance.entries();
    let found: Vec<_> = entries
        .iter()
        .filter(|e| from.is_none_or(|d| e.date >= d) && to.is_none_or(|d| e.date <= d))
        .filter(|e| category.is_none_or(|c| e.category.eq_ignore_ascii_case(c)))
        .filter(|e| {
            let bank = &BANKS[e.bank];
            wanted
                .as_deref()
                .is_none_or(|b| bank.id == b || bank.name.to_lowercase().contains(b))
        })
        .filter(|e| match query.direction {
            Direction::Any => true,
            Direction::In => e.row.cents > 0,
            Direction::Out => e.row.cents < 0,
        })
        .filter(|e| {
            search.as_deref().is_none_or(|s| {
                e.label().to_lowercase().contains(s) || e.row.title.to_lowercase().contains(s)
            })
        })
        .collect();
    let end = page_end(query.limit, query.offset);
    Ok(Transactions {
        matches: found.len(),
        net: eur(found.iter().map(|e| i128::from(e.row.cents)).sum::<i128>()),
        transactions: found
            .iter()
            .take(end)
            .skip(query.offset)
            .map(|e| Transaction {
                date: e.date,
                name: e.label().into_owned(),
                amount: eur(e.row.cents),
                category: e.category.into(),
                kind: e.row.kind.clone(),
                bank: BANKS[e.bank].name,
                account: e.label.into(),
                booked: e.row.settled,
                transfer: e
                    .route
                    .map(|r| format!("{} → {}", bank(r.from), bank(r.to))),
            })
            .collect(),
        next_offset: (end < found.len()).then_some(end),
        data_from: data_from(&entries),
    })
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Period {
    /// First day, as YYYY-MM-DD. Defaults to the first day of the month of `to`.
    from: Option<String>,
    /// Last day, as YYYY-MM-DD. Defaults to today.
    to: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct Spending {
    from: NaiveDate,
    to: NaiveDate,
    spent: String,
    income: String,
    refunds: String,
    /// Money received from other people. It is not counted as income.
    from_people: String,
    /// Income, refunds and money from people, minus spending.
    net: String,
    categories: Vec<Amount>,
    /// The merchants with the most spending, at most 20.
    top_merchants: Vec<Amount>,
    /// From this day on, the transactions of all connected banks are saved. A period that starts
    /// earlier is incomplete, even if one bank or an imported export goes back further.
    data_from: Option<NaiveDate>,
}

#[derive(Serialize, JsonSchema)]
struct Amount {
    name: String,
    spent: String,
}

pub fn spending(finance: &Finance, period: &Period, today: NaiveDate) -> Result<Spending, String> {
    let to = date(&period.to)?.unwrap_or(today);
    let from = date(&period.from)?.unwrap_or(to - Days::new(to.day0().into()));
    ordered(Some(from), Some(to))?;
    let entries = finance.entries();
    let mut sum = Summary::default();
    for e in entries.iter().filter(|e| (from..=to).contains(&e.date)) {
        sum.add(e);
    }
    let amounts = |list: Vec<(&str, i128)>, most| {
        list.into_iter()
            .take(most)
            .map(|(name, cents)| Amount {
                name: pretty(name).into_owned(),
                spent: eur(cents),
            })
            .collect()
    };
    Ok(Spending {
        from,
        to,
        spent: eur(sum.spent),
        income: eur(sum.incoming),
        refunds: eur(sum.refunds),
        from_people: eur(sum.from_people),
        net: eur(sum.net()),
        categories: amounts(ranked(&sum.categories), usize::MAX),
        top_merchants: amounts(ranked(&sum.merchants), MERCHANTS),
        data_from: finance
            .complete_from(None, today)
            .or_else(|| data_from(&entries)),
    })
}

#[derive(Serialize, JsonSchema)]
pub struct Subscriptions {
    subscriptions: Vec<Subscription>,
}

#[derive(Serialize, JsonSchema)]
struct Subscription {
    name: String,
    /// `subscription`, `bill`, or `charged once` for a known service with a single charge so far.
    kind: &'static str,
    category: String,
    /// The latest charge.
    price: String,
    /// The price before it last changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_price: Option<String>,
    every_months: u32,
    /// The latest charge spread over a year.
    per_year: String,
    last_charge: NaiveDate,
    /// Expected from earlier charges, not announced by the merchant.
    next_charge: NaiveDate,
    bank: &'static str,
    account: String,
}

pub fn subscriptions(finance: &Finance, today: NaiveDate) -> Subscriptions {
    let subscriptions = momoni_core::insights::recurring(&finance.entries(), today)
        .into_iter()
        .map(|r| Subscription {
            kind: match r.kind {
                Kind::Subscription => "subscription",
                Kind::Bill => "bill",
                Kind::Once => "charged once",
            },
            price: eur(r.cents),
            previous_price: r.previous.map(eur),
            per_year: eur(r.yearly()),
            name: pretty(&r.name).into_owned(),
            category: r.category,
            every_months: r.every_months,
            last_charge: r.last,
            next_charge: r.next,
            bank: BANKS[r.bank].name,
            account: r.account,
        })
        .collect();
    Subscriptions { subscriptions }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HistoryQuery {
    /// How many days back. 30 unless set.
    days: Option<usize>,
}

#[derive(Serialize, JsonSchema)]
pub struct CashHistory {
    /// Can start later than asked for when the saved history is shorter.
    days: Vec<Day>,
}

#[derive(Serialize, JsonSchema)]
struct Day {
    date: NaiveDate,
    total: String,
}

pub fn cash_history(
    finance: &Finance,
    query: &HistoryQuery,
    today: NaiveDate,
) -> Result<CashHistory, String> {
    let history = finance.cash_history(today).ok_or(
        "Momoni cannot work out past totals, because an account has no balance or no booked \
         transactions.",
    )?;
    let skip = history
        .len()
        .saturating_sub(query.days.unwrap_or(30).max(1));
    let days = history[skip..]
        .iter()
        .map(|&(date, cents)| Day {
            date,
            total: eur(cents),
        })
        .collect();
    Ok(CashHistory { days })
}
