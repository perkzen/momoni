use crate::{BANKS, Connection, Dashboard, model::euro};
use gpui::{prelude::*, *};

#[derive(Clone, Copy)]
struct Theme {
    paper: u32,
    rail: u32,
    ink: u32,
    muted: u32,
    rule: u32,
    active: u32,
}
impl Theme {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                paper: 0x111112,
                rail: 0x19191b,
                ink: 0xf5f5f6,
                muted: 0xa2a2a8,
                rule: 0x303033,
                active: 0x303033,
            }
        } else {
            Self {
                paper: 0xffffff,
                rail: 0xf5f5f6,
                ink: 0x151517,
                muted: 0x68686e,
                rule: 0xe5e5e8,
                active: 0xe4e4e6,
            }
        }
    }
    fn caption(self, s: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(14.))
            .text_color(rgb(self.muted))
            .child(s.into())
    }
    fn button(self, primary: bool) -> Div {
        div()
            .px_4()
            .py_2()
            .rounded_full()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(rgb(if primary { self.ink } else { self.active }))
            .text_color(rgb(if primary { self.paper } else { self.ink }))
            .cursor_pointer()
            .hover(|h| h.opacity(0.78))
    }
}
fn row() -> Div {
    div().flex().items_center()
}
fn silver() -> Background {
    linear_gradient(
        125.,
        linear_color_stop(rgb(0xeeeeef), 0.),
        linear_color_stop(rgb(0x797980), 1.),
    )
}
fn mark() -> Div {
    row()
        .gap(px(3.))
        .children([13., 20., 27.].map(|h| div().w(px(5.)).h(px(h)).rounded_full().bg(silver())))
}
fn icon(overview: bool, color: u32) -> Div {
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
    if overview {
        base.children(
            [(1., 1.), (10., 1.), (1., 10.), (10., 10.)].map(|(x, y)| block(x, y, 7., 7.)),
        )
    } else {
        base.child(block(1., 5., 12., 12.))
            .child(block(5., 1., 12., 12.))
    }
}
fn bank_icon(i: usize, t: Theme) -> Div {
    let tile = row()
        .justify_center()
        .size(px(44.))
        .rounded(px(13.))
        .bg(rgb(t.active))
        .font_weight(FontWeight::BOLD);
    match i {
        0 => tile
            .bg(rgb(0xfafafa))
            .text_color(rgb(0x121214))
            .border_1()
            .border_color(rgb(0xdcdcdf))
            .text_size(px(25.))
            .child("R"),
        1 => tile.text_size(px(18.)).child("otp"),
        2 => tile.text_size(px(15.)).child("INR"),
        _ => tile.text_size(px(16.)).child("TR"),
    }
}
fn cards() -> Div {
    let card = |x: f32, y: f32| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(124.))
            .h(px(78.))
            .rounded(px(11.))
            .border_1()
            .border_color(rgba(0xffffff33))
    };
    div()
        .relative()
        .w(px(168.))
        .h(px(108.))
        .child(card(42., 0.).bg(linear_gradient(
            120.,
            linear_color_stop(rgb(0x646469), 0.),
            linear_color_stop(rgb(0x202023), 1.),
        )))
        .child(card(21., 14.).bg(linear_gradient(
            145.,
            linear_color_stop(rgb(0x939397), 0.),
            linear_color_stop(rgb(0x414145), 1.),
        )))
        .child(
            card(0., 28.)
                .bg(silver())
                .shadow_md()
                .p_3()
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .w(px(20.))
                        .h(px(14.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(rgba(0x30303344))
                        .bg(rgba(0xffffff55)),
                )
                .child(
                    row()
                        .justify_between()
                        .child(row().gap_1().children(
                            (0..4).map(|_| div().size(px(4.)).rounded_full().bg(rgb(0x535356))),
                        ))
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x38383c))
                                .child("momoni"),
                        ),
                ),
        )
}
impl Dashboard {
    fn sidebar(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .w(px(214.))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(t.rail))
            .border_r_1()
            .border_color(rgb(t.rule))
            .p_4()
            .child(
                row().px_3().pt_3().mb_8().gap_3().child(mark()).child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .child("momoni"),
                ),
            )
            .children(
                [(true, "Overview"), (false, "Integrations")].map(|(overview, name)| {
                    let active = self.overview == overview;
                    let color = if active { t.ink } else { t.muted };
                    row()
                        .id(name)
                        .gap_3()
                        .mb_1()
                        .px_3()
                        .h(px(41.))
                        .rounded_lg()
                        .text_color(rgb(color))
                        .font_weight(FontWeight::MEDIUM)
                        .when(active, |r| r.bg(rgb(t.active)))
                        .hover(|h| h.bg(rgb(t.active)))
                        .cursor_pointer()
                        .child(icon(overview, color))
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.overview = overview;
                            cx.notify()
                        }))
                }),
            )
            .child(div().flex_1())
            .child(
                div()
                    .px_3()
                    .pb_2()
                    .child(t.caption("Personal workspace"))
                    .child(t.caption("EUR").mt_1().text_size(px(12.))),
            )
    }
    fn integration(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Div {
        let link = &self.connections[i];
        let action = if link.busy {
            "Connecting…"
        } else if link.pending.is_some() {
            "Paste return URL"
        } else if link.account.is_some() {
            "Refresh"
        } else {
            "Connect"
        };
        let status = if link.balance.is_some() {
            "Connected · EUR"
        } else if link.pending.is_some() {
            "Waiting for approval"
        } else if i == 0 {
            "Personal account"
        } else {
            "Current account"
        };
        let cancel = link.pending.is_some() || link.account.is_some();
        let message=link.message.or_else(||link.pending.as_ref().map(|_|"After approval, copy the full 127.0.0.1 address, even if the page fails to load. Paste it here only."));
        div()
            .border_b_1()
            .border_color(rgb(t.rule))
            .child(
                row()
                    .h(px(84.))
                    .gap_4()
                    .child(bank_icon(i, t))
                    .child(
                        div()
                            .flex_1()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(BANKS[i]))
                            .child(t.caption(status).mt_1()),
                    )
                    .when(cancel && !link.busy, |r| {
                        r.child(
                            t.caption(if link.pending.is_some() {
                                "Cancel"
                            } else {
                                "Clear locally"
                            })
                            .id(("clear", i))
                            .cursor_pointer()
                            .hover(|h| h.text_color(rgb(t.ink)))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.connections[i] = Connection::default();
                                    cx.notify()
                                },
                            )),
                        )
                    })
                    .child(
                        t.button(i == 0 || link.pending.is_some())
                            .id(("connect", i))
                            .child(action)
                            .on_click(cx.listener(move |this, _, _, cx| this.connect(i, cx))),
                    ),
            )
            .when_some(message, |d, m| d.child(t.caption(m).pb_3()))
    }
    fn integrations(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let empty = self.connections.iter().all(|l| l.balance.is_none());
        div()
            .child(
                row()
                    .justify_between()
                    .mb_7()
                    .child(
                        div().flex_1().mr_5().child(heading("Integrations")).child(
                            t.caption(if empty {
                                "Connect your first account to see your balance."
                            } else {
                                "Manage your connected accounts."
                            })
                            .mt_2(),
                        ),
                    )
                    .child(cards()),
            )
            .child(section("Bank accounts", t))
            .children((0..BANKS.len()).map(|i| self.integration(i, t, cx)))
            .child(
                row()
                    .mt_4()
                    .justify_between()
                    .child(
                        t.caption("Read-only access via Enable Banking")
                            .text_size(px(13.)),
                    )
                    .child(
                        t.caption("Account linking ↗")
                            .id("setup")
                            .text_size(px(13.))
                            .cursor_pointer()
                            .hover(|h| h.text_color(rgb(t.ink)))
                            .on_click(|_, _, cx| {
                                cx.open_url("https://enablebanking.com/cp/applications")
                            }),
                    ),
            )
            .child(div().mt_9().child(section("Investments", t)))
            .children(
                ["OTP INR", "Trade Republic"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        row()
                            .gap_4()
                            .h(px(68.))
                            .child(bank_icon(i + 2, t))
                            .child(div().flex_1().child(name))
                            .child(t.caption("Not available yet"))
                    }),
            )
    }
    fn overview(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let mut page = div().child(heading("Overview"));
        let manage = t
            .button(true)
            .id("manage")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.overview = false;
                cx.notify()
            }));
        let balances = self.connections.iter().filter_map(|l| l.balance.as_ref());
        if balances.clone().next().is_none() {
            return page.child(
                div()
                    .mt(px(90.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(cards())
                    .child(
                        div()
                            .mt_6()
                            .text_size(px(23.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No accounts connected"),
                    )
                    .child(
                        t.caption("Your balances will appear here once you connect a bank.")
                            .mt_2()
                            .mb_5(),
                    )
                    .child(manage.child("Go to integrations")),
            );
        }
        let total = balances.map(|b| b.cents).try_fold(0i64, i64::checked_add);
        page = page
            .child(t.caption("Total balance").mt_9())
            .child(
                div()
                    .text_size(px(44.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb_8()
                    .child(total.map(euro).unwrap_or_else(|| "Unavailable".into())),
            )
            .child(section("Accounts", t));
        for (i, link) in self.connections.iter().enumerate() {
            if let Some(b) = &link.balance {
                page = page.child(
                    row()
                        .gap_4()
                        .h(px(84.))
                        .child(bank_icon(i, t))
                        .child(div().flex_1().child(BANKS[i]).child(t.caption(
                            if link.message.is_some() {
                                "Last known balance"
                            } else {
                                b.kind
                            },
                        )))
                        .child(euro(b.cents)),
                )
            }
        }
        page.child(row().mt_5().child(manage.child("Manage accounts")))
    }
}
fn heading(s: &'static str) -> Div {
    div()
        .text_size(px(32.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s)
}
fn section(s: &'static str, t: Theme) -> Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .border_b_1()
        .border_color(rgb(t.rule))
        .pb_3()
        .child(s)
}
impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::new(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let content = if self.overview {
            self.overview(t, cx)
        } else {
            self.integrations(t, cx)
        };
        div()
            .size_full()
            .flex()
            .bg(rgb(t.paper))
            .text_color(rgb(t.ink))
            .text_size(px(15.))
            .child(self.sidebar(t, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .id(if self.overview {
                        "overview"
                    } else {
                        "integrations"
                    })
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .p(px(42.))
                            .child(div().w_full().max_w(px(760.)).child(content)),
                    ),
            )
    }
}
