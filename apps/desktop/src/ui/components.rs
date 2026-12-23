use super::{Page, theme::Theme};
use crate::BANKS;
use gpui::{prelude::*, *};
pub(super) fn row() -> Div {
    div().flex().items_center()
}
fn silver() -> Background {
    linear_gradient(
        125.,
        linear_color_stop(rgb(0xeeeeef), 0.),
        linear_color_stop(rgb(0x797980), 1.),
    )
}
pub(super) fn mark() -> Div {
    row()
        .gap(px(3.))
        .children([13., 20., 27.].map(|h| div().w(px(5.)).h(px(h)).rounded_full().bg(silver())))
}
const MARK_SIZE: f32 = 32.;
#[derive(Default)]
pub(crate) struct ProviderIcons {
    pub(super) nav: super::sidebar::NavIcons,
    pub(super) marks: super::merchants::Marks,
    pixels: i32,
    wires: Option<std::sync::Arc<RenderImage>>,
    images: Vec<std::sync::Arc<RenderImage>>,
}

impl ProviderIcons {
    // Rasterize once at the display's physical resolution, including after a monitor change.
    pub(super) fn prepare(&mut self, scale: f32, cx: &App) {
        let pixels = (MARK_SIZE * scale).round() as i32;
        if pixels == self.pixels {
            return;
        }
        let edge = DevicePixels(pixels);
        let renderer = cx.svg_renderer();
        self.images = BANKS
            .iter()
            .map(|bank| {
                let mark = renderer
                    .parse_svg(bank.icon)
                    .expect("valid embedded provider mark");
                renderer
                    .render_parsed(&mark, SvgSize::ExactSize(size(edge, edge)))
                    .expect("render provider mark")
            })
            .collect();
        let wires = renderer
            .parse_svg(include_bytes!("../../../../assets/connections.svg"))
            .expect("valid connection illustration");
        self.wires = Some(
            renderer
                .render_parsed(
                    &wires,
                    SvgSize::ExactSize(size(DevicePixels(pixels * 5), DevicePixels(pixels * 3))),
                )
                .expect("render connections"),
        );
        self.nav.prepare(scale, cx);
        self.marks.prepare(scale, cx);
        self.pixels = pixels;
    }

    pub(super) fn tile(&self, index: usize) -> Div {
        self.tile_size(index, 42.)
    }
    pub(super) fn tile_size(&self, index: usize, edge: f32) -> Div {
        row()
            .justify_center()
            .size(px(edge))
            .flex_shrink_0()
            .rounded(px(edge * 0.28))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgba(0x00000014))
            .child(img(self.images[index].clone()).size(px(MARK_SIZE)))
    }

    pub(super) fn connections(&self, t: Theme) -> Div {
        row()
            .relative()
            .w(px(160.))
            .h(px(96.))
            .justify_end()
            .when_some(self.wires.clone(), |d, image| {
                d.child(img(image).absolute().inset_0().size_full())
            })
            .child(
                row()
                    .size(px(56.))
                    .justify_center()
                    .rounded(px(16.))
                    .bg(rgb(t.rail))
                    .border_1()
                    .border_color(rgb(t.rule))
                    .shadow_sm()
                    .child(mark()),
            )
    }
}
/// Every page starts on the same baseline. Controls wrap as a group.
pub(super) fn heading(title: &'static str) -> Div {
    row()
        .min_h(px(48.))
        .mb_5()
        .justify_between()
        .gap_2()
        .flex_wrap()
        .child(
            div()
                .text_size(px(31.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

pub(super) fn card(t: Theme) -> Div {
    div()
        .rounded(px(18.))
        .bg(rgb(t.rail).alpha(0.96))
        .border_1()
        .border_color(rgb(t.ink).alpha(if t.light() { 0.09 } else { 0.085 }))
        .shadow_sm()
}

/// A titled group in Settings. Rows inside the card bring their own padding.
pub(super) fn section(name: &'static str, t: Theme) -> Div {
    div().child(
        div()
            .px(px(18.))
            .mb(px(10.))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(t.muted))
            .child(name),
    )
}
pub(super) fn section_card(t: Theme) -> Div {
    feature_card(t).p(px(6.))
}

/// The line between two settings, aligned with their names.
pub(super) fn rule(t: Theme) -> Div {
    div()
        .ml(px(70.))
        .mr_3()
        .h(px(1.))
        .bg(rgb(t.ink).alpha(0.075))
}

pub(super) const SETTING_HEIGHT: f32 = 68.;

/// One line in Settings. Add the control as a child.
pub(super) fn setting(
    tile: impl IntoElement,
    name: &'static str,
    detail: impl Into<SharedString>,
    t: Theme,
) -> Div {
    row()
        .min_h(px(SETTING_HEIGHT))
        .px_3()
        .py_2()
        .gap_4()
        .child(tile)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                .child(t.caption(detail).mt_1().text_size(px(13.))),
        )
}

/// Settings that slide open under their switch. They take no clicks until open.
pub(super) fn reveal(t: Theme, position: f32, rows: Vec<Div>) -> Div {
    let height = rows.len() as f32 * (SETTING_HEIGHT + 1.);
    div()
        .relative()
        .h(px(height * position))
        .overflow_hidden()
        .opacity(position)
        .children(
            rows.into_iter()
                .map(|r| div().child(rule(t)).child(r.h(px(SETTING_HEIGHT)))),
        )
        .when(position < 1., |d| {
            d.child(div().absolute().inset_0().occlude())
        })
}

/// How a connection is doing, with a dot in the same color.
pub(super) fn status(name: &'static str, color: u32) -> Div {
    row()
        .flex_shrink_0()
        .gap(px(6.))
        .rounded_full()
        .px(px(10.))
        .py_1()
        .bg(rgb(color).alpha(0.10))
        .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(color))
                .child(name),
        )
}

/// The three dots that open a menu.
pub(super) fn more(
    t: Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .focusable()
        .tab_stop(enabled)
        .focus_visible(|r| r.bg(rgb(t.active)))
        .flex_shrink_0()
        .size(px(34.))
        .justify_center()
        .gap(px(3.))
        .rounded(px(9.))
        .when(enabled, |s| s.cursor_pointer())
        .when(!enabled, |s| s.opacity(0.35))
        .aria_label(label)
        .hover(|s| s.bg(rgb(t.active)))
        .active(|s| s.opacity(0.65))
        .children((0..3).map(|_| div().size(px(4.)).rounded_full().bg(rgb(t.muted))))
}

/// The quiet button at the end of a setting.
pub(super) fn pill(t: Theme, id: &'static str, label: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .flex_shrink_0()
        .justify_center()
        .gap(px(6.))
        .h(px(34.))
        .px_4()
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .bg(rgb(t.ink).alpha(0.085))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|r| r.bg(rgb(t.ink).alpha(0.13)))
        .focus_visible(|r| r.border_color(rgb(t.ink)))
        .active(|r| r.opacity(0.65))
}

/// `position` runs from zero (off) to one (on).
pub(super) fn switch(
    t: Theme,
    id: &'static str,
    label: &'static str,
    on: bool,
    position: f32,
) -> Stateful<Div> {
    let green = if t.light() { 0x16814c } else { 0x35a56d };
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .focusable()
        .tab_stop(true)
        .relative()
        .flex_shrink_0()
        .w(px(44.))
        .h(px(26.))
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .focus_visible(|r| r.border_color(rgb(t.ink)))
        .cursor_pointer()
        .bg(rgb(t.ink).alpha(0.17 * (1. - position)))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(rgb(green).alpha(position)),
        )
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(2. + 18. * position))
                .size(px(20.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .shadow_sm(),
        )
        .active(|r| r.opacity(0.8))
}

pub(super) fn feature_card(t: Theme) -> Div {
    let top = if t.light() { 0xffffff } else { 0x26282e };
    card(t)
        .bg(linear_gradient(
            155.,
            linear_color_stop(rgb(top).alpha(0.94), 0.),
            linear_color_stop(rgb(t.rail).alpha(0.98), 0.78),
        ))
        .px(px(24.))
        .pt(px(20.))
        .pb(px(18.))
}

pub(super) fn empty_card(t: Theme) -> Div {
    card(t).flex().flex_col().items_center().py(px(56.)).px_5()
}

impl crate::Dashboard {
    pub(super) fn empty_state(&self, t: Theme, title: &'static str, detail: &'static str) -> Div {
        empty_card(t)
            .child(self.icons.connections(t))
            .child(
                div()
                    .mt_6()
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(t.caption(detail).text_center().mt_2())
    }

    /// Ask first, then call `run` unless Momoni was locked in the meantime.
    pub(super) fn confirm(
        &self,
        (title, detail, action): (&str, &str, &'static str),
        level: PromptLevel,
        run: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(level, title, Some(detail), &["Cancel", action], cx);
        cx.spawn(async move |this, cx| {
            if let Ok(1) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    if !this.guard.locked() {
                        run(this, cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn settings_button(
        &self,
        label: &'static str,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        t.button(true)
            .id("open-settings")
            .role(Role::Button)
            .aria_label(label)
            .focusable()
            .tab_stop(true)
            .focus_visible(|r| r.underline())
            .active(|r| r.opacity(0.74))
            .child(label)
            .on_click(cx.listener(|this, _, _, cx| {
                this.go(Page::Settings);
                cx.notify()
            }))
    }
}

/// A large amount with quieter cents.
pub(super) fn figure(t: Theme, amount: String, size: f32) -> Div {
    let cents = amount.find('.').map(|i| {
        (
            i..amount.len(),
            HighlightStyle {
                color: Some(rgb(t.muted).into()),
                ..Default::default()
            },
        )
    });
    div()
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .child(StyledText::new(amount).with_highlights(cents))
}
pub(super) fn link(t: Theme, id: &'static str, label: &'static str) -> Stateful<Div> {
    t.caption(label)
        .text_size(px(13.))
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .hover(|r| r.text_color(rgb(t.ink)))
        .focus_visible(|r| r.text_color(rgb(t.ink)).underline())
        .active(|r| r.opacity(0.7))
}
/// The sliding track behind two segments. `position` runs from zero to one.
pub(super) fn segments(t: Theme, width: f32, position: f32) -> Div {
    row()
        .relative()
        .flex_shrink_0()
        .rounded_full()
        .p(px(3.))
        .bg(rgb(t.ink).alpha(0.065))
        .child(
            div()
                .absolute()
                .left(px(3. + position * width))
                .top(px(3.))
                .w(px(width))
                .h(px(30.))
                .rounded_full()
                .bg(rgb(if t.light() { t.paper } else { 0x424246 }))
                .shadow_sm(),
        )
}
pub(super) fn segment(
    t: Theme,
    id: impl Into<ElementId>,
    label: SharedString,
    width: f32,
    active: bool,
) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Tab)
        .aria_selected(active)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .focus_visible(|r| r.border_1().border_color(rgb(t.muted)))
        .justify_center()
        .w(px(width))
        .h(px(30.))
        .gap(px(5.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .rounded_full()
        .cursor_pointer()
        .when(!active, |r| {
            r.text_color(rgb(t.muted))
                .hover(|h| h.text_color(rgb(t.ink)))
        })
        .active(|r| r.opacity(0.74))
}
pub(super) fn checkbox(t: Theme, checked: bool) -> Div {
    row()
        .justify_center()
        .size(px(20.))
        .rounded(px(6.))
        .border_1()
        .border_color(rgb(if checked { t.ink } else { t.muted }))
        .when(checked, |d| {
            d.bg(rgb(t.ink))
                .text_color(rgb(t.paper))
                .font_weight(FontWeight::BOLD)
                .child("✓")
        })
}
