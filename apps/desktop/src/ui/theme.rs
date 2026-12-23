use super::components::{Glow, PILL};
use gpui::{prelude::*, *};
/// Where investments are.
#[derive(Clone, Copy)]
pub(super) enum Account {
    Shares,
    Coins,
    Inr,
}
/// What cards are made of.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cards {
    Flat,
    /// Flat over a pattern, with a thin edge where both are equally dark.
    Edged,
    /// Glass over a pattern.
    Glass,
}
#[derive(Clone, Copy)]
pub(super) struct Theme {
    /// The window behind everything.
    pub(super) page: u32,
    /// Text on ink. The light theme is recognized by it.
    pub(super) paper: u32,
    /// Cards.
    pub(super) rail: u32,
    /// Menus and dialogs, which lie above cards.
    pub(super) raised: u32,
    pub(super) ink: u32,
    pub(super) muted: u32,
    pub(super) rule: u32,
    pub(super) active: u32,
    pub(super) cards: Cards,
}
impl Theme {
    pub(super) fn new(dark: bool) -> Self {
        if dark {
            Self {
                page: 0x0b0c0e,
                paper: 0x101114,
                rail: 0x17181b,
                raised: 0x202125,
                ink: 0xf7f8fa,
                muted: 0x9da0a9,
                rule: 0x2f3137,
                active: 0x2d2f35,
                cards: Cards::Flat,
            }
        } else {
            Self {
                page: 0xf4f5f7,
                paper: 0xffffff,
                rail: 0xffffff,
                raised: 0xffffff,
                ink: 0x151517,
                muted: 0x60636d,
                rule: 0xe2e4e9,
                active: 0xe9eaee,
                cards: Cards::Flat,
            }
        }
    }
    /// `rail` stays what a card looks like, glass on average, for the few things
    /// that have to match the card they lie on.
    pub(super) fn over_pattern(self, glass: bool) -> Self {
        let (cards, rail) = match (glass, self.light()) {
            (true, true) => (Cards::Glass, 0xf6f7f9),
            (true, false) => (Cards::Glass, 0x222327),
            (false, true) => (Cards::Edged, self.rail),
            (false, false) => (Cards::Edged, 0x1b1c20),
        };
        // Has to stand out from glass as much as it does from a flat card.
        let active = match (glass, self.light()) {
            (true, true) => 0xdfe1e6,
            (true, false) => 0x43454c,
            (false, _) => self.active,
        };
        Self {
            rail,
            active,
            cards,
            ..self
        }
    }
    pub(super) fn light(self) -> bool {
        self.paper == 0xffffff
    }
    /// One steady hue per category, shared by icons, ribbons and bars.
    pub(super) fn category(self, name: &str) -> u32 {
        let (dark, light) = match name {
            "Groceries" => (0x3fc8a1, 0x048f70),
            "Dining" => (0xf6825f, 0xc65029),
            "Transport" => (0x35b2fc, 0x0482c0),
            "Shopping" => (0xa27dfa, 0x774bcb),
            "Travel" => (0x09bbda, 0x0389a0),
            "Health" => (0xf67c8e, 0xc64961),
            "Entertainment" => (0xd684db, 0xa853ad),
            "Fuel" => (0xdab327, 0xa98904),
            "Subscriptions" => (0x9a9bfe, 0x6e6ad5),
            "Bills" => (0x06c1b2, 0x018d82),
            "Taxes" => (0xf9b134, 0xd28f00),
            "Cash" => (0x46bc69, 0x05893e),
            "People" => (0xfe799d, 0xd94b78),
            "Bank" => (0x77a6fe, 0x4376d8),
            // Everything else stays neutral.
            _ => (0x808693, 0x747a87),
        };
        if self.light() { light } else { dark }
    }
    /// One hue per investment account, away from the ones of categories. Cash
    /// has the accent.
    pub(super) fn account(self, account: Account) -> u32 {
        let (dark, light) = match account {
            Account::Shares => (0x5bbcf5, 0x1f86c9),
            Account::Coins => (0xc3a4f7, 0x8a5fd0),
            Account::Inr => (0x4fd0b5, 0x12917a),
        };
        if self.light() { light } else { dark }
    }
    /// Connected, on.
    pub(super) fn good(self) -> u32 {
        if self.light() { 0x16814c } else { 0x50c88a }
    }
    /// Needs a look, but nothing is lost.
    pub(super) fn warn(self) -> u32 {
        if self.light() { 0xb85806 } else { 0xffb454 }
    }
    /// Errors, and actions that remove something.
    pub(super) fn bad(self) -> u32 {
        if self.light() { 0xbd3535 } else { 0xff8585 }
    }
    /// Money that came in. Quieter than `good`, because it repeats in lists.
    pub(super) fn gain(self) -> u32 {
        if self.light() { 0x19744e } else { 0x79c6a1 }
    }
    /// An investment worth less than it cost. Quiet like `gain`, `bad` is for errors.
    pub(super) fn loss(self) -> u32 {
        if self.light() { 0xa84a47 } else { 0xe29c96 }
    }
    /// Charts that are not about one category.
    pub(super) fn accent(self) -> u32 {
        if self.light() { 0x4a62c9 } else { 0x99aefb }
    }
    pub(super) fn caption(self, s: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(14.))
            .text_color(rgb(self.muted))
            .child(s.into())
    }
    pub(super) fn button(self, id: impl Into<ElementId>, primary: bool) -> Stateful<Div> {
        let (fill, text) = if primary {
            (self.ink, self.paper)
        } else {
            (self.active, self.ink)
        };
        div()
            .id(id)
            .role(Role::Button)
            .focusable()
            .tab_stop(true)
            .focus_visible(|r| r.underline())
            .px_4()
            .py_2()
            .rounded_full()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(rgb(fill))
            .text_color(rgb(text))
            .cursor_pointer()
            .glow(rgb(text).alpha(if primary { 0.16 } else { 0.08 }), PILL)
            .active(|r| r.opacity(0.74).top(px(1.)))
    }
}
