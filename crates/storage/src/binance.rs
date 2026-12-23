//! The last coins and prices from Binance. The key is only in Keychain.
use super::{Store, read};
use momoni_core::coins::{Amount, Coin, Move};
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

    /// Where the list continues. Zero before the first check.
    pub fn coin_history(&self, source: &str) -> Result<i64> {
        let next = self
            .0
            .query_row(
                "SELECT next FROM binance_history WHERE source=?",
                [source],
                |r| r.get(0),
            )
            .optional()?;
        Ok(next.unwrap_or(0))
    }

    pub fn coin_moves(&self) -> Result<Vec<Move>> {
        let mut q = self.0.prepare(
            "SELECT id, at, got, got_amount, gave, gave_amount, fee, fee_amount, eur
             FROM binance_moves ORDER BY at, id",
        )?;
        let rows = q.query_map([], |r| {
            let part = |i: usize| -> Result<Option<(String, Amount)>> {
                let Some(asset) = r.get(i)? else {
                    return Ok(None);
                };
                Ok(Some((asset, read(r, i + 1, Amount::parse)?)))
            };
            let unknown = r.get_ref(8)? == rusqlite::types::ValueRef::Null;
            Ok(Move {
                id: r.get(0)?,
                at: r.get(1)?,
                got: part(2)?,
                gave: part(4)?,
                fee: part(6)?,
                eur: match unknown {
                    true => None,
                    false => Some(read(r, 8, Amount::parse)?),
                },
            })
        })?;
        rows.collect()
    }

    /// Add what one list brought. A move that is already there is replaced.
    pub fn save_coin_history(
        &mut self,
        source: &str,
        moves: &[Move],
        next: i64,
        refused: bool,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        for m in moves {
            let name = |part: &Option<(String, Amount)>| part.as_ref().map(|p| p.0.clone());
            let units = |part: &Option<(String, Amount)>| part.as_ref().map(|p| p.1.to_string());
            tx.execute(
                "INSERT OR REPLACE INTO binance_moves VALUES (?,?,?,?,?,?,?,?,?)",
                params![
                    m.id,
                    m.at,
                    name(&m.got),
                    units(&m.got),
                    name(&m.gave),
                    units(&m.gave),
                    name(&m.fee),
                    units(&m.fee),
                    m.eur.map(|eur| eur.to_string())
                ],
            )?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO binance_history VALUES (?,?,?)",
            params![source, next, refused],
        )?;
        tx.commit()
    }

    /// Another key can belong to another account.
    pub fn clear_coin_history(&mut self) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM binance_moves", [])?;
        tx.execute("DELETE FROM binance_history", [])?;
        tx.commit()
    }

    pub fn clear_binance(&mut self) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM binance_moves", [])?;
        tx.execute("DELETE FROM binance_history", [])?;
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

    #[test]
    fn history_is_kept_once_and_leaves_when_disconnected() -> Result<()> {
        let mut store = Store::session()?;
        store.connect_binance()?;
        let part = |asset: &str, text| Some((asset.to_owned(), Amount::parse(text).unwrap()));
        let buy = Move {
            id: "trade 1".into(),
            at: 5,
            got: part("BTC", "0.00000001"),
            gave: part("EUR", "0.01"),
            fee: part("BNB", "0.000000000000000001"),
            eur: Amount::parse("0.01"),
        };
        let deposit = Move {
            id: "deposit 1".into(),
            at: 6,
            got: part("SOL", "2"),
            ..Move::default()
        };
        let moves = [buy, deposit];
        store.save_coin_history("trades", &moves, 7, false)?;
        store.save_coin_history("trades", &moves[..1], 8, false)?;
        assert_eq!(store.coin_moves()?, moves);
        assert_eq!(store.coin_history("trades")?, 8);
        assert_eq!(store.coin_history("converts")?, 0);
        store.clear_binance()?;
        assert!(store.coin_moves()?.is_empty());
        assert_eq!(store.coin_history("trades")?, 0);
        Ok(())
    }
}
