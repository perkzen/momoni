//! An investment account in EUR. Units and prices are whole millionths and
//! money is whole cents, so nothing is rounded before the final amount.
use chrono::NaiveDate;
use std::collections::BTreeMap;

/// Id of the OTP INR at the end of a transfer. It is not a connected bank.
pub const INR: &str = "otp-inr";
pub const INR_NAME: &str = "OTP INR";
/// SHA-256 of SI56045150002425702, the account OTP publishes for INR deposits.
/// Bank activity only keeps hashed account numbers.
pub const INR_ACCOUNT: &str = "4e8be315fcbc791bbaa3b8cbc8270d0e3ee527e5930adca3e3c4540e6fbcf48d";

pub const MICROS: i64 = 1_000_000;
/// Far above any private holding, and low enough that sums cannot overflow.
const LIMIT: i64 = 1_000_000_000 * MICROS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CashKind {
    Deposit,
    Withdrawal,
    Dividend,
    Fee,
    /// The difference to the cash OTP shows.
    Correction,
}
impl CashKind {
    pub const TYPED: [Self; 4] = [Self::Deposit, Self::Withdrawal, Self::Dividend, Self::Fee];

    pub fn name(self) -> &'static str {
        match self {
            Self::Deposit => "Deposit",
            Self::Withdrawal => "Withdrawal",
            Self::Dividend => "Dividend",
            Self::Fee => "Fee",
            Self::Correction => "Correction",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::TYPED
            .into_iter()
            .chain([Self::Correction])
            .find(|kind| kind.name() == name)
    }
    pub fn outgoing(self) -> bool {
        matches!(self, Self::Withdrawal | Self::Fee)
    }
    /// The owner's own money, rather than a gain or a loss.
    fn contribution(self) -> bool {
        matches!(self, Self::Deposit | Self::Withdrawal)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cash {
    pub id: i64,
    pub date: NaiveDate,
    pub kind: CashKind,
    /// Money leaving the INR is negative.
    pub cents: i64,
    pub detected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trade {
    pub id: i64,
    pub isin: String,
    pub date: NaiveDate,
    /// Sales are negative.
    pub units: i64,
    pub price: i64,
    pub fee: i64,
}
impl Trade {
    /// What the units cost or brought in, without the fee.
    pub fn amount(&self) -> i128 {
        worth(self.units, self.price)
    }
}

/// A change in shares from a bank's export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareTrade {
    /// Stays the same in every export.
    pub id: String,
    pub name: String,
    /// `isin` is what the export calls the symbol. Crypto has a short code.
    pub trade: Trade,
    /// The export does not say everything that the holding depends on.
    pub unclear: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Instrument {
    pub name: String,
    pub price: Option<(i64, NaiveDate)>,
    /// The last day the price service was asked.
    pub checked: Option<NaiveDate>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Holding {
    pub isin: String,
    pub name: String,
    pub units: i64,
    /// What the units still held cost, with purchase fees.
    pub cost: i128,
    pub price: i64,
    pub priced: NaiveDate,
    /// The price is the owner's own last trade, because nothing newer is known.
    pub from_trade: bool,
    pub value: i128,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Portfolio {
    pub holdings: Vec<Holding>,
    pub cash: i128,
    pub paid_in: i128,
    pub value: i128,
}
impl Portfolio {
    pub fn gain(&self) -> i128 {
        self.value - self.paid_in
    }
}

/// Cents, rounded half away from zero.
pub fn worth(units: i64, price: i64) -> i128 {
    let exact = i128::from(units) * i128::from(price);
    let cent = i128::from(MICROS) * i128::from(MICROS) / 100;
    (exact + exact.signum() * cent / 2) / cent
}

/// Purchases come first on the same day, because confirmations carry no time.
fn ordered(trades: &[Trade]) -> Vec<&Trade> {
    let mut rows: Vec<_> = trades.iter().collect();
    rows.sort_by_key(|t| (t.date, t.units < 0, t.id));
    rows
}

/// No investment is ever sold before it is bought.
pub fn consistent(trades: &[Trade]) -> bool {
    consistent_within(trades, 0)
}

/// The same for units that were rounded and can be off by `slack` millionths.
pub fn consistent_within(trades: &[Trade], slack: usize) -> bool {
    let mut held: BTreeMap<&str, i128> = BTreeMap::new();
    ordered(trades).into_iter().all(|t| {
        let units = held.entry(&t.isin).or_default();
        *units += i128::from(t.units);
        *units >= -(slack as i128)
    })
}

pub fn portfolio(
    trades: &[Trade],
    cash: &[Cash],
    instruments: &BTreeMap<String, Instrument>,
) -> Portfolio {
    struct Open {
        units: i64,
        cost: i128,
        last: (i64, NaiveDate),
    }
    let mut out = Portfolio::default();
    for row in cash {
        out.cash += i128::from(row.cents);
        if row.kind.contribution() {
            out.paid_in += i128::from(row.cents);
        }
    }
    let mut open: BTreeMap<&str, Open> = BTreeMap::new();
    for t in ordered(trades) {
        out.cash -= t.amount() + i128::from(t.fee);
        let entry = open.entry(&t.isin).or_insert(Open {
            units: 0,
            cost: 0,
            last: (t.price, t.date),
        });
        if t.units > 0 {
            entry.cost += t.amount() + i128::from(t.fee);
        } else if entry.units > 0 {
            // A sale takes its share of the average cost.
            entry.cost += entry.cost * i128::from(t.units) / i128::from(entry.units);
        }
        entry.units += t.units;
        // An export can miss a price. That is not a new one.
        if t.price > 0 {
            entry.last = (t.price, t.date);
        }
    }
    for (isin, entry) in open.into_iter().filter(|(_, e)| e.units > 0) {
        let known = instruments.get(isin);
        let quote = known.and_then(|i| i.price).filter(|p| p.1 >= entry.last.1);
        let (price, priced) = quote.unwrap_or(entry.last);
        let value = worth(entry.units, price);
        out.value += value;
        out.holdings.push(Holding {
            isin: isin.to_owned(),
            name: known
                .map(|i| i.name.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(isin)
                .to_owned(),
            units: entry.units,
            cost: entry.cost,
            price,
            priced,
            from_trade: quote.is_none(),
            value,
        });
    }
    out.value += out.cash;
    out.holdings.sort_by_key(|h| std::cmp::Reverse(h.value));
    out
}

/// A positive number of units or a price, with up to six decimals. Slovenian
/// documents use a decimal comma. Two separators could mean anything.
pub fn parse_micros(text: &str) -> Option<i64> {
    let text = text.trim().replace(',', ".");
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if whole.is_empty()
        || fraction.len() > 6
        || text.ends_with('.')
        || !(whole.bytes().chain(fraction.bytes())).all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let value = format!("{whole}{fraction:0<6}").parse().ok()?;
    (1..=LIMIT).contains(&value).then_some(value)
}

/// An amount in EUR that is not negative, with the same decimal comma.
pub fn parse_amount(text: &str) -> Option<i64> {
    crate::parse_eur(&text.trim().replace(',', ".")).filter(|c| (0..=LIMIT / 100).contains(c))
}

/// Up to six decimals, without zeros at the end.
pub fn micros(value: i64) -> String {
    let text = format!("{}.{:06}", value / MICROS, value % MICROS);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Checks the last digit too, so a typing mistake never finds another company.
pub fn parse_isin(text: &str) -> Option<String> {
    let isin: String = text.split_whitespace().collect::<String>().to_uppercase();
    let bytes = isin.as_bytes();
    if bytes.len() != 12
        || !bytes[..2].iter().all(u8::is_ascii_uppercase)
        || !bytes[2..].iter().all(u8::is_ascii_alphanumeric)
        || !bytes[11].is_ascii_digit()
    {
        return None;
    }
    let digits: Vec<u32> = isin
        .chars()
        .filter_map(|c| c.to_digit(36))
        .flat_map(|n| (n > 9).then_some(n / 10).into_iter().chain([n % 10]))
        .collect();
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| {
            if i % 2 == 0 {
                *d
            } else {
                d * 2 / 10 + d * 2 % 10
            }
        })
        .sum();
    sum.is_multiple_of(10).then_some(isin)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FUND: &str = "IE00B4L5Y983";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }
    fn trade(id: i64, date: &str, units: &str, price: &str, fee: i64) -> Trade {
        let sale = units.starts_with('-');
        let units = parse_micros(units.trim_start_matches('-')).unwrap();
        Trade {
            id,
            isin: FUND.into(),
            date: day(date),
            units: if sale { -units } else { units },
            price: parse_micros(price).unwrap(),
            fee,
        }
    }
    fn cash(kind: CashKind, cents: i64) -> Cash {
        Cash {
            id: 0,
            date: day("2026-01-01"),
            kind,
            cents,
            detected: false,
        }
    }
    fn quote(price: &str, date: &str) -> BTreeMap<String, Instrument> {
        let price = Some((parse_micros(price).unwrap(), day(date)));
        let name = "World".into();
        BTreeMap::from([(
            FUND.into(),
            Instrument {
                name,
                price,
                checked: None,
            },
        )])
    }

    #[test]
    fn buying_moves_wealth_and_only_fees_and_prices_change_it() {
        let paid = [cash(CashKind::Deposit, 50_000)];
        let none = BTreeMap::new();
        let before = portfolio(&[], &paid, &none);
        assert_eq!((before.value, before.gain()), (50_000, 0));
        let buy = trade(1, "2026-01-02", "5", "100", 0);
        let bought = portfolio(std::slice::from_ref(&buy), &paid, &none);
        assert_eq!((bought.value, bought.cash, bought.gain()), (50_000, 0, 0));
        assert!(bought.holdings[0].from_trade);
        assert_eq!(bought.holdings[0].name, FUND);

        let fee = trade(1, "2026-01-02", "4", "100", 500);
        let p = portfolio(std::slice::from_ref(&fee), &paid, &none);
        assert_eq!((p.value, p.cash, p.gain()), (49_500, 9_500, -500));
        assert_eq!(p.holdings[0].cost, 40_500);

        let p = portfolio(&[buy], &paid, &quote("110.5", "2026-01-05"));
        assert_eq!((p.value, p.gain(), p.cash), (55_250, 5_250, 0));
        assert_eq!(
            (p.holdings[0].units, p.holdings[0].cost),
            (5 * MICROS, 50_000)
        );
        assert_eq!(p.holdings[0].name, "World");
        assert!(!p.holdings[0].from_trade);
    }

    #[test]
    fn a_trade_without_a_price_keeps_the_last_one() {
        let buy = trade(1, "2026-01-10", "1", "100", 0);
        let more = Trade {
            id: 2,
            date: day("2026-01-11"),
            price: 0,
            ..buy.clone()
        };
        let p = portfolio(&[buy, more], &[], &BTreeMap::new());
        let h = &p.holdings[0];
        assert_eq!((h.units, h.value, h.cost), (2 * MICROS, 20_000, 10_000));
        assert_eq!(h.priced, day("2026-01-10"));
    }

    #[test]
    fn a_price_older_than_the_last_trade_is_not_used() {
        let buy = trade(1, "2026-01-10", "1", "100", 0);
        let p = portfolio(&[buy], &[], &quote("50", "2026-01-09"));
        assert_eq!(p.holdings[0].price, 100 * MICROS);
        assert!(p.holdings[0].from_trade);
    }

    #[test]
    fn sales_use_the_average_cost_and_dividends_are_a_gain() {
        let rows = [
            trade(3, "2026-02-01", "-10", "30", 100),
            trade(1, "2026-01-01", "10", "10", 0),
            trade(2, "2026-01-02", "10", "20", 0),
        ];
        let money = [
            cash(CashKind::Deposit, 40_000),
            cash(CashKind::Withdrawal, -10_000),
            cash(CashKind::Dividend, 250),
            cash(CashKind::Fee, -50),
        ];
        let p = portfolio(&rows, &money, &BTreeMap::new());
        assert_eq!(p.paid_in, 30_000);
        assert_eq!(p.cash, 40_000 - 10_000 + 250 - 50 - 30_000 + 30_000 - 100);
        assert_eq!((p.holdings[0].cost, p.holdings[0].value), (15_000, 30_000));

        let mut all = rows.to_vec();
        all.push(trade(4, "2026-02-02", "-10", "30", 0));
        assert!(consistent(&all));
        assert!(
            portfolio(&all, &money, &BTreeMap::new())
                .holdings
                .is_empty()
        );
        all.push(trade(5, "2026-02-03", "-0.000001", "30", 0));
        assert!(!consistent(&all));
    }

    #[test]
    fn a_sale_needs_an_earlier_or_same_day_purchase() {
        let buy = trade(2, "2026-01-02", "1", "10", 0);
        assert!(consistent(&[
            trade(1, "2026-01-02", "-1", "10", 0),
            buy.clone()
        ]));
        assert!(!consistent(&[trade(1, "2026-01-01", "-1", "10", 0), buy]));
    }

    #[test]
    fn exact_numbers() {
        for (text, value) in [
            ("84,255", 84_255_000),
            ("0.000001", 1),
            (" 12 ", 12_000_000),
        ] {
            assert_eq!(parse_micros(text), Some(value));
        }
        for text in [
            "",
            "0",
            "-1",
            "1.234,56",
            "1,234,567",
            "1.",
            ".5",
            "1e3",
            "1.2345678",
            "1000000001",
        ] {
            assert_eq!(parse_micros(text), None, "{text}");
        }
        assert_eq!(parse_amount("3,5"), Some(350));
        assert_eq!(parse_amount("0"), Some(0));
        for text in ["-3", "3.555", "1.000,00", ""] {
            assert_eq!(parse_amount(text), None, "{text}");
        }
        assert_eq!(micros(84_255_000), "84.255");
        assert_eq!(micros(10_000_000), "10");
        // Half a cent rounds away from zero on both sides.
        assert_eq!(worth(MICROS, 5_000), 1);
        assert_eq!(worth(-MICROS, 5_000), -1);
        assert_eq!(worth(MICROS, 4_999), 0);
        let most = worth(LIMIT, LIMIT);
        assert_eq!(most, 100_000_000_000_000_000_000);
    }

    #[test]
    fn isin_mistakes_are_caught() {
        for good in ["US0378331005", "ie00b4l5y983", "SI00 3110 2120"] {
            assert!(parse_isin(good).is_some(), "{good}");
        }
        for bad in [
            "US0378331006",
            "IE00B4L5Y938",
            "US037833100",
            "",
            "US03783310é5",
        ] {
            assert_eq!(parse_isin(bad), None, "{bad}");
        }
    }
}
