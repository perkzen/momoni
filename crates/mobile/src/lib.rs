//! The iPhone app without its screens: one `App` that answers what to show and
//! does what the owner asks. The screens are in `apps/ios`.
mod backdrop;
mod calendar;
#[cfg(any(test, feature = "demo", target_abi = "sim"))]
mod demo;
mod draw;
mod empty;
mod investments;
mod jobs;
mod overview;
mod settings;
mod spending;
mod transactions;
pub mod types;

use backdrop::Pictures;
use chrono::{Local, NaiveDate, Utc};
use jobs::{Done, Jobs};
use momoni_services::{
    Appearance, BANKS, ConnectionStatus, Effect, Finance, Job, Pattern,
    lock::{AppLock, LockJob, Reply as LockReply},
    transfer::{self, Vault},
};
use momoni_storage::keychain;
pub use spending::Look;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
pub use transactions::Query;
use types::*;

/// The app locks after this long without the screen asking for news, which is
/// how long it was away.
const IDLE: i64 = 300;
/// How often banks and price services are asked on their own.
const EVERY: i64 = 1800;

/// Where the key of the Enable Banking application is kept, and the rest of
/// what a copy from the Mac brings.
pub struct Keys {
    pub vault: &'static dyn Vault,
    pub current: fn() -> Option<String>,
    pub save: fn(&str, &[u8]) -> Result<(), &'static str>,
    pub remove: fn(),
}

impl Keys {
    pub const KEYCHAIN: Self = Self {
        vault: &transfer::Keychain,
        current: keychain::current_key,
        save: keychain::save_key,
        remove: keychain::remove_keys,
    };
}

pub struct App {
    dir: PathBuf,
    finance: Finance,
    lock: AppLock,
    keys: Keys,
    jobs: Jobs,
    pictures: Pictures,
    revision: u64,
    today: NaiveDate,
    /// When the screen last asked, and when the services were last asked.
    seen: i64,
    asked: i64,
    /// The bank's sign-in page, by bank, while its answer is awaited.
    pages: Vec<String>,
    open_url: String,
    /// How many pasted Binance keys were answered, and why the last was refused.
    coin_answers: u32,
    coin_error: String,
    /// Set to give up on the copy from the Mac that is being fetched.
    copying: Option<Arc<AtomicBool>>,
    /// How many copies were tried, and why the last one failed.
    copy_answers: u32,
    copy_error: String,
    lock_error: String,
    error: String,
    /// Made-up data does not ask anyone.
    offline: bool,
}

impl App {
    /// The saved lock is read before anything can be shown. `pictures` is where
    /// the screens can find the ones that are drawn here.
    pub fn saved(dir: &Path, pictures: PathBuf) -> Self {
        let mut app = Self::read(dir);
        app.pictures = Pictures::new(pictures);
        app
    }

    fn read(dir: &Path) -> Self {
        let (lock, job) = AppLock::saved();
        let now = Utc::now().timestamp();
        #[cfg(any(feature = "demo", target_abi = "sim"))]
        if dir.join("demo").exists() {
            let dir = dir.join("demo-data");
            let mut app = match demo::seed(&dir, Local::now().date_naive()) {
                Ok(()) => Self::open(&dir, lock, Some(job), Keys::KEYCHAIN, now),
                Err(error) => {
                    let mut app = Self::open(&dir, lock, Some(job), Keys::KEYCHAIN, now);
                    app.error = format!("Demo data: {error}");
                    app
                }
            };
            app.offline = true;
            return app;
        }
        let mut app = Self::open(dir, lock, Some(job), Keys::KEYCHAIN, now);
        app.start();
        app
    }

    pub fn open(
        dir: &Path,
        mut lock: AppLock,
        load: Option<LockJob>,
        keys: Keys,
        now: i64,
    ) -> Self {
        let lock_error = match load.map(|job| lock.finish(job.run())) {
            Some(LockReply::Failed(error)) => error.into(),
            _ => String::new(),
        };
        let (finance, error) = match Finance::open(dir) {
            Ok(finance) => (finance, String::new()),
            Err(error) => (Finance::default(), error.into()),
        };
        let mut app = Self {
            dir: dir.into(),
            finance,
            lock,
            keys,
            jobs: Jobs::default(),
            pictures: Pictures::new(dir.join("pictures")),
            revision: 1,
            today: Local::now().date_naive(),
            seen: now,
            asked: now,
            pages: vec![String::new(); BANKS.len()],
            open_url: String::new(),
            coin_answers: 0,
            coin_error: String::new(),
            copying: None,
            copy_answers: 0,
            copy_error: String::new(),
            lock_error,
            error,
            offline: false,
        };
        app.resume_sign_ins();
        app
    }

    /// Ask banks and price services for what is old. The app only runs while
    /// the owner looks at it, so banks do not count this as automatic.
    fn start(&mut self) {
        for job in self.finance.startup_checks() {
            self.run_bank(job.for_owner());
        }
        self.ask_services();
    }

    pub fn locked(&self) -> bool {
        self.lock.locked()
    }

    fn changed(&mut self) {
        self.revision += 1;
    }

    fn busy(&self) -> bool {
        self.finance.refreshing() || self.finance.connections().iter().any(|c| c.busy)
    }

    /// The screens ask this about once a second while they are in view.
    pub fn status(&mut self, now: i64, today: NaiveDate) -> Status {
        if now - self.seen >= IDLE && self.lock.lock() {
            self.changed();
        }
        self.seen = now;
        if today != self.today {
            self.today = today;
            self.changed();
        }
        while let Some(done) = self.jobs.finished() {
            self.finish(done);
            self.changed();
        }
        if now - self.asked >= EVERY && !self.offline {
            self.asked = now;
            for job in self.finance.scheduled_banks() {
                self.run_bank(job.for_owner());
                self.changed();
            }
            self.ask_services();
        }
        let locked = self.lock.locked();
        Status {
            revision: self.revision as f64,
            busy: self.busy(),
            locked,
            locking: self.lock.enabled(),
            face: self.lock.touch_id(),
            digits: self.lock.digits() as f64,
            wait: self.lock.wait(now) as f64,
            epoch: self.lock.epoch() as f64,
            lock_error: self.lock_error.clone(),
            appearance: match self.finance.appearance() {
                Appearance::System => "system",
                Appearance::Light => "light",
                Appearance::Dark => "dark",
            }
            .into(),
            pattern: self.finance.pattern().name().into(),
            glass: self.finance.glass(),
            open_url: if locked {
                String::new()
            } else {
                self.open_url.clone()
            },
            error: self.error.clone(),
            linked: self.finance.connections().iter().any(|c| c.linked()),
            can_refresh: self.finance.can_refresh(),
            asked: 0.,
        }
    }

    /// The screens went to the bank's page.
    pub fn opened(&mut self) -> Reply {
        self.open_url.clear();
        done()
    }

    fn ask_services(&mut self) {
        if let Some(job) = self.finance.scheduled_prices() {
            self.jobs.run(move || Done::Prices(job.run()));
        }
        if let Some(job) = self.finance.refresh_binance() {
            self.jobs.run(move || Done::Coins(job.run()));
        }
    }

    fn run_bank(&mut self, job: Job) {
        let key = job
            .needs_key()
            .then(|| (self.keys.current)())
            .flatten()
            .map(|id| PathBuf::from(format!("{id}.pem")));
        let bank = job.index();
        self.jobs.run(move || Done::Bank(bank, job.run(key)));
    }

    fn finish(&mut self, done: Done) {
        match done {
            Done::Bank(bank, completion) => {
                if let Effect::OpenBrowser(url) = self.finance.finish(completion) {
                    self.pages[bank] = url.clone();
                    self.open_url = url;
                }
                self.keep_sign_in(bank);
            }
            Done::Prices(done) => self.finance.finish_prices(done),
            Done::Coins(done) => {
                let new = done.new_key();
                let accepted = self.finance.finish_binance(done);
                if new {
                    let error = self.finance.binance().message.filter(|_| !accepted);
                    self.coin_answers += 1;
                    self.coin_error = error.unwrap_or_default().into();
                }
                if let Some(job) = self.finance.read_coin_history() {
                    self.jobs.run(move || Done::History(job.run()));
                }
            }
            Done::History(done) => {
                if let Some(job) = self.finance.finish_coin_history(done) {
                    self.jobs.run(move || Done::History(job.run()));
                }
            }
            Done::Copy(stop, copy) => {
                // One that was cancelled can still arrive.
                if self
                    .copying
                    .take_if(|now| Arc::ptr_eq(now, &stop))
                    .is_some()
                {
                    self.copy_answers += 1;
                    self.copy_error = copy
                        .and_then(|copy| self.install(copy))
                        .err()
                        .unwrap_or_default()
                        .into();
                }
            }
            Done::Picture(look, drawn) => {
                self.pictures.finish(look, drawn, self.finance.pattern());
            }
        }
    }

    fn sign_in_file(&self, bank: usize) -> PathBuf {
        self.dir.join(format!("sign-in-{}", BANKS[bank].id))
    }

    /// iOS can close the app while the owner is at the bank, so what waits for
    /// the answer is kept on disk. It holds no secret.
    fn keep_sign_in(&mut self, bank: usize) {
        let file = self.sign_in_file(bank);
        match self.finance.saved_sign_in(bank) {
            Some(saved) => {
                let mut data = format!("{}\n", self.pages[bank]).into_bytes();
                data.extend(saved);
                if std::fs::write(file, data).is_err() {
                    self.error = "Could not keep this sign-in. Do not close Momoni.".into();
                }
            }
            None if !self.finance.connections()[bank].busy => {
                self.pages[bank].clear();
                let _ = std::fs::remove_file(file);
            }
            None => {}
        }
    }

    fn resume_sign_ins(&mut self) {
        for bank in 0..BANKS.len() {
            let Ok(data) = std::fs::read(self.sign_in_file(bank)) else {
                continue;
            };
            let Some(line) = data.iter().position(|b| *b == b'\n') else {
                continue;
            };
            if self.finance.resume_sign_in(bank, &data[line + 1..]).is_ok() {
                self.pages[bank] = String::from_utf8_lossy(&data[..line]).into_owned();
            }
        }
    }

    pub fn refresh(&mut self) -> Reply {
        if self.lock.locked() || self.offline || self.busy() {
            return done();
        }
        for job in self.finance.refresh_banks() {
            self.run_bank(job);
        }
        if let Some(job) = self.finance.refresh_prices() {
            self.jobs.run(move || Done::Prices(job.run()));
        }
        if let Some(job) = self.finance.refresh_binance() {
            self.jobs.run(move || Done::Coins(job.run()));
        }
        self.changed();
        done()
    }

    /// Run something that the lock protects, and let the screens read again.
    fn act(&mut self, work: impl FnOnce(&mut Self) -> Result<String, String>) -> Reply {
        if self.lock.locked() {
            return refused("Unlock Momoni first.");
        }
        let result = work(self);
        self.changed();
        match result {
            Ok(message) => Reply { ok: true, message },
            Err(message) => Reply { ok: false, message },
        }
    }

    fn bank(bank: usize) -> Result<usize, String> {
        (bank < BANKS.len())
            .then_some(bank)
            .ok_or_else(|| "Bank unavailable.".into())
    }

    /// Start a sign-in, or renew one.
    pub fn connect(&mut self, bank: usize) -> Reply {
        self.act(|app| {
            let bank = Self::bank(bank)?;
            if (app.keys.current)().is_none() {
                return Err("Add your Enable Banking key first.".into());
            }
            let job = if app.finance.connections()[bank].linked() {
                app.finance.upgrade_transactions(bank)
            } else {
                app.finance.prepare(bank, None)
            };
            if let Some(job) = job {
                app.run_bank(job);
            }
            Ok(String::new())
        })
    }

    /// Ask one bank again, or Binance when it is none of them.
    pub fn refresh_one(&mut self, bank: usize) -> Reply {
        self.act(|app| {
            if app.offline {
                return Ok(String::new());
            }
            if bank >= BANKS.len() {
                if let Some(job) = app.finance.refresh_binance() {
                    app.jobs.run(move || Done::Coins(job.run()));
                }
                return Ok(String::new());
            }
            let link = &app.finance.connections()[bank];
            if link.linked()
                && !link.pending()
                && let Some(job) = app.finance.prepare(bank, None)
            {
                app.run_bank(job);
            }
            Ok(String::new())
        })
    }

    /// `url` is the address the bank sent the browser back to.
    pub fn finish_connect(&mut self, bank: usize, url: &str) -> Reply {
        self.act(|app| {
            let bank = Self::bank(bank)?;
            if !app.finance.connections()[bank].pending() {
                return Err("Start the sign-in again.".into());
            }
            match app.finance.prepare(bank, Some(url)) {
                Some(job) => {
                    app.run_bank(job);
                    app.keep_sign_in(bank);
                    Ok(String::new())
                }
                None => Err(app.finance.connections()[bank]
                    .message
                    .unwrap_or("Try again.")
                    .into()),
            }
        })
    }

    pub fn cancel_connect(&mut self, bank: usize) -> Reply {
        self.act(|app| {
            let bank = Self::bank(bank)?;
            app.finance.cancel_authorization(bank);
            app.open_url.clear();
            app.keep_sign_in(bank);
            Ok(String::new())
        })
    }

    pub fn disconnect(&mut self, bank: usize) -> Reply {
        self.act(|app| {
            let bank = Self::bank(bank)?;
            app.finance.clear(bank);
            app.keep_sign_in(bank);
            match app.finance.connections()[bank].message {
                Some(message) => Err(message.into()),
                None => Ok(String::new()),
            }
        })
    }

    /// The accounts to show of those the bank shared, as "0,2".
    pub fn choose(&mut self, bank: usize, picked: &str) -> Reply {
        self.act(|app| {
            let bank = Self::bank(bank)?;
            let picked: BTreeSet<usize> =
                picked.split(',').filter_map(|n| n.parse().ok()).collect();
            match app.finance.choose(bank, &picked) {
                Some(job) => app.run_bank(job),
                None => return Err("Choose at least one account.".into()),
            }
            Ok(String::new())
        })
    }

    pub fn toggle_hidden(&mut self, bank: usize, account: usize) -> Reply {
        self.act(|app| {
            let bank = Self::bank(bank)?;
            let accounts = &app.finance.connections()[bank].accounts;
            let mut hidden: Vec<bool> = accounts.iter().map(|a| a.hidden).collect();
            let value = hidden.get_mut(account).ok_or("Account unavailable.")?;
            *value = !*value;
            app.finance.set_hidden(bank, &hidden)?;
            Ok(String::new())
        })
    }

    /// The private key file of the owner's Enable Banking application. `name`
    /// is what the file was called, which is the id of the application.
    pub fn import_key(&mut self, path: &Path, name: &str) -> Reply {
        let pem = std::fs::read(path);
        // The copy of the file must not stay around.
        let _ = std::fs::remove_file(path);
        self.act(|app| {
            let pem = pem.map_err(|_| "Cannot read the selected key.")?;
            let id = momoni_integrations::check_key(name, &pem)?;
            (app.keys.save)(&id, &pem)?;
            Ok("Key saved in Keychain. You can delete the file.".into())
        })
    }

    pub fn remove_key(&mut self) -> Reply {
        self.act(|app| {
            (app.keys.remove)();
            Ok(String::new())
        })
    }

    /// Fetch everything that the Mac has. `code` is what the Mac shows.
    pub fn copy_from_mac(&mut self, code: &str) -> Reply {
        self.act(|app| {
            if app.copying.is_some() {
                return Err("Already copying from your Mac.".into());
            }
            let stop = Arc::<AtomicBool>::default();
            app.copying = Some(stop.clone());
            app.copy_error.clear();
            let code = code.to_owned();
            app.jobs.run(move || {
                let copy = transfer::fetch(&code, &stop);
                Done::Copy(stop, copy)
            });
            Ok(String::new())
        })
    }

    pub fn cancel_copy(&mut self) -> Reply {
        if let Some(stop) = self.copying.take() {
            stop.store(true, Ordering::Relaxed);
            self.changed();
        }
        done()
    }

    /// Everything is replaced, except the lock.
    fn install(&mut self, copy: transfer::Copy) -> Result<(), &'static str> {
        let ready = copy.check(&self.dir)?;
        // Work that still runs is about the old accounts, so nobody waits for it.
        self.jobs = Jobs::default();
        self.pictures.again();
        // Close the old database first.
        self.finance = Finance::default();
        let installed = ready.install(self.keys.vault);
        self.finance = Finance::open(&self.dir)?;
        self.pages = vec![String::new(); BANKS.len()];
        installed?;
        for bank in 0..BANKS.len() {
            let _ = std::fs::remove_file(self.sign_in_file(bank));
        }
        if !self.offline {
            self.start();
        }
        Ok(())
    }

    pub fn import_export(&mut self, path: &Path) -> Reply {
        let export = momoni_services::import::read(path);
        let _ = std::fs::remove_file(path);
        self.act(|app| {
            let imported = app.finance.import(export?)?;
            if imported.shares
                && let Some(job) = app.finance.refresh_prices()
            {
                app.jobs.run(move || Done::Prices(job.run()));
            }
            Ok(match imported.new {
                0 => "Nothing new in this export.".into(),
                1 => "1 new payment.".into(),
                n => format!("{n} new payments."),
            })
        })
    }

    pub fn connect_binance(&mut self, key: &str, secret: &str) -> Reply {
        self.act(|app| {
            let job = app.finance.connect_binance(key.trim(), secret.trim())?;
            app.jobs.run(move || Done::Coins(job.run()));
            Ok(String::new())
        })
    }

    pub fn disconnect_binance(&mut self) -> Reply {
        self.act(|app| {
            app.finance.disconnect_binance()?;
            Ok(String::new())
        })
    }

    pub fn set_prices(&mut self, on: bool) -> Reply {
        self.act(|app| {
            app.finance.switch_prices(on)?;
            if let Some(job) = app.finance.scheduled_prices() {
                app.jobs.run(move || Done::Prices(job.run()));
            }
            Ok(String::new())
        })
    }

    pub fn set_appearance(&mut self, choice: &str) -> Reply {
        self.act(|app| {
            app.finance.set_appearance(match choice {
                "light" => Appearance::Light,
                "dark" => Appearance::Dark,
                _ => Appearance::System,
            })?;
            Ok(String::new())
        })
    }

    /// `choice` is the name of a pattern.
    pub fn set_pattern(&mut self, choice: &str) -> Reply {
        self.act(|app| {
            let pattern = Pattern::ALL.into_iter().find(|p| p.name() == choice);
            app.finance
                .set_pattern(pattern.ok_or("Unknown pattern.")?)?;
            Ok(String::new())
        })
    }

    pub fn set_glass(&mut self, on: bool) -> Reply {
        self.act(|app| {
            app.finance.set_glass(on)?;
            Ok(String::new())
        })
    }

    /// The file with the pattern behind the pages of a screen this large, in
    /// points. Empty without a pattern, and until it is drawn. It tells nothing
    /// about the owner, so it may show while the app is locked.
    pub fn backdrop(&mut self, light: bool, width: f64, height: f64) -> String {
        let look = backdrop::Look {
            pattern: self.finance.pattern(),
            light,
            width: width as f32,
            height: height as f32,
            small: false,
        };
        self.pictures.behind(look, &self.jobs)
    }

    /// Every pattern with a small picture of it, `width` by `height` points.
    pub fn patterns(&mut self, light: bool, width: f64, height: f64) -> Vec<Swatch> {
        let swatch = |pattern: Pattern| Swatch {
            name: pattern.name().into(),
            image: self.pictures.find(
                backdrop::Look {
                    pattern,
                    light,
                    width: width as f32,
                    height: height as f32,
                    small: true,
                },
                &self.jobs,
            ),
        };
        Pattern::ALL.map(swatch).into()
    }

    /// An empty `category` goes back to the automatic one.
    pub fn categorize(&mut self, key: &str, category: &str) -> Reply {
        self.act(|app| {
            let (bank, slot, title, debit) = {
                let entries = app.finance.entries();
                let e = entries
                    .iter()
                    .find(|e| format!("{}/{}/{}", e.bank, e.slot, e.row.id) == key)
                    .ok_or("This payment is gone. Refresh and try again.")?;
                (e.bank, e.slot, e.row.title.clone(), e.row.cents < 0)
            };
            let category = (!category.is_empty()).then_some(category);
            app.finance
                .categorize(bank, slot, &title, debit, category)?;
            Ok(String::new())
        })
    }

    fn pin(&mut self, pin: &str, now: i64) -> Result<(), String> {
        let wait = self.lock.wait(now);
        if wait > 0 {
            return Err(format!("Try again in {wait} seconds."));
        }
        let job = self
            .lock
            .check(pin.into(), now)
            .ok_or("No PIN is set on this iPhone.")?;
        match self.lock.finish(job.run()) {
            LockReply::Correct => Ok(()),
            LockReply::Failed(error) => Err(error.into()),
            _ => Err("Wrong PIN.".into()),
        }
    }

    fn save_lock(&mut self, job: Option<LockJob>) -> Result<(), String> {
        let job = job.ok_or("Could not change the app lock.")?;
        match self.lock.finish(job.run()) {
            LockReply::Failed(error) => Err(error.into()),
            _ => Ok(()),
        }
    }

    pub fn unlock(&mut self, pin: &str, now: i64) -> Reply {
        let result = self.pin(pin, now);
        self.changed();
        match result {
            Ok(()) => done(),
            Err(message) => Reply { ok: false, message },
        }
    }

    /// Face ID matched while the lock with this `epoch` was on screen.
    pub fn face_unlocked(&mut self, epoch: u64) -> Reply {
        if self.lock.touch_id() && self.lock.approve(epoch) {
            self.changed();
            done()
        } else {
            refused("Enter your PIN.")
        }
    }

    /// Forgot PIN: the iPhone's owner showed Face ID or the passcode while the
    /// lock with this `epoch` was on screen. The lock is then removed.
    pub fn forgot_pin(&mut self, epoch: u64) -> Reply {
        if !self.lock.approve(epoch) {
            return refused("Enter your PIN.");
        }
        self.lock_error.clear();
        let job = self.lock.remove();
        if let Err(error) = self.save_lock(job) {
            self.error = error;
        }
        self.changed();
        done()
    }

    /// Ask for the lock again, or read it again when that failed.
    pub fn lock_now(&mut self) -> Reply {
        if let Some(job) = self.lock.reload() {
            self.lock_error = match self.lock.finish(job.run()) {
                LockReply::Failed(error) => error.into(),
                _ => String::new(),
            };
        } else {
            self.lock.lock();
        }
        self.changed();
        done()
    }

    /// A first PIN, or another one after the `old` one.
    pub fn set_pin(&mut self, old: &str, new: &str, now: i64) -> Reply {
        self.act(|app| {
            if app.lock.enabled() {
                app.pin(old, now)?;
            }
            let job = app.lock.create(new.into());
            app.save_lock(job)
                .map_err(|_| "A PIN is four digits.".to_string())?;
            Ok(String::new())
        })
    }

    /// Whether `pin` is the one in use, before asking for another.
    pub fn check_pin(&mut self, pin: &str, now: i64) -> Reply {
        self.act(|app| app.pin(pin, now).map(|()| String::new()))
    }

    pub fn remove_pin(&mut self, pin: &str, now: i64) -> Reply {
        self.act(|app| {
            app.pin(pin, now)?;
            let job = app.lock.remove();
            app.save_lock(job)?;
            Ok(String::new())
        })
    }

    pub fn set_face(&mut self, on: bool) -> Reply {
        self.act(|app| {
            let job = app.lock.set_touch_id(on);
            app.save_lock(job)?;
            Ok(String::new())
        })
    }

    /// `width` is the room inside a card, in points.
    pub fn overview(&self, period: &str, width: f64) -> Overview {
        if self.lock.locked() {
            return Overview::default();
        }
        Overview::new(&self.finance, self.today, period, width)
    }

    /// The first `shown` of the payments that match `query`.
    pub fn transactions(&self, query: &Query<'_>, shown: usize) -> Transactions {
        if self.lock.locked() {
            return Transactions::default();
        }
        Transactions::new(&self.finance, self.today, query, shown)
    }

    /// A month to pick the days of a range from.
    pub fn calendar(&self, month: &str, from: &str, to: &str) -> Calendar {
        if self.lock.locked() {
            return Calendar::default();
        }
        transactions::calendar(&self.finance, self.today, month, from, to)
    }

    /// The payment with the key of its row, to change what it was for.
    pub fn payment(&self, key: &str) -> Detail {
        if self.lock.locked() {
            return Detail::default();
        }
        Detail::new(&self.finance, key)
    }

    pub fn spending(&self, look: &Look<'_>, width: f64, shown: usize) -> Spending {
        if self.lock.locked() {
            return Spending::default();
        }
        Spending::new(&self.finance, self.today, look, width, shown)
    }

    pub fn investments(&self) -> Investments {
        if self.lock.locked() {
            return Investments::default();
        }
        Investments::new(&self.finance, self.today)
    }

    pub fn settings(&self) -> Settings {
        if self.lock.locked() {
            return Settings::default();
        }
        let key = (self.keys.current)().is_some();
        let mut page = Settings::new(&self.finance, self.today, &self.pages, key);
        page.pin = self.lock.enabled();
        page.face = self.lock.touch_id();
        page.binance_answers = self.coin_answers.into();
        page.binance_error = self.coin_error.clone();
        page.copying = self.copying.is_some();
        page.copy_answers = self.copy_answers.into();
        page.copy_error = self.copy_error.clone();
        page
    }

    /// Whether a bank needs the owner to approve it again.
    pub fn needs_attention(&self) -> bool {
        let links = self.finance.connections().iter();
        links
            .filter(|link| link.linked())
            .any(|link| link.status() == ConnectionStatus::Reconnect)
    }
}

fn done() -> Reply {
    Reply {
        ok: true,
        message: String::new(),
    }
}

fn refused(message: &str) -> Reply {
    Reply {
        ok: false,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests;
