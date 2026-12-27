//! Copies everything Momoni has on the Mac to the owner's iPhone: the saved
//! data, the bank sessions with the key that signs for them, and the Binance
//! key. `link` carries it from one to the other.
mod link;
use crate::{ASSISTANTS, BANKS, Finance, Result, session};
pub use link::{OPEN, Offer, Progress, fetch};
use momoni_storage::{
    Incoming, ReadError, Store,
    keychain::{self, Item},
};
use serde_json::{Map, Value, json};
use std::path::Path;

const VERSION: u32 = 1;
const FROM_MAC: &str = "from-mac";
const DAMAGED: &str = "The copy from your Mac is damaged. Try again.";

const NEWER: &str =
    "The Momoni on your Mac is another version. Update both to the same one, then try again.";
const MOVED: &str =
    "Your Enable Banking key file is not where it was. Put it back, then try again.";

/// Where keys and sessions are kept. Tests never use the real Keychain.
pub trait Vault: Send + Sync {
    fn read(&self, item: &Item) -> Result<Option<Vec<u8>>>;
    fn write(&self, item: &Item, data: Option<&[u8]>) -> Result<()>;
    /// Removes every key of Enable Banking, also one that nothing names any more.
    fn forget_keys(&self) -> Result<()>;
}

pub struct Keychain;
impl Vault for Keychain {
    fn read(&self, item: &Item) -> Result<Option<Vec<u8>>> {
        keychain::read(item)
    }
    fn write(&self, item: &Item, data: Option<&[u8]>) -> Result<()> {
        keychain::write(item, data)
    }
    fn forget_keys(&self) -> Result<()> {
        keychain::remove_keys()
    }
}

/// Everything in one piece: the length of the list of secrets, the list, and
/// then the database.
pub struct Copy(Vec<u8>);

/// Reads the secrets that belong to the saved data. Run it on a worker thread.
pub struct CopyJob {
    data: Vec<u8>,
    /// The banks that are connected.
    banks: Vec<usize>,
    binance: bool,
}

impl Finance {
    /// The accounts were copied from the Mac, so both use the same approval.
    pub fn from_mac(&self) -> bool {
        self.store.setting(FROM_MAC).unwrap_or(false)
    }

    pub fn copy_job(&mut self) -> Result<CopyJob> {
        let linked = self.links.iter().any(|link| link.linked());
        if !linked && !self.binance.connected && !self.investments.tracking {
            return Err("There is nothing to copy yet. Connect a bank first.");
        }
        let linked = self.links.iter().enumerate();
        Ok(CopyJob {
            data: self
                .store
                .copy()
                .map_err(|_| "Could not read the saved data.")?,
            banks: linked
                .filter(|(i, link)| link.linked() && self.banks[*i].provider.is_some())
                .map(|(i, _)| i)
                .collect(),
            binance: self.binance.connected,
        })
    }
}

impl CopyJob {
    pub fn run(self, vault: &dyn Vault) -> Result<Copy> {
        let mut sessions = Map::new();
        let mut keys = Map::new();
        for index in self.banks {
            let bank = &BANKS[index];
            // Without its session, the bank only has to be approved again.
            let Some(saved) = vault.read(&Item::Session(bank.id))? else {
                continue;
            };
            let (places, saved) = session::pack(bank, &saved)?;
            for place in places {
                let id = place.file_stem().and_then(|name| name.to_str());
                let id = id.ok_or(DAMAGED)?.to_lowercase();
                if !keys.contains_key(&id) {
                    let key = std::fs::read_to_string(&place).map_err(|_| MOVED)?;
                    keys.insert(id, key.into());
                }
            }
            sessions.insert(bank.id.into(), text(saved)?);
        }
        let binance = match self.binance {
            true => vault.read(&Item::Binance)?.map(text).transpose()?,
            false => None,
        };
        let list = json!({
            "version": VERSION,
            "sessions": sessions,
            "keys": keys,
            "binance": binance,
        })
        .to_string();
        let mut copy = (list.len() as u32).to_be_bytes().to_vec();
        copy.extend(list.as_bytes());
        copy.extend(self.data);
        Ok(Copy(copy))
    }
}

fn text(data: Vec<u8>) -> Result<Value> {
    Ok(String::from_utf8(data).map_err(|_| DAMAGED)?.into())
}

/// A copy that was checked, and waits beside the data that it will replace.
pub struct Ready {
    data: Incoming,
    /// What goes in the Keychain. An item without data is removed.
    items: Vec<(Item, Option<Vec<u8>>)>,
}

impl Copy {
    /// Checks everything. What is saved in `dir` stays as it is.
    pub fn check(&self, dir: &Path) -> Result<Ready> {
        let (length, rest) = self.0.split_first_chunk::<4>().ok_or(DAMAGED)?;
        let length = u32::from_be_bytes(*length) as usize;
        let (list, data) = rest.split_at_checked(length).ok_or(DAMAGED)?;
        let list: Value = serde_json::from_slice(list).map_err(|_| DAMAGED)?;
        if list["version"] != VERSION {
            return Err(NEWER);
        }
        let mut items = vec![];
        for (id, key) in list["keys"].as_object().ok_or(DAMAGED)? {
            let key = key.as_str().ok_or(DAMAGED)?.as_bytes();
            if momoni_integrations::check_key(&format!("{id}.pem"), key)? != *id {
                return Err(DAMAGED);
            }
            if items.is_empty() {
                items.push((Item::CurrentKey, Some(id.clone().into())));
            }
            items.push((Item::Key(id.clone()), Some(key.into())));
        }
        let data = Incoming::new(dir, data).map_err(|error| match error {
            ReadError::OtherVersion => NEWER,
            _ => DAMAGED,
        })?;
        let store = data.store().map_err(|_| DAMAGED)?;
        for bank in BANKS.iter().filter(|bank| bank.provider.is_some()) {
            let saved = list["sessions"][bank.id].as_str().map(Vec::from);
            if let Some(saved) = &saved {
                let shown = store.selections(bank.id).map_err(|_| DAMAGED)?;
                let labels: Vec<_> = shown.into_iter().map(|(label, _)| label).collect();
                session::check(bank, saved, &labels)?;
            }
            items.push((Item::Session(bank.id), saved));
        }
        let coins = list["binance"].as_str().map(Vec::from);
        if let Some(coins) = &coins {
            momoni_integrations::binance::Key::import(coins.clone()).ok_or(DAMAGED)?;
        }
        items.push((Item::Binance, coins));
        // Only the Mac has agents.
        for (name, on) in [(ASSISTANTS, false), (FROM_MAC, true)] {
            store.set_setting(name, on).map_err(|_| DAMAGED)?;
        }
        drop(store);
        Ok(Ready { data, items })
    }
}

impl Ready {
    /// Replaces what this device had. When something fails, it still has that.
    /// The database must not be open.
    pub fn install(mut self, vault: &dyn Vault) -> Result<()> {
        // A key from before that no bank needs any more. Without a new key it stays.
        if let Some(old) = vault.read(&Item::CurrentKey)? {
            let old = Item::Key(String::from_utf8(old).unwrap_or_default());
            let named = |wanted: &Item| self.items.iter().any(|(item, _)| item == wanted);
            if named(&Item::CurrentKey) && !named(&old) {
                self.items.push((old, None));
            }
        }
        let before = self
            .items
            .iter()
            .map(|(item, _)| Ok((item, vault.read(item)?)))
            .collect::<Result<Vec<_>>>()?;
        let written = self
            .items
            .iter()
            .try_for_each(|(item, data)| vault.write(item, data.as_deref()));
        let done = written.and_then(|()| {
            self.data
                .install()
                .map_err(|_| "Could not change what is saved on this iPhone.")
        });
        if done.is_err() {
            for (item, data) in before {
                let _ = vault.write(item, data.as_deref());
            }
        }
        done
    }
}

/// Removes everything that a copy brings, and leaves an empty database. When
/// something fails, this device still has what it had. The database must not be
/// open.
pub fn erase(dir: &Path, vault: &dyn Vault) -> Result<()> {
    const FAILED: &str = "Could not remove the saved data.";
    let empty = Store::session().and_then(|mut store| store.copy());
    let banks = BANKS.iter().filter(|bank| bank.provider.is_some());
    let items = banks.map(|bank| Item::Session(bank.id));
    let ready = Ready {
        data: Incoming::new(dir, &empty.map_err(|_| FAILED)?).map_err(|_| FAILED)?,
        items: items
            .chain([Item::Binance, Item::CurrentKey])
            .map(|item| (item, None))
            .collect(),
    };
    ready.install(vault)?;
    vault.forget_keys()
}

#[cfg(test)]
mod tests;
