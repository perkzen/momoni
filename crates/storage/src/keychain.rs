//! Store only opaque session material in the local user's Keychain.
#[cfg(target_os = "ios")]
use security_framework::{
    access_control::{ProtectionMode, SecAccessControl},
    passwords::{PasswordOptions, set_generic_password_options},
};
use security_framework::{
    item::{ItemClass, ItemSearchOptions},
    passwords::{delete_generic_password, get_generic_password, set_generic_password},
};

const SERVICE: &str = "com.domen.momoni.bank-session.v1";
const LOCK_SERVICE: &str = "com.domen.momoni.lock.v1";
const LOCK_ACCOUNT: &str = "app";
const BINANCE_SERVICE: &str = "com.domen.momoni.binance.v1";
const BINANCE_ACCOUNT: &str = "binance";
const KEY_SERVICE: &str = "com.domen.momoni.bank-key.v1";
const CURRENT_KEY: &str = "current";
const ITEM_NOT_FOUND: i32 = -25300;

/// Creates or updates one item.
#[cfg(target_os = "macos")]
fn set(service: &str, account: &str, data: &[u8]) -> security_framework::base::Result<()> {
    set_generic_password(service, account, data)
}

/// Creates or updates one item. A new one stays on this iPhone: a backup put on
/// another device does not carry it.
#[cfg(target_os = "ios")]
fn set(service: &str, account: &str, data: &[u8]) -> security_framework::base::Result<()> {
    // An item that is already there keeps the protection it was made with.
    if get_generic_password(service, account).is_ok() {
        return set_generic_password(service, account, data);
    }
    let mut options = PasswordOptions::new_generic_password(service, account);
    options.set_access_control(SecAccessControl::create_with_protection(
        Some(ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly),
        0,
    )?);
    set_generic_password_options(data, options)
}

pub fn save(bank: &str, data: &[u8]) -> Result<(), &'static str> {
    set(SERVICE, bank, data).map_err(|_| "Could not save this session to Keychain.")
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

/// Delete what earlier versions saved for the Gmail import, the bank
/// connection of Trade Republic and a price service. Nothing uses them now.
pub fn remove_retired() {
    let _ = delete_generic_password("com.domen.momoni.mail.v1", "gmail");
    let _ = delete_generic_password("com.domen.momoni.prices.v1", "eodhd");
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
    set(LOCK_SERVICE, LOCK_ACCOUNT, data).map_err(|_| "Could not save the app lock to Keychain.")
}

pub fn remove_lock() -> Result<(), &'static str> {
    match delete_generic_password(LOCK_SERVICE, LOCK_ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(_) => Err("Could not remove the app lock from Keychain."),
    }
}

/// One of the items that a copy of the setup puts in the Keychain.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Session(&'static str),
    /// The private key of an Enable Banking application, by its id.
    Key(String),
    /// The id of the key in use.
    CurrentKey,
    Binance,
}

impl Item {
    fn place(&self) -> (&str, &str) {
        match self {
            Self::Session(bank) => (SERVICE, bank),
            Self::Key(id) => (KEY_SERVICE, id),
            Self::CurrentKey => (KEY_SERVICE, CURRENT_KEY),
            Self::Binance => (BINANCE_SERVICE, BINANCE_ACCOUNT),
        }
    }
}

/// A missing item is None. A refused read stays an error.
pub fn read(item: &Item) -> Result<Option<Vec<u8>>, &'static str> {
    let (service, account) = item.place();
    match get_generic_password(service, account) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(None),
        Err(_) => Err("Allow Keychain access and try again."),
    }
}

/// Saves the item, or removes it when there is no data for it.
pub fn write(item: &Item, data: Option<&[u8]>) -> Result<(), &'static str> {
    let (service, account) = item.place();
    match data {
        Some(data) => set(service, account, data).map_err(|_| "Could not save to Keychain."),
        None => match delete_generic_password(service, account) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
            Err(_) => Err("Could not remove an old item from Keychain."),
        },
    }
}

/// The private key of the owner's Enable Banking application, by its id. The Mac
/// reads it from a file. An iPhone has no folder for it, so it keeps it here.
pub fn save_key(id: &str, pem: &[u8]) -> Result<(), &'static str> {
    set(KEY_SERVICE, id, pem)
        .and_then(|()| set(KEY_SERVICE, CURRENT_KEY, id.as_bytes()))
        .map_err(|_| "Could not save the key to Keychain.")
}

pub fn load_key(id: &str) -> Result<Vec<u8>, &'static str> {
    get_generic_password(KEY_SERVICE, id).map_err(|_| "Cannot read the selected key.")
}

/// The id of the key that was added last.
pub fn current_key() -> Option<String> {
    String::from_utf8(get_generic_password(KEY_SERVICE, CURRENT_KEY).ok()?).ok()
}

/// Every key, also one that only some bank still used.
pub fn remove_keys() {
    let _ = ItemSearchOptions::new()
        .class(ItemClass::generic_password())
        .service(KEY_SERVICE)
        .delete();
}

/// The read-only key for Binance and its secret, in one item.
pub fn load_binance() -> Result<Vec<u8>, &'static str> {
    get_generic_password(BINANCE_SERVICE, BINANCE_ACCOUNT).map_err(
        |_| "Could not read the Binance key from Keychain. Allow access or change the key.",
    )
}

pub fn save_binance(data: &[u8]) -> Result<(), &'static str> {
    set(BINANCE_SERVICE, BINANCE_ACCOUNT, data)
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
