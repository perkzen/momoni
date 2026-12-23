//! The Settings section for the theme, the pattern behind pages and glass cards.
use super::{
    backdrop,
    components::{card, reveal, setting, switch},
    screens::settings::note,
    theme::{Cards, Theme},
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use momoni_services::{Appearance, Pattern};
use std::sync::Arc;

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

/// A small Momoni window in one theme, maybe over a pattern.
fn window(t: Theme, pattern: Option<Arc<RenderImage>>) -> Div {
    let line = |width: f32, alpha: f32| {
        div()
            .h(px(5.))
            .w(relative(width))
            .rounded_full()
            .bg(rgb(t.ink).alpha(alpha))
    };
    let tile_color = if t.cards == Cards::Glass {
        rgb(0xffffff).alpha(if t.light() { 0.6 } else { 0.1 })
    } else {
        rgb(t.rail)
    };
    let tile = || {
        div()
            .flex_1()
            .h_full()
            .rounded(px(6.))
            .bg(tile_color)
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(5.))
    };
    div()
        .relative()
        .h_full()
        .bg(rgb(t.page))
        .children(pattern.map(|image| {
            img(image)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded(px(12.))
        }))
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
            window(Theme::new(*dark), None)
                .flex_1()
                .min_w_0()
                .when(i == 0, |d| d.rounded_l(px(12.)))
                .when(i + 1 == themes.len(), |d| d.rounded_r(px(12.)))
        }))
}

/// Small pictures of the patterns, light and dark. They are drawn away from the
/// main thread when Settings opens, before anyone gets to Appearance.
#[derive(Default)]
pub(crate) struct Patterns {
    scale: Option<f32>,
    images: [Vec<Arc<RenderImage>>; 2],
}

impl Dashboard {
    pub(super) fn prepare_patterns(&mut self, scale: f32, cx: &mut Context<Self>) {
        if self.patterns.scale.replace(scale) == Some(scale) {
            return;
        }
        let drawing = [false, true].map(|light| {
            Pattern::ALL.map(|pattern| {
                let renderer = cx.svg_renderer();
                cx.background_executor()
                    .spawn(async move { backdrop::preview(pattern, light, scale, &renderer) })
            })
        });
        cx.spawn(async move |this, cx| {
            let mut images = [vec![], vec![]];
            for (images, drawing) in images.iter_mut().zip(drawing) {
                for image in drawing {
                    images.push(image.await);
                }
            }
            let _ = this.update(cx, |this, cx| {
                if this.patterns.scale != Some(scale) {
                    return;
                }
                let old = std::mem::replace(&mut this.patterns.images, images);
                for old in old.into_iter().flatten() {
                    cx.drop_image(old, None);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn pattern_name(pattern: Pattern) -> &'static str {
    match pattern {
        Pattern::Plain => "Plain",
        Pattern::Graphite => "Graphite",
        Pattern::Waves => "Waves",
        Pattern::Silk => "Silk",
        Pattern::Contours => "Contours",
        Pattern::Rings => "Rings",
        Pattern::Dots => "Dots",
    }
}

/// The theme in words, and the pattern when there is one.
pub(super) fn summary(theme: Appearance, pattern: Pattern) -> String {
    let theme = match theme {
        Appearance::System => "Follows your Mac",
        Appearance::Light => "Light",
        Appearance::Dark => "Dark",
    };
    match pattern {
        Pattern::Plain => theme.into(),
        pattern => format!("{theme}, {}", pattern_name(pattern)),
    }
}

/// One picture to choose, with its name below.
fn option(t: Theme, name: &'static str, on: bool, picture: impl IntoElement) -> Stateful<Div> {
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
                        .child(picture),
                ),
        )
        .child(
            div()
                .text_center()
                .py(px(10.))
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if on { t.ink } else { t.muted }))
                .child(name),
        )
}

/// Options side by side.
fn options(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_col()
        .px(px(16.))
        .pt(px(16.))
        .pb(px(6.))
}

impl Dashboard {
    fn choose_appearance(&mut self, choice: Appearance, cx: &mut Context<Self>) {
        self.appearance_error = self.finance.set_appearance(choice).err();
        apply(self.finance.appearance(), cx);
        cx.notify();
    }

    fn choose_pattern(&mut self, choice: Pattern, cx: &mut Context<Self>) {
        self.appearance_error = self.finance.set_pattern(choice).err();
        let time = if self.moves() { 0.2 } else { 0. };
        self.glass_row
            .set(self.finance.pattern() != Pattern::Plain, time);
        cx.notify();
    }

    fn switch_glass(&mut self, cx: &mut Context<Self>) {
        self.appearance_error = self.finance.set_glass(!self.finance.glass()).err();
        let time = if self.moves() { 0.16 } else { 0. };
        self.glass_switch.set(self.finance.glass(), time);
        cx.notify();
    }

    pub(super) fn appearance_settings(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let theme = CHOICES.map(|(choice, name)| {
            option(
                t,
                name,
                choice == self.finance.appearance(),
                preview(choice),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.choose_appearance(choice, cx)))
            .on_hover(cx.listener(move |this, over, window, cx| {
                let light = choice == Appearance::Light;
                if *over && choice != Appearance::System {
                    let pattern = this.finance.pattern();
                    backdrop::expect(pattern, light, window.scale_factor(), cx);
                }
            }))
        });
        let chosen = self.finance.pattern();
        let glass = self.finance.glass();
        let patterns = Pattern::ALL.into_iter().enumerate().map(|(i, choice)| {
            let plain = Theme::new(!t.light());
            let (look, image) = if choice == Pattern::Plain {
                (plain, None)
            } else {
                (
                    plain.over_pattern(glass),
                    self.patterns.images[usize::from(t.light())].get(i),
                )
            };
            let picture = window(look, image.cloned()).h(px(PREVIEW)).rounded(px(12.));
            option(t, pattern_name(choice), choice == chosen, picture)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_pattern(choice, cx)))
                .on_hover(cx.listener(move |_, over, window, cx| {
                    if *over {
                        backdrop::expect(choice, t.light(), window.scale_factor(), cx);
                    }
                }))
        });
        let patterns = div().grid().grid_cols(4).gap_x_3().children(patterns);
        let shown = self.glass_row.value();
        let row = setting(
            self.icons.marks.setting_icon("Glass"),
            "Glass cards",
            "The pattern shows softly through every card",
            t,
        )
        .child(
            switch(t, "glass", "Glass cards", glass, self.glass_switch.value())
                .on_click(cx.listener(|this, _, _, cx| this.switch_glass(cx))),
        );
        div()
            .child(
                card(t)
                    .child(options("theme", "Theme").child(div().flex().gap_3().children(theme))),
            )
            .child(note("System follows light and dark on your Mac.", t))
            .child(
                card(t)
                    .mt_6()
                    .child(options("pattern", "Background").child(patterns))
                    .when(shown > 0., |d| {
                        d.child(
                            div()
                                .px(px(6.))
                                .pb(px(6.))
                                .child(reveal(t, shown, vec![row])),
                        )
                    }),
            )
            .children(
                self.appearance_error
                    .map(|error| note(error, t).text_color(rgb(t.warn()))),
            )
            .child(note("The background lies behind every page.", t))
    }
}

#[cfg(test)]
mod tests {
    use super::{Appearance, Pattern, summary};

    #[test]
    fn settings_names_the_pattern_only_when_there_is_one() {
        for (theme, pattern, text) in [
            (Appearance::System, Pattern::Plain, "Follows your Mac"),
            (Appearance::System, Pattern::Silk, "Follows your Mac, Silk"),
            (Appearance::Dark, Pattern::Dots, "Dark, Dots"),
        ] {
            assert_eq!(summary(theme, pattern), text);
        }
    }
}
