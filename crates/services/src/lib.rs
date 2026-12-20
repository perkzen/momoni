//! Session state and bank workflows shared by clients. No UI or clipboard access.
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
    pub error: Option<&'static str>,
}

impl Connection {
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
        let mut amounts = self
            .links
            .iter()
            .flat_map(|link| &link.accounts)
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
            Ok(Step::Read(handles, results)) => {
                if link.accounts.is_empty() {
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
                self.store
                    .record(BANKS[index].id, slot as u32, &balance)
                    .map_err(|_| "Could not save balance.")?;
                Ok(balance)
            }) {
                Ok(balance) => {
                    snapshot.balance = Some(balance);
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
        session.update_balances(0, vec![Err("Offline")]);
        assert_eq!(session.total_cents(), Some(200));
        assert_eq!(session.connections()[0].message, Some("Offline"));
        session.clear(0);
        assert_eq!(session.total_cents(), Some(-100));
        assert_eq!(session.store.latest(BANKS[0].id, 0).unwrap(), None);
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
                session.store.latest(BANKS[0].id, slot).unwrap(),
                Some(balance(value).unwrap())
            );
        }
        let job = session.prepare(0, None).unwrap();
        session.finish(job.run(None));
        assert_eq!(session.total_cents(), Some(165));
        session.clear(0);
        assert_eq!(session.total_cents(), None);
        assert_eq!(session.store.latest(BANKS[0].id, 1).unwrap(), None);
    }
}
