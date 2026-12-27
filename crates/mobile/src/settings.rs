//! Settings: what came from the Mac, and what it needs from the owner.
use crate::draw;
use crate::types::*;
use chrono::Utc;
use momoni_services::{BANKS, Connection, ConnectionStatus, Finance, view};

/// Approving on the iPhone could end the approval that the Mac uses, so all of
/// that is done there.
fn trouble(link: &Connection) -> Option<String> {
    if !link.linked() {
        return None;
    }
    let detail = match link.status() {
        ConnectionStatus::Reconnect => "Renew access on your Mac, then copy again.",
        ConnectionStatus::Limited => {
            let next = link.next_check().filter(|at| *at > Utc::now().timestamp());
            return Some(match next.and_then(view::updated_at) {
                Some(time) => format!("Bank limit reached. Updates after {time}."),
                None => "Bank limit reached. Updates soon.".into(),
            });
        }
        ConnectionStatus::Error => {
            let errors = link.accounts.iter().find_map(|a| a.error);
            link.message.or(errors)?
        }
        _ if !link.transactions_enabled => "Enable transactions on your Mac, then copy.",
        ConnectionStatus::Checking | ConnectionStatus::Connected => return None,
    };
    Some(detail.into())
}

impl Settings {
    /// `arrived` is when the saved data was put on this iPhone.
    pub fn new(finance: &Finance, arrived: Option<i64>) -> Self {
        let links = || BANKS.iter().zip(finance.connections());
        let banks = links().filter(|(bank, _)| bank.provider.is_some());
        let troubles = banks.filter_map(|(bank, link)| {
            Some(Line {
                key: bank.id.into(),
                icon: draw::bank(bank.name),
                name: bank.name.into(),
                below: trouble(link)?,
                ..Line::default()
            })
        });
        let binance = finance.binance();
        let coins = binance.message.filter(|_| binance.connected);
        let coins = coins.map(|message| Line {
            key: "binance".into(),
            icon: crate::overview::binance_icon(),
            name: "Binance".into(),
            below: message.into(),
            ..Line::default()
        });
        let arrived = arrived.filter(|_| finance.from_mac());
        Self {
            open: true,
            filled: binance.connected
                || finance.investments().tracking
                || links().any(|(_, link)| link.linked()),
            copied: arrived.and_then(view::copied_at).unwrap_or_default(),
            troubles: troubles.chain(coins).collect(),
            version: env!("CARGO_PKG_VERSION").into(),
            ..Self::default()
        }
    }
}
