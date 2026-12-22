use super::{
    Page,
    components::{mark, row},
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use std::{f32::consts::TAU, sync::Arc};

/// Steps from an icon at rest to its pose under the pointer.
const STEPS: usize = 24;

type Frames = Vec<Arc<RenderImage>>;

/// Every step of each page icon, in white and in dark ink.
#[derive(Default)]
pub(super) struct NavIcons(Vec<[Frames; 2]>);

/// The icon at `p` between rest, 0, and its pose under the pointer, 1. Each one
/// acts out its page: tiles rearrange, rows and bars change length, the line
/// climbs and the gear turns by one tooth.
fn drawing(page: Page, p: f32) -> String {
    let mix = |from: f32, to: f32| from + (to - from) * p;
    // Later parts start a little after the first one and all arrive together.
    let late = |i: f32, from: f32, to: f32| {
        let start = i * 0.12;
        from + (to - from) * ((p - start) / (1. - start)).max(0.)
    };
    match page {
        Page::Overview => {
            let tile = |x: f32, top: f32, bottom: f32| {
                format!(
                    r#"<rect x="{x}" y="{top}" width="7.5" height="{}" rx="1.6"/>"#,
                    bottom - top
                )
            };
            let (left, right) = (mix(12., 15.5), mix(12., 8.5));
            [
                tile(3., 3., left - 1.5),
                tile(3., left + 1.5, 21.),
                tile(13.5, 3., right - 1.5),
                tile(13.5, right + 1.5, 21.),
            ]
            .concat()
        }
        Page::Transactions => format!(
            r#"<path d="M3 5h1 M9 5H{} M3 12h1 M9 12H{} M3 19h1 M9 19H{}"/>"#,
            late(0., 21., 16.),
            late(1., 21., 19.),
            late(2., 21., 13.),
        ),
        Page::Spending => format!(
            r#"<path d="M5 21V{} M12 21V{} M19 21V{}"/>"#,
            late(0., 10., 14.),
            late(1., 3., 8.),
            late(2., 14., 3.),
        ),
        Page::Investments => {
            let tip = mix(6., 3.);
            format!(
                r#"<path d="M3 {}L9 {}L13 {}L21 {tip} M15 {tip}h6v6"/>"#,
                mix(17., 20.),
                mix(11., 12.5),
                mix(15., 15.5),
            )
        }
        Page::Settings => gear(mix(0., 60.)),
    }
}

/// Six equal teeth, so a turn by one of them ends as it began.
fn gear(degrees: f32) -> String {
    let points = (0..120).map(|i| {
        let angle = i as f32 * TAU / 120.;
        let radius = 8.65 + 1.35 * (2.2 * (angle * 6.).cos()).tanh();
        let (x, y) = (angle + degrees.to_radians()).sin_cos();
        format!("{:.3} {:.3}", 12. + radius * x, 12. - radius * y)
    });
    let edge = points.collect::<Vec<_>>().join("L");
    format!(r#"<path d="M{edge}Z"/><circle cx="12" cy="12" r="3.4"/>"#)
}

impl NavIcons {
    pub(super) fn prepare(&mut self, scale: f32, cx: &App) {
        let renderer = cx.svg_renderer();
        let edge = DevicePixels((20. * scale).round() as i32);
        let frame = |page, step: usize, ink: &str| {
            let shapes = drawing(page, step as f32 / STEPS as f32);
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="none" stroke="#{ink}" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8">{shapes}</g></svg>"##
            );
            let tree = renderer
                .parse_svg(svg.as_bytes())
                .expect("valid navigation icon");
            renderer
                .render_parsed(&tree, SvgSize::ExactSize(size(edge, edge)))
                .expect("render navigation icon")
        };
        self.0 = Page::ALL
            .into_iter()
            .map(|(page, _)| {
                ["fff", "121316"]
                    .map(|ink| (0..=STEPS).map(|step| frame(page, step, ink)).collect())
            })
            .collect();
    }

    /// `hover` runs from zero to one while the pointer is on the row.
    fn icon(&self, page: Page, t: Theme, active: bool, hover: f32, still: bool) -> Div {
        let pose = if still { 0. } else { hover };
        let step = (pose * STEPS as f32).round() as usize;
        let frame = &self.0[page as usize][t.light() as usize][step.min(STEPS)];
        div()
            .opacity(if active { 1. } else { 0.62 + 0.38 * hover })
            .child(img(frame.clone()).size(px(20.)))
    }
}

struct SidebarHint(&'static str, Theme);
impl Render for SidebarHint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .shadow_sm()
            .px_2()
            .py_1()
            .bg(rgb(self.1.ink))
            .text_color(rgb(self.1.paper))
            .text_size(px(12.))
            .child(self.0)
    }
}
fn panel_icon(color: u32) -> Div {
    div()
        .w(px(18.))
        .h(px(15.))
        .border_1()
        .border_color(rgb(color))
        .rounded(px(3.))
        .child(div().ml(px(5.)).w(px(1.)).h_full().bg(rgb(color)))
}
impl Dashboard {
    pub(super) fn sidebar_size(&self) -> Pixels {
        px(59. + (155. * self.sidebar_width.value()).round())
    }

    pub fn toggle_sidebar(&mut self, keyboard: bool) {
        if self.guard.locked() {
            return;
        }
        self.sidebar_width.set(
            self.sidebar_width.to == 0.,
            if self.reduced || keyboard { 0. } else { 0.18 },
        );
    }
    pub(super) fn sidebar(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let progress = self.sidebar_width.value();
        let collapsed = self.sidebar_width.to == 0.;
        let label = |text: &'static str| {
            div()
                .whitespace_nowrap()
                .opacity((progress * 2. - 1.).max(0.))
                .child(text)
        };
        let slot = |child: Div| {
            row()
                .justify_center()
                .w(px(38.))
                .flex_shrink_0()
                .child(child)
        };
        let hint = if collapsed {
            "Expand sidebar  ⌘B"
        } else {
            "Collapse sidebar  ⌘B"
        };
        let logo = row()
            .id("toggle-sidebar")
            .group("sidebar-logo")
            .h(px(44.))
            .mb_5()
            .gap_2()
            .rounded_md()
            .role(Role::Button)
            .aria_label(hint)
            .aria_expanded(!collapsed)
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .tooltip(move |_, cx| cx.new(|_| SidebarHint(hint, t)).into())
            .hover(|r| r.bg(rgb(t.ink).alpha(0.055)))
            .focus_visible(|r| r.bg(rgb(t.active)))
            .active(|r| r.opacity(0.65))
            .child(slot(
                row()
                    .relative()
                    .justify_center()
                    .child(mark().group_hover("sidebar-logo", |s| s.opacity(0.)))
                    .child(
                        panel_icon(t.ink)
                            .absolute()
                            .opacity(0.)
                            .group_hover("sidebar-logo", |s| s.opacity(1.)),
                    ),
            ))
            .when(progress > 0., |r| {
                r.child(
                    label("momoni")
                        .text_size(px(21.))
                        .font_weight(FontWeight::BOLD),
                )
            })
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                this.toggle_sidebar(matches!(event, ClickEvent::Keyboard(_)));
                cx.notify()
            }));
        let menu = div()
            .relative()
            .flex_1()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .when(self.page == Page::Settings, |d| d.bottom_0())
                    .when(self.page != Page::Settings, |d| {
                        d.top(px(42. * self.highlight.value()))
                    })
                    .h(px(38.))
                    .rounded_md()
                    .bg(linear_gradient(
                        155.,
                        linear_color_stop(rgb(t.ink).alpha(0.16), 0.),
                        linear_color_stop(rgb(t.ink).alpha(0.08), 1.),
                    ))
                    .border_1()
                    .border_color(rgb(t.ink).alpha(0.09)),
            )
            .children(Page::ALL.map(|(page, name)| {
                let active = self.page == page;
                let color = if active { t.ink } else { t.muted };
                let hover = self.nav_hover[page as usize].value();
                row()
                    .id(name)
                    .aria_label(name)
                    .gap_2()
                    .when(page == Page::Settings, |r| {
                        r.absolute().bottom_0().left_0().right_0()
                    })
                    .when(page != Page::Settings, |r| r.mb(px(4.)))
                    .h(px(38.))
                    .rounded_md()
                    .text_color(rgb(color))
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(collapsed, |r| {
                        r.tooltip(move |_, cx| cx.new(|_| SidebarHint(name, t)).into())
                    })
                    .when(!active, |r| {
                        r.hover(|h| h.bg(rgba((t.ink << 8) | 13)).text_color(rgb(t.ink)))
                    })
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        let time = match (this.reduced, *over) {
                            (true, _) => 0.,
                            (_, true) => 0.24,
                            (_, false) => 0.18,
                        };
                        this.nav_hover[page as usize].set(*over, time);
                        cx.notify();
                    }))
                    .active(|h| h.opacity(0.7))
                    .cursor_pointer()
                    .child(slot(self.icons.nav.icon(
                        page,
                        t,
                        active,
                        hover,
                        self.reduced,
                    )))
                    .when(progress > 0., |r| r.child(label(name)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.go(page);
                        cx.notify()
                    }))
            }));
        div()
            .flex()
            .flex_col()
            .w(self.sidebar_size())
            .flex_shrink_0()
            .h_full()
            .bg(rgb(if t.light() { 0xfafbfc } else { 0x151619 }).alpha(0.88))
            .border_r_1()
            .border_color(rgb(t.ink).alpha(0.08))
            .px(px(10.))
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .overflow_hidden()
                    .child(logo)
                    .child(menu),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, STEPS, drawing};

    #[test]
    fn every_icon_has_a_pose_and_valid_steps() {
        for (page, name) in Page::ALL {
            assert_ne!(drawing(page, 0.), drawing(page, 1.), "{name}");
            for step in 0..=STEPS {
                let svg = drawing(page, step as f32 / STEPS as f32);
                assert!(!svg.contains("NaN") && !svg.contains("=\"-"), "{svg}");
            }
        }
    }
}
