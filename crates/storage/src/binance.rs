//! The last coins and prices from Binance. The key is only in Keychain.
use super::{Store, read};
use momoni_core::coins::{Amount, Coin};
use rusqlite::{OptionalExtension, Result, params};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Binance {
    pub coins: Vec<Coin>,
    /// Missing until the balances were read once.
    pub updated_at: Option<i64>,
    pub retry_at: Option<i64>,
    pub left_out: String,
}

impl Store {
    /// None while no key is connected.
    pub fn binance(&self) -> Result<Option<Binance>> {
        let account = self
            .0
            .query_row(
                "SELECT updated_at, retry_at, left_out FROM binance_account",
                [],
                |r| {
                    Ok(Binance {
                        coins: vec![],
                        updated_at: r.get(0)?,
                        retry_at: r.get(1)?,
                        left_out: r.get(2)?,
                    })
                },
            )
            .optional()?;
        let Some(mut account) = account else {
            return Ok(None);
        };
        let mut q = self.0.prepare(
            "SELECT asset, amount, price, price IS NULL FROM binance_coins ORDER BY asset",
        )?;
        let rows = q.query_map([], |r| {
            let unpriced: bool = r.get(3)?;
            Ok(Coin {
                asset: r.get(0)?,
                amount: read(r, 1, Amount::parse)?,
                price: match unpriced {
                    true => None,
                    false => Some(read(r, 2, Amount::parse)?),
                },
            })
        })?;
        account.coins = rows.collect::<Result<_>>()?;
        Ok(Some(account))
    }

    /// Remember that a key is connected. Coins from before stay.
    pub fn connect_binance(&self) -> Result<()> {
        self.0
            .execute("INSERT OR IGNORE INTO binance_account(id) VALUES (1)", [])?;
        Ok(())
    }

    pub fn pause_binance(&self, until: i64) -> Result<()> {
        self.0
            .execute("UPDATE binance_account SET retry_at=?", [until])?;
        Ok(())
    }

    /// Replace everything from the last check. All of it or nothing.
    pub fn save_binance(&mut self, coins: &[Coin], left_out: &str, at: i64) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO binance_account(id, updated_at, left_out) VALUES (1, ?, ?)",
            params![at, left_out],
        )?;
        tx.execute("DELETE FROM binance_coins", [])?;
        for coin in coins {
            tx.execute(
                "INSERT INTO binance_coins VALUES (?,?,?)",
                params![
                    coin.asset,
                    coin.amount.to_string(),
                    coin.price.map(|price| price.to_string())
                ],
            )?;
        }
        tx.commit()
    }

    pub fn clear_binance(&mut self) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM binance_coins", [])?;
        tx.execute("DELETE FROM binance_account", [])?;
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coin(asset: &str, amount: &str, price: Option<&str>) -> Coin {
        Coin {
            asset: asset.into(),
            amount: Amount::parse(amount).unwrap(),
            price: price.map(|price| Amount::parse(price).unwrap()),
        }
    }

    #[test]
    fn coins_keep_every_decimal_and_leave_when_disconnected() -> Result<()> {
        let mut store = Store::session()?;
        assert_eq!(store.binance()?, None);
        store.connect_binance()?;
        assert_eq!(store.binance()?, Some(Binance::default()));
        let coins = [
            coin("BTC", "0.00000001", Some("80000.123456789012345678")),
            coin("MYSTERY", "123456789.000000000000000001", None),
        ];
        store.save_binance(&coins, "Locked Earn", 1000)?;
        store.pause_binance(2000)?;
        // Connecting again does not lose what is known.
        store.connect_binance()?;
        let saved = store.binance()?.unwrap();
        assert_eq!(saved.coins, coins);
        assert_eq!((saved.updated_at, saved.retry_at), (Some(1000), Some(2000)));
        assert_eq!(saved.left_out, "Locked Earn");
        // The next success ends the pause and drops a coin that was sold.
        store.save_binance(&coins[..1], "", 3000)?;
        let saved = store.binance()?.unwrap();
        assert_eq!((saved.coins.len(), saved.retry_at), (1, None));

        store.clear_investments(&["investments"])?;
        assert!(store.binance()?.is_some());
        store
            .0
            .execute("UPDATE binance_coins SET amount='lots'", [])?;
        assert!(store.binance().is_err());
        store.clear_binance()?;
        assert_eq!(store.binance()?, None);
        store.connect_binance()?;
        assert!(store.binance()?.unwrap().coins.is_empty());
        Ok(())
    }
}
