//! Session state and bank workflows shared by clients. No UI or clipboard access.
use momoni_core::Balance;
pub use momoni_integrations::BANKS;
use momoni_integrations::{Authorization, CashAccount, Choice, Integration};
use momoni_storage::Store;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
pub struct Connection {
    choices: Vec<Choice>,
    pending: Option<Box<dyn Authorization>>,
    account: Option<Box<dyn CashAccount>>,
    pub balance: Option<Balance>,
    pub busy: bool,
    pub message: Option<&'static str>,
}

impl Connection {
    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn linked(&self) -> bool {
        self.account.is_some()
    }
}

pub struct Finance {
    links: [Connection; BANKS.len()],
    store: Store,
}

pub enum Effect {
    OpenBrowser(String),
    BalanceUpdated,
    None,
}

enum Request {
    Start(&'static Integration),
    Exchange(Box<dyn Authorization>, String),
    Refresh(Box<dyn CashAccount>),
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
    Read(Box<dyn CashAccount>, Result<Balance>),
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
        let account = match self.request {
            Request::Start(bank) => {
                let Some(path) = key else {
                    return Ok(Step::Cancel);
                };
                let (pending, url) = (bank.provider.start)(&path, bank)?;
                return Ok(Step::Open(pending, url));
            }
            Request::Exchange(pending, code) => {
                let mut choices = pending.exchange(code)?;
                if choices.len() > 1 {
                    return Ok(Step::Choose(choices));
                }
                choices.pop().ok_or("No accounts shared.")?.account
            }
            Request::Refresh(account) => account,
        };
        let balance = account.read();
        Ok(Step::Read(account, balance))
    }
}

impl Default for Finance {
    fn default() -> Self {
        Self {
            links: std::array::from_fn(|_| Connection::default()),
            store: Store::session().expect("initialize session database"),
        }
    }
}

impl Finance {
    pub fn connections(&self) -> &[Connection] {
        &self.links
    }

    pub fn total_cents(&self) -> Option<i64> {
        let mut balances = self
            .links
            .iter()
            .filter_map(|link| link.balance.as_ref().map(|b| b.cents));
        let first = balances.next()?;
        balances.try_fold(first, i64::checked_add)
    }

    pub fn clear(&mut self, index: usize) {
        let Some(link) = self.links.get_mut(index) else {
            return;
        };
        if link.busy {
            return;
        }
        match self.store.clear(BANKS[index].id) {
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

    pub fn choose(&mut self, index: usize, choice: usize) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        if link.busy || choice >= link.choices.len() {
            return None;
        }
        link.account = Some(link.choices.swap_remove(choice).account);
        link.choices.clear();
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
        } else if let Some(account) = link.account.take() {
            Request::Refresh(account)
        } else {
            Request::Start(&BANKS[index])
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
            Ok(Step::Read(account, result)) => {
                link.account = Some(account);
                return self.update_balance(index, result);
            }
            Ok(Step::Cancel) => (),
            Err(message) => link.message = Some(message),
        }
        Effect::None
    }

    fn update_balance(&mut self, index: usize, result: Result<Balance>) -> Effect {
        let link = &mut self.links[index];
        match result.and_then(|balance| {
            self.store
                .record(BANKS[index].id, &balance)
                .map_err(|_| "Could not save balance.")?;
            Ok(balance)
        }) {
            Ok(balance) => {
                link.balance = Some(balance);
                link.message = None;
                Effect::BalanceUpdated
            }
            Err(message) => {
                link.message = Some(message);
                Effect::None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        session.update_balance(0, balance(300));
        session.update_balance(1, balance(-100));
        session.update_balance(0, Err("Offline"));
        assert_eq!(session.total_cents(), Some(200));
        assert_eq!(session.connections()[0].message, Some("Offline"));
        session.clear(0);
        assert_eq!(session.total_cents(), Some(-100));
        assert_eq!(session.store.latest(BANKS[0].id).unwrap(), None);
        session.update_balance(0, balance(i64::MIN));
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
    #[test]
    fn reads_only_the_selected_account() {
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
        assert!(session.prepare(0, None).is_none());
        assert_eq!(session.total_cents(), None);
        assert!(session.choose(0, 2).is_none());
        let job = session.choose(0, 1).unwrap();
        session.finish(job.run(None));
        assert_eq!(session.total_cents(), Some(120));
        assert!(session.connections()[0].choices().is_empty());
    }
}
