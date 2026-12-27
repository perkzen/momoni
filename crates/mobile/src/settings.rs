//! Settings: the banks, the keys and the lock.
use crate::draw::{self, color};
use crate::investments::{binance_state, price_state};
use crate::types::*;
use chrono::{DateTime, NaiveDate, Utc};
use momoni_services::{BANKS, Connection, ConnectionStatus, Finance, view};

/// What a bank of Enable Banking must send the browser back to.
pub const CALLBACK: &str = "https://127.0.0.1:28787/otp";

fn last_payment(link: &Connection) -> Option<String> {
    let rows = link.accounts.iter().flat_map(|a| &a.activity);
    let last = rows.map(|row| row.timestamp).max()?;
    let day = DateTime::from_timestamp(last, 0)?;
    Some(day.format("Payments up to %-d %b %Y").to_string())
}

fn detail(link: &Connection, imported: bool, from_mac: bool) -> String {
    let count = link.accounts.len();
    let unit = if count == 1 { "account" } else { "accounts" };
    let access = if link.transactions_enabled {
        "Balances and transactions"
    } else {
        "Balances only"
    };
    match (link.status(), link.message) {
        (ConnectionStatus::Limited, _) => {
            let next = link.next_check().filter(|at| *at > Utc::now().timestamp());
            match next.and_then(view::updated_at) {
                Some(time) => format!("Bank limit reached  ·  Updates after {time}"),
                None => "Bank limit reached  ·  Updates soon".into(),
            }
        }
        (ConnectionStatus::Checking, _) => "Checking…".into(),
        // Approving here could end the approval that the Mac uses.
        (ConnectionStatus::Reconnect, _) if from_mac => {
            "Renew access on your Mac, then copy again.".into()
        }
        (_, Some(message)) => message.into(),
        _ if imported => last_payment(link).unwrap_or_default(),
        _ => format!("{count} {unit}  ·  {access}"),
    }
}

fn picks(options: &[(&str, &str)]) -> Vec<Pick> {
    let pick = |&(value, label): &(&str, &str)| Pick {
        value: value.into(),
        label: label.into(),
    };
    options.iter().map(pick).collect()
}

/// The Mac's menu of a linked bank.
fn options(payments: bool, imported: bool) -> Vec<Pick> {
    if imported {
        return picks(&[
            ("manage", "Manage accounts"),
            ("import", "Import CSV"),
            ("remove", "Remove"),
        ]);
    }
    let access = if payments {
        "Renew access"
    } else {
        "Enable transactions"
    };
    picks(&[
        ("manage", "Manage accounts"),
        ("refresh", "Refresh"),
        ("renew", access),
        ("remove", "Disconnect"),
    ])
}

fn bank(finance: &Finance, index: usize, url: &str) -> Bank {
    let link = &finance.connections()[index];
    let info = &BANKS[index];
    let imported = info.provider.is_none();
    let state = if !link.choices().is_empty() {
        "choosing"
    } else if link.pending() {
        "waiting"
    } else if link.linked() {
        "linked"
    } else if link.busy {
        "busy"
    } else if imported {
        "import"
    } else {
        "new"
    };
    let (status, tone, ground) = match link.status() {
        ConnectionStatus::Reconnect => {
            ("Reconnect", color(view::WARN), draw::wash(view::WARN, 0x1f))
        }
        ConnectionStatus::Limited => ("Paused", draw::MUTED.into(), draw::wash(view::MUTED, 0x1f)),
        ConnectionStatus::Error => (
            "Connection error",
            color(view::BAD),
            draw::wash(view::BAD, 0x1f),
        ),
        ConnectionStatus::Checking | ConnectionStatus::Connected => {
            ("", String::new(), String::new())
        }
    };
    let accounts = link.accounts.iter().enumerate();
    let kept = if info.id == "otp" && finance.investments().tracking {
        " Your INR deposits stay in Investments."
    } else {
        ""
    };
    Bank {
        index: index as f64,
        icon: draw::bank(info.name),
        name: info.name.into(),
        detail: match state {
            "linked" => detail(link, imported, finance.from_mac()),
            "new" => link
                .message
                .or(info.provider.map(|p| p.name))
                .unwrap_or_default()
                .into(),
            "import" => link.message.unwrap_or("Transaction export").into(),
            "waiting" => link
                .message
                .unwrap_or("Approve at your bank, then paste the address it ends on.")
                .into(),
            "choosing" => "Choose accounts".into(),
            _ => format!("Connecting to {}…", info.name),
        },
        status: if state == "linked" { status } else { "" }.into(),
        tone,
        wash: ground,
        state: state.into(),
        imported,
        url: url.into(),
        options: options(link.transactions_enabled, imported),
        accounts: accounts
            .map(|(slot, a)| Toggle {
                key: slot.to_string(),
                label: view::account_kind(&a.label),
                on: !a.hidden,
            })
            .collect(),
        choices: link
            .choices()
            .iter()
            .enumerate()
            .map(|(n, choice)| Pick {
                value: n.to_string(),
                label: choice.label.clone(),
            })
            .collect(),
        removal: if imported {
            "This removes its payments, shares and balance history from this iPhone. You can \
             import the export again."
                .into()
        } else {
            format!(
                "This removes the saved session, activity and balance history from this \
                 iPhone.{kept} To revoke access, use your bank or Enable Banking."
            )
        },
    }
}

impl Settings {
    /// `pages` holds the sign-in page of each bank that is waiting.
    pub fn new(finance: &Finance, today: NaiveDate, pages: &[String], key: bool) -> Self {
        let binance = finance.binance();
        let shares = finance.shares();
        Self {
            banks: (0..finance.connections().len())
                .map(|i| bank(finance, i, &pages[i]))
                .collect(),
            key,
            callback: CALLBACK.into(),
            setup: BANKS
                .iter()
                .find_map(|b| b.provider)
                .map(|p| p.setup_url)
                .unwrap_or_default()
                .into(),
            filled: binance.connected
                || finance.investments().tracking
                || finance.connections().iter().any(|link| link.linked()),
            binance: binance.connected,
            binance_options: picks(&[
                ("refresh", "Refresh"),
                ("key", "Change key…"),
                ("remove", "Disconnect"),
            ]),
            binance_busy: binance.busy,
            binance_detail: if binance.connected {
                binance_state(finance)
            } else if binance.busy {
                "Checking the key…".into()
            } else {
                // Why a key was refused, also when nobody waited for it.
                let words = binance.message.unwrap_or("Crypto, with a read-only key");
                words.into()
            },
            binance_setup: momoni_services::binance::SETUP_URL.into(),
            prices: finance.investments().prices,
            prices_detail: match finance.investments().message {
                _ if !finance.investments().prices => {
                    "Lang & Schwarz, for your shares and ETFs".into()
                }
                Some(error) => error.into(),
                None if shares.is_empty() => "Lang & Schwarz".into(),
                None => price_state(finance, &shares, today),
            },
            version: env!("CARGO_PKG_VERSION").into(),
            ..Self::default()
        }
    }
}
