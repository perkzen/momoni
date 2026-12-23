//! The Settings section that chooses between light, dark and whatever the Mac uses.
use super::{
    components::{card, row},
    screens::settings::note,
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use momoni_services::Appearance;

const CHOICES: [(Appearance, &str); 3] = [
    (Appearance::System, "System"),
    (Appearance::Light, "Light"),
    (Appearance::Dark, "Dark"),
];
const PREVIEW: f32 = 124.;

/// Applies to the whole app, so the title bar and native dialogs match.
pub(crate) fn apply(choice: Appearance, cx: &App) {
    cx.set_window_appearance(match choice {
        Appearance::System => None,
        Appearance::Light => Some(WindowAppearance::Light),
        Appearance::Dark => Some(WindowAppearance::Dark),
    });
}

/// A small Momoni window in one theme.
fn window(t: Theme) -> Div {
    let line = |width: f32, alpha: f32| {
        div()
            .h(px(5.))
            .w(relative(width))
            .rounded_full()
            .bg(rgb(t.ink).alpha(alpha))
    };
    let tile = || {
        div()
            .flex_1()
            .h_full()
            .rounded(px(6.))
            .bg(rgb(t.rail))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(5.))
    };
    div()
        .h_full()
        .bg(rgb(t.page))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(9.))
        .child(line(0.34, 0.85))
        .child(
            div()
                .flex()
                .gap(px(7.))
                .h(px(34.))
                .child(tile().child(line(0.5, 0.25)).child(line(0.8, 0.7)))
                .child(tile().child(line(0.5, 0.25)).child(line(0.65, 0.7))),
        )
        .child(
            div().flex().flex_1().child(
                tile()
                    .child(line(0.9, 0.18))
                    .child(line(0.7, 0.18))
                    .child(line(0.8, 0.18)),
            ),
        )
}

/// What a choice looks like. The one that follows the Mac shows both halves.
fn preview(choice: Appearance) -> Div {
    let themes: &[bool] = match choice {
        Appearance::Light => &[false],
        Appearance::Dark => &[true],
        Appearance::System => &[false, true],
    };
    div()
        .flex()
        .h(px(PREVIEW))
        // A parent does not cut the corners of what is in it.
        .children(themes.iter().enumerate().map(|(i, dark)| {
            window(Theme::new(*dark))
                .flex_1()
                .min_w_0()
                .when(i == 0, |d| d.rounded_l(px(12.)))
                .when(i + 1 == themes.len(), |d| d.rounded_r(px(12.)))
        }))
}

impl Dashboard {
    fn choose_appearance(&mut self, choice: Appearance, cx: &mut Context<Self>) {
        self.appearance_error = self.finance.set_appearance(choice).err();
        apply(self.finance.appearance(), cx);
        cx.notify();
    }

    pub(super) fn appearance_settings(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let chosen = self.finance.appearance();
        let options = CHOICES.map(|(choice, name)| {
            let on = choice == chosen;
            div()
                .id(name)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .focusable()
                .tab_stop(true)
                .flex_1()
                .min_w_0()
                .rounded(px(16.))
                .border_2()
                .border_color(rgba(0))
                .focus_visible(|r| r.bg(rgb(t.active)))
                .cursor_pointer()
                .active(|r| r.opacity(0.75))
                .child(
                    div()
                        .p(px(3.))
                        .rounded(px(17.))
                        .border_2()
                        .border_color(if on { rgb(t.ink) } else { rgba(0) })
                        .child(
                            div()
                                .rounded(px(13.))
                                .border_1()
                                .border_color(rgb(t.ink).alpha(0.12))
                                .child(preview(choice)),
                        ),
                )
                .child(
                    row()
                        .justify_center()
                        .py(px(10.))
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if on { t.ink } else { t.muted }))
                        .child(name),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.choose_appearance(choice, cx)))
        });
        div()
            .child(
                card(t)
                    .id("theme")
                    .role(Role::RadioGroup)
                    .aria_label("Theme")
                    .flex()
                    .gap_3()
                    .px(px(16.))
                    .pt(px(16.))
                    .pb(px(6.))
                    .children(options),
            )
            .children(
                self.appearance_error
                    .map(|error| note(error, t).text_color(rgb(t.warn()))),
            )
            .child(note("System follows light and dark on your Mac.", t))
    }
}
