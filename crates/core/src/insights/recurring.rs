//! Find subscriptions and regular bills from the rhythm of booked payments.
use super::Entry;
use chrono::{Days, Months, NaiveDate};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Subscription,
    Bill,
    /// A known subscription service that has charged only once so far.
    Once,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recurring {
    pub kind: Kind,
    pub name: String,
    pub category: String,
    pub bank: usize,
    pub slot: usize,
    pub account: String,
    /// Latest charge, as a positive amount.
    pub cents: i64,
    /// The price before its latest change.
    pub previous: Option<i64>,
    pub every_months: u32,
    pub charges: usize,
    pub last: NaiveDate,
    pub next: NaiveDate,
}

impl Recurring {
    pub fn yearly(&self) -> i128 {
        i128::from(self.cents) * 12 / i128::from(self.every_months)
    }
}

type Charge = (NaiveDate, i64);

// Booking dates move around weekends and month ends.
fn months_between(from: NaiveDate, to: NaiveDate) -> Option<u32> {
    let days = (to - from).num_days();
    (1..=3).find(|n| (days as f32 - *n as f32 * 30.44).abs() <= 5.)
}

fn similar(a: i64, b: i64) -> bool {
    a.abs_diff(b) * 100 <= a.min(b).unsigned_abs() * 35
}

/// Follow one price backwards from its newest charge. Prefer an identical
/// amount, so orders from the same company do not replace the fixed fee.
fn chain(charges: &[Charge], head: usize, known: bool) -> Vec<(usize, u32)> {
    let mut found = vec![(head, 1)];
    loop {
        let (at, _) = *found.last().unwrap();
        let (date, cents) = charges[at];
        let next = charges
            .iter()
            .enumerate()
            .filter_map(|(i, &(earlier, amount))| {
                let months = months_between(earlier, date)?;
                // Two months can arrive as one double charge.
                let scaled = amount * i64::from(months);
                if months > 1 && !known || !similar(amount, cents) && !similar(scaled, cents) {
                    return None;
                }
                Some((months, amount.abs_diff(cents), i))
            })
            .min();
        let Some((months, _, i)) = next else {
            return found;
        };
        found.last_mut().unwrap().1 = months;
        found.push((i, months));
    }
}

fn plausible(prices: &[i64], known: bool, category: &str) -> bool {
    let steps = prices.windows(2).filter(|w| w[0] != w[1]).count();
    if known {
        return prices.len() >= 2;
    }
    match category {
        // Usage changes a utility bill every month.
        "Bills" => prices.len() >= 3,
        // Repeated shopping needs a stronger signal than a monthly fee.
        "Groceries" | "Fuel" | "Shopping" | "Dining" | "Transport" => {
            prices.len() >= 3 && steps == 0
        }
        _ => prices.len() >= 3 && steps <= 1,
    }
}

/// A subscription that still runs has charged in this time. Prices from years
/// ago would only hide its rhythm.
const RECENT: u64 = 90;

/// Active on `today`, soonest next charge first within each kind.
pub fn recurring(rows: &[Entry<'_>], today: NaiveDate) -> Vec<Recurring> {
    let since = today - Days::new(RECENT - 1);
    let mut groups = BTreeMap::<_, (&Entry<'_>, Vec<Charge>)>::new();
    for e in rows.iter().filter(|e| {
        e.row.settled
            && e.outflow()
            && (since..=today).contains(&e.date)
            && !matches!(e.category, "Cash" | "People")
            && !matches!(e.row.title.as_str(), "Debit" | "Credit")
    }) {
        let cents = -e.row.cents;
        if cents < 100 && e.category != "Subscriptions" {
            continue;
        }
        groups
            .entry((e.bank, e.slot, e.display_name(), e.category))
            .or_insert_with(|| (e, vec![]))
            .1
            .push((e.date, cents));
    }
    let mut found = vec![];
    for (e, mut charges) in groups.into_values() {
        charges.sort_unstable_by(|a, b| b.cmp(a));
        let known = e.category == "Subscriptions";
        let only = charges.len() == 1;
        let item = |kind, charge: Charge, previous, every_months, count| Recurring {
            kind,
            name: e.display_name().into(),
            category: e.category.into(),
            bank: e.bank,
            slot: e.slot,
            account: e.label.into(),
            cents: charge.1,
            previous,
            every_months,
            charges: count,
            last: charge.0,
            next: charge.0 + Months::new(every_months),
        };
        let active = |r: &Recurring| today <= r.next + Days::new(7);
        let mut head = 0;
        while head < charges.len() {
            let links = chain(&charges, head, known);
            let prices = links.iter().map(|(i, _)| charges[*i].1).collect::<Vec<_>>();
            if !plausible(&prices, known, e.category) {
                head += 1;
                continue;
            }
            let every = links[0].1;
            // A double charge covers more time. It is not a higher price.
            let previous = links
                .iter()
                .all(|(_, months)| *months == 1)
                .then(|| prices.iter().copied().find(|p| *p != prices[0]))
                .flatten();
            let kind = if matches!(e.category, "Taxes" | "Bills" | "Bank" | "Other") {
                Kind::Bill
            } else {
                Kind::Subscription
            };
            found.push(item(kind, charges[head], previous, every, links.len()));
            let used = links.iter().map(|(i, _)| *i).collect::<Vec<_>>();
            let mut i = 0;
            charges.retain(|_| {
                i += 1;
                !used.contains(&(i - 1))
            });
        }
        if known && only {
            found.push(item(Kind::Once, charges[0], None, 1, 1));
        }
        found.retain(|r| active(r));
    }
    found.sort_by(|a, b| (a.kind, a.next, &a.name).cmp(&(b.kind, b.next, &b.name)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Activity;

    fn detect(rows: &[(&str, &str, i64, &str)], today: &str) -> Vec<Recurring> {
        let rows = rows
            .iter()
            .map(|(title, category, cents, date)| {
                let row = Activity {
                    title: (*title).into(),
                    cents: -cents,
                    settled: true,
                    ..Default::default()
                };
                (row, *category, date.parse().unwrap())
            })
            .collect::<Vec<_>>();
        let entries = rows
            .iter()
            .map(|(row, category, date)| Entry {
                bank: 0,
                slot: 0,
                label: "",
                row,
                date: *date,
                category,
                route: None,
            })
            .collect::<Vec<_>>();
        recurring(&entries, today.parse().unwrap())
    }

    #[test]
    fn finds_the_fee_between_orders_and_visits() {
        let found = detect(
            &[
                ("Wolt", "Dining", 2210, "2026-03-20"),
                ("Wolt", "Dining", 500, "2026-03-10"),
                ("Wolt", "Dining", 1830, "2026-02-11"),
                ("Wolt", "Dining", 500, "2026-02-08"),
                ("Wolt", "Dining", 500, "2026-01-09"),
                ("Shape House", "Health", 200, "2026-03-19"),
                ("Shape House", "Health", 4000, "2026-03-15"),
                ("Shape House", "Health", 4000, "2026-02-15"),
                ("Shape House", "Health", 3000, "2026-01-15"),
            ],
            "2026-03-21",
        );
        let short = found
            .iter()
            .map(|r| (r.name.as_str(), r.cents, r.previous, r.charges))
            .collect::<Vec<_>>();
        assert_eq!(
            short,
            [("Wolt", 500, None, 3), ("Shape House", 4000, Some(3000), 3)]
        );
        assert_eq!(found[0].next, "2026-04-10".parse().unwrap());
    }

    #[test]
    fn known_services_need_two_charges_and_can_skip_a_month() {
        let found = detect(
            &[
                ("Netflix", "Subscriptions", 1000, "2026-02-28"),
                ("Netflix", "Subscriptions", 1000, "2026-01-31"),
                ("Hetzner", "Subscriptions", 1200, "2026-03-19"),
                ("Hetzner", "Subscriptions", 600, "2026-01-19"),
                ("Grok", "Subscriptions", 3000, "2026-03-01"),
                ("Tax office", "Taxes", 5000, "2026-03-18"),
                ("Tax office", "Taxes", 5000, "2026-02-18"),
                ("Tax office", "Taxes", 5000, "2026-01-18"),
            ],
            "2026-03-21",
        );
        let short = found
            .iter()
            .map(|r| (r.name.as_str(), r.kind, r.every_months, r.yearly()))
            .collect::<Vec<_>>();
        assert_eq!(
            short,
            [
                ("Netflix", Kind::Subscription, 1, 12_000),
                ("Hetzner", Kind::Subscription, 2, 7_200),
                ("Tax office", Kind::Bill, 1, 60_000),
                ("Grok", Kind::Once, 1, 36_000),
            ]
        );
        assert_eq!(found[1].previous, None);
    }

    #[test]
    fn ignores_shopping_people_and_stopped_payments() {
        let monthly = |title, category, cents: [i64; 3]| {
            [
                (title, category, cents[0], "2026-03-02"),
                (title, category, cents[1], "2026-02-02"),
                (title, category, cents[2], "2026-01-02"),
            ]
        };
        for (title, category, cents) in [
            ("Shop", "Groceries", [1000, 1100, 1100]),
            ("Bakery", "Other", [1000, 1100, 1200]),
            ("ANA N.", "People", [1000; 3]),
            ("ATM", "Cash", [1000; 3]),
        ] {
            assert_eq!(detect(&monthly(title, category, cents), "2026-03-10"), []);
        }
        let music = monthly("Spotify", "Subscriptions", [999; 3]);
        assert_eq!(detect(&music, "2026-04-09").len(), 1);
        assert_eq!(detect(&music, "2026-04-10"), []);
        assert_eq!(detect(&music[..1], "2026-03-10")[0].kind, Kind::Once);
    }

    #[test]
    fn accounts_are_separate() {
        let rows = ["2026-02-02", "2026-03-02"].map(|date| {
            (
                Activity {
                    title: "Spotify".into(),
                    cents: -999,
                    settled: true,
                    ..Default::default()
                },
                date.parse::<NaiveDate>().unwrap(),
            )
        });
        let entries = rows.iter().enumerate().map(|(slot, (row, date))| Entry {
            bank: 0,
            slot,
            label: "",
            row,
            date: *date,
            category: "Subscriptions",
            route: None,
        });
        let found = recurring(&entries.collect::<Vec<_>>(), rows[1].1);
        assert!(found.iter().all(|r| r.kind == Kind::Once));
    }
}
