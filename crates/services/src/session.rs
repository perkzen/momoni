//! Save the selected accounts together, in the same slot order as SQLite.
use super::{Choice, Integration, Result};
use momoni_storage::keychain;

pub(super) fn save(bank: &str, handles: &[Choice]) -> Result<()> {
    let accounts = handles
        .iter()
        .map(|choice| Ok((choice.label.as_str(), choice.account.credentials()?)))
        .collect::<Result<Vec<_>>>()?;
    let data = serde_json::to_vec(&accounts).map_err(|_| "Cannot encode selected accounts.")?;
    keychain::save(bank, &data)
}

pub(super) fn restore(bank: &Integration, labels: &[String]) -> Result<Vec<Choice>> {
    let provider = bank.provider.ok_or(super::NO_CONNECTION)?;
    let data = keychain::load(bank.id)?;
    let invalid = "Saved accounts do not match. Disconnect and reconnect.";
    let accounts: Vec<(String, Vec<u8>)> = serde_json::from_slice(&data).map_err(|_| invalid)?;
    if accounts.is_empty() || !accounts.iter().map(|a| &a.0).eq(labels) {
        return Err(invalid);
    }
    accounts
        .into_iter()
        .map(|(label, data)| {
            let account = (provider.restore)(&data)?;
            if account.expired() {
                return Err(momoni_integrations::CONSENT_EXPIRED);
            }
            Ok(Choice { label, account })
        })
        .collect()
}
