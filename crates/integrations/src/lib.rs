pub mod enable_banking;

pub struct Integration {
    pub id: &'static str,
    pub name: &'static str,
    pub country: &'static str,
    pub icon: &'static [u8],
}

pub const BANKS: &[Integration] = &[
    Integration {
        id: "revolut",
        name: "Revolut",
        country: "SI",
        icon: include_bytes!("../../../assets/revolut.svg"),
    },
    Integration {
        id: "otp",
        name: "OTP banka",
        country: "SI",
        icon: include_bytes!("../../../assets/otp.svg"),
    },
    Integration {
        id: "trade-republic",
        name: "Trade Republic",
        country: "SI",
        icon: include_bytes!("../../../assets/trade-republic.svg"),
    },
];

#[test]
fn unique_bank_ids() {
    for (i, bank) in BANKS.iter().enumerate() {
        assert!(!bank.id.is_empty() && !BANKS[..i].iter().any(|other| other.id == bank.id));
    }
}
