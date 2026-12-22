//! The owner's OTP INR. OTP shares no INR data, so deposits come from bank
//! activity, trades are typed in and prices come from a service or the owner.
//! Shares from an export are kept apart from it and only use the same prices.
//! Nothing here counts as cash. Assistants can read and change the INR
//! from another process, so read those changes before saving anything.
use super::{Finance, Result};
use chrono::NaiveDate;
use momoni_core::investments::{
    Cash, CashKind, Holding, INR_ACCOUNT, Instrument, MICROS, Portfolio, Trade, consistent,
    consistent_within, parse_isin, portfolio,
};
use momoni_integrations::eodhd::{self, Quote};
use momoni_storage::Store;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const TRACKING: &str = "investments";
const PRICES: &str = "investment_prices";
const SAVE: &str = "Could not save your changes.";
const BUSY: &str = "Prices are updating. Try again in a moment.";

#[derive(Default)]
pub struct Investments {
    /// Off until the owner starts tracking, and again after deleting everything.
    pub tracking: bool,
    pub trades: Vec<Trade>,
    pub cash: Vec<Cash>,
    instruments: BTreeMap<String, Instrument>,
    /// A key for the price service is saved in Keychain.
    pub prices: bool,
    pub busy: bool,
    pub message: Option<&'static str>,
    /// The service refused today. Only a manual refresh asks again.
    paused: Option<NaiveDate>,
}

impl Investments {
    pub(super) fn load(store: &Store) -> std::result::Result<Self, momoni_storage::Error> {
        Ok(Self {
            tracking: store.setting(TRACKING)?,
            prices: store.setting(PRICES)?,
            trades: store.trades()?,
            cash: store.investment_cash()?,
            instruments: store.instruments()?,
            ..Self::default()
        })
    }

    /// After storage removed the ones that belonged to a bank.
    pub(super) fn reload_instruments(&mut self, store: &Store) {
        match store.instruments() {
            Ok(instruments) => self.instruments = instruments,
            Err(_) => self.message = Some("Could not read the saved prices."),
        }
    }

    pub fn portfolio(&self) -> Portfolio {
        portfolio(&self.trades, &self.cash, &self.instruments)
    }

    /// The name to show for an ISIN, including one that is already sold.
    pub fn name<'a>(&'a self, isin: &'a str) -> &'a str {
        self.instruments
            .get(isin)
            .map(|i| i.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(isin)
    }
}

/// One holding as OTP shows it. Units and prices are millionths.
pub struct Shown {
    pub isin: String,
    pub name: Option<String>,
    /// Zero when everything was sold.
    pub units: i64,
    pub average: Option<i64>,
    pub price: Option<i64>,
}

/// A price request. Run it on a worker thread.
pub struct PriceJob {
    isins: Vec<String>,
    key: Option<String>,
    persistent: bool,
}
pub struct PriceCompletion {
    found: Vec<(String, Option<Quote>)>,
    result: Result<()>,
    saved: bool,
}
impl PriceJob {
    pub fn run(self) -> PriceCompletion {
        let failed = |error| PriceCompletion {
            found: vec![],
            result: Err(error),
            saved: false,
        };
        let new = self.key.is_some();
        let key = match self
            .key
            .map_or_else(momoni_storage::keychain::load_price_key, Ok)
        {
            Ok(key) => key,
            Err(error) => return failed(error),
        };
        let (found, result) = eodhd::quotes(&key, &self.isins);
        // A key that was refused is not worth keeping. Any other failure is
        // temporary, so keep the key and try again later.
        let save = new && result != Err(eodhd::KEY_REJECTED);
        if save && self.persistent {
            if let Err(error) = momoni_storage::keychain::save_price_key(&key) {
                return failed(error);
            }
        }
        PriceCompletion {
            found,
            result,
            saved: save,
        }
    }
}

/// Keys are letters, digits and dots. Anything else on the clipboard is not one.
fn price_key(text: &str) -> Result<String> {
    let key = text.trim();
    if !(10..=80).contains(&key.len())
        || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.')
    {
        return Err("Copy your EODHD API key first, then paste it here.");
    }
    Ok(key.to_owned())
}

pub(super) fn is_inr(row: &momoni_core::Activity) -> bool {
    row.counterparty.as_deref() == Some(INR_ACCOUNT)
}

/// Nothing is left after a sale. An export has more decimals than Momoni keeps,
/// so every trade can leave a millionth behind.
fn sold_out(trades: &[Trade]) -> bool {
    let left: i128 = trades.iter().map(|t| i128::from(t.units)).sum();
    trades.iter().any(|t| t.units < 0) && left.unsigned_abs() <= trades.len() as u128
}

/// What the `added` units cost each, so that all of them reach the average.
fn added_price(units: i64, average: i64, old: Option<&Holding>, added: i64) -> i64 {
    let cents = i128::from(MICROS) * i128::from(MICROS) / 100;
    let before = old.map_or(0, |h| h.cost) * cents;
    let rest = i128::from(units) * i128::from(average) - before;
    let price = i64::try_from(rest / i128::from(added)).unwrap_or_default();
    // Fees and rounding can leave nothing sensible for a small purchase.
    if price > 0 { price } else { average }
}

impl Finance {
    pub fn investments(&self) -> &Investments {
        &self.investments
    }

    /// Shares from the export, at their last known price.
    pub fn shares(&self) -> Vec<Holding> {
        let trades: Vec<_> = self.shares.iter().map(|s| s.trade.clone()).collect();
        let mut held = portfolio(&trades, &[], &self.investments.instruments).holdings;
        held.retain(|holding| !sold_out(&self.trades_of(&holding.isin)));
        for holding in &mut held {
            holding.name = self.investment_name(&holding.isin).to_owned();
        }
        held
    }

    fn trades_of(&self, isin: &str) -> Vec<Trade> {
        let rows = self.shares.iter().filter(|s| s.trade.isin == isin);
        rows.map(|s| s.trade.clone()).collect()
    }

    /// Names whose number of shares can be wrong, because the export has a
    /// change that Momoni cannot read.
    pub fn unclear_shares(&self) -> Vec<String> {
        let isins: BTreeSet<&str> = self.shares.iter().map(|s| s.trade.isin.as_str()).collect();
        isins
            .into_iter()
            .filter(|isin| {
                let mut rows = self.shares.iter().filter(|s| s.trade.isin == **isin);
                let trades = self.trades_of(isin);
                !sold_out(&trades)
                    && (rows.any(|s| s.unclear) || !consistent_within(&trades, trades.len()))
            })
            .map(|isin| self.investment_name(isin).to_owned())
            .collect()
    }

    /// The name the owner chose, else the one in the export, else the ISIN.
    pub fn investment_name<'a>(&'a self, isin: &'a str) -> &'a str {
        let name = self.investments.name(isin);
        if name != isin {
            return name;
        }
        let rows = self.shares.iter().rev();
        rows.filter(|s| s.trade.isin == isin)
            .map(|s| s.name.as_str())
            .find(|name| !name.is_empty())
            .unwrap_or(isin)
    }

    /// Booked payments to and from the INR in the saved bank activity. The key
    /// is the bank, day, amount and count. References can change between syncs.
    fn inr_movements(&self) -> Vec<(String, Cash)> {
        let mut seen: HashMap<(usize, NaiveDate, i64), u32> = HashMap::new();
        self.links
            .iter()
            .enumerate()
            .flat_map(|(bank, link)| link.accounts.iter().map(move |a| (bank, a)))
            .flat_map(|(bank, a)| a.activity.iter().map(move |row| (bank, row)))
            .filter(|(_, row)| row.settled && row.cents != 0 && is_inr(row))
            .filter_map(|(bank, row)| {
                let date = momoni_core::insights::booking_date(row)?;
                let count = seen.entry((bank, date, row.cents)).or_default();
                *count += 1;
                let key = format!("{}:{date}:{}:{count}", self.banks[bank].id, row.cents);
                let cash = Cash {
                    id: 0,
                    date,
                    kind: if row.cents < 0 {
                        CashKind::Deposit
                    } else {
                        CashKind::Withdrawal
                    },
                    cents: row.cents.checked_neg()?,
                    detected: true,
                };
                Some((key, cash))
            })
            .collect()
    }

    pub fn inr_payments(&self) -> usize {
        self.inr_movements().len()
    }

    /// Bank activity only covers 90 days, so copy new INR payments right away.
    pub(super) fn detect_inr(&mut self) {
        self.sync_investments();
        if !self.investments.tracking {
            return;
        }
        let rows = self.inr_movements();
        let saved = self
            .store
            .detect_investment_cash(&rows)
            .and_then(|_| self.store.investment_cash());
        match saved {
            Ok(cash) => self.investments.cash = cash,
            Err(_) => self.investments.message = Some("Could not save new INR deposits."),
        }
    }

    /// Take over what an assistant changed. True when there was something new.
    pub fn sync_investments(&mut self) -> bool {
        let Ok(revision) = self.store.revision() else {
            return false;
        };
        if revision == self.revision {
            return false;
        }
        let Ok(saved) = Investments::load(&self.store) else {
            return false;
        };
        self.revision = revision;
        let old = std::mem::take(&mut self.investments);
        self.investments = Investments {
            busy: old.busy,
            message: old.message,
            paused: old.paused,
            ..saved
        };
        true
    }

    pub fn track_investments(&mut self) -> Result<()> {
        self.store.set_setting(TRACKING, true).map_err(|_| SAVE)?;
        self.investments.tracking = true;
        self.detect_inr();
        Ok(())
    }

    /// Delete every trade, deposit and price of the INR and stop tracking it.
    /// The price key stays, because shares from an export use it too.
    pub fn delete_investments(&mut self) -> Result<()> {
        let error = "Could not delete your investments.";
        self.store
            .clear_investments(&[TRACKING])
            .map_err(|_| error)?;
        self.investments = Investments::load(&self.store).map_err(|_| error)?;
        Ok(())
    }

    pub fn add_trade(&mut self, trade: Trade, name: &str, today: NaiveDate) -> Result<()> {
        if trade.date > today {
            return Err("Use a date up to today.");
        }
        self.sync_investments();
        let mut trades = self.investments.trades.clone();
        // Not saved yet, so sort it after everything else on that day.
        trades.push(Trade {
            id: i64::MAX,
            ..trade.clone()
        });
        if !consistent(&trades) {
            return Err("You did not hold that many units on this day.");
        }
        let id = self.store.add_trade(&trade).map_err(|_| SAVE)?;
        let isin = trade.isin.clone();
        self.investments.trades.push(Trade { id, ..trade });
        if name.is_empty() {
            return Ok(());
        }
        self.update_instrument(&isin, |known| known.name = name.to_owned())
    }

    pub fn remove_trade(&mut self, id: i64) -> Result<()> {
        let mut trades = self.investments.trades.clone();
        trades.retain(|t| t.id != id);
        if !consistent(&trades) {
            return Err("Remove the later sale first.");
        }
        self.store.remove_trade(id).map_err(|_| SAVE)?;
        self.investments.trades = trades;
        Ok(())
    }

    /// `cents` is the amount without a sign. The kind decides the direction.
    pub fn add_cash(
        &mut self,
        kind: CashKind,
        cents: i64,
        date: NaiveDate,
        today: NaiveDate,
    ) -> Result<()> {
        if cents <= 0 {
            return Err("Enter an amount above zero.");
        }
        if date > today {
            return Err("Use a date up to today.");
        }
        self.save_cash(kind, if kind.outgoing() { -cents } else { cents }, date)
    }

    /// Fees and dividends that were not typed in add up. Record the difference
    /// to the cash OTP shows, so it can be removed again.
    pub fn correct_cash(&mut self, shown: i64, today: NaiveDate) -> Result<()> {
        self.sync_investments();
        let difference = i128::from(shown) - self.investments.portfolio().cash;
        match i64::try_from(difference).map_err(|_| SAVE)? {
            0 => Ok(()),
            cents => self.save_cash(CashKind::Correction, cents, today),
        }
    }

    /// Bring the INR in line with what OTP shows on `date` by adding only the
    /// difference, so the same picture twice changes nothing. Holdings that are
    /// not in `shown` stay. `paid_in` says whether a difference in cash is the
    /// owner's money. Otherwise it is, until there is a first trade. After that,
    /// a deposit that a connected bank will report is refused, or it counts twice.
    pub fn match_investments(
        &mut self,
        shown: &[Shown],
        cash: Option<i64>,
        paid_in: Option<bool>,
        date: NaiveDate,
        today: NaiveDate,
    ) -> Result<()> {
        if date > today {
            return Err("Use a date up to today.");
        }
        let held = self.investments.portfolio().holdings;
        let first = self.investments.trades.is_empty();
        let paid_in = paid_in.unwrap_or(first);
        let mut trades = vec![];
        for (i, new) in shown.iter().enumerate() {
            if shown[..i].iter().any(|other| other.isin == new.isin) {
                return Err("List each ISIN once.");
            }
            let old = held.iter().find(|h| h.isin == new.isin);
            let units = new.units - old.map_or(0, |h| h.units);
            let price = if units > 0 {
                new.average
                    .map(|average| added_price(new.units, average, old, units))
                    .or(new.price)
                    .ok_or("Add the average purchase price or the current price.")?
            } else {
                new.price.or(old.map(|h| h.price)).unwrap_or_default()
            };
            if units != 0 {
                trades.push(Trade {
                    id: i64::MAX,
                    isin: new.isin.clone(),
                    date,
                    units,
                    price,
                    fee: 0,
                });
            }
        }
        let all: Vec<_> = (self.investments.trades.iter().chain(&trades).cloned()).collect();
        if !consistent(&all) {
            return Err("Momoni has later trades. Use the date of the screenshot.");
        }
        let before = portfolio(&all, &self.investments.cash, &BTreeMap::new()).cash;
        let more = cash.is_some_and(|cash| i128::from(cash) > before);
        if paid_in && more && !first && self.inr_payments() > 0 {
            return Err(
                "Momoni adds deposits from the connected bank. Refresh it in Momoni, then try again without `cash_difference`.",
            );
        }
        if !self.investments.tracking {
            self.track_investments()?;
        }
        for trade in trades {
            self.add_trade(trade, "", today)?;
        }
        for new in shown {
            let known = self.investments.instruments.get(&new.isin);
            let newer = known
                .and_then(|i| i.price)
                .is_none_or(|(_, last)| last <= date);
            let price = new.price.filter(|_| newer).map(|price| (price, date));
            if new.name.is_some() || price.is_some() {
                self.update_instrument(&new.isin, |known| {
                    known.name = new.name.clone().unwrap_or(std::mem::take(&mut known.name));
                    known.price = price.or(known.price);
                })?;
            }
        }
        let Some(cash) = cash else { return Ok(()) };
        let difference = i128::from(cash) - self.investments.portfolio().cash;
        let kind = match (paid_in, difference > 0) {
            (true, true) => CashKind::Deposit,
            (true, false) => CashKind::Withdrawal,
            (false, _) => CashKind::Correction,
        };
        match i64::try_from(difference).map_err(|_| SAVE)? {
            0 => Ok(()),
            cents => self.save_cash(kind, cents, date),
        }
    }

    fn save_cash(&mut self, kind: CashKind, cents: i64, date: NaiveDate) -> Result<()> {
        let row = Cash {
            id: 0,
            date,
            kind,
            cents,
            detected: false,
        };
        self.store.add_investment_cash(&row).map_err(|_| SAVE)?;
        self.investments.cash = self.store.investment_cash().map_err(|_| SAVE)?;
        Ok(())
    }

    pub fn remove_cash(&mut self, id: i64) -> Result<()> {
        self.store.remove_investment_cash(id).map_err(|_| SAVE)?;
        self.investments.cash.retain(|c| c.id != id);
        Ok(())
    }

    /// Name an investment and, for one without automatic prices, set its price.
    pub fn set_instrument(
        &mut self,
        isin: &str,
        name: &str,
        price: Option<(i64, NaiveDate)>,
        today: NaiveDate,
    ) -> Result<()> {
        if price.is_some_and(|(_, date)| date > today) {
            return Err("Use a date up to today.");
        }
        self.update_instrument(isin, |known| {
            known.name = name.to_owned();
            known.price = price.or(known.price);
        })
    }

    fn update_instrument(&mut self, isin: &str, edit: impl FnOnce(&mut Instrument)) -> Result<()> {
        self.sync_investments();
        let mut known = self
            .investments
            .instruments
            .get(isin)
            .cloned()
            .unwrap_or_default();
        edit(&mut known);
        self.store.set_instrument(isin, &known).map_err(|_| SAVE)?;
        self.investments.instruments.insert(isin.to_owned(), known);
        Ok(())
    }

    /// Prices the service was not asked for today. Closing prices change once
    /// a day and a free plan allows few requests.
    pub fn scheduled_prices(&mut self, today: NaiveDate) -> Option<PriceJob> {
        let i = &self.investments;
        if !i.prices || i.busy || i.paused == Some(today) {
            return None;
        }
        let isins: Vec<_> = self
            .held()
            .into_iter()
            .filter(|isin| {
                let known = self.investments.instruments.get(isin);
                known.and_then(|i| i.checked) != Some(today)
            })
            .collect();
        (!isins.is_empty()).then(|| self.price_job(isins, None))
    }

    /// Ask for every price now.
    pub fn refresh_prices(&mut self) -> Option<PriceJob> {
        let i = &self.investments;
        if !i.prices || i.busy {
            return None;
        }
        let isins = self.held();
        (!isins.is_empty()).then(|| self.price_job(isins, None))
    }

    /// Try a pasted key. It is saved in Keychain unless the service refuses it.
    pub fn connect_prices(&mut self, text: &str) -> Option<PriceJob> {
        if self.investments.busy || !(self.investments.tracking || !self.shares.is_empty()) {
            return None;
        }
        match price_key(text) {
            Ok(key) => {
                let isins = self.held();
                Some(self.price_job(isins, Some(key)))
            }
            Err(error) => {
                self.investments.message = Some(error);
                None
            }
        }
    }

    fn held(&self) -> Vec<String> {
        let mut isins = BTreeSet::new();
        if self.investments.tracking {
            isins.extend(
                self.investments
                    .portfolio()
                    .holdings
                    .into_iter()
                    .map(|h| h.isin),
            );
        }
        // Crypto has no ISIN, so the service could answer with something else.
        let shares = self.shares().into_iter().map(|h| h.isin);
        isins.extend(shares.filter(|isin| parse_isin(isin).is_some()));
        isins.into_iter().collect()
    }

    fn price_job(&mut self, isins: Vec<String>, key: Option<String>) -> PriceJob {
        self.investments.busy = true;
        self.investments.message = None;
        PriceJob {
            isins,
            key,
            persistent: self.persistent,
        }
    }

    pub fn finish_prices(&mut self, done: PriceCompletion, today: NaiveDate) {
        self.sync_investments();
        self.investments.busy = false;
        self.investments.paused = done.result.is_err().then_some(today);
        self.investments.message = done.result.err();
        if done.saved {
            match self.store.set_setting(PRICES, true) {
                Ok(()) => self.investments.prices = true,
                Err(_) => self.investments.message = Some(SAVE),
            }
        }
        // Something can be sold or removed while the service answers.
        let held = self.held();
        for (isin, quote) in done.found {
            if !held.contains(&isin) {
                continue;
            }
            if quote.is_none() {
                self.investments.message.get_or_insert(
                    "EODHD has no EUR price for some investments. Click one to type it in.",
                );
            }
            let named = self.investment_name(&isin) != isin;
            let saved = self.update_instrument(&isin, |known| {
                known.checked = Some(today);
                let Some(quote) = quote else { return };
                if !named {
                    known.name = quote.name;
                }
                if known.price.is_none_or(|(_, date)| date <= quote.date) {
                    known.price = Some((quote.price, quote.date));
                }
            });
            if let Err(error) = saved {
                self.investments.message = Some(error);
            }
        }
    }

    /// Stop automatic prices. The last known prices stay.
    pub fn forget_price_key(&mut self) -> Result<()> {
        self.remove_key_from_keychain()?;
        self.store.set_setting(PRICES, false).map_err(|_| SAVE)?;
        self.investments.prices = false;
        self.investments.message = None;
        Ok(())
    }

    fn remove_key_from_keychain(&self) -> Result<()> {
        if self.investments.busy {
            return Err(BUSY);
        }
        if self.persistent && self.investments.prices {
            momoni_storage::keychain::remove_price_key()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AccountSnapshot, BANKS};
    use super::*;
    use momoni_core::{
        Activity, Balance,
        investments::{MICROS, ShareTrade},
    };
    const FUND: &str = "IE00B4L5Y983";
    const OTHER: &str = "US0378331005";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }
    fn today() -> NaiveDate {
        day("2026-03-31")
    }
    fn payment(date: &str, cents: i64, account: &str) -> Activity {
        Activity {
            title: "OTP BANKA D.D.".into(),
            timestamp: day(date)
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp(),
            cents,
            settled: true,
            counterparty: Some(account.into()),
            ..Default::default()
        }
    }
    fn otp() -> usize {
        BANKS.iter().position(|b| b.id == "otp").unwrap()
    }
    fn with_activity(activity: Vec<Activity>) -> Finance {
        let mut f = Finance::default();
        f.links[otp()].accounts.push(AccountSnapshot {
            balance: Some(Balance {
                cents: 10_000,
                kind: "Booked".into(),
            }),
            activity,
            ..Default::default()
        });
        f
    }
    fn trade(isin: &str, date: &str, units: i64, price: i64) -> Trade {
        Trade {
            id: 0,
            isin: isin.into(),
            date: day(date),
            units: units * MICROS,
            price: price * MICROS,
            fee: 0,
        }
    }
    fn total(f: &Finance) -> (i128, i128) {
        let p = f.investments.portfolio();
        (p.paid_in, p.cash)
    }

    #[test]
    fn deposits_are_transfers_but_fees_with_the_same_name_are_not() {
        let mut f = with_activity(vec![
            payment("2026-03-01", -5_000, INR_ACCOUNT),
            payment("2026-03-02", -33, "fees"),
            payment("2026-03-03", 700, INR_ACCOUNT),
        ]);
        let entries = f.entries();
        let find = |cents| entries.iter().find(|e| e.row.cents == cents).unwrap();
        assert_eq!(find(-5_000).category, "Transfer");
        let ends = |cents| find(cents).route.map(|r| (r.from, r.to));
        assert_eq!(ends(-5_000), Some(("otp", "otp-inr")));
        assert_eq!(find(700).category, "Transfer");
        assert_eq!(ends(700), Some(("otp-inr", "otp")));
        assert_eq!((find(-33).category, ends(-33)), ("Bank", None));
        // A category the owner chose still wins.
        f.categorize(otp(), 0, "OTP BANKA D.D.", true, Some("Other"))
            .unwrap();
        let entries = f.entries();
        assert!(
            entries
                .iter()
                .filter(|e| e.row.cents < 0)
                .all(|e| e.category == "Other")
        );
        // It changes the category only. The deposit is still found.
        assert_eq!(f.inr_payments(), 2);
    }

    #[test]
    fn deposits_are_kept_once_after_they_leave_the_bank_history() {
        let mut pending = payment("2026-03-04", -1, INR_ACCOUNT);
        pending.settled = false;
        let mut f = with_activity(vec![
            payment("2026-03-01", -5_000, INR_ACCOUNT),
            payment("2026-03-01", -5_000, INR_ACCOUNT),
            payment("2026-03-02", -33, "fees"),
            payment("2026-03-03", 700, INR_ACCOUNT),
            pending,
        ]);
        assert_eq!(f.inr_payments(), 3);
        f.detect_inr();
        assert_eq!(total(&f), (0, 0), "nothing is saved before tracking starts");
        f.track_investments().unwrap();
        assert_eq!(total(&f), (9_300, 9_300));
        assert_eq!(f.total_cents(), Some(10_000), "not part of total cash");

        // The next refresh has new references, one new payment and no old ones.
        let rows = &mut f.links[otp()].accounts[0].activity;
        rows.remove(0);
        rows.iter_mut().for_each(|r| r.id = "changed".into());
        rows.push(payment("2026-03-05", -100, INR_ACCOUNT));
        f.detect_inr();
        assert_eq!(total(&f), (9_400, 9_400));
        f.clear(otp());
        assert_eq!(total(&f), (9_400, 9_400));
    }

    #[test]
    fn a_deposit_from_trade_republic_is_found_in_its_export() {
        let mut f = Finance::default();
        let bank = BANKS.iter().position(|b| b.id == "trade-republic").unwrap();
        f.links[bank].accounts.push(AccountSnapshot {
            activity: vec![payment("2026-03-01", -5_000, INR_ACCOUNT)],
            ..Default::default()
        });
        f.track_investments().unwrap();
        assert_eq!(total(&f), (5_000, 5_000));
    }

    #[test]
    fn a_removed_deposit_and_deleted_investments_do_not_return() {
        let mut f = with_activity(vec![payment("2026-03-01", -5_000, INR_ACCOUNT)]);
        f.track_investments().unwrap();
        let id = f.investments.cash[0].id;
        f.remove_cash(id).unwrap();
        f.detect_inr();
        assert_eq!(total(&f), (0, 0));

        f.add_trade(trade(FUND, "2026-03-02", 1, 10), "", today())
            .unwrap();
        f.delete_investments().unwrap();
        f.detect_inr();
        assert!(f.investments.trades.is_empty() && f.investments.cash.is_empty());
        f.track_investments().unwrap();
        assert_eq!(total(&f), (5_000, 5_000));
    }

    #[test]
    fn the_open_app_follows_what_an_assistant_removes() {
        let dir = std::env::temp_dir().join(format!("momoni-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = Finance::open(&dir).unwrap();
        app.links = with_activity(vec![payment("2026-03-01", -5_000, INR_ACCOUNT)]).links;
        app.track_investments().unwrap();
        app.add_trade(trade(FUND, "2026-03-02", 1, 10), "World", today())
            .unwrap();
        assert!(!app.sync_investments(), "its own changes are not news");
        assert!(Finance::shared_investments(&dir).is_err(), "access is off");
        app.set_assistants(true).unwrap();

        let mut other = Finance::shared_investments(&dir).unwrap();
        other.remove_trade(other.investments.trades[0].id).unwrap();
        assert!(
            app.add_trade(trade(FUND, "2026-03-03", -1, 10), "", today())
                .is_err()
        );
        assert!(app.investments.trades.is_empty());

        app.investments.busy = true;
        other.delete_investments().unwrap();
        app.detect_inr();
        assert!(app.investments.busy && !app.investments.tracking);
        assert!(app.store.investment_cash().unwrap().is_empty());
        assert!(!app.sync_investments());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_screenshot_adds_only_the_difference() {
        let mut f = Finance::default();
        let now = today();
        let shown = |units, average, price: i64| Shown {
            isin: FUND.into(),
            name: Some("World".into()),
            units: units * MICROS,
            average: Some(average * MICROS),
            price: Some(price * MICROS),
        };
        let first = [shown(10, 80, 90)];
        for _ in 0..2 {
            f.match_investments(&first, Some(5_000), None, now, now)
                .unwrap();
            assert_eq!(
                (f.investments.trades.len(), f.investments.cash.len()),
                (1, 1)
            );
        }
        let p = f.investments.portfolio();
        assert_eq!((p.paid_in, p.cash, p.gain()), (85_000, 5_000, 10_000));

        // Five more at 110 bring the average to 90. The rest is a new deposit.
        f.match_investments(&[shown(15, 90, 100)], Some(0), Some(true), now, now)
            .unwrap();
        assert_eq!(f.investments.trades[1].price, 110 * MICROS);
        let p = f.investments.portfolio();
        assert_eq!((p.holdings[0].cost, p.paid_in), (135_000, 135_000));

        // A dividend is a gain. Holdings that are not shown stay.
        f.match_investments(&[], Some(700), None, now, now).unwrap();
        let p = f.investments.portfolio();
        assert_eq!((p.holdings.len(), p.gain()), (1, 15_700));
        let sold = [shown(0, 90, 100)];
        f.match_investments(&sold, None, None, now, now).unwrap();
        let p = f.investments.portfolio();
        assert_eq!((p.holdings.len(), p.cash), (0, 150_700));

        let twice = [shown(1, 1, 1), shown(2, 1, 1)];
        assert!(f.match_investments(&twice, None, None, now, now).is_err());
        assert_eq!(f.investments.trades.len(), 3);
    }

    #[test]
    fn a_deposit_counts_once_in_a_screenshot_and_the_bank() {
        let mut f = with_activity(vec![payment("2026-03-01", -5_000, INR_ACCOUNT)]);
        f.track_investments().unwrap();
        let now = today();
        f.add_trade(trade(FUND, "2026-03-02", 1, 10), "", now)
            .unwrap();
        // The bank has not reported another 20 EUR yet.
        let deposit = f.match_investments(&[], Some(6_000), Some(true), now, now);
        assert!(deposit.is_err());
        assert_eq!(total(&f), (5_000, 4_000), "nothing changed");
        f.match_investments(&[], Some(6_000), None, now, now)
            .unwrap();
        let new = payment("2026-03-02", -2_000, INR_ACCOUNT);
        f.links = with_activity(vec![payment("2026-03-01", -5_000, INR_ACCOUNT), new]).links;
        f.detect_inr();
        f.match_investments(&[], Some(6_000), None, now, now)
            .unwrap();
        assert_eq!(total(&f), (7_000, 6_000));
        assert_eq!(f.investments.portfolio().gain(), 0);
        f.match_investments(&[], Some(5_000), Some(true), now, now)
            .unwrap();
        assert_eq!(total(&f), (6_000, 5_000), "a withdrawal is not detected");
    }

    #[test]
    fn mistakes_are_refused_and_change_nothing() {
        let mut f = Finance::default();
        f.track_investments().unwrap();
        let now = today();
        f.add_trade(trade(FUND, "2026-03-02", 2, 10), "World", now)
            .unwrap();
        for bad in [
            trade(FUND, "2026-03-03", -3, 10),
            trade(FUND, "2026-03-01", -1, 10),
            trade(OTHER, "2026-03-03", -1, 10),
            trade(FUND, "2026-04-01", 1, 10),
        ] {
            assert!(f.add_trade(bad, "", now).is_err());
        }
        f.add_trade(trade(FUND, "2026-03-02", -2, 12), "", now)
            .unwrap();
        assert_eq!(f.investments.trades.len(), 2);
        assert!(f.remove_trade(f.investments.trades[0].id).is_err());
        f.remove_trade(f.investments.trades[1].id).unwrap();
        assert_eq!(f.investments.portfolio().holdings[0].name, "World");
        assert!(f.add_cash(CashKind::Fee, 0, now, now).is_err());
        assert!(
            f.add_cash(CashKind::Fee, 5, day("2026-04-01"), now)
                .is_err()
        );

        f.add_cash(CashKind::Deposit, 5_000, now, now).unwrap();
        f.add_cash(CashKind::Fee, 5, now, now).unwrap();
        assert_eq!(total(&f), (5_000, 2_995));
        f.correct_cash(2_900, now).unwrap();
        f.correct_cash(2_900, now).unwrap();
        assert_eq!(total(&f), (5_000, 2_900));
        assert_eq!(f.investments.cash.last().unwrap().cents, -95);
        assert_eq!(f.investments.cash.len(), 3);
    }

    #[test]
    fn prices_are_asked_once_a_day_and_never_go_back_in_time() {
        let mut f = Finance::default();
        f.track_investments().unwrap();
        let now = today();
        f.add_trade(trade(FUND, "2026-03-02", 1, 10), "", now)
            .unwrap();
        f.add_trade(trade(OTHER, "2026-03-02", 1, 10), "Mine", now)
            .unwrap();
        assert!(f.scheduled_prices(now).is_none(), "no key, no request");
        assert!(f.connect_prices("two words").is_none());
        assert!(f.investments.message.is_some());
        let job = f.connect_prices(" 65f0a1b2c3d4e5.12345678\n").unwrap();
        assert_eq!((job.isins.len(), job.persistent), (2, false));
        assert_eq!(job.key.as_deref(), Some("65f0a1b2c3d4e5.12345678"));
        assert!(f.forget_price_key().is_err(), "not during a request");

        let quote = |price: i64, date| {
            Some(Quote {
                name: "Service".into(),
                price: price * MICROS,
                date: day(date),
            })
        };
        let done = |found, result, saved| PriceCompletion {
            found,
            result,
            saved,
        };
        f.finish_prices(done(vec![], Err(eodhd::KEY_REJECTED), false), now);
        assert!(!f.investments.prices && !f.investments.busy);

        let first = vec![(FUND.into(), quote(11, "2026-03-30")), (OTHER.into(), None)];
        f.finish_prices(done(first, Ok(()), true), now);
        assert!(f.investments.prices && f.investments.message.is_some());
        assert_eq!(f.investments.name(FUND), "Service");
        assert!(f.scheduled_prices(now).is_none(), "both were asked today");

        // A typed price stays until a newer close arrives.
        f.set_instrument(OTHER, "Mine", Some((20 * MICROS, now)), now)
            .unwrap();
        assert!(
            f.set_instrument(OTHER, "Mine", Some((1, day("2026-04-01"))), now)
                .is_err()
        );
        let tomorrow = day("2026-04-01");
        assert_eq!(f.scheduled_prices(tomorrow).unwrap().isins.len(), 2);
        assert!(f.scheduled_prices(tomorrow).is_none(), "one at a time");
        let second = vec![(OTHER.into(), quote(5, "2026-03-30"))];
        f.finish_prices(done(second, Err("limit"), false), tomorrow);
        let price = |f: &Finance, isin: &str| {
            let holdings = f.investments.portfolio().holdings;
            holdings.iter().find(|h| h.isin == isin).unwrap().price / MICROS
        };
        assert_eq!((price(&f, FUND), price(&f, OTHER)), (11, 20));
        assert_eq!(f.investments.name(OTHER), "Mine");
        assert!(f.scheduled_prices(tomorrow).is_none(), "paused today");
        assert_eq!(f.refresh_prices().unwrap().isins.len(), 2);
        f.finish_prices(done(vec![], Ok(()), false), tomorrow);
        f.forget_price_key().unwrap();
        assert!(f.refresh_prices().is_none());
        assert_eq!(price(&f, FUND), 11);
    }

    #[test]
    fn shares_from_an_export_get_prices_without_an_inr() {
        let now = today();
        let mut f = Finance::default();
        let key = "65f0a1b2c3d4e5.12345678";
        assert!(f.connect_prices(key).is_none(), "nothing to price");
        let share = |id: &str, isin: &str| ShareTrade {
            id: id.into(),
            name: "From the export".into(),
            trade: trade(isin, "2026-03-02", 1, 10),
            unclear: false,
        };
        f.shares = vec![share("a", FUND), share("b", "BTC")];
        let job = f.connect_prices(key).unwrap();
        assert_eq!(job.isins, [FUND], "only ISINs are sent");
        let quote = Quote {
            name: "Service".into(),
            price: 11 * MICROS,
            date: day("2026-03-30"),
        };
        let done = PriceCompletion {
            found: vec![(FUND.into(), Some(quote))],
            result: Ok(()),
            saved: true,
        };
        f.finish_prices(done, now);
        let shares = f.shares();
        assert_eq!((shares[0].isin.as_str(), shares[0].value), (FUND, 1_100));
        assert!(!shares[0].from_trade && shares[1].from_trade);
        assert_eq!(f.investment_name(FUND), "From the export");
        assert!(f.scheduled_prices(now).is_none(), "asked today");
        assert!(f.refresh_prices().is_some());
        f.investments.busy = false;
        f.set_instrument(FUND, "Mine", None, now).unwrap();
        assert_eq!(f.shares()[0].name, "Mine");
        assert!(f.investments.portfolio().holdings.is_empty());
    }

    #[test]
    fn a_sold_share_leaves_no_rest_and_no_warning() {
        let mut f = Finance::default();
        let share = |id: &str, units: i64, unclear: bool| ShareTrade {
            id: id.into(),
            name: "World".into(),
            trade: Trade {
                units,
                ..trade(FUND, "2026-03-02", 1, 10)
            },
            unclear,
        };
        let split = share("split", 0, true);
        // A third three times is one millionth short of the sale.
        let bought = ["a", "b", "c"].map(|id| share(id, 333_333, false));
        f.shares = [&bought[..], &[split]].concat();
        assert_eq!((f.shares().len(), f.unclear_shares().len()), (1, 1));
        for sold in [-1_000_000, -999_998] {
            let sale = share("sale", sold, false);
            f.shares = [&bought[..], &[sale]].concat();
            assert!(f.shares().is_empty() && f.unclear_shares().is_empty());
        }
        f.shares.push(share("again", 5_000_000, false));
        assert_eq!((f.shares().len(), f.unclear_shares().len()), (1, 0));
        f.shares.truncate(3);
        f.shares.push(share("too many", -2_000_000, false));
        assert_eq!(f.unclear_shares(), ["World"]);
        // Far less than a cent, but never sold.
        f.shares = vec![share("tiny", 1, false)];
        assert_eq!(f.shares().len(), 1);
    }

    #[test]
    fn investments_reopen_from_disk_and_assistants_see_them() {
        let dir = std::env::temp_dir().join(format!("momoni-inr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Finance::open(&dir).unwrap();
        assert!(!f.investments.tracking);
        f.track_investments().unwrap();
        f.set_assistants(true).unwrap();
        f.add_cash(CashKind::Deposit, 5_000, today(), today())
            .unwrap();
        f.add_trade(trade(FUND, "2026-03-02", 1, 10), "World", today())
            .unwrap();
        let before = f.investments.portfolio();
        drop(f);
        let f = Finance::open(&dir).unwrap();
        assert!(f.investments.tracking);
        assert_eq!(f.investments.portfolio(), before);
        drop(f);
        let shared = Finance::shared(&dir).unwrap();
        assert_eq!(shared.investments.portfolio(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
