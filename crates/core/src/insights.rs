//! Analytics on booked EUR movements. Signed money stays in integer cents.
use super::Activity;
use chrono::{Datelike, NaiveDate};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

mod flow;
mod payee;
mod recurring;
pub use flow::{Branch, Portion};
pub use payee::{name_key, pretty};
pub use recurring::{Kind, Recurring, recurring};

pub const CATEGORIES: &[&str] = &[
    "Groceries",
    "Dining",
    "Transport",
    "Fuel",
    "Shopping",
    "Bills",
    "Taxes",
    "Subscriptions",
    "Travel",
    "Health",
    "Entertainment",
    "Cash",
    "People",
    "Bank",
    "Other",
    "Transfer",
    "Income",
    "Refund",
];
pub fn key(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn classify(a: &Activity, own: &BTreeSet<&str>) -> &'static str {
    if a.counterparty.as_deref().is_some_and(|id| own.contains(id)) {
        return "Transfer";
    }
    // A statement says what a payment is. Buying shares is not spending.
    match (a.kind.as_str(), a.cents > 0) {
        ("Trade" | "Move", _) => return "Transfer",
        ("Refund", true) => return "Refund",
        ("Interest" | "Dividend" | "Reward", true) => return "Income",
        ("Tax", false) => return "Taxes",
        ("Fee", false) => return "Bank",
        _ => {}
    }
    let name = key(&a.title);
    let merchant = crate::merchant::identify(&a.title);
    if matches!(
        name.as_str(),
        "to eur personal" | "from eur personal" | "to eur pro" | "from eur pro"
    ) || merchant.is_some_and(|m| m.category == "Transfer")
    {
        return "Transfer";
    }
    if a.cents > 0 {
        return if ["refund", "reversal", "vračilo"]
            .iter()
            .any(|s| name.contains(s))
        {
            "Refund"
        } else if payee::is_person(a) {
            "People"
        } else {
            "Income"
        };
    }
    if a.mcc == Some(6011)
        || name == "atm"
        || name.starts_with("atm ")
        || name.contains("dvig na bankomatu")
        || payee::is_atm(a)
    {
        return "Cash";
    }
    if let Some(merchant) = merchant {
        return merchant.category;
    }
    let tokens = format!(
        " {} ",
        name.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    );
    for (category, words) in [
        (
            "Groceries",
            "tus|tuš|supermarket|supermercato|supereta|market|pekarna|sofine mart",
        ),
        (
            "Dining",
            "glovo|restavracija|restavr|restaurant|ristorante|trattoria|pizzeria|pizza|burger|falafel|wok|tacos|tapas|fast food|gostilna|gostišče|gostisce|okrepčevalnica|okrepcevalnica|kozlovna|cafe|caffe|coffee|kavarna|kava|bar|bistro|sushi|brunch|pub|bakery|slaščičarna|slascicarna|sladoledarna|sladolednica|gelateria|eating point",
        ),
        (
            "Subscriptions",
            "youtube premium|anthropic|icloud|disney plus",
        ),
        ("Transport", "uber|bolt|lpp|vignette|parkomat"),
        ("Fuel", "omv"),
        ("Bills", "telekom slovenije|a1 slovenija"),
        ("Shopping", "cvetličarna|cvetlicarna"),
        ("Travel", "airbnb|wizz air"),
        ("Health", "lekarna|pharmacy|farmacia"),
    ] {
        if words.split('|').any(|w| tokens.contains(&format!(" {w} "))) {
            return category;
        }
    }
    match a.mcc {
        Some(5411 | 5422 | 5441 | 5451 | 5462 | 5499) => "Groceries",
        Some(5811..=5814) => "Dining",
        Some(5541 | 5542) => "Fuel",
        Some(4111 | 4112 | 4121 | 4131 | 4784 | 7523) => "Transport",
        Some(3000..=3999 | 4511 | 4722 | 7011) => "Travel",
        Some(4814 | 4899 | 4900) => "Bills",
        Some(5912 | 8011..=8099) => "Health",
        Some(6010 | 6011) => "Cash",
        Some(7832 | 7922 | 7996 | 7997) => "Entertainment",
        Some(5311 | 5399 | 5611..=5699 | 5732) => "Shopping",
        _ if payee::is_person(a) => "People",
        _ => "Other",
    }
}

/// Integration ids of both ends of a transfer between the user's own accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route<'a> {
    pub from: &'a str,
    pub to: &'a str,
}

pub struct Entry<'a> {
    pub bank: usize,
    pub slot: usize,
    pub label: &'a str,
    pub row: &'a Activity,
    pub date: NaiveDate,
    pub category: &'a str,
    pub route: Option<Route<'a>>,
}
impl Entry<'_> {
    pub fn display_name(&self) -> &str {
        let title = self.row.title.trim();
        if self.category == "Cash"
            && self.row.cents < 0
            && (self.row.mcc == Some(6011)
                || title.chars().all(|c| c.is_ascii_digit())
                || payee::is_atm(self.row)
                || title.to_lowercase().starts_with("atm")
                || title.to_lowercase().contains("dvig na bankomatu"))
        {
            return "ATM withdrawal";
        }
        crate::merchant::display(title)
    }
    /// The name to show. Selections and totals keep using `display_name`.
    pub fn label(&self) -> Cow<'_, str> {
        // The bank writes these names well, such as "TSMC (ADR)".
        if self.of_shares() {
            return Cow::Borrowed(self.row.title.trim());
        }
        pretty(self.display_name())
    }
    /// About an investment, so the title is the name of a company or a fund.
    pub fn of_shares(&self) -> bool {
        matches!(self.row.kind.as_str(), "Trade" | "Dividend")
    }
    /// Spending, even while the bank has it as pending: the money is already gone.
    pub fn outflow(&self) -> bool {
        self.row.cents < 0 && self.category != "Transfer"
    }
}

#[derive(Default)]
pub struct Summary {
    pub spent: i128,
    pub incoming: i128,
    pub refunds: i128,
    /// Money received from people. It offsets spending but is not income.
    pub from_people: i128,
    pub categories: BTreeMap<String, i128>,
    pub merchants: BTreeMap<String, i128>,
    /// Spending by day of the month, then by category.
    pub daily: BTreeMap<u32, BTreeMap<String, i128>>,
    category_merchants: BTreeMap<String, BTreeMap<String, i128>>,
}
impl Summary {
    /// Pending payments count, pending money in waits until it is booked.
    pub fn add(&mut self, e: &Entry<'_>) {
        if e.category == "Transfer" || !(e.row.settled || e.outflow()) {
            return;
        }
        let amount = i128::from(e.row.cents);
        if amount >= 0 {
            match e.category {
                "Refund" => self.refunds += amount,
                "People" => self.from_people += amount,
                _ => self.incoming += amount,
            }
        } else {
            self.spent -= amount;
            *self.categories.entry(e.category.into()).or_default() -= amount;
            let merchant = e.display_name().to_owned();
            *self.merchants.entry(merchant.clone()).or_default() -= amount;
            *self
                .category_merchants
                .entry(e.category.into())
                .or_default()
                .entry(merchant)
                .or_default() -= amount;
            *self
                .daily
                .entry(e.date.day())
                .or_default()
                .entry(e.category.into())
                .or_default() -= amount;
        }
    }
    pub fn net(&self) -> i128 {
        self.incoming + self.refunds + self.from_people - self.spent
    }
    pub fn savings_rate(&self) -> Option<f64> {
        (self.incoming > 0).then(|| 100. * self.net() as f64 / self.incoming as f64)
    }
}

pub fn ranked(map: &BTreeMap<String, i128>) -> Vec<(&str, i128)> {
    let mut list = map
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect::<Vec<_>>();
    list.sort_by_key(|(_, amount)| std::cmp::Reverse(*amount));
    list
}

pub fn booking_date(row: &Activity) -> Option<NaiveDate> {
    Some(chrono::DateTime::from_timestamp(row.timestamp, 0)?.date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(title: &str, cents: i64) -> Activity {
        Activity {
            title: title.into(),
            cents,
            settled: true,
            ..Default::default()
        }
    }
    fn entry<'a>(row: &'a Activity, category: &'a str, date: &str) -> Entry<'a> {
        Entry {
            bank: 0,
            slot: 0,
            label: "Personal",
            row,
            date: date.parse().unwrap(),
            category,
            route: None,
        }
    }
    #[test]
    fn money_and_rules() {
        let mut a = sample("SPAR Ljubljana", -1234);
        assert_eq!(classify(&a, &BTreeSet::new()), "Groceries");
        a.counterparty = Some("linked".into());
        assert_eq!(classify(&a, &BTreeSet::from(["linked"])), "Transfer");
        let mut s = Summary::default();
        for (c, v) in [
            ("Transfer", -5000),
            ("Transfer", 5000),
            ("Income", 10000),
            ("Dining", -4000),
            ("Refund", 1000),
            ("People", 500),
        ] {
            s.add(&entry(&sample("X", v), c, "2026-03-03"));
        }
        assert_eq!(
            (s.spent, s.net(), s.savings_rate()),
            (4000, 7500, Some(75.))
        );
        assert_eq!(Summary::default().savings_rate(), None);
    }
    #[test]
    fn pending_payments_are_spent_but_pending_money_in_waits() {
        let mut s = Summary::default();
        for (category, cents) in [
            ("Dining", -1930),
            ("Transfer", -5000),
            ("Income", 10_000),
            ("Refund", 1000),
            ("People", 500),
        ] {
            let mut row = sample("X", cents);
            row.settled = false;
            s.add(&entry(&row, category, "2026-03-03"));
        }
        assert_eq!((s.spent, s.net()), (1930, -1930));
        assert_eq!(s.daily[&3].values().sum::<i128>(), 1930);
    }
    #[test]
    fn identifies_cash_and_transfers_without_guessing_from_numbers() {
        let own = BTreeSet::new();
        let mut row = sample("12345", -100);
        assert_eq!(classify(&row, &own), "Other");
        assert_eq!(entry(&row, "Other", "2026-03-03").display_name(), "12345");
        assert_eq!(
            entry(&row, "Cash", "2026-03-03").display_name(),
            "ATM withdrawal"
        );
        row.mcc = Some(6011);
        assert_eq!(classify(&row, &own), "Cash");
        for (title, category) in [
            ("ATM Ljubljana", "Cash"),
            ("Trade Republic", "Transfer"),
            ("To EUR Personal", "Transfer"),
            ("CF Fitness d.o.o.", "Health"),
        ] {
            assert_eq!(classify(&sample(title, -100), &own), category);
        }
    }

    #[test]
    fn small_places_get_the_category_their_name_gives_away() {
        for (title, category) in [
            ("Kava Bar Borza", "Dining"),
            ("Bestero*sladolednica", "Dining"),
            ("SUMUP *PIZZA NA I", "Dining"),
            ("PE KOZLOVNA POSTNA", "Dining"),
            ("MARKET POBREZJE", "Groceries"),
            ("PARKOMAT VZPENJACA A", "Transport"),
            ("Cvetlicarna Maj", "Shopping"),
            ("BARKADA", "Other"),
        ] {
            assert_eq!(classify(&sample(title, -100), &BTreeSet::new()), category);
        }
    }
}
