//! Session state and bank workflows shared by clients. No UI or clipboard access.
pub mod binance;
pub mod flow;
mod history;
pub mod icons;
pub mod import;
pub mod investments;
pub mod lock;
pub mod pattern;
mod session;
pub mod transfer;
pub mod view;
use chrono::{Days, NaiveDate};
use momoni_core::Balance;
pub use momoni_integrations::BANKS;
use momoni_integrations::{Authorization, Choice, Integration};
use momoni_storage::{ReadError, Span, Store};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

type Result<T> = std::result::Result<T, &'static str>;

const ASSISTANTS: &str = "assistants";
const LIGHT: &str = "light";
const DARK: &str = "dark";
/// Cards are glass over a pattern unless this is on.
const SOLID: &str = "solid-cards";
const NO_CONNECTION: &str = "This bank has no connection.";

/// How the app looks. Saved as two switches, both off to follow the Mac.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// What lies behind the pages. Each is saved as a switch, all off when plain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    #[default]
    Plain,
    Graphite,
    Waves,
    Silk,
    Contours,
    Rings,
    Banknote,
    Dots,
}

impl Pattern {
    pub const ALL: [Self; 8] = [
        Self::Plain,
        Self::Graphite,
        Self::Waves,
        Self::Silk,
        Self::Contours,
        Self::Rings,
        Self::Banknote,
        Self::Dots,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Graphite => "Graphite",
            Self::Waves => "Waves",
            Self::Silk => "Silk",
            Self::Contours => "Contours",
            Self::Rings => "Rings",
            Self::Banknote => "Banknote",
            Self::Dots => "Dots",
        }
    }

    fn setting(self) -> Option<&'static str> {
        match self {
            Self::Plain => None,
            Self::Graphite => Some("pattern-graphite"),
            Self::Waves => Some("pattern-waves"),
            Self::Silk => Some("pattern-silk"),
            Self::Contours => Some("pattern-contours"),
            Self::Rings => Some("pattern-rings"),
            Self::Banknote => Some("pattern-banknote"),
            Self::Dots => Some("pattern-dots"),
        }
    }
}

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
}

/// Many banks answer four automatic requests per day.
const EVERY: i64 = 6 * 3600;

fn day(at: i64) -> Option<NaiveDate> {
    Some(chrono::DateTime::from_timestamp(at, 0)?.date_naive())
}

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
    span: Span,
}

impl AccountSnapshot {
    /// The day from which no payment is missing, as far as anyone can tell.
    fn known_from(&self) -> Option<NaiveDate> {
        let hole = self.span.from.and_then(day);
        let first = self.activity.iter().filter(|row| row.settled);
        let first = first.filter_map(momoni_core::insights::booking_date).min();
        hole.max(first)
    }

    /// Whether the account was opened on the day of its first payment. Then it
    /// held nothing before, which is as good as knowing its earlier days. A bank
    /// that only shares the usual days leaves some opening balance behind.
    fn opened(&self, today: NaiveDate) -> bool {
        let settled = || self.activity.iter().filter(|row| row.settled);
        let Some(first) = settled().min_by_key(|row| row.timestamp) else {
            return false;
        };
        let old = day(first.timestamp).is_some_and(|d| d < today - Days::new(history::WINDOW));
        let moved: i128 = settled().map(|row| i128::from(row.cents)).sum();
        let held = self.balance.as_ref().map(|b| i128::from(b.cents));
        old && self.span.from.is_none() && first.cents > 0 && held == Some(moved)
    }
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
    appearance: Appearance,
    pattern: Pattern,
    solid_cards: bool,
    investments: investments::Investments,
    binance: binance::Binance,
    /// Trades from the export of the bank that has no connection.
    shares: Vec<momoni_core::investments::ShareTrade>,
    activity_revision: u64,
    /// The database as last read. An assistant can change it in between.
    revision: i64,
}

pub enum Effect {
    OpenBrowser(String),
    BalanceUpdated,
    None,
}

enum Request {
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
    /// The bank this work is for.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn needs_key(&self) -> bool {
        matches!(self.request, Request::Start(_))
    }

    /// The owner opened the app to see this, so it does not count as automatic.
    pub fn for_owner(self) -> Self {
        Self {
            present: true,
            ..self
        }
    }

    /// Run on a worker thread. A cancelled key picker passes None.
    pub fn run(self, key: Option<PathBuf>) -> Completion {
        let index = self.index;
        let result = self.execute(key);
        Completion { index, result }
    }

    fn execute(self, key: Option<PathBuf>) -> Result<Step> {
        let present = self.present;
        let renewal = matches!(&self.request, Request::Exchange(_,_,labels) if !labels.is_empty());
        let mut accounts = match self.request {
            Request::Start(bank) => {
                let Some(path) = key else {
                    return Ok(Step::Cancel);
                };
                let provider = bank.provider.ok_or(NO_CONNECTION)?;
                let (pending, url) = (provider.start)(&path, bank)?;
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

/// Why an assistant gets no answer.
struct Refused(&'static str);
impl From<ReadError> for Refused {
    fn from(error: ReadError) -> Self {
        Self(match error {
            ReadError::Missing => "Momoni has no saved data yet. Open Momoni and connect a bank.",
            ReadError::OtherVersion => {
                "Momoni was updated. Open Momoni once, then restart this agent."
            }
            ReadError::Failed => "Could not read Momoni’s database. Open Momoni and try again.",
        })
    }
}
impl Refused {
    fn failed(_: momoni_storage::Error) -> Self {
        ReadError::Failed.into()
    }
    fn unless_allowed(store: &Store) -> std::result::Result<(), Self> {
        if store.setting(ASSISTANTS).map_err(Self::failed)? {
            return Ok(());
        }
        Err(Self(
            "Agent access is off. Turn it on in Momoni, under Settings → AI agents.",
        ))
    }
}

/// The bank whose payments come from an export.
fn import_bank(banks: &[Integration]) -> Option<usize> {
    banks.iter().position(|bank| bank.provider.is_none())
}

impl Default for Finance {
    fn default() -> Self {
        let store = Store::session().expect("initialize session database");
        Self {
            banks: BANKS,
            links: BANKS.iter().map(|_| Connection::default()).collect(),
            persistent: false,
            assistants: false,
            appearance: Appearance::System,
            pattern: Pattern::Plain,
            solid_cards: false,
            investments: Default::default(),
            binance: Default::default(),
            shares: vec![],
            activity_revision: 0,
            revision: store.revision().unwrap_or_default(),
            store,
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
        let revision = store.revision().map_err(|_| error)?;
        let links = Self::restore(&store, banks).map_err(|_| error)?;
        let assistants = store.setting(ASSISTANTS).map_err(|_| error)?;
        let appearance = if store.setting(DARK).map_err(|_| error)? {
            Appearance::Dark
        } else if store.setting(LIGHT).map_err(|_| error)? {
            Appearance::Light
        } else {
            Appearance::System
        };
        let mut pattern = Pattern::Plain;
        for choice in Pattern::ALL {
            if let Some(name) = choice.setting()
                && store.setting(name).map_err(|_| error)?
            {
                pattern = choice;
            }
        }
        let solid_cards = store.setting(SOLID).map_err(|_| error)?;
        let investments = investments::Investments::load(&store).map_err(|_| error)?;
        let binance = binance::Binance::load(&store).map_err(|_| error)?;
        let shares = match import_bank(banks) {
            Some(bank) => store.shares(banks[bank].id).map_err(|_| error)?,
            None => vec![],
        };
        let mut finance = Self {
            banks,
            links,
            store,
            persistent: true,
            assistants,
            appearance,
            pattern,
            solid_cards,
            investments,
            binance,
            shares,
            activity_revision: 0,
            revision,
        };
        finance.detect_inr();
        Ok(finance)
    }

    /// What an assistant may see: a copy of the saved accounts and investments, without a
    /// connection to the database, Keychain or any bank. Refused until the
    /// owner allows it in Settings.
    pub fn shared(dir: &std::path::Path) -> Result<Self> {
        Store::snapshot(dir, |store| {
            Refused::unless_allowed(store)?;
            let shares = match import_bank(BANKS) {
                Some(bank) => store.shares(BANKS[bank].id).map_err(Refused::failed)?,
                None => vec![],
            };
            Ok(Self {
                links: Self::restore(store, BANKS).map_err(Refused::failed)?,
                investments: investments::Investments::load(store).map_err(Refused::failed)?,
                binance: binance::Binance::load(store).map_err(Refused::failed)?,
                shares,
                assistants: true,
                ..Self::default()
            })
        })
        .map_err(|Refused(reason)| reason)
    }

    /// For an assistant that the owner asks to change something. Connected to
    /// the database, but still without Keychain or bank access.
    pub fn shared_investments(dir: &std::path::Path) -> Result<Self> {
        let open = || {
            let store = Store::existing(dir)?;
            Refused::unless_allowed(&store)?;
            // First, so a change during the reads below is noticed later.
            let revision = store.revision().map_err(Refused::failed)?;
            Ok(Self {
                links: Self::restore(&store, BANKS).map_err(Refused::failed)?,
                investments: investments::Investments::load(&store).map_err(Refused::failed)?,
                revision,
                assistants: true,
                store,
                ..Self::default()
            })
        };
        open().map_err(|Refused(reason)| reason)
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

    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    pub fn set_appearance(&mut self, choice: Appearance) -> Result<()> {
        self.store
            .set_settings(&[
                (LIGHT, choice == Appearance::Light),
                (DARK, choice == Appearance::Dark),
            ])
            .map_err(|_| "Could not save your changes.")?;
        self.appearance = choice;
        Ok(())
    }

    pub fn pattern(&self) -> Pattern {
        self.pattern
    }

    pub fn set_pattern(&mut self, choice: Pattern) -> Result<()> {
        let settings: Vec<_> = Pattern::ALL
            .into_iter()
            .filter_map(|pattern| Some((pattern.setting()?, pattern == choice)))
            .collect();
        self.store
            .set_settings(&settings)
            .map_err(|_| "Could not save your changes.")?;
        self.pattern = choice;
        Ok(())
    }

    /// Whether cards let the pattern through.
    pub fn glass(&self) -> bool {
        !self.solid_cards
    }

    pub fn set_glass(&mut self, on: bool) -> Result<()> {
        self.store
            .set_setting(SOLID, !on)
            .map_err(|_| "Could not save your changes.")?;
        self.solid_cards = !on;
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
            let live = bank.provider.is_some();
            link.transactions_enabled |= !live;
            let cached = live && (link.due() || link.limited());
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
                    span: store.span(bank.id, slot as u32)?,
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

    /// Every bank that can answer without a new approval, because the owner
    /// asks for all of them.
    pub fn refresh_banks(&mut self) -> Vec<Job> {
        (0..self.links.len())
            .filter_map(|index| {
                let link = &self.links[index];
                let skip = !link.linked()
                    || link.pending()
                    || link.status() == ConnectionStatus::Reconnect;
                if skip {
                    None
                } else {
                    self.prepare(index, None)
                }
            })
            .collect()
    }

    /// Whether there is anything to refresh.
    pub fn can_refresh(&self) -> bool {
        let bank =
            |(link, bank): (&Connection, &Integration)| link.linked() && bank.provider.is_some();
        self.links.iter().zip(self.banks).any(bank) || self.binance.connected || self.can_price()
    }

    /// Since when everything that can be refreshed is at least this fresh.
    /// A bank that needs a new approval does not count.
    pub fn refreshed_at(&self) -> Option<i64> {
        let banks = self.links.iter().zip(self.banks).filter(|(link, bank)| {
            bank.provider.is_some() && link.linked() && link.status() != ConnectionStatus::Reconnect
        });
        let accounts = banks.flat_map(|(link, _)| &link.accounts);
        let coins = self.binance.connected.then(|| self.binance().updated_at());
        accounts
            .filter_map(|account| account.updated_at)
            .chain(coins.flatten())
            .min()
    }

    pub fn refreshing(&self) -> bool {
        self.links.iter().any(|link| link.linked() && link.busy)
            || self.binance.busy
            || self.investments.busy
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

    /// Both sides of every Revolut top-up with the user's own OTP card, as bank,
    /// account and row. The two banks can book them on different days, so each
    /// top-up takes one card payment of the same amount, in the order they came.
    /// What finds no partner stays as it is.
    fn top_ups(&self) -> HashSet<(usize, usize, usize)> {
        const APART: u64 = 3 * 86400;
        type Place = (usize, usize, usize);
        // By amount: card payments first, then top-ups, each with its time.
        let mut sides: HashMap<i64, [Vec<(i64, Place)>; 2]> = HashMap::new();
        for (bank, link) in self.links.iter().enumerate() {
            let (side, starts): (_, &[&str]) = match self.banks[bank].id {
                "otp" => (0, &["revolut**"]),
                "revolut" => (1, &["top-up by *", "apple pay top-up by *"]),
                _ => continue,
            };
            for (slot, account) in link.accounts.iter().enumerate() {
                for (n, row) in account.activity.iter().enumerate() {
                    let title = row.title.trim().to_ascii_lowercase();
                    let paid = if side == 0 {
                        row.cents.checked_neg()
                    } else {
                        Some(row.cents)
                    };
                    if let Some(cents) = paid.filter(|cents| *cents > 0)
                        && row.settled
                        && starts.iter().any(|start| title.starts_with(start))
                    {
                        sides.entry(cents).or_default()[side]
                            .push((row.timestamp, (bank, slot, n)));
                    }
                }
            }
        }
        let mut found = HashSet::new();
        for [mut debits, mut credits] in sides.into_values() {
            debits.sort_unstable();
            credits.sort_unstable();
            let (mut d, mut c) = (0, 0);
            while let (Some((paid, debit)), Some((came, credit))) = (debits.get(d), credits.get(c))
            {
                if paid.abs_diff(*came) <= APART {
                    found.extend([*debit, *credit]);
                    d += 1;
                    c += 1;
                } else if paid < came {
                    d += 1;
                } else {
                    c += 1;
                }
            }
        }
        found
    }

    /// Both ends of a transfer between the user's own accounts, if known.
    fn route<'a>(
        &'a self,
        bank: usize,
        row: &'a momoni_core::Activity,
        owned: &HashMap<&str, usize>,
        own_name: bool,
        top_up: bool,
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
            // Revolut names its pockets, and the card payment of a top-up names the wallet.
            momoni_core::merchant::identify(&title).is_some_and(|m| m.logo == *id)
        }) {
            id
        } else if title.starts_with("to eur ") || title.starts_with("from eur ") {
            here
        } else if top_up {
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
        let top_ups = self.top_ups();
        let mut out = vec![];
        for (bank, link) in self.links.iter().enumerate() {
            for (slot, a) in link.accounts.iter().enumerate().filter(|(_, a)| !a.hidden) {
                for (n, row) in a.activity.iter().enumerate() {
                    let Some(date) = momoni_core::insights::booking_date(row) else {
                        continue;
                    };
                    let own_name = name_key(&row.title).is_some_and(|name| names.contains(&name));
                    let top_up = top_ups.contains(&(bank, slot, n));
                    let category = a
                        .rules
                        .get(&(key(&row.title), row.cents < 0))
                        .map(String::as_str)
                        .unwrap_or_else(|| {
                            if own_name || investments::is_inr(row) || top_up {
                                "Transfer"
                            } else {
                                classify(row, &ids)
                            }
                        });
                    let route = (category == "Transfer")
                        .then(|| self.route(bank, row, &owned, own_name, top_up))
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

    /// The day from which the visible bank accounts have all their payments.
    /// Momoni always asks for the days in `WINDOW`, so an account whose first
    /// payment is later counts as quiet before it.
    pub fn complete_from(
        &self,
        only: Option<(usize, usize)>,
        today: NaiveDate,
    ) -> Option<NaiveDate> {
        let mut known = vec![];
        for (bank, link) in self.links.iter().enumerate() {
            for (slot, account) in link.accounts.iter().enumerate() {
                if !account.hidden
                    && self.banks[bank].provider.is_some()
                    && only.is_none_or(|id| id == (bank, slot))
                {
                    known.extend(account.known_from());
                }
            }
        }
        let asked = today - Days::new(history::WINDOW);
        let (first, last) = (known.iter().min()?, known.iter().max()?);
        Some(*last.min(&asked).max(first))
    }

    /// Total cash at the end of each known day, oldest first and ending on `today`.
    /// Walks back from the current balances through booked activity, so money
    /// still pending is not placed on its real day. None when any visible
    /// account cannot be walked back.
    pub fn cash_history(&self, today: NaiveDate) -> Option<Vec<(NaiveDate, i64)>> {
        let mut total = self.total_cents()?;
        let mut start = None;
        let mut opened = None;
        let mut moved: HashMap<NaiveDate, i64> = HashMap::new();
        for (bank, link) in self.links.iter().enumerate() {
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                if account.detached {
                    return None;
                }
                let first = account.known_from().map(|date| date.min(today));
                for row in account.activity.iter().filter(|a| a.settled) {
                    let date = momoni_core::insights::booking_date(row)?.min(today);
                    let sum = moved.entry(date).or_default();
                    *sum = sum.checked_add(row.cents)?;
                }
                if self.banks[bank].provider.is_none() || account.opened(today) {
                    // It reaches back to the opening, when it held zero.
                    opened = [opened, first].into_iter().flatten().min();
                } else {
                    // A bank may share less than Momoni asks for, which looks the same
                    // as a quiet account. Only cover days every account can prove.
                    start = start.max(Some(first?));
                }
            }
        }
        let start = start.or(opened)?;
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
        if self.persistent
            && link.linked()
            && let Err(message) = momoni_storage::keychain::remove(self.banks[index].id)
        {
            link.message = Some(message);
            return;
        }
        match self.store.clear(self.banks[index].id) {
            Ok(()) => {
                *link = Connection::default();
                self.activity_revision += 1;
                if import_bank(self.banks) == Some(index) {
                    self.shares.clear();
                    self.investments.reload_instruments(&self.store);
                }
            }
            Err(_) => link.message = Some("Could not clear local balances."),
        }
    }

    pub fn stop_pending(&mut self, index: usize, reason: &'static str) {
        if let Some(link) = self.links.get_mut(index)
            && link.pending.take().is_some()
        {
            link.message = Some(reason);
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

    pub fn upgrade_transactions(&mut self, index: usize) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        let bank = &self.banks[index];
        if bank.provider.is_none() || !link.linked() || link.busy || link.pending() {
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

    /// The sign-in that waits for the bank, to be saved by a client that can be
    /// closed meanwhile.
    pub fn saved_sign_in(&self, index: usize) -> Option<Vec<u8>> {
        self.links.get(index)?.pending.as_ref()?.saved()
    }

    pub fn resume_sign_in(&mut self, index: usize, saved: &[u8]) -> Result<()> {
        let bank = self.banks.get(index).ok_or(NO_CONNECTION)?;
        let provider = bank.provider.ok_or(NO_CONNECTION)?;
        let link = &mut self.links[index];
        if !link.busy && link.pending.is_none() {
            link.pending = Some((provider.resume)(saved)?);
        }
        Ok(())
    }

    pub fn prepare(&mut self, index: usize, callback: Option<&str>) -> Option<Job> {
        let link = self.links.get_mut(index)?;
        if link.busy || !link.choices.is_empty() || self.banks[index].provider.is_none() {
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
                if renewal
                    && self.persistent
                    && let Err(e) = session::save(self.banks[index].id, &handles)
                {
                    link.message = Some(e);
                    return Effect::None;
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
                }
                link.transactions_enabled = enabled;
                link.handles = handles;
                let effect = self.update_balances(index, results);
                self.remember_check(index);
                return effect;
            }
            Ok(Step::Cancel) => (),
            Err(message) => {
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
        if link.message == Some(momoni_integrations::OFFLINE) {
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
                    let saved = &snapshot.activity;
                    let read = snapshot.span.through.or(snapshot.updated_at);
                    let at = now();
                    let today = day(at).ok_or("Check the date on this Mac.")?;
                    let span = history::span(snapshot.span, read, saved, rows, at);
                    let rows = history::merge(saved, rows, today);
                    self.store
                        .replace_activity(self.banks[index].id, slot as u32, &rows, span)
                        .map_err(|_| "Could not save recent activity.")?;
                    snapshot.activity = rows;
                    snapshot.span = span;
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
    #[test]
    fn the_theme_follows_the_mac_until_one_is_chosen() {
        let dir = std::env::temp_dir().join(format!("momoni-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Finance::open(&dir).unwrap();
        assert_eq!(f.appearance(), Appearance::System);
        for choice in [Appearance::Dark, Appearance::Light, Appearance::System] {
            f.set_appearance(choice).unwrap();
            drop(f);
            f = Finance::open(&dir).unwrap();
            assert_eq!(f.appearance(), choice);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn the_pattern_and_glass_are_remembered() {
        let dir = std::env::temp_dir().join(format!("momoni-pattern-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Finance::open(&dir).unwrap();
        assert_eq!((f.pattern(), f.glass()), (Pattern::Plain, true));
        for (i, choice) in Pattern::ALL.into_iter().rev().enumerate() {
            f.set_pattern(choice).unwrap();
            f.set_glass(i % 2 == 1).unwrap();
            drop(f);
            f = Finance::open(&dir).unwrap();
            assert_eq!((f.pattern(), f.glass()), (choice, i % 2 == 1));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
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
        let (otp, revolut) = (bank("otp"), bank("revolut"));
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

        // An account that began with its first payment was empty before it.
        f.set_hidden(revolut, &[false]).unwrap();
        let opened = |f: &mut Finance, cents, first| {
            f.links[otp].accounts[0].activity[4] = row("2025-06-01", 10, true);
            f.links[revolut].accounts[0] = account(cents, vec![row(first, 300, true)]);
            f.cash_history(today).unwrap()[0].0
        };
        assert_eq!(opened(&mut f, 300, "2025-11-05"), day("2025-06-01"));
        // Money from before, or only the days any bank shares, prove nothing.
        assert_eq!(opened(&mut f, 301, "2025-11-05"), day("2025-11-05"));
        assert_eq!(opened(&mut f, 300, "2026-01-20"), day("2026-01-20"));
        f.set_hidden(revolut, &[true]).unwrap();

        // A balance newer than its transactions cannot be walked back.
        f.update_balances(otp, vec![balance(900)]);
        assert_eq!(f.cash_history(today), None);
        f.links[otp].accounts[0].detached = false;
        assert!(f.cash_history(today).is_some());
        f.links[otp].accounts[0].balance = None;
        assert_eq!(f.cash_history(today), None);
    }

    /// A bank that shares these payments, and then those.
    struct Sharing(Vec<momoni_core::Activity>);
    impl CashAccount for Sharing {
        fn read(&mut self, _: bool) -> Result<Balance> {
            balance(10_000)
        }
        fn transaction_access(&self) -> bool {
            true
        }
        fn activity(&self) -> Option<&[momoni_core::Activity]> {
            Some(&self.0)
        }
    }

    fn refresh(f: &mut Finance, index: usize, rows: &[momoni_core::Activity]) {
        let choice = Choice {
            label: "Current · EUR · •••• 1111".into(),
            account: Box::new(Sharing(rows.to_vec())),
        };
        f.finish(Completion {
            index,
            result: Ok(Step::Read(vec![choice], vec![balance(10_000)])),
        });
    }

    #[test]
    fn renewed_access_keeps_the_saved_history() {
        struct Renewal(Vec<Choice>);
        impl Authorization for Renewal {
            fn code(&self, _: &str) -> Result<String> {
                Ok("code".into())
            }
            fn exchange(self: Box<Self>, _: String) -> Result<Vec<Choice>> {
                Ok(self.0)
            }
        }
        let dir = std::env::temp_dir().join(format!("momoni-renewal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Finance::open(&dir).unwrap();
        f.persistent = false; // No Keychain in tests.
        let otp = BANKS.iter().position(|b| b.id == "otp").unwrap();
        let today = chrono::Utc::now().date_naive();
        let row = |id: &str, ago: u64, cents| momoni_core::Activity {
            id: format!("ref:{id}"),
            timestamp: (today - Days::new(ago))
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp(),
            title: "Payment".into(),
            kind: "Debit".into(),
            cents,
            settled: true,
            ..Default::default()
        };
        let labels = ["1111", "2222"].map(|end| format!("Current · EUR · •••• {end}"));
        let choice = |slot: usize, rows: &[momoni_core::Activity]| Choice {
            label: labels[slot].clone(),
            account: Box::new(Sharing(rows.to_vec())),
        };
        f.store.select("otp", &labels).unwrap();
        f.links = Finance::restore(&f.store, BANKS).unwrap();
        let old = [row("a", 200, -100), row("b", 5, -200)];
        let other = [row("c", 300, -300), row("d", 6, -400)];
        f.finish(Completion {
            index: otp,
            result: Ok(Step::Read(
                vec![choice(0, &old), choice(1, &other)],
                vec![balance(1), balance(2)],
            )),
        });
        // The bank names the accounts in another order, and shares only new days.
        let shared = vec![choice(1, &other[1..]), choice(0, &old[1..])];
        let job = Job {
            index: otp,
            present: true,
            request: Request::Exchange(Box::new(Renewal(shared)), "code".into(), labels.to_vec()),
        };
        let done = job.run(None);
        assert!(matches!(done.result, Ok(Step::Renewed(..))));
        f.finish(done);
        let refresh = f.prepare(otp, None).unwrap();
        f.finish(refresh.run(None));

        let saved = Finance::open(&dir).unwrap();
        for f in [&f, &saved] {
            for (account, all) in f.links[otp].accounts.iter().zip([&old, &other]) {
                let cents: Vec<_> = account.activity.iter().map(|r| r.cents).collect();
                assert_eq!(cents, [all[1].cents, all[0].cents]);
                assert!(account.span.through.is_some() && account.span.from.is_none());
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_refresh_adds_to_the_saved_history() {
        let dir = std::env::temp_dir().join(format!("momoni-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Finance::open(&dir).unwrap();
        f.persistent = false; // No Keychain in tests.
        let otp = BANKS.iter().position(|b| b.id == "otp").unwrap();
        let today = chrono::Utc::now().date_naive();
        let row = |ago: u64, cents| momoni_core::Activity {
            id: format!("row:{}", ago % 2),
            timestamp: (today - Days::new(ago))
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp(),
            title: "Payment".into(),
            kind: "Debit".into(),
            cents,
            settled: true,
            counterparty: Some(momoni_core::investments::INR_ACCOUNT.into()),
            ..Default::default()
        };
        f.store
            .select("otp", &["Current · EUR · •••• 1111".into()])
            .unwrap();
        f.links = Finance::restore(&f.store, BANKS).unwrap();
        f.track_investments().unwrap();
        refresh(&mut f, otp, &[row(3, -500), row(88, -700)]);
        let paid = f.investments().portfolio().paid_in;
        assert_eq!(paid, 1_200);

        // The full history arrives. What the INR held then was typed in before.
        refresh(
            &mut f,
            otp,
            &[row(3, -500), row(88, -700), {
                let mut old = row(800, -90_000);
                old.id = "ref:old".into();
                old
            }],
        );
        assert_eq!(f.links[otp].accounts[0].activity.len(), 3);
        assert_eq!(f.investments().portfolio().paid_in, paid);
        let history = f.cash_history(today).unwrap();
        assert_eq!(history[0].0, today - Days::new(800));
        assert_eq!(history[0].1, 11_200);
        assert_eq!(f.complete_from(None, today), Some(today - Days::new(800)));

        // Then only the usual days again.
        refresh(&mut f, otp, &[row(3, -500)]);
        assert_eq!(f.links[otp].accounts[0].activity.len(), 3);
        assert_eq!(f.investments().portfolio().paid_in, paid);
        let saved = Finance::open(&dir).unwrap();
        let (a, b) = (&f.links[otp].accounts[0], &saved.links[otp].accounts[0]);
        assert_eq!(a.span, b.span);
        assert!(a.span.through.is_some() && a.span.from.is_none());
        assert_eq!(b.activity.len(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Run it with `--release -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures time"]
    fn years_of_payments_are_sorted_out_quickly() {
        let mut f = Finance::default();
        for (bank, link) in f.links.iter_mut().enumerate() {
            let activity = (0..5000)
                .map(|n| momoni_core::Activity {
                    id: n.to_string(),
                    title: [
                        "LIDL MARIBOR",
                        "Revolut**1234*",
                        "Apple Pay Top-Up by *5678",
                        "Ana Novak",
                    ][n % 4]
                        .into(),
                    timestamp: 1_700_000_000 + (n as i64 / 5) * 86_400,
                    cents: if n % 4 == 2 { 500 } else { -500 } - (n as i64 % 90),
                    settled: true,
                    counterparty: (n % 7 == 0).then(|| format!("{bank}")),
                    ..Default::default()
                })
                .collect();
            link.accounts.push(AccountSnapshot {
                activity,
                ..Default::default()
            });
        }
        let start = std::time::Instant::now();
        let entries = f.entries().len();
        println!("{entries} payments in {:?}", start.elapsed());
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
        // A second card payment has no top-up of its own.
        let i = f.banks.iter().position(|b| b.id == "otp").unwrap();
        let duplicate = f.links[i].accounts[0].activity[0].clone();
        f.links[i].accounts[0].activity.push(duplicate);
        assert_eq!(
            f.entries().iter().filter(|e| e.category == "Bank").count(),
            1
        );
        f.links[i].accounts[0].activity.pop();
        f.links[i].accounts[0].activity[0].cents = -101;
        assert!(f.entries().iter().any(|e| e.category == "Bank"));
    }

    #[test]
    fn repeated_top_ups_of_one_amount_pair_one_to_one() {
        let mut f = Finance::default();
        let day = 86400;
        let mut add = |bank: &str, rows: &[(&str, i64, i64, bool)]| {
            let i = f.banks.iter().position(|b| b.id == bank).unwrap();
            f.links[i].accounts.push(AccountSnapshot {
                activity: rows
                    .iter()
                    .map(|&(title, cents, at, settled)| momoni_core::Activity {
                        title: title.into(),
                        cents,
                        timestamp: at * day,
                        settled,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            });
        };
        add(
            "revolut",
            &[
                ("Top-Up by *5678", 5000, 10, true),
                ("Top-Up by *5678", 5000, 11, true),
                ("Apple Pay Top-Up by *5678", 5000, 12, true),
                // No card payment belongs to these.
                ("Top-Up by *5678", 5000, 30, true),
                ("Top-Up by *5678", 700, 12, true),
                ("Ana Novak", 900, 12, true),
            ],
        );
        add(
            "otp",
            &[
                ("Revolut**1234*", -5000, 14, true),
                ("Revolut**1234*", -5000, 12, true),
                ("Revolut**1234*", -5000, 13, true),
                // Too late, not booked yet, and not a top-up.
                ("Revolut**1234*", -5000, 34, true),
                ("Revolut**1234*", -700, 12, false),
                ("Revolut**1234*", -900, 12, true),
            ],
        );
        let entries = f.entries();
        let (own, rest): (Vec<_>, Vec<_>) = entries.iter().partition(|e| e.category == "Transfer");
        assert_eq!(own.len(), 6);
        for e in own {
            assert!(e.row.cents.abs() == 5000 && e.row.timestamp <= 14 * day);
            let route = e.route.unwrap();
            assert_eq!((route.from, route.to), ("otp", "revolut"));
        }
        assert_eq!(rest.len(), 6);
        let alone = |e: &&momoni_core::insights::Entry| e.row.title.starts_with("Top-Up");
        let alone: Vec<_> = rest.into_iter().filter(alone).collect();
        assert_eq!(alone.len(), 2);
        assert!(alone.iter().all(|e| e.category == "Income"));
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
            provider: Some(&momoni_integrations::Provider {
                name: "Test",
                setup_url: "https://example.invalid",
                restore: |_| Ok(Box::new(Fake)),
                resume: |_| Ok(Box::new(Fake)),
                pack: |_| Err("Not in this test."),
                start: |_, _| Ok((Box::new(Fake), "https://example.invalid/auth".into())),
            }),
        };
        let mut session = Finance {
            banks: std::slice::from_ref(&BANK),
            ..Default::default()
        };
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
        let renew = session.upgrade_transactions(0).expect("for any provider");
        assert!(renew.needs_key());
        session.finish(renew.run(None));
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
    fn refresh_all_asks_each_bank_once_and_never_for_approval() {
        struct Source(bool);
        impl CashAccount for Source {
            fn read(&mut self, present: bool) -> Result<Balance> {
                assert!(present, "the owner asked");
                balance(7)
            }
            fn expired(&self) -> bool {
                self.0
            }
        }
        let mut f = Finance::default();
        assert!(!f.can_refresh());
        assert_eq!(f.refreshed_at(), None);
        assert!(f.refresh_banks().is_empty());
        let live = BANKS
            .iter()
            .enumerate()
            .filter(|(_, b)| b.provider.is_some());
        let live: Vec<_> = live.map(|(i, _)| i).take(2).collect();
        for (&index, expired) in live.iter().zip([false, true]) {
            let choice = Choice {
                label: "Personal".into(),
                account: Box::new(Source(expired)),
            };
            f.finish(Completion {
                index,
                result: Ok(Step::Read(vec![choice], vec![balance(5)])),
            });
        }
        assert!(f.can_refresh() && !f.refreshing());
        // The oldest counts, but not one that waits for a new approval.
        f.links[live[0]].accounts[0].updated_at = Some(20);
        f.links[live[1]].accounts[0].updated_at = Some(10);
        assert_eq!(f.refreshed_at(), Some(20));
        // Checked a moment ago, but the owner wants it now.
        let mut jobs = f.refresh_banks();
        assert_eq!(jobs.len(), 1);
        assert!(f.refreshing());
        assert!(f.refresh_banks().is_empty(), "already on its way");
        let job = jobs.pop().unwrap();
        assert!(!job.needs_key());
        f.finish(job.run(None));
        assert!(!f.refreshing());
        assert_eq!(
            f.links[live[0]].accounts[0].balance,
            Some(balance(7).unwrap())
        );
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
            provider: Some(&momoni_integrations::Provider {
                name: "Offline test",
                setup_url: "https://example.invalid",
                start: |_, _| panic!("unexpected bank authorization"),
                restore: |data| Ok(Box::new(Fake(data[0]))),
                resume: |_| panic!("unexpected bank authorization"),
                pack: |_| Err("Not in this test."),
            }),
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
