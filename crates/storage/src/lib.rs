//! SQLite storage for balance observations. Credentials never enter the database.
use momoni_core::Balance;
use rusqlite::{Connection, OptionalExtension, Result, params};

const MIGRATIONS: &[&str] = &[include_str!("../migrations/001_balances.sql")];

pub struct Store(Connection);

impl Store {
    pub fn session() -> Result<Self> {
        let mut db = Connection::open_in_memory()?;
        migrate(&mut db)?;
        Ok(Self(db))
    }

    pub fn record(&self, bank: &str, balance: &Balance) -> Result<()> {
        self.0.execute(
            "INSERT INTO balance_history(integration_id, cents, kind) VALUES (?, ?, ?)",
            params![bank, balance.cents, balance.kind],
        )?;
        Ok(())
    }

    pub fn latest(&self, bank: &str) -> Result<Option<Balance>> {
        self.0.query_row(
            "SELECT cents, kind FROM balance_history WHERE integration_id = ? ORDER BY id DESC LIMIT 1",
            [bank],
            |row| Ok(Balance { cents: row.get(0)?, kind: row.get(1)? }),
        ).optional()
    }

    pub fn clear(&self, bank: &str) -> Result<()> {
        self.0.execute(
            "DELETE FROM balance_history WHERE integration_id = ?",
            [bank],
        )?;
        Ok(())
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
        store.record("a", &amount(1))?;
        store.record("b", &amount(42))?;
        store.record("a", &amount(-13))?;
        migrate(&mut store.0)?;
        assert_eq!(store.latest("a")?, Some(amount(-13)));
        store.clear("a")?;
        assert_eq!(store.latest("a")?, None);
        assert_eq!(store.latest("b")?, Some(amount(42)));
        assert_eq!(Store::session()?.latest("b")?, None);
        Ok(())
    }
}
