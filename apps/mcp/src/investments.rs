//! Investments outside the OTP INR: shares from the Trade Republic export and
//! coins at Binance, how they were bought, and net worth with all of it.
use super::answers::{date, eur, moment, ordered, page_end};
use chrono::{DateTime, Local, NaiveDate};
use momoni_core::coins::{Amount, Move};
use momoni_core::investments::{INR_NAME, micros, worth};
use momoni_services::Finance;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const SHARES: &str = "Trade Republic shares";
const BINANCE: &str = "Binance";

#[derive(Serialize, JsonSchema)]
pub struct NetWorth {
    /// Every part added up. Null when the value of a part is not known.
    total: Option<String>,
    currency: &'static str,
    parts: Vec<Part>,
    /// Kinds of Binance Earn that Binance did not share, so the total can be too low.
    #[serde(skip_serializing_if = "Option::is_none")]
    binance_left_out: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Part {
    name: &'static str,
    value: Option<String>,
}

fn left_out(finance: &Finance) -> Option<String> {
    let kinds = finance.binance().left_out();
    (!kinds.is_empty()).then(|| kinds.to_owned())
}

/// The same parts as net worth on Overview.
pub fn net_worth(finance: &Finance) -> NetWorth {
    let mut parts = vec![];
    let mut accounts = finance.connections().iter().flat_map(|link| &link.accounts);
    if accounts.any(|a| !a.hidden) {
        parts.push(("Total cash", finance.total_cents().map(i128::from)));
    }
    let shares = finance.shares();
    if !shares.is_empty() {
        parts.push((SHARES, Some(shares.iter().map(|h| h.value).sum())));
    }
    let inr = finance.investments();
    if inr.tracking {
        parts.push((INR_NAME, Some(inr.portfolio().value)));
    }
    let binance = finance.binance();
    if binance.connected {
        parts.push((BINANCE, binance.total()));
    }
    let total: Option<i128> = parts.iter().map(|(_, value)| *value).sum();
    NetWorth {
        total: total.filter(|_| !parts.is_empty()).map(eur),
        currency: "EUR",
        parts: parts
            .into_iter()
            .map(|(name, value)| Part {
                name,
                value: value.map(eur),
            })
            .collect(),
        binance_left_out: left_out(finance),
    }
}

#[derive(Serialize, JsonSchema)]
pub struct Shares {
    currency: &'static str,
    /// All holdings at their last known price, without uninvested cash.
    value: String,
    cost: String,
    gain: String,
    /// The most valuable first.
    holdings: Vec<Share>,
    /// Names whose number of shares can be wrong, because the export has a change, such as a
    /// split, that Momoni cannot read. One can be missing from the holdings.
    unclear: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
struct Share {
    /// The ISIN, or a short code for crypto held at Trade Republic.
    symbol: String,
    name: String,
    units: String,
    /// Purchase cost of the units still held, with fees.
    cost: String,
    /// Null when no price is known. The value is then 0.
    price: Option<String>,
    price_date: NaiveDate,
    /// The price is from the owner's own last trade, because nothing newer is known.
    price_from_trade: bool,
    value: String,
    gain: String,
}

pub fn shares(finance: &Finance) -> Shares {
    let held = finance.shares();
    let value: i128 = held.iter().map(|h| h.value).sum();
    let cost: i128 = held.iter().map(|h| h.cost).sum();
    Shares {
        currency: "EUR",
        value: eur(value),
        cost: eur(cost),
        gain: eur(value - cost),
        holdings: held
            .into_iter()
            .map(|h| Share {
                symbol: h.isin,
                name: h.name,
                units: micros(h.units),
                cost: eur(h.cost),
                price: (h.price > 0).then(|| micros(h.price)),
                price_date: h.priced,
                price_from_trade: h.from_trade,
                value: eur(h.value),
                gain: eur(h.value - h.cost),
            })
            .collect(),
        unclear: finance.unclear_shares(),
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShareTradeQuery {
    /// First day, as YYYY-MM-DD.
    from: Option<String>,
    /// Last day, as YYYY-MM-DD.
    to: Option<String>,
    /// Text in the name or symbol. Upper and lower case match.
    search: Option<String>,
    /// How many to return. 50 unless set, at most 200.
    limit: Option<usize>,
    /// How many matches to skip. Use `next_offset` from the previous answer.
    offset: usize,
}

#[derive(Serialize, JsonSchema)]
pub struct ShareTrades {
    /// How many trades match, including those on other pages.
    matches: usize,
    trades: Vec<ShareTrade>,
    /// Pass this as `offset` to read on. Null on the last page.
    next_offset: Option<usize>,
}

#[derive(Serialize, JsonSchema)]
struct ShareTrade {
    date: NaiveDate,
    /// `in` for a purchase or free shares, `out` for a sale or payout, `unknown` for a change
    /// whose direction or size the export does not say.
    direction: &'static str,
    symbol: String,
    name: String,
    /// Null when the export does not say it.
    units: Option<String>,
    /// For one unit. Null when the export does not say it.
    price: Option<String>,
    /// Units times price, without fees. What was really paid is in `transactions`.
    value: Option<String>,
    /// Fees and taxes.
    fee: String,
    /// The export does not say everything about this change.
    unclear: bool,
}

pub fn share_trades(finance: &Finance, query: &ShareTradeQuery) -> Result<ShareTrades, String> {
    let (from, to) = (date(&query.from)?, date(&query.to)?);
    ordered(from, to)?;
    let search = query.search.as_deref().map(|s| s.trim().to_lowercase());
    // Saved oldest first.
    let found: Vec<_> = finance
        .share_trades()
        .iter()
        .rev()
        .map(|s| (s, finance.investment_name(&s.trade.isin)))
        .filter(|(s, _)| {
            from.is_none_or(|d| s.trade.date >= d) && to.is_none_or(|d| s.trade.date <= d)
        })
        .filter(|(s, name)| {
            search.as_deref().is_none_or(|text| {
                [*name, &s.name, &s.trade.isin]
                    .iter()
                    .any(|t| t.to_lowercase().contains(text))
            })
        })
        .collect();
    let end = page_end(query.limit, query.offset);
    Ok(ShareTrades {
        matches: found.len(),
        trades: found
            .iter()
            .take(end)
            .skip(query.offset)
            .map(|(s, name)| {
                let t = &s.trade;
                let units = t.units.abs();
                ShareTrade {
                    date: t.date,
                    direction: match t.units {
                        1.. => "in",
                        0 => "unknown",
                        _ => "out",
                    },
                    symbol: t.isin.clone(),
                    name: (*name).to_owned(),
                    units: (units > 0).then(|| micros(units)),
                    price: (t.price > 0).then(|| micros(t.price)),
                    value: (units > 0 && t.price > 0).then(|| eur(worth(units, t.price))),
                    fee: eur(t.fee),
                    unclear: s.unclear,
                }
            })
            .collect(),
        next_offset: (end < found.len()).then_some(end),
    })
}

#[derive(Serialize, JsonSchema)]
pub struct Crypto {
    /// False when Binance is not connected in Momoni.
    connected: bool,
    currency: &'static str,
    /// All coins that have a price. Null until the balances were read once.
    value: Option<String>,
    /// What the coins with a known cost cost together. Null when none is known.
    known_cost: Option<String>,
    /// Gain on the coins with a known cost only.
    known_gain: Option<String>,
    /// When Momoni last read the balances and prices from Binance.
    updated_at: Option<String>,
    /// Kinds of Earn that Binance did not share, so the value can be too low.
    #[serde(skip_serializing_if = "Option::is_none")]
    left_out: Option<String>,
    /// Spot and Earn together, the most valuable first.
    coins: Vec<Coin>,
}

#[derive(Serialize, JsonSchema)]
struct Coin {
    /// Ticker at Binance, such as BTC.
    asset: String,
    amount: String,
    /// EUR for one coin. Null when Binance cannot price it.
    price: Option<String>,
    value: Option<String>,
    /// What the coins still held cost. Null when the purchases do not explain them.
    cost: Option<String>,
    gain: Option<String>,
}

pub fn crypto(finance: &Finance) -> Crypto {
    let data = finance.binance();
    let mut coins: Vec<_> = data.every_coin().iter().map(|c| (c, c.value())).collect();
    coins.sort_by_key(|(_, value)| std::cmp::Reverse(*value));
    let known = data.known();
    Crypto {
        connected: data.connected,
        currency: "EUR",
        value: data.total().map(eur),
        known_cost: known.map(|(_, cost)| eur(cost)),
        known_gain: known.map(|(value, cost)| eur(value - cost)),
        updated_at: data
            .updated_at()
            .and_then(|at| DateTime::from_timestamp(at, 0))
            .map(moment),
        left_out: left_out(finance),
        coins: coins
            .into_iter()
            .map(|(coin, value)| {
                // Euros cost what they are worth.
                let cost = match &*coin.asset {
                    "EUR" => value,
                    asset => data.paid(asset),
                };
                Coin {
                    asset: coin.asset.clone(),
                    amount: coin.amount.to_string(),
                    price: coin.price.map(|p| p.to_string()),
                    value: value.map(eur),
                    cost: cost.map(eur),
                    gain: value.zip(cost).map(|(value, cost)| eur(value - cost)),
                }
            })
            .collect(),
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CryptoQuery {
    /// First day, as YYYY-MM-DD.
    from: Option<String>,
    /// Last day, as YYYY-MM-DD.
    to: Option<String>,
    /// Ticker of a coin that was received, given or paid as a fee, such as BTC.
    asset: Option<String>,
    /// How many to return. 50 unless set, at most 200.
    limit: Option<usize>,
    /// How many matches to skip. Use `next_offset` from the previous answer.
    offset: usize,
}

#[derive(Serialize, JsonSchema)]
pub struct CryptoHistory {
    /// How many entries match, including those on other pages.
    matches: usize,
    entries: Vec<CoinMove>,
    /// Pass this as `offset` to read on. Null on the last page.
    next_offset: Option<usize>,
}

#[derive(Serialize, JsonSchema)]
struct CoinMove {
    time: String,
    /// trade, convert, bought, sold, deposit, withdrawal, reward or dust (small rests swapped).
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    received: Option<Units>,
    #[serde(skip_serializing_if = "Option::is_none")]
    given: Option<Units>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fee: Option<Units>,
    /// What `received` cost in EUR. 0 for a reward, null when not known.
    cost_eur: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Units {
    asset: String,
    amount: String,
}

fn units(part: &Option<(String, Amount)>) -> Option<Units> {
    part.as_ref().map(|(asset, amount)| Units {
        asset: asset.clone(),
        amount: amount.to_string(),
    })
}

pub fn crypto_history(finance: &Finance, query: &CryptoQuery) -> Result<CryptoHistory, String> {
    let (from, to) = (date(&query.from)?, date(&query.to)?);
    ordered(from, to)?;
    let asset = query.asset.as_deref().map(str::trim);
    let about = |m: &Move, name: &str| {
        [&m.got, &m.gave, &m.fee]
            .into_iter()
            .flatten()
            .any(|(asset, _)| asset.eq_ignore_ascii_case(name))
    };
    // Saved oldest first.
    let found: Vec<_> = finance
        .binance()
        .moves()
        .iter()
        .rev()
        .filter_map(|m| Some((m, DateTime::from_timestamp_millis(m.at)?)))
        .filter(|(_, at)| {
            let day = at.with_timezone(&Local).date_naive();
            from.is_none_or(|d| day >= d) && to.is_none_or(|d| day <= d)
        })
        .filter(|(m, _)| asset.is_none_or(|name| about(m, name)))
        .collect();
    let end = page_end(query.limit, query.offset);
    Ok(CryptoHistory {
        matches: found.len(),
        entries: found
            .iter()
            .take(end)
            .skip(query.offset)
            .map(|(m, at)| CoinMove {
                time: moment(*at),
                // The rest of the id is a reference at Binance, which stays private.
                kind: m.id.split(' ').next().unwrap_or_default().to_owned(),
                received: units(&m.got),
                given: units(&m.gave),
                fee: units(&m.fee),
                cost_eur: m.eur.map(|eur| eur.to_string()),
            })
            .collect(),
        next_offset: (end < found.len()).then_some(end),
    })
}
