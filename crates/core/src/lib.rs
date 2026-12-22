pub fn euro(cents: i64) -> String {
    let n = cents.unsigned_abs();
    let mut digits = (n / 100).to_string();
    for i in (1..digits.len()).rev().skip(2).step_by(3) {
        digits.insert(i, ',');
    }
    format!(
        "{}€{}.{:02}",
        if cents < 0 { "−" } else { "" },
        digits,
        n % 100
    )
}

#[test]
fn formats_cents() {
    assert_eq!(euro(-1840), "−€18.40");
    assert_eq!(euro(123456789), "€1,234,567.89");
}

// Bank APIs return decimal strings. Never round a balance through a float.
pub fn parse_eur(value: &str) -> Option<i64> {
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty()
        || fraction.len() > 2
        || value.ends_with('.')
        || !unsigned
            .split('.')
            .all(|part| part.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let cents = format!("{whole}{fraction:0<2}").parse::<i64>().ok()?;
    Some(if value.starts_with('-') {
        -cents
    } else {
        cents
    })
}

#[test]
fn exact_bank_amounts() {
    assert_eq!(parse_eur("123.45"), Some(12345));
    assert_eq!(parse_eur("-0.4"), Some(-40));
    assert_eq!(parse_eur("10"), Some(1000));
    for raw in [
        "",
        "1.999",
        "1,23",
        "NaN",
        "1e2",
        "0.",
        "1.2.3",
        "9999999999999999999999",
    ] {
        assert_eq!(parse_eur(raw), None);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Balance {
    pub cents: i64,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    pub mcc: Option<u16>,
    pub counterparty: Option<String>,
    /// Integration id of the other bank, when its account number proves it.
    pub counterparty_bank: Option<String>,
    pub id: String,
    pub timestamp: i64,
    pub title: String,
    pub kind: String,
    pub cents: i64,
    pub settled: bool,
}

impl Activity {
    pub fn spending(&self) -> i128 {
        match (self.kind.as_str(), self.settled) {
            ("Purchase" | "Refund", true) => -i128::from(self.cents),
            _ => 0,
        }
    }
}

pub mod insights;
pub mod investments;
pub mod merchant;
