use super::*;
use crate::Appearance;
use momoni_storage::Store;
use std::{collections::HashMap, path::PathBuf, process::Command, sync::Mutex};

#[derive(Default)]
struct Memory {
    items: Mutex<HashMap<Item, Vec<u8>>>,
    /// Refuses to save this one.
    broken: Option<Item>,
}

impl Memory {
    fn with(items: impl IntoIterator<Item = (Item, Vec<u8>)>) -> Self {
        Self {
            items: Mutex::new(items.into_iter().collect()),
            broken: None,
        }
    }
    fn all(&self) -> HashMap<Item, Vec<u8>> {
        self.items.lock().unwrap().clone()
    }
}

impl Vault for Memory {
    fn read(&self, item: &Item) -> Result<Option<Vec<u8>>> {
        Ok(self.items.lock().unwrap().get(item).cloned())
    }
    fn write(&self, item: &Item, data: Option<&[u8]>) -> Result<()> {
        if self.broken.as_ref() == Some(item) && data.is_some() {
            return Err("Refused.");
        }
        let mut items = self.items.lock().unwrap();
        match data {
            Some(data) => items.insert(item.clone(), data.into()),
            None => items.remove(item),
        };
        Ok(())
    }
    fn forget_keys(&self) -> Result<()> {
        let mut items = self.items.lock().unwrap();
        items.retain(|item, _| !matches!(item, Item::Key(_) | Item::CurrentKey));
        Ok(())
    }
}

const REVOLUT: &str = "Current · EUR · •••• 1111";
const OTP: [&str; 2] = ["Current · EUR · •••• 2222", "Savings · EUR · •••• 3333"];
const FIRST: &str = "00000000-0000-4000-8000-000000000001";
const SECOND: &str = "00000000-0000-4000-8000-000000000002";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("momoni-copy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A key that opens nothing, in a file as Enable Banking names it.
fn key(dir: &Path, id: &str) -> PathBuf {
    let made = Command::new("/usr/bin/openssl")
        .args(["genrsa", "1024"])
        .output()
        .unwrap();
    let file = dir.join(format!("{id}.pem"));
    std::fs::write(&file, made.stdout).unwrap();
    file
}

fn bank(id: &str) -> &'static crate::Integration {
    BANKS.iter().find(|bank| bank.id == id).unwrap()
}

/// Accounts of a bank, saved by the code that saves them after an approval.
fn session(key: &Path, labels: &[&str], until: i64) -> Vec<u8> {
    let accounts: Vec<_> = labels
        .iter()
        .map(|label| {
            let account = json!({
                "path": key,
                "session_id": "00000000-0000-4000-8000-0000000000aa",
                "valid_until": until,
                "uid": "00000000-0000-4000-8000-0000000000bb",
                "identity": "hash",
                "transactions": true,
            });
            let restore = bank("otp").provider.unwrap().restore;
            crate::Choice {
                label: (*label).into(),
                account: restore(account.to_string().as_bytes()).unwrap(),
            }
        })
        .collect();
    session::written(&accounts).unwrap()
}

/// A Mac with two banks and Binance.
fn mac(dir: &Path) -> (Finance, Memory) {
    let mut store = Store::open(dir).unwrap();
    store.select("revolut", &[REVOLUT.into()]).unwrap();
    store.select("otp", &OTP.map(Into::into)).unwrap();
    let balance = momoni_core::Balance {
        cents: 123_456,
        kind: "Booked".into(),
    };
    store.record("revolut", 0, &balance).unwrap();
    store.set_setting(ASSISTANTS, true).unwrap();
    store.set_setting("dark", true).unwrap();
    drop(store);
    let mut finance = Finance::open(dir).unwrap();
    finance.persistent = false; // No Keychain in tests.
    finance.binance.connected = true;
    let coins = format!("{}:{}", "k".repeat(64), "s".repeat(64));
    let vault = Memory::with([
        (
            Item::Session("revolut"),
            session(&key(dir, FIRST), &[REVOLUT], i64::MAX),
        ),
        (
            Item::Session("otp"),
            session(&key(dir, SECOND), &OTP, i64::MAX),
        ),
        (Item::Binance, coins.into_bytes()),
    ]);
    (finance, vault)
}

/// An iPhone that already had a bank and a key of its own.
fn phone(dir: &Path) -> Memory {
    let mut store = Store::open(dir).unwrap();
    store.select("otp", &["Old account".into()]).unwrap();
    Memory::with([
        (Item::Session("otp"), b"old session".to_vec()),
        (Item::CurrentKey, b"old".to_vec()),
        (Item::Key("old".into()), b"old key".to_vec()),
    ])
}

#[test]
fn the_iphone_gets_everything_the_mac_has() {
    let (at_mac, at_phone) = (folder("mac"), folder("phone"));
    let (mut finance, vault) = mac(&at_mac);
    let copy = finance.copy_job().unwrap().run(&vault).unwrap();
    // The folders of the Mac are nobody's business.
    let home = at_mac.to_str().unwrap().as_bytes();
    assert!(!copy.0.windows(home.len()).any(|part| part == home));

    let saved = phone(&at_phone);
    copy.check(&at_phone).unwrap().install(&saved).unwrap();

    let items = saved.all();
    let pem = |id: &str| std::fs::read(at_mac.join(format!("{id}.pem"))).unwrap();
    assert_eq!(items[&Item::Key(FIRST.into())], pem(FIRST));
    assert_eq!(items[&Item::Key(SECOND.into())], pem(SECOND));
    assert_eq!(items[&Item::CurrentKey], FIRST.as_bytes());
    assert_eq!(items[&Item::Binance], vault.all()[&Item::Binance]);
    assert!(!items.contains_key(&Item::Key("old".into())));
    let name = PathBuf::from(format!("{SECOND}.pem"));
    let read = |data: &[u8]| -> Vec<(String, Value)> {
        let accounts: Vec<(String, Vec<u8>)> = serde_json::from_slice(data).unwrap();
        let read = |data: Vec<u8>| serde_json::from_slice(&data).unwrap();
        accounts
            .into_iter()
            .map(|(l, data)| (l, read(data)))
            .collect()
    };
    let packed = session(&name, &OTP, i64::MAX);
    assert_eq!(read(&items[&Item::Session("otp")]), read(&packed));
    // The iPhone opens them as it does on every refresh.
    let labels = OTP.map(String::from);
    let opened = session::choices(bank("otp"), &items[&Item::Session("otp")], &labels).unwrap();
    assert!(opened.iter().all(|choice| !choice.account.expired()));
    assert_eq!(session::written(&opened).unwrap(), packed);

    let finance = Finance::open(&at_phone).unwrap();
    assert_eq!(finance.appearance(), Appearance::Dark);
    assert!(!finance.assistants(), "an iPhone has no agents");
    assert!(finance.from_mac() && !Finance::open(&at_mac).unwrap().from_mac());
    let accounts = |bank: &str| {
        let index = BANKS.iter().position(|b| b.id == bank).unwrap();
        &finance.connections()[index].accounts
    };
    let labels: Vec<_> = accounts("otp").iter().map(|a| &a.label).collect();
    assert_eq!(labels, OTP);
    assert_eq!(
        accounts("revolut")[0].balance.as_ref().unwrap().cents,
        123_456
    );
    // The Mac keeps what it had.
    assert!(Finance::open(&at_mac).unwrap().assistants());
    for dir in [at_mac, at_phone] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_failed_copy_leaves_the_iphone_as_it_was() {
    let (at_mac, at_phone) = (folder("mac-2"), folder("phone-2"));
    let (mut finance, vault) = mac(&at_mac);
    let copy = finance.copy_job().unwrap().run(&vault).unwrap();
    let mut saved = phone(&at_phone);
    let before = saved.all();
    for item in [
        Item::CurrentKey,
        Item::Key(SECOND.into()),
        Item::Session("otp"),
        Item::Binance,
    ] {
        saved.broken = Some(item);
        let ready = copy.check(&at_phone).unwrap();
        assert_eq!(ready.install(&saved), Err("Refused."));
        assert_eq!(saved.all(), before);
        let store = Store::open(&at_phone).unwrap();
        assert_eq!(store.selections("otp").unwrap()[0].0, "Old account");
        assert!(!at_phone.join("incoming").exists());
    }
    for dir in [at_mac, at_phone] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_copy_that_does_not_fit_together_is_refused() {
    let (at_mac, at_phone) = (folder("mac-3"), folder("phone-3"));
    let (mut finance, vault) = mac(&at_mac);
    let mut copied = |vault: &Memory| finance.copy_job().unwrap().run(vault).unwrap();
    let good = copied(&vault);
    let refused = |copy: &Copy| copy.check(&at_phone).err();
    assert_eq!(refused(&good), None);

    let swapped = Memory::with(vault.all());
    let one = session(&at_mac.join(format!("{FIRST}.pem")), &OTP[..1], 0);
    swapped.write(&Item::Session("otp"), Some(&one)).unwrap();
    assert!(
        refused(&copied(&swapped)).is_some(),
        "an account is missing"
    );
    let coins = Memory::with(vault.all());
    coins.write(&Item::Binance, Some(b"short:key")).unwrap();
    assert_eq!(refused(&copied(&coins)), Some(DAMAGED));

    for cut in [0, 3, 4, 100, good.0.len() / 2] {
        assert!(refused(&Copy(good.0[..cut].to_vec())).is_some(), "{cut}");
    }
    let text = String::from_utf8_lossy(&good.0).into_owned();
    let at = text.find("\"version\":1").unwrap();
    let mut newer = Copy(good.0.clone());
    newer.0[at + 10] = b'2';
    assert_eq!(refused(&newer), Some(NEWER));
    assert!(!at_phone.join("incoming").exists());
    for dir in [at_mac, at_phone] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn what_is_missing_on_the_mac() {
    let (at_mac, at_phone) = (folder("mac-4"), folder("phone-4"));
    let (mut finance, vault) = mac(&at_mac);
    // A bank that lost its session is copied, and has to be approved again.
    vault.write(&Item::Session("otp"), None).unwrap();
    let copy = finance.copy_job().unwrap().run(&vault).unwrap();
    let saved = phone(&at_phone);
    copy.check(&at_phone).unwrap().install(&saved).unwrap();
    assert!(!saved.all().contains_key(&Item::Session("otp")));
    assert!(saved.all().contains_key(&Item::Session("revolut")));

    std::fs::remove_file(at_mac.join(format!("{FIRST}.pem"))).unwrap();
    let error = finance.copy_job().unwrap().run(&vault).err();
    assert_eq!(error, Some(MOVED));

    // No bank is connected: the iPhone keeps its own bank key.
    let empty = folder("mac-5");
    let mut finance = Finance::open(&empty).unwrap();
    assert!(
        finance.copy_job().is_err(),
        "it would only empty the iPhone"
    );
    finance.binance.connected = true;
    let copy = finance.copy_job().unwrap().run(&Memory::default()).unwrap();
    let again = folder("phone-5");
    let saved = phone(&again);
    copy.check(&again).unwrap().install(&saved).unwrap();
    let left: Vec<_> = saved.all().into_keys().collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(!left.contains(&Item::Session("otp")));
    for dir in [at_mac, at_phone, empty, again] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn nothing_is_left_after_removing_everything() {
    let dir = folder("erase");
    let mut saved = phone(&dir);
    // One that nothing names any more goes too.
    let old = Item::Key("older".into());
    saved.write(&old, Some(b"older key")).unwrap();
    erase(&dir, &saved).unwrap();
    assert!(saved.all().is_empty());
    let finance = Finance::open(&dir).unwrap();
    assert!(finance.connections().iter().all(|link| !link.linked()));
    assert!(!finance.from_mac() && !dir.join("incoming").exists());
    drop(finance);

    // Without room for the empty database nothing changes.
    let again = folder("erase-2");
    saved = phone(&again);
    let before = saved.all();
    std::fs::write(again.join("incoming"), "in the way").unwrap();
    assert!(erase(&again, &saved).is_err());
    assert_eq!(saved.all(), before);
    let store = Store::open(&again).unwrap();
    assert_eq!(store.selections("otp").unwrap()[0].0, "Old account");
    for dir in [dir, again] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}
