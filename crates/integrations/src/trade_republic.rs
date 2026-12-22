//! Read Trade Republic's own transaction export, the CSV behind Profile →
//! Statements. It lists bookings, so nothing is guessed from a title.
use crate::Result;
use crate::enable_banking::{iban_bank, iban_hash};
use chrono::NaiveDate;
use momoni_core::{
    Activity,
    investments::{MICROS, ShareTrade, Trade, worth},
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;

/// What an export says about cash, newest first, and shares, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Export {
    pub payments: Vec<Activity>,
    pub trades: Vec<ShareTrade>,
}
impl From<Vec<Activity>> for Export {
    fn from(payments: Vec<Activity>) -> Self {
        Self {
            payments,
            trades: vec![],
        }
    }
}

/// Columns can be added or move without breaking this. A missing one stops it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Booking {
    datetime: String,
    date: NaiveDate,
    account_type: String,
    category: String,
    #[serde(rename = "type")]
    kind: String,
    name: String,
    symbol: String,
    shares: String,
    price: String,
    amount: String,
    fee: String,
    tax: String,
    currency: String,
    description: String,
    transaction_id: String,
    counterparty_name: String,
    counterparty_iban: String,
    mcc_code: String,
}

const COLUMNS: &str = "This file is not a Trade Republic transaction export.";
const LINE: &str = "The export has a line that Momoni cannot read.";
const CURRENCY: &str = "The export has another currency than EUR.";
const AMOUNT: &str = "The export has an amount that Momoni cannot read.";
const CATEGORY: &str = "The export has a category that Momoni does not know yet.";
const NEEDED: [&str; 18] = [
    "datetime",
    "date",
    "account_type",
    "category",
    "type",
    "name",
    "symbol",
    "shares",
    "price",
    "amount",
    "fee",
    "tax",
    "currency",
    "description",
    "transaction_id",
    "counterparty_name",
    "counterparty_iban",
    "mcc_code",
];

/// Millionths of a euro. The export has up to six decimals.
fn micros(text: &str) -> Result<i128> {
    if text.is_empty() {
        return Ok(0);
    }
    let bare = text.strip_prefix('-').unwrap_or(text);
    let (whole, part) = bare.split_once('.').unwrap_or((bare, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(whole) || !digits(part) || whole.len() > 12 || part.len() > 6 {
        return Err(AMOUNT);
    }
    let value = format!("{whole}{part:0<6}")
        .parse::<i128>()
        .map_err(|_| AMOUNT)?;
    Ok(if text.starts_with('-') { -value } else { value })
}

/// Fees and taxes are not part of the amount.
fn cents(row: &Booking) -> Result<i64> {
    let sum = micros(&row.amount)? + micros(&row.fee)? + micros(&row.tax)?;
    let half = if sum < 0 { -5_000 } else { 5_000 };
    i64::try_from((sum + half) / 10_000).map_err(|_| AMOUNT)
}

/// Shares and prices have more decimals than Momoni keeps. The sign is dropped,
/// because the type of a trade says its direction.
fn rounded(text: &str) -> Result<i64> {
    let value = match text.split_once('.') {
        Some((whole, part)) if part.len() > 6 && part.bytes().all(|c| c.is_ascii_digit()) => {
            let kept = micros(&format!("{whole}.{}", &part[..6]))?;
            kept.abs() + i128::from(part.as_bytes()[6] >= b'5')
        }
        _ => micros(text)?.abs(),
    };
    i64::try_from(value).map_err(|_| AMOUNT)
}

fn has(kind: &str, part: &str) -> bool {
    kind.split('_').any(|word| word == part)
}

/// What a booking changed in the shares held, if anything. Numbers that Momoni
/// cannot read make it unclear. They never stop the payments.
fn share_trade(row: &Booking, id: &str) -> Option<ShareTrade> {
    // A bond that ends, or a product that is closed, pays out what was held.
    let ended = has(&row.kind, "MATURITY") || has(&row.kind, "LIQUIDATION");
    // A dividend names its shares too, but does not change them.
    if row.category == "CASH" && !ended {
        return None;
    }
    let direction = match row.kind.as_str() {
        "BUY" | "FREE_RECEIPT" => 1,
        "SELL" => -1,
        _ if row.category == "CASH" => -1,
        // A split or a transfer. The export does not say which way it goes.
        _ => 0,
    };
    let read = rounded(&row.shares);
    let units = read.unwrap_or(0);
    let moves_cash = matches!(row.category.as_str(), "TRADING" | "CASH");
    if read == Ok(0) && (direction == 0 || !moves_cash) {
        return None;
    }
    let euro = matches!(row.currency.as_str(), "" | "EUR");
    let number = |text| rounded(text).ok().filter(|_| euro).unwrap_or(0);
    let amount = number(&row.amount);
    let mut price = number(&row.price);
    if units > 0 && amount > 0 {
        // Some prices are not for one unit, as with bonds. The amount decides.
        let cents = i128::from(amount) / 10_000;
        if (worth(units, price) - cents).abs() > cents / 100 + 1 {
            let each = i128::from(amount) * i128::from(MICROS) / i128::from(units);
            price = i64::try_from(each).unwrap_or(0);
        }
    }
    let charges = micros(&row.fee).unwrap_or(0) + micros(&row.tax).unwrap_or(0);
    let half = if charges < 0 { -5_000 } else { 5_000 };
    let symbol = [&row.symbol, &row.name, &row.kind]
        .into_iter()
        .map(|s| plain(s))
        .find(|s| !s.is_empty())?;
    Some(ShareTrade {
        id: id.to_owned(),
        name: plain(&row.name),
        trade: Trade {
            id: 0,
            isin: symbol,
            date: row.date,
            units: units * direction,
            price,
            fee: i64::try_from(-(charges + half) / 10_000).unwrap_or(0),
        },
        unclear: direction == 0 || units == 0 || price == 0,
    })
}

fn plain(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(140)
        .collect()
}

/// Some descriptions only repeat internal references or an account number.
fn readable(text: &str) -> bool {
    !text.is_empty()
        && !has_iban(text)
        && !text
            .split(|c: char| !c.is_ascii_hexdigit() && c != '-')
            .any(|word| uuid::Uuid::parse_str(word).is_ok())
}

/// An IBAN in one piece, or in groups of four.
fn has_iban(text: &str) -> bool {
    let words: Vec<_> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    words.iter().enumerate().any(|(i, word)| {
        let b = word.as_bytes();
        b.len() >= 4
            && b[..2].iter().all(u8::is_ascii_alphabetic)
            && b[2..4].iter().all(u8::is_ascii_digit)
            && (b.len() >= 15
                || b.len() == 4
                    && words.get(i + 1).is_some_and(|next| {
                        next.len() == 4 && next.bytes().any(|c| c.is_ascii_digit())
                    }))
    })
}

/// `CARD_ORDERING_FEE` becomes `Card ordering fee`.
fn words(kind: &str) -> String {
    let text = plain(&kind.replace('_', " ")).to_lowercase();
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
    first.unwrap_or_default() + chars.as_str()
}

/// The kinds that `momoni_core::insights::classify` knows, and a title.
fn meaning(row: &Booking, cents: i64) -> (&'static str, String) {
    let side = if cents < 0 { "Debit" } else { "Credit" };
    let title = [&row.name, &row.counterparty_name, &row.description]
        .into_iter()
        .map(|s| plain(s))
        .find(|s| readable(s))
        .unwrap_or_else(|| words(&row.kind));
    let has = |part: &str| has(&row.kind, part);
    if row.category == "TRADING" || has("MATURITY") || has("LIQUIDATION") || has("MARKET") {
        ("Trade", title)
    } else if has("FEE") {
        ("Fee", words(&row.kind))
    } else if has("CARD") {
        (if cents < 0 { "Purchase" } else { "Refund" }, title)
    } else if has("INPAYMENT") {
        // A top-up by card. The money comes from the owner.
        ("Move", "Deposit".into())
    } else if matches!(row.kind.as_str(), "TRANSFER_IN" | "TRANSFER_OUT") {
        // Between the owner's accounts at Trade Republic.
        ("Move", words(&row.kind))
    } else if has("TRANSFER") || has("CUSTOMER") || has("DEBIT") || has("SEPA") {
        let name = plain(&row.counterparty_name);
        (side, if name.is_empty() { title } else { name })
    } else if has("INTEREST") {
        ("Interest", "Interest".into())
    } else if has("DIVIDEND") || has("EARNINGS") {
        ("Dividend", title)
    } else if has("SAVEBACK") {
        ("Reward", "Saveback".into())
    } else if has("BONUS") || has("BENEFITS") || has("GIFT") || has("REFERRAL") {
        ("Reward", title)
    } else if has("TAX") {
        ("Tax", "Taxes on investments".into())
    } else if !row.symbol.is_empty() {
        // Something new about an investment. It must not count as spending.
        ("Trade", title)
    } else {
        // Something new that moved cash. Keep it visible under its own name.
        (side, title)
    }
}

/// Every booking that moved cash or shares.
pub fn read(data: &[u8]) -> Result<Export> {
    let mut seen = HashMap::<String, Vec<Booking>>::new();
    let mut rows = vec![];
    let mut trades = vec![];
    let mut file = csv::Reader::from_reader(data);
    let columns = file.headers().map_err(|_| COLUMNS)?;
    if !NEEDED.iter().all(|name| columns.iter().any(|c| c == *name)) {
        return Err(COLUMNS);
    }
    for row in file.deserialize::<Booking>() {
        let row = row.map_err(|_| LINE)?;
        if row.account_type != "DEFAULT" {
            continue;
        }
        let moves_cash = match row.category.as_str() {
            "CASH" => true,
            // Units of a private fund were paid for earlier.
            "TRADING" => !row.amount.is_empty(),
            // Shares that arrive or leave have a value but move no cash.
            "DELIVERY" | "CORPORATE_ACTION" => false,
            // It could move cash, and then the balance would be wrong.
            _ => return Err(CATEGORY),
        };
        if moves_cash && row.amount.is_empty() {
            return Err(AMOUNT);
        }
        if moves_cash && row.currency != "EUR" {
            return Err(CURRENCY);
        }
        let reference = match row.transaction_id.as_str() {
            "" if moves_cash => return Err(LINE),
            "" => format!("{}/{}", row.datetime, row.symbol),
            reference => reference.to_owned(),
        };
        // A trade and its tax can share an id. The amount is not part of it,
        // because a card payment can still change.
        let mut id = format!("{reference}:{}", row.kind);
        if !moves_cash {
            // Never count these with a payment, or its id could change.
            id += ":shares";
        }
        let same = seen.entry(id.clone()).or_default();
        if same.contains(&row) {
            continue;
        }
        let id = match same.len() {
            0 => id,
            n => format!("{id}:{n}"),
        };
        trades.extend(share_trade(&row, &id).map(|trade| (row.datetime.clone(), trade)));
        if !moves_cash {
            same.push(row);
            continue;
        }
        let cents = cents(&row)?;
        let (kind, title) = meaning(&row, cents);
        let iban = json!(row.counterparty_iban);
        rows.push(Activity {
            id,
            timestamp: row
                .date
                .and_hms_opt(12, 0, 0)
                .ok_or(LINE)?
                .and_utc()
                .timestamp(),
            title,
            kind: kind.into(),
            cents,
            settled: true,
            mcc: row.mcc_code.parse().ok(),
            counterparty: iban_hash(&iban),
            counterparty_bank: iban_bank(&iban),
        });
        same.push(row);
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.timestamp));
    // Storage keeps this order for trades on one day.
    trades.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Export {
        payments: rows,
        trades: trades.into_iter().map(|(_, trade)| trade).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data: &[u8]) -> Result<Vec<Activity>> {
        super::read(data).map(|export| export.payments)
    }

    /// category, type, symbol, shares, price, amount, fee, tax
    fn trades(rows: &[[&str; 8]]) -> Vec<ShareTrade> {
        let rows = rows.iter().enumerate().map(|(i, r)| {
            let [category, kind, symbol, shares, price, amount, fee, tax] = r;
            let currency = if amount.is_empty() { "" } else { "EUR" };
            format!("2026-12-01T10:00:00Z,2026-12-02,DEFAULT,{category},{kind},STOCK,Example,{symbol},{shares},{price},{amount},{fee},{tax},{currency},,,,,id-{i},,,,\n")
        });
        let text = HEAD.to_owned() + &rows.collect::<String>();
        super::read(text.as_bytes()).unwrap().trades
    }

    #[test]
    fn shares_come_with_their_units_price_and_costs() {
        let isin = "IE00B4L5Y983";
        // units, price, fee, unclear
        let cases = [
            (
                [
                    "TRADING",
                    "BUY",
                    isin,
                    "0.0456780000",
                    "218.9237598406",
                    "-10.00",
                    "",
                    "",
                ],
                (45_678, 218_923_760, 0, false),
            ),
            (
                [
                    "TRADING",
                    "BUY",
                    isin,
                    "2.0000000000",
                    "50.0000005000",
                    "-100.00",
                    "-1.00",
                    "-0.30",
                ],
                (2_000_000, 50_000_001, 130, false),
            ),
            (
                ["TRADING", "SELL", isin, "2", "60", "120.00", "-1.00", ""],
                (-2_000_000, 60_000_000, 100, false),
            ),
            (
                ["TRADING", "SELL", isin, "-2", "60", "120.00", "", ""],
                (-2_000_000, 60_000_000, 0, false),
            ),
            // A price in percent, and one that is missing.
            (
                ["TRADING", "BUY", isin, "100", "98.5", "-98.50", "", ""],
                (100_000_000, 985_000, 0, false),
            ),
            (
                [
                    "DELIVERY",
                    "FREE_RECEIPT",
                    "BTC",
                    "0.5",
                    "",
                    "20.00",
                    "",
                    "",
                ],
                (500_000, 40_000_000, 0, false),
            ),
            (
                ["TRADING", "BUY", isin, "3", "", "", "", ""],
                (3_000_000, 0, 0, true),
            ),
            (
                ["TRADING", "BUY", isin, "", "", "-10.00", "", ""],
                (0, 0, 0, true),
            ),
            (
                ["CORPORATE_ACTION", "SPLIT", isin, "9", "", "", "", ""],
                (0, 0, 0, true),
            ),
            // A bond that ends leaves the account.
            (
                ["CASH", "FINAL_MATURITY", isin, "100", "", "100.00", "", ""],
                (-100_000_000, 1_000_000, 0, false),
            ),
            (
                ["CASH", "LIQUIDATION", isin, "", "", "100.00", "", ""],
                (0, 0, 0, true),
            ),
            // Unreadable shares never stop the payments.
            (
                ["TRADING", "BUY", isin, "1E-7", "", "-10.00", "", ""],
                (0, 0, 0, true),
            ),
            (
                ["DELIVERY", "FREE_RECEIPT", isin, "1E-7", "x", "", "x", ""],
                (0, 0, 0, true),
            ),
        ];
        for (row, wanted) in cases {
            let found = trades(&[row]).remove(0);
            let t = &found.trade;
            assert_eq!((t.units, t.price, t.fee, found.unclear), wanted, "{row:?}");
            assert_eq!((t.isin.as_str(), found.name.as_str()), (row[2], "Example"));
            assert_eq!(t.date.to_string(), "2026-12-02");
        }
        assert!(
            trades(&[
                ["CASH", "DIVIDEND", isin, "2", "0.5", "1.00", "", ""],
                ["CORPORATE_ACTION", "NOTICE", isin, "", "", "", "", ""],
            ])
            .is_empty()
        );
    }

    #[test]
    fn trades_are_in_order_and_need_no_id_without_cash() {
        let line = |time: &str, kind: &str, id: &str| {
            format!(
                "2026-12-02T{time}Z,2026-12-02,DEFAULT,DELIVERY,{kind},STOCK,Example,BTC,1,2,,,,,,,,,{id},,,,\n"
            )
        };
        let text = [
            HEAD,
            &line("12:00:00", "FREE_RECEIPT", "a"),
            &line("09:00:00", "FREE_RECEIPT", ""),
        ];
        let export = super::read(text.concat().as_bytes()).unwrap();
        let ids: Vec<_> = export.trades.iter().map(|t| t.id.as_str()).collect();
        let named = "2026-12-02T09:00:00Z/BTC:FREE_RECEIPT:shares";
        assert_eq!(ids, [named, "a:FREE_RECEIPT:shares"]);
    }

    #[test]
    fn shares_without_cash_never_change_the_id_of_a_payment() {
        let line = |category: &str, amount: &str| {
            format!(
                "2026-12-01T10:00:00Z,2026-12-02,DEFAULT,{category},FINAL_MATURITY,BOND,Example,IE00B4L5Y983,1,,{amount},,,EUR,,,,,same,,,,\n"
            )
        };
        let text = format!(
            "{HEAD}{}{}",
            line("CORPORATE_ACTION", ""),
            line("CASH", "5.00")
        );
        let export = super::read(text.as_bytes()).unwrap();
        assert_eq!(export.payments[0].id, "same:FINAL_MATURITY");
        assert_eq!(export.trades[0].id, "same:FINAL_MATURITY:shares");
        assert_eq!(
            super::read((text + &line("CORPORATE_ACTION", "")).as_bytes()),
            Ok(export)
        );
    }

    const HEAD: &str = "datetime,date,account_type,category,type,asset_class,name,symbol,shares,price,amount,fee,tax,currency,original_amount,original_currency,fx_rate,description,transaction_id,counterparty_name,counterparty_iban,payment_reference,mcc_code\n";

    /// category, type, name, symbol, amount, fee, tax, counterparty, iban, mcc
    fn file(rows: &[[&str; 10]]) -> String {
        let rows = rows.iter().enumerate().map(|(i, r)| {
            let [category, kind, name, symbol, amount, fee, tax, who, iban, mcc] = r;
            let currency = if amount.is_empty() { "" } else { "EUR" };
            format!("\"2026-12-01T23:30:00.000001Z\",\"2026-12-02\",\"DEFAULT\",\"{category}\",\"{kind}\",\"\",\"{name}\",\"{symbol}\",\"\",\"\",\"{amount}\",\"{fee}\",\"{tax}\",\"{currency}\",\"\",\"\",\"\",\"\",\"id-{i}\",\"{who}\",\"{iban}\",\"\",\"{mcc}\"\n")
        });
        HEAD.to_owned() + &rows.collect::<String>()
    }

    fn category(row: &Activity) -> &'static str {
        momoni_core::insights::classify(row, &Default::default())
    }

    #[test]
    fn bookings_become_payments() {
        let isin = "IE00B4L5Y983";
        let cases = [
            (
                [
                    "CASH",
                    "CARD_TRANSACTION",
                    "SPAR, Ljubljana",
                    "",
                    "-23.450000",
                    "",
                    "",
                    "",
                    "",
                    "5411",
                ],
                -2345,
                "Groceries",
            ),
            (
                [
                    "CASH",
                    "CARD_TRANSACTION_REFUND",
                    "SPAR",
                    "",
                    "7.990000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                799,
                "Refund",
            ),
            (
                [
                    "CASH",
                    "CARD_ORDERING_FEE",
                    "",
                    "",
                    "-5.000000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                -500,
                "Bank",
            ),
            (
                [
                    "CASH",
                    "CUSTOMER_INPAYMENT",
                    "",
                    "",
                    "50.500000",
                    "-0.50",
                    "",
                    "",
                    "",
                    "",
                ],
                5000,
                "Transfer",
            ),
            (
                [
                    "CASH",
                    "TRANSFER_INSTANT_INBOUND",
                    "",
                    "",
                    "500.000000",
                    "",
                    "",
                    "Ana Primer",
                    "DE02120300000000202051",
                    "",
                ],
                50000,
                "People",
            ),
            (
                [
                    "CASH",
                    "INTEREST_PAYMENT",
                    "",
                    "",
                    "4.230000",
                    "",
                    "-1.06",
                    "",
                    "",
                    "",
                ],
                317,
                "Income",
            ),
            (
                [
                    "CASH", "DIVIDEND", "Apple", isin, "1.000000", "", "-0.15", "", "", "",
                ],
                85,
                "Income",
            ),
            (
                [
                    "CASH",
                    "BENEFITS_SAVEBACK",
                    "",
                    isin,
                    "1.240000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                124,
                "Income",
            ),
            (
                [
                    "CASH",
                    "TAX_OPTIMIZATION",
                    "",
                    "",
                    "-2.000000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                -200,
                "Taxes",
            ),
            (
                [
                    "CASH",
                    "FINAL_MATURITY",
                    "Juni 2028",
                    isin,
                    "100.000000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                10000,
                "Transfer",
            ),
            (
                [
                    "CASH",
                    "PRIVATE_MARKET_BUY",
                    "Fund",
                    isin,
                    "-100.000000",
                    "-1.00",
                    "",
                    "",
                    "",
                    "",
                ],
                -10100,
                "Transfer",
            ),
            (
                [
                    "TRADING", "BUY", "iShares", isin, "-50.00", "-1.00", "", "", "", "",
                ],
                -5100,
                "Transfer",
            ),
            (
                [
                    "TRADING", "SELL", "iShares", isin, "80.00", "-1.00", "-2.50", "", "", "",
                ],
                7650,
                "Transfer",
            ),
            // New types: never spending when it is about an investment.
            (
                [
                    "CASH",
                    "SOMETHING_NEW",
                    "iShares",
                    isin,
                    "-9.000000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                -900,
                "Transfer",
            ),
            (
                [
                    "CASH",
                    "SOMETHING_NEW",
                    "",
                    "",
                    "-9.000000",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                -900,
                "Other",
            ),
        ];
        for (row, cents, wanted) in cases {
            let rows = read(file(&[row]).as_bytes()).unwrap();
            assert_eq!(rows.len(), 1, "{row:?}");
            assert_eq!(
                (rows[0].cents, category(&rows[0])),
                (cents, wanted),
                "{row:?}"
            );
            let day = chrono::DateTime::from_timestamp(rows[0].timestamp, 0).unwrap();
            assert_eq!(day.date_naive().to_string(), "2026-12-02");
        }
        // Units without a payment, and shares that were delivered.
        for row in [
            ["TRADING", "BUY", "Fund", isin, "", "", "", "", "", ""],
            [
                "DELIVERY",
                "FREE_RECEIPT",
                "Bitcoin",
                "BTC",
                "20.00",
                "",
                "",
                "",
                "",
                "",
            ],
            [
                "CORPORATE_ACTION",
                "FINAL_MATURITY",
                "Juni 2028",
                isin,
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        ] {
            assert!(read(file(&[row]).as_bytes()).unwrap().is_empty());
        }
    }

    #[test]
    fn a_transfer_knows_the_other_account() {
        let iban = "SI56 1910 0000 0123 438";
        let row = [
            "CASH",
            "TRANSFER_OUTBOUND",
            "",
            "",
            "-5.00",
            "",
            "",
            "Maja",
            iban,
            "",
        ];
        let rows = read(file(&[row]).as_bytes()).unwrap();
        assert_eq!(rows[0].title, "Maja");
        assert_eq!(rows[0].counterparty, iban_hash(&json!(iban)));
        assert!(rows[0].counterparty.is_some());
    }

    #[test]
    fn a_reference_is_not_a_title() {
        let row = ["CASH", "REFERRAL", "", "", "10.00", "", "", "", "", ""];
        let id = "0b7a1c52-3f7e-4a55-9a0e-6f1d2c3b4a59";
        let described = |text: &str| {
            let file = file(&[row]).replace("\"\",\"id-0\"", &format!("\"{text}\",\"id-0\""));
            read(file.as_bytes()).unwrap().remove(0)
        };
        let bonus = described(&format!(" Referral {id} for {id}"));
        assert_eq!(
            (bonus.title.as_str(), category(&bonus)),
            ("Referral", "Income")
        );
        assert_eq!(described("Welcome bonus").title, "Welcome bonus");
        for iban in ["DE02120300000000202051", "DE02 1203 0000 0000 2020 51"] {
            assert_eq!(described(&format!("From Ana ({iban})")).title, "Referral");
        }
        assert_eq!(described("Gift IE00B4L5Y983").title, "Gift IE00B4L5Y983");
    }

    #[test]
    fn unknown_files_are_refused() {
        let row = [
            "CASH",
            "CARD_TRANSACTION",
            "A",
            "",
            "-1.00",
            "",
            "",
            "",
            "",
            "",
        ];
        let good = file(&[row]);
        let error = |from, to| read(good.replace(from, to).as_bytes()).err();
        assert_eq!(error("mcc_code", "mcc"), Some(COLUMNS));
        assert_eq!(error("\"EUR\"", "\"USD\""), Some(CURRENCY));
        assert_eq!(error("id-0", ""), Some(LINE));
        assert_eq!(error("\"CASH\"", "\"CARDS\""), Some(CATEGORY));
        assert_eq!(error("-1.00", "1,00"), Some(AMOUNT));
        assert!(read(b"{\"url\":\"https://example.com\"}").is_err());
        assert!(read(b"").is_err());
        assert!(read(HEAD.as_bytes()).unwrap().is_empty(), "a quiet account");
        for amount in ["", "1,00", "1e3", "--1", "1.0000001", ".5", "1."] {
            assert!(
                read(good.replace("-1.00", amount).as_bytes()).is_err(),
                "{amount}"
            );
        }
        // The same line twice counts once. Another line with its id counts too.
        let line = good.lines().nth(1).unwrap();
        let more = format!("{good}{line}\n{}\n", line.replace("-1.00", "-2.00"));
        let rows = read(more.as_bytes()).unwrap();
        let ids = rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>();
        let id = "id-0:CARD_TRANSACTION";
        assert_eq!(ids, [id, &format!("{id}:1")]);
        // Another kind keeps its own id, also when a later export has only it.
        let fee = line.replace("CARD_TRANSACTION", "CARD_FEE");
        let ids = |text: String| {
            let rows = read(text.as_bytes()).unwrap();
            rows.into_iter().map(|r| r.id).collect::<Vec<_>>()
        };
        assert_eq!(
            ids(format!("{good}{fee}\n"))[1..],
            ids(format!("{HEAD}{fee}\n"))
        );
    }
}
