//! Crypto at Binance. It is not a bank: nothing here counts as cash, there are
//! no payments, and assistants never see it.
use super::{Finance, Result, now};
use momoni_core::coins::{Coin, total};
pub use momoni_integrations::binance::SETUP_URL;
use momoni_integrations::binance::{self, Key, LIMITED, Outcome};
use momoni_storage::{Store, keychain};

const SAVE: &str = "Could not save the Binance data.";
const BUSY: &str = "Binance is updating. Try again in a moment.";

#[derive(Default)]
pub struct Binance {
    /// A key that can only read is saved in Keychain.
    pub connected: bool,
    pub busy: bool,
    pub message: Option<&'static str>,
    saved: momoni_storage::Binance,
}
impl Binance {
    pub(super) fn load(store: &Store) -> std::result::Result<Self, momoni_storage::Error> {
        let saved = store.binance()?;
        Ok(Self {
            connected: saved.is_some(),
            saved: saved.unwrap_or_default(),
            ..Self::default()
        })
    }

    /// The most valuable first. One that is worth nothing, or that Binance
    /// cannot price, is left out.
    pub fn coins(&self) -> Vec<&Coin> {
        let mut coins: Vec<_> = self.saved.coins.iter().collect();
        coins.retain(|coin| coin.value() > Some(0));
        coins.sort_by_key(|coin| std::cmp::Reverse(coin.value()));
        coins
    }

    /// Missing until the balances were read once.
    pub fn total(&self) -> Option<i128> {
        self.saved.updated_at.map(|_| total(&self.saved.coins))
    }

    pub fn updated_at(&self) -> Option<i64> {
        self.saved.updated_at
    }

    /// Kinds of Earn that Binance did not share.
    pub fn left_out(&self) -> &str {
        &self.saved.left_out
    }

    /// Until when Binance wants no requests.
    pub fn paused(&self) -> Option<i64> {
        self.saved.retry_at.filter(|at| *at > now())
    }

    /// Something other than a pause went wrong.
    pub fn failed(&self) -> bool {
        self.message.is_some_and(|message| message != LIMITED)
    }
}

/// One check of the key and everything it can read. Run it on a worker thread.
pub struct CoinJob {
    /// A pasted key, or the saved one.
    key: Option<Key>,
    persistent: bool,
}
pub struct CoinCompletion {
    outcome: Outcome,
    new: bool,
}
impl CoinCompletion {
    /// It was pasted just now.
    pub fn new_key(&self) -> bool {
        self.new
    }
}
impl CoinJob {
    pub fn run(self) -> CoinCompletion {
        self.run_with(binance::fetch)
    }

    fn run_with(self, fetch: impl FnOnce(&Key) -> Outcome) -> CoinCompletion {
        let new = self.key.is_some();
        let failed = |error: &'static str| CoinCompletion {
            outcome: Outcome {
                accepted: false,
                result: Err(error.into()),
            },
            new,
        };
        let key = match self.key {
            Some(key) => key,
            None => match keychain::load_binance() {
                Ok(data) => match Key::import(data) {
                    Some(key) => key,
                    None => return failed("The saved Binance key is damaged. Change the key."),
                },
                Err(error) => return failed(error),
            },
        };
        let outcome = fetch(&key);
        // Binance shows a secret only once, so an accepted key is kept even
        // when the balances could not be read yet.
        if new
            && outcome.accepted
            && self.persistent
            && let Err(error) = keychain::save_binance(&key.export())
        {
            return failed(error);
        }
        CoinCompletion { outcome, new }
    }
}

impl Finance {
    pub fn binance(&self) -> &Binance {
        &self.binance
    }

    /// Try a pasted key. It is saved only when Binance confirms that it cannot
    /// trade, transfer or withdraw.
    pub fn connect_binance(&mut self, key: &str, secret: &str) -> Result<CoinJob> {
        if self.binance.busy {
            return Err(BUSY);
        }
        let key = Key::new(key, secret)?;
        self.coin_job(Some(key))
            .ok_or("Binance asked for a pause. Try again later.")
    }

    /// Ask for every balance and price now, unless Binance wants a pause.
    pub fn refresh_binance(&mut self) -> Option<CoinJob> {
        self.binance.connected.then(|| self.coin_job(None))?
    }

    fn coin_job(&mut self, key: Option<Key>) -> Option<CoinJob> {
        if self.binance.busy || self.binance.paused().is_some() {
            return None;
        }
        self.binance.busy = true;
        self.binance.message = None;
        Some(CoinJob {
            key,
            persistent: self.persistent,
        })
    }

    /// Whether a new key was accepted, or the saved one is still fine.
    pub fn finish_binance(&mut self, done: CoinCompletion) -> bool {
        self.binance.busy = false;
        let CoinCompletion { outcome, new } = done;
        if let Err(error) = self.save_coins(&outcome, new) {
            self.binance.message = Some(error);
        }
        outcome.accepted
    }

    fn save_coins(&mut self, outcome: &Outcome, new: bool) -> Result<()> {
        if new && outcome.accepted {
            self.store.connect_binance().map_err(|_| SAVE)?;
            self.binance.connected = true;
        }
        match &outcome.result {
            Ok(found) => {
                let at = now();
                self.store
                    .save_binance(&found.coins, &found.left_out, at)
                    .map_err(|_| SAVE)?;
                self.binance.saved = momoni_storage::Binance {
                    coins: found.coins.clone(),
                    left_out: found.left_out.clone(),
                    updated_at: Some(at),
                    retry_at: None,
                };
                Ok(())
            }
            Err(failure) => {
                if let Some(seconds) = failure.wait {
                    let until = now() + seconds;
                    self.binance.saved.retry_at = Some(until);
                    self.store.pause_binance(until).map_err(|_| SAVE)?;
                }
                Err(failure.message)
            }
        }
    }

    /// Remove the key and everything that was read with it.
    pub fn disconnect_binance(&mut self) -> Result<()> {
        if self.binance.busy {
            return Err(BUSY);
        }
        if self.persistent {
            keychain::remove_binance()?;
        }
        self.store
            .clear_binance()
            .map_err(|_| "Could not delete the Binance data.")?;
        self.binance = Binance::default();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use momoni_core::coins::Amount;
    use momoni_integrations::binance::{Failure, KEY_REJECTED, Snapshot};

    fn coin(asset: &str, amount: &str, price: Option<&str>) -> Coin {
        Coin {
            asset: asset.into(),
            amount: Amount::parse(amount).unwrap(),
            price: price.map(|price| Amount::parse(price).unwrap()),
        }
    }
    fn found(coins: Vec<Coin>) -> Outcome {
        Outcome {
            accepted: true,
            result: Ok(Snapshot {
                coins,
                left_out: String::new(),
            }),
        }
    }
    fn failed(accepted: bool, message: &'static str, wait: Option<i64>) -> Outcome {
        Outcome {
            accepted,
            result: Err(Failure { message, wait }),
        }
    }
    fn connect(f: &mut Finance, outcome: Outcome) -> bool {
        let job = f.connect_binance(&"a1".repeat(32), &"b2".repeat(32));
        let done = job.unwrap().run_with(|_| outcome);
        f.finish_binance(done)
    }
    /// The saved key is not in Keychain here, so answer for it.
    fn refresh(f: &mut Finance, outcome: Outcome) {
        assert!(f.refresh_binance().is_some());
        f.finish_binance(CoinCompletion {
            outcome,
            new: false,
        });
    }

    #[test]
    fn a_connected_key_brings_coins_and_disconnecting_removes_them() {
        let mut f = Finance::default();
        assert!(f.refresh_binance().is_none() && f.binance().total().is_none());
        let coins = vec![
            coin("ADA", "10", Some("0.5")),
            coin("BTC", "0.5", Some("80000")),
            coin("DUST", "0.001", Some("0.5")),
            coin("MYSTERY", "3", None),
        ];
        assert!(connect(&mut f, found(coins)));
        assert!(f.binance().connected && !f.binance().busy);
        let names: Vec<_> = f.binance().coins().iter().map(|c| &*c.asset).collect();
        assert_eq!(names, ["BTC", "ADA"]);
        assert_eq!(f.binance().total(), Some(4_000_500));
        // Reading it back gives the same.
        let again = Binance::load(&f.store).unwrap();
        assert_eq!(again.saved, f.binance.saved);

        // Not while an answer is on its way, or the key could come back.
        let job = f.refresh_binance();
        assert_eq!(f.disconnect_binance(), Err(BUSY));
        assert!(job.is_some() && f.refresh_binance().is_none());
        f.binance.busy = false;
        f.disconnect_binance().unwrap();
        assert!(!f.binance().connected && f.binance().coins().is_empty());
        assert!(f.store.binance().unwrap().is_none());
    }

    #[test]
    fn a_refused_key_is_not_connected() {
        let mut f = Finance::default();
        assert!(f.connect_binance("short", "").is_err());
        assert!(!f.binance().busy);
        for reason in ["This key can withdraw.", KEY_REJECTED] {
            assert!(!connect(&mut f, failed(false, reason, None)));
            assert_eq!(f.binance().message, Some(reason));
            assert!(!f.binance().connected && f.store.binance().unwrap().is_none());
        }
    }

    #[test]
    fn an_accepted_key_is_kept_when_the_balances_fail() {
        let mut f = Finance::default();
        assert!(connect(&mut f, failed(true, "No prices.", None)));
        assert!(f.binance().connected && f.binance().failed());
        // Unknown, and not zero.
        assert_eq!(f.binance().total(), None);
        refresh(&mut f, found(vec![]));
        assert_eq!(f.binance().total(), Some(0));
        assert_eq!(f.binance().message, None);
    }

    #[test]
    fn failures_keep_the_last_values() {
        let mut f = Finance::default();
        connect(&mut f, found(vec![coin("BTC", "1", Some("80000"))]));
        let before = f.binance.saved.clone();
        refresh(&mut f, failed(false, "Binance could not be reached.", None));
        assert_eq!(f.binance.saved, before);
        assert!(f.binance().failed());
        // A key that gained a permission is not used, and says why.
        refresh(&mut f, failed(false, "This key can trade.", None));
        assert_eq!(f.binance.saved, before);
        assert_eq!(f.binance().message, Some("This key can trade."));
    }

    #[test]
    fn a_pause_is_respected_and_is_not_an_error() {
        let mut f = Finance::default();
        connect(&mut f, found(vec![coin("BTC", "1", Some("80000"))]));
        refresh(&mut f, failed(true, LIMITED, Some(600)));
        assert!(!f.binance().failed() && f.binance().paused().is_some());
        assert!(f.refresh_binance().is_none());
        assert_eq!(f.binance().total(), Some(8_000_000));
        // Also after the app is opened again.
        assert!(Binance::load(&f.store).unwrap().paused().is_some());
        let key = ["a1", "b2"].map(|part| part.repeat(32));
        assert!(f.connect_binance(&key[0], &key[1]).is_err());
        f.binance.saved.retry_at = Some(now() - 1);
        refresh(&mut f, found(vec![]));
        assert_eq!(f.binance().paused(), None);
    }

    #[test]
    fn deleting_the_other_investments_keeps_binance() {
        let mut f = Finance::default();
        connect(&mut f, found(vec![coin("BTC", "1", Some("80000"))]));
        f.track_investments().unwrap();
        f.delete_investments().unwrap();
        assert!(f.binance().connected && f.store.binance().unwrap().is_some());
    }
}
