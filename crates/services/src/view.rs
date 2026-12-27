//! What the Mac and the iPhone app show the same way: how amounts, dates and
//! names read, the colours, and the figures derived for a screen. No drawing.
use crate::{BANKS, binance::Binance};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveDateTime};
use momoni_core::{
    coins::{Amount, Coin},
    euro,
    insights::{Entry, Kind, Recurring, Route, Summary, pretty, ranked, recurring},
    investments::{Holding, INR, INR_NAME, Portfolio, micros},
    merchant,
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
    ops::RangeInclusive,
};

pub fn money(n: i128) -> String {
    i64::try_from(n).map(euro).unwrap_or_else(|_| "—".into())
}

pub fn signed(cents: i64) -> String {
    if cents > 0 {
        format!("+{}", euro(cents))
    } else {
        euro(cents)
    }
}

pub fn signed_total(cents: i128) -> String {
    if cents > 0 {
        format!("+{}", money(cents))
    } else {
        money(cents)
    }
}

/// A share in whole percent.
pub fn whole_percent(share: f32) -> String {
    if share > 0. && share < 0.01 {
        "<1%".into()
    } else {
        format!("{:.0}%", share * 100.)
    }
}

/// A share of the whole. Something small is never shown as nothing.
pub fn percent(share: f32) -> String {
    let value = share * 100.;
    if value > 0. && value < 0.1 {
        "<0.1%".into()
    } else {
        format!("{value:.1}%")
    }
}

/// The change as a share of the money put in, when there is any, and which way
/// it goes. What rounds to nothing goes nowhere.
pub fn gain(cents: i128, base: i128) -> (Option<String>, Ordering) {
    let way = cents.cmp(&0);
    if base <= 0 {
        return (None, way);
    }
    let percent = format!("{:.1}%", (cents as f64 / base as f64 * 100.).abs());
    let way = if percent == "0.0%" {
        Ordering::Equal
    } else {
        way
    };
    (Some(percent), way)
}

/// The day of a price. The year is left out while it is the current one.
pub fn price_day(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        "today".into()
    } else {
        short(date, today)
    }
}

/// EUR for one unit in whole cents, like every other amount.
pub fn unit_price(value: i64) -> String {
    money((i128::from(value) + 5_000) / 10_000)
}

pub fn units(value: i64) -> String {
    let unit = if value == 1_000_000 { "unit" } else { "units" };
    format!("{} {unit}", micros(value))
}

/// What holdings are worth, and what they cost.
pub fn totals(holdings: &[Holding]) -> (i128, i128) {
    holdings
        .iter()
        .fold((0, 0), |(value, cost), h| (value + h.value, cost + h.cost))
}

/// Start and length of every arc of the investments ring, in turns from the
/// top. Tiny parts get enough room to be seen, taken from the larger ones.
pub fn arcs(shares: &[f32]) -> Vec<(f32, f32)> {
    let shown = shares.iter().filter(|s| **s > 0.).count().max(1) as f32;
    let least = (0.018_f32).min(0.5 / shown);
    let raised = |s: f32| if s > 0. { s.max(least) } else { 0. };
    let small: f32 = shares.iter().filter(|s| **s > 0. && **s <= least).count() as f32 * least;
    let large: f32 = shares.iter().filter(|s| **s > least).sum();
    let mut start = 0.;
    shares
        .iter()
        .map(|&share| {
            let length = if share > least {
                // Scaling can push a part just below the minimum, never to zero.
                share * (1. - small) / large
            } else {
                raised(share)
            };
            let arc = (start, length);
            start += length;
            arc
        })
        .collect()
}

/// EUR for one coin: cents from one euro up, else the first four digits.
pub fn coin_price(price: Amount) -> String {
    let one = Coin {
        asset: String::new(),
        amount: Amount::ONE,
        price: Some(price),
    };
    if price >= Amount::ONE {
        return money(one.value().unwrap_or_default());
    }
    let text = price.to_string();
    let digits = text.split_once('.').map_or("", |(_, digits)| digits);
    let zeros = digits.bytes().take_while(|c| *c == b'0').count();
    let shown = digits.get(..zeros + 4).unwrap_or(digits);
    format!("€0.{:0<2}", shown.trim_end_matches('0'))
}

/// Every decimal of an amount, with commas between thousands.
pub fn coin_amount(amount: Amount) -> String {
    let text = amount.to_string();
    let whole = text
        .split_once('.')
        .map_or(text.len(), |(whole, _)| whole.len());
    let mut shown = String::new();
    for (i, c) in text.char_indices() {
        if i > 0 && i < whole && (whole - i).is_multiple_of(3) {
            shown.push(',');
        }
        shown.push(c);
    }
    shown
}

/// Why the total at Binance is not everything, if it is not.
pub fn binance_missing(left_out: &str) -> Option<String> {
    (!left_out.is_empty())
        .then(|| format!("Binance did not share {left_out}, so the total can be too low."))
}

/// What the totals with Binance leave out.
pub fn binance_note(data: &Binance) -> Option<String> {
    if !data.connected {
        return None;
    }
    match data.total() {
        Some(_) => binance_missing(data.left_out()).map(|note| format!("Binance: {note}")),
        None => Some("Binance has not sent any values yet.".into()),
    }
}

/// All investments together.
pub struct Invested {
    pub value: i128,
    /// What was put in.
    pub base: i128,
    pub change: i128,
    /// Whether anything has a cost to compare with.
    pub known: bool,
    /// What the change leaves out.
    pub without: Option<&'static str>,
}

pub fn invested(shares: &[Holding], portfolio: Option<&Portfolio>, binance: &Binance) -> Invested {
    let (mut value, mut base) = totals(shares);
    if let Some(p) = portfolio {
        value += p.value;
        base += p.paid_in;
    }
    // Coins with an unknown cost are in the total and never in the gain.
    let coins = binance.known();
    let (coins_value, coins_cost) = coins.unwrap_or_default();
    base += coins_cost;
    let change = value + coins_value - base;
    let known = !shares.is_empty() || portfolio.is_some() || coins.is_some();
    value += binance.total().unwrap_or_default();
    let without = match coins {
        _ if !binance.connected || binance.all_known() => None,
        Some(_) => Some("without some coins"),
        None => Some("without Binance"),
    };
    Invested {
        value,
        base,
        change,
        known,
        without,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MonthPart {
    Income,
    People,
    Refunds,
    Spent,
    Kept,
}

impl MonthPart {
    pub fn name(self) -> &'static str {
        match self {
            Self::Income => "Income",
            Self::People => "Personal transfers",
            Self::Refunds => "Refunds",
            Self::Spent => "Spent",
            Self::Kept => "Net cash flow",
        }
    }

    pub fn cents(self, month: &Summary) -> i128 {
        match self {
            Self::Income => month.incoming,
            Self::People => month.from_people,
            Self::Refunds => month.refunds,
            Self::Spent => month.spent,
            Self::Kept => month.net(),
        }
    }
}

/// Money in above money out, as shares of the longer one.
pub fn month_bars(month: &Summary) -> [Vec<(MonthPart, f32)>; 2] {
    let came = month.incoming + month.from_people + month.refunds;
    let scale = came.max(month.spent).max(1) as f32;
    [
        vec![MonthPart::Income, MonthPart::People, MonthPart::Refunds],
        vec![MonthPart::Spent, MonthPart::Kept],
    ]
    .map(|parts| {
        parts
            .into_iter()
            .map(|part| (part, part.cents(month) as f32 / scale))
            .filter(|(_, share)| *share > 0.)
            .collect()
    })
}

pub fn dial_lit(month: &Summary) -> f32 {
    month
        .savings_rate()
        .map_or(0., |rate| (rate as f32 / 100.).clamp(0., 1.))
}

pub fn savings_label(month: &Summary) -> String {
    // With hardly any income the exact number says nothing and does not fit.
    match month.savings_rate().map(|rate| rate.round() as i64) {
        None => "—".into(),
        Some(1000..) => ">999%".into(),
        Some(..=-1000) => "<−999%".into(),
        Some(rate) => format!("{rate}%").replace('-', "−"),
    }
}

/// How far the lit arc goes, in turns. Both arcs stay long enough to be seen.
pub fn dial_turn(value: f32) -> f32 {
    if value <= 0. || value >= 1. {
        value.clamp(0., 1.)
    } else {
        value.clamp(0.025, 0.975)
    }
}

/// The year only when it is another one.
pub fn short(date: NaiveDate, today: NaiveDate) -> String {
    let format = if date.year() == today.year() {
        "%-d %b"
    } else {
        "%-d %b %Y"
    };
    date.format(format).to_string()
}

/// The years only when they are not both this one.
pub fn span_name(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> String {
    if from == to {
        return short(to, today);
    }
    if from.year() == to.year() {
        format!("{} – {}", from.format("%-d %b"), short(to, today))
    } else {
        format!("{} – {}", from.format("%-d %b %Y"), to.format("%-d %b %Y"))
    }
}

/// The day of a payment in a short line.
pub fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if date.year() != today.year() => short(date, today),
        _ => date.format("%a, %-d %b").to_string(),
    }
}

/// The heading over the payments of one day.
pub fn day_heading(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        return "Today".into();
    }
    if date == today - Days::new(1) {
        return "Yesterday".into();
    }
    let format = if date.year() == today.year() {
        "%A, %-d %B"
    } else {
        "%-d %B %Y"
    };
    date.format(format).to_string()
}

/// The time of a check today, else its day and time.
pub fn updated_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    let format = if time.date_naive() == Local::now().date_naive() {
        "%H:%M"
    } else {
        "%-d %b, %H:%M"
    };
    Some(time.format(format).to_string())
}

/// How fresh something is: the time today, then only the day.
pub fn fresh_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    Some(moment(time.naive_local(), Local::now().date_naive()))
}

/// When everything came from the Mac.
pub fn copied_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    let day = match (Local::now().date_naive() - time.date_naive()).num_days() {
        0 => "today".into(),
        1 => "yesterday".into(),
        _ => time.format("%-d %b").to_string(),
    };
    Some(format!("Copied {day} at {}", time.format("%H:%M")))
}

fn moment(time: NaiveDateTime, today: NaiveDate) -> String {
    let format = if time.date() == today {
        "%H:%M"
    } else {
        "%-d %b"
    };
    time.format(format).to_string()
}

pub fn bank_name(id: &str) -> &'static str {
    if id == INR {
        return INR_NAME;
    }
    BANKS.iter().find(|b| b.id == id).map_or("Bank", |b| b.name)
}

/// The bank, with the end of the account number only when the bank has several.
pub fn account_name(bank: &str, label: &str, several: bool) -> String {
    match label.rsplit_once(" · ") {
        Some((_, number)) if several => format!("{bank} {}", number.replace("••••", "••")),
        _ => bank.into(),
    }
}

/// The account under the name of its bank.
pub fn account_kind(label: &str) -> String {
    match label {
        // The Trade Republic export: its shares are in Investments.
        "Cash" => "Uninvested cash".into(),
        _ => label
            .replace(" · EUR", "")
            .replace(" · ", " ")
            .replace("••••", "••"),
    }
}

/// Say where the user's own money went instead of repeating their name.
pub fn entry_name(e: &Entry<'_>) -> String {
    match e.route {
        Some(Route { from, to }) if from == to => format!("Between {} accounts", bank_name(to)),
        Some(Route { from, to }) => format!("{} → {}", bank_name(from), bank_name(to)),
        None => e.label().into_owned(),
    }
}

/// Whether a search finds a payment. The query is in lower case.
pub fn found(e: &Entry<'_>, query: &str) -> bool {
    query.is_empty()
        || format!(
            "{} {} {} {} {} {}",
            entry_name(e),
            e.display_name(),
            e.row.title,
            e.category,
            e.label,
            euro(e.row.cents)
        )
        .to_lowercase()
        .contains(query)
}

/// What the owner can call a payment. Money in has other choices than money out.
pub fn category_options(debit: bool) -> Vec<&'static str> {
    momoni_core::insights::CATEGORIES
        .iter()
        .copied()
        .filter(|name| match *name {
            "Income" | "Refund" => !debit,
            "People" | "Transfer" => true,
            _ => debit,
        })
        .collect()
}

/// What a payment the bank has not booked means. `named` is false for a card
/// payment without the name of the shop.
pub fn pending_note(debit: bool, category: &str, named: bool) -> &'static str {
    if !debit || category == "Transfer" {
        "Pending. It is not in your balance until your bank finishes the payment."
    } else if named {
        "Pending. It counts as spending already. Your balance follows once your bank \
         finishes the payment."
    } else {
        "Pending. It counts as spending already. Your balance and the name of the shop \
         follow once your bank finishes the payment."
    }
}

/// Whose logo a payment gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Payee,
    /// A card payment without the name of the shop.
    Card,
    /// The company or fund in the title.
    Shares,
    /// The bank itself pays interest and rewards.
    Bank(&'static str),
}

/// One payment as a list shows it.
#[derive(Clone)]
pub struct Transaction {
    pub title: String,
    pub id: (usize, usize, String),
    pub name: String,
    pub label: String,
    pub category: String,
    pub route: Option<(&'static str, &'static str)>,
    pub mark: Mark,
    /// The label of the account. `account_name` turns it into what is shown.
    pub account: String,
    pub date: NaiveDate,
    pub cents: i64,
    /// The bank has not booked it. Only payments count already.
    pub pending: bool,
}

impl Transaction {
    /// The line below the name.
    pub fn kind(&self) -> String {
        match (self.pending, self.category.as_str()) {
            (false, category) => category.into(),
            // The bank does not say yet what it was for.
            (true, "Other") => "Pending".into(),
            (true, category) => format!("{category}  ·  Pending"),
        }
    }
}

impl From<&Entry<'_>> for Transaction {
    fn from(e: &Entry<'_>) -> Self {
        Self {
            title: e.row.title.clone(),
            id: (e.bank, e.slot, e.row.id.clone()),
            name: e.display_name().to_owned(),
            label: entry_name(e),
            category: e.category.to_owned(),
            route: e.route.map(|r| (bank_name(r.from), bank_name(r.to))),
            mark: if e.of_shares() {
                Mark::Shares
            } else if matches!(e.row.kind.as_str(), "Interest" | "Reward") {
                Mark::Bank(BANKS[e.bank].name)
            } else if merchant::is_card_payment(&e.row.title) {
                Mark::Card
            } else {
                Mark::Payee
            },
            account: e.label.into(),
            date: e.date,
            cents: e.row.cents,
            pending: !e.row.settled,
        }
    }
}

/// The part of Spending that was opened: a day, categories or merchants.
// A chart click is an exact intersection, not a free-text search. Keep the
// company name and its category separate (e.g. fuel vs food at a gas station).
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub day: Option<NaiveDate>,
    pub categories: Vec<String>,
    pub merchants: Vec<String>,
}

impl Selection {
    pub fn matches(&self, e: &Entry<'_>) -> bool {
        e.outflow()
            && self.day.is_none_or(|date| date == e.date)
            && (self.categories.is_empty() || self.categories.iter().any(|c| c == e.category))
            && (self.merchants.is_empty() || {
                let name = e.display_name();
                self.merchants.iter().any(|m| m == name)
            })
    }

    fn parts(&self) -> Vec<String> {
        let mut parts = vec![];
        if let Some(day) = self.day {
            parts.push(day.format("%-d %B").to_string());
        }
        for (names, label) in [
            (&self.categories, "categories"),
            (&self.merchants, "merchants"),
        ] {
            match names.as_slice() {
                [] => (),
                [name] => parts.push(pretty(name).into_owned()),
                _ => parts.push(format!("{} {label}", names.len())),
            }
        }
        parts
    }

    pub fn label(&self) -> String {
        let mut parts = vec!["Spending".to_string()];
        parts.extend(self.parts());
        parts.join("  /  ")
    }

    /// What this selection adds to the one it was opened from.
    pub fn step(&self, parent: &Self) -> String {
        let added = Self {
            day: self.day.filter(|_| parent.day != self.day),
            categories: if parent.categories == self.categories {
                vec![]
            } else {
                self.categories.clone()
            },
            merchants: if parent.merchants == self.merchants {
                vec![]
            } else {
                self.merchants.clone()
            },
        };
        added.parts().join(" · ")
    }
}

/// The month Spending looks at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub month: NaiveDate,
    /// The first payment of any account, for example in an export.
    pub first: NaiveDate,
    /// From here on no payment is missing.
    pub start: NaiveDate,
    pub today: NaiveDate,
}

impl Period {
    pub fn end(&self) -> NaiveDate {
        (self.month + Months::new(1) - Days::new(1)).min(self.today)
    }
    fn previous_end(&self) -> NaiveDate {
        if self.end() == self.today {
            self.today - Months::new(1)
        } else {
            self.month - Days::new(1)
        }
    }
    fn previous(&self) -> RangeInclusive<NaiveDate> {
        (self.month - Months::new(1))..=self.previous_end()
    }

    /// How spending moved against the same days a month earlier, in percent,
    /// and against what.
    fn comparison(&self, spent: i128, prior: i128) -> (Option<i64>, String) {
        let previous = self.month - Months::new(1);
        let end = self.end();
        if previous < self.start || prior == 0 {
            let start = if self.start <= end {
                self.start
            } else {
                self.first
            };
            return (
                None,
                format!(
                    "{} – {}",
                    self.month.max(start).format("%-d %b"),
                    end.format("%-d %b")
                ),
            );
        }
        let period = if self.previous_end().succ_opt() == Some(self.month) {
            previous.format("%B").to_string()
        } else if self.previous_end() == previous {
            previous.format("%b 1").to_string()
        } else {
            format!("{} 1–{}", previous.format("%b"), self.previous_end().day())
        };
        let delta = (100. * (spent - prior) as f64 / prior as f64).round() as i64;
        (Some(delta), format!("vs {period}"))
    }
}

/// One month of spending, as a whole and for the opened part of it.
pub struct Report {
    pub scope: Selection,
    pub period: Period,
    /// The whole month.
    pub current: Summary,
    /// The selected part of it.
    pub view: Summary,
    pub prior: i128,
    pub any: bool,
    pub repeats: Vec<Recurring>,
    /// Newest first, only for a selected part.
    pub purchases: Vec<Transaction>,
    /// Where each merchant's money mostly went, for its icon.
    pub kinds: HashMap<String, String>,
}

impl Report {
    pub fn new(scope: Selection, period: Period, rows: &[Entry<'_>]) -> Self {
        let month = period.month;
        let end = period.end();
        let previous = period.previous();
        let scoped = scope != Selection::default();
        let mut current = Summary::default();
        let mut view = Summary::default();
        let mut prior = 0;
        let mut any = false;
        let mut purchases = vec![];
        let mut kinds = HashMap::new();
        for e in rows.iter().filter(|e| e.row.settled || e.outflow()) {
            let selected = scope.matches(e);
            if (month..=end).contains(&e.date) {
                current.add(e);
                any = true;
                if e.outflow() {
                    kinds
                        .entry(e.display_name().to_owned())
                        .or_insert_with(|| e.category.to_owned());
                }
                if selected {
                    view.add(e);
                }
                if selected && scoped {
                    purchases.push(Transaction::from(e));
                }
            } else if previous.contains(&e.date) && selected {
                prior -= i128::from(e.row.cents);
            }
        }
        Self {
            repeats: if scoped {
                vec![]
            } else {
                recurring(rows, period.today)
            },
            scope,
            period,
            current,
            view,
            prior,
            any,
            purchases,
            kinds,
        }
    }

    pub fn comparison(&self) -> (Option<i64>, String) {
        let (delta, mut text) = if self.scope.day.is_some() {
            Default::default()
        } else {
            self.period.comparison(self.view.spent, self.prior)
        };
        if self.scope != Selection::default() {
            let share = whole_percent(self.view.spent as f32 / self.current.spent as f32);
            if !text.is_empty() {
                text += "  ·  ";
            }
            text += &format!("{share} of the month");
        }
        (delta, text)
    }

    /// Which chart there is no choice about: true for days, false for the
    /// flow. One merchant has no flow to show, and one day has no days to
    /// compare.
    pub fn chart(&self) -> Option<bool> {
        let flow = self.scope == Selection::default() || self.view.merchants.len() > 1;
        match (flow, self.scope.day.is_none()) {
            (true, true) => None,
            (true, false) => Some(false),
            (false, _) => Some(true),
        }
    }
}

/// This month across every visible account, for Overview.
pub struct Glance {
    pub spent: i128,
    pub change: Option<i64>,
    pub period: String,
    /// Largest first.
    pub categories: Vec<(String, i128)>,
    /// Expected charges, soonest first.
    pub upcoming: Vec<Recurring>,
}

impl Glance {
    pub fn new(rows: &[Entry<'_>], today: NaiveDate) -> Self {
        let report = Report::new(
            Selection::default(),
            Period {
                month: today.with_day(1).expect("a first day"),
                first: today - Days::new(89),
                start: today - Days::new(89),
                today,
            },
            rows,
        );
        let (change, period) = report.comparison();
        let categories = ranked(&report.current.categories)
            .into_iter()
            .map(|(name, cents)| (name.to_owned(), cents))
            .collect();
        let mut upcoming = report.repeats;
        upcoming.retain(|r| r.kind != Kind::Once && r.next >= today);
        upcoming.sort_by_key(|r| r.next);
        Self {
            spent: report.current.spent,
            change,
            period,
            categories,
            upcoming,
        }
    }
}

/// The bank statement names the company, not always the plan people know.
pub fn plan(item: &Recurring) -> String {
    match (item.kind, item.name.as_str()) {
        (Kind::Bill, name) => pretty(name).into_owned(),
        (_, "Wolt") => "Wolt+".into(),
        (_, "OpenAI") => "ChatGPT".into(),
        (_, name) => pretty(name).into_owned(),
    }
}

pub fn cadence(months: u32) -> String {
    match months {
        1 => "Monthly".into(),
        n => format!("Every {n} months"),
    }
}

pub fn due(next: NaiveDate, today: NaiveDate) -> String {
    match (next - today).num_days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        n if n > 1 => format!("In {n} days"),
        _ => "Expected".into(),
    }
}

/// The sum, unless a part of it is unknown.
pub fn net_worth(values: &[Option<i128>]) -> Option<i128> {
    values.iter().copied().sum()
}

/// How much of the sum each part is. A debt has no share of a whole, so there
/// are none when any part is below zero.
pub fn split(values: &[Option<i128>]) -> Option<Vec<f32>> {
    let total = net_worth(values).filter(|total| *total > 0)?;
    values
        .iter()
        .map(|value| value.filter(|v| *v >= 0).map(|v| v as f32 / total as f32))
        .collect()
}

// Use whole cents so very small totals cannot produce duplicate tick labels.
// Prefer 3–5 intervals with readable multiples, e.g. €100 for a €258 peak.
/// The step of an axis up to `peak`, and how many steps it takes.
pub fn scale_for(peak: i128) -> (i128, i128) {
    let peak = peak.max(1);
    let minimum = (peak + 4) / 5;
    let base = 10_i128.pow(minimum.ilog10());
    let step = [1, 2, 5, 10]
        .into_iter()
        .map(|n| n * base)
        .find(|step| *step >= minimum)
        .expect("ten times the base covers it");
    (step, (peak + step - 1) / step)
}

pub fn tick_label(cents: i128) -> String {
    let label = money(cents);
    label.strip_suffix(".00").unwrap_or(&label).to_owned()
}

/// Readable bounds around a line of balances: the floor, the step and the
/// step count. The floor is not zero, so the axis always carries its labels.
pub fn balance_scale(days: &[(NaiveDate, i64)]) -> (i128, i128, i128) {
    let values = || days.iter().map(|(_, cents)| i128::from(*cents));
    let low = values().min().unwrap_or(0);
    let high = values().max().unwrap_or(0);
    let span = (high - low).max(100);
    let (step, _) = scale_for(span * 5 / 3);
    let floor = low.div_euclid(step) * step;
    let count = (high - floor + step - 1).div_euclid(step).max(1);
    (floor, step, count)
}

/// Which days of a month get their number under the daily chart.
pub fn label_day(day: u32, first: u32, end: u32) -> bool {
    end - first < 8
        || day == first
        || day == end
        || (day.is_multiple_of(5) && day - first >= 3 && end - day >= 3)
}

/// One day's categories in the order of the whole month, so a colour keeps its
/// place from bar to bar.
pub fn day_parts(day: &BTreeMap<String, i128>, order: &[(&str, i128)]) -> Vec<(String, i128)> {
    order
        .iter()
        .filter_map(|(name, _)| Some(((*name).to_owned(), *day.get(*name)?)))
        .filter(|(_, cents)| *cents > 0)
        .collect()
}

/// The total at the end of each day, without gaps.
type History = [(NaiveDate, i64)];

const YEAR: usize = 365;

/// Which days the cash chart shows: the last ones, all of them, or two days
/// picked in the calendar.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ChartPeriod {
    #[default]
    Month,
    Quarter,
    Year,
    All,
    /// Both days are included, the earlier one first.
    Between(NaiveDate, NaiveDate),
}

impl ChartPeriod {
    /// The choices that differ from each other with this many known days.
    pub fn offered(known: usize) -> Vec<Self> {
        let mut all = vec![Self::Month, Self::Quarter];
        if known > YEAR {
            all.push(Self::Year);
        }
        if known > 90 {
            all.push(Self::All);
        }
        all
    }

    /// What the switch says, and what it means.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Month => ("1M", "30 days"),
            Self::Quarter => ("3M", "90 days"),
            Self::Year => ("1Y", "1 year"),
            Self::All => ("All", "All time"),
            Self::Between(..) => ("", "Custom range"),
        }
    }

    /// The known days of it, and how many days wide the chart is.
    pub fn cut(self, history: &History) -> (&History, usize) {
        let last = |span: usize| (&history[history.len().saturating_sub(span)..], span);
        match self {
            Self::Month => last(30),
            Self::Quarter => last(90),
            Self::Year => last(YEAR),
            Self::All => last(history.len()),
            Self::Between(from, to) => {
                let start = history.partition_point(|(day, _)| *day < from);
                let end = history.partition_point(|(day, _)| *day <= to);
                let days = &history[start..end];
                (days, days.len())
            }
        }
    }

    /// What to show once other days are known, such as after hiding an account.
    pub fn fit(self, history: &History) -> Self {
        let fits = match self {
            Self::Between(..) => self.cut(history).1 > 1,
            _ => Self::offered(history.len()).contains(&self),
        };
        if fits { self } else { Self::default() }
    }
}

/// A colour in the dark theme and in the light one.
pub type Shades = (u32, u32);

/// One steady hue per category, shared by icons, ribbons and bars.
pub fn category_shades(name: &str) -> Shades {
    match name {
        "Groceries" => (0x3fc8a1, 0x048f70),
        "Dining" => (0xf6825f, 0xc65029),
        "Transport" => (0x35b2fc, 0x0482c0),
        "Shopping" => (0xa27dfa, 0x774bcb),
        "Travel" => (0x09bbda, 0x0389a0),
        "Health" => (0xf67c8e, 0xc64961),
        "Entertainment" => (0xd684db, 0xa853ad),
        "Fuel" => (0xdab327, 0xa98904),
        "Subscriptions" => (0x9a9bfe, 0x6e6ad5),
        "Bills" => (0x06c1b2, 0x018d82),
        "Taxes" => (0xf9b134, 0xd28f00),
        "Cash" => (0x46bc69, 0x05893e),
        "People" => (0xfe799d, 0xd94b78),
        "Bank" => (0x77a6fe, 0x4376d8),
        // Everything else stays neutral.
        _ => (0x808693, 0x747a87),
    }
}

// One hue per investment account, away from the ones of categories. Cash has
// the accent.
pub const SHARES: Shades = (0x5bbcf5, 0x1f86c9);
pub const COINS: Shades = (0xc3a4f7, 0x8a5fd0);
pub const INR_HUE: Shades = (0x4fd0b5, 0x12917a);
/// Uninvested cash in the ring of all investments.
pub const IDLE_CASH: Shades = (0x565963, 0xc3c6cf);
/// Quiet words.
pub const MUTED: Shades = (0x9da0a9, 0x60636d);
/// Connected, on.
pub const GOOD: Shades = (0x50c88a, 0x16814c);
/// Needs a look, but nothing is lost.
pub const WARN: Shades = (0xffb454, 0xb85806);
/// Errors, and actions that remove something.
pub const BAD: Shades = (0xff8585, 0xbd3535);
/// Money that came in. Quieter than `GOOD`, because it repeats in lists.
pub const GAIN: Shades = (0x79c6a1, 0x19744e);
/// An investment worth less than it cost. Quiet like `GAIN`, `BAD` is for errors.
pub const LOSS: Shades = (0xe29c96, 0xa84a47);
/// Charts that are not about one category.
pub const ACCENT: Shades = (0x99aefb, 0x4a62c9);

#[cfg(test)]
mod tests {
    use super::*;
    use momoni_core::Activity;

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn arcs_fill_the_ring_and_small_parts_stay_visible() {
        for shares in [
            vec![1.],
            vec![0.5, 0.3, 0.2],
            vec![0.98, 0.0001, 0.0199, 0.],
            vec![1. / 60.; 60],
        ] {
            let arcs = arcs(&shares);
            let total: f32 = arcs.iter().map(|a| a.1).sum();
            assert!((total - 1.).abs() < 0.001, "{shares:?} {total}");
            for (share, (_, length)) in shares.iter().zip(&arcs) {
                assert_eq!(*share > 0., *length > 0.005);
            }
        }
        assert!(arcs(&[0., 0.]).iter().all(|a| a.1 == 0.));
    }

    #[test]
    fn small_prices_keep_their_digits() {
        let shown = |text| coin_price(Amount::parse(text).unwrap());
        assert_eq!(shown("80000.126"), "€80,000.13");
        assert_eq!(shown("1"), "€1.00");
        assert_eq!(shown("0.5"), "€0.50");
        assert_eq!(shown("0.123456"), "€0.1234");
        assert_eq!(shown("0.00000385"), "€0.00000385");
        assert_eq!(shown("0.000000341880341880"), "€0.0000003418");
    }

    #[test]
    fn coin_amounts_keep_every_decimal() {
        let shown = |text| coin_amount(Amount::parse(text).unwrap());
        assert_eq!(shown("0.112233445566778899"), "0.112233445566778899");
        assert_eq!(shown("999.0001"), "999.0001");
        assert_eq!(shown("1210.5"), "1,210.5");
        assert_eq!(shown("15000000.12"), "15,000,000.12");
    }

    fn month(incoming: i128, from_people: i128, refunds: i128, spent: i128) -> Summary {
        let mut month = Summary::default();
        month.incoming = incoming;
        month.from_people = from_people;
        month.refunds = refunds;
        month.spent = spent;
        month
    }

    #[test]
    fn both_bars_share_one_scale() {
        let [came, went] = month_bars(&month(600, 150, 50, 200));
        assert_eq!(
            came,
            [
                (MonthPart::Income, 0.75),
                (MonthPart::People, 0.1875),
                (MonthPart::Refunds, 0.0625)
            ]
        );
        assert_eq!(went, [(MonthPart::Spent, 0.25), (MonthPart::Kept, 0.75)]);
        // Spending more than came in fills the lower bar and keeps nothing.
        let [came, went] = month_bars(&month(100, 0, 0, 400));
        assert_eq!(came, [(MonthPart::Income, 0.25)]);
        assert_eq!(went, [(MonthPart::Spent, 1.)]);
        assert!(month_bars(&month(0, 0, 0, 0)).iter().all(Vec::is_empty));
    }

    #[test]
    fn dial_stays_in_range_and_the_number_does_not() {
        for (values, fill, text) in [
            ((1000, 0, 0, 420), 0.58, "58%"),
            ((1000, 500, 0, 100), 1., "140%"),
            ((1000, 0, 0, 1500), 0., "−50%"),
            ((1000, 0, 0, 1001), 0., "0%"),
            ((0, 500, 0, 100), 0., "—"),
            ((3, 0, 0, 90_000), 0., "<−999%"),
            ((3, 90_000, 0, 0), 1., ">999%"),
        ] {
            let month = month(values.0, values.1, values.2, values.3);
            assert!((dial_lit(&month) - fill).abs() < 0.001, "{text}");
            assert_eq!(savings_label(&month), text);
        }
    }

    #[test]
    fn both_arcs_stay_visible_until_one_is_everything() {
        assert_eq!([0., 0.58, 1.].map(dial_turn), [0., 0.58, 1.]);
        assert!(dial_turn(0.001) > 0.02 && dial_turn(0.999) < 0.98);
    }

    #[test]
    fn accounts_have_a_number_only_when_a_bank_has_several() {
        let label = "Current · EUR · •••• 1111";
        assert_eq!(account_name("Revolut", label, true), "Revolut •• 1111");
        assert_eq!(account_name("Revolut", label, false), "Revolut");
        assert_eq!(
            account_name("Trade Republic", "Cash", true),
            "Trade Republic"
        );
    }

    #[test]
    fn accounts_read_without_the_currency() {
        assert_eq!(account_kind("Cash"), "Uninvested cash");
        let current = account_kind("Current · EUR · •••• 1111");
        assert_eq!(current, "Current •• 1111");
    }

    #[test]
    fn own_transfers_say_where_the_money_went() {
        let row = Activity {
            title: "Corner Cafe".to_string(),
            cents: -350,
            ..Default::default()
        };
        let own = |from, to| Entry {
            row: &row,
            route: Some(Route { from, to }),
            bank: 0,
            slot: 0,
            label: "Personal",
            category: "Transfer",
            date: day("2026-12-01"),
        };
        let sent = own("revolut", "trade-republic");
        assert_eq!(entry_name(&sent), "Revolut → Trade Republic");
        assert!(found(&sent, "trade republic"));
        assert!(found(&sent, "3.50"));
        assert!(!found(&sent, "lidl"));
        assert_eq!(
            entry_name(&own("revolut", "revolut")),
            "Between Revolut accounts"
        );
    }

    #[test]
    fn dates_and_changes_read_naturally() {
        let today = day("2026-03-02");
        assert_eq!(day_name(today, today), "Today");
        assert_eq!(day_name(day("2026-03-01"), today), "Yesterday");
        assert_eq!(day_name(day("2026-02-27"), today), "Fri, 27 Feb");
        assert_eq!(day_heading(day("2026-02-27"), today), "Friday, 27 February");
        assert_eq!(day_heading(day("2025-02-27"), today), "27 February 2025");
        let at = |s: &str| moment(s.parse().unwrap(), today);
        assert_eq!(at("2026-03-02T09:05:00"), "09:05");
        assert_eq!(at("2026-03-01T23:59:00"), "1 Mar");
        assert_eq!(at("2026-02-27T09:05:00"), "27 Feb");
        assert_eq!(signed(1250), "+€12.50");
        assert_eq!(signed(-1250), "−€12.50");
        assert_eq!(signed(0), "€0.00");
    }

    #[test]
    fn amounts_are_readable() {
        assert_eq!(unit_price(84_000_000), "€84.00");
        assert_eq!(unit_price(84_500_000), "€84.50");
        assert_eq!(unit_price(84_255_000), "€84.26");
        assert_eq!(
            (units(1_000_000), units(2_500_000)),
            ("1 unit".into(), "2.5 units".into())
        );
        assert_eq!(gain(550, 10_000), (Some("5.5%".into()), Ordering::Greater));
        assert_eq!(gain(-550, 10_000), (Some("5.5%".into()), Ordering::Less));
        assert_eq!(gain(-4, 10_000), (Some("0.0%".into()), Ordering::Equal));
        assert_eq!(gain(5, 0), (None, Ordering::Greater));
        assert_eq!(
            [0., 0.0004, 0.1234, 1.].map(percent),
            ["0.0%", "<0.1%", "12.3%", "100.0%"]
        );
    }

    #[test]
    fn price_days_are_short() {
        let days = ["2026-03-02", "2026-03-01", "2025-12-31"]
            .map(|d| price_day(day(d), day("2026-03-02")));
        assert_eq!(days, ["today", "1 Mar", "31 Dec 2025"]);
    }

    #[test]
    fn net_worth_adds_cash_and_investments() {
        let all = [Some(50_000), Some(30_000), Some(20_000)];
        assert_eq!(net_worth(&all), Some(100_000));
        assert_eq!(split(&all), Some(vec![0.5, 0.3, 0.2]));
        // One missing balance makes the sum unknown, not smaller.
        let waiting = [None, Some(30_000)];
        assert_eq!((net_worth(&waiting), split(&waiting)), (None, None));
        // An overdraft counts against the sum, and there is no whole to split.
        let overdrawn = [Some(-10_000), Some(30_000)];
        assert_eq!(net_worth(&overdrawn), Some(20_000));
        assert_eq!(split(&overdrawn), None);
        assert_eq!(split(&[Some(0), Some(0)]), None);
    }

    #[test]
    fn compares_matching_days_and_skips_partial_history() {
        let mut period = Period {
            month: day("2026-03-01"),
            today: day("2026-03-21"),
            first: day("2025-12-23"),
            start: day("2025-12-23"),
        };
        assert_eq!(
            period.comparison(120, 100),
            (Some(20), "vs Feb 1–21".into())
        );
        period.today = day("2026-03-31");
        assert_eq!(
            period.comparison(90, 100),
            (Some(-10), "vs February".into())
        );
        period.month = day("2026-02-01");
        assert_eq!(period.comparison(100, 100), (Some(0), "vs January".into()));
        period.month = day("2026-01-01");
        assert_eq!(period.comparison(70, 100), (None, "1 Jan – 31 Jan".into()));
        period.month = day("2025-12-01");
        assert_eq!(period.comparison(70, 0), (None, "23 Dec – 31 Dec".into()));
        // Only an export goes back this far.
        period.first = day("2025-11-05");
        period.month = day("2025-11-01");
        assert_eq!(period.comparison(70, 60), (None, "5 Nov – 30 Nov".into()));
        period.month = day("2025-12-01");
        assert_eq!(period.comparison(70, 60), (None, "23 Dec – 31 Dec".into()));
    }

    #[test]
    fn daily_selection_only_matches_spending_on_that_date() {
        let on = day("2026-03-05");
        let filter = Selection {
            day: Some(on),
            ..Default::default()
        };
        let matches = |date, category: &str, settled, cents| {
            let row = Activity {
                cents,
                settled,
                ..Default::default()
            };
            filter.matches(&Entry {
                bank: 0,
                slot: 0,
                label: "",
                date,
                category,
                row: &row,
                route: None,
            })
        };
        assert!(matches(on, "Dining", true, -500));
        assert!(!matches(on.pred_opt().unwrap(), "Dining", true, -500));
        assert!(!matches(on, "Transfer", true, -500));
        // Pending payments are spent already, as in the total.
        assert!(matches(on, "Dining", false, -500));
        assert!(!matches(on, "Refund", false, 500));
        assert!(!matches(on, "Refund", true, 500));
        assert_eq!(filter.label(), "Spending  /  5 March");
        let shop = Selection {
            merchants: vec!["ANA NOVAK".into()],
            ..filter.clone()
        };
        assert_eq!(shop.step(&filter), "Ana Novak");
    }

    #[test]
    fn selection_intersects_exact_merchant_and_category_for_spending() {
        let filter = Selection {
            categories: vec!["Fuel".into(), "Transport".into()],
            merchants: vec!["Petrol".into(), "Shell".into()],
            ..Default::default()
        };
        let matches = |title: &str, category: &str, settled, cents| {
            let row = Activity {
                title: title.into(),
                cents,
                settled,
                ..Default::default()
            };
            filter.matches(&Entry {
                bank: 0,
                slot: 0,
                label: "",
                date: day("2026-02-01"),
                category,
                row: &row,
                route: None,
            })
        };
        assert!(matches("PETROL BS", "Fuel", true, -800));
        assert!(matches("Shell", "Transport", true, -20));
        assert!(!matches("Seashell", "Fuel", true, -20));
        assert!(!matches("Shell", "Dining", true, -20));
        assert!(matches("Shell", "Fuel", false, -20));
        assert!(!matches("Shell", "Fuel", true, 20));
    }

    #[test]
    fn subscription_dates_and_cadence_read_naturally() {
        let today = day("2026-03-21");
        for (next, text) in [
            ("2026-03-21", "Today"),
            ("2026-03-22", "Tomorrow"),
            ("2026-04-01", "In 11 days"),
            ("2026-03-19", "Expected"),
        ] {
            assert_eq!(due(day(next), today), text);
        }
        assert_eq!(cadence(1), "Monthly");
        assert_eq!(cadence(2), "Every 2 months");
    }

    #[test]
    fn scale_encloses_the_peak_and_uses_distinct_labels() {
        for peak in [
            1,
            7,
            45,
            99,
            123,
            508,
            2_500,
            25_750,
            600_000,
            i128::from(i64::MAX),
        ] {
            let (step, ticks) = scale_for(peak);
            assert!((1..=5).contains(&ticks));
            assert!(step * ticks >= peak && step * (ticks - 1) < peak);
            for tick in 1..=ticks {
                assert_ne!(tick_label(step * tick), tick_label(step * (tick - 1)));
            }
        }
        assert_eq!(scale_for(25_750), (10_000, 3));
        assert_eq!(tick_label(100), "€1");
        assert_eq!(tick_label(50), "€0.50");
    }

    #[test]
    fn balance_scale_encloses_every_balance() {
        for values in [
            vec![0, 0],
            vec![123_456, 123_456],
            vec![-4_200, 9_900],
            vec![250_000, 612_345, 401_000],
            vec![-90_000, -10_000],
        ] {
            let days = values
                .iter()
                .map(|cents| (NaiveDate::default(), *cents))
                .collect::<Vec<_>>();
            let (floor, step, count) = balance_scale(&days);
            assert!((1..=5).contains(&count), "{values:?}");
            for cents in values {
                assert!((floor..=floor + step * count).contains(&i128::from(cents)));
            }
        }
    }

    #[test]
    fn a_day_keeps_the_order_of_the_month() {
        let spent = [("Dining", 900), ("Groceries", 100), ("Travel", 0)]
            .map(|(name, cents)| (name.to_owned(), cents))
            .into();
        let month = [
            ("Groceries", 5_000),
            ("People", 4_000),
            ("Dining", 900),
            ("Travel", 0),
        ];
        let parts = day_parts(&spent, &month);
        assert_eq!(parts, [("Groceries".into(), 100), ("Dining".into(), 900)]);
    }

    #[test]
    fn daily_dates_keep_the_endpoints_of_a_partial_month() {
        let labels = (12..=31)
            .filter(|day| label_day(*day, 12, 31))
            .collect::<Vec<_>>();
        assert_eq!(labels, [12, 15, 20, 25, 31]);
        assert!(label_day(1, 1, 1));
    }

    #[test]
    fn chart_choices_never_show_the_same_days_twice() {
        use ChartPeriod::*;
        assert_eq!(ChartPeriod::offered(60), [Month, Quarter]);
        assert_eq!(ChartPeriod::offered(269), [Month, Quarter, All]);
        assert_eq!(ChartPeriod::offered(365), [Month, Quarter, All]);
        assert_eq!(ChartPeriod::offered(731), [Month, Quarter, Year, All]);
    }

    #[test]
    fn a_chart_period_is_cut_from_the_known_days() {
        let known = |days: u64| -> Vec<(NaiveDate, i64)> {
            let first = day("2026-12-24") - Days::new(days - 1);
            (0..days).map(|i| (first + Days::new(i), 0)).collect()
        };
        let history = known(400);
        let cut = |period: ChartPeriod| {
            let (days, span) = period.cut(&history);
            (days.len(), span)
        };
        assert_eq!(cut(ChartPeriod::Year), (365, 365));
        assert_eq!(cut(ChartPeriod::All), (400, 400));
        assert_eq!(ChartPeriod::Quarter.cut(&known(20)).1, 90);
        let own = ChartPeriod::Between(day("2026-03-01"), day("2026-03-31"));
        let (days, span) = own.cut(&history);
        assert_eq!((days[0].0, span), (day("2026-03-01"), 31));
        assert_eq!(days[30].0, day("2026-03-31"));
        // Other days can be known later on.
        assert_eq!(own.fit(&history), own);
        assert_eq!(own.fit(&known(100)), ChartPeriod::Month);
        assert_eq!(ChartPeriod::Year.fit(&known(100)), ChartPeriod::Month);
        assert_eq!(own.fit(&[]), ChartPeriod::Month);
    }
}

#[cfg(test)]
mod category_tests {
    #[test]
    fn picker_keeps_direction_specific_rules() {
        let expenses = super::category_options(true);
        assert!(expenses.contains(&"Groceries"));
        assert!(!expenses.contains(&"Income"));
        assert!(!expenses.contains(&"Refund"));
        assert_eq!(
            super::category_options(false),
            ["People", "Transfer", "Income", "Refund"]
        );
    }
}
