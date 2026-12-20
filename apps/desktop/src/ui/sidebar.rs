use super::{
    components::{icon, mark, row},
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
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
    pub fn toggle_sidebar(&mut self, keyboard: bool) {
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
        let toggle = row()
            .id("toggle-sidebar")
            .h(px(38.))
            .gap_2()
            .rounded_md()
            .cursor_pointer()
            .aria_label(hint)
            .tooltip(move |_, cx| cx.new(|_| SidebarHint(hint, t)).into())
            .text_color(rgb(t.muted))
            .hover(|h| h.bg(rgb(t.active)).text_color(rgb(t.ink)))
            .active(|h| h.opacity(0.65))
            .child(slot(panel_icon(t.muted)))
            .when(progress > 0., |r| {
                r.child(label("Collapse sidebar").text_size(px(13.)))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_sidebar(false);
                cx.notify()
            }));
        let menu = div()
            .relative()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(42. * (1. - self.highlight.value())))
                    .h(px(38.))
                    .rounded_md()
                    .bg(rgb(t.active)),
            )
            .children(
                [(true, "Overview"), (false, "Integrations")].map(|(overview, name)| {
                    let active = self.overview == overview;
                    let color = if active { t.ink } else { t.muted };
                    row()
                        .id(name)
                        .aria_label(name)
                        .gap_2()
                        .mb(px(4.))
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
                        .child(slot(icon(overview, color)))
                        .when(progress > 0., |r| r.child(label(name)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.navigate(overview);
                            cx.notify()
                        }))
                }),
            );
        div()
            .flex()
            .flex_col()
            .w(px(59. + (155. * progress).round()))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(t.rail))
            .border_r_1()
            .border_color(rgb(t.rule))
            .px(px(10.))
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .overflow_hidden()
                    .child(row().gap_2().h(px(44.)).mb_5().child(slot(mark())).when(
                        progress > 0.,
                        |r| {
                            r.child(
                                label("momoni")
                                    .text_size(px(21.))
                                    .font_weight(FontWeight::BOLD),
                            )
                        },
                    ))
                    .child(menu)
                    .child(div().flex_1())
                    .when(progress > 0., |d| {
                        d.child(
                            label("Personal · EUR")
                                .pl(px(10.))
                                .mb_3()
                                .text_size(px(12.))
                                .text_color(rgb(t.muted)),
                        )
                    })
                    .child(
                        div()
                            .border_t_1()
                            .border_color(rgb(t.rule))
                            .pt_2()
                            .child(toggle),
                    ),
            )
    }
}
