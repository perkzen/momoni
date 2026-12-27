//! Investments, and the lines that say how fresh their values are.
use crate::draw::{self, bank, color};
use crate::overview::{binance_icon, import_bank};
use crate::types::*;
use chrono::NaiveDate;
use momoni_core::investments::{Holding, INR_NAME};
use momoni_services::{
    BANKS, Finance, icons,
    view::{self, Shades, money},
};

/// When the newest price of these holdings is from: the time today, else the
/// day.
fn updated(finance: &Finance, holdings: &[Holding], today: NaiveDate) -> Option<String> {
    let priced = holdings.iter().filter(|h| h.price > 0);
    let newest = priced.max_by_key(|h| (h.priced, finance.quoted_at(h)))?;
    let at = finance.quoted_at(newest).and_then(view::fresh_at);
    Some(match at {
        Some(at) if newest.priced == today => at,
        _ => view::price_day(newest.priced, today),
    })
}

pub fn price_state(finance: &Finance, holdings: &[Holding], today: NaiveDate) -> String {
    updated(finance, holdings, today)
        .map_or_else(|| "No prices yet".into(), |at| format!("Updated {at}"))
}

pub fn binance_state(finance: &Finance) -> String {
    let data = finance.binance();
    let updated = data.updated_at().and_then(view::fresh_at);
    if data.busy {
        return "Updating…".into();
    }
    if let Some(until) = data.paused().and_then(view::updated_at) {
        let shown = updated.map_or(String::new(), |at| format!("  ·  Values from {at}"));
        return format!("Binance asked for a pause until {until}{shown}");
    }
    match (data.failed().then_some(data.message).flatten(), updated) {
        (Some(error), Some(at)) => format!("{error} Showing values from {at}."),
        (Some(error), None) => error.into(),
        (None, Some(at)) => format!("Updated {at}"),
        (None, None) => "Waiting for the first values".into(),
    }
}

/// A share of the ring before its arc is drawn.
struct Slice {
    stake: Stake,
    shades: Shades,
    value: i128,
    share: f32,
    /// Uninvested cash is part of the total, but not a holding.
    cash: bool,
}

fn gain(cents: i128, base: i128) -> Gain {
    let (percent, way) = view::gain(cents, base);
    let euros = view::signed_total(cents);
    // Without a cost to compare with, the euros carry the color.
    let (amount, percent, side) = match percent {
        Some(percent) => (euros, percent, way),
        None => (String::new(), euros, cents.cmp(&0)),
    };
    // Without a percent there is no triangle either.
    let way = if amount.is_empty() {
        0.
    } else {
        f64::from(way as i8)
    };
    Gain {
        amount,
        percent,
        way,
        tone: match side {
            std::cmp::Ordering::Greater => color(view::GAIN),
            std::cmp::Ordering::Less => color(view::LOSS),
            std::cmp::Ordering::Equal => draw::MUTED.into(),
        },
    }
}

fn slice(key: String, icon: Icon, name: &str, value: i128, shades: Shades) -> Slice {
    Slice {
        stake: Stake {
            key,
            icon,
            name: name.into(),
            value: money(value),
            color: color(shades),
            ..Stake::default()
        },
        shades,
        value,
        share: 0.,
        cash: false,
    }
}

fn holding(finance: &Finance, h: &Holding, shades: Shades) -> Slice {
    let name = finance.investment_name(&h.isin);
    let icon = draw::icon(icons::company_icon(name));
    let mut slice = slice(h.isin.clone(), icon, name, h.value, shades);
    let price = if h.price > 0 {
        view::unit_price(h.price)
    } else {
        "No price yet".into()
    };
    slice.stake.below = format!("{}  ·  {price}", view::units(h.units));
    if h.price > 0 {
        slice.stake.gain = gain(h.value - h.cost, h.cost);
    }
    slice
}

/// One account with what it holds. Without a value the total above says it.
fn account(
    icon: Icon,
    name: &str,
    below: String,
    value: Option<String>,
    slices: &[Slice],
) -> InvestAccount {
    let share: f32 = slices.iter().map(|s| s.share).sum();
    // Binance has no parts until its first values arrive.
    let barred = value.is_some() && !slices.is_empty();
    let bar = slices
        .iter()
        .filter(|s| barred && s.share > 0.)
        .map(|s| Part {
            key: s.stake.key.clone(),
            color: s.stake.color.clone(),
            fraction: s.stake.fraction,
            ..Part::default()
        });
    InvestAccount {
        key: name.into(),
        icon,
        name: name.into(),
        below,
        value: value.map(crate::overview::figure).unwrap_or_default(),
        share: if barred {
            view::percent(share)
        } else {
            String::new()
        },
        bar: bar.collect(),
        rest: f64::from(1. - share).max(0.),
        lines: slices.iter().map(|s| s.stake.clone()).collect(),
        note: String::new(),
    }
}

impl Investments {
    pub fn new(finance: &Finance, today: NaiveDate) -> Self {
        let data = finance.investments();
        let shares = finance.shares();
        let unclear = finance.unclear_shares();
        let exported = !shares.is_empty() || !unclear.is_empty();
        let portfolio = data.tracking.then(|| data.portfolio());
        let binance = finance.binance();
        let crypto = binance.connected;
        let message = data.message.unwrap_or_default().into();
        if !exported && !crypto && portfolio.is_none() {
            let linked = finance.connections().iter().any(|link| link.linked());
            return Self {
                blank: Blank {
                    title: "Watch your investments grow".into(),
                    detail: if linked {
                        "Add shares or coins on your Mac, then copy again."
                    } else {
                        "Copy from your Mac to see shares and coins in one total."
                    }
                    .into(),
                    button: if linked {
                        "Copy again"
                    } else {
                        "Copy from your Mac"
                    }
                    .into(),
                    scene: "investments".into(),
                    ..Blank::default()
                },
                message,
                ..Self::default()
            };
        }

        // One part for every row below, in the same order.
        let mut slices: Vec<Slice> = shares
            .iter()
            .map(|h| holding(finance, h, view::SHARES))
            .collect();
        let own = slices.len();
        for coin in binance.coins() {
            let value = coin.value().unwrap_or_default();
            let mut part = slice(
                coin.asset.clone(),
                draw::coin(&coin.asset),
                icons::coin_name(&coin.asset),
                value,
                view::COINS,
            );
            // The value already says how many euros there are.
            if coin.asset != "EUR" {
                let each = coin.price.map(view::coin_price);
                let each = each.map_or(String::new(), |each| format!("  ·  {each}"));
                part.stake.below =
                    format!("{} {}{each}", view::coin_amount(coin.amount), coin.asset);
            }
            if let Some(cost) = binance.paid(&coin.asset) {
                part.stake.gain = gain(value - cost, cost);
            }
            slices.push(part);
        }
        let coins = slices.len() - own;
        if let Some(p) = &portfolio {
            slices.extend(
                p.holdings
                    .iter()
                    .map(|h| holding(finance, h, view::INR_HUE)),
            );
            let icon = draw::coin("EUR");
            let mut cash = slice("cash".into(), icon, "Euro", p.cash, view::IDLE_CASH);
            cash.cash = true;
            slices.push(cash);
        }
        let whole: i128 = slices.iter().map(|s| s.value.max(0)).sum();
        for s in &mut slices {
            s.share = s.value.max(0) as f32 / whole.max(1) as f32;
            s.stake.share = view::percent(s.share);
            s.stake.fraction = s.share.into();
        }
        let paths = draw::ring(&slices.iter().map(|s| s.share).collect::<Vec<_>>());
        let of = |hue: Shades, cash: bool| -> String {
            let arcs = slices.iter().zip(&paths);
            arcs.filter(|(s, _)| s.cash == cash && (cash || s.shades == hue))
                .map(|(_, path)| path.as_str())
                .collect()
        };

        let total = view::invested(&shares, portfolio.as_ref(), binance);
        let count = slices.iter().filter(|s| !s.cash).count();
        let mut page = Self {
            total_shown: !shares.is_empty() || data.tracking || crypto,
            total: crate::overview::figure(money(total.value)),
            known: total.known,
            gain: gain(total.change, total.base),
            without: total.without.unwrap_or_default().into(),
            binance_note: view::binance_note(binance).unwrap_or_default(),
            put_in: money(total.base),
            cash: portfolio.as_ref().map_or(String::new(), |p| money(p.cash)),
            ring_shares: of(view::SHARES, false),
            ring_coins: of(view::COINS, false),
            ring_inr: of(view::INR_HUE, false),
            ring_cash: of(view::IDLE_CASH, true),
            count: count.to_string(),
            noun: if count == 1 { "holding" } else { "holdings" }.into(),
            message,
            ..Self::default()
        };

        let (first, rest) = slices.split_at(own);
        let (second, inr) = rest.split_at(coins);
        if exported {
            let name = BANKS[import_bank()].name;
            let amounts = data.tracking || crypto;
            let mut card = account(
                bank(name),
                name,
                price_state(finance, &shares, today),
                amounts.then(|| money(view::totals(&shares).0)),
                first,
            );
            if !unclear.is_empty() {
                card.note = format!(
                    "Check the number of shares in {name}: {}. The export has a change that Momoni cannot read.",
                    unclear.join(", ")
                );
            }
            page.accounts.push(card);
        }
        if crypto {
            let value = binance.total();
            let amounts = exported || data.tracking;
            let shown = value.map_or_else(|| "Unavailable".into(), money);
            let mut card = account(
                binance_icon(),
                "Binance",
                binance_state(finance),
                amounts.then_some(shown),
                second,
            );
            card.note = if value.is_some() && second.is_empty() {
                "No coins with a value in spot or Earn.".into()
            } else {
                view::binance_missing(binance.left_out()).unwrap_or_default()
            };
            page.accounts.push(card);
        }
        if let Some(p) = &portfolio {
            let mut card = account(
                bank("OTP banka"),
                INR_NAME,
                price_state(finance, &p.holdings, today),
                (exported || crypto).then(|| money(p.value)),
                inr,
            );
            if p.cash < 0 {
                card.note = "Purchases are higher than deposits.".into();
            }
            page.accounts.push(card);
        }
        page
    }
}
