//! Trade Republic has no connection. The owner imports its transaction export.
use super::{AccountSnapshot, Finance, Result};
use momoni_core::{Activity, Balance, insights::booking_date};
use momoni_integrations::trade_republic;
pub use momoni_integrations::trade_republic::Export;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

const LABEL: &str = "Cash";
const FAILED: &str = "Could not read this file.";
const UNSAVED: &str = "Could not save the payments.";
const EMPTY: &str = "This export has no payments.";
const GAP: &str = "Payments are missing since the last import. Export all transactions.";
const INCOMPLETE: &str = "This export does not go back far enough. Export all transactions.";
/// Decades of payments fit in this.
const LARGEST: u64 = 50_000_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Imported {
    pub bank: usize,
    pub new: usize,
    pub first: bool,
    /// It brought trades that were not saved before.
    pub shares: bool,
}

/// Run on a worker thread.
pub fn forget_old_sign_ins() {
    momoni_storage::keychain::remove_retired();
}

/// Run on a worker thread.
pub fn read(path: &Path) -> Result<Export> {
    let file = std::fs::metadata(path).map_err(|_| FAILED)?;
    if !file.is_file() || file.len() > LARGEST {
        return Err(FAILED);
    }
    trade_republic::read(&std::fs::read(path).map_err(|_| FAILED)?)
}

/// The export has no balance, but a complete one adds up to it. An account
/// that was overdrawn at the end of a day shows that its start is missing.
/// That is only a sign, so it is not used once an earlier export was accepted.
fn balance(rows: &[Activity], first: bool) -> Result<i64> {
    let mut days = BTreeMap::<_, i64>::new();
    for row in rows {
        let sum = days.entry(booking_date(row).ok_or(FAILED)?).or_default();
        *sum = sum.checked_add(row.cents).ok_or(FAILED)?;
    }
    days.values().try_fold(0_i64, |total, cents| {
        let total = total.checked_add(*cents).ok_or(FAILED)?;
        if first && total < 0 {
            Err(INCOMPLETE)
        } else {
            Ok(total)
        }
    })
}

/// For an assistant that the owner hands an export. Only the path comes from
/// the assistant. It never sees the shares.
pub fn shared(dir: &Path, path: &Path) -> Result<Imported> {
    let mut finance = Finance::shared_investments(dir)?;
    let bank = super::import_bank(finance.banks).ok_or(FAILED)?;
    finance.shares = finance
        .store
        .shares(finance.banks[bank].id)
        .map_err(|_| UNSAVED)?;
    finance.import(read(path)?)
}

/// A payment for shares. The part after the id is the type of the booking.
fn needs_trade(row: &Activity) -> bool {
    matches!(row.id.split(':').nth(1), Some("BUY" | "SELL"))
}

impl Finance {
    /// Add an export to the payments from earlier ones. Exports may overlap,
    /// because every payment has its own id. A refused one changes nothing.
    pub fn import(&mut self, export: impl Into<Export>) -> Result<Imported> {
        let Export {
            payments: rows,
            trades,
        } = export.into();
        // An assistant may have imported another one in the meantime.
        self.sync_shared();
        let bank = super::import_bank(self.banks).ok_or(FAILED)?;
        if rows.is_empty() {
            return Err(EMPTY);
        }
        let account = self.links[bank].accounts.first();
        let first = account.is_none();
        let oldest = account.and_then(|a| a.activity.iter().map(|r| r.timestamp).min());
        let mut all: HashMap<String, Activity> = account
            .into_iter()
            .flat_map(|a| &a.activity)
            .map(|row| (row.id.clone(), row.clone()))
            .collect();
        // One shared payment proves that nothing is missing in between.
        if !all.is_empty() && !rows.iter().any(|row| all.contains_key(&row.id)) {
            return Err(GAP);
        }
        let start = rows.iter().map(|row| row.timestamp).min();
        let before = all.len();
        all.extend(rows.into_iter().map(|row| (row.id.clone(), row)));
        let new = all.len() - before;
        let mut known: HashSet<&str> = self.shares.iter().map(|s| s.id.as_str()).collect();
        let before = known.len();
        known.extend(trades.iter().map(|s| s.id.as_str()));
        let shares = known.len() > before;
        // Payments saved before Momoni read shares. Their trades are in an
        // export that goes back further. The first shares need all of it,
        // because some change without a payment.
        let late = self.shares.is_empty() && !trades.is_empty() && oldest < start;
        if late && oldest.is_some()
            || all
                .values()
                .any(|row| needs_trade(row) && !known.contains(row.id.as_str()))
        {
            return Err(INCOMPLETE);
        }
        let mut rows: Vec<_> = all.into_values().collect();
        rows.sort_by(|a, b| (b.timestamp, &a.id).cmp(&(a.timestamp, &b.id)));
        let balance = Balance {
            cents: balance(&rows, first)?,
            kind: "Calculated".into(),
        };
        // Categories the owner chose before the bank connection was removed.
        let id = self.banks[bank].id;
        let rules = self.store.rules(id, 0).map_err(|_| UNSAVED)?;
        let updated_at = self
            .store
            .import(id, LABEL, &rows, &trades, &balance)
            .map_err(|_| UNSAVED)?;
        self.shares = self.store.shares(id).map_err(|_| UNSAVED)?;
        let link = &mut self.links[bank];
        if first {
            link.accounts.push(AccountSnapshot {
                label: LABEL.into(),
                rules,
                ..Default::default()
            });
        }
        let account = &mut link.accounts[0];
        account.activity = rows;
        account.balance = Some(balance);
        account.updated_at = Some(updated_at);
        link.transactions_enabled = true;
        link.message = None;
        self.activity_revision += 1;
        self.detect_inr();
        Ok(Imported {
            bank,
            new,
            first,
            shares,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BANKS, ConnectionStatus};
    use chrono::NaiveDate;
    use momoni_core::investments::{MICROS, ShareTrade, Trade};

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }
    fn row(id: &str, date: &str, title: &str, kind: &str, cents: i64) -> Activity {
        Activity {
            id: id.into(),
            timestamp: day(date)
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp(),
            title: title.into(),
            kind: kind.into(),
            cents,
            settled: true,
            ..Default::default()
        }
    }
    fn bank(id: &str) -> usize {
        BANKS.iter().position(|b| b.id == id).unwrap()
    }
    fn december() -> Vec<Activity> {
        vec![
            row("buy", "2026-12-22", "World", "Trade", -10_100),
            row("fuel", "2026-12-20", "OMV", "Purchase", -6_000),
            Activity {
                counterparty: Some("revolut-account".into()),
                ..row("in", "2026-12-19", "ANA NOVAK", "Credit", 50_000)
            },
        ]
    }

    #[test]
    fn exports_add_up_and_count_every_payment_once() {
        let trade = bank("trade-republic");
        let mut f = Finance::default();
        f.links[bank("revolut")].accounts.push(AccountSnapshot {
            identity: Some("revolut-account".into()),
            hidden: true,
            ..Default::default()
        });
        let done = |new, first| {
            Ok(Imported {
                bank: trade,
                new,
                first,
                shares: false,
            })
        };
        let revision = f.activity_revision();
        assert_eq!(f.import(december()), done(3, true));
        assert_ne!(f.activity_revision(), revision);
        assert_eq!(f.total_cents(), Some(33_900));
        assert_eq!(f.import(december()), done(0, false), "the same file again");
        assert_eq!(f.entries().len(), 3);

        // The next export overlaps and corrects a title.
        let next = vec![
            row("coffee", "2026-12-23", "Coffee", "Purchase", -300),
            row("buy", "2026-12-22", "World ETF", "Trade", -10_100),
        ];
        assert_eq!(f.import(next), done(1, false));
        assert_eq!(f.total_cents(), Some(33_600));
        let entries = f.entries();
        let found = |title: &str| entries.iter().find(|e| e.row.title == title).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(found("World ETF").category, "Transfer");
        assert_eq!(found("OMV").category, "Fuel");
        let route = found("ANA NOVAK").route.unwrap();
        assert_eq!((route.from, route.to), ("revolut", "trade-republic"));
        drop(entries);

        f.links = Finance::restore(&f.store, BANKS).unwrap();
        assert_eq!(f.total_cents(), Some(33_600));
        assert_eq!(f.links[trade].accounts[0].activity.len(), 4);
        f.clear(trade);
        assert!(!f.links[trade].linked());
        assert_eq!(f.import(december()), done(3, true));
    }

    fn share(id: &str, date: &str, units: i64) -> ShareTrade {
        ShareTrade {
            id: id.into(),
            name: "World".into(),
            trade: Trade {
                id: 0,
                isin: "IE00B4L5Y983".into(),
                date: day(date),
                units: units * MICROS,
                price: 100 * MICROS,
                fee: 100,
            },
            unclear: false,
        }
    }

    #[test]
    fn an_export_brings_shares_once_until_the_bank_is_removed() {
        let mut payments = december();
        payments[0].id = "1:BUY".into();
        let export = |trades: Vec<ShareTrade>| Export {
            payments: payments.clone(),
            trades,
        };
        let bought = vec![share("1:BUY", "2026-12-22", 2)];
        let held = |f: &Finance| f.shares().iter().map(|h| h.units / MICROS).sum::<i64>();
        let dir = std::env::temp_dir().join(format!("momoni-shares-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = Finance::open(&dir).unwrap();
        assert_eq!(f.import(export(vec![])), Err(INCOMPLETE));
        let done = f.import(export(bought.clone())).unwrap();
        assert!(done.shares && done.new == 3);
        let done = f.import(export(bought.clone())).unwrap();
        assert!(!done.shares && done.new == 0);
        assert_eq!(held(&f), 2);
        let h = f.shares().remove(0);
        assert_eq!(
            (h.name.as_str(), h.cost, h.value),
            ("World", 20_100, 20_000)
        );
        assert_eq!(f.total_cents(), Some(33_900), "not part of total cash");

        let mut later = bought.clone();
        later.push(share("2:SELL", "2026-12-23", -1));
        assert!(f.import(export(later)).unwrap().shares);
        drop(f);
        let mut f = Finance::open(&dir).unwrap();
        assert_eq!(held(&f), 1);
        assert!(f.unclear_shares().is_empty());
        let mut split = share("3:SPLIT:shares", "2026-12-24", 0);
        split.unclear = true;
        let sold = share("4:SELL", "2026-12-24", -5);
        f.import(export(vec![split])).unwrap();
        assert_eq!(
            (held(&f), f.unclear_shares()),
            (1, vec!["World".to_owned()])
        );
        f.import(export(vec![sold])).unwrap();
        assert_eq!(f.unclear_shares(), ["World"], "sold more than was bought");
        drop(f);
        f = Finance::open(&dir).unwrap();
        f.set_assistants(true).unwrap();
        drop(f);
        assert!(Finance::shared(&dir).unwrap().shares.is_empty());
        std::fs::remove_dir_all(dir).unwrap();

        let mut f = Finance::default();
        f.import(export(bought)).unwrap();
        f.delete_investments().unwrap();
        assert_eq!(held(&f), 2, "they belong to the bank");
        let fund = "IE00B4L5Y983";
        let today = day("2026-12-24");
        f.set_instrument(fund, "Mine", Some((MICROS, today)), today)
            .unwrap();
        f.clear(bank("trade-republic"));
        assert!(f.shares().is_empty());
        assert_eq!(f.investment_name(fund), fund, "its name and price go too");
        assert!(f.store.instruments().unwrap().is_empty());
        assert!(f.store.shares("trade-republic").unwrap().is_empty());
    }

    #[test]
    fn the_open_app_keeps_what_an_assistant_imported() {
        let dir = std::env::temp_dir().join(format!("momoni-handed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trade = bank("trade-republic");
        let mut app = Finance::open(&dir).unwrap();
        app.set_assistants(true).unwrap();
        let mut other = Finance::shared_investments(&dir).unwrap();
        let mut payments = december();
        payments[0].id = "1:BUY".into();
        let trades = vec![share("1:BUY", "2026-12-22", 2)];
        other.import(Export { payments, trades }).unwrap();

        assert!(!app.links[trade].linked());
        let revision = app.activity_revision();
        assert!(app.sync_shared());
        assert_ne!(app.activity_revision(), revision);
        assert_eq!(app.total_cents(), Some(33_900));
        assert_eq!(app.shares().len(), 1);
        assert!(!app.sync_shared());

        // Dropped on the window before the app noticed the other one.
        let coffee = row("coffee", "2026-12-23", "Coffee", "Purchase", -300);
        let tea = row("tea", "2026-12-23", "Tea", "Purchase", -200);
        let fuel = december().remove(1);
        other.import(vec![coffee, fuel.clone()]).unwrap();
        assert_eq!(app.import(vec![tea, fuel]).unwrap().new, 1);
        assert_eq!(app.total_cents(), Some(33_400));
        drop(app);
        assert_eq!(Finance::open(&dir).unwrap().total_cents(), Some(33_400));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_first_shares_need_an_export_from_the_start() {
        let mut f = Finance::default();
        f.import(december()).unwrap();
        let gift = vec![share("gift:FREE_RECEIPT:shares", "2026-12-20", 1)];
        let export = |payments| Export {
            payments,
            trades: gift.clone(),
        };
        let late = december().drain(..2).collect();
        assert_eq!(f.import(export(late)), Err(INCOMPLETE));
        assert!(f.shares().is_empty());
        assert!(f.import(export(december())).unwrap().shares);
        let late = december().drain(..2).collect();
        assert!(f.import(export(late)).is_ok(), "later ones can be shorter");
    }

    #[test]
    fn an_incomplete_export_changes_nothing() {
        let mut f = Finance::default();
        assert_eq!(f.import(vec![]), Err(EMPTY));
        let late: Vec<_> = december().drain(..2).collect();
        assert_eq!(f.import(late), Err(INCOMPLETE));
        assert_eq!(f.total_cents(), None);
        assert!(!f.links[bank("trade-republic")].linked());

        f.import(december()).unwrap();
        let later = vec![row("new", "2027-02-01", "Interest", "Interest", 100)];
        assert_eq!(f.import(later), Err(GAP));
        assert_eq!(f.total_cents(), Some(33_900));
        assert_eq!(f.entries().len(), 3);
        // Money that leaves and returns on one day has no order.
        let mut day = december();
        day.push(row("out", "2026-12-19", "Card", "Purchase", -40_000));
        day.push(row("back", "2026-12-19", "Card", "Refund", 40_000));
        assert_eq!(f.import(day).unwrap().new, 2);
        // A tax can overdraw the account for a day. The start is known by now.
        let tax = row("tax", "2026-12-23", "Tax", "Tax", -34_000);
        let mut late = december();
        late.push(tax);
        assert_eq!(f.import(late).unwrap().new, 1);
        assert_eq!(f.total_cents(), Some(-100));
    }

    #[test]
    fn a_first_import_keeps_the_categories_the_owner_chose() {
        let trade = bank("trade-republic");
        let mut f = Finance::default();
        f.store
            .set_rule("trade-republic", 0, "OMV", true, Some("Travel"))
            .unwrap();
        f.import(december()).unwrap();
        let now = f.links[trade].accounts[0].rules.clone();
        assert_eq!(now.len(), 1);
        f.links = Finance::restore(&f.store, BANKS).unwrap();
        assert_eq!(f.links[trade].accounts[0].rules, now);
    }

    #[test]
    fn an_import_is_never_checked_with_a_bank() {
        let trade = bank("trade-republic");
        let mut f = Finance::default();
        assert!(f.prepare(trade, None).is_none(), "nothing to connect to");
        f.import(december()).unwrap();
        f.links = Finance::restore(&f.store, BANKS).unwrap();
        assert_eq!(f.links[trade].status(), ConnectionStatus::Connected);
        assert!(f.links[trade].transactions_enabled);
        assert!(f.startup_checks().is_empty() && f.scheduled_banks().is_empty());
        assert!(f.prepare(trade, None).is_none());
        assert!(f.upgrade_transactions(trade).is_none());
        assert!(!f.links[trade].busy);
    }

    #[test]
    fn a_young_import_does_not_shorten_the_chart() {
        let today = day("2026-12-24");
        let mut f = Finance::default();
        f.import(december()).unwrap();
        let alone = f.cash_history(today).unwrap();
        assert_eq!(alone[0], (day("2026-12-19"), 50_000));
        assert_eq!(alone.last(), Some(&(today, 33_900)));

        f.links[bank("otp")].accounts.push(AccountSnapshot {
            activity: vec![row("a", "2026-11-01", "Salary", "Credit", 1_000)],
            balance: Some(Balance {
                cents: 1_000,
                kind: "Booked".into(),
            }),
            ..Default::default()
        });
        let both = f.cash_history(today).unwrap();
        assert_eq!(both[0], (day("2026-11-01"), 1_000));
        let on = |date| both.iter().find(|d| d.0 == day(date)).unwrap().1;
        assert_eq!((on("2026-12-18"), on("2026-12-19")), (1_000, 51_000));
        assert_eq!(both.last(), Some(&(today, 34_900)));
    }

    #[test]
    #[ignore = "MOMONI_EXPORT is a real export, MOMONI_COPY a folder with a copy of the database"]
    fn real_export() {
        let path = |name| std::path::PathBuf::from(std::env::var_os(name).unwrap());
        let rows = read(&path("MOMONI_EXPORT")).unwrap();
        let mut f = Finance::open(&path("MOMONI_COPY")).unwrap();
        println!("before {:?}", f.total_cents());
        let first = f.import(rows.clone()).unwrap();
        println!("{first:?}, {} payments", rows.payments.len());
        assert!(first.shares);
        let again = f.import(rows).unwrap();
        assert!(again.new == 0 && !again.shares);
        for h in f.shares() {
            let known = momoni_core::investments::parse_isin(&h.isin).is_some();
            println!("{} {} {} {} {known}", h.name, h.units, h.cost, h.value);
        }
        assert!(f.unclear_shares().is_empty());
        println!("after {:?}", f.total_cents());
        println!("{:?}", f.links[first.bank].accounts[0].balance);
        for e in f.entries().iter().filter(|e| e.bank == first.bank) {
            let route = e.route.map(|r| format!("{} -> {}", r.from, r.to));
            println!("{} {} {:?}", e.date, e.category, route);
        }
        let today = chrono::Local::now().date_naive();
        println!("chart days {:?}", f.cash_history(today).map(|h| h.len()));
    }
}
