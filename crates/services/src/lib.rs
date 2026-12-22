//! Session state and bank workflows shared by clients. No UI or clipboard access.
pub mod investments;
pub mod lock;
mod session;
use chrono::{Days, NaiveDate};
use momoni_core::Balance;
use momoni_integrations::{Authorization, Choice, Integration};
pub use momoni_integrations::{
    BANKS, eodhd::SETUP_URL as PRICES_URL, trade_republic::Login as TradeLogin,
};
use momoni_storage::{ReadError, Store};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

type Result<T> = std::result::Result<T, &'static str>;

const ASSISTANTS: &str = "assistants";
const TRADE_REPUBLIC: &str = "trade-republic";

#[derive(Default)]
pub struct Connection {
    choices: Vec<Choice>,
    pending: Option<Box<dyn Authorization>>,
    handles: Vec<Choice>,
    pub accounts: Vec<AccountSnapshot>,
    pub busy: bool,
    pub transactions_enabled: bool,
    pub message: Option<&'static str>,
    /// When the bank last answered.
    checked_at: Option<i64>,
    /// A direct sign-in ended. Only the owner can start a new one.
    signed_out: bool,
}

/// Many banks answer four automatic requests per day.
const EVERY: i64 = 6 * 3600;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Default)]
pub struct AccountSnapshot {
    pub label: String,
    identity: Option<String>,
    rules: std::collections::BTreeMap<(String, bool), String>,
    pub activity: Vec<momoni_core::Activity>,
    pub balance: Option<Balance>,
    pub cached: bool,
    pub updated_at: Option<i64>,
    pub hidden: bool,
    pub error: Option<&'static str>,
    /// The balance was read without its transactions, so the two disagree.
    detached: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ConnectionStatus {
    Checking,
    Connected,
    Reconnect,
    /// The bank takes no more requests for now.
    Limited,
    Error,
}

impl Connection {
    pub fn status(&self) -> ConnectionStatus {
        if self.busy {
            return ConnectionStatus::Checking;
        }
        if self.signed_out
            || self.handles.iter().any(|h| h.account.expired())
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
        if self.limited() {
            return ConnectionStatus::Limited;
        }
        if self.message.is_some() || self.accounts.iter().any(|a| a.error.is_some()) {
            return ConnectionStatus::Error;
        }
        if self.accounts.iter().any(|a| a.cached) {
            return ConnectionStatus::Checking;
        }
        ConnectionStatus::Connected
    }

    fn limited(&self) -> bool {
        self.message == Some(momoni_integrations::LIMITED)
    }

    /// Momoni may ask the bank again on its own.
    fn due(&self) -> bool {
        self.checked_at
            .is_none_or(|at| !(at..at + EVERY).contains(&now()))
    }

    /// When Momoni asks the bank again on its own.
    pub fn next_check(&self) -> Option<i64> {
        Some(self.checked_at? + EVERY)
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
    assistants: bool,
    investments: investments::Investments,
    activity_revision: u64,
}

pub enum Effect {
    OpenBrowser(String),
    BalanceUpdated,
    None,
}

enum Request {
    /// The label of the account that this signs in to again, if any.
    Direct(TradeLogin, Vec<String>),
    Start(&'static Integration),
    Exchange(Box<dyn Authorization>, String, Vec<String>),
    Restore(&'static Integration, Vec<String>),
    Refresh(Vec<Choice>),
}

pub struct Job {
    index: usize,
    request: Request,
    /// The owner asked for this, so it does not count as automatic.
    present: bool,
}
pub struct Completion {
    index: usize,
    result: Result<Step>,
}
enum Step {
    Choose(Vec<Choice>),
    Open(Box<dyn Authorization>, String),
    Read(Vec<Choice>, Vec<Result<Balance>>),
    Renewed(Vec<Choice>, Vec<Result<Balance>>),
    Cancel,
}

// Session UIDs can change on reauthorization. Restore the user's existing slot
// order only when the displayed account labels match unambiguously.
fn align_accounts(mut shared: Vec<Choice>, labels: &[String]) -> Result<Vec<Choice>> {
    let error = "Approve the same accounts as before. Saved accounts were kept.";
    labels
        .iter()
        .map(|label| {
            let (_, suffix) = label.split_once("•••• ").ok_or(error)?;
            if suffix.len() != 4
                || shared
                    .iter()
                    .filter(|c| c.label.contains(&format!("•••• {suffix}")))
                    .count()
                    != 1
            {
                return Err(error);
            }
            let i = shared.iter().position(|c| &c.label == label).ok_or(error)?;
            Ok(shared.remove(i))
        })
        .collect()
}

impl Job {
    /// The owner has to approve this on their phone.
    pub fn direct_login(&self) -> bool {
        matches!(self.request, Request::Direct(..))
    }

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
        let present = self.present;
        let renewal = matches!(&self.request,
            Request::Exchange(_, _, labels) | Request::Direct(_, labels) if !labels.is_empty());
        let mut accounts = match self.request {
            Request::Direct(login, _) => vec![login.authorize()?],
            Request::Start(bank) => {
                let Some(path) = key else {
                    return Ok(Step::Cancel);
                };
                let (pending, url) = (bank.provider.start)(&path, bank)?;
                return Ok(Step::Open(pending, url));
            }
            Request::Exchange(pending, code, labels) => {
                let choices = pending.exchange(code)?;
                if !labels.is_empty() {
                    align_accounts(choices, &labels)?
                } else {
                    if choices.len() > 1 {
                        return Ok(Step::Choose(choices));
                    }
                    if choices.is_empty() {
                        return Err("No accounts shared.");
                    }
                    choices
                }
            }
            Request::Restore(bank, labels) => session::restore(bank, &labels)?,
            Request::Refresh(account) => account,
        };
        let results = accounts
            .iter_mut()
            .map(|choice| choice.account.read(present))
            .collect();
        if renewal {
            Ok(Step::Renewed(accounts, results))
        } else {
            Ok(Step::Read(accounts, results))
        }
    }
}

impl Default for Finance {
    fn default() -> Self {
        Self {
            banks: BANKS,
            links: BANKS.iter().map(|_| Connection::default()).collect(),
            persistent: false,
            assistants: false,
            investments: Default::default(),
            activity_revision: 0,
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
        let links = Self::restore(&store, banks).map_err(|_| error)?;
        let assistants = store.setting(ASSISTANTS).map_err(|_| error)?;
        let investments = investments::Investments::load(&store).map_err(|_| error)?;
        let mut finance = Self {
            banks,
            links,
            store,
            persistent: true,
            assistants,
            investments,
            activity_revision: 0,
        };
        finance.detect_inr();
        Ok(finance)
    }

    /// What an assistant may see: a copy of the saved accounts, without a
    /// connection to the database, Keychain or any bank. Refused until the
    /// owner allows it in Settings.
    pub fn shared(dir: &std::path::Path) -> Result<Self> {
        struct Refused(&'static str);
        impl From<ReadError> for Refused {
            fn from(error: ReadError) -> Self {
                Self(match error {
                    ReadError::Missing => {
                        "Momoni has no saved data yet. Open Momoni and connect a bank."
                    }
                    ReadError::OtherVersion => {
                        "Momoni was updated. Open Momoni once, then restart this assistant."
                    }
                    ReadError::Failed => {
                        "Could not read Momoni’s database. Open Momoni and try again."
                    }
                })
            }
        }
        Store::snapshot(dir, |store| {
            let failed = |_| Refused::from(ReadError::Failed);
            if !store.setting(ASSISTANTS).map_err(failed)? {
                return Err(Refused(
                    "Assistant access is off. Turn it on in Momoni, under Settings.",
                ));
            }
            Ok(Self {
                links: Self::restore(store, BANKS).map_err(failed)?,
                assistants: true,
                ..Self::default()
            })
        })
        .map_err(|Refused(reason)| reason)
    }

    pub fn assistants(&self) -> bool {
        self.assistants
    }

    pub fn set_assistants(&mut self, on: bool) -> Result<()> {
        self.store
            .set_setting(ASSISTANTS, on)
            .map_err(|_| "Could not save your changes.")?;
        self.assistants = on;
        Ok(())
    }

    fn restore(
        store: &Store,
        banks: &'static [Integration],
    ) -> std::result::Result<Vec<Connection>, momoni_storage::Error> {
        let mut links: Vec<_> = banks.iter().map(|_| Connection::default()).collect();
        for (link, bank) in links.iter_mut().zip(banks) {
            if let Some(check) = store.check(bank.id)? {
                link.checked_at = Some(check.at);
                link.transactions_enabled = check.transactions;
                link.message = check.limited.then_some(momoni_integrations::LIMITED);
            }
            let cached = link.due() || link.limited();
            for (slot, (label, hidden)) in store.selections(bank.id)?.into_iter().enumerate() {
                let (balance, updated_at) = store.latest_observation(bank.id, slot as u32)?.unzip();
                link.accounts.push(AccountSnapshot {
                    label,
                    identity: store.identity(bank.id, slot as u32)?,
                    rules: store.rules(bank.id, slot as u32)?,
                    activity: store.activity(bank.id, slot as u32)?,
                    balance,
                    updated_at,
                    error: None,
                    cached,
                    hidden,
                    detached: false,
                });
            }
        }
        Ok(links)
    }

    /// Only check restored accounts that were not checked lately. Startup must
    /// never start a consent flow.
    pub fn startup_checks(&mut self) -> Vec<Job> {
        let mut jobs = Vec::new();
        for index in 0..self.links.len() {
            let link = &self.links[index];
            if link.linked() && link.handles.is_empty() && !link.pending() && link.due() {
                jobs.extend(self.automatic(index))
            }
        }
        jobs
    }

    fn automatic(&mut self, index: usize) -> Option<Job> {
        let job = self.prepare(index, None)?;
        Some(Job {
            present: false,
            ..job
        })
    }

    /// Banks that were not checked for a while.
    pub fn scheduled_banks(&mut self) -> Vec<Job> {
        (0..self.links.len())
            .filter_map(|index| {
                let link = &self.links[index];
                if !link.linked()
                    || !link.due()
                    || link.pending()
                    || link.busy
                    || link.status() == ConnectionStatus::Reconnect
                {
                    return None;
                }
                self.automatic(index)
            })
            .collect()
    }

    pub fn connections(&self) -> &[Connection] {
        &self.links
    }

    /// Valid for the lifetime of this Finance instance. Clients can reuse
    /// derived reports until the visible entries or their categories change.
    pub fn activity_revision(&self) -> u64 {
        self.activity_revision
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
        self.activity_revision += 1;
        Ok(())
    }

    // OTP and Revolut can book opposite sides of a card top-up on different days.
    fn matched_top_up(&self, bank: usize, debit: &momoni_core::Activity) -> bool {
        if self.banks[bank].id != "otp"
            || !debit.settled
            || debit.cents >= 0
            || !debit.title.to_ascii_lowercase().starts_with("revolut**")
        {
            return false;
        }
        let mut credits = self
            .links
            .iter()
            .enumerate()
            .filter(|(i, _)| self.banks[*i].id == "revolut")
            .flat_map(|(_, link)| &link.accounts)
            .flat_map(|account| &account.activity)
            .filter(|credit| {
                credit.settled
                    && credit.cents.checked_neg() == Some(debit.cents)
                    && credit.timestamp.abs_diff(debit.timestamp) <= 3 * 86400
                    && momoni_core::merchant::display(&credit.title) == "Apple Pay top-up"
            });
        let Some(credit) = credits.next() else {
            return false;
        };
        if credits.next().is_some() {
            return false;
        }
        // Ambiguous pairs remain visible for manual categorization.
        self.links[bank]
            .accounts
            .iter()
            .flat_map(|account| &account.activity)
            .filter(|row| {
                row.settled
                    && row.cents == debit.cents
                    && row.timestamp.abs_diff(credit.timestamp) <= 3 * 86400
                    && row.title.to_ascii_lowercase().starts_with("revolut**")
            })
            .take(2)
            .count()
            == 1
    }

    /// Both ends of a transfer between the user's own accounts, if known.
    fn route<'a>(
        &'a self,
        bank: usize,
        row: &'a momoni_core::Activity,
        owned: &HashMap<&str, usize>,
        own_name: bool,
    ) -> Option<momoni_core::insights::Route<'a>> {
        let here = self.banks[bank].id;
        let title = row.title.trim().to_lowercase();
        let other = if investments::is_inr(row) {
            momoni_core::investments::INR
        } else if let Some(&index) = row.counterparty.as_deref().and_then(|id| owned.get(id)) {
            self.banks[index].id
        } else if let (true, Some(id)) = (own_name, row.counterparty_bank.as_deref()) {
            id
        } else if let Some(id) = ["trade-republic", "revolut"].into_iter().find(|id| {
            // Revolut names its pockets, and a matched card top-up names the wallet.
            momoni_core::merchant::identify(&title).is_some_and(|m| m.logo == *id)
        }) {
            id
        } else if title.starts_with("to eur ") || title.starts_with("from eur ") {
            here
        } else if momoni_core::merchant::display(&title) == "Apple Pay top-up"
            && self.links.iter().enumerate().any(|(i, link)| {
                self.banks[i].id == "otp"
                    && link.accounts.iter().flat_map(|a| &a.activity).any(|debit| {
                        debit.cents.checked_neg() == Some(row.cents)
                            && debit.timestamp.abs_diff(row.timestamp) <= 3 * 86400
                            && self.matched_top_up(i, debit)
                    })
            })
        {
            "otp"
        } else {
            return None;
        };
        let (from, to) = if row.cents < 0 {
            (here, other)
        } else {
            (other, here)
        };
        Some(momoni_core::insights::Route { from, to })
    }

    pub fn entries(&self) -> Vec<momoni_core::insights::Entry<'_>> {
        use momoni_core::insights::{Entry, classify, key, name_key};
        let owned: HashMap<&str, usize> = self
            .links
            .iter()
            .enumerate()
            .flat_map(|(i, l)| l.accounts.iter().map(move |a| (i, a)))
            .filter_map(|(i, a)| Some((a.identity.as_deref()?, i)))
            .collect();
        let ids = owned.keys().copied().collect();
        // Transfers between linked accounts carry the holder's name. The same
        // name on an unlinked account is still the user's own money.
        let names: HashSet<Vec<String>> = self
            .links
            .iter()
            .flat_map(|l| &l.accounts)
            .flat_map(|a| &a.activity)
            .filter(|row| {
                row.counterparty
                    .as_deref()
                    .is_some_and(|id| owned.contains_key(id))
            })
            .filter_map(|row| name_key(&row.title))
            .collect();
        let mut out = vec![];
        for (bank, link) in self.links.iter().enumerate() {
            for (slot, a) in link.accounts.iter().enumerate().filter(|(_, a)| !a.hidden) {
                for row in &a.activity {
                    let Some(date) = momoni_core::insights::booking_date(row) else {
                        continue;
                    };
                    let own_name = name_key(&row.title).is_some_and(|name| names.contains(&name));
                    let category = a
                        .rules
                        .get(&(key(&row.title), row.cents < 0))
                        .map(String::as_str)
                        .unwrap_or_else(|| {
                            if own_name
                                || investments::is_inr(row)
                                || self.matched_top_up(bank, row)
                            {
                                "Transfer"
                            } else {
                                classify(row, &ids)
                            }
                        });
                    let route = (category == "Transfer")
                        .then(|| self.route(bank, row, &owned, own_name))
                        .flatten();
                    out.push(Entry {
                        bank,
                        slot,
                        label: &a.label,
                        row,
                        date,
                        category,
                        route,
                    });
                }
            }
        }
        out.sort_by_key(|e| std::cmp::Reverse(e.date));
        out
    }

    pub fn categorize(
        &mut self,
        bank: usize,
        slot: usize,
        title: &str,
        debit: bool,
        category: Option<&str>,
    ) -> Result<()> {
        let a = self
            .links
            .get_mut(bank)
            .and_then(|l| l.accounts.get_mut(slot))
            .ok_or("Account unavailable.")?;
        if category.is_some_and(|c| !momoni_core::insights::CATEGORIES.contains(&c)) {
            return Err("Unknown category.");
        }
        let name = momoni_core::insights::key(title);
        self.store
            .set_rule(self.banks[bank].id, slot as u32, &name, debit, category)
            .map_err(|_| "Could not save the category.")?;
        if let Some(c) = category {
            a.rules.insert((name, debit), c.into());
        } else {
            a.rules.remove(&(name, debit));
        }
        self.activity_revision += 1;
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

    /// Total cash at the end of each day, oldest first and ending on `today`.
    /// Walks back from the current balances through booked activity, so money
    /// still pending is not placed on its real day. None when any visible
    /// account cannot be walked back.
    pub fn cash_history(&self, today: NaiveDate) -> Option<Vec<(NaiveDate, i64)>> {
        let mut total = self.total_cents()?;
        let mut start = today - Days::new(89);
        let mut moved: HashMap<NaiveDate, i64> = HashMap::new();
        for (bank, link) in self.links.iter().enumerate() {
            let complete =
                link.transactions_enabled || matches!(self.banks[bank].id, "otp" | "revolut");
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                if !complete || account.detached {
                    return None;
                }
                let mut first = None;
                for row in account.activity.iter().filter(|a| a.settled) {
                    let date = momoni_core::insights::booking_date(row)?.min(today);
                    first = Some(first.map_or(date, |d: NaiveDate| d.min(date)));
                    let sum = moved.entry(date).or_default();
                    *sum = sum.checked_add(row.cents)?;
                }
                // A bank may return less than 90 days, which looks the same as
                // a quiet account. Only cover days every account can prove.
                start = start.max(first?);
            }
        }
        let mut days = vec![(today, total)];
        for date in start
            .iter_days()
            .take_while(|d| *d < today)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            total = total.checked_sub(moved.get(&date.succ_opt()?).copied().unwrap_or(0))?;
            days.push((date, total));
        }
        days.reverse();
        Some(days)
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
            Ok(()) => {
                *link = Connection::default();
                self.activity_revision += 1;
            }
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

    /// This bank uses Momoni's own sign-in, not Enable Banking.
    pub fn direct(&self, index: usize) -> bool {
        self.links.get(index).is_some_and(|link| {
            self.banks[index].id == TRADE_REPUBLIC && link.linked() && link.transactions_enabled
        })
    }

    /// The phone number of the last direct sign-in.
    pub fn direct_phone(&self, index: usize) -> Option<String> {
        if !self.persistent || !self.direct(index) {
            return None;
        }
        session::phone(self.banks[index].id)
    }

    /// Sign in to Trade Republic itself, for the first time or again.
    pub fn trade_login(&mut self, index: usize, login: Result<TradeLogin>) -> Option<Job> {
        let direct = self.direct(index);
        let link = self.links.get_mut(index)?;
        if self.banks[index].id != TRADE_REPUBLIC
            || link.busy
            || link.pending()
            || !link.choices.is_empty()
            || (link.linked() && !direct)
        {
            return None;
        }
        match login {
            Err(error) => {
                link.message = Some(error);
                None
            }
            Ok(login) => {
                link.busy = true;
                link.message = None;
                let labels = link.accounts.iter().map(|a| a.label.clone()).collect();
                Some(Job {
                    index,
                    request: Request::Direct(login, labels),
                    present: true,
                })
            }
        }
    }

    pub fn upgrade_transactions(&mut self, index: usize) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        let bank = &self.banks[index];
        if !matches!(bank.id, "otp" | "revolut") || !link.linked() || link.busy || link.pending() {
            return None;
        }
        link.busy = true;
        link.message = None;
        Some(Job {
            index,
            request: Request::Start(bank),
            present: true,
        })
    }

    pub fn cancel_authorization(&mut self, index: usize) {
        if let Some(link) = self.links.get_mut(index)
            && !link.busy
        {
            link.pending = None;
            link.choices.clear();
            link.message = None;
        }
    }

    pub fn prepare(&mut self, index: usize, callback: Option<&str>) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        if link.busy || !link.choices.is_empty() {
            return None;
        }
        link.message = None;
        let request = if let Some(pending) = link.pending.take() {
            match pending.code(callback.unwrap_or_default()) {
                Ok(code) => Request::Exchange(
                    pending,
                    code,
                    link.accounts.iter().map(|a| a.label.clone()).collect(),
                ),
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
        Some(Job {
            index,
            request,
            present: true,
        })
    }

    pub fn finish(&mut self, completion: Completion) -> Effect {
        let index = completion.index;
        let link = &mut self.links[index];
        link.busy = false;
        let renewal = matches!(&completion.result, Ok(Step::Renewed(..)));
        match completion.result {
            Ok(Step::Choose(choices)) => link.choices = choices,
            Ok(Step::Open(pending, url)) => {
                link.pending = Some(pending);
                return Effect::OpenBrowser(url);
            }
            Ok(Step::Read(handles, results) | Step::Renewed(handles, results)) => {
                let enabled = handles.iter().all(|h| h.account.transaction_access());
                if renewal
                    && handles.iter().zip(&link.accounts).any(|(h, a)| {
                        a.identity
                            .as_deref()
                            .is_some_and(|old| Some(old) != h.account.identity_hash())
                    })
                {
                    link.message = Some("The approved accounts changed. Previous history kept.");
                    return Effect::None;
                }
                if renewal && self.persistent {
                    if let Err(e) = session::save(self.banks[index].id, &handles) {
                        link.message = Some(e);
                        return Effect::None;
                    }
                }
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
                    // Remembered even when the first answer fails, so that the
                    // owner can sign in again after a restart.
                    if handles.iter().any(|h| h.account.renews_itself()) {
                        let check = momoni_storage::Check {
                            at: 0,
                            limited: false,
                            transactions: true,
                        };
                        if self.store.set_check(self.banks[index].id, check).is_err() {
                            link.message = Some("Could not save your selection. Try again.");
                        }
                    }
                }
                link.transactions_enabled = enabled;
                link.signed_out = results
                    .iter()
                    .any(|r| r.as_ref().err() == Some(&momoni_integrations::SIGNED_OUT));
                let unsaved = self.persistent
                    && !link.signed_out
                    && handles.iter().any(|h| h.account.renews_itself());
                let unsaved = unsaved
                    .then(|| session::save(self.banks[index].id, &handles).err())
                    .flatten();
                link.handles = handles;
                let effect = self.update_balances(index, results);
                if let (Some(error), link) = (unsaved, &mut self.links[index]) {
                    link.message = link.message.or(Some(error));
                }
                self.remember_check(index);
                return effect;
            }
            Ok(Step::Cancel) => (),
            Err(message) => {
                link.signed_out |= message == momoni_integrations::SIGNED_OUT;
                link.message = Some(message);
                link.checked_at = Some(now());
            }
        }
        Effect::None
    }

    /// An answer or a limit counts across restarts. Another failure only waits
    /// until the next launch, and an unreachable service did not count at all.
    fn remember_check(&mut self, index: usize) {
        let link = &mut self.links[index];
        if link.message.is_some_and(|m| {
            [
                momoni_integrations::OFFLINE,
                momoni_integrations::trade_republic::OFFLINE,
            ]
            .contains(&m)
        }) {
            return;
        }
        let at = now();
        link.checked_at = Some(at);
        if link.message.is_none() || link.limited() {
            let check = momoni_storage::Check {
                at,
                limited: link.limited(),
                transactions: link.transactions_enabled,
            };
            if self.store.set_check(self.banks[index].id, check).is_err() {
                link.message = Some("Could not save balance.");
            }
        }
    }

    fn update_balances(&mut self, index: usize, results: Vec<Result<Balance>>) -> Effect {
        // A partial refresh can change history or an account identity even
        // when a later balance write fails.
        self.activity_revision += 1;
        let link = &mut self.links[index];
        let mut updated = false;
        for (slot, (snapshot, result)) in link.accounts.iter_mut().zip(results).enumerate() {
            match result.and_then(|balance| {
                if let Some(id) = link
                    .handles
                    .get(slot)
                    .and_then(|h| h.account.identity_hash())
                {
                    self.store
                        .set_identity(self.banks[index].id, slot as u32, id)
                        .map_err(|_| "Could not save account match.")?;
                    snapshot.identity = Some(id.to_owned());
                }
                let rows = link.handles.get(slot).and_then(|h| h.account.activity());
                if let Some(rows) = rows {
                    self.store
                        .replace_activity(self.banks[index].id, slot as u32, rows)
                        .map_err(|_| "Could not save recent activity.")?;
                    snapshot.activity = rows.to_vec();
                }
                let observed_at = self
                    .store
                    .record(self.banks[index].id, slot as u32, &balance)
                    .map_err(|_| "Could not save balance.")?;
                snapshot.detached = rows.is_none();
                Ok((balance, observed_at))
            }) {
                Ok((balance, observed_at)) => {
                    snapshot.updated_at = Some(observed_at);
                    snapshot.balance = Some(balance);
                    snapshot.cached = false;
                    snapshot.error = link
                        .handles
                        .get(slot)
                        .and_then(|h| h.account.activity_error());
                    if let Some(error) = snapshot.error {
                        link.message = Some(error);
                    }
                    updated = true;
                }
                Err(message) => {
                    snapshot.error = Some(message);
                    link.message = Some(message);
                }
            }
        }
        self.detect_inr();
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
    fn activity_revision_tracks_edits_visibility_refreshes_and_disconnects() {
        let mut f = Finance::default();
        f.links[0].accounts.push(AccountSnapshot::default());
        let previous = f.activity_revision();
        assert!(f.categorize(0, 0, "Test", true, Some("Missing")).is_err());
        assert_eq!(f.activity_revision(), previous);
        f.categorize(0, 0, "Test", true, Some("Dining")).unwrap();
        let edited = f.activity_revision();
        assert_ne!(edited, previous);
        f.set_hidden(0, &[true]).unwrap();
        let hidden = f.activity_revision();
        assert_ne!(hidden, edited);
        f.update_balances(0, vec![balance(50)]);
        let refreshed = f.activity_revision();
        assert_ne!(refreshed, hidden);
        f.clear(0);
        assert_ne!(f.activity_revision(), refreshed);
    }

    #[test]
    fn cash_history_walks_back_from_the_current_total() {
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let row = |date: &str, cents, settled| momoni_core::Activity {
            title: "Trade Republic".into(),
            timestamp: day(date)
                .and_hms_opt(23, 30, 0)
                .unwrap()
                .and_utc()
                .timestamp(),
            cents,
            settled,
            ..Default::default()
        };
        let account = |cents, activity| AccountSnapshot {
            balance: Some(Balance {
                cents,
                kind: "Booked".into(),
            }),
            activity,
            ..Default::default()
        };
        let mut f = Finance::default();
        let bank = |id: &str| BANKS.iter().position(|b| b.id == id).unwrap();
        let (otp, revolut, trade) = (bank("otp"), bank("revolut"), bank("trade-republic"));
        let today = day("2026-03-10");
        assert_eq!(f.cash_history(today), None);
        f.links[otp].accounts.push(account(
            700,
            vec![
                row("2026-03-10", -50, true),
                row("2026-03-09", -900, false),
                row("2026-03-08", -200, true),
                row("2026-03-06", 1000, true),
                row("2026-01-02", 10, true),
            ],
        ));
        // The other side of the 200 transfer. Its history starts on 5 March.
        f.links[revolut].accounts.push(account(
            300,
            vec![row("2026-03-08", 200, true), row("2026-03-05", 40, true)],
        ));
        let expected = [
            ("2026-03-05", 50),
            ("2026-03-06", 1050),
            ("2026-03-07", 1050),
            ("2026-03-08", 1050),
            ("2026-03-09", 1050),
            ("2026-03-10", 1000),
        ]
        .map(|(date, cents)| (day(date), cents))
        .to_vec();
        assert_eq!(f.cash_history(today), Some(expected));
        assert_eq!(f.total_cents(), Some(1000));

        // Hidden accounts neither count nor shorten the range.
        f.set_hidden(revolut, &[true]).unwrap();
        let alone = f.cash_history(today).unwrap();
        assert_eq!(alone[0], (day("2026-01-02"), -50));
        assert_eq!(alone.last(), Some(&(today, 700)));

        // A balance newer than its transactions cannot be walked back.
        f.update_balances(otp, vec![balance(900)]);
        assert_eq!(f.cash_history(today), None);
        f.links[otp].accounts[0].detached = false;
        assert!(f.cash_history(today).is_some());
        f.links[trade]
            .accounts
            .push(account(5, vec![row("2026-01-01", 5, true)]));
        assert_eq!(f.cash_history(today), None);
        f.links[trade].accounts.clear();
        f.links[otp].accounts[0].balance = None;
        assert_eq!(f.cash_history(today), None);
    }

    #[test]
    fn card_top_up_excludes_both_sides_from_totals() {
        let mut f = Finance::default();
        for (bank, title, cents, time) in [
            ("otp", "Revolut**1234*", -100, 2 * 86400),
            ("revolut", "Apple Pay Top-Up by *5678", 100, 1),
        ] {
            let i = f.banks.iter().position(|b| b.id == bank).unwrap();
            f.links[i].accounts.push(AccountSnapshot {
                activity: vec![momoni_core::Activity {
                    title: title.into(),
                    cents,
                    timestamp: time,
                    settled: true,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        let entries = f.entries();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e.category == "Transfer"));
        for e in &entries {
            let route = e.route.unwrap();
            assert_eq!((route.from, route.to), ("otp", "revolut"));
        }
        let i = f.banks.iter().position(|b| b.id == "otp").unwrap();
        let duplicate = f.links[i].accounts[0].activity[0].clone();
        f.links[i].accounts[0].activity.push(duplicate);
        assert_eq!(
            f.entries().iter().filter(|e| e.category == "Bank").count(),
            2
        );
        f.links[i].accounts[0].activity.pop();
        f.links[i].accounts[0].activity[0].cents = -101;
        assert!(f.entries().iter().any(|e| e.category == "Bank"));
    }

    #[test]
    fn own_transfers_name_both_banks_only_with_proof() {
        let mut f = Finance::default();
        let row = |cents, account: &str, bank: Option<&str>| momoni_core::Activity {
            title: if cents < 0 { "Ana Novak" } else { "NOVAK ANA" }.into(),
            cents,
            settled: true,
            counterparty: Some(account.into()),
            counterparty_bank: bank.map(Into::into),
            ..Default::default()
        };
        for (bank, activity) in [
            (
                "revolut",
                vec![
                    row(-500, "otp-account", None),
                    row(-700, "unlinked", Some("trade-republic")),
                    row(-900, "unknown", None),
                ],
            ),
            ("otp", vec![row(500, "revolut-account", None)]),
        ] {
            let i = f.banks.iter().position(|b| b.id == bank).unwrap();
            f.links[i].accounts.push(AccountSnapshot {
                identity: Some(format!("{bank}-account")),
                activity,
                ..Default::default()
            });
        }
        let ends = |f: &Finance, cents| {
            let entries = f.entries();
            let e = entries.iter().find(|e| e.row.cents == cents).unwrap();
            assert_eq!(e.category, "Transfer");
            e.route.map(|r| (r.from.to_owned(), r.to.to_owned()))
        };
        let pair = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(ends(&f, -500), pair("revolut", "otp"));
        assert_eq!(ends(&f, 500), pair("revolut", "otp"));
        assert_eq!(ends(&f, -700), pair("revolut", "trade-republic"));
        assert_eq!(ends(&f, -900), None);
        // Without a linked transfer the same name is just another person.
        let otp = f.banks.iter().position(|b| b.id == "otp").unwrap();
        f.links[otp].accounts.clear();
        assert!(f.entries().iter().all(|e| e.category == "People"));
    }

    #[test]
    fn a_direct_sign_in_brings_payments_and_can_be_renewed() {
        use momoni_integrations::SIGNED_OUT;
        struct Direct(&'static str, Vec<momoni_core::Activity>);
        impl CashAccount for Direct {
            fn read(&mut self, _: bool) -> Result<Balance> {
                balance(700)
            }
            fn identity_hash(&self) -> Option<&str> {
                Some(self.0)
            }
            fn transaction_access(&self) -> bool {
                true
            }
            fn activity(&self) -> Option<&[momoni_core::Activity]> {
                Some(&self.1)
            }
            fn renews_itself(&self) -> bool {
                true
            }
        }
        let login = || TradeLogin::new("+38640123456", "1234".into());
        let account = |who| {
            let coffee = momoni_core::Activity {
                id: "1".into(),
                timestamp: now(),
                title: "Coffee".into(),
                kind: "Purchase".into(),
                cents: -120,
                settled: true,
                ..Default::default()
            };
            vec![Choice {
                label: "Personal".into(),
                account: Box::new(Direct(who, vec![coffee])),
            }]
        };
        let mut f = Finance::default();
        let index = BANKS.iter().position(|b| b.id == TRADE_REPUBLIC).unwrap();
        assert!(f.trade_login(0, login()).is_none(), "only Trade Republic");
        assert!(f.trade_login(index, Err("No number")).is_none());
        assert_eq!(f.links[index].message, Some("No number"));
        assert!(f.trade_login(index, login()).unwrap().direct_login());
        assert!(f.trade_login(index, login()).is_none(), "one at a time");

        // The first answer fails, but the connection is remembered.
        let failed = Step::Read(account("me"), vec![Err("New format")]);
        f.finish(Completion {
            index,
            result: Ok(failed),
        });
        assert!(f.direct(index) && f.entries().is_empty());
        let check = f.store.check(TRADE_REPUBLIC).unwrap().unwrap();
        assert!(check.transactions && check.at == 0);

        let job = f.prepare(index, None).unwrap();
        f.finish(job.run(None));
        assert_eq!(f.links[index].status(), ConnectionStatus::Connected);
        assert_eq!((f.entries().len(), f.total_cents()), (1, Some(700)));
        assert!(f.scheduled_banks().is_empty(), "asked a moment ago");

        // Only an unreachable service may be asked again before six hours.
        use momoni_integrations::trade_republic::{CUT_OFF, OFFLINE};
        for (error, again) in [(CUT_OFF, 0), (OFFLINE, 1)] {
            f.links[index].checked_at = None;
            let handles = std::mem::take(&mut f.links[index].handles);
            f.finish(Completion {
                index,
                result: Ok(Step::Read(handles, vec![Err(error)])),
            });
            assert_eq!(f.scheduled_banks().len(), again, "{error}");
        }
        f.finish(Completion {
            index,
            result: Ok(Step::Read(account("me"), vec![balance(700)])),
        });

        // The session ends. Nothing is lost, and nothing is asked on its own.
        let handles = std::mem::take(&mut f.links[index].handles);
        f.finish(Completion {
            index,
            result: Ok(Step::Read(handles, vec![Err(SIGNED_OUT)])),
        });
        f.links[index].checked_at = None;
        assert_eq!(f.links[index].status(), ConnectionStatus::Reconnect);
        assert_eq!((f.entries().len(), f.total_cents()), (1, Some(700)));
        assert!(f.scheduled_banks().is_empty());
        assert!(f.trade_login(index, Err("No number")).is_none());
        assert_eq!(f.links[index].status(), ConnectionStatus::Reconnect);

        // Somebody else signs in, then the owner.
        for (who, status) in [
            ("other", ConnectionStatus::Reconnect),
            ("me", ConnectionStatus::Connected),
        ] {
            let job = f.trade_login(index, login()).unwrap();
            assert!(matches!(&job.request, Request::Direct(_, l) if l == &["Personal"]));
            f.finish(Completion {
                index,
                result: Ok(Step::Renewed(account(who), vec![balance(900)])),
            });
            assert_eq!(f.links[index].status(), status);
        }
        assert_eq!((f.entries().len(), f.total_cents()), (1, Some(900)));

        // A balance through Enable Banking has to be disconnected first.
        f.clear(index);
        assert!(!f.direct(index) && f.entries().is_empty());
        f.links[index].accounts.push(AccountSnapshot::default());
        assert!(f.trade_login(index, login()).is_none());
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
    fn reopening_the_app_does_not_ask_the_bank_again() {
        let bank = BANKS.iter().position(|b| b.id == "otp").unwrap();
        let mut f = Finance::default();
        f.store.select("otp", &["Current".into()]).unwrap();
        let reopen = |f: &mut Finance| f.links = Finance::restore(&f.store, BANKS).unwrap();
        let jobs = |f: &mut Finance| {
            let found = f.startup_checks();
            f.links[bank].busy = false;
            found
        };
        reopen(&mut f);
        let found = jobs(&mut f);
        assert_eq!(found.len(), 1, "never checked");
        assert!(!found[0].present, "nobody asked for it");
        assert!(f.prepare(bank, None).unwrap().present);
        f.links[bank].busy = false;

        f.links[bank].transactions_enabled = true;
        f.update_balances(bank, vec![balance(300)]);
        f.remember_check(bank);
        reopen(&mut f);
        assert_eq!(f.links[bank].status(), ConnectionStatus::Connected);
        assert!(f.links[bank].transactions_enabled);
        assert!(jobs(&mut f).is_empty() && f.scheduled_banks().is_empty());

        f.update_balances(bank, vec![Err(momoni_integrations::LIMITED)]);
        f.remember_check(bank);
        reopen(&mut f);
        assert_eq!(f.links[bank].status(), ConnectionStatus::Limited);
        assert!(f.links[bank].accounts[0].cached, "shown as last known");
        assert_eq!(f.total_cents(), Some(300));
        assert!(jobs(&mut f).is_empty() && f.scheduled_banks().is_empty());
        let next = f.links[bank].next_check().unwrap();
        assert!((now() + EVERY - 5..=now() + EVERY).contains(&next));

        let mut check = f.store.check("otp").unwrap().unwrap();
        check.at -= EVERY;
        f.store.set_check("otp", check).unwrap();
        reopen(&mut f);
        assert_eq!(f.scheduled_banks().len(), 1);
        f.links[bank].busy = false;

        // Being offline is not an answer, so it does not count.
        f.links[bank].message = None;
        f.update_balances(bank, vec![Err(momoni_integrations::OFFLINE)]);
        f.remember_check(bank);
        assert_eq!(f.scheduled_banks().len(), 1);
        f.links[bank].busy = false;
        f.clear(bank);
        assert_eq!(f.store.check("otp").unwrap(), None);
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
            fn read(&mut self, _: bool) -> Result<Balance> {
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
            present: true,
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
            fn read(&mut self, _: bool) -> Result<Balance> {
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
    fn upgrade_preserves_slot_order_and_rejects_ambiguous_suffixes() {
        let mut session = with_choices();
        let mut choices = std::mem::take(&mut session.links[0].choices);
        let labels = [
            "Current · EUR · •••• 1111".to_string(),
            "Current · EUR · •••• 2222".to_string(),
        ];
        choices[0].label = labels[1].clone();
        choices[1].label = labels[0].clone();
        let mut aligned = align_accounts(choices, &labels).unwrap();
        assert_eq!(aligned[0].account.read(true).unwrap().cents, 120);
        aligned[1].label = format!("{} (#2)", labels[0]);
        assert!(align_accounts(aligned, &labels[..1]).is_err());
    }
    #[test]
    fn cancelled_upgrade_keeps_balances_and_visibility() {
        let mut session = with_choices();
        let job = session.choose(0, &[0, 1].into()).unwrap();
        session.finish(job.run(None));
        session.set_hidden(0, &[true, false]).unwrap();
        let job = session.upgrade_transactions(0).unwrap();
        session.finish(job.run(None));
        session.cancel_authorization(0);
        assert_eq!(session.total_cents(), Some(120));
        assert_eq!(session.links[0].handles.len(), 2);
        assert!(session.scheduled_banks().is_empty());
    }
    #[test]
    fn enabled_banks_schedule_independently_and_retain_previous_history_on_failure() {
        struct Source(bool, Vec<momoni_core::Activity>);
        impl CashAccount for Source {
            fn read(&mut self, _: bool) -> Result<Balance> {
                self.0 = true;
                balance(222)
            }
            fn transaction_access(&self) -> bool {
                true
            }
            fn activity(&self) -> Option<&[momoni_core::Activity]> {
                (!self.0).then_some(&self.1)
            }
            fn activity_error(&self) -> Option<&'static str> {
                self.0.then_some("History unavailable")
            }
        }
        let mut session = Finance::default();
        for index in 0..2 {
            let row = momoni_core::Activity {
                id: "1".into(),
                timestamp: 1,
                title: "Coffee".into(),
                kind: "Debit".into(),
                cents: -100,
                settled: true,
                ..Default::default()
            };
            let choice = Choice {
                label: "Personal".into(),
                account: Box::new(Source(false, vec![row])),
            };
            session.finish(Completion {
                index,
                result: Ok(Step::Read(vec![choice], vec![balance(50)])),
            });
        }
        assert!(session.scheduled_banks().is_empty(), "checked a moment ago");
        for link in &mut session.links[..2] {
            link.checked_at = Some(now() - EVERY);
        }
        let jobs = session.scheduled_banks();
        assert_eq!(jobs.len(), 2);
        assert!(session.scheduled_banks().is_empty());
        for job in jobs {
            session.finish(job.run(None));
        }
        assert_eq!(session.total_cents(), Some(444));
        for link in &session.links[..2] {
            assert_eq!(link.accounts[0].activity.len(), 1);
            assert_eq!(link.message, Some("History unavailable"));
        }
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
            fn read(&mut self, _: bool) -> Result<Balance> {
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
        assert!(!service.connections()[0].accounts.iter().any(|a| a.cached));
        assert!(service.startup_checks().is_empty(), "checked a moment ago");
        assert_eq!(service.links[0].status(), ConnectionStatus::Connected);
        let old = momoni_storage::Check {
            at: now() - EVERY,
            limited: false,
            transactions: false,
        };
        service.store.set_check(BANK[0].id, old).unwrap();
        drop(service);
        let mut service = Finance::open_with(&dir, BANK).unwrap();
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
