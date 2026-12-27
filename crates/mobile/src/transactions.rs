//! Transactions: every payment, and what each one was for.
use crate::draw;
use crate::overview::account_name;
use crate::types::*;
use chrono::{Datelike, NaiveDate};
use momoni_core::{
    euro,
    insights::{CATEGORIES, Entry},
};
use momoni_services::{
    BANKS, Finance,
    view::{self, Mark, Transaction},
};
use std::collections::BTreeSet;

/// What the owner narrowed the list to.
#[derive(Clone, Debug, Default)]
pub struct Query<'a> {
    /// "" for all of them, else "bank/slot".
    pub account: &'a str,
    /// "", "range" or the first day of a month.
    pub month: &'a str,
    pub category: &'a str,
    pub search: &'a str,
    /// The two picked days of a `range`, in either order. Without both of them
    /// nothing is left out.
    pub from: &'a str,
    pub to: &'a str,
    /// The path to a part of Spending, or "".
    pub part: &'a str,
}

/// The accounts that have payments to list, as (bank, slot).
pub fn listed(finance: &Finance) -> Vec<(usize, usize)> {
    finance
        .connections()
        .iter()
        .enumerate()
        .flat_map(|(bank, link)| {
            let shown = link.accounts.iter().enumerate().filter(move |(_, a)| {
                !a.hidden && (link.transactions_enabled || !a.activity.is_empty())
            });
            shown.map(move |(slot, _)| (bank, slot))
        })
        .collect()
}

pub fn account_choices(finance: &Finance, accounts: &[(usize, usize)]) -> Vec<Choice> {
    let all = Choice {
        value: String::new(),
        label: "All accounts".into(),
        icon: draw::symbol("Wallet"),
    };
    std::iter::once(all)
        .chain(accounts.iter().map(|&(bank, slot)| Choice {
            value: format!("{bank}/{slot}"),
            icon: draw::bank(BANKS[bank].name),
            label: account_name(
                finance,
                bank,
                &finance.connections()[bank].accounts[slot].label,
            ),
        }))
        .collect()
}

/// Why there is nothing to list, when no account has payments.
pub fn no_accounts(finance: &Finance, scene: &str, title: &str, connect: &str) -> Blank {
    let links = finance.connections();
    let linked = links.iter().any(|l| l.linked());
    let waiting = links.iter().enumerate().any(|(i, l)| {
        BANKS[i].provider.is_some() && l.linked() && !l.transactions_enabled && !l.busy
    });
    Blank {
        title: title.into(),
        detail: if waiting {
            "Momoni needs your permission to read your payments."
        } else if linked {
            "No payments from the accounts you show."
        } else {
            connect
        }
        .into(),
        button: if linked {
            "Manage banks"
        } else {
            "Connect a bank"
        }
        .into(),
        scene: scene.into(),
        ..Blank::default()
    }
}

/// What the banks want the owner to do before the list is whole.
pub fn notice(finance: &Finance) -> String {
    let mut ask = vec![];
    let mut stale = false;
    for (bank, link) in finance.connections().iter().enumerate() {
        if BANKS[bank].provider.is_none() {
            continue;
        }
        if link.linked() && !link.transactions_enabled && !link.busy {
            ask.push(BANKS[bank].name);
        }
        if link.transactions_enabled {
            stale |= link
                .accounts
                .iter()
                .any(|a| !a.hidden && (a.cached || a.error.is_some() || link.message.is_some()));
        }
    }
    if !ask.is_empty() {
        format!(
            "Allow {} payments in Settings to see them here.",
            ask.join(" and ")
        )
    } else if stale {
        "Showing saved activity. Check bank permissions.".into()
    } else {
        String::new()
    }
}

fn day(text: &str) -> Option<NaiveDate> {
    text.parse().ok()
}

/// The days between two picked ones, whichever was picked first.
fn range(one: &str, other: &str) -> Option<(NaiveDate, NaiveDate)> {
    let (one, other) = (day(one)?, day(other)?);
    Some((one.min(other), one.max(other)))
}

/// The first day with a payment, and today.
fn known(finance: &Finance, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let entries = finance.entries();
    let first = entries.iter().map(|e| e.date).filter(|d| *d <= today).min();
    (first.unwrap_or(today), today)
}

/// `month` is the one to show, or empty for that of the last picked day.
pub fn calendar(
    finance: &Finance,
    today: NaiveDate,
    month: &str,
    from: &str,
    to: &str,
) -> Calendar {
    Calendar::new(known(finance, today), range(from, to), day(month))
}

fn matches(e: &Entry<'_>, query: &Query<'_>, search: &str) -> bool {
    let account = query.account.is_empty() || query.account == format!("{}/{}", e.bank, e.slot);
    let period = match query.month {
        "" => true,
        "range" => {
            range(query.from, query.to).is_none_or(|(from, to)| (from..=to).contains(&e.date))
        }
        month => day(month).is_some_and(|m| e.date.with_day(1) == Some(m)),
    };
    account
        && period
        && (query.category.is_empty() || query.category == e.category)
        && view::found(e, search)
}

fn category_choices() -> Vec<Choice> {
    let choice = |value: &str, label: &str, symbol: &str| Choice {
        value: value.into(),
        label: label.into(),
        icon: draw::symbol(symbol),
    };
    std::iter::once(choice("", "All categories", "Tags"))
        .chain(CATEGORIES.iter().map(|name| choice(name, name, name)))
        .collect()
}

fn nothing(query: &Query<'_>, search: &str) -> Blank {
    let filtered = !query.account.is_empty()
        || !query.month.is_empty()
        || !query.category.is_empty()
        || !query.part.is_empty();
    let (title, detail) = if !search.is_empty() {
        let mut short: String = query.search.trim().chars().take(24).collect();
        if short.len() < query.search.trim().len() {
            short.push('…');
        }
        let detail = if filtered {
            "There may be some outside your filters."
        } else {
            "Try a shop, a category or an amount."
        };
        (format!("No results for “{short}”"), detail)
    } else if filtered {
        (
            "Nothing matches your filters".into(),
            "Try another period, account or category.",
        )
    } else {
        (
            "No payments yet".into(),
            "They show up here once your bank has some.",
        )
    };
    let button = match (!search.is_empty(), filtered) {
        (_, true) => "Clear filters",
        (true, false) => "Clear search",
        _ => "",
    };
    let filled = !search.is_empty() || filtered;
    Blank {
        title,
        detail: detail.into(),
        button: button.into(),
        scene: if filled { "search" } else { "payments" }.into(),
        ..Blank::default()
    }
}

impl Transactions {
    /// The first `shown` of the payments that match.
    pub fn new(finance: &Finance, today: NaiveDate, query: &Query<'_>, shown: usize) -> Self {
        let accounts = listed(finance);
        if accounts.is_empty() {
            return Self {
                blank: no_accounts(
                    finance,
                    "payments",
                    "Every payment in one list",
                    "Connect a bank to see and search your payments.",
                ),
                ..Self::default()
            };
        }
        let entries = finance.entries();
        let entries = || entries.iter().filter(|e| e.date <= today);
        let months: BTreeSet<NaiveDate> = entries().filter_map(|e| e.date.with_day(1)).collect();
        let pick = |value: &str, label: String| Choice {
            value: value.into(),
            label,
            ..Choice::default()
        };
        let mut periods = vec![
            pick("", "All time".into()),
            pick("range", "Custom range".into()),
        ];
        periods.extend(
            months
                .iter()
                .rev()
                .map(|m| pick(&m.to_string(), m.format("%B %Y").to_string())),
        );
        // A filter for what is gone would hide everything without saying why.
        let known = |choices: &[Choice], value: &str| choices.iter().any(|p| p.value == value);
        let accounts = account_choices(finance, &accounts);
        let categories = category_choices();
        let query = Query {
            account: if known(&accounts, query.account) {
                query.account
            } else {
                ""
            },
            month: if known(&periods, query.month) {
                query.month
            } else {
                ""
            },
            ..query.clone()
        };
        let search = query.search.trim().to_lowercase();
        // A tap in Spending names exact categories and shops, which no search can.
        let part = crate::spending::decode(query.part).pop();
        let found: Vec<_> = entries()
            .filter(|e| matches(e, &query, &search))
            .filter(|e| part.as_ref().is_none_or(|part| part.matches(e)))
            .collect();
        let mut days: Vec<Dated> = vec![];
        for e in found.iter().take(shown) {
            let payment = Transaction::from(*e);
            let name = account_name(finance, e.bank, e.label);
            let row = draw::row(&payment, payment.kind(), name);
            let key = e.date.to_string();
            match days.last_mut().filter(|day| day.key == key) {
                Some(day) => day.rows.push(row),
                None => days.push(Dated {
                    key,
                    name: view::day_heading(e.date, today),
                    rows: vec![row],
                }),
            }
        }
        Self {
            account: query.account.into(),
            month: query.month.into(),
            category: query.category.into(),
            nothing: if found.is_empty() {
                nothing(&query, &search)
            } else {
                Blank::default()
            },
            more: found.len().saturating_sub(shown) as f64,
            days,
            accounts,
            months: periods,
            categories,
            range: match range(query.from, query.to) {
                Some((from, to)) if query.month == "range" => view::span_name(from, to, today),
                _ => String::new(),
            },
            notice: notice(finance),
            part: part.map_or(String::new(), |part| part.label()),
            ..Self::default()
        }
    }
}

impl Detail {
    pub fn new(finance: &Finance, key: &str) -> Self {
        let entries = finance.entries();
        let Some(e) = entries
            .iter()
            .find(|e| format!("{}/{}/{}", e.bank, e.slot, e.row.id) == key)
        else {
            return Self::default();
        };
        let payment = Transaction::from(e);
        let debit = payment.cents < 0;
        // A category belongs to a name, and a card payment shares it with
        // every other shop.
        let named = payment.mark != Mark::Card;
        let row = draw::row(&payment, String::new(), String::new());
        let account = account_name(finance, e.bank, e.label);
        let sent = if named && !payment.title.eq_ignore_ascii_case(&payment.label) {
            payment.title.clone()
        } else {
            String::new()
        };
        let pending = if payment.pending {
            view::pending_note(debit, &payment.category, named).into()
        } else {
            String::new()
        };
        Self {
            key: key.into(),
            icon: row.icon,
            title: payment.label,
            below: format!("{account}  ·  {}", e.date.format("%-d %b %Y")),
            amount: euro(payment.cents),
            sent,
            pending,
            category: payment.category,
            categories: if named {
                view::category_options(debit)
                    .into_iter()
                    .map(|name| Line {
                        key: name.into(),
                        name: name.into(),
                        icon: draw::symbol(name),
                        ..Line::default()
                    })
                    .collect()
            } else {
                vec![]
            },
        }
    }
}
