use gpui::{prelude::*, *};
mod components;
mod insights;
pub(crate) use insights::Filters;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Page {
    Overview,
    Transactions,
    Spending,
    #[default]
    Integrations,
}
impl Page {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Overview, "Overview"),
        (Self::Transactions, "Transactions"),
        (Self::Spending, "Spending"),
        (Self::Integrations, "Integrations"),
    ];
}
mod management;
mod merchants;
pub(crate) use management::BankOverlay;
mod motion;
mod screens;
pub(crate) use screens::overview::Overview;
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
        // Keep Tab dispatch on the dashboard even before the first click and
        // after the focused page or search field goes away.
        let root_focus = self.root_focus.get_or_insert_with(|| cx.focus_handle());
        if window.focused(cx).is_none() {
            root_focus.focus(window, cx);
        }
        let root_focus = root_focus.clone();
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
            && self.page == Page::Integrations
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
            || self.filters.animating()
            || self.overview.animating()
            || self.hover.iter().any(Motion::running)
        {
            window.request_animation_frame();
        }
        let content = if let Some(reason) = self.startup_error {
            t.caption(reason)
        } else {
            match self.page {
                Page::Overview => self.home(t, cx),
                Page::Integrations => self.integrations(t, cx),
                Page::Spending | Page::Transactions => self.insights(t, window, cx),
            }
        };
        div()
            .id("dashboard")
            .track_focus(&root_focus)
            .tab_stop(false)
            .size_full()
            .relative()
            .flex()
            .bg(rgb(t.paper))
            .text_color(rgb(t.ink))
            .text_size(px(15.))
            .on_action(cx.listener(|this, _: &crate::FocusNext, window, cx| {
                this.filters.close_menu();
                window.focus_next(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &crate::FocusPrevious, window, cx| {
                this.filters.close_menu();
                window.focus_prev(cx);
                cx.notify();
            }))
            .child(self.sidebar(t, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .id(("page", self.page as usize))
                    .overflow_y_scroll()
                    .when(self.page == Page::Spending, |d| {
                        d.track_scroll(self.filters.spending_scroll())
                    })
                    .when(self.page == Page::Transactions, |d| {
                        d.track_scroll(self.filters.list_scroll())
                    })
                    .on_scroll(cx.listener(|this, _, _, cx| {
                        if this.filters.close_menu() {
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .p(px(
                                if matches!(self.page, Page::Overview | Page::Spending) {
                                    32.
                                } else {
                                    42.
                                },
                            ))
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(match self.page {
                                        Page::Integrations => 440.,
                                        Page::Overview | Page::Spending => 960.,
                                        _ => 740.,
                                    }))
                                    .when(self.page == Page::Integrations, |d| {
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
        self.go(if overview {
            Page::Overview
        } else {
            Page::Integrations
        });
    }
    /// Escape closes the topmost thing, then steps out of a chart selection.
    pub fn escape(&mut self) {
        if self.overlay.take().is_none() && !self.filters.close_top() && self.page == Page::Spending
        {
            self.spending_back(false);
        }
    }
    fn go(&mut self, page: Page) {
        if self.page == Page::Transactions && self.page != page {
            self.filters.reset_scope();
        } else {
            self.filters.dismiss();
        }
        self.overlay = None;
        self.overview.clear_hover();
        self.selection = None;
        self.returning = None;
        if self.page == page {
            self.filters.spending_root();
            return;
        }
        if self.page == Page::Spending {
            self.filters.clear_report();
        }
        self.filters.list_scroll().set_offset(Point::default());
        self.page = page;
        self.transition = Some(Instant::now());
        self.highlight
            .target(page as usize as f32, if self.reduced { 0. } else { 0.18 });
        self.hover = Default::default();
    }
}
