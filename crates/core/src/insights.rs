//! Analytics on booked EUR movements. Signed money stays in integer cents.
use super::Activity;
use chrono::{Datelike, Months, NaiveDate};
use std::collections::{BTreeMap, BTreeSet};

mod flow;
pub use flow::{Branch, Portion};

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
        } else {
            "Income"
        };
    }
    if a.mcc == Some(6011)
        || name == "atm"
        || name.starts_with("atm ")
        || name.contains("dvig na bankomatu")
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
            "eurospin|tus|tuš|aldi|tesco|supermarket|pekarna|sofine mart",
        ),
        (
            "Dining",
            "glovo|restavracija|pizzeria|burger king|cafe|kavarna|bistro|sushi|brunch|pub|eating point",
        ),
        (
            "Subscriptions",
            "youtube premium|anthropic|icloud|disney plus",
        ),
        ("Transport", "easypark|uber|bolt|lpp|dars|vignette"),
        ("Fuel", "omv"),
        ("Bills", "telekom slovenije|telemach|a1 slovenija|gen i"),
        ("Shopping", "amazon|zara|zalando|mimovrste"),
        ("Travel", "airbnb|ryanair|booking com|wizz air"),
        ("Health", "lekarna|pharmacy"),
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
        _ => "Other",
    }
}

pub struct Entry<'a> {
    pub bank: usize,
    pub slot: usize,
    pub label: &'a str,
    pub row: &'a Activity,
    pub date: NaiveDate,
    pub category: &'a str,
}
impl Entry<'_> {
    pub fn display_name(&self) -> &str {
        let title = self.row.title.trim();
        if self.category == "Cash"
            && self.row.cents < 0
            && (self.row.mcc == Some(6011)
                || title.chars().all(|c| c.is_ascii_digit())
                || title.to_lowercase().starts_with("atm")
                || title.to_lowercase().contains("dvig na bankomatu"))
        {
            return "ATM withdrawal";
        }
        crate::merchant::display(title)
    }
    pub fn outflow(&self) -> bool {
        self.row.cents < 0 && self.category != "Transfer"
    }
}

#[derive(Default)]
pub struct Summary {
    pub spent: i128,
    pub incoming: i128,
    pub refunds: i128,
    pub categories: BTreeMap<String, i128>,
    pub merchants: BTreeMap<String, i128>,
    pub daily: BTreeMap<u32, i128>,
    category_merchants: BTreeMap<String, BTreeMap<String, i128>>,
}
impl Summary {
    pub fn add(&mut self, e: &Entry<'_>) {
        if !e.row.settled || e.category == "Transfer" {
            return;
        }
        let amount = i128::from(e.row.cents);
        if amount >= 0 {
            if e.category == "Refund" {
                self.refunds += amount
            } else {
                self.incoming += amount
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
            *self.daily.entry(e.date.day()).or_default() -= amount;
        }
    }
    pub fn net(&self) -> i128 {
        self.incoming + self.refunds - self.spent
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

// Conservative estimate: same account, payee and amount on consecutive months.
pub fn recurring(rows: &[Entry<'_>], month: NaiveDate) -> Vec<(String, i128)> {
    let mut matches = BTreeMap::new();
    for e in rows.iter().filter(|e| {
        e.row.settled
            && e.outflow()
            && e.date <= month
            && !matches!(e.row.title.as_str(), "Debit" | "Credit")
    }) {
        let id = (e.bank, e.slot, key(&e.row.title), e.row.cents);
        let dates = matches.entry(id).or_insert_with(Vec::new);
        dates.push((e.date, e.row.title.as_str()));
    }
    let mut found = vec![];
    for ((_, _, _, amount), mut dates) in matches {
        dates.sort_unstable();
        if let Some((date, title)) = dates.last()
            && date.with_day(1) == month.with_day(1)
            && dates.iter().any(|(d, _)| {
                d.checked_add_months(Months::new(1))
                    .is_some_and(|n| (n - *date).num_days().abs() <= 4)
            })
        {
            found.push((title.to_string(), -i128::from(amount)));
        }
    }
    found.sort_by_key(|v| std::cmp::Reverse(v.1));
    found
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
        ] {
            s.add(&entry(&sample("X", v), c, "2026-03-03"));
        }
        assert_eq!(
            (s.spent, s.net(), s.savings_rate()),
            (4000, 7000, Some(70.))
        );
        assert_eq!(Summary::default().savings_rate(), None);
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
    fn recurrence_requires_same_account() {
        let a = sample("Music", -999);
        let mut rows = [
            entry(&a, "Subscriptions", "2026-01-31"),
            entry(&a, "Subscriptions", "2026-02-28"),
        ];
        let end = rows[1].date;
        assert_eq!(recurring(&rows, end).len(), 1);
        rows[0].slot = 1;
        assert!(recurring(&rows, end).is_empty());
        let mut pending = sample("Music", -999);
        pending.settled = false;
        rows[0] = entry(&pending, "Subscriptions", "2026-01-31");
        assert!(recurring(&rows, end).is_empty());
    }
}
