//! The Settings section that chooses between light, dark and whatever the Mac uses.
use super::{
    components::{row, section, section_card, setting},
    motion::Motion,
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
const CHOICE_WIDTH: f32 = 70.;

#[derive(Default)]
pub(crate) struct AppearanceSetting {
    /// Slides the highlight to the chosen option.
    thumb: Motion,
    error: Option<&'static str>,
}

impl AppearanceSetting {
    pub(crate) fn new(saved: Appearance) -> Self {
        let mut thumb = Motion::default();
        thumb.target(position(saved), 0.);
        Self { thumb, error: None }
    }
    pub(super) fn animating(&self) -> bool {
        self.thumb.running()
    }
}

fn position(choice: Appearance) -> f32 {
    let index = CHOICES.iter().position(|(c, _)| *c == choice);
    index.unwrap_or_default() as f32
}

/// Applies to the whole app, so the title bar and native dialogs match.
pub(crate) fn apply(choice: Appearance, cx: &App) {
    cx.set_window_appearance(match choice {
        Appearance::System => None,
        Appearance::Light => Some(WindowAppearance::Light),
        Appearance::Dark => Some(WindowAppearance::Dark),
    });
}

impl Dashboard {
    fn choose_appearance(&mut self, choice: Appearance, cx: &mut Context<Self>) {
        self.appearance.error = self.finance.set_appearance(choice).err();
        let saved = self.finance.appearance();
        let time = if self.reduced { 0. } else { 0.18 };
        self.appearance.thumb.target(position(saved), time);
        apply(saved, cx);
        cx.notify();
    }

    pub(super) fn appearance_settings(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let chosen = self.finance.appearance();
        let detail = match chosen {
            Appearance::System => "Follows your Mac",
            Appearance::Light => "Always light",
            Appearance::Dark => "Always dark",
        };
        let options = CHOICES.map(|(choice, name)| {
            let on = choice == chosen;
            row()
                .id(name)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .focusable()
                .tab_stop(true)
                .relative()
                .w(px(CHOICE_WIDTH))
                .h_full()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(rgba(0))
                .focus_visible(|r| r.border_color(rgb(t.ink)))
                .text_color(rgb(if on { t.ink } else { t.muted }))
                .cursor_pointer()
                .hover(|r| r.text_color(rgb(t.ink)))
                .active(|r| r.opacity(0.65))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_appearance(choice, cx)))
        });
        let thumb = div()
            .absolute()
            .top(px(3.))
            .left(px(3. + CHOICE_WIDTH * self.appearance.thumb.value()))
            .w(px(CHOICE_WIDTH))
            .h(px(28.))
            .rounded_full()
            .bg(rgb(if t.light() { 0xffffff } else { 0x4a4d56 }))
            .shadow_sm();
        section("Appearance", t).child(
            section_card(t)
                .child(
                    setting(self.icons.marks.setting_icon("Theme"), "Theme", detail, t).child(
                        row()
                            .id("theme")
                            .role(Role::RadioGroup)
                            .aria_label("Theme")
                            .relative()
                            .flex_shrink_0()
                            .h(px(34.))
                            .p(px(3.))
                            .rounded_full()
                            .bg(rgb(t.ink).alpha(0.085))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(thumb)
                            .children(options),
                    ),
                )
                .when_some(self.appearance.error, |d, error| {
                    d.child(t.caption(error).px_3().pb_3())
                }),
        )
    }
}
