use gpui::{prelude::*, *};
#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub(super) paper: u32,
    pub(super) rail: u32,
    pub(super) ink: u32,
    pub(super) muted: u32,
    pub(super) rule: u32,
    pub(super) active: u32,
}
impl Theme {
    pub(super) fn new(dark: bool) -> Self {
        if dark {
            Self {
                paper: 0x111112,
                rail: 0x19191b,
                ink: 0xf5f5f6,
                muted: 0xa2a2a8,
                rule: 0x303033,
                active: 0x303033,
            }
        } else {
            Self {
                paper: 0xffffff,
                rail: 0xf5f5f6,
                ink: 0x151517,
                muted: 0x68686e,
                rule: 0xe5e5e8,
                active: 0xe4e4e6,
            }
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
    /// Charts that are not about one category.
    pub(super) fn accent(self) -> u32 {
        if self.light() { 0x4a62c9 } else { 0x7f93ea }
    }
    pub(super) fn caption(self, s: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(14.))
            .text_color(rgb(self.muted))
            .child(s.into())
    }
    pub(super) fn button(self, primary: bool) -> Div {
        div()
            .px_4()
            .py_2()
            .rounded_full()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(rgb(if primary { self.ink } else { self.active }))
            .text_color(rgb(if primary { self.paper } else { self.ink }))
            .cursor_pointer()
            .hover(|h| h.opacity(0.86))
    }
}
