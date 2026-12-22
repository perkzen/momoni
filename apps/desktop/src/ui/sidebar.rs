use super::{
    Page,
    components::{mark, row},
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct NavIcons(Vec<[Arc<RenderImage>; 2]>);

impl NavIcons {
    pub(super) fn prepare(&mut self, scale: f32, cx: &App) {
        let renderer = cx.svg_renderer();
        let edge = DevicePixels((20. * scale).round() as i32);
        self.0 = Page::ALL.into_iter().map(|(page, _)| {
            let path = match page {
                Page::Overview => "M5 3h4q1 0 1 1v5q0 1-1 1H4q-1 0-1-1V5q0-2 2-2Z M15 3h4q2 0 2 2v4q0 1-1 1h-5q-1 0-1-1V4q0-1 1-1Z M4 14h5q1 0 1 1v5q0 1-1 1H5q-2 0-2-2v-4q0-1 1-1Z M15 14h5q1 0 1 1v4q0 2-2 2h-4q-1 0-1-1v-5q0-1 1-1Z",
                Page::Transactions => "M3 5h1 M9 5h12 M3 12h1 M9 12h12 M3 19h1 M9 19h12",
                Page::Spending => "M5 21V10 M12 21V3 M19 21v-7",
                Page::Investments => "M3 17l6-6 4 4 8-9 M15 6h6v6",
                Page::Settings => "M9.8 3.2q.2-1.2 1.4-1.2h1.6q1.2 0 1.4 1.2a2.6 2.6 0 0 0 3.7 2.1q1.1-.5 1.7.5l.9 1.5q.6 1.1-.3 1.9a3.5 3.5 0 0 0 0 5.6q.9.8.3 1.9l-.9 1.5q-.6 1-1.7.5a2.6 2.6 0 0 0-3.7 2.1q-.2 1.2-1.4 1.2h-1.6q-1.2 0-1.4-1.2a2.6 2.6 0 0 0-3.7-2.1q-1.1.5-1.7-.5l-.9-1.5q-.6-1.1.3-1.9a3.5 3.5 0 0 0 0-5.6q-.9-.8-.3-1.9l.9-1.5q.6-1 1.7-.5a2.6 2.6 0 0 0 3.7-2.1Z M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0Z",
            };
            ["fff", "121316"].map(|ink| {
                let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="#{ink}" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"/></svg>"##);
                let tree = renderer.parse_svg(svg.as_bytes()).expect("valid navigation icon");
                renderer.render_parsed(&tree, SvgSize::ExactSize(size(edge, edge))).expect("render navigation icon")
            })
        }).collect();
    }
    fn icon(&self, page: Page, t: Theme, active: bool) -> Div {
        div()
            .opacity(if active { 1. } else { 0.62 })
            .child(img(self.0[page as usize][t.light() as usize].clone()).size(px(20.)))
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
                    .when(!active, |r| r.hover(|h| h.bg(rgba((t.ink << 8) | 13))))
                    .active(|h| h.opacity(0.7))
                    .cursor_pointer()
                    .child(slot(self.icons.nav.icon(page, t, active)))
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
