use super::{
    Motion, Section,
    backdrop::surface,
    theme::{Cards, Theme},
};
use crate::BANKS;
use gpui::{prelude::*, *};
use std::cmp::Ordering;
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
        self.tile_size(index, TILE)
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
                    .bg(rgb(t.page))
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

/// From zero to one while the pointer is on something, and back behind it.
/// Also one while `on`.
fn under_pointer(hitbox: &Hitbox, on: bool, window: &mut Window, cx: &mut App) -> f32 {
    let state = window.use_keyed_state("glow", cx, |_, _| Motion::default());
    let over = hitbox.is_hovered(window);
    let lit = f32::from(over || on);
    let still = cx.reduce_motion();
    let (value, running) = state.update(cx, |motion, _| {
        if motion.to != lit {
            let time = if lit == 1. { 0.1 } else { 0.18 };
            motion.target(lit, if still { 0. } else { time });
        }
        (motion.value(), motion.running())
    });
    if running {
        window.request_animation_frame();
    }
    let view = window.current_view();
    let hitbox = hitbox.clone();
    window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && hitbox.is_hovered(window) != over {
            cx.notify(view);
        }
    });
    value
}

/// A background that fades in under the pointer and out behind it.
pub(super) trait Glow: ParentElement + Styled + Sized {
    /// Call it before adding children, which lie above it.
    fn glow(self, color: impl Into<Hsla>, radius: f32) -> Self {
        self.glow_or(false, color, radius)
    }
    /// Also lit while `on`, when something else on the page points here.
    fn glow_or(self, on: bool, color: impl Into<Hsla>, radius: f32) -> Self {
        let color = color.into();
        self.relative().child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, cx| {
                    let value = under_pointer(&hitbox, on, window, cx);
                    if value > 0. {
                        let radii = Corners::all(px(radius)).clamp_radii_for_quad_size(bounds.size);
                        let glow = color.opacity(value);
                        window.paint_quad(fill(bounds, glow).corner_radii(radii));
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
    }
}
// Only elements with an id, so that each one keeps its own light.
impl Glow for Stateful<Div> {}

/// The dark window behind a dialog.
pub(super) fn veil(id: &'static str, progress: f32, open: bool) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .size_full()
        .bg(rgba(0x00000080))
        .opacity(progress)
        // While it fades out, clicks already belong to the page.
        .when(open, |d| d.occlude())
}

/// A flat surface, or glass over a pattern. Menus have a brighter
/// glass of their own, and dialogs are solid.
pub(super) fn card(t: Theme) -> Div {
    surface(div(), t, 20.)
}

/// A group of rows, which bring their own padding.
pub(super) fn section_card(t: Theme) -> Div {
    card(t).p(px(6.))
}

/// The same card with a line between its rows. `icon` is how wide their icons
/// are, because the lines start where the names do.
pub(super) fn lined_card<R: IntoElement>(
    t: Theme,
    icon: f32,
    rows: impl IntoIterator<Item = R>,
) -> Div {
    let rows = rows.into_iter().enumerate();
    section_card(t).children(rows.flat_map(|(i, row)| {
        let line = (i > 0).then(|| rule(t, icon).into_any_element());
        line.into_iter().chain([row.into_any_element()])
    }))
}

fn rule(t: Theme, icon: f32) -> Div {
    div()
        .ml(px(28. + icon))
        .mr_3()
        .h(px(RULE))
        .bg(rgb(t.ink).alpha(0.09))
}

const RULE: f32 = 1.;
pub(super) const SETTING_ICON: f32 = 30.;
pub(super) const TILE: f32 = 42.;
pub(super) const SETTING_HEIGHT: f32 = 68.;

/// One line in Settings. Add the control as a child.
pub(super) fn setting(
    icon: impl IntoElement,
    name: &'static str,
    detail: impl Into<SharedString>,
    t: Theme,
) -> Div {
    row()
        .min_h(px(SETTING_HEIGHT))
        .px_3()
        .py_2()
        .gap_4()
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                .child(t.caption(detail).mt_1().text_size(px(13.))),
        )
}

/// Settings of one height that slide open under their switch. They take no clicks until open.
pub(super) fn reveal(t: Theme, position: f32, height: f32, rows: Vec<Div>) -> Div {
    let all = rows.len() as f32 * (RULE + height);
    div()
        .relative()
        .h(px(all * position))
        .overflow_hidden()
        .opacity(position)
        .children(
            rows.into_iter()
                .flat_map(|r| [rule(t, SETTING_ICON), r.h(px(height))]),
        )
        .when(position < 1., |d| {
            d.child(div().absolute().inset_0().occlude())
        })
}

/// Only for something out of the ordinary. What works needs no label.
pub(super) fn status(name: &'static str, color: u32) -> Div {
    div()
        .flex_shrink_0()
        .rounded_full()
        .px(px(10.))
        .py_1()
        .bg(rgb(color).alpha(0.12))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(color))
        .child(name)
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
        .glow(rgb(t.ink).alpha(0.1), 9.)
        .active(|s| s.opacity(0.65))
        .children((0..3).map(|_| div().size(px(4.)).rounded_full().bg(rgb(t.muted))))
}

/// Round at both ends, whatever the height.
pub(super) const PILL: f32 = 999.;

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
        .bg(rgb(t.ink).alpha(0.07))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .glow(rgb(t.ink).alpha(0.07), PILL)
        .focus_visible(|r| r.border_color(rgb(t.ink)))
        .active(|r| r.opacity(0.65).top(px(1.)))
}

fn mix(from: u32, to: u32, position: f32) -> Rgba {
    let (from, to) = (rgb(from), rgb(to));
    let part = |a: f32, b: f32| a + (b - a) * position;
    Rgba {
        r: part(from.r, to.r),
        g: part(from.g, to.g),
        b: part(from.b, to.b),
        a: 1.,
    }
}

/// `position` runs from zero (off) to one (on). The knob stretches on its way.
pub(super) fn switch(
    t: Theme,
    id: &'static str,
    label: &'static str,
    on: bool,
    position: f32,
) -> Stateful<Div> {
    const KNOB: f32 = 22.;
    // Glass is brighter than a flat card, so the track must be too.
    let off = match (t.light(), t.cards) {
        (true, Cards::Glass) => 0xc9ccd4,
        (true, _) => 0xd5d7dd,
        (false, Cards::Glass) => 0x565962,
        (false, _) => 0x3a3c43,
    };
    let stretch = 6. * (std::f32::consts::PI * position).sin();
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .focusable()
        .tab_stop(true)
        .relative()
        .flex_shrink_0()
        .p(px(2.))
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .focus_visible(|r| r.border_color(rgb(t.ink)))
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w(px(46.))
                .h(px(28.))
                .rounded_full()
                .bg(mix(off, t.ink, position))
                .child(
                    div()
                        .absolute()
                        .top(px(3.))
                        .left(px(3. + (40. - KNOB - stretch) * position))
                        .w(px(KNOB + stretch))
                        .h(px(KNOB))
                        .rounded_full()
                        .bg(mix(0xffffff, t.paper, position)),
                ),
        )
        .active(|r| r.opacity(0.8))
}

pub(super) fn feature_card(t: Theme) -> Div {
    card(t).px(px(24.)).pt(px(20.)).pb(px(18.))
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
        t.button("open-settings", true)
            .aria_label(label)
            .child(label)
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_settings(Section::Integrations);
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
/// Digits of one width, so amounts in a column line up.
pub(super) fn even_digits() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

/// A small triangle that points up or down.
fn arrow(up: bool, color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (tip, base) = if up {
                (b.top(), b.bottom())
            } else {
                (b.bottom(), b.top())
            };
            let mut path = PathBuilder::fill();
            path.move_to(point(b.center().x, tip));
            path.line_to(point(b.right(), base));
            path.line_to(point(b.left(), base));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_shrink_0()
    .w(px(7.))
    .h(px(5.5))
}

/// How far something moved, with a triangle for the way it went. Every change
/// in percent looks like this. `rise` says whether going up is good news.
pub(super) fn trend(t: Theme, way: Ordering, rise: bool, text: impl Into<SharedString>) -> Div {
    let color = rgb(match (way, rise) {
        (Ordering::Equal, _) => t.muted,
        (Ordering::Greater, true) | (Ordering::Less, false) => t.gain(),
        _ => t.loss(),
    });
    row()
        .flex_shrink_0()
        .gap(px(4.))
        .text_color(color)
        .font_weight(FontWeight::MEDIUM)
        .font_features(even_digits())
        .children((way != Ordering::Equal).then(|| arrow(way == Ordering::Greater, color)))
        .child(text.into())
}

/// Opens another page, which the arrow says. It leans that way under the pointer.
pub(super) fn link(t: Theme, id: &'static str, label: &'static str) -> Stateful<Div> {
    const ARROW: f32 = 10.;
    let arrow = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |bounds, hitbox, window, cx| {
            let way = under_pointer(&hitbox, false, window, cx);
            let way = if cx.reduce_motion() { 0. } else { 3. * way };
            let tip = point(bounds.right() + px(way - 0.5), bounds.center().y + px(0.5));
            let mut path = PathBuilder::stroke(px(1.2));
            path.move_to(point(tip.x - px(ARROW), tip.y));
            path.line_to(tip);
            path.move_to(tip + point(px(-3.6), px(-3.6)));
            path.line_to(tip);
            path.line_to(tip + point(px(-3.6), px(3.6)));
            if let Ok(path) = path.build() {
                // The colour of the label, which changes under the pointer.
                window.paint_path(path, window.text_style().color);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full();
    t.caption(label)
        .relative()
        .flex_shrink_0()
        .pr(px(ARROW + 5.))
        .child(arrow)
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
                .bg(match (t.light(), t.cards) {
                    (true, _) => rgb(t.paper),
                    // Glass is about as bright as the grey for flat cards.
                    (false, Cards::Glass) => rgb(t.ink).alpha(0.17),
                    (false, _) => rgb(0x34363c),
                }),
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
        .border_1()
        .border_color(rgba(0))
        .focus_visible(|r| r.border_color(rgb(t.ink)))
        .justify_center()
        .w(px(width))
        .h(px(30.))
        .gap(px(5.))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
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
