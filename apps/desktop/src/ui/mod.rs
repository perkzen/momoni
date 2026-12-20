use gpui::{prelude::*, *};
mod components;
mod management;
pub(crate) use management::BankOverlay;
mod motion;
mod screens;
mod sidebar;
mod theme;

use crate::Dashboard;
pub(crate) use components::ProviderIcons;
pub(crate) use motion::Motion;
use std::time::Instant;
use theme::Theme;

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.icons.prepare(window.scale_factor(), cx);
        let t = Theme::new(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let p = self
            .transition
            .map_or(1., |start| (start.elapsed().as_secs_f32() / 0.18).min(1.));
        let offset = (1. - p).powi(3);
        if self
            .returning
            .is_some_and(|start| start.elapsed().as_secs_f32() >= 0.220)
        {
            self.selection = None;
            self.returning = None;
        }
        if (!self.reduced
            && !self.overview
            && self
                .connecting
                .is_some_and(|(i, _)| self.finance.connections()[i].choices().is_empty()))
            || self.returning.is_some()
            || (!self.reduced
                && self
                    .selection
                    .is_some_and(|(_, start)| start.elapsed().as_secs_f32() < 1.))
            || p < 1.
            || self.sidebar_width.running()
            || self.highlight.running()
            || self.hover.iter().any(Motion::running)
        {
            window.request_animation_frame();
        }
        let content = if let Some(reason) = self.startup_error {
            t.caption(reason)
        } else if self.overview {
            self.overview(t, cx)
        } else {
            self.integrations(t, cx)
        };
        div()
            .size_full()
            .relative()
            .flex()
            .bg(rgb(t.paper))
            .text_color(rgb(t.ink))
            .text_size(px(15.))
            .child(self.sidebar(t, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .id(if self.overview {
                        "overview"
                    } else {
                        "integrations"
                    })
                    .overflow_y_scroll()
                    .child(
                        div().flex().justify_center().p(px(42.)).child(
                            div()
                                .w_full()
                                .max_w(px(if self.overview { 740. } else { 440. }))
                                .when(!self.overview, |d| {
                                    d.min_h(window.viewport_size().height - px(84.))
                                        .flex()
                                        .flex_col()
                                        .justify_center()
                                })
                                .relative()
                                .top(px(if self.reduced { 0. } else { offset * 5. }))
                                .opacity(1. - offset * 0.55)
                                .child(content),
                        ),
                    ),
            )
            .when_some(self.overlay.as_ref(), |root, overlay| {
                root.child(self.bank_overlay(overlay, t, window, cx))
            })
    }
}

impl Dashboard {
    pub fn navigate(&mut self, overview: bool) {
        self.overlay = None;
        self.selection = None;
        self.returning = None;
        if self.overview == overview {
            return;
        }
        self.overview = overview;
        self.transition = Some(Instant::now());
        self.highlight
            .set(overview, if self.reduced { 0. } else { 0.18 });
        self.hover = Default::default();
    }
}
