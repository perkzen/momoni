//! Store only opaque session material in the local user's macOS Keychain.
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = "com.domen.momoni.bank-session.v1";
const LOCK_SERVICE: &str = "com.domen.momoni.lock.v1";
const LOCK_ACCOUNT: &str = "app";
const PRICES_SERVICE: &str = "com.domen.momoni.prices.v1";
const PRICES_ACCOUNT: &str = "eodhd";
const BINANCE_SERVICE: &str = "com.domen.momoni.binance.v1";
const BINANCE_ACCOUNT: &str = "binance";
const ITEM_NOT_FOUND: i32 = -25300;

pub fn save(bank: &str, data: &[u8]) -> Result<(), &'static str> {
    set_generic_password(SERVICE, bank, data)
        .map_err(|_| "Could not save this session to Keychain.")
}

pub fn load(bank: &str) -> Result<Vec<u8>, &'static str> {
    get_generic_password(SERVICE, bank).map_err(|e| {
        if e.code() == ITEM_NOT_FOUND {
            "Session missing. Disconnect and reconnect."
        } else {
            "Allow Keychain access and reopen Momoni."
        }
    })
}

pub fn remove(bank: &str) -> Result<(), &'static str> {
    match delete_generic_password(SERVICE, bank) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(_) => Err("Could not remove the session from Keychain."),
    }
}

/// Delete what earlier versions saved for the Gmail import and the bank
/// connection of Trade Republic. Nothing uses either now.
pub fn remove_retired() {
    let _ = delete_generic_password("com.domen.momoni.mail.v1", "gmail");
    let _ = remove("trade-republic");
}

/// The app lock. A missing item means that no lock is set. Any other error
/// must stay an error, so that a refused read never opens the app.
pub fn load_lock() -> Result<Option<Vec<u8>>, &'static str> {
    match get_generic_password(LOCK_SERVICE, LOCK_ACCOUNT) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(None),
        Err(_) => Err("Could not read the app lock from Keychain."),
    }
}

pub fn save_lock(data: &[u8]) -> Result<(), &'static str> {
    set_generic_password(LOCK_SERVICE, LOCK_ACCOUNT, data)
        .map_err(|_| "Could not save the app lock to Keychain.")
}

pub fn remove_lock() -> Result<(), &'static str> {
    match delete_generic_password(LOCK_SERVICE, LOCK_ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(_) => Err("Could not remove the app lock from Keychain."),
    }
}

/// The owner's API key for the price service.
pub fn load_price_key() -> Result<String, &'static str> {
    get_generic_password(PRICES_SERVICE, PRICES_ACCOUNT)
        .ok()
        .and_then(|data| String::from_utf8(data).ok())
        .ok_or("Could not read the price key from Keychain. Paste it again.")
}

pub fn save_price_key(key: &str) -> Result<(), &'static str> {
    set_generic_password(PRICES_SERVICE, PRICES_ACCOUNT, key.as_bytes())
        .map_err(|_| "Could not save the price key to Keychain.")
}

pub fn remove_price_key() -> Result<(), &'static str> {
    match delete_generic_password(PRICES_SERVICE, PRICES_ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(_) => Err("Could not remove the price key from Keychain."),
    }
}

/// The read-only key for Binance and its secret, in one item.
pub fn load_binance() -> Result<Vec<u8>, &'static str> {
    get_generic_password(BINANCE_SERVICE, BINANCE_ACCOUNT).map_err(
        |_| "Could not read the Binance key from Keychain. Allow access or change the key.",
    )
}

pub fn save_binance(data: &[u8]) -> Result<(), &'static str> {
    set_generic_password(BINANCE_SERVICE, BINANCE_ACCOUNT, data)
        .map_err(|_| "Could not save the Binance key to Keychain.")
}

pub fn remove_binance() -> Result<(), &'static str> {
    match delete_generic_password(BINANCE_SERVICE, BINANCE_ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(_) => Err("Could not remove the Binance key from Keychain."),
    }
}

#[test]
#[ignore = "uses a temporary item in the macOS login keychain"]
fn keychain_round_trip() {
    let name = format!("fixture-{}", std::process::id());
    save(&name, b"test only").unwrap();
    let result = load(&name);
    remove(&name).unwrap();
    assert_eq!(result.unwrap(), b"test only");
    assert!(load(&name).is_err());
    remove(&name).unwrap();
}
