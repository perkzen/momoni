//! Crypto in exact decimals. Millionths of a coin are too coarse: a satoshi is
//! a hundredth of one, and some coins cost less than a millionth of a euro.
use std::{collections::HashMap, fmt};

const DECIMALS: usize = 18;
const ONE: u128 = 10u128.pow(DECIMALS as u32);
/// Above the supply of every coin, and low enough that money cannot overflow.
const LIMIT: u128 = 10_000_000_000_000_000 * ONE;

/// A number of coins or a price, never negative, with 18 exact decimals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Amount(u128);

impl Amount {
    pub const ONE: Self = Self(ONE);

    /// Digits with at most one dot. Refuses what it cannot keep exactly.
    pub fn parse(text: &str) -> Option<Self> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit());
        if !digits(whole) || !digits(fraction) {
            return None;
        }
        let fraction = fraction.trim_end_matches('0');
        if fraction.len() > DECIMALS {
            return None;
        }
        let units = format!("{whole}{fraction:0<DECIMALS$}").parse().ok()?;
        Self::checked(units)
    }

    fn checked(units: u128) -> Option<Self> {
        (units <= LIMIT).then_some(Self(units))
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn plus(self, other: Self) -> Option<Self> {
        Self::checked(self.0.checked_add(other.0)?)
    }

    /// Never below zero.
    pub fn minus(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    /// `self * by / over`, rounded once at the last decimal.
    pub fn scale(self, by: Self, over: Self) -> Option<Self> {
        Self::checked(mul_div(self.0, by.0, over.0)?)
    }
}

impl fmt::Display for Amount {
    /// Every decimal, without zeros at the end.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = format!("{}.{:0DECIMALS$}", self.0 / ONE, self.0 % ONE);
        f.write_str(text.trim_end_matches('0').trim_end_matches('.'))
    }
}

/// `a * b / d` rounded half up. The product can need 256 bits.
fn mul_div(a: u128, b: u128, d: u128) -> Option<u128> {
    // The remainder is doubled below, so it must stay under 2^127.
    if d == 0 || d > u128::MAX / 2 {
        return None;
    }
    const LOW: u128 = u64::MAX as u128;
    let (a1, a0, b1, b0) = (a >> 64, a & LOW, b >> 64, b & LOW);
    let low = a0 * b0;
    let middle = a1 * b0 + (low >> 64);
    let other = a0 * b1 + (middle & LOW);
    let high = a1 * b1 + (middle >> 64) + (other >> 64);
    let low = (other << 64) | (low & LOW);
    // Long division, one bit at a time.
    let (mut quotient, mut rest) = (0u128, 0u128);
    for bit in (0..256).rev() {
        let word = if bit >= 128 { high } else { low };
        rest = (rest << 1) | ((word >> (bit % 128)) & 1);
        if quotient >> 127 == 1 {
            return None;
        }
        quotient <<= 1;
        if rest >= d {
            rest -= d;
            quotient |= 1;
        }
    }
    quotient.checked_add(u128::from(rest * 2 >= d))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coin {
    /// What the exchange calls it, such as BTC.
    pub asset: String,
    pub amount: Amount,
    /// EUR for one coin. Missing when the exchange has no way to price it.
    pub price: Option<Amount>,
}
impl Coin {
    /// Whole cents, rounded once.
    pub fn value(&self) -> Option<i128> {
        // Both are below the limit, so the result always fits.
        let cents = mul_div(self.amount.0, self.price?.0, ONE * (ONE / 100))?;
        i128::try_from(cents).ok()
    }
}

/// One time that coins came, left or were swapped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Move {
    pub id: String,
    /// Milliseconds since 1970.
    pub at: i64,
    pub got: Option<(String, Amount)>,
    pub gave: Option<(String, Amount)>,
    pub fee: Option<(String, Amount)>,
    /// What `got` cost in EUR. Zero for a reward, missing when nobody knows,
    /// as for coins that came from another wallet.
    pub eur: Option<Amount>,
}

#[derive(Clone, Copy, Default)]
struct Pile {
    units: Amount,
    cost: Amount,
    /// The part of `units` that has no known cost.
    unknown: Amount,
}
impl Pile {
    /// Take units out at the average cost, and return that cost.
    fn take(&mut self, units: Amount) -> Option<Amount> {
        if units >= self.units {
            return Some(std::mem::take(self).cost);
        }
        let cost = self.cost.scale(units, self.units)?;
        self.unknown = self.unknown.minus(self.unknown.scale(units, self.units)?);
        self.cost = self.cost.minus(cost);
        self.units = self.units.minus(units);
        Some(cost)
    }
}

/// What the coins still held cost, in cents, by average cost like shares.
/// Missing when the moves explain less than 95% of them. The small rest is
/// interest, which was free.
pub fn paid(moves: &[Move], coins: &[Coin]) -> HashMap<String, i128> {
    let mut moves: Vec<_> = moves.iter().collect();
    moves.sort_by_key(|m| m.at);
    let mut piles: HashMap<&str, Pile> = HashMap::new();
    for m in moves {
        if follow(m, &mut piles).is_none() {
            return HashMap::new();
        }
    }
    let cost = |coin: &Coin| {
        let mut pile = *piles.get(&*coin.asset)?;
        // Coins that left some other way take their share of the cost along.
        pile.take(pile.units.minus(coin.amount))?;
        let known = pile.units.minus(pile.unknown);
        let least = coin.amount.scale(Amount(95), Amount(100))?;
        if known.is_zero() || known < least {
            return None;
        }
        let cents = i128::try_from(pile.cost.0 / (ONE / 100)).ok()?;
        Some((coin.asset.clone(), cents))
    };
    coins.iter().filter_map(cost).collect()
}

fn follow<'a>(m: &'a Move, piles: &mut HashMap<&'a str, Pile>) -> Option<()> {
    if let Some((asset, units)) = &m.gave {
        piles.entry(asset).or_default().take(*units)?;
    }
    let got = m.got.as_ref().map(|(asset, _)| &**asset);
    // A fee in another coin is a part of what `got` cost.
    let mut cost = m.eur;
    if let Some((asset, units)) = &m.fee
        && got != Some(asset)
    {
        let fee = piles.entry(asset).or_default().take(*units)?;
        cost = match cost {
            Some(cost) => Some(cost.plus(fee)?),
            None => None,
        };
    }
    if let Some((asset, units)) = &m.got {
        let mut units = *units;
        if let Some((fee, taken)) = &m.fee
            && fee == asset
        {
            units = units.minus(*taken);
        }
        let pile = piles.entry(asset).or_default();
        pile.units = pile.units.plus(units)?;
        match cost {
            Some(cost) => pile.cost = pile.cost.plus(cost)?,
            None => pile.unknown = pile.unknown.plus(units)?,
        }
    }
    Some(())
}

/// The value of the coins that have a price.
pub fn total(coins: &[Coin]) -> i128 {
    coins.iter().filter_map(Coin::value).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amount(text: &str) -> Amount {
        Amount::parse(text).unwrap()
    }
    fn coin(units: &str, price: &str) -> Coin {
        Coin {
            asset: "TEST".into(),
            amount: amount(units),
            price: Some(amount(price)),
        }
    }

    #[test]
    fn keeps_every_decimal() {
        for text in ["0.00000001", "0.123456789012345678", "21000000", "0", "1.5"] {
            assert_eq!(amount(text).to_string(), text);
        }
        assert_eq!(amount("1.50000000000000000000").to_string(), "1.5");
        assert!(amount("0.00").is_zero());
        for text in [
            "",
            ".5",
            "5.",
            "-1",
            "+1",
            "1e-8",
            "1,5",
            " 1",
            "1.2.3",
            "0.0000000000000000001",
            "99999999999999999999",
        ] {
            assert_eq!(Amount::parse(text), None, "{text}");
        }
    }

    #[test]
    fn values_round_once_to_cents() {
        // A satoshi, and a coin that costs less than a millionth of a euro.
        assert_eq!(coin("0.00000001", "80000").value(), Some(0));
        assert_eq!(coin("0.00000007", "80000").value(), Some(1));
        assert_eq!(coin("123456789", "0.0000004").value(), Some(4938));
        assert_eq!(coin("1", "0.005").value(), Some(1));
        assert_eq!(coin("1", "0.004999999999999999").value(), Some(0));
        // 1e-18 below half a cent must not be rounded up in two steps.
        assert_eq!(coin("0.999999999999999999", "0.005").value(), Some(0));
        let most = coin("10000000000000000", "10000000000000000");
        assert_eq!(most.value(), Some(10i128.pow(34)));
    }

    #[test]
    fn converts_through_another_price() {
        let third = Amount::ONE.scale(Amount::ONE, amount("3")).unwrap();
        assert_eq!(third.to_string(), "0.333333333333333333");
        let eur = amount("117").scale(Amount::ONE, amount("1.17")).unwrap();
        assert_eq!(eur, amount("100"));
        assert_eq!(Amount::ONE.scale(Amount::ONE, amount("0")), None);
        let most = amount("10000000000000000");
        assert_eq!(most.scale(most, Amount::ONE), None);
    }

    #[test]
    fn the_total_leaves_out_coins_without_a_price() {
        let unknown = Coin {
            price: None,
            ..coin("5", "1")
        };
        let sum = total(&[coin("2", "10"), unknown, coin("1", "0.5")]);
        assert_eq!(sum, 2050);
    }

    fn got(at: i64, asset: &str, units: &str, eur: Option<&str>) -> Move {
        Move {
            at,
            got: Some((asset.into(), amount(units))),
            eur: eur.map(amount),
            ..Move::default()
        }
    }
    fn held(asset: &str, units: &str) -> Vec<Coin> {
        vec![Coin {
            asset: asset.into(),
            ..coin(units, "1")
        }]
    }

    #[test]
    fn sold_coins_leave_at_the_average_cost() {
        let sale = Move {
            at: 3,
            gave: Some(("BTC".into(), amount("1"))),
            ..Move::default()
        };
        // Not in order, as when several lists are put together.
        let moves = [
            sale,
            got(2, "BTC", "1", Some("300")),
            got(1, "BTC", "1", Some("100")),
        ];
        assert_eq!(paid(&moves, &held("BTC", "1"))["BTC"], 20_000);
        // Half of it left in a way that is not in the list.
        assert_eq!(paid(&moves, &held("BTC", "0.5"))["BTC"], 10_000);
    }

    #[test]
    fn fees_are_a_part_of_the_cost() {
        let mut buy = got(1, "BTC", "1", Some("100"));
        buy.fee = Some(("BTC".into(), amount("0.01")));
        assert_eq!(paid(&[buy], &held("BTC", "0.99"))["BTC"], 10_000);

        let mut buy = got(2, "BTC", "1", Some("100"));
        buy.fee = Some(("BNB".into(), amount("1")));
        let moves = [got(1, "BNB", "10", Some("50")), buy];
        assert_eq!(paid(&moves, &held("BTC", "1"))["BTC"], 10_500);
        assert_eq!(paid(&moves, &held("BNB", "9"))["BNB"], 4_500);
    }

    #[test]
    fn rewards_are_free_and_unexplained_coins_have_no_cost() {
        let moves = [
            got(1, "SOL", "10", Some("500")),
            got(2, "SOL", "2", Some("0")),
        ];
        assert_eq!(paid(&moves, &held("SOL", "12"))["SOL"], 50_000);
        // A little interest is not in the list. More than that is a gap.
        assert_eq!(paid(&moves, &held("SOL", "12.5"))["SOL"], 50_000);
        assert!(paid(&moves, &held("SOL", "13")).is_empty());
        assert!(paid(&moves, &held("ETH", "1")).is_empty());
        let moves = [got(1, "SOL", "10", Some("500")), got(2, "SOL", "2", None)];
        assert!(paid(&moves, &held("SOL", "12")).is_empty());
    }
}
