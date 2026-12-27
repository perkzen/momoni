//! Save the selected accounts together, in the same slot order as SQLite.
use super::{Choice, Integration, Result};
use momoni_storage::keychain;
use std::path::PathBuf;

const INVALID: &str = "Saved accounts do not match. Disconnect and reconnect.";

pub(super) fn save(bank: &str, handles: &[Choice]) -> Result<()> {
    keychain::save(bank, &written(handles)?)
}

/// What is saved for these accounts.
pub(super) fn written(handles: &[Choice]) -> Result<Vec<u8>> {
    let accounts = handles
        .iter()
        .map(|choice| Ok((choice.label.as_str(), choice.account.credentials()?)))
        .collect::<Result<Vec<_>>>()?;
    encode(&accounts)
}

fn encode<T: AsRef<str>>(accounts: &[(T, Vec<u8>)]) -> Result<Vec<u8>> {
    let accounts: Vec<_> = accounts
        .iter()
        .map(|(label, data)| (label.as_ref(), data))
        .collect();
    serde_json::to_vec(&accounts).map_err(|_| "Cannot encode selected accounts.")
}

fn decode(data: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    serde_json::from_slice(data).map_err(|_| INVALID)
}

/// The accounts for another device, and where the keys that they need are here.
pub(super) fn pack(bank: &Integration, data: &[u8]) -> Result<(Vec<PathBuf>, Vec<u8>)> {
    let provider = bank.provider.ok_or(super::NO_CONNECTION)?;
    let mut places = vec![];
    let mut accounts = decode(data)?;
    for (_, account) in &mut accounts {
        let (place, packed) = (provider.pack)(account)?;
        places.push(place);
        *account = packed;
    }
    Ok((places, encode(&accounts)?))
}

/// Whether these are the accounts with these labels.
pub(super) fn check(bank: &Integration, data: &[u8], labels: &[String]) -> Result<()> {
    choices(bank, data, labels).map(drop)
}

pub(super) fn choices(bank: &Integration, data: &[u8], labels: &[String]) -> Result<Vec<Choice>> {
    let provider = bank.provider.ok_or(super::NO_CONNECTION)?;
    let accounts = decode(data)?;
    if accounts.is_empty() || !accounts.iter().map(|a| &a.0).eq(labels) {
        return Err(INVALID);
    }
    accounts
        .into_iter()
        .map(|(label, data)| {
            let account = (provider.restore)(&data)?;
            Ok(Choice { label, account })
        })
        .collect()
}

pub(super) fn restore(bank: &Integration, labels: &[String]) -> Result<Vec<Choice>> {
    let choices = choices(bank, &keychain::load(bank.id)?, labels)?;
    if choices.iter().any(|choice| choice.account.expired()) {
        return Err(momoni_integrations::CONSENT_EXPIRED);
    }
    Ok(choices)
}
