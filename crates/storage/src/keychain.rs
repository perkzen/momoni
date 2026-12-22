//! Store only opaque session material in the local user's macOS Keychain.
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = "com.domen.momoni.bank-session.v1";
const LOCK_SERVICE: &str = "com.domen.momoni.lock.v1";
const LOCK_ACCOUNT: &str = "app";
const MAIL_SERVICE: &str = "com.domen.momoni.mail.v1";
const MAIL_ACCOUNT: &str = "gmail";
const PRICES_SERVICE: &str = "com.domen.momoni.prices.v1";
const PRICES_ACCOUNT: &str = "eodhd";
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

/// The Gmail app password and the password that opens statements.
pub fn load_mail() -> Result<Vec<u8>, &'static str> {
    get_generic_password(MAIL_SERVICE, MAIL_ACCOUNT).map_err(|e| {
        if e.code() == ITEM_NOT_FOUND {
            "Gmail sign-in missing. Disconnect and reconnect."
        } else {
            "Allow Keychain access and reopen Momoni."
        }
    })
}

pub fn save_mail(data: &[u8]) -> Result<(), &'static str> {
    set_generic_password(MAIL_SERVICE, MAIL_ACCOUNT, data)
        .map_err(|_| "Could not save the Gmail sign-in to Keychain.")
}

pub fn remove_mail() -> Result<(), &'static str> {
    match delete_generic_password(MAIL_SERVICE, MAIL_ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(_) => Err("Could not remove the Gmail sign-in from Keychain."),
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
