use super::theme::Theme;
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
pub(super) fn icon(page: super::Page, color: u32) -> Div {
    let block = |x: f32, y: f32, w: f32, h: f32| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .border_1()
            .border_color(rgb(color))
            .rounded(px(2.))
    };
    let base = div().relative().size(px(18.));
    if page == super::Page::Transactions {
        base.children([2., 8., 14.].map(|y| block(1., y, 2., 2.).bg(rgb(color))))
            .children([2., 8., 14.].map(|y| block(6., y, 11., 1.).border_0().bg(rgb(color))))
    } else if page == super::Page::Spending {
        base.children([(1., 7.), (7., 15.), (13., 11.)].map(|(x, h)| block(x, 17. - h, 4., h)))
    } else if page == super::Page::Overview {
        base.children(
            [(1., 1.), (10., 1.), (1., 10.), (10., 10.)].map(|(x, y)| block(x, y, 7., 7.)),
        )
    } else {
        // Two pins, a rounded socket and a short cable.
        let line = |x: f32, y: f32, w: f32, h: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .rounded_full()
                .bg(rgb(color))
        };
        base.child(line(6., 1., 1., 5.))
            .child(line(11., 1., 1., 5.))
            .child(line(2., 5., 14., 1.))
            .child(block(3.5, 5., 11., 9.).rounded_t(px(0.)).rounded_b(px(4.)))
            .child(line(8.5, 13., 1., 4.))
    }
}
const MARK_SIZE: f32 = 32.;
#[derive(Default)]
pub(crate) struct ProviderIcons {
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
pub(super) fn heading(s: &'static str) -> Div {
    div()
        .text_size(px(32.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s)
}
pub(super) fn card(t: Theme) -> Div {
    div()
        .rounded(px(16.))
        .bg(rgb(t.rail))
        .border_1()
        .border_color(rgb(t.ink).alpha(0.065))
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
