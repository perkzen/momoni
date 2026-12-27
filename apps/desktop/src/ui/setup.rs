//! Where Settings is: its list, one section, or a page inside Integrations.
use super::{Page, motion::Origin, phone::Handover};
use crate::Dashboard;
use gpui::{ClickEvent, Task};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    Integrations,
    Appearance,
    Security,
    Phone,
    Assistants,
}

#[derive(Default)]
pub(crate) enum Setup {
    /// The list of sections.
    #[default]
    Top,
    Open(Section),
    /// Copying to the iPhone. Leaving this ends the code.
    Phone(Handover),
    /// Explains a bank before it is connected.
    Bank {
        bank: usize,
        since: Instant,
        /// When Back was pressed. The page then fades into Integrations.
        back: Option<Instant>,
    },
    /// The steps for a Binance key.
    Binance {
        since: Instant,
    },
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

    pub(super) fn binance() -> Self {
        Self::Binance {
            since: Instant::now(),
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

    /// Back to the list of sections. Only Cancel ends a running connection.
    pub(super) fn leave(&mut self) {
        if !matches!(self, Self::Connecting { .. }) {
            *self = Self::Top;
        }
    }

    /// The logos stand in place from the start.
    fn skip_intro(&mut self) {
        if let Self::Bank { since, .. } | Self::Binance { since } = self
            && let Some(earlier) = since.checked_sub(Duration::from_secs(1))
        {
            *since = earlier;
        }
    }

    /// One step back, at once.
    pub(super) fn step_back(&mut self) {
        match self {
            Self::Bank { .. } | Self::Binance { .. } => *self = Self::Open(Section::Integrations),
            Self::Phone(_) => *self = Self::Open(Section::Phone),
            _ => self.leave(),
        }
    }

    /// The section on screen.
    pub(super) fn section(&self) -> Option<Section> {
        match self {
            Self::Top => None,
            Self::Open(section) => Some(*section),
            Self::Phone(_) => Some(Section::Phone),
            _ => Some(Section::Integrations),
        }
    }

    /// Pages with the same number share their scroll position.
    pub(super) fn place(&self) -> usize {
        match self {
            Self::Top => 0,
            Self::Binance { .. } => 1,
            Self::Connecting { .. } => 2,
            // A bank page fades into the list that it was opened from.
            Self::Bank { .. } => 3,
            Self::Open(section) => 3 + *section as usize,
            Self::Phone(_) => 3 + Section::Phone as usize,
        }
    }

    pub(super) fn close_binance(&mut self) {
        if matches!(self, Self::Binance { .. }) {
            *self = Self::Open(Section::Integrations);
        }
    }

    /// Show Integrations once a bank page has faded out.
    pub(super) fn finish_back(&mut self) {
        if matches!(self, Self::Bank { back: Some(start), .. } if start.elapsed().as_secs_f32() >= 0.220)
        {
            *self = Self::Open(Section::Integrations);
        }
    }
}

impl Dashboard {
    pub(super) fn open_settings(&mut self, section: Section) {
        self.go(Page::Settings);
        if matches!(self.setup, Setup::Top) {
            self.setup = Setup::Open(section);
        }
    }

    /// Show another page of Settings. It appears at once after a key press.
    pub(super) fn show_setup(&mut self, mut setup: Setup, event: &ClickEvent) {
        if event.is_keyboard() {
            setup.skip_intro();
        }
        self.setup = setup;
        self.setup_shown(Origin::Right, event);
    }

    /// The arrow above a page of Settings.
    pub(super) fn setup_back(&mut self, event: &ClickEvent) {
        match &mut self.setup {
            Setup::Bank { back: Some(_), .. } => {}
            Setup::Bank { back, .. } if !self.reduced && !event.is_keyboard() => {
                *back = Some(Instant::now());
            }
            setup => {
                setup.step_back();
                self.setup_shown(Origin::Left, event);
            }
        }
    }

    fn setup_shown(&mut self, from: Origin, event: &ClickEvent) {
        self.investing = None;
        self.hover = Default::default();
        self.binance_hover = Default::default();
        self.arrival
            .start(from, !self.reduced && !event.is_keyboard());
    }

    pub(super) fn setup_moves(&self) -> bool {
        let opening = |since: &Instant| since.elapsed().as_secs_f32() < 1.;
        match &self.setup {
            Setup::Top | Setup::Open(_) | Setup::Phone(_) => false,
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

    fn on(setup: Setup) -> Dashboard {
        Dashboard {
            setup,
            ..Default::default()
        }
    }

    const INTEGRATIONS: Setup = Setup::Open(Section::Integrations);

    #[test]
    fn escape_goes_one_step_back_and_leaving_goes_to_the_top() {
        for setup in [Setup::bank(0), Setup::binance()] {
            let mut d = on(setup);
            d.escape();
            assert_eq!(d.setup.section(), Some(Section::Integrations));
            assert!(matches!(d.setup, Setup::Open(_)));
            d.escape();
            assert!(matches!(d.setup, Setup::Top));
            d.escape();
            assert!(d.page == Page::Settings, "escape stays on the page");
        }
        for page in [Page::Overview, Page::Settings] {
            for setup in [Setup::bank(0), Setup::binance(), INTEGRATIONS] {
                let mut d = on(setup);
                d.go(page);
                assert!(matches!(d.setup, Setup::Top));
            }
        }
    }

    #[test]
    fn a_running_connection_only_ends_with_cancel() {
        let leave: [fn(&mut Dashboard); 5] = [
            |d| d.escape(),
            |d| d.go(Page::Overview),
            |d| d.go(Page::Settings),
            |d| d.open_settings(Section::Security),
            |d| d.setup_back(&ClickEvent::Mouse(Default::default())),
        ];
        for leave in leave {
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
    }

    #[test]
    fn a_link_into_settings_opens_its_section() {
        for page in [Page::Overview, Page::Settings] {
            let mut d = on(Setup::Open(Section::Appearance));
            d.page = page;
            d.open_settings(Section::Security);
            assert!(d.page == Page::Settings);
            assert_eq!(d.setup.section(), Some(Section::Security));
        }
    }

    #[test]
    fn a_section_opens_smoothly_but_not_from_the_keyboard() {
        let mut d = on(Setup::Top);
        d.show_setup(INTEGRATIONS, &ClickEvent::Mouse(Default::default()));
        assert!(d.arrival.running() && d.arrival.from() == Origin::Right);
        d.setup_back(&ClickEvent::Mouse(Default::default()));
        assert!(d.arrival.running() && d.arrival.from() == Origin::Left);
        d.setup_back(&ClickEvent::Keyboard(Default::default()));
        assert!(matches!(d.setup, Setup::Top) && !d.arrival.running());
        d.show_setup(Setup::bank(0), &ClickEvent::Keyboard(Default::default()));
        assert!(!d.arrival.running() && !d.setup_moves());
    }

    #[test]
    fn a_finished_binance_key_only_closes_its_own_page() {
        let mut setup = Setup::binance();
        setup.close_binance();
        assert!(matches!(setup, Setup::Open(Section::Integrations)));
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
        assert!(matches!(d.setup, Setup::Open(Section::Integrations)) && !d.setup_moves());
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
        for setup in [Setup::bank(0), Setup::binance(), Setup::connecting(0)] {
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
