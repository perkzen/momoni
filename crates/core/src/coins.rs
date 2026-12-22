//! Crypto in exact decimals. Millionths of a coin are too coarse: a satoshi is
//! a hundredth of one, and some coins cost less than a millionth of a euro.
use std::fmt;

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

/// The value of the coins that have a price, and how many have none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total {
    pub value: i128,
    pub unpriced: usize,
}

pub fn total(coins: &[Coin]) -> Total {
    let values = coins.iter().map(Coin::value);
    Total {
        value: values.clone().flatten().sum(),
        unpriced: values.filter(Option::is_none).count(),
    }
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
        assert_eq!((sum.value, sum.unpriced), (2050, 1));
    }
}
