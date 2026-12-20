//! SQLite storage for balance observations. Credentials never enter the database.
#[cfg(target_os = "macos")]
pub mod keychain;
use momoni_core::Balance;
use rusqlite::{Connection, OptionalExtension, Result, params};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_balances.sql"),
    include_str!("../migrations/002_accounts.sql"),
    include_str!("../migrations/003_selections.sql"),
    include_str!("../migrations/004_visibility.sql"),
];

pub struct Store(Connection);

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
        self.0.query_row(
            "INSERT INTO balance_history(integration_id, account_slot, cents, kind) VALUES (?, ?, ?, ?) RETURNING observed_at",
            params![bank, slot, balance.cents, balance.kind], |row|row.get(0)
        )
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

    pub fn clear(&mut self, bank: &str) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM selections WHERE integration_id = ?", [bank])?;
        tx.execute(
            "DELETE FROM balance_history WHERE integration_id = ?",
            [bank],
        )?;
        tx.commit()
    }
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
