//! What Settings shows in place of its list. Only one of these at a time.
use super::Page;
use crate::Dashboard;
use gpui::Task;
use std::{collections::BTreeSet, time::Instant};

#[derive(Default)]
pub(crate) enum Setup {
    #[default]
    List,
    /// Explains a bank before it is connected.
    Bank {
        bank: usize,
        since: Instant,
        /// When Back was pressed. The page then fades into the list.
        back: Option<Instant>,
    },
    /// The steps for a Binance key.
    Binance { since: Instant },
    /// A bank is being connected. This also goes on while another page is open.
    Connecting {
        bank: usize,
        since: Instant,
        /// The accounts picked for import, when the bank shares several.
        chosen: BTreeSet<usize>,
        /// Waits for the browser to return. Dropping it stops listening.
        receiver: Option<Task<()>>,
    },
}

impl Setup {
    pub(super) fn bank(bank: usize) -> Self {
        Self::Bank {
            bank,
            since: Instant::now(),
            back: None,
        }
    }

    pub(crate) fn connecting(bank: usize) -> Self {
        Self::Connecting {
            bank,
            since: Instant::now(),
            chosen: BTreeSet::new(),
            receiver: None,
        }
    }

    pub(crate) fn set_receiver(&mut self, task: Option<Task<()>>) {
        if let Self::Connecting { receiver, .. } = self {
            *receiver = task;
        }
    }

    pub(super) fn choose(&mut self, account: usize) {
        if let Self::Connecting { chosen, .. } = self
            && !chosen.insert(account)
        {
            chosen.remove(&account);
        }
    }

    /// Back to the list at once. Only Cancel ends a running connection.
    pub(super) fn leave(&mut self) {
        if !matches!(self, Self::Connecting { .. }) {
            *self = Self::List;
        }
    }

    pub(super) fn close_binance(&mut self) {
        if matches!(self, Self::Binance { .. }) {
            *self = Self::List;
        }
    }

    /// Show the list once a bank page has faded out.
    pub(super) fn finish_back(&mut self) {
        if matches!(self, Self::Bank { back: Some(start), .. } if start.elapsed().as_secs_f32() >= 0.220)
        {
            *self = Self::List;
        }
    }
}

impl Dashboard {
    pub(super) fn setup_moves(&self) -> bool {
        let opening = |since: &Instant| since.elapsed().as_secs_f32() < 1.;
        match &self.setup {
            Setup::List => false,
            Setup::Bank { back: Some(_), .. } => true,
            _ if self.reduced => false,
            Setup::Bank { since, .. } => opening(since),
            Setup::Binance { since } => self.finance.binance().busy || opening(since),
            Setup::Connecting { bank, .. } => {
                self.page == Page::Settings
                    && self.finance.connections()[*bank].choices().is_empty()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn on(setup: Setup) -> Dashboard {
        Dashboard {
            setup,
            ..Default::default()
        }
    }
    fn binance() -> Setup {
        Setup::Binance {
            since: Instant::now(),
        }
    }

    #[test]
    fn leaving_settings_or_escape_closes_a_page_but_not_a_running_connection() {
        let leave: [fn(&mut Dashboard); 3] = [
            |d| d.escape(),
            |d| d.go(Page::Overview),
            |d| d.go(Page::Settings),
        ];
        for leave in leave {
            for setup in [Setup::bank(0), binance()] {
                let mut d = on(setup);
                leave(&mut d);
                assert!(matches!(d.setup, Setup::List));
            }
            let mut d = on(Setup::connecting(1));
            d.setup.set_receiver(Some(Task::ready(())));
            d.setup.choose(2);
            leave(&mut d);
            let Setup::Connecting {
                bank: 1,
                chosen,
                receiver: Some(_),
                ..
            } = d.setup
            else {
                panic!("the connection must go on");
            };
            assert!(chosen.into_iter().eq([2]));
        }
        let mut d = on(Setup::bank(0));
        d.escape();
        assert!(d.page == Page::Settings, "escape stays on the page");
    }

    #[test]
    fn a_finished_binance_key_only_closes_its_own_page() {
        let mut setup = binance();
        setup.close_binance();
        assert!(matches!(setup, Setup::List));
        setup = Setup::connecting(0);
        setup.close_binance();
        assert!(matches!(setup, Setup::Connecting { .. }));
        setup = Setup::bank(0);
        setup.close_binance();
        assert!(matches!(setup, Setup::Bank { .. }));
    }

    #[test]
    fn a_bank_page_fades_out_before_the_list_shows() {
        let now = Instant::now();
        let going_back = |ago| Setup::Bank {
            bank: 0,
            since: now,
            back: now.checked_sub(Duration::from_millis(ago)),
        };
        let mut d = on(going_back(0));
        d.setup.finish_back();
        assert!(matches!(d.setup, Setup::Bank { .. }) && d.setup_moves());
        d = on(going_back(230));
        d.setup.finish_back();
        assert!(matches!(d.setup, Setup::List) && !d.setup_moves());
    }

    #[test]
    fn frames_are_only_drawn_while_something_moves() {
        let mut d = on(Setup::connecting(0));
        assert!(d.setup_moves());
        d.go(Page::Overview);
        assert!(!d.setup_moves(), "nothing to see on another page");
        let long_ago = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
        d = on(Setup::Binance { since: long_ago });
        assert!(!d.setup_moves(), "the logos have arrived");
        for setup in [Setup::bank(0), binance(), Setup::connecting(0)] {
            d = on(setup);
            assert!(d.setup_moves());
            d.reduced = true;
            assert!(!d.setup_moves());
        }
    }

    #[test]
    fn an_account_is_chosen_and_left_out_again() {
        let mut setup = Setup::connecting(0);
        for (pick, left) in [(1, vec![1]), (0, vec![0, 1]), (1, vec![0])] {
            setup.choose(pick);
            assert!(matches!(&setup, Setup::Connecting { chosen, .. } if chosen.iter().eq(&left)));
        }
    }
}
