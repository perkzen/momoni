mod enable_banking;
pub mod eodhd;
pub mod trade_republic;
use momoni_core::Balance;
use std::path::Path;

pub const CONSENT_EXPIRED: &str = "Consent expired. Disconnect and reconnect.";
pub const CONSENT_ENDED: &str = "Bank access ended. Disconnect and reconnect.";

/// The bank allows only a few requests per day that its customer did not ask for.
pub const LIMITED: &str = "Request limit reached. Try later.";
pub const OFFLINE: &str = "Enable Banking could not be reached.";
/// A direct sign-in that ended. The saved data stays.
pub const SIGNED_OUT: &str = "Sign in again to update.";

pub type Result<T> = std::result::Result<T, &'static str>;

pub trait Authorization: Send {
    fn code(&self, callback: &str) -> Result<String>;
    fn exchange(self: Box<Self>, code: String) -> Result<Vec<Choice>>;
}

pub struct Choice {
    pub label: String,
    pub account: Box<dyn CashAccount>,
}

pub trait CashAccount: Send {
    /// `present` means that the owner asked for this just now.
    fn read(&mut self, present: bool) -> Result<Balance>;
    fn identity_hash(&self) -> Option<&str> {
        None
    }
    fn transaction_access(&self) -> bool {
        false
    }
    fn activity_error(&self) -> Option<&'static str> {
        None
    }
    fn activity(&self) -> Option<&[momoni_core::Activity]> {
        None
    }
    fn credentials(&self) -> Result<Vec<u8>> {
        Err("This provider cannot save sessions.")
    }
    fn expired(&self) -> bool {
        false
    }
    /// The session changes with every use, so it must be saved after each one.
    fn renews_itself(&self) -> bool {
        false
    }
}

/// Browser-based, read-only providers that sign requests with a local key.
pub struct Provider {
    pub name: &'static str,
    pub setup_url: &'static str,
    pub restore: fn(&[u8]) -> Result<Box<dyn CashAccount>>,
    pub start: fn(&Path, &Integration) -> Result<(Box<dyn Authorization>, String)>,
}

const ENABLE_BANKING: Provider = Provider {
    name: "Enable Banking",
    setup_url: "https://enablebanking.com/cp/applications",
    start: enable_banking::start,
    restore: enable_banking::restore,
};

const TRADE_REPUBLIC: Provider = Provider {
    restore: trade_republic::restore,
    ..ENABLE_BANKING
};

pub struct Integration {
    pub provider: &'static Provider,
    pub id: &'static str,
    pub name: &'static str,
    pub country: &'static str,
    pub icon: &'static [u8],
}

pub const BANKS: &[Integration] = &[
    Integration {
        provider: &ENABLE_BANKING,
        id: "revolut",
        name: "Revolut",
        country: "SI",
        icon: include_bytes!("../../../assets/revolut.svg"),
    },
    Integration {
        provider: &ENABLE_BANKING,
        id: "otp",
        name: "OTP banka",
        country: "SI",
        icon: include_bytes!("../../../assets/otp.svg"),
    },
    Integration {
        provider: &TRADE_REPUBLIC,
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
