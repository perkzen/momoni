//! Coins and their prices from Binance, with a key that can only read.
//! `Read` lists every address Momoni asks. All of them are GET requests that
//! return data, and nothing else in this file can send one.
mod history;

use hmac::{Hmac, Mac};
use momoni_core::coins::{Amount, Coin};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub use history::{Found, Source, sources};

pub const SETUP_URL: &str = "https://www.binance.com/en/my/settings/api-management";
pub const LIMITED: &str = "Binance asked for a pause.";
pub const KEY_REJECTED: &str =
    "Binance did not accept this key. Check that both parts are complete and the key still exists.";
const HOST: &str = "https://api.binance.com";
/// The most rows Binance sends at once.
const PAGE: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Read {
    Time,
    Permissions,
    Spot,
    FlexibleEarn,
    LockedEarn,
    OnChainEarn,
    Prices,
    // How the coins were bought, for `history`.
    Trades,
    Converts,
    Payments,
    Deposits,
    Withdrawals,
    Rewards,
    Dust,
    /// The price at one moment in the past.
    Candle,
}
impl Read {
    fn path(self) -> &'static str {
        match self {
            Self::Time => "/api/v3/time",
            Self::Permissions => "/sapi/v1/account/apiRestrictions",
            Self::Spot => "/api/v3/account",
            Self::FlexibleEarn => "/sapi/v1/simple-earn/flexible/position",
            Self::LockedEarn => "/sapi/v1/simple-earn/locked/position",
            Self::OnChainEarn => "/sapi/v1/onchain-yields/locked/position",
            Self::Prices => "/api/v3/ticker/price",
            Self::Trades => "/api/v3/myTrades",
            Self::Converts => "/sapi/v1/convert/tradeFlow",
            Self::Payments => "/sapi/v1/fiat/payments",
            Self::Deposits => "/sapi/v1/capital/deposit/hisrec",
            Self::Withdrawals => "/sapi/v1/capital/withdraw/history",
            Self::Rewards => "/sapi/v1/asset/assetDividend",
            Self::Dust => "/sapi/v1/asset/dribblet",
            Self::Candle => "/api/v3/klines",
        }
    }

    /// Public data is asked for without the key.
    fn signed(self) -> bool {
        !matches!(self, Self::Time | Self::Prices | Self::Candle)
    }

    fn query(self, page: usize) -> String {
        match self {
            Self::Spot => "omitZeroBalances=true".into(),
            Self::FlexibleEarn | Self::LockedEarn | Self::OnChainEarn => {
                format!("current={page}&size={PAGE}")
            }
            // Pairs that stopped trading keep their last price forever. One
            // request for all pairs also keeps the owner's coins private.
            Self::Prices => "symbolStatus=TRADING".into(),
            // `history` writes the queries of its own reads.
            _ => String::new(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::FlexibleEarn => "Flexible Earn",
            Self::LockedEarn => "Locked Earn",
            Self::OnChainEarn => "On-chain Earn",
            _ => "",
        }
    }

    fn unreadable(self) -> &'static str {
        match self {
            Self::Time => "Could not read the time from Binance.",
            Self::Permissions => "Could not check what this key may do.",
            Self::Spot => "Could not read your spot balances from Binance.",
            Self::FlexibleEarn => "Could not read your Flexible Earn balances from Binance.",
            Self::LockedEarn => "Could not read your Locked Earn balances from Binance.",
            Self::OnChainEarn => "Could not read your On-chain Earn balances from Binance.",
            Self::Prices => "Could not read the prices from Binance.",
            _ => "Could not read your purchases from Binance.",
        }
    }
}

/// The key and its secret. Never printed, and wiped from memory when dropped.
pub struct Key {
    key: Zeroizing<String>,
    secret: Zeroizing<String>,
}
impl Key {
    /// Both parts are letters and digits. Anything else is not from Binance,
    /// or belongs to a key that the owner generated.
    pub fn new(key: &str, secret: &str) -> Result<Self, &'static str> {
        let valid = |text: &str| {
            (16..=128).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_alphanumeric())
        };
        let (key, secret) = (key.trim(), secret.trim());
        if !valid(key) || !valid(secret) {
            return Err("Paste the API key and the secret key of a system-generated key.");
        }
        if key == secret {
            return Err("The API key and the secret key are the same. Copy the secret key again.");
        }
        Ok(Self {
            key: Zeroizing::new(key.into()),
            secret: Zeroizing::new(secret.into()),
        })
    }

    /// For Keychain only.
    pub fn export(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new([self.key.as_bytes(), b":", self.secret.as_bytes()].concat())
    }

    pub fn import(data: Vec<u8>) -> Option<Self> {
        let data = Zeroizing::new(data);
        let (key, secret) = std::str::from_utf8(&data).ok()?.split_once(':')?;
        Self::new(key, secret).ok()
    }

    fn sign(&self, query: &str) -> String {
        signature(self.secret.as_bytes(), query)
    }
}

fn signature(secret: &[u8], query: &str) -> String {
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret).expect("any key length works");
    mac.update(query.as_bytes());
    let bytes = mac.finalize().into_bytes();
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub message: &'static str,
    /// Seconds in which Binance wants no more requests.
    pub wait: Option<i64>,
}
impl From<&'static str> for Failure {
    fn from(message: &'static str) -> Self {
        Self {
            message,
            wait: None,
        }
    }
}

/// Why one request brought nothing.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Wait(i64),
    Key,
    Clock,
    Location,
    /// Binance understood the request and does not offer this to the account.
    NotOffered,
    Unreachable,
    Unreadable,
}
impl Refusal {
    fn explain(self, read: Read) -> Failure {
        match self {
            Self::Wait(seconds) => Failure {
                message: LIMITED,
                wait: Some(seconds),
            },
            Self::Key => KEY_REJECTED.into(),
            Self::Clock => "Binance refused the time of this request. Try again.".into(),
            Self::Location => "Binance does not answer from this location.".into(),
            Self::Unreachable => "Binance could not be reached.".into(),
            Self::NotOffered | Self::Unreadable => read.unreadable().into(),
        }
    }
}

type Reply = Result<Value, Refusal>;

fn refusal(status: u16, retry: Option<i64>, code: Option<i64>) -> Refusal {
    // A ban lasts three days at most.
    let wait = |default| Refusal::Wait(retry.unwrap_or(default).clamp(1, 3 * 86_400));
    match (status, code) {
        (418, _) => wait(600),
        (429, _) | (_, Some(-1003)) => wait(60),
        // Their firewall, which also reacts to too many requests.
        (403, _) => wait(600),
        (451, _) => Refusal::Location,
        (401, _) | (_, Some(-2015 | -2014 | -2008 | -1022)) => Refusal::Key,
        (_, Some(-1021)) => Refusal::Clock,
        (400..=499, _) => Refusal::NotOffered,
        _ => Refusal::Unreachable,
    }
}

/// Everything from one successful check.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub coins: Vec<Coin>,
    /// Kinds of Earn that Binance did not share, so the total misses them.
    pub left_out: String,
}

pub struct Outcome {
    /// Binance confirmed that this key can only read.
    pub accepted: bool,
    pub result: Result<Snapshot, Failure>,
}

pub fn fetch(key: &Key) -> Outcome {
    // An address contains the signature, so never show a reqwest error.
    match Http::new(HOST, key) {
        Ok(mut http) => collect(|read, page| http.ask(read, page)),
        Err(error) => Outcome {
            accepted: false,
            result: Err(error.into()),
        },
    }
}

struct Http<'a> {
    client: Client,
    host: &'a str,
    key: &'a Key,
    /// The time at Binance, and when this Mac learned it.
    clock: Option<(i64, Instant)>,
}
impl<'a> Http<'a> {
    fn new(host: &'a str, key: &'a Key) -> Result<Self, &'static str> {
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Could not start HTTPS client.")?;
        Ok(Self {
            client,
            host,
            key,
            clock: None,
        })
    }

    fn ask(&mut self, read: Read, page: usize) -> Reply {
        self.send(read, read.query(page))
    }

    fn send(&mut self, read: Read, mut query: String) -> Reply {
        if read.signed() {
            // The clock of this Mac can be wrong by more than Binance allows.
            let (time, since) = self.clock.ok_or(Refusal::Clock)?;
            let now = time + since.elapsed().as_millis() as i64;
            if !query.is_empty() {
                query.push('&');
            }
            query.push_str(&format!("recvWindow=5000&timestamp={now}"));
            query = format!("{query}&signature={}", self.key.sign(&query));
        }
        let mark = if query.is_empty() { "" } else { "?" };
        let address = format!("{}{}{mark}{query}", self.host, read.path());
        let mut request = self.client.get(address);
        if read.signed() {
            let mut value =
                reqwest::header::HeaderValue::from_str(&self.key.key).map_err(|_| Refusal::Key)?;
            value.set_sensitive(true);
            request = request.header("X-MBX-APIKEY", value);
        }
        let response = request.send().map_err(|_| Refusal::Unreachable)?;
        let status = response.status().as_u16();
        let retry = response
            .headers()
            .get("Retry-After")
            .and_then(|value| value.to_str().ok()?.trim().parse().ok());
        let body: Option<Value> = response.json().ok();
        if status != 200 {
            let code = body.and_then(|body| body["code"].as_i64());
            return Err(refusal(status, retry, code));
        }
        let body = body.ok_or(Refusal::Unreadable)?;
        if read == Read::Time {
            let time = body["serverTime"].as_i64().ok_or(Refusal::Unreadable)?;
            self.clock = Some((time, Instant::now()));
        }
        Ok(body)
    }
}

/// Check the key, then read everything. One missing answer keeps the values
/// from before, because a part of the coins would look like a loss.
fn collect(mut ask: impl FnMut(Read, usize) -> Reply) -> Outcome {
    let mut accepted = false;
    let result = (|| {
        let mut one = |read| ask(read, 1).map_err(|refusal| refusal.explain(read));
        one(Read::Time)?;
        only_reads(&one(Read::Permissions)?)?;
        accepted = true;
        let spot = spot(&one(Read::Spot)?).ok_or(Read::Spot.unreadable())?;

        let mut earn = vec![];
        let mut left_out = vec![];
        for (read, field) in [
            (Read::FlexibleEarn, "totalAmount"),
            (Read::LockedEarn, "amount"),
            (Read::OnChainEarn, "amount"),
        ] {
            match positions(read, field, &mut ask) {
                Ok(rows) => earn.push(rows),
                // The same key just read the spot balances, so this is about
                // the product and not about the key.
                Err(Refusal::NotOffered | Refusal::Key) => {
                    left_out.push(read.name());
                    earn.push(vec![]);
                }
                Err(refusal) => return Err(refusal.explain(read)),
            }
        }
        let prices = ask(Read::Prices, 1).map_err(|refusal| refusal.explain(Read::Prices))?;
        let prices = Prices::read(&prices).ok_or(Read::Prices.unreadable())?;
        let coins = merge(spot, &earn, &prices).ok_or("An amount from Binance is too large.")?;
        Ok(Snapshot {
            coins,
            left_out: left_out.join(", "),
        })
    })();
    Outcome { accepted, result }
}

/// Refuse a key that can do anything but read, or whose abilities are unclear.
fn only_reads(body: &Value) -> Result<(), &'static str> {
    const UNCLEAR: &str = "Binance did not say clearly what this key may do, so Momoni refused it.";
    let rights = body.as_object().ok_or(UNCLEAR)?;
    let flag = |name: &str| rights.get(name).and_then(Value::as_bool).ok_or(UNCLEAR);
    let trade = flag("enableSpotAndMarginTrading")?;
    let transfer = flag("enableInternalTransfer")? | flag("permitsUniversalTransfer")?;
    let withdraw = flag("enableWithdrawals")?;
    let trade = trade
        || rights.iter().any(|(name, value)| {
            matches!(
                name.as_str(),
                "enableMargin"
                    | "enableFutures"
                    | "enableVanillaOptions"
                    | "enableFixApiTrade"
                    | "enablePortfolioMarginTrading"
            ) && *value != Value::Bool(false)
        });
    macro_rules! refuse {
        ($what:literal) => {
            Err(concat!(
                "This key can ",
                $what,
                ". Momoni only accepts a key that can read. In Binance, leave only “Enable Reading” on, then try again."
            ))
        };
    }
    match (trade, transfer, withdraw) {
        (true, true, true) => return refuse!("trade, transfer and withdraw"),
        (true, true, false) => return refuse!("trade and transfer"),
        (true, false, true) => return refuse!("trade and withdraw"),
        (false, true, true) => return refuse!("transfer and withdraw"),
        (true, false, false) => return refuse!("trade"),
        (false, true, false) => return refuse!("transfer coins"),
        (false, false, true) => return refuse!("withdraw"),
        (false, false, false) => (),
    }
    let known = [
        "enableReading",
        // Where the key may be used from, and reading through another protocol.
        "ipRestrict",
        "enableFixReadOnly",
    ];
    if rights
        .iter()
        .any(|(name, value)| *value == Value::Bool(true) && !known.contains(&name.as_str()))
    {
        return Err(
            "This key has a permission that Momoni does not know. In Binance, leave only “Enable Reading” on, then try again.",
        );
    }
    if !flag("enableReading")? {
        return Err("This key cannot read. In Binance, turn on “Enable Reading”, then try again.");
    }
    Ok(())
}

type Rows = Vec<(String, Amount)>;

fn amount(value: &Value) -> Option<Amount> {
    Amount::parse(value.as_str()?)
}

/// Binance also lists coins with names in other alphabets.
fn asset(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    let valid = (1..=40).contains(&name.len())
        && !name.chars().any(|c| c.is_control() || c.is_whitespace());
    valid.then(|| name.to_owned())
}

/// What is free and what waits in open orders.
fn spot(body: &Value) -> Option<Rows> {
    let rows = body["balances"].as_array()?.iter();
    rows.map(|row| {
        let sum = amount(&row["free"])?.plus(amount(&row["locked"])?)?;
        Some((asset(&row["asset"])?, sum))
    })
    .collect()
}

fn positions(
    read: Read,
    field: &str,
    ask: &mut impl FnMut(Read, usize) -> Reply,
) -> Result<Rows, Refusal> {
    let mut found = vec![];
    for page in 1..=50 {
        let body = ask(read, page)?;
        let rows = body["rows"].as_array().ok_or(Refusal::Unreadable)?;
        let total = body["total"].as_u64().ok_or(Refusal::Unreadable)? as usize;
        for row in rows {
            let row = asset(&row["asset"]).zip(amount(&row[field]));
            found.push(row.ok_or(Refusal::Unreadable)?);
        }
        if found.len() >= total {
            return Ok(found);
        }
        if rows.is_empty() {
            break;
        }
    }
    // Some rows never came.
    Err(Refusal::Unreadable)
}

struct Prices(HashMap<String, Amount>);
impl Prices {
    fn read(body: &Value) -> Option<Self> {
        let rows = body.as_array()?.iter();
        let prices: HashMap<_, _> = rows
            .filter_map(|row| Some((row["symbol"].as_str()?.to_owned(), amount(&row["price"])?)))
            .filter(|(_, price)| !price.is_zero())
            .collect();
        (!prices.is_empty()).then_some(Self(prices))
    }

    /// `amount` of one coin in another, through a pair in either direction.
    fn convert(&self, amount: Amount, from: &str, to: &str) -> Option<Amount> {
        if from == to {
            return Some(amount);
        }
        if let Some(price) = self.0.get(&format!("{from}{to}")) {
            return amount.scale(*price, Amount::ONE);
        }
        let price = self.0.get(&format!("{to}{from}"))?;
        amount.scale(Amount::ONE, *price)
    }

    /// EUR for one coin. Its own EUR pair first, then the busiest other pairs.
    fn eur(&self, asset: &str) -> Option<Amount> {
        ["EUR", "USDT", "USDC", "BTC", "ETH", "BNB", "SOL", "FDUSD"]
            .iter()
            .find_map(|via| {
                let price = self.convert(Amount::ONE, asset, via)?;
                self.convert(price, via, "EUR")
            })
            .filter(|price| !price.is_zero())
    }
}

/// Add up every place a coin is in, without counting one twice.
///
/// Flexible Earn also puts a receipt in the spot balances, named LD and the
/// coin. Coins from ETH and SOL staking are in the spot balances as WBETH and
/// BNSOL, so the staking accounts are not asked at all.
fn merge(spot: Rows, earn: &[Rows], prices: &Prices) -> Option<Vec<Coin>> {
    let flexible = earn.first().map(Vec::as_slice).unwrap_or_default();
    let mut sums: BTreeMap<String, Amount> = BTreeMap::new();
    let mut add = |asset: String, amount: Amount| {
        let sum = sums.entry(asset).or_default();
        *sum = sum.plus(amount)?;
        Some(())
    };
    for (asset, amount) in spot {
        // LDO is a coin of its own.
        let receipt = asset
            .strip_prefix("LD")
            .filter(|coin| !coin.is_empty() && prices.eur(&asset).is_none());
        match receipt {
            Some(coin) if flexible.iter().any(|(held, _)| held == coin) => (),
            // Without its position, the receipt is all that shows the coin.
            Some(coin) => add(coin.to_owned(), amount)?,
            None => add(asset, amount)?,
        }
    }
    for (asset, amount) in earn.iter().flatten() {
        add(asset.clone(), *amount)?;
    }
    let held = sums.into_iter().filter(|(_, amount)| !amount.is_zero());
    let coins = held.map(|(asset, amount)| Coin {
        price: prices.eur(&asset),
        asset,
        amount,
    });
    Some(coins.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};

    fn rights() -> Value {
        json!({"ipRestrict": false, "createTime": 1_700_000_000_000i64, "enableReading": true,
            "enableWithdrawals": false, "enableInternalTransfer": false, "enableMargin": false,
            "enableFutures": false, "permitsUniversalTransfer": false,
            "enableVanillaOptions": false, "enableFixApiTrade": false,
            "enableFixReadOnly": true, "enableSpotAndMarginTrading": false,
            "enablePortfolioMarginTrading": false})
    }
    fn page(rows: Value) -> Value {
        json!({"total": rows.as_array().unwrap().len(), "rows": rows})
    }
    fn pairs(rows: &[(&str, &str)]) -> Value {
        rows.iter()
            .map(|(symbol, price)| json!({"symbol": symbol, "price": price}))
            .collect()
    }

    /// Made-up answers for an account that has a bit of everything.
    fn answer(read: Read) -> Value {
        match read {
            Read::Time => json!({"serverTime": 1_800_000_000_000i64}),
            Read::Permissions => rights(),
            Read::Spot => json!({"balances": [
                {"asset": "BTC", "free": "0.10000001", "locked": "0.02"},
                {"asset": "LDBTC", "free": "0.5", "locked": "0"},
                {"asset": "LDO", "free": "10", "locked": "0"},
                {"asset": "WBETH", "free": "1", "locked": "0"},
                {"asset": "EUR", "free": "12.34", "locked": "0"},
                {"asset": "MYSTERY", "free": "7", "locked": "0"},
                {"asset": "DUST", "free": "0", "locked": "0"},
            ]}),
            Read::FlexibleEarn => page(json!([
                {"asset": "BTC", "totalAmount": "0.5", "collateralAmount": "0.1"},
            ])),
            Read::LockedEarn => page(json!([
                {"asset": "SOL", "amount": "3", "redeemingAmt": "1"},
                {"asset": "SOL", "amount": "2", "rewardAsset": "SOL", "rewardAmt": "0.1"},
            ])),
            Read::OnChainEarn => page(json!([{"asset": "SOL", "amount": "1"}])),
            Read::Prices => pairs(&[
                ("BTCEUR", "80000.00"),
                ("BTCUSDT", "1.00"),
                ("EURUSDT", "1.25"),
                ("SOLUSDT", "250"),
                ("LDOUSDT", "2.5"),
                ("WBETHUSDT", "5000"),
            ]),
            _ => unreachable!("only history asks for this"),
        }
    }
    fn shown(coins: &[Coin]) -> Vec<(&str, String, Option<i128>)> {
        coins
            .iter()
            .map(|c| (c.asset.as_str(), c.amount.to_string(), c.value()))
            .collect()
    }

    #[test]
    fn adds_up_every_place_and_counts_nothing_twice() {
        let done = collect(|read, _| Ok(answer(read)));
        assert!(done.accepted);
        let found = done.result.unwrap();
        assert_eq!(
            shown(&found.coins),
            [
                ("BTC", "0.62000001".into(), Some(4_960_000)),
                ("EUR", "12.34".into(), Some(1234)),
                ("LDO", "10".into(), Some(2000)),
                ("MYSTERY", "7".into(), None),
                ("SOL", "6".into(), Some(120_000)),
                ("WBETH", "1".into(), Some(400_000)),
            ]
        );
        assert_eq!(found.left_out, "");
    }

    #[test]
    fn a_receipt_without_its_position_still_counts() {
        let done = collect(|read, _| match read {
            Read::FlexibleEarn => Ok(page(json!([]))),
            _ => Ok(answer(read)),
        });
        let coins = done.result.unwrap().coins;
        assert_eq!(coins[0].amount.to_string(), "0.62000001");
        assert!(coins.iter().all(|coin| coin.asset != "LDBTC"));
    }

    #[test]
    fn prices_convert_through_other_pairs() {
        let prices = Prices::read(&pairs(&[
            ("EURUSDT", "1.25"),
            ("BTCEUR", "80000"),
            ("PEPEEUR", "0.00000385"),
            ("BTTCUSDT", "0.0000004"),
            ("RAREBTC", "0.5"),
            ("USDTTRY", "40"),
            ("GONE", "0.00000000"),
            ("GONEEUR", "0.00000000"),
        ]))
        .unwrap();
        let eur = |asset| prices.eur(asset).map(|price| price.to_string());
        assert_eq!(eur("EUR").unwrap(), "1");
        assert_eq!(eur("USDT").unwrap(), "0.8");
        assert_eq!(eur("PEPE").unwrap(), "0.00000385");
        assert_eq!(eur("BTTC").unwrap(), "0.00000032");
        assert_eq!(eur("RARE").unwrap(), "40000");
        assert_eq!(eur("TRY").unwrap(), "0.02");
        assert_eq!(eur("GONE"), None);
        assert_eq!(eur("LDBTC"), None);
        assert!(Prices::read(&json!([])).is_none() && Prices::read(&json!({})).is_none());
    }

    #[test]
    fn only_a_key_that_can_just_read_is_accepted() {
        assert_eq!(only_reads(&rights()), Ok(()));
        for (name, word) in [
            ("enableSpotAndMarginTrading", "trade"),
            ("enableMargin", "trade"),
            ("enableFutures", "trade"),
            ("enableVanillaOptions", "trade"),
            ("enableFixApiTrade", "trade"),
            ("enablePortfolioMarginTrading", "trade"),
            ("enableInternalTransfer", "transfer"),
            ("permitsUniversalTransfer", "transfer"),
            ("enableWithdrawals", "withdraw"),
            ("enableSomethingNew", "does not know"),
        ] {
            let mut body = rights();
            body[name] = json!(true);
            let mut asked = vec![];
            let done = collect(|read, _| {
                asked.push(read);
                Ok(match read {
                    Read::Permissions => body.clone(),
                    _ => answer(read),
                })
            });
            assert!(!done.accepted, "{name}");
            assert!(done.result.unwrap_err().message.contains(word), "{name}");
            // Its balances are not read either.
            assert_eq!(asked, [Read::Time, Read::Permissions]);
        }
        let mut all = rights();
        for name in [
            "enableFutures",
            "enableWithdrawals",
            "enableInternalTransfer",
        ] {
            all[name] = json!(true);
        }
        let reason = only_reads(&all).unwrap_err();
        assert!(reason.contains("trade, transfer and withdraw"));
    }

    #[test]
    fn unclear_permissions_are_refused() {
        for name in [
            "enableReading",
            "enableWithdrawals",
            "enableInternalTransfer",
            "permitsUniversalTransfer",
            "enableSpotAndMarginTrading",
        ] {
            let mut body = rights();
            body.as_object_mut().unwrap().remove(name);
            assert!(only_reads(&body).is_err(), "{name}");
            body[name] = json!("false");
            assert!(only_reads(&body).is_err(), "{name}");
        }
        let mut body = rights();
        body["enableMargin"] = json!("true");
        assert!(only_reads(&body).is_err());
        body = rights();
        body["enableReading"] = json!(false);
        assert!(only_reads(&body).unwrap_err().contains("cannot read"));
        assert!(only_reads(&json!([])).is_err());
    }

    #[test]
    fn every_page_of_positions_is_read() {
        let mut asked = vec![];
        let rows = positions(Read::LockedEarn, "amount", &mut |_, page| {
            asked.push(page);
            Ok(json!({"total": 3, "rows": match page {
                1 => json!([{"asset": "A", "amount": "1"}, {"asset": "B", "amount": "1"}]),
                _ => json!([{"asset": "C", "amount": "1"}]),
            }}))
        });
        assert_eq!((rows.unwrap().len(), asked), (3, vec![1, 2]));
        let short = positions(Read::LockedEarn, "amount", &mut |_, page| {
            let rows = json!([{"asset": "A", "amount": "1"}]);
            Ok(json!({"total": 2, "rows": if page == 1 { rows } else { json!([]) }}))
        });
        assert_eq!(short, Err(Refusal::Unreadable));
    }

    #[test]
    fn a_missing_answer_never_becomes_a_lower_total() {
        for broken in [
            Read::Spot,
            Read::FlexibleEarn,
            Read::LockedEarn,
            Read::OnChainEarn,
            Read::Prices,
        ] {
            for refusal in [true, false] {
                let done = collect(|read, _| match read {
                    _ if read != broken => Ok(answer(read)),
                    _ if refusal => Err(Refusal::Unreachable),
                    _ => Ok(json!({"unexpected": true})),
                });
                // The key is fine, so it can be saved and tried again.
                assert!(done.accepted && done.result.is_err(), "{broken:?}");
            }
        }
        let done = collect(|read, _| match read {
            Read::Spot => Ok(json!({"balances": [{"asset": "BTC", "free": "x", "locked": "0"}]})),
            _ => Ok(answer(read)),
        });
        assert!(done.result.is_err());
    }

    #[test]
    fn earn_that_is_not_offered_is_named() {
        let done = collect(|read, _| match read {
            Read::LockedEarn => Err(refusal(400, None, Some(-6001))),
            Read::OnChainEarn => Err(refusal(400, None, Some(-2015))),
            _ => Ok(answer(read)),
        });
        let found = done.result.unwrap();
        assert_eq!(found.left_out, "Locked Earn, On-chain Earn");
        assert_eq!(found.coins.len(), 5);
    }

    #[test]
    fn refusals_are_told_apart() {
        assert_eq!(refusal(429, Some(30), Some(-1003)), Refusal::Wait(30));
        assert_eq!(refusal(429, None, None), Refusal::Wait(60));
        assert_eq!(refusal(418, Some(900_000), None), Refusal::Wait(259_200));
        assert_eq!(refusal(403, None, None), Refusal::Wait(600));
        assert_eq!(refusal(451, None, None), Refusal::Location);
        for code in [-2014, -2015, -1022, -2008] {
            assert_eq!(refusal(400, None, Some(code)), Refusal::Key);
        }
        assert_eq!(refusal(401, None, None), Refusal::Key);
        assert_eq!(refusal(400, None, Some(-1021)), Refusal::Clock);
        assert_eq!(refusal(503, None, None), Refusal::Unreachable);
        let limited = Refusal::Wait(30).explain(Read::Spot);
        assert_eq!((limited.message, limited.wait), (LIMITED, Some(30)));

        let done = collect(|read, _| match read {
            Read::Permissions => Err(Refusal::Key),
            _ => Ok(answer(read)),
        });
        assert!(!done.accepted);
        assert_eq!(done.result.unwrap_err().message, KEY_REJECTED);
    }

    #[test]
    fn keys_are_checked_before_anything_is_sent() {
        let (key, secret) = ("a1".repeat(32), "b2".repeat(32));
        let good = Key::new(&format!(" {key}\n"), &secret).unwrap();
        let again = Key::import(good.export().to_vec()).unwrap();
        assert_eq!((&*again.key, &*again.secret), (&key, &secret));
        assert!(Key::new(&key, &key).is_err());
        assert!(Key::new(&key, "").is_err());
        assert!(Key::new(&key, "-----BEGIN PRIVATE KEY-----").is_err());
        assert!(Key::new("https://www.binance.com", &secret).is_err());
        assert!(Key::import(b"nothing".to_vec()).is_none());
        // RFC 4231, test case 2.
        assert_eq!(
            signature(b"Jefe", "what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    /// The real client against a made-up Binance on this Mac.
    #[test]
    fn sends_signed_get_requests_and_the_secret_to_nobody() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", server.local_addr().unwrap());
        let reads = [
            Read::Time,
            Read::Permissions,
            Read::Spot,
            Read::FlexibleEarn,
            Read::LockedEarn,
            Read::OnChainEarn,
            Read::Prices,
        ];
        let served = std::thread::spawn(move || {
            let mut seen = vec![];
            for read in reads {
                let (mut stream, _) = server.accept().unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let head: Vec<String> = lines
                    .by_ref()
                    .map(Result::unwrap)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let body = answer(read).to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                seen.push((read, head));
            }
            seen
        });
        let key = Key::new(&"a1".repeat(32), &"b2".repeat(32)).unwrap();
        let mut http = Http::new(&host, &key).unwrap();
        let done = collect(|read, page| http.ask(read, page));
        assert_eq!(done.result.unwrap().coins.len(), 6);
        for (read, head) in served.join().unwrap() {
            assert!(head[0].starts_with(&format!("GET {}", read.path())));
            let sent = head.join("\n").to_lowercase();
            assert!(!sent.contains(&*key.secret));
            assert_eq!(sent.contains(&*key.key), read.signed());
            assert_eq!(sent.contains("x-mbx-apikey"), read.signed());
            if read.signed() {
                let query = head[0].split([' ', '?']).nth(2).unwrap();
                let (query, sign) = query.split_once("&signature=").unwrap();
                assert_eq!(sign, key.sign(query));
                assert!(query.contains("recvWindow=5000&timestamp=18000"));
            }
        }
    }
}
