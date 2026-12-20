//! Store only opaque session material in the local user's macOS Keychain.
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = "com.domen.momoni.bank-session.v1";
const ITEM_NOT_FOUND: i32 = -25300;

pub fn save(bank: &str, data: &[u8]) -> Result<(), &'static str> {
    set_generic_password(SERVICE, bank, data)
        .map_err(|_| "Could not save this session to Keychain.")
}

pub fn load(bank: &str) -> Result<Vec<u8>, &'static str> {
    get_generic_password(SERVICE, bank).map_err(|e| {
        if e.code() == ITEM_NOT_FOUND {
            "Session missing. Clear locally and reconnect."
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
