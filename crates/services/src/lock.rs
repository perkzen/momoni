//! A PIN lock for the app window. It hides Momoni from other people at this
//! Mac. It does not encrypt the local database.
use momoni_storage::keychain;
use ring::{
    pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde_json::{Value, json};
use std::{num::NonZeroU32, sync::Arc};

/// The length of a new PIN.
pub const DIGITS: usize = 4;
/// PINs saved without their length are this long. They still open the app.
const OLD_DIGITS: usize = 6;
const ITERATIONS: u32 = 600_000;
const ALGORITHM: pbkdf2::Algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
const DAMAGED: &str = "The saved app lock is damaged.";

type Result<T> = std::result::Result<T, &'static str>;

/// Where the lock is saved. Tests never use the real Keychain item.
pub trait Vault: Send + Sync {
    fn load(&self) -> Result<Option<Vec<u8>>>;
    fn save(&self, data: &[u8]) -> Result<()>;
    fn remove(&self) -> Result<()>;
}

struct Keychain;
impl Vault for Keychain {
    fn load(&self) -> Result<Option<Vec<u8>>> {
        keychain::load_lock()
    }
    fn save(&self, data: &[u8]) -> Result<()> {
        keychain::save_lock(data)
    }
    fn remove(&self) -> Result<()> {
        keychain::remove_lock()
    }
}

/// What is saved. The PIN itself never is.
#[derive(Clone, Debug, PartialEq)]
struct Record {
    salt: [u8; 16],
    hash: [u8; 32],
    digits: usize,
    iterations: NonZeroU32,
    touch_id: bool,
    failures: u32,
    retry_at: i64,
}

/// Seconds to wait after a number of wrong PINs in a row.
fn delay(failures: u32) -> i64 {
    match failures {
        0..=4 => 0,
        5 => 30,
        6 => 60,
        7 => 300,
        _ => 900,
    }
}

impl Record {
    fn new(pin: &str, touch_id: bool, iterations: u32) -> Result<Self> {
        let mut salt = [0; 16];
        SystemRandom::new()
            .fill(&mut salt)
            .map_err(|_| "Could not create a secure PIN.")?;
        let iterations = NonZeroU32::new(iterations).ok_or(DAMAGED)?;
        let mut hash = [0; 32];
        pbkdf2::derive(ALGORITHM, iterations, &salt, pin.as_bytes(), &mut hash);
        Ok(Self {
            salt,
            hash,
            digits: pin.len(),
            iterations,
            touch_id,
            failures: 0,
            retry_at: 0,
        })
    }

    fn matches(&self, pin: &str) -> bool {
        pbkdf2::verify(
            ALGORITHM,
            self.iterations,
            &self.salt,
            pin.as_bytes(),
            &self.hash,
        )
        .is_ok()
    }

    /// A clock that moved back must not extend the wait.
    fn wait(&self, now: i64) -> i64 {
        (self.retry_at - now).clamp(0, delay(self.failures))
    }

    fn encode(&self) -> Vec<u8> {
        json!({
            "version": 1,
            "salt": self.salt,
            "hash": self.hash,
            "digits": self.digits,
            "iterations": self.iterations.get(),
            "touch_id": self.touch_id,
            "failures": self.failures,
            "retry_at": self.retry_at,
        })
        .to_string()
        .into_bytes()
    }

    fn decode(data: &[u8]) -> Option<Self> {
        fn bytes<const N: usize>(v: &Value) -> Option<[u8; N]> {
            v.as_array()?
                .iter()
                .map(|n| u8::try_from(n.as_u64()?).ok())
                .collect::<Option<Vec<_>>>()?
                .try_into()
                .ok()
        }
        let v: Value = serde_json::from_slice(data).ok()?;
        if v["version"] != 1 {
            return None;
        }
        Some(Self {
            salt: bytes(&v["salt"])?,
            hash: bytes(&v["hash"])?,
            digits: match &v["digits"] {
                Value::Null => OLD_DIGITS,
                saved => saved.as_u64()?.try_into().ok()?,
            },
            iterations: NonZeroU32::new(v["iterations"].as_u64()?.try_into().ok()?)?,
            touch_id: v["touch_id"].as_bool()?,
            failures: v["failures"].as_u64()?.try_into().ok()?,
            retry_at: v["retry_at"].as_i64()?,
        })
    }
}

enum State {
    /// Nothing is known until the first read finishes, so nothing is shown.
    Unread,
    Off,
    On(Record),
    /// The saved lock cannot be read. Only the Mac's owner can reset it.
    Unreadable(&'static str),
}

pub struct AppLock {
    vault: Arc<dyn Vault>,
    state: State,
    locked: bool,
    busy: bool,
    /// Changes with every lock, so an older check cannot open a newer one.
    epoch: u64,
}

/// An app without a saved lock.
impl Default for AppLock {
    fn default() -> Self {
        Self {
            vault: Arc::new(Keychain),
            state: State::Off,
            locked: false,
            busy: false,
            epoch: 0,
        }
    }
}

enum Task {
    Load,
    Check(Record, String, i64),
    Create(String, bool, u32),
    TouchId(Record),
    Remove,
}

/// Hashing and Keychain access, for a background thread.
pub struct LockJob {
    vault: Arc<dyn Vault>,
    epoch: u64,
    task: Task,
}

pub struct LockResult {
    epoch: u64,
    outcome: Outcome,
}

enum Outcome {
    Loaded(Result<Option<Record>>),
    Checked(Record, bool),
    Saved(Record),
    Removed(Result<()>),
    Failed(&'static str),
}

/// What the interface should do next.
#[derive(Debug, PartialEq)]
pub enum Reply {
    Ready,
    Correct,
    Wrong,
    /// The app was locked again in the meantime.
    Stale,
    Failed(&'static str),
}

impl LockJob {
    pub fn run(self) -> LockResult {
        let vault = self.vault;
        let outcome = match self.task {
            Task::Load => Outcome::Loaded(
                vault
                    .load()
                    .and_then(|data| data.map(|d| Record::decode(&d).ok_or(DAMAGED)).transpose()),
            ),
            Task::Check(mut record, pin, now) => {
                // Count the attempt first. Quitting during a check must not
                // give another free guess.
                record.failures = record.failures.saturating_add(1);
                record.retry_at = now + delay(record.failures);
                match vault.save(&record.encode()) {
                    Err(error) => Outcome::Failed(error),
                    Ok(()) => {
                        let correct = record.matches(&pin);
                        if correct {
                            record.failures = 0;
                            record.retry_at = 0;
                            // An old count only makes a later mistake wait longer.
                            let _ = vault.save(&record.encode());
                        }
                        Outcome::Checked(record, correct)
                    }
                }
            }
            Task::Create(pin, touch_id, iterations) => Record::new(&pin, touch_id, iterations)
                .and_then(|record| vault.save(&record.encode()).map(|()| record))
                .map_or_else(Outcome::Failed, Outcome::Saved),
            Task::TouchId(record) => match vault.save(&record.encode()) {
                Ok(()) => Outcome::Saved(record),
                Err(error) => Outcome::Failed(error),
            },
            Task::Remove => Outcome::Removed(vault.remove()),
        };
        LockResult {
            epoch: self.epoch,
            outcome,
        }
    }
}

impl AppLock {
    /// The saved lock on this Mac. The app stays covered until it is read.
    pub fn saved() -> (Self, LockJob) {
        Self::with_vault(Arc::new(Keychain))
    }

    pub fn with_vault(vault: Arc<dyn Vault>) -> (Self, LockJob) {
        let mut lock = Self {
            vault,
            state: State::Unread,
            locked: true,
            busy: false,
            epoch: 0,
        };
        let job = lock.job(Task::Load);
        (lock, job)
    }

    fn job(&mut self, task: Task) -> LockJob {
        self.busy = true;
        LockJob {
            vault: self.vault.clone(),
            epoch: self.epoch,
            task,
        }
    }

    pub fn locked(&self) -> bool {
        self.locked
    }
    pub fn unread(&self) -> bool {
        matches!(self.state, State::Unread)
    }
    pub fn enabled(&self) -> bool {
        matches!(self.state, State::On(_) | State::Unreadable(_))
    }
    pub fn unreadable(&self) -> Option<&'static str> {
        match self.state {
            State::Unreadable(reason) => Some(reason),
            _ => None,
        }
    }
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn touch_id(&self) -> bool {
        matches!(&self.state, State::On(record) if record.touch_id)
    }
    /// The length of the saved PIN.
    pub fn digits(&self) -> usize {
        match &self.state {
            State::On(record) => record.digits,
            _ => DIGITS,
        }
    }
    /// Seconds until another PIN can be tried.
    pub fn wait(&self, now: i64) -> i64 {
        match &self.state {
            State::On(record) => record.wait(now),
            _ => 0,
        }
    }

    /// False when there is nothing to lock.
    pub fn lock(&mut self) -> bool {
        if self.locked || !self.enabled() {
            return false;
        }
        self.locked = true;
        self.epoch += 1;
        true
    }

    /// For an approval that did not go through a PIN, such as Touch ID.
    /// `epoch` is the lock that was on screen when the approval was asked for.
    pub fn approve(&mut self, epoch: u64) -> bool {
        let open = self.locked && self.enabled() && epoch == self.epoch;
        if open {
            self.locked = false;
        }
        open
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn reload(&mut self) -> Option<LockJob> {
        (!self.busy && self.unreadable().is_some()).then(|| self.job(Task::Load))
    }

    pub fn check(&mut self, pin: String, now: i64) -> Option<LockJob> {
        let State::On(record) = &self.state else {
            return None;
        };
        if self.busy || record.wait(now) > 0 {
            return None;
        }
        let task = Task::Check(record.clone(), pin, now);
        Some(self.job(task))
    }

    /// Save a first or changed PIN. The caller confirms the old one before.
    pub fn create(&mut self, pin: String) -> Option<LockJob> {
        self.create_with(pin, ITERATIONS)
    }

    fn create_with(&mut self, pin: String, iterations: u32) -> Option<LockJob> {
        let valid = pin.len() == DIGITS && pin.bytes().all(|b| b.is_ascii_digit());
        // Changing the PIN keeps Touch ID as it was.
        let touch_id = self.touch_id();
        (valid && !self.busy && !self.locked)
            .then(|| self.job(Task::Create(pin, touch_id, iterations)))
    }

    pub fn set_touch_id(&mut self, on: bool) -> Option<LockJob> {
        let State::On(record) = &self.state else {
            return None;
        };
        if self.busy || self.locked {
            return None;
        }
        let task = Task::TouchId(Record {
            touch_id: on,
            ..record.clone()
        });
        Some(self.job(task))
    }

    pub fn remove(&mut self) -> Option<LockJob> {
        (!self.busy && !self.locked).then(|| self.job(Task::Remove))
    }

    pub fn finish(&mut self, result: LockResult) -> Reply {
        self.busy = false;
        let current = result.epoch == self.epoch;
        match result.outcome {
            Outcome::Loaded(Ok(record)) => {
                // The lock stays closed. Only the absence of one opens the app.
                self.locked = record.is_some();
                self.state = record.map_or(State::Off, State::On);
                Reply::Ready
            }
            Outcome::Loaded(Err(error)) => {
                self.locked = true;
                self.state = State::Unreadable(error);
                Reply::Failed(error)
            }
            Outcome::Checked(record, correct) => {
                self.state = State::On(record);
                match (correct, current) {
                    (false, _) => Reply::Wrong,
                    (true, false) => Reply::Stale,
                    (true, true) => {
                        self.locked = false;
                        Reply::Correct
                    }
                }
            }
            Outcome::Saved(record) => {
                self.state = State::On(record);
                Reply::Ready
            }
            Outcome::Removed(Ok(())) => {
                self.state = State::Off;
                self.locked = false;
                Reply::Ready
            }
            Outcome::Removed(Err(error)) => Reply::Failed(error),
            Outcome::Failed(error) => Reply::Failed(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Memory {
        data: Mutex<Option<Vec<u8>>>,
        broken: Mutex<bool>,
    }
    impl Memory {
        fn guard(&self) -> Result<()> {
            if *self.broken.lock().unwrap() {
                Err("broken")
            } else {
                Ok(())
            }
        }
    }
    impl Vault for Memory {
        fn load(&self) -> Result<Option<Vec<u8>>> {
            self.guard()?;
            Ok(self.data.lock().unwrap().clone())
        }
        fn save(&self, data: &[u8]) -> Result<()> {
            self.guard()?;
            *self.data.lock().unwrap() = Some(data.to_vec());
            Ok(())
        }
        fn remove(&self) -> Result<()> {
            self.guard()?;
            *self.data.lock().unwrap() = None;
            Ok(())
        }
    }

    fn open(vault: &Arc<Memory>) -> AppLock {
        let (mut lock, job) = AppLock::with_vault(vault.clone());
        assert!(lock.locked() && lock.unread());
        lock.finish(job.run());
        lock
    }
    fn with_pin(vault: &Arc<Memory>, pin: &str) -> AppLock {
        let mut lock = open(vault);
        assert!(!lock.locked());
        let job = lock.create_with(pin.into(), 10).unwrap();
        assert_eq!(lock.finish(job.run()), Reply::Ready);
        lock
    }
    fn enter(lock: &mut AppLock, pin: &str, now: i64) -> Reply {
        let job = lock.check(pin.into(), now).unwrap();
        lock.finish(job.run())
    }

    #[test]
    fn locks_the_next_launch_and_never_saves_the_pin() {
        let vault = Arc::new(Memory::default());
        let lock = with_pin(&vault, "4829");
        assert!(lock.enabled() && !lock.locked());
        let saved = String::from_utf8(vault.data.lock().unwrap().clone().unwrap()).unwrap();
        assert!(!saved.contains("4829"));
        let mut lock = open(&vault);
        assert!(lock.locked());
        assert_eq!(enter(&mut lock, "0000", 0), Reply::Wrong);
        assert!(lock.locked());
        assert_eq!(enter(&mut lock, "4829", 0), Reply::Correct);
        assert!(!lock.locked());
    }

    #[test]
    fn only_four_digits_make_a_pin() {
        let mut lock = open(&Arc::default());
        for pin in ["", "123", "12345", "123a", "١٢"] {
            assert!(lock.create(pin.into()).is_none(), "{pin}");
        }
        assert!(!lock.lock(), "nothing to lock without a PIN");
    }

    #[test]
    fn an_older_longer_pin_still_opens_until_it_is_changed() {
        let vault = Arc::new(Memory::default());
        let record = Record::new("482915", true, 10).unwrap();
        let mut saved: Value = serde_json::from_slice(&record.encode()).unwrap();
        saved.as_object_mut().unwrap().remove("digits");
        *vault.data.lock().unwrap() = Some(saved.to_string().into_bytes());
        let mut lock = open(&vault);
        assert_eq!(lock.digits(), 6);
        assert_eq!(enter(&mut lock, "482915", 0), Reply::Correct);
        let job = lock.create_with("4829".into(), 10).unwrap();
        lock.finish(job.run());
        let mut lock = open(&vault);
        assert!(lock.digits() == 4 && lock.touch_id());
        assert_eq!(enter(&mut lock, "4829", 0), Reply::Correct);
    }

    #[test]
    fn wrong_pins_wait_longer_even_after_a_restart() {
        let vault = Arc::new(Memory::default());
        with_pin(&vault, "4829");
        for _ in 0..5 {
            // Quitting before the result arrives still counts the attempt.
            let mut lock = open(&vault);
            let _ = lock.check("1111".into(), 1000).unwrap().run();
        }
        let mut lock = open(&vault);
        assert_eq!(lock.wait(1000), 30);
        assert!(lock.check("4829".into(), 1029).is_none());
        assert_eq!(lock.wait(-9999), 30, "a clock set back cannot extend it");
        assert_eq!(enter(&mut lock, "1111", 1030), Reply::Wrong);
        assert_eq!(lock.wait(1030), 60);
        assert_eq!(enter(&mut lock, "4829", 1090), Reply::Correct);
        assert_eq!(open(&vault).wait(1090), 0);
    }

    #[test]
    fn an_unreadable_lock_stays_closed() {
        let vault = Arc::new(Memory::default());
        *vault.broken.lock().unwrap() = true;
        let mut lock = open(&vault);
        assert!(lock.locked() && lock.unreadable().is_some());
        assert!(lock.check("4829".into(), 0).is_none());
        *vault.broken.lock().unwrap() = false;
        let job = lock.reload().unwrap();
        lock.finish(job.run());
        assert!(!lock.locked());
        for data in ["", "{}", r#"{"version":2}"#] {
            *vault.data.lock().unwrap() = Some(data.into());
            assert!(open(&vault).locked(), "{data}");
        }
        // The Mac's owner can still get in and clear it.
        let mut lock = open(&vault);
        assert!(lock.remove().is_none());
        assert!(lock.approve(lock.epoch()));
        let job = lock.remove().unwrap();
        assert_eq!(lock.finish(job.run()), Reply::Ready);
        assert!(!open(&vault).locked());
    }

    #[test]
    fn a_failed_save_refuses_the_attempt() {
        let vault = Arc::new(Memory::default());
        with_pin(&vault, "4829");
        let mut lock = open(&vault);
        *vault.broken.lock().unwrap() = true;
        assert_eq!(enter(&mut lock, "4829", 0), Reply::Failed("broken"));
        assert!(lock.locked());
    }

    #[test]
    fn an_older_approval_cannot_open_a_newer_lock() {
        let vault = Arc::new(Memory::default());
        let mut lock = with_pin(&vault, "4829");
        let before = lock.epoch();
        let job = lock.check("4829".into(), 0).unwrap();
        assert!(lock.lock());
        assert_eq!(lock.finish(job.run()), Reply::Stale);
        assert!(!lock.approve(before) && lock.locked());
        assert!(lock.approve(lock.epoch()) && !lock.locked());
    }

    #[test]
    fn changing_the_pin_keeps_touch_id() {
        let vault = Arc::new(Memory::default());
        let mut lock = with_pin(&vault, "4829");
        assert!(!lock.touch_id());
        let job = lock.set_touch_id(true).unwrap();
        lock.finish(job.run());
        let job = lock.create_with("1357".into(), 10).unwrap();
        lock.finish(job.run());
        let mut lock = open(&vault);
        assert!(lock.touch_id());
        assert!(lock.set_touch_id(false).is_none(), "not while locked");
        assert_eq!(enter(&mut lock, "4829", 0), Reply::Wrong);
        assert_eq!(enter(&mut lock, "1357", 0), Reply::Correct);
    }

    #[test]
    #[ignore = "prints how long one PIN check takes in this build"]
    fn check_time() {
        let record = Record::new("4829", false, ITERATIONS).unwrap();
        let start = std::time::Instant::now();
        assert!(record.matches("4829"));
        println!("{:?}", start.elapsed());
    }
}
