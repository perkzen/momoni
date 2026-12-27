use super::components::{Glow, PILL};
use gpui::{prelude::*, *};
use momoni_services::view;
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
    fn shade(self, (dark, light): view::Shades) -> u32 {
        if self.light() { light } else { dark }
    }
    /// One steady hue per category, shared by icons, ribbons and bars.
    pub(super) fn category(self, name: &str) -> u32 {
        self.shade(view::category_shades(name))
    }
    /// One hue per investment account, away from the ones of categories. Cash
    /// has the accent.
    pub(super) fn account(self, account: Account) -> u32 {
        self.shade(match account {
            Account::Shares => view::SHARES,
            Account::Coins => view::COINS,
            Account::Inr => view::INR_HUE,
        })
    }
    /// Connected, on.
    pub(super) fn good(self) -> u32 {
        self.shade(view::GOOD)
    }
    /// Needs a look, but nothing is lost.
    pub(super) fn warn(self) -> u32 {
        self.shade(view::WARN)
    }
    /// Errors, and actions that remove something.
    pub(super) fn bad(self) -> u32 {
        self.shade(view::BAD)
    }
    /// Money that came in. Quieter than `good`, because it repeats in lists.
    pub(super) fn gain(self) -> u32 {
        self.shade(view::GAIN)
    }
    /// An investment worth less than it cost. Quiet like `gain`, `bad` is for errors.
    pub(super) fn loss(self) -> u32 {
        self.shade(view::LOSS)
    }
    /// Charts that are not about one category.
    pub(super) fn accent(self) -> u32 {
        self.shade(view::ACCENT)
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
