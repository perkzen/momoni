//! How the coins at Binance were bought, to know what they cost. Each `Source`
//! is one list at Binance. A check reads what is new since the last one.
use super::{HOST, Http, Key, Read, Refusal, Reply, amount, asset};
use chrono::NaiveDateTime;
use momoni_core::coins::{Amount, Coin, Move};
use serde_json::Value;
use std::{collections::HashMap, thread::sleep, time::Duration};

const DAY: i64 = 86_400_000;
/// Binance opened in July 2017.
const OPENED: i64 = 1_499_990_400_000;
/// A payment can take days to complete, so a check looks back this far.
const OVERLAP: i64 = 7 * DAY;
/// What a coin can be traded against. Pairs that closed keep their trades.
const QUOTES: [&str; 13] = [
    "EUR", "USDT", "USDC", "BUSD", "FDUSD", "TUSD", "BTC", "ETH", "BNB", "EURI", "GBP", "TRY",
    "DAI",
];
/// Coins that only stand for money need no price from the past.
const MONEY: [&str; 10] = [
    "USD", "USDT", "USDC", "BUSD", "FDUSD", "TUSD", "EURI", "GBP", "TRY", "DAI",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// One pair, such as BTC and EUR.
    Trades(String, &'static str),
    Converts,
    /// Bought with a card, a bank transfer or the cash balance.
    Bought,
    Sold,
    Deposits,
    Withdrawals,
    Rewards,
    Dust,
}

/// Every list that can say what these coins cost.
pub fn sources(coins: &[Coin]) -> Vec<Source> {
    let held = coins.iter().filter(|coin| coin.asset != "EUR");
    let pairs = held.flat_map(|coin| {
        let quotes = QUOTES.iter().filter(|quote| **quote != coin.asset);
        quotes.map(|quote| Source::Trades(coin.asset.clone(), quote))
    });
    let lists = [
        Source::Bought,
        Source::Sold,
        Source::Converts,
        Source::Dust,
        Source::Rewards,
        Source::Deposits,
        Source::Withdrawals,
    ];
    pairs.chain(lists).collect()
}

/// What one check of one source brought.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub moves: Vec<Move>,
    /// Where the next check continues.
    pub next: i64,
    /// Binance does not share this list.
    pub refused: bool,
    /// It stopped before the end, and later sources would stop as well.
    pub stopped: bool,
}

impl Source {
    pub fn name(&self) -> String {
        match self {
            Self::Trades(coin, quote) => format!("trades {coin} {quote}"),
            Self::Converts => "converts".into(),
            Self::Bought => "bought".into(),
            Self::Sold => "sold".into(),
            Self::Deposits => "deposits".into(),
            Self::Withdrawals => "withdrawals".into(),
            Self::Rewards => "rewards".into(),
            Self::Dust => "dust".into(),
        }
    }

    pub fn fetch(&self, key: &Key, from: i64) -> Found {
        let ask = |http: &mut Http, read, query| {
            sleep(pause(read));
            http.send(read, query)
        };
        let Ok(mut http) = Http::new(HOST, key) else {
            return Found {
                next: from,
                stopped: true,
                ..Found::default()
            };
        };
        self.collect(from, |read, query| ask(&mut http, read, query))
    }

    fn collect(&self, from: i64, mut ask: impl FnMut(Read, String) -> Reply) -> Found {
        let mut found = Found {
            next: from,
            ..Found::default()
        };
        let mut prices = Past::default();
        let result = ask(Read::Time, String::new())
            .and_then(|body| body["serverTime"].as_i64().ok_or(Refusal::Unreadable))
            .and_then(|now| match self {
                Self::Trades(coin, quote) => trades(coin, quote, &mut found, &mut prices, &mut ask),
                _ => self.windows(now, &mut found, &mut prices, &mut ask),
            });
        match result {
            Ok(()) => (),
            // A pair that does not exist, or a product this account lacks.
            Err(Refusal::NotOffered | Refusal::Key) => found.refused = true,
            Err(_) => found.stopped = true,
        }
        found
    }

    fn read(&self) -> Read {
        match self {
            Self::Trades(..) => Read::Trades,
            Self::Converts => Read::Converts,
            Self::Bought | Self::Sold => Read::Payments,
            Self::Deposits => Read::Deposits,
            Self::Withdrawals => Read::Withdrawals,
            Self::Rewards => Read::Rewards,
            Self::Dust => Read::Dust,
        }
    }

    /// Read a list from the last check until now, some weeks at a time.
    fn windows(
        &self,
        now: i64,
        found: &mut Found,
        prices: &mut Past,
        ask: &mut impl FnMut(Read, String) -> Reply,
    ) -> Result<(), Refusal> {
        let most = match self {
            Self::Converts => 30 * DAY,
            Self::Rewards => 180 * DAY,
            _ => 90 * DAY,
        } - 1;
        let mut start = (found.next - OVERLAP).max(OPENED);
        let mut size = most;
        while start < now {
            let end = (start + size).min(now);
            let body = ask(self.read(), self.query(start, end))?;
            let (moves, all) = self.rows(&body).ok_or(Refusal::Unreadable)?;
            if !all {
                // More rows than fit in one answer.
                if size <= 60_000 {
                    return Err(Refusal::Unreadable);
                }
                size /= 2;
                continue;
            }
            for mut m in moves {
                prices.value(&mut m, ask)?;
                found.moves.push(m);
            }
            found.next = end;
            start = end + 1;
            size = most;
        }
        Ok(())
    }

    fn query(&self, start: i64, end: i64) -> String {
        match self {
            Self::Bought => {
                format!("transactionType=0&beginTime={start}&endTime={end}&page=1&rows=500")
            }
            Self::Sold => {
                format!("transactionType=1&beginTime={start}&endTime={end}&page=1&rows=500")
            }
            Self::Rewards => format!("startTime={start}&endTime={end}&limit=500"),
            Self::Dust => format!("startTime={start}&endTime={end}"),
            _ => format!("startTime={start}&endTime={end}&limit=1000"),
        }
    }

    /// The moves in one answer, and whether these are all of them.
    fn rows(&self, body: &Value) -> Option<(Vec<Move>, bool)> {
        let list = |rows: &Value, read: fn(&Value) -> Option<Option<Move>>| {
            let rows = rows.as_array()?;
            let moves: Option<Vec<_>> = rows.iter().map(read).collect();
            Some((moves?.into_iter().flatten().collect(), rows.len()))
        };
        Some(match self {
            Self::Trades(..) => return None,
            Self::Converts => {
                let more = body["moreData"].as_bool()?;
                (list(&body["list"], convert)?.0, !more)
            }
            Self::Bought | Self::Sold => {
                let read = match self {
                    Self::Bought => bought,
                    _ => sold,
                };
                // Without any rows the list itself can be missing.
                let total = body["total"].as_u64().unwrap_or(0) as usize;
                if total == 0 && body["data"].is_null() && body["success"] == true {
                    return Some((vec![], true));
                }
                let (moves, count) = list(&body["data"], read)?;
                (moves, count >= total)
            }
            Self::Deposits => {
                let (moves, count) = list(body, deposit)?;
                (moves, count < 1000)
            }
            Self::Withdrawals => {
                let (moves, count) = list(body, withdrawal)?;
                (moves, count < 1000)
            }
            Self::Rewards => {
                let (moves, count) = list(&body["rows"], reward)?;
                (moves, count < 500)
            }
            Self::Dust => {
                let mut moves = vec![];
                let sweeps = body["userAssetDribblets"].as_array()?;
                for sweep in sweeps {
                    moves.extend(list(&sweep["userAssetDribbletDetails"], dust)?.0);
                }
                (moves, sweeps.len() < 100)
            }
        })
    }
}

/// Time between requests, so that a long history stays far below the limits.
fn pause(read: Read) -> Duration {
    Duration::from_millis(match read {
        Read::Withdrawals => 7000,
        Read::Converts => 1200,
        Read::Trades | Read::Rewards | Read::Candle => 250,
        _ => 100,
    })
}

/// Every trade of one pair from the last known one, a thousand at a time.
fn trades(
    coin: &str,
    quote: &str,
    found: &mut Found,
    prices: &mut Past,
    ask: &mut impl FnMut(Read, String) -> Reply,
) -> Result<(), Refusal> {
    loop {
        let query = format!("symbol={coin}{quote}&fromId={}&limit=1000", found.next);
        let body = ask(Read::Trades, query)?;
        let rows = body.as_array().ok_or(Refusal::Unreadable)?;
        for row in rows {
            let (mut m, id) = trade(coin, quote, row).ok_or(Refusal::Unreadable)?;
            prices.value(&mut m, ask)?;
            found.moves.push(m);
            found.next = found.next.max(id + 1);
        }
        if rows.len() < 1000 {
            return Ok(());
        }
    }
}

fn trade(coin: &str, quote: &str, row: &Value) -> Option<(Move, i64)> {
    let id = row["id"].as_i64()?;
    let base = Some((coin.to_owned(), amount(&row["qty"])?));
    let money = Some((quote.to_owned(), amount(&row["quoteQty"])?));
    let (got, gave) = match row["isBuyer"].as_bool()? {
        true => (base, money),
        false => (money, base),
    };
    let fee = amount(&row["commission"])?;
    let m = Move {
        id: format!("trade {coin}{quote} {id}"),
        at: row["time"].as_i64()?,
        got,
        gave,
        fee: match fee.is_zero() {
            true => None,
            false => Some((asset(&row["commissionAsset"])?, fee)),
        },
        eur: None,
    };
    Some((m, id))
}

/// A number or a text, as the identifiers at Binance are both.
fn id(kind: &str, value: &Value) -> Option<String> {
    let id = match value {
        Value::String(id) if !id.is_empty() => id.clone(),
        Value::Number(id) => id.to_string(),
        _ => return None,
    };
    Some(format!("{kind} {id}"))
}

fn part(name: &Value, units: &Value) -> Option<Option<(String, Amount)>> {
    Some(Some((asset(name)?, amount(units)?)))
}

// Each reader returns None for a row it cannot read, and Some(None) for one
// that did not change any coins.

fn convert(row: &Value) -> Option<Option<Move>> {
    if row["orderStatus"].as_str()? != "SUCCESS" {
        return Some(None);
    }
    Some(Some(Move {
        id: id("convert", &row["orderId"])?,
        at: row["createTime"].as_i64()?,
        got: part(&row["toAsset"], &row["toAmount"])?,
        gave: part(&row["fromAsset"], &row["fromAmount"])?,
        ..Move::default()
    }))
}

fn bought(row: &Value) -> Option<Option<Move>> {
    if row["status"].as_str()? != "Completed" {
        return Some(None);
    }
    Some(Some(Move {
        id: id("bought", &row["orderNo"])?,
        at: row["createTime"].as_i64()?,
        got: part(&row["cryptoCurrency"], &row["obtainAmount"])?,
        // This includes the fee.
        gave: part(&row["fiatCurrency"], &row["sourceAmount"])?,
        ..Move::default()
    }))
}

fn sold(row: &Value) -> Option<Option<Move>> {
    if row["status"].as_str()? != "Completed" {
        return Some(None);
    }
    Some(Some(Move {
        id: id("sold", &row["orderNo"])?,
        at: row["createTime"].as_i64()?,
        gave: part(&row["cryptoCurrency"], &row["sourceAmount"])?,
        ..Move::default()
    }))
}

fn deposit(row: &Value) -> Option<Option<Move>> {
    if !matches!(row["status"].as_i64()?, 1 | 6) {
        return Some(None);
    }
    Some(Some(Move {
        id: id("deposit", &row["id"])?,
        at: row["insertTime"].as_i64()?,
        got: part(&row["coin"], &row["amount"])?,
        ..Move::default()
    }))
}

fn withdrawal(row: &Value) -> Option<Option<Move>> {
    if row["status"].as_i64()? != 6 {
        return Some(None);
    }
    let at = NaiveDateTime::parse_from_str(row["applyTime"].as_str()?, "%Y-%m-%d %H:%M:%S");
    let sent = amount(&row["amount"])?.plus(amount(&row["transactionFee"])?)?;
    Some(Some(Move {
        id: id("withdrawal", &row["id"])?,
        at: at.ok()?.and_utc().timestamp_millis(),
        gave: Some((asset(&row["coin"])?, sent)),
        ..Move::default()
    }))
}

fn reward(row: &Value) -> Option<Option<Move>> {
    let part = part(&row["asset"], &row["amount"])?;
    let taken = row["direction"].as_i64() == Some(-1);
    let (got, gave) = if taken { (None, part) } else { (part, None) };
    Some(Some(Move {
        id: id("reward", &row["id"])?,
        at: row["divTime"].as_i64()?,
        got,
        gave,
        eur: Some(Amount::default()),
        ..Move::default()
    }))
}

fn dust(row: &Value) -> Option<Option<Move>> {
    let from = row["fromAsset"].as_str()?;
    Some(Some(Move {
        // One sweep has a row for every coin.
        id: format!("{} {from}", id("dust", &row["transId"])?),
        at: row["operateTime"].as_i64()?,
        // Older sweeps only went to BNB and do not name it.
        got: match &row["targetAsset"] {
            Value::Null => Some(("BNB".into(), amount(&row["transferedAmount"])?)),
            name => part(name, &row["transferedAmount"])?,
        },
        gave: part(&row["fromAsset"], &row["amount"])?,
        ..Move::default()
    }))
}

/// Prices from the past. They are public, so Binance is asked without the key.
#[derive(Default)]
struct Past(HashMap<(String, i64), Option<Amount>>);
impl Past {
    /// What a coin cost is what was given for it, in EUR at that minute.
    fn value(
        &mut self,
        m: &mut Move,
        ask: &mut impl FnMut(Read, String) -> Reply,
    ) -> Result<(), Refusal> {
        let (Some((got, _)), Some((gave, units)), None) = (&m.got, &m.gave, m.eur) else {
            return Ok(());
        };
        if got == "EUR" || (MONEY.contains(&&**got) && gave != "EUR") {
            return Ok(());
        }
        let minute = m.at - m.at.rem_euclid(60_000);
        let price = self.eur(gave, minute, ask)?;
        m.eur = price.and_then(|price| units.scale(price, Amount::ONE));
        Ok(())
    }

    fn eur(
        &mut self,
        asset: &str,
        at: i64,
        ask: &mut impl FnMut(Read, String) -> Reply,
    ) -> Result<Option<Amount>, Refusal> {
        if asset == "EUR" {
            return Ok(Some(Amount::ONE));
        }
        // Binance trades no dollars. USDT follows them within a fraction of a
        // percent.
        let asset = if asset == "USD" { "USDT" } else { asset };
        if let Some(price) = self.candle(&format!("{asset}EUR"), at, ask)? {
            return Ok(Some(price));
        }
        if let Some(price) = self.candle(&format!("EUR{asset}"), at, ask)? {
            return Ok(Amount::ONE.scale(Amount::ONE, price));
        }
        let Some(dollars) = self.candle(&format!("{asset}USDT"), at, ask)? else {
            return Ok(None);
        };
        let euro = self.candle("EURUSDT", at, ask)?;
        Ok(euro.and_then(|euro| dollars.scale(Amount::ONE, euro)))
    }

    /// None when the pair did not trade within that hour.
    fn candle(
        &mut self,
        pair: &str,
        at: i64,
        ask: &mut impl FnMut(Read, String) -> Reply,
    ) -> Result<Option<Amount>, Refusal> {
        let place = (pair.to_owned(), at);
        if let Some(price) = self.0.get(&place) {
            return Ok(*price);
        }
        let end = at + 3_600_000;
        let query = format!("symbol={pair}&interval=1m&startTime={at}&endTime={end}&limit=1");
        let price = match ask(Read::Candle, query) {
            Ok(body) => {
                let rows = body.as_array().ok_or(Refusal::Unreadable)?;
                match rows.first() {
                    Some(row) => Some(amount(&row[4]).ok_or(Refusal::Unreadable)?),
                    None => None,
                }
            }
            Err(Refusal::NotOffered) => None,
            Err(refusal) => return Err(refusal),
        };
        let price = price.filter(|price| !price.is_zero());
        self.0.insert(place, price);
        Ok(price)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = OPENED + 200 * DAY;

    fn amount(text: &str) -> Amount {
        Amount::parse(text).unwrap()
    }
    fn some(name: &str, units: &str) -> Option<(String, Amount)> {
        Some((name.into(), amount(units)))
    }
    /// One number out of a query.
    fn part(query: &str, name: &str) -> i64 {
        let parts = query.split('&').filter_map(|part| part.split_once('='));
        let mut found = parts.filter(|(key, _)| *key == name);
        found.next().unwrap().1.parse().unwrap()
    }
    /// A Binance where a coin cost 100 USDT and a euro 1.25 USDT.
    fn candle(query: &str) -> Reply {
        let price = match query.split(['=', '&']).nth(1).unwrap() {
            "EURUSDT" => "1.25",
            "BTCUSDT" => "100",
            _ => return Err(Refusal::NotOffered),
        };
        Ok(json!([[0, "1", "1", "1", price, "5"]]))
    }
    fn run(source: Source, from: i64, mut rows: impl FnMut(&str) -> Reply) -> Found {
        source.collect(from, |read, query| match read {
            Read::Time => Ok(json!({"serverTime": NOW})),
            Read::Candle => candle(&query),
            _ => rows(&query),
        })
    }

    #[test]
    fn card_purchases_cost_what_was_paid_in_euros() {
        let row = |order: &str, status: &str, fiat: &str| {
            json!({"orderNo": order, "sourceAmount": "50", "fiatCurrency": fiat,
                "obtainAmount": "0.4", "cryptoCurrency": "BTC", "totalFee": "1",
                "price": "122.5", "status": status, "createTime": OPENED + DAY})
        };
        let mut asked = 0;
        let found = run(Source::Bought, 0, |query| {
            assert!(query.starts_with("transactionType=0&"));
            asked += 1;
            // Without any rows, Binance leaves the list out.
            Ok(match asked {
                1 => json!({"code": "000000", "total": 3, "success": true, "data": [
                    row("a", "Completed", "USD"),
                    row("b", "Completed", "EUR"),
                    row("c", "Failed", "EUR"),
                ]}),
                _ => json!({"code": "000000", "total": 0, "success": true}),
            })
        });
        assert_eq!((asked, found.next), (3, NOW));
        assert!(!found.refused && !found.stopped);
        let costs: Vec<_> = found.moves.iter().map(|m| (&*m.id, m.eur)).collect();
        let (usd, eur) = (Some(amount("40")), Some(amount("50")));
        assert_eq!(costs, [("bought a", usd), ("bought b", eur)]);
        assert_eq!(found.moves[0].got, some("BTC", "0.4"));
    }

    #[test]
    fn trades_continue_after_the_last_known_one() {
        let trade = |id: i64, buyer: bool| {
            json!({"id": id, "price": "100", "qty": "2", "quoteQty": "200",
                "commission": "0.1", "commissionAsset": "BNB", "time": OPENED + id,
                "isBuyer": buyer})
        };
        let mut from = vec![];
        let found = run(Source::Trades("ETH".into(), "USDT"), 7, |query| {
            assert!(query.starts_with("symbol=ETHUSDT&"));
            let first = part(query, "fromId");
            from.push(first);
            Ok(match first {
                7 => (7..1007).map(|id| trade(id, true)).collect(),
                _ => json!([trade(1007, false)]),
            })
        });
        assert_eq!((from, found.next), (vec![7, 1007], 1008));
        let (buy, sale) = (&found.moves[0], &found.moves[1000]);
        assert_eq!(
            (&buy.got, buy.eur),
            (&some("ETH", "2"), Some(amount("160")))
        );
        assert_eq!(buy.fee, some("BNB", "0.1"));
        assert_eq!((&sale.gave, sale.eur), (&some("ETH", "2"), None));
    }

    #[test]
    fn a_full_answer_is_asked_again_in_smaller_parts() {
        let sent = OPENED + 3 * DAY;
        let mut seen: Vec<(i64, i64)> = vec![];
        let found = run(Source::Deposits, 0, |query| {
            let (start, end) = (part(query, "startTime"), part(query, "endTime"));
            if end - start > 50 * DAY {
                return Ok(vec![
                    json!({"id": "x", "coin": "BTC", "amount": "1",
                    "status": 1, "insertTime": sent});
                    1000
                ]
                .into());
            }
            seen.push((start, end));
            Ok(match (start..=end).contains(&sent) {
                true => json!([{"id": "x", "coin": "BTC", "amount": "1", "status": 1,
                    "insertTime": sent}]),
                false => json!([]),
            })
        });
        assert_eq!((found.moves.len(), found.next), (1, NOW));
        // Nobody knows what coins from another wallet cost.
        assert_eq!(found.moves[0].eur, None);
        // No gap between the parts.
        assert!(seen.windows(2).all(|pair| pair[0].1 + 1 == pair[1].0));
        assert_eq!((seen[0].0, seen.last().unwrap().1), (OPENED, NOW));
    }

    #[test]
    fn a_later_check_looks_back_only_a_few_days() {
        let mut starts = vec![];
        run(Source::Rewards, NOW - DAY, |query| {
            starts.push(part(query, "startTime"));
            Ok(json!({"rows": [], "total": 0}))
        });
        assert_eq!(starts, [NOW - DAY - OVERLAP]);
    }

    #[test]
    fn other_lists_are_read() {
        let read = |source: Source, body: Value| {
            let (moves, all) = source.rows(&body).unwrap();
            assert!(all && moves.len() == 1, "{source:?}");
            moves.into_iter().next().unwrap()
        };
        let m = read(
            Source::Converts,
            json!({"moreData": false, "list": [
                {"orderId": 5, "orderStatus": "SUCCESS", "fromAsset": "USDT",
                 "fromAmount": "20", "toAsset": "BTC", "toAmount": "0.2", "createTime": 9},
                {"orderId": 6, "orderStatus": "FAIL"}]}),
        );
        assert_eq!((m.got, m.gave), (some("BTC", "0.2"), some("USDT", "20")));
        let m = read(
            Source::Withdrawals,
            json!([{"id": "w", "coin": "BTC", "amount": "1", "transactionFee": "0.1",
                "status": 6, "applyTime": "2020-01-01 00:00:01"}]),
        );
        assert_eq!((m.at, m.gave), (1_577_836_801_000, some("BTC", "1.1")));
        let m = read(
            Source::Rewards,
            json!({"total": 1, "rows": [{"id": 1, "asset": "BNB", "amount": "0.1",
                "divTime": 9, "direction": 1}]}),
        );
        assert_eq!(
            (m.got, m.eur),
            (some("BNB", "0.1"), Some(Amount::default()))
        );
        let m = read(
            Source::Dust,
            json!({"total": 1, "userAssetDribblets": [{"userAssetDribbletDetails": [
                {"transId": 3, "fromAsset": "ADA", "amount": "0.5",
                 "transferedAmount": "0.01", "operateTime": 9}]}]}),
        );
        assert_eq!((m.got, m.gave), (some("BNB", "0.01"), some("ADA", "0.5")));
    }

    #[test]
    fn a_missing_list_is_not_a_failure_but_a_lost_answer_is() {
        let missing = run(Source::Trades("ETH".into(), "TRY"), 0, |_| {
            Err(Refusal::NotOffered)
        });
        assert!(missing.refused && !missing.stopped);
        for lost in [Err(Refusal::Wait(60)), Ok(json!({"unexpected": true}))] {
            let mut lost = Some(lost);
            let mut asked = 0;
            let found = run(Source::Deposits, 0, |_| {
                asked += 1;
                match asked {
                    1 => Ok(json!([])),
                    _ => lost.take().unwrap(),
                }
            });
            // The next check continues after the part that did come.
            assert!(found.stopped && !found.refused);
            assert_eq!(found.next, OPENED + 90 * DAY - 1);
        }
    }

    #[test]
    fn only_held_coins_are_looked_up() {
        let coin = |asset: &str| Coin {
            asset: asset.into(),
            amount: Amount::ONE,
            price: None,
        };
        let all = sources(&[coin("BTC"), coin("EUR")]);
        assert!(all.contains(&Source::Trades("BTC".into(), "EUR")));
        assert!(!all.contains(&Source::Trades("BTC".into(), "BTC")));
        assert_eq!(all.len(), QUOTES.len() - 1 + 7);
    }
}
