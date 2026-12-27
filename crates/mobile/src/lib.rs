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
    Appearance, Finance, Job, Pattern,
    lock::{AppLock, LockJob, Reply as LockReply},
    transfer::{self, Vault},
};
pub use spending::Look;
use std::{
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

/// Where the keys and sessions of a copy from the Mac are kept.
type Safe = &'static dyn Vault;

pub struct App {
    dir: PathBuf,
    finance: Finance,
    lock: AppLock,
    safe: Safe,
    jobs: Jobs,
    pictures: Pictures,
    revision: u64,
    today: NaiveDate,
    /// When the screen last asked, and when the services were last asked.
    seen: i64,
    asked: i64,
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
                Ok(()) => Self::open(&dir, lock, Some(job), &transfer::Keychain, now),
                Err(error) => {
                    let mut app = Self::open(&dir, lock, Some(job), &transfer::Keychain, now);
                    app.error = format!("Demo data: {error}");
                    app
                }
            };
            app.offline = true;
            return app;
        }
        let mut app = Self::open(dir, lock, Some(job), &transfer::Keychain, now);
        app.start();
        app
    }

    pub fn open(
        dir: &Path,
        mut lock: AppLock,
        load: Option<LockJob>,
        safe: Safe,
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
        Self {
            dir: dir.into(),
            finance,
            lock,
            safe,
            jobs: Jobs::default(),
            pictures: Pictures::new(dir.join("pictures")),
            revision: 1,
            today: Local::now().date_naive(),
            seen: now,
            asked: now,
            copying: None,
            copy_answers: 0,
            copy_error: String::new(),
            lock_error,
            error,
            offline: false,
        }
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
            error: self.error.clone(),
            linked: self.finance.connections().iter().any(|c| c.linked()),
            can_refresh: self.finance.can_refresh(),
            asked: 0.,
        }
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
        // Only a new approval needs the key itself, and that is for the Mac.
        self.jobs.run(move || Done::Bank(job.run(None)));
    }

    fn finish(&mut self, done: Done) {
        match done {
            Done::Bank(done) => {
                self.finance.finish(done);
            }
            Done::Prices(done) => self.finance.finish_prices(done),
            Done::Coins(done) => {
                self.finance.finish_binance(done);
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
        // Only the first copy brings the look of the Mac: the owner may have
        // chosen another one here since.
        let again = self.finance.from_mac();
        self.replace(again, |_, safe| ready.install(safe))?;
        if !self.offline {
            self.start();
        }
        Ok(())
    }

    /// Runs `work` while the database is closed, and opens what it left.
    /// `same` keeps how the app looks.
    fn replace(
        &mut self,
        same: bool,
        work: impl FnOnce(&Path, Safe) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        // Work that still runs is about the old accounts, so nobody waits for it.
        self.jobs = Jobs::default();
        self.pictures.again();
        let old = std::mem::take(&mut self.finance);
        let look = (old.appearance(), old.pattern(), old.glass());
        drop(old);
        let done = work(&self.dir, self.safe);
        self.finance = Finance::open(&self.dir)?;
        if same {
            let _ = self.finance.set_appearance(look.0);
            let _ = self.finance.set_pattern(look.1);
            let _ = self.finance.set_glass(look.2);
        }
        done
    }

    /// Removes everything but the lock and the look.
    pub fn erase(&mut self) -> Reply {
        self.act(|app| {
            // An answer that is on its way would save its session again.
            if app.busy() || app.copying.is_some() {
                return Err("Momoni is still updating. Try again in a moment.".into());
            }
            app.replace(true, transfer::erase)?;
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

    /// The files with the pattern behind the pages of a screen this large, in
    /// points. Empty without a pattern, and until it is drawn. It tells nothing
    /// about the owner, so it may show while the app is locked.
    pub fn backdrop(&mut self, light: bool, width: f64, height: f64) -> Paper {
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
        let mut page = Settings::new(&self.finance, momoni_storage::arrived(&self.dir));
        page.pin = self.lock.enabled();
        page.face = self.lock.touch_id();
        page.copying = self.copying.is_some();
        page.copy_answers = self.copy_answers.into();
        page.copy_error = self.copy_error.clone();
        page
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
