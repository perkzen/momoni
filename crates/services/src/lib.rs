//! Session state and bank workflows shared by clients. No UI or clipboard access.
mod session;
use momoni_core::Balance;
pub use momoni_integrations::BANKS;
use momoni_integrations::{Authorization, Choice, Integration};
use momoni_storage::Store;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
pub struct Connection {
    choices: Vec<Choice>,
    pending: Option<Box<dyn Authorization>>,
    handles: Vec<Choice>,
    pub accounts: Vec<AccountSnapshot>,
    pub busy: bool,
    pub message: Option<&'static str>,
}

#[derive(Default)]
pub struct AccountSnapshot {
    pub label: String,
    pub balance: Option<Balance>,
    pub cached: bool,
    pub updated_at: Option<i64>,
    pub hidden: bool,
    pub error: Option<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ConnectionStatus {
    Checking,
    Connected,
    Reconnect,
    Error,
}

impl Connection {
    pub fn status(&self) -> ConnectionStatus {
        if self.busy {
            return ConnectionStatus::Checking;
        }
        if self.handles.iter().any(|h| h.account.expired())
            || self
                .message
                .into_iter()
                .chain(self.accounts.iter().filter_map(|a| a.error))
                .any(|e| {
                    matches!(
                        e,
                        momoni_integrations::CONSENT_EXPIRED | momoni_integrations::CONSENT_ENDED
                    )
                })
        {
            return ConnectionStatus::Reconnect;
        }
        if self.message.is_some() || self.accounts.iter().any(|a| a.error.is_some()) {
            return ConnectionStatus::Error;
        }
        if self.accounts.iter().any(|a| a.cached) {
            return ConnectionStatus::Checking;
        }
        ConnectionStatus::Connected
    }

    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn linked(&self) -> bool {
        !self.accounts.is_empty()
    }
}

pub struct Finance {
    banks: &'static [Integration],
    links: Vec<Connection>,
    store: Store,
    persistent: bool,
}

pub enum Effect {
    OpenBrowser(String),
    BalanceUpdated,
    None,
}

enum Request {
    Start(&'static Integration),
    Exchange(Box<dyn Authorization>, String),
    Restore(&'static Integration, Vec<String>),
    Refresh(Vec<Choice>),
}

pub struct Job {
    index: usize,
    request: Request,
}
pub struct Completion {
    index: usize,
    result: Result<Step>,
}
enum Step {
    Choose(Vec<Choice>),
    Open(Box<dyn Authorization>, String),
    Read(Vec<Choice>, Vec<Result<Balance>>),
    Cancel,
}

impl Job {
    pub fn needs_key(&self) -> bool {
        matches!(self.request, Request::Start(_))
    }

    /// Run on a worker thread. A cancelled key picker passes None.
    pub fn run(self, key: Option<PathBuf>) -> Completion {
        let index = self.index;
        let result = self.execute(key);
        Completion { index, result }
    }

    fn execute(self, key: Option<PathBuf>) -> Result<Step> {
        let accounts = match self.request {
            Request::Start(bank) => {
                let Some(path) = key else {
                    return Ok(Step::Cancel);
                };
                let (pending, url) = (bank.provider.start)(&path, bank)?;
                return Ok(Step::Open(pending, url));
            }
            Request::Exchange(pending, code) => {
                let choices = pending.exchange(code)?;
                if choices.len() > 1 {
                    return Ok(Step::Choose(choices));
                }
                if choices.is_empty() {
                    return Err("No accounts shared.");
                }
                choices
            }
            Request::Restore(bank, labels) => session::restore(bank, &labels)?,
            Request::Refresh(account) => account,
        };
        let results = accounts
            .iter()
            .map(|choice| choice.account.read())
            .collect();
        Ok(Step::Read(accounts, results))
    }
}

impl Default for Finance {
    fn default() -> Self {
        Self {
            banks: BANKS,
            links: BANKS.iter().map(|_| Connection::default()).collect(),
            persistent: false,
            store: Store::session().expect("initialize session database"),
        }
    }
}

impl Finance {
    /// Restore the cache offline. Access the Keychain only when refreshing.
    pub fn open(dir: &std::path::Path) -> Result<Self> {
        Self::open_with(dir, BANKS)
    }

    fn open_with(dir: &std::path::Path, banks: &'static [Integration]) -> Result<Self> {
        let error = "Could not open Momoni’s local database.";
        let store = Store::open(dir).map_err(|_| error)?;
        let mut links: Vec<_> = banks.iter().map(|_| Connection::default()).collect();
        for (link, bank) in links.iter_mut().zip(banks) {
            for (slot, (label, hidden)) in store
                .selections(bank.id)
                .map_err(|_| error)?
                .into_iter()
                .enumerate()
            {
                let (balance, updated_at) = store
                    .latest_observation(bank.id, slot as u32)
                    .map_err(|_| error)?
                    .unzip();
                link.accounts.push(AccountSnapshot {
                    label,
                    balance,
                    updated_at,
                    error: None,
                    cached: true,
                    hidden,
                });
            }
        }
        Ok(Self {
            banks,
            links,
            store,
            persistent: true,
        })
    }

    /// Only check restored accounts. Startup must never start a consent flow.
    pub fn startup_checks(&mut self) -> Vec<Job> {
        let mut jobs = Vec::new();
        for index in 0..self.links.len() {
            let link = &self.links[index];
            if link.linked()
                && link.handles.is_empty()
                && !link.pending()
                && link.accounts.iter().all(|a| a.cached)
            {
                if let Some(job) = self.prepare(index, None) {
                    jobs.push(job)
                }
            }
        }
        jobs
    }

    pub fn connections(&self) -> &[Connection] {
        &self.links
    }

    pub fn set_hidden(&mut self, index: usize, hidden: &[bool]) -> Result<()> {
        let link = self.links.get_mut(index).ok_or("Bank unavailable.")?;
        if link.busy || !link.linked() || link.accounts.len() != hidden.len() {
            return Err("Reopen account settings and try again.");
        }
        if self.persistent {
            self.store
                .set_hidden(self.banks[index].id, hidden)
                .map_err(|_| "Could not save your changes.")?;
        }
        for (account, &value) in link.accounts.iter_mut().zip(hidden) {
            account.hidden = value;
        }
        Ok(())
    }

    pub fn total_cents(&self) -> Option<i64> {
        let mut amounts = self
            .links
            .iter()
            .flat_map(|link| &link.accounts)
            .filter(|a| !a.hidden)
            .map(|account| account.balance.as_ref().map(|b| b.cents));
        let first = amounts.next()??;
        amounts.try_fold(first, |sum, cents| sum.checked_add(cents?))
    }

    pub fn clear(&mut self, index: usize) {
        let Some(link) = self.links.get_mut(index) else {
            return;
        };
        if link.busy {
            return;
        }
        if self.persistent && link.linked() {
            if let Err(message) = momoni_storage::keychain::remove(self.banks[index].id) {
                link.message = Some(message);
                return;
            }
        }
        match self.store.clear(self.banks[index].id) {
            Ok(()) => *link = Connection::default(),
            Err(_) => link.message = Some("Could not clear local balances."),
        }
    }

    pub fn stop_pending(&mut self, index: usize, reason: &'static str) {
        if let Some(link) = self.links.get_mut(index) {
            if link.pending.take().is_some() {
                link.message = Some(reason);
            }
        }
    }

    pub fn choose(
        &mut self,
        index: usize,
        selected: &std::collections::BTreeSet<usize>,
    ) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        if link.busy || *selected.last()? >= link.choices.len() {
            return None;
        }
        link.handles = link
            .choices
            .drain(..)
            .enumerate()
            .filter_map(|(i, choice)| selected.contains(&i).then_some(choice))
            .collect();
        self.prepare(index, None)
    }

    pub fn prepare(&mut self, index: usize, callback: Option<&str>) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        if link.busy || !link.choices.is_empty() {
            return None;
        }
        link.message = None;
        let request = if let Some(pending) = link.pending.take() {
            match pending.code(callback.unwrap_or_default()) {
                Ok(code) => Request::Exchange(pending, code),
                Err(message) => {
                    link.message = Some(message);
                    link.pending = Some(pending);
                    return None;
                }
            }
        } else if !link.handles.is_empty() {
            Request::Refresh(std::mem::take(&mut link.handles))
        } else if link.linked() {
            Request::Restore(
                &self.banks[index],
                link.accounts.iter().map(|a| a.label.clone()).collect(),
            )
        } else {
            Request::Start(&self.banks[index])
        };
        link.busy = true;
        Some(Job { index, request })
    }

    pub fn finish(&mut self, completion: Completion) -> Effect {
        let index = completion.index;
        let link = &mut self.links[index];
        link.busy = false;
        match completion.result {
            Ok(Step::Choose(choices)) => link.choices = choices,
            Ok(Step::Open(pending, url)) => {
                link.pending = Some(pending);
                return Effect::OpenBrowser(url);
            }
            Ok(Step::Read(handles, results)) => {
                if link.accounts.is_empty() {
                    if self.persistent {
                        let bank = self.banks[index].id;
                        let labels = handles.iter().map(|a| a.label.clone()).collect::<Vec<_>>();
                        if let Err(message) = session::save(bank, &handles) {
                            link.message = Some(message);
                            link.choices = handles;
                            return Effect::None;
                        }
                        if self.store.select(bank, &labels).is_err() {
                            let _ = momoni_storage::keychain::remove(bank);
                            link.message = Some("Could not save your selection. Try again.");
                            link.choices = handles;
                            return Effect::None;
                        }
                    }
                    link.accounts = handles
                        .iter()
                        .map(|choice| AccountSnapshot {
                            label: choice.label.clone(),
                            ..Default::default()
                        })
                        .collect();
                }
                link.handles = handles;
                return self.update_balances(index, results);
            }
            Ok(Step::Cancel) => (),
            Err(message) => link.message = Some(message),
        }
        Effect::None
    }

    fn update_balances(&mut self, index: usize, results: Vec<Result<Balance>>) -> Effect {
        let link = &mut self.links[index];
        let mut updated = false;
        for (slot, (snapshot, result)) in link.accounts.iter_mut().zip(results).enumerate() {
            match result.and_then(|balance| {
                let observed_at = self
                    .store
                    .record(self.banks[index].id, slot as u32, &balance)
                    .map_err(|_| "Could not save balance.")?;
                Ok((balance, observed_at))
            }) {
                Ok((balance, observed_at)) => {
                    snapshot.updated_at = Some(observed_at);
                    snapshot.balance = Some(balance);
                    snapshot.cached = false;
                    snapshot.error = None;
                    updated = true;
                }
                Err(message) => {
                    snapshot.error = Some(message);
                    link.message = Some(message);
                }
            }
        }
        if updated {
            Effect::BalanceUpdated
        } else {
            Effect::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use momoni_integrations::CashAccount;
    fn balance(cents: i64) -> Result<Balance> {
        Ok(Balance {
            cents,
            kind: "Booked".into(),
        })
    }

    #[test]
    fn cancelled_picker_can_retry_but_parallel_requests_are_blocked() {
        let mut session = Finance::default();
        let job = session.prepare(0, None).unwrap();
        assert!(job.needs_key());
        assert!(session.prepare(0, None).is_none());
        assert!(matches!(session.finish(job.run(None)), Effect::None));
        assert!(session.prepare(0, None).is_some());
    }

    #[test]
    fn failed_refresh_retains_last_balance_until_clear() {
        let mut session = Finance::default();
        assert_eq!(session.total_cents(), None);
        session.links[0].accounts.push(AccountSnapshot::default());
        session.links[1].accounts.push(AccountSnapshot::default());
        session.update_balances(0, vec![balance(300)]);
        session.update_balances(1, vec![balance(-100)]);
        let stamp = session.links[0].accounts[0].updated_at;
        assert!(stamp.is_some());
        session.update_balances(0, vec![Err("Offline")]);
        assert_eq!(session.links[0].status(), ConnectionStatus::Error);
        assert_eq!(session.links[0].accounts[0].updated_at, stamp);
        assert_eq!(session.total_cents(), Some(200));
        assert_eq!(session.connections()[0].message, Some("Offline"));
        session.update_balances(0, vec![Err(momoni_integrations::CONSENT_EXPIRED)]);
        assert_eq!(session.links[0].status(), ConnectionStatus::Reconnect);
        session.clear(0);
        assert_eq!(session.total_cents(), Some(-100));
        assert_eq!(
            session.store.latest_observation(BANKS[0].id, 0).unwrap(),
            None
        );
        session.links[0].accounts.push(AccountSnapshot::default());
        session.update_balances(0, vec![balance(i64::MIN)]);
        assert_eq!(session.total_cents(), None);
    }

    #[test]
    fn provider_round_trip_without_network() {
        struct Fake;
        impl Authorization for Fake {
            fn code(&self, callback: &str) -> Result<String> {
                if callback == "valid" {
                    Ok("code".into())
                } else {
                    Err("invalid")
                }
            }
            fn exchange(self: Box<Self>, code: String) -> Result<Vec<Choice>> {
                assert_eq!(code, "code");
                Ok(vec![Choice {
                    label: "EUR".into(),
                    account: self,
                }])
            }
        }
        impl CashAccount for Fake {
            fn read(&self) -> Result<Balance> {
                balance(123)
            }
        }
        static BANK: Integration = Integration {
            id: "test",
            name: "Test",
            country: "SI",
            icon: &[],
            provider: &momoni_integrations::Provider {
                name: "Test",
                setup_url: "https://example.invalid",
                restore: |_| Ok(Box::new(Fake)),
                start: |_, _| Ok((Box::new(Fake), "https://example.invalid/auth".into())),
            },
        };
        let mut session = Finance::default();
        let job = Job {
            index: 0,
            request: Request::Start(&BANK),
        };
        assert!(matches!(
            session.finish(job.run(Some("fake".into()))),
            Effect::OpenBrowser(_)
        ));
        assert!(session.prepare(0, Some("wrong")).is_none());
        assert!(session.connections()[0].pending());
        let job = session.prepare(0, Some("valid")).unwrap();
        assert!(matches!(
            session.finish(job.run(None)),
            Effect::BalanceUpdated
        ));
        let refresh = session.prepare(0, None).unwrap();
        assert!(!refresh.needs_key());
        session.finish(refresh.run(None));
        assert_eq!(session.total_cents(), Some(123));
        session.clear(0);
        assert_eq!(session.total_cents(), None);
    }
    fn with_choices() -> Finance {
        struct TestAccount(i64);
        impl CashAccount for TestAccount {
            fn read(&self) -> Result<Balance> {
                balance(self.0)
            }
        }
        let mut session = Finance::default();
        let choices = [45, 120]
            .into_iter()
            .map(|value| Choice {
                label: "EUR".into(),
                account: Box::new(TestAccount(value)),
            })
            .collect();
        session.finish(Completion {
            index: 0,
            result: Ok(Step::Choose(choices)),
        });
        session
    }
    #[test]
    fn reads_only_the_selected_account() {
        let mut session = with_choices();
        assert!(session.prepare(0, None).is_none());
        assert_eq!(session.total_cents(), None);
        assert!(session.choose(0, &[2].into()).is_none());
        let job = session.choose(0, &[1].into()).unwrap();
        session.finish(job.run(None));
        assert_eq!(session.total_cents(), Some(120));
        assert!(session.connections()[0].choices().is_empty());
    }

    #[test]
    fn multiple_accounts_are_refreshed_and_cleared_together() {
        let mut session = with_choices();
        assert!(session.choose(0, &Default::default()).is_none());
        let job = session.choose(0, &[0, 1].into()).unwrap();
        session.finish(job.run(None));
        assert_eq!(session.total_cents(), Some(165));
        session.update_balances(0, vec![Err("Offline"), balance(12)]);
        assert_eq!(session.total_cents(), Some(57));
        assert_eq!(session.links[0].accounts[0].error, Some("Offline"));
        assert_eq!(session.links[0].accounts[1].error, None);
        for (slot, value) in [(0, 45), (1, 12)] {
            assert_eq!(
                session
                    .store
                    .latest_observation(BANKS[0].id, slot)
                    .unwrap()
                    .map(|(b, _)| b),
                Some(balance(value).unwrap())
            );
        }
        let job = session.prepare(0, None).unwrap();
        session.finish(job.run(None));
        assert_eq!(session.total_cents(), Some(165));
        session.clear(0);
        assert_eq!(session.total_cents(), None);
        assert_eq!(
            session.store.latest_observation(BANKS[0].id, 1).unwrap(),
            None
        );
    }

    #[test]
    #[ignore = "uses an isolated test item in the macOS login keychain"]
    fn saved_selection_reopens_and_refreshes_without_authorizing() {
        struct Fake(u8);
        impl CashAccount for Fake {
            fn read(&self) -> Result<Balance> {
                balance(self.0.into())
            }
            fn credentials(&self) -> Result<Vec<u8>> {
                Ok(vec![self.0])
            }
        }
        static BANK: &[Integration] = &[Integration {
            id: "fixture-restart-v1",
            name: "Test",
            country: "SI",
            icon: &[],
            provider: &momoni_integrations::Provider {
                name: "Offline test",
                setup_url: "https://example.invalid",
                start: |_, _| panic!("unexpected bank authorization"),
                restore: |data| Ok(Box::new(Fake(data[0]))),
            },
        }];
        let dir = std::env::temp_dir().join(format!(
            "momoni-restart-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut service = Finance::open_with(&dir, BANK).unwrap();
        let choices = [45, 120, 99]
            .into_iter()
            .map(|amount| Choice {
                label: format!("Fixture {amount}"),
                account: Box::new(Fake(amount)),
            })
            .collect();
        service.finish(Completion {
            index: 0,
            result: Ok(Step::Choose(choices)),
        });
        let job = service.choose(0, &[0, 2].into()).unwrap();
        service.finish(job.run(None));
        assert_eq!(service.total_cents(), Some(144));
        service.set_hidden(0, &[false, true]).unwrap();
        drop(service);
        let mut service = Finance::open_with(&dir, BANK).unwrap();
        assert_eq!(service.total_cents(), Some(45));
        service.set_hidden(0, &[false, false]).unwrap();
        assert_eq!(service.total_cents(), Some(144));
        assert!(service.connections()[0].accounts.iter().all(|a| a.cached));
        assert!(
            service.links[0]
                .accounts
                .iter()
                .all(|a| a.updated_at.is_some())
        );
        let mut checks = service.startup_checks();
        assert_eq!(checks.len(), 1);
        assert!(service.startup_checks().is_empty());
        assert_eq!(service.links[0].status(), ConnectionStatus::Checking);
        let refresh = checks.pop().unwrap();
        assert!(!refresh.needs_key());
        assert!(matches!(
            service.finish(refresh.run(None)),
            Effect::BalanceUpdated
        ));
        assert!(!service.connections()[0].accounts.iter().any(|a| a.cached));
        assert_eq!(service.total_cents(), Some(144));
        assert_eq!(service.links[0].status(), ConnectionStatus::Connected);
        service.clear(0);
        drop(service);
        assert!(momoni_storage::keychain::load(BANK[0].id).is_err());
        assert_eq!(Finance::open_with(&dir, BANK).unwrap().total_cents(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
