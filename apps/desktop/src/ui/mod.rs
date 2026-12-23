use gpui::{prelude::*, *};
mod backdrop;
pub(crate) use backdrop::Backdrop;
mod components;
mod insights;
pub(crate) use insights::Filters;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Page {
    Overview,
    Transactions,
    Spending,
    Investments,
    #[default]
    Settings,
}
impl Page {
    pub(crate) const ALL: [(Self, &'static str); 5] = [
        (Self::Overview, "Overview"),
        (Self::Transactions, "Transactions"),
        (Self::Spending, "Spending"),
        (Self::Investments, "Investments"),
        (Self::Settings, "Settings"),
    ];
}
mod appearance;
mod assistants;
mod binance;
pub(crate) use appearance::{AppearanceSetting, apply as apply_appearance};
pub(crate) use assistants::Assistants;
pub(crate) use binance::BinanceSetup;
mod import;
pub(crate) use import::Notice;
mod lock;
pub(crate) use lock::Guard;
mod management;
mod merchants;
pub(crate) use management::BankOverlay;
mod motion;
mod screens;
pub(crate) use screens::{investments::Allocation, overview::Overview};
mod sidebar;
mod theme;

use crate::Dashboard;
pub(crate) use components::ProviderIcons;
use momoni_services::Appearance;
pub(crate) use motion::Motion;
use std::time::Instant;
use theme::Theme;

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.icons.prepare(window.scale_factor(), cx);
        if self.guard.animating()
            || self.assistants.animating()
            || self.appearance.animating()
            || self.notice_moves()
        {
            window.request_animation_frame();
        }
        // Keep Tab dispatch on the dashboard even before the first click and
        // after the focused page or search field goes away.
        let root_focus = self.root_focus.get_or_insert_with(|| cx.focus_handle());
        if window.focused(cx).is_none() {
            root_focus.focus(window, cx);
        }
        let root_focus = root_focus.clone();
        // The window only takes over a saved choice after its first frame.
        let t = Theme::new(match self.finance.appearance() {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        });
        if let Some(screen) = self.lock_screen(t, window, cx) {
            // The pointer leaves the sidebar unnoticed while it is not there.
            self.nav_hover = Default::default();
            return screen.into_any_element();
        }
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
            && self.page == Page::Settings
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
            || self.allocation.animating()
            || self.hover.iter().any(Motion::running)
            || self.nav_hover.iter().any(Motion::running)
            || (!self.reduced
                && self.page == Page::Settings
                && self.binance.animating(self.finance.binance().busy))
        {
            window.request_animation_frame();
        }
        let content = if let Some(reason) = self.startup_error {
            t.caption(reason)
        } else {
            match self.page {
                Page::Overview => self.home(t, cx),
                Page::Investments => self.investments(t, cx),
                Page::Settings => self.settings(t, cx),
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
            .child(self.activity_watch())
            .child(self.backdrop.render(t, cx))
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
                    .on_scroll(cx.listener(|this, _, _, cx| {
                        if this.filters.close_menu() {
                            cx.notify();
                        }
                    }))
                    .child(
                        div().flex().justify_center().p(px(32.)).child(
                            div()
                                .w_full()
                                .max_w(px(960.))
                                .relative()
                                .top(px(if self.reduced { 0. } else { offset * 5. }))
                                .opacity(1. - offset * 0.55)
                                .child(content),
                        ),
                    ),
            )
            .on_drop(cx.listener(|this, paths, _, cx| this.drop_files(paths, cx)))
            .child(self.drop_hint(t))
            .children(self.category_editor(t, window, cx))
            .children(self.pin_dialog(t, window, cx))
            .when_some(self.overlay.as_ref(), |root, overlay| {
                root.child(self.bank_overlay(overlay, t, window, cx))
            })
            .children(self.toast(t, cx))
            .into_any_element()
    }
}

impl Dashboard {
    pub(crate) fn start_page(&mut self, restored: bool) {
        self.page = if restored {
            Page::Overview
        } else {
            Page::Settings
        };
        self.highlight.target(self.page as usize as f32, 0.);
    }

    pub fn navigate(&mut self, overview: bool) {
        self.go(if overview {
            Page::Overview
        } else {
            Page::Settings
        });
    }
    /// Escape closes the topmost thing, then steps out of a chart selection.
    pub fn escape(&mut self) {
        if self.guard.locked()
            || self.guard.close_dialog()
            || self.overlay.take().is_some()
            || self.filters.close_top()
        {
            return;
        }
        match self.page {
            Page::Spending => self.spending_back(false),
            Page::Settings => {
                self.binance.close();
                self.selection = None;
                self.returning = None;
            }
            _ => {}
        }
    }
    fn go(&mut self, page: Page) {
        if self.page == Page::Transactions && self.page != page {
            self.filters.reset_scope();
        } else {
            self.filters.dismiss();
        }
        self.overlay = None;
        self.investing = None;
        self.overview.clear_hover();
        self.allocation.clear_hover();
        self.binance.close();
        self.selection = None;
        self.returning = None;
        if self.page == page {
            self.filters.spending_root();
            return;
        }
        if self.page == Page::Spending {
            self.filters.clear_report();
        }
        // The highlight only slides between adjacent rows in the top group.
        let slide = !self.reduced && self.page != Page::Settings && page != Page::Settings;
        if page == Page::Investments && !self.reduced {
            self.allocation.open();
        }
        self.page = page;
        self.transition = (!self.reduced).then(Instant::now);
        self.highlight
            .target(page as usize as f32, if slide { 0.18 } else { 0. });
        self.hover = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::{Dashboard, Instant, Page};

    #[test]
    fn sidebar_starts_on_the_visible_page() {
        let mut dashboard = Dashboard::default();
        for (restored, page) in [(false, Page::Settings), (true, Page::Overview)] {
            dashboard.start_page(restored);
            assert!(dashboard.page == page);
            assert_eq!(dashboard.highlight.value(), page as usize as f32);
            assert!(!dashboard.highlight.running());
        }
    }

    #[test]
    fn escape_leaves_bank_setup_without_leaving_settings() {
        let mut dashboard = Dashboard {
            selection: Some((0, Instant::now())),
            ..Default::default()
        };
        dashboard.escape();
        assert!(dashboard.selection.is_none());
        assert!(dashboard.page == Page::Settings);
    }
}
