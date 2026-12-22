//! Trades, cash and prices of the OTP INR, which belong to no bank, and shares
//! from an export, which do.
use super::Store;
use momoni_core::investments::{Cash, CashKind, Instrument, ShareTrade, Trade};
use rusqlite::{Connection, Result, Row, params, types::Type};
use std::collections::BTreeMap;

/// A damaged row is an error. Leaving it out would quietly change the totals.
fn read<T>(row: &Row<'_>, column: usize, parse: impl Fn(&str) -> Option<T>) -> Result<T> {
    let text: String = row.get(column)?;
    parse(&text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, "unknown value".into())
    })
}

/// Adds to earlier exports. The newest one is right about a trade. A replaced
/// row gets a new rowid, so trades of one day keep the order of the export.
pub(crate) fn save_shares(db: &Connection, bank: &str, rows: &[ShareTrade]) -> Result<()> {
    for row in rows {
        let t = &row.trade;
        db.execute(
            "INSERT OR REPLACE INTO imported_trades(integration_id,id,name,isin,traded_on,units,price,fee_cents,unclear) VALUES (?,?,?,?,?,?,?,?,?)",
            params![bank, row.id, row.name, t.isin, t.date.to_string(), t.units, t.price, t.fee, row.unclear],
        )?;
    }
    Ok(())
}

impl Store {
    pub fn shares(&self, bank: &str) -> Result<Vec<ShareTrade>> {
        let mut q = self.0.prepare(
            "SELECT id,name,rowid,isin,traded_on,units,price,fee_cents,unclear FROM imported_trades WHERE integration_id=? ORDER BY traded_on,rowid",
        )?;
        q.query_map([bank], |r| {
            Ok(ShareTrade {
                id: r.get(0)?,
                name: r.get(1)?,
                trade: Trade {
                    id: r.get(2)?,
                    isin: r.get(3)?,
                    date: read(r, 4, |s| s.parse().ok())?,
                    units: r.get(5)?,
                    price: r.get(6)?,
                    fee: r.get(7)?,
                },
                unclear: r.get(8)?,
            })
        })?
        .collect()
    }

    pub fn trades(&self) -> Result<Vec<Trade>> {
        let mut q = self.0.prepare(
            "SELECT id,isin,traded_on,units,price,fee_cents FROM investment_trades ORDER BY id",
        )?;
        q.query_map([], |r| {
            Ok(Trade {
                id: r.get(0)?,
                isin: r.get(1)?,
                date: read(r, 2, |s| s.parse().ok())?,
                units: r.get(3)?,
                price: r.get(4)?,
                fee: r.get(5)?,
            })
        })?
        .collect()
    }

    /// Returns the new id. The id of `trade` is ignored.
    pub fn add_trade(&self, trade: &Trade) -> Result<i64> {
        self.0.query_row(
            "INSERT INTO investment_trades(isin,traded_on,units,price,fee_cents) VALUES (?,?,?,?,?) RETURNING id",
            params![trade.isin, trade.date.to_string(), trade.units, trade.price, trade.fee],
            |r| r.get(0),
        )
    }

    pub fn remove_trade(&self, id: i64) -> Result<()> {
        self.0
            .execute("DELETE FROM investment_trades WHERE id=?", [id])?;
        Ok(())
    }

    pub fn investment_cash(&self) -> Result<Vec<Cash>> {
        let mut q = self.0.prepare(
            "SELECT id,moved_on,kind,cents,detected IS NOT NULL FROM investment_cash WHERE removed=0 ORDER BY id",
        )?;
        q.query_map([], |r| {
            Ok(Cash {
                id: r.get(0)?,
                date: read(r, 1, |s| s.parse().ok())?,
                kind: read(r, 2, CashKind::parse)?,
                cents: r.get(3)?,
                detected: r.get(4)?,
            })
        })?
        .collect()
    }

    pub fn add_investment_cash(&self, row: &Cash) -> Result<()> {
        self.0.execute(
            "INSERT INTO investment_cash(moved_on,kind,cents) VALUES (?,?,?)",
            params![row.date.to_string(), row.kind.name(), row.cents],
        )?;
        Ok(())
    }

    /// Save movements found in bank activity once each, by key. Returns how
    /// many were new. A movement the owner removed stays removed. One that the
    /// owner already typed in is not added again.
    pub fn detect_investment_cash(&mut self, rows: &[(String, Cash)]) -> Result<usize> {
        let tx = self.0.transaction()?;
        let mut added = 0;
        let mut unsaved = BTreeMap::new();
        for (key, row) in rows {
            let known: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM investment_cash WHERE detected=?)",
                [key],
                |r| r.get(0),
            )?;
            if known {
                continue;
            }
            let (date, kind) = (row.date.to_string(), row.kind.name());
            let typed: i64 = tx.query_row(
                "SELECT COUNT(*) FROM investment_cash WHERE detected IS NULL AND moved_on=? AND kind=? AND cents=?",
                params![date, kind, row.cents],
                |r| r.get(0),
            )?;
            let count = unsaved.entry((row.date, kind, row.cents)).or_insert(0);
            *count += 1;
            if *count > typed {
                added += tx.execute(
                    "INSERT INTO investment_cash(moved_on,kind,cents,detected) VALUES (?,?,?,?)",
                    params![date, kind, row.cents, key],
                )?;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn remove_investment_cash(&mut self, id: i64) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM investment_cash WHERE id=? AND detected IS NULL",
            [id],
        )?;
        tx.execute("UPDATE investment_cash SET removed=1 WHERE id=?", [id])?;
        tx.commit()
    }

    pub fn instruments(&self) -> Result<BTreeMap<String, Instrument>> {
        let mut q = self
            .0
            .prepare("SELECT isin,name,price,priced_on,checked_on FROM instruments")?;
        q.query_map([], |r| {
            let date = |column| -> Result<Option<chrono::NaiveDate>> {
                match r.get_ref(column)? {
                    rusqlite::types::ValueRef::Null => Ok(None),
                    _ => read(r, column, |s| s.parse().ok()).map(Some),
                }
            };
            let price: Option<i64> = r.get(2)?;
            Ok((
                r.get(0)?,
                Instrument {
                    name: r.get(1)?,
                    price: price.zip(date(3)?),
                    checked: date(4)?,
                },
            ))
        })?
        .collect()
    }

    pub fn set_instrument(&self, isin: &str, row: &Instrument) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO instruments VALUES (?,?,?,?,?)",
            params![
                isin,
                row.name,
                row.price.map(|p| p.0),
                row.price.map(|p| p.1.to_string()),
                row.checked.map(|d| d.to_string())
            ],
        )?;
        Ok(())
    }

    /// Delete everything about the INR and switch off `settings`, so the next
    /// bank refresh does not bring the deposits back. Names and prices of
    /// shares from an export stay.
    pub fn clear_investments(&mut self, settings: &[&str]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute_batch(
            "DELETE FROM investment_trades;
             DELETE FROM investment_cash;
             DELETE FROM instruments WHERE isin NOT IN (SELECT isin FROM imported_trades);",
        )?;
        for name in settings {
            tx.execute("DELETE FROM settings WHERE name=?", [name])?;
        }
        tx.commit()
    }
}

#[test]
fn investments_survive_a_bank_disconnect_and_removed_deposits_stay_removed() -> Result<()> {
    let mut store = Store::session()?;
    let day = |s: &str| s.parse().unwrap();
    let trade = Trade {
        id: 0,
        isin: "IE00B4L5Y983".into(),
        date: day("2026-02-03"),
        units: 1_500_000,
        price: 84_255_000,
        fee: 25,
    };
    let id = store.add_trade(&trade)?;
    let row = |cents| Cash {
        id: 0,
        date: day("2026-02-01"),
        kind: CashKind::Deposit,
        cents,
        detected: false,
    };
    let found = [("a".to_owned(), row(100)), ("b".to_owned(), row(200))];
    assert_eq!(store.detect_investment_cash(&found)?, 2);
    assert_eq!(store.detect_investment_cash(&found)?, 0);
    store.add_investment_cash(&row(50))?;
    let typed = [("c".to_owned(), row(50))];
    assert_eq!(store.detect_investment_cash(&typed)?, 0, "typed in before");
    let twice = [typed[0].clone(), ("d".to_owned(), row(50))];
    assert_eq!(store.detect_investment_cash(&twice)?, 1, "a second payment");
    assert_eq!(store.detect_investment_cash(&twice)?, 0);
    let extra = store.investment_cash()?.pop().unwrap();
    store.remove_investment_cash(extra.id)?;
    store.clear("otp")?;
    let cash = store.investment_cash()?;
    assert_eq!(cash.iter().map(|c| c.cents).sum::<i64>(), 350);
    assert!(cash[0].detected && !cash[2].detected);
    store.remove_investment_cash(cash[0].id)?;
    store.remove_investment_cash(cash[2].id)?;
    assert_eq!(store.detect_investment_cash(&found)?, 0);
    assert_eq!(store.investment_cash()?.len(), 1);
    assert_eq!(
        store.trades()?,
        vec![Trade {
            id,
            ..trade.clone()
        }]
    );

    let known = Instrument {
        name: "World".into(),
        price: Some((90_000_000, day("2026-02-04"))),
        checked: None,
    };
    store.set_instrument("IE00B4L5Y983", &known)?;
    assert_eq!(store.instruments()?["IE00B4L5Y983"], known);
    store.set_setting("investments", true)?;
    store.set_setting("assistants", true)?;
    store.clear_investments(&["investments"])?;
    assert!(store.trades()?.is_empty() && store.investment_cash()?.is_empty());
    assert!(store.instruments()?.is_empty() && !store.setting("investments")?);
    assert!(store.setting("assistants")?);

    store.add_trade(&trade)?;
    store
        .0
        .execute("UPDATE investment_trades SET traded_on='soon'", [])?;
    assert!(store.trades().is_err());
    Ok(())
}

#[test]
fn files_from_before_investments_upgrade_and_keep_their_data() -> Result<()> {
    for from in [8, 9, 12, 13, 14] {
        let dir =
            std::env::temp_dir().join(format!("momoni-upgrade-{from}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = rusqlite::Connection::open(dir.join("balances.sqlite3"))?;
        for sql in &crate::MIGRATIONS[..from] {
            old.execute_batch(sql)?;
        }
        old.execute_batch(
            "INSERT INTO settings VALUES ('assistants', 1);
             INSERT INTO balance_history(integration_id, account_slot, cents, kind)
             VALUES ('otp', 0, 4200, 'Booked');",
        )?;
        // What the former bank connection of Trade Republic left behind.
        old.execute_batch(
            "INSERT INTO selections(integration_id, account_slot, label)
             VALUES ('trade-republic', 0, 'Old');
             INSERT INTO balance_history(integration_id, account_slot, cents, kind)
             VALUES ('trade-republic', 0, 77, 'Booked');",
        )?;
        old.pragma_update(None, "user_version", from as u32)?;
        drop(old);
        for _ in 0..2 {
            let store = Store::open(&dir)?;
            let version: u32 = store
                .0
                .pragma_query_value(None, "user_version", |r| r.get(0))?;
            assert_eq!(version as usize, crate::MIGRATIONS.len());
            assert!(store.setting("assistants")?);
            assert_eq!(store.latest("otp", 0)?.unwrap().cents, 4200);
            // From version 14 on it comes from an import and stays.
            let kept = store.latest("trade-republic", 0)?.map(|b| b.cents);
            assert_eq!(kept, (from >= 14).then_some(77));
            let accounts = store.selections("trade-republic")?.len();
            assert_eq!(accounts, usize::from(from >= 14));
            assert!(store.shares("trade-republic")?.is_empty());
            assert!(store.trades()?.is_empty() && store.investment_cash()?.is_empty());
            assert!(store.instruments()?.is_empty());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    Ok(())
}
