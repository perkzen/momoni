pub mod binance;
mod enable_banking;
pub use enable_banking::check_key;
pub mod lang_schwarz;
pub mod trade_republic;
use momoni_core::Balance;
use std::path::{Path, PathBuf};

pub const CONSENT_EXPIRED: &str = "Consent expired. Disconnect and reconnect.";
pub const CONSENT_ENDED: &str = "Bank access ended. Disconnect and reconnect.";

/// The bank allows only a few requests per day that its customer did not ask for.
pub const LIMITED: &str = "Request limit reached. Try later.";
pub const OFFLINE: &str = "Enable Banking could not be reached.";

pub type Result<T> = std::result::Result<T, &'static str>;

pub trait Authorization: Send {
    /// What to keep so that the sign-in survives the app being closed.
    fn saved(&self) -> Option<Vec<u8>> {
        None
    }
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
}

/// Returns the pending authorization and the page where the bank asks for it.
pub type Start = fn(&Path, &Integration) -> Result<(Box<dyn Authorization>, String)>;

/// A saved account for another device: where its key file is here, and the
/// account without that place.
pub type Pack = fn(&[u8]) -> Result<(PathBuf, Vec<u8>)>;

/// Browser-based, read-only providers that sign requests with a local key.
pub struct Provider {
    pub name: &'static str,
    pub setup_url: &'static str,
    pub restore: fn(&[u8]) -> Result<Box<dyn CashAccount>>,
    pub resume: fn(&[u8]) -> Result<Box<dyn Authorization>>,
    pub start: Start,
    pub pack: Pack,
}

const ENABLE_BANKING: Provider = Provider {
    name: "Enable Banking",
    setup_url: "https://enablebanking.com/cp/applications",
    start: enable_banking::start,
    restore: enable_banking::restore,
    resume: enable_banking::resume,
    pack: enable_banking::pack,
};

pub struct Integration {
    /// None when the bank has no connection and the owner imports its export.
    pub provider: Option<&'static Provider>,
    pub id: &'static str,
    pub name: &'static str,
    pub country: &'static str,
    pub icon: &'static [u8],
}

pub const BANKS: &[Integration] = &[
    Integration {
        provider: Some(&ENABLE_BANKING),
        id: "revolut",
        name: "Revolut",
        country: "SI",
        icon: include_bytes!("../assets/revolut.svg"),
    },
    Integration {
        provider: Some(&ENABLE_BANKING),
        id: "otp",
        name: "OTP banka",
        country: "SI",
        icon: include_bytes!("../assets/otp.svg"),
    },
    Integration {
        provider: None,
        id: "trade-republic",
        name: "Trade Republic",
        country: "SI",
        icon: include_bytes!("../assets/trade-republic.svg"),
    },
];

#[test]
fn unique_bank_ids() {
    for (i, bank) in BANKS.iter().enumerate() {
        assert!(!bank.id.is_empty() && !BANKS[..i].iter().any(|other| other.id == bank.id));
    }
}
