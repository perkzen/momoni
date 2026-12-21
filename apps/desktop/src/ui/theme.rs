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
            "Groceries" => (0x3db584, 0x199e6e),
            "Dining" => (0xd86b49, 0xbc5331),
            "Transport" => (0x549de5, 0x307bc0),
            "Shopping" => (0x9d7ddc, 0x7a59b4),
            "Travel" => (0x02aec6, 0x0390a4),
            "Health" => (0xdf7088, 0xbd516a),
            "Entertainment" => (0xcc75ba, 0xa55095),
            "Fuel" => (0xc59429, 0xb38309),
            "Subscriptions" => (0x7682e0, 0x555eb8),
            "Bills" => (0x30b4ad, 0x0d8c87),
            "Taxes" => (0xd68541, 0xbf7028),
            "Cash" => (0x84aa4d, 0x698e2f),
            "People" => (0xd678a7, 0xbc5f8e),
            "Bank" => (0x627a95, 0x496079),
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
