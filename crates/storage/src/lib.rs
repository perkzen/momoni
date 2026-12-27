//! SQLite storage for balance observations. Credentials never enter the database.
mod binance;
mod incoming;
mod investments;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod keychain;
pub use binance::Binance;
pub use incoming::{Incoming, arrived};
use momoni_core::{Activity, Balance, investments::ShareTrade};
pub use rusqlite::Error;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Result, Row, params, types::Type};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_balances.sql"),
    include_str!("../migrations/002_accounts.sql"),
    include_str!("../migrations/003_selections.sql"),
    include_str!("../migrations/004_visibility.sql"),
    include_str!("../migrations/005_activity.sql"),
    include_str!("../migrations/006_insights.sql"),
    include_str!("../migrations/007_counterparty_bank.sql"),
    include_str!("../migrations/008_settings.sql"),
    include_str!("../migrations/009_statements.sql"),
    include_str!("../migrations/010_investments.sql"),
    include_str!("../migrations/011_bank_checks.sql"),
    include_str!("../migrations/012_remove_statements.sql"),
    include_str!("../migrations/013_statements.sql"),
    include_str!("../migrations/014_imports.sql"),
    include_str!("../migrations/015_imported_trades.sql"),
    include_str!("../migrations/016_binance.sql"),
    include_str!("../migrations/017_binance_history.sql"),
    include_str!("../migrations/018_history.sql"),
];

pub struct Store(Connection);

/// The last time a bank answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    pub at: i64,
    /// It refused because of too many requests.
    pub limited: bool,
    /// The connection includes transactions.
    pub transactions: bool,
}

/// How far the saved payments of an account can be trusted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// Earlier payments are saved too, but some days before this are missing.
    pub from: Option<i64>,
    /// When the bank last shared its payments.
    pub through: Option<i64>,
}

/// Why another process cannot read the database.
#[derive(Debug, PartialEq)]
pub enum ReadError {
    Missing,
    /// Only the app migrates. A reader must not change the file.
    OtherVersion,
    Failed,
}
impl From<rusqlite::Error> for ReadError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Failed
    }
}

impl Store {
    pub fn open(dir: &std::path::Path) -> Result<Self> {
        use std::fs;
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
        let io_error = |_: std::io::Error| rusqlite::Error::InvalidPath(dir.to_owned());
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(io_error)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(io_error)?;
        let file = dir.join("balances.sqlite3");
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&file)
            .map_err(io_error)?;
        let mut db = Connection::open(file)?;
        db.pragma_update(None, "secure_delete", true)?;
        migrate(&mut db)?;
        Ok(Self(db))
    }

    /// Change the database from another process. Never creates or migrates it.
    pub fn existing(dir: &std::path::Path) -> std::result::Result<Self, ReadError> {
        let db = Self::connect(dir, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.pragma_update(None, "secure_delete", true)?;
        Self::current(&db)?;
        Ok(Self(db))
    }

    fn connect(
        dir: &std::path::Path,
        access: OpenFlags,
    ) -> std::result::Result<Connection, ReadError> {
        let file = dir.join("balances.sqlite3");
        if !file.is_file() {
            return Err(ReadError::Missing);
        }
        let flags = access | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Ok(Connection::open_with_flags(file, flags)?)
    }

    fn current(db: &Connection) -> std::result::Result<(), ReadError> {
        let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version as usize != MIGRATIONS.len() {
            return Err(ReadError::OtherVersion);
        }
        Ok(())
    }

    /// The whole database as it is now, as the bytes of a file.
    pub fn copy(&mut self) -> Result<Vec<u8>> {
        Ok(self.0.serialize("main")?.to_vec())
    }

    /// Changes whenever another connection saves something, and never because
    /// of this one.
    pub fn revision(&self) -> Result<i64> {
        self.0
            .pragma_query_value(None, "data_version", |row| row.get(0))
    }

    /// Read the database from another process. Never creates or changes it.
    /// Everything `read` loads comes from one moment, and the lock that keeps
    /// the app from saving is released as soon as it returns.
    pub fn snapshot<T, E: From<ReadError>>(
        dir: &std::path::Path,
        read: impl FnOnce(&Self) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let open = || -> std::result::Result<Self, ReadError> {
            let db = Self::connect(dir, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            db.execute_batch("BEGIN")?;
            Self::current(&db)?;
            Ok(Self(db))
        };
        // Closing the connection ends the transaction.
        read(&open()?)
    }

    pub fn check(&self, bank: &str) -> Result<Option<Check>> {
        self.0
            .query_row(
                "SELECT checked_at, limited, transactions FROM bank_checks WHERE integration_id = ?",
                [bank],
                |r| {
                    Ok(Check {
                        at: r.get(0)?,
                        limited: r.get(1)?,
                        transactions: r.get(2)?,
                    })
                },
            )
            .optional()
    }

    pub fn set_check(&self, bank: &str, check: Check) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO bank_checks VALUES (?,?,?,?)",
            params![bank, check.at, check.limited, check.transactions],
        )?;
        Ok(())
    }

    pub fn setting(&self, name: &str) -> Result<bool> {
        let saved = self
            .0
            .query_row("SELECT enabled FROM settings WHERE name=?", [name], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(saved.unwrap_or(false))
    }

    pub fn set_setting(&self, name: &str, enabled: bool) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO settings VALUES (?,?)",
            params![name, enabled],
        )?;
        Ok(())
    }

    /// Save several at once, so the disk is written once.
    pub fn set_settings(&mut self, settings: &[(&str, bool)]) -> Result<()> {
        let tx = self.0.transaction()?;
        for (name, enabled) in settings {
            tx.execute(
                "INSERT OR REPLACE INTO settings VALUES (?,?)",
                params![name, enabled],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn select(&mut self, bank: &str, labels: &[String]) -> Result<()> {
        let tx = self.0.transaction()?;
        for (slot, label) in labels.iter().enumerate() {
            tx.execute(
                "INSERT INTO selections(integration_id,account_slot,label) VALUES (?,?,?)",
                params![bank, slot as u32, label],
            )?;
        }
        tx.commit()
    }

    pub fn selections(&self, bank: &str) -> Result<Vec<(String, bool)>> {
        let mut q = self.0.prepare(
            "SELECT label, hidden FROM selections WHERE integration_id=? ORDER BY account_slot",
        )?;
        q.query_map([bank], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    pub fn set_hidden(&mut self, bank: &str, hidden: &[bool]) -> Result<()> {
        let tx = self.0.transaction()?;
        for (slot, value) in hidden.iter().enumerate() {
            let count = tx.execute(
                "UPDATE selections SET hidden = ? WHERE integration_id = ? AND account_slot = ?",
                params![value, bank, slot as u32],
            )?;
            if count != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
        }
        tx.commit()
    }

    pub fn session() -> Result<Self> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        Ok(Self(db))
    }

    pub fn record(&self, bank: &str, slot: u32, balance: &Balance) -> Result<i64> {
        record(&self.0, bank, slot, balance)
    }

    #[cfg(test)]
    fn latest(&self, bank: &str, slot: u32) -> Result<Option<Balance>> {
        Ok(self
            .latest_observation(bank, slot)?
            .map(|(amount, _)| amount))
    }

    pub fn latest_observation(&self, bank: &str, slot: u32) -> Result<Option<(Balance, i64)>> {
        self.0.query_row(
            "SELECT cents, kind, observed_at FROM balance_history WHERE integration_id = ? AND account_slot = ? ORDER BY id DESC LIMIT 1",
            params![bank,slot],
            |row| Ok((Balance { cents: row.get(0)?, kind: row.get(1)? },row.get(2)?)),
        ).optional()
    }

    pub fn activity(&self, bank: &str, slot: u32) -> Result<Vec<Activity>> {
        let mut q = self.0.prepare("SELECT event_id, occurred_at, title, kind, cents, settled,mcc,counterparty,counterparty_bank FROM activity WHERE integration_id=? AND account_slot=? ORDER BY occurred_at DESC, event_id")?;
        q.query_map(params![bank, slot], |r| {
            Ok(Activity {
                id: r.get(0)?,
                timestamp: r.get(1)?,
                title: r.get(2)?,
                kind: r.get(3)?,
                cents: r.get(4)?,
                settled: r.get(5)?,
                mcc: r.get(6)?,
                counterparty: r.get(7)?,
                counterparty_bank: r.get(8)?,
            })
        })?
        .collect()
    }

    /// Save the complete history of an account, so that pending or reversed
    /// payments cannot linger.
    pub fn replace_activity(
        &mut self,
        bank: &str,
        slot: u32,
        rows: &[Activity],
        span: Span,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        replace(&tx, bank, slot, rows)?;
        tx.execute(
            "UPDATE selections SET history_from=?, history_through=? WHERE integration_id=? AND account_slot=?",
            params![span.from, span.through, bank, slot],
        )?;
        tx.commit()
    }

    pub fn span(&self, bank: &str, slot: u32) -> Result<Span> {
        self.0
            .query_row(
                "SELECT history_from, history_through FROM selections WHERE integration_id=? AND account_slot=?",
                params![bank, slot],
                |r| {
                    Ok(Span {
                        from: r.get(0)?,
                        through: r.get(1)?,
                    })
                },
            )
            .optional()
            .map(Option::unwrap_or_default)
    }

    /// Save what an export brought: the only account of this bank, its complete
    /// payments, its new trades and its balance. All of it or nothing.
    pub fn import(
        &mut self,
        bank: &str,
        label: &str,
        rows: &[Activity],
        trades: &[ShareTrade],
        balance: &Balance,
    ) -> Result<i64> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO selections(integration_id,account_slot,label) VALUES (?,0,?)",
            params![bank, label],
        )?;
        replace(&tx, bank, 0, rows)?;
        investments::save_shares(&tx, bank, trades)?;
        let at = record(&tx, bank, 0, balance)?;
        tx.commit()?;
        Ok(at)
    }

    pub fn identity(&self, bank: &str, slot: u32) -> Result<Option<String>> {
        self.0.query_row(
            "SELECT identity_hash FROM selections WHERE integration_id=? AND account_slot=?",
            params![bank, slot],
            |r| r.get(0),
        )
    }
    pub fn set_identity(&self, bank: &str, slot: u32, id: &str) -> Result<()> {
        self.0.execute(
            "UPDATE selections SET identity_hash=? WHERE integration_id=? AND account_slot=?",
            params![id, bank, slot],
        )?;
        Ok(())
    }
    pub fn rules(
        &self,
        bank: &str,
        slot: u32,
    ) -> Result<std::collections::BTreeMap<(String, bool), String>> {
        let mut q=self.0.prepare("SELECT merchant,direction,category FROM category_rules WHERE integration_id=? AND account_slot=?")?;
        q.query_map(params![bank, slot], |r| {
            Ok(((r.get(0)?, r.get(1)?), r.get(2)?))
        })?
        .collect()
    }
    pub fn set_rule(
        &self,
        bank: &str,
        slot: u32,
        name: &str,
        debit: bool,
        category: Option<&str>,
    ) -> Result<()> {
        if let Some(c) = category {
            self.0.execute(
                "INSERT OR REPLACE INTO category_rules VALUES (?,?,?,?,?)",
                params![bank, slot, name, debit, c],
            )?;
        } else {
            self.0.execute("DELETE FROM category_rules WHERE integration_id=? AND account_slot=? AND merchant=? AND direction=?",params![bank,slot,name,debit])?;
        }
        Ok(())
    }

    pub fn clear(&mut self, bank: &str) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM category_rules WHERE integration_id = ?",
            [bank],
        )?;
        tx.execute("DELETE FROM activity WHERE integration_id = ?", [bank])?;
        // Names and prices of these shares, unless the INR has them too.
        tx.execute(
            "DELETE FROM instruments WHERE isin IN (SELECT isin FROM imported_trades WHERE integration_id = ?) AND isin NOT IN (SELECT isin FROM investment_trades)",
            [bank],
        )?;
        tx.execute(
            "DELETE FROM imported_trades WHERE integration_id = ?",
            [bank],
        )?;
        tx.execute("DELETE FROM selections WHERE integration_id = ?", [bank])?;
        tx.execute("DELETE FROM bank_checks WHERE integration_id = ?", [bank])?;
        tx.execute(
            "DELETE FROM balance_history WHERE integration_id = ?",
            [bank],
        )?;
        tx.commit()
    }
}

/// A damaged row is an error. Leaving it out would quietly change the totals.
fn read<T>(row: &Row<'_>, column: usize, parse: impl Fn(&str) -> Option<T>) -> Result<T> {
    let text: String = row.get(column)?;
    parse(&text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, "unknown value".into())
    })
}

fn record(db: &Connection, bank: &str, slot: u32, balance: &Balance) -> Result<i64> {
    db.query_row(
        "INSERT INTO balance_history(integration_id, account_slot, cents, kind) VALUES (?, ?, ?, ?) RETURNING observed_at",
        params![bank, slot, balance.cents, balance.kind],
        |row| row.get(0),
    )
}

fn replace(db: &Connection, bank: &str, slot: u32, rows: &[Activity]) -> Result<()> {
    db.execute(
        "DELETE FROM activity WHERE integration_id=? AND account_slot=?",
        params![bank, slot],
    )?;
    for a in rows {
        db.execute(
            "INSERT INTO activity VALUES (?,?,?,?,?,?,?,?,?,?,?)",
            params![
                bank,
                slot,
                a.id,
                a.timestamp,
                a.title,
                a.kind,
                a.cents,
                a.settled,
                a.mcc,
                a.counterparty,
                a.counterparty_bank
            ],
        )?;
    }
    Ok(())
}

fn migrate(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version as usize > MIGRATIONS.len() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as u32 + 1)?;
    }
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_preserve_balances_and_clear_is_scoped() -> Result<()> {
        let mut store = Store::session()?;
        let amount = |cents| Balance {
            cents,
            kind: "Booked".into(),
        };
        store.record("a", 0, &amount(1))?;
        store.record("b", 0, &amount(42))?;
        store.record("a", 0, &amount(-13))?;
        migrate(&mut store.0)?;
        assert_eq!(store.latest("a", 0)?, Some(amount(-13)));
        store.clear("a")?;
        assert_eq!(store.latest("a", 0)?, None);
        assert_eq!(store.latest("b", 0)?, Some(amount(42)));
        assert_eq!(Store::session()?.latest("b", 0)?, None);
        Ok(())
    }

    #[test]
    fn disk_restores_selected_order_and_history() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "momoni-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut db = Store::open(&dir)?;
        let labels = vec!["Personal".into(), "Pro".into()];
        db.select("test", &labels)?;
        for (slot, cents) in [(0, 1), (1, 500), (0, -2)] {
            db.record(
                "test",
                slot,
                &Balance {
                    cents,
                    kind: "Booked".into(),
                },
            )?;
        }
        drop(db);
        let mut db = Store::open(&dir)?;
        assert_eq!(
            db.selections("test")?,
            vec![("Personal".into(), false), ("Pro".into(), false)]
        );
        assert_eq!(db.latest("test", 0)?.unwrap().cents, -2);
        assert_eq!(db.latest("test", 1)?.unwrap().cents, 500);
        db.clear("test")?;
        drop(db);
        let db = Store::open(&dir)?;
        assert!(db.selections("test")?.is_empty());
        assert!(db.latest("test", 1)?.is_none());
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
        Ok(())
    }
}

#[test]
fn cached_activity_replaces_atomically_and_clears() -> Result<()> {
    let mut store = Store::session()?;
    let row = Activity {
        id: "a".into(),
        timestamp: 1,
        title: "Coffee".into(),
        kind: "Purchase".into(),
        cents: -100,
        settled: false,
        ..Default::default()
    };
    store.replace_activity("tr", 0, std::slice::from_ref(&row), Span::default())?;
    assert!(
        store
            .replace_activity("tr", 0, &[row.clone(), row.clone()], Span::default())
            .is_err()
    );
    store.clear("other")?;
    assert_eq!(store.activity("tr", 0)?, vec![row]);
    store.clear("tr")?;
    assert!(store.activity("tr", 0)?.is_empty());
    Ok(())
}

#[test]
fn category_rules_are_scoped_and_deleted() -> Result<()> {
    let mut store = Store::session()?;
    store.set_rule("otp", 0, "shop", true, Some("Dining"))?;
    assert_eq!(store.rules("otp", 0)?[&("shop".into(), true)], "Dining");
    assert!(store.rules("otp", 1)?.is_empty());
    assert!(store.rules("revolut", 0)?.is_empty());
    store.clear("otp")?;
    assert!(store.rules("otp", 0)?.is_empty());
    Ok(())
}

#[test]
fn a_reader_changes_nothing_and_does_not_block_the_app() {
    let dir = std::env::temp_dir().join(format!("momoni-reader-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let read = |dir: &std::path::Path| {
        Store::snapshot(dir, |db| Ok::<_, ReadError>(db.setting("assistants")?))
    };
    assert_eq!(read(&dir), Err(ReadError::Missing));
    assert!(Store::existing(&dir).is_err());
    assert!(!dir.exists(), "a reader must not create the folder");

    let app = Store::open(&dir).unwrap();
    assert_eq!(read(&dir), Ok(false), "off until it is turned on");
    app.set_setting("assistants", true).unwrap();
    let file = dir.join("balances.sqlite3");
    let before = std::fs::read(&file).unwrap();
    let refused = Store::snapshot(&dir, |db| {
        assert!(db.set_setting("assistants", false).is_err());
        assert!(db.setting("assistants")?);
        Ok::<_, ReadError>(())
    });
    assert_eq!(refused, Ok(()));
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

    // The app can save again right after a read, and in between many.
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                read(&dir).unwrap();
            }
        });
        for i in 0..40 {
            app.set_setting("assistants", i % 2 == 0).unwrap();
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    });

    app.0.pragma_update(None, "user_version", 7).unwrap();
    assert_eq!(read(&dir), Err(ReadError::OtherVersion));
    assert_eq!(Store::existing(&dir).err(), Some(ReadError::OtherVersion));
    let version: u32 = app
        .0
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 7, "a reader must not migrate");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_import_saves_everything_or_nothing() -> Result<()> {
    let mut store = Store::session()?;
    let row = |id: &str, cents| Activity {
        id: id.into(),
        title: "Coffee".into(),
        kind: "Purchase".into(),
        cents,
        settled: true,
        ..Default::default()
    };
    let balance = |cents| Balance {
        cents,
        kind: "Calculated".into(),
    };
    let shares = [ShareTrade {
        id: "buy".into(),
        name: "World".into(),
        trade: momoni_core::investments::Trade {
            id: 0,
            isin: "IE00B4L5Y983".into(),
            date: "2026-02-03".parse().unwrap(),
            units: 1_500_000,
            price: 84_255_000,
            fee: 25,
        },
        unclear: false,
    }];
    let twice = [row("a", 5), row("a", 5)];
    assert!(
        store
            .import("tr", "Cash", &twice, &shares, &balance(10))
            .is_err()
    );
    assert!(store.selections("tr")?.is_empty() && store.activity("tr", 0)?.is_empty());
    assert_eq!(store.latest("tr", 0)?, None);
    assert!(store.shares("tr")?.is_empty());

    store.import("tr", "Cash", &[row("a", 5)], &shares, &balance(5))?;
    assert_eq!(store.shares("tr")?.len(), 1);
    store.set_hidden("tr", &[true])?;
    let more = [
        ShareTrade {
            name: "Renamed".into(),
            ..shares[0].clone()
        },
        ShareTrade {
            id: "other".into(),
            unclear: true,
            ..shares[0].clone()
        },
    ];
    store.import(
        "tr",
        "Cash",
        &[row("a", 5), row("b", -2)],
        &more,
        &balance(3),
    )?;
    let saved = store.shares("tr")?;
    let names: Vec<_> = saved.iter().map(|s| (s.name.as_str(), s.unclear)).collect();
    assert_eq!(names, [("Renamed", false), ("World", true)]);
    assert_eq!(saved[0].trade.units, 1_500_000);
    assert_eq!(store.selections("tr")?, [("Cash".into(), true)]);
    assert_eq!(store.activity("tr", 0)?.len(), 2);
    assert_eq!(store.latest("tr", 0)?, Some(balance(3)));
    Ok(())
}

#[test]
fn saved_banks_start_with_their_last_answer() -> Result<()> {
    let db = Connection::open_in_memory()?;
    for sql in &MIGRATIONS[..10] {
        db.execute_batch(sql)?;
    }
    db.execute_batch(
        "INSERT INTO selections(integration_id, account_slot, label)
            VALUES ('otp', 0, 'a'), ('revolut', 0, 'b'), ('trade-republic', 0, 'c');
        INSERT INTO balance_history(integration_id, observed_at, cents, kind)
            VALUES ('otp', 5, 1, 'x'), ('otp', 9, 1, 'x'), ('revolut', 7, 1, 'x'),
                ('trade-republic', 8, 1, 'x'), ('gone', 3, 1, 'x');
        INSERT INTO activity(integration_id, account_slot, event_id, occurred_at, title, kind, cents, settled)
            VALUES ('otp', 0, 'e', 1, 't', 'Debit', -1, 1);",
    )?;
    db.execute_batch(MIGRATIONS[10])?;
    let store = Store(db);
    let check = |at, transactions| {
        Some(Check {
            at,
            limited: false,
            transactions,
        })
    };
    assert_eq!(store.check("otp")?, check(9, true));
    assert_eq!(store.check("revolut")?, check(7, false));
    assert_eq!(store.check("trade-republic")?, None);
    assert_eq!(store.check("gone")?, None);
    Ok(())
}
