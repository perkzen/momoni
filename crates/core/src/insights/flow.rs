//! Disjoint groups of booked expenses for a spending → category → merchant flow.
use super::{Summary, ranked};
use std::{cmp::Reverse, collections::BTreeMap};

#[derive(Debug)]
pub struct Portion {
    pub names: Vec<String>,
    pub cents: i128,
}

#[derive(Debug)]
pub struct Branch {
    pub category: Portion,
    pub merchants: Vec<Portion>,
}

fn portions(amounts: &BTreeMap<String, i128>, limit: usize) -> Vec<Portion> {
    let mut result = Vec::new();
    for (name, cents) in ranked(amounts) {
        if result.len() < limit {
            result.push(Portion {
                names: vec![name.into()],
                cents,
            });
        } else if let Some(last) = result.last_mut() {
            last.names.push(name.into());
            last.cents += cents;
        }
    }
    result
}

impl Summary {
    /// Keep a bounded number of labels without dropping the long tail. A merchant
    /// that appears in two categories contributes only its respective purchases to each.
    pub fn flow(&self, category_limit: usize, merchant_limit: usize) -> Vec<Branch> {
        if merchant_limit == 0 {
            return vec![];
        }
        let categories = portions(&self.categories, category_limit.min(merchant_limit));
        let mut branches = Vec::new();
        for category in categories {
            let mut shops = BTreeMap::new();
            for name in &category.names {
                if let Some(amounts) = self.category_merchants.get(name) {
                    for (merchant, cents) in amounts {
                        *shops.entry(merchant.clone()).or_default() += cents;
                    }
                }
            }
            branches.push((category, shops));
        }
        // Every category gets one place. The others go where the most money would
        // still be hidden behind a larger merchant, so loose change comes last.
        // Each place already taken counts against a category, to spread them out.
        let mut slots = vec![1; branches.len()];
        for _ in branches.len()..merchant_limit {
            let grouped = branches
                .iter()
                .zip(&slots)
                .enumerate()
                .filter(|(_, ((_, shops), slots))| **slots < shops.len())
                .max_by_key(|(i, ((_, shops), slots))| {
                    let rest = ranked(shops).into_iter().skip(**slots);
                    let hidden = rest.map(|(_, cents)| cents).sum::<i128>();
                    (hidden / **slots as i128, Reverse(*i))
                });
            let Some((i, _)) = grouped else { break };
            slots[i] += 1;
        }
        branches
            .into_iter()
            .zip(slots)
            .map(|((category, shops), slots)| Branch {
                category,
                merchants: portions(&shops, slots),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Activity, insights::Entry};

    fn add(s: &mut Summary, category: &str, title: &str, cents: i64, settled: bool) {
        let row = Activity {
            title: title.into(),
            cents,
            settled,
            ..Default::default()
        };
        s.add(&Entry {
            bank: 0,
            slot: 0,
            label: "",
            date: "2026-02-01".parse().unwrap(),
            category,
            route: None,
            row: &row,
        });
    }

    #[test]
    fn keeps_merchant_amounts_separate_across_categories_and_excludes_non_spending() {
        let mut s = Summary::default();
        for (cat, title, cents) in [
            ("Fuel", "Petrol BS West", -801),
            ("Fuel", "PETROL EAST", -200),
            ("Dining", "Petrol", -350),
            ("Transfer", "Bank", -700),
            ("Refund", "Petrol", 90),
            ("Income", "Payroll", 7000),
        ] {
            add(&mut s, cat, title, cents, true);
        }
        add(&mut s, "Dining", "Pending", -100, false);
        let branches = s.flow(5, 9);
        assert_eq!(branches.len(), 2);
        assert_eq!(branches[0].category.names, ["Fuel"]);
        assert_eq!(branches[0].merchants[0].names, ["Petrol"]);
        assert_eq!(branches[0].merchants[0].cents, 1001);
        assert_eq!(branches[1].merchants[0].cents, 350);
        assert_eq!(s.flow(1, 1)[0].merchants[0].cents, 1351);
    }

    #[test]
    fn extra_places_go_to_the_most_hidden_money_before_loose_change() {
        let mut s = Summary::default();
        for (category, title, cents) in [
            ("Transport", "Garage", -20_000),
            ("Transport", "Meter", -100),
            ("Shopping", "Shoes", -9_000),
            ("Shopping", "Books", -5_000),
            ("Shopping", "Lamps", -4_000),
        ] {
            add(&mut s, category, title, cents, true);
        }
        let shown = |limit| {
            s.flow(5, limit)
                .iter()
                .map(|b| b.merchants.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(2), [1, 1]);
        assert_eq!(shown(3), [1, 2]);
        assert_eq!(shown(4), [1, 3]);
        assert_eq!(shown(5), [2, 3]);
    }

    #[test]
    fn every_cent_and_name_appears_once_even_when_grouped() {
        let mut s = Summary::default();
        assert!(s.flow(5, 9).is_empty());
        for i in 0..12 {
            for j in 0..11 {
                add(
                    &mut s,
                    &format!("Category {i}"),
                    &format!("Shop {j}"),
                    -((i + j) % 3 + 1),
                    true,
                );
            }
        }
        for limit in 1..=15 {
            let branches = s.flow(5, limit);
            assert!(branches.len() <= 5);
            assert_eq!(
                branches.iter().map(|b| b.merchants.len()).sum::<usize>(),
                limit
            );
            assert_eq!(
                branches.iter().map(|b| b.category.cents).sum::<i128>(),
                s.spent
            );
            let mut names = Vec::new();
            for branch in branches {
                names.extend(branch.category.names);
                assert_eq!(
                    branch.merchants.iter().map(|m| m.cents).sum::<i128>(),
                    branch.category.cents
                );
                let mut shops: Vec<_> =
                    branch.merchants.into_iter().flat_map(|m| m.names).collect();
                shops.sort();
                assert!(shops.iter().eq(s.merchants.keys()));
            }
            names.sort();
            assert!(names.iter().eq(s.categories.keys()));
        }
    }
}
