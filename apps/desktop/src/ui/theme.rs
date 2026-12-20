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
