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
            .hover(|h| h.opacity(0.86))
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
const MARKS: [&[u8]; BANKS.len()] = [
    include_bytes!("../assets/revolut.svg"),
    include_bytes!("../assets/otp.svg"),
    include_bytes!("../assets/trade-republic.svg"),
];

#[derive(Default)]
pub(crate) struct ProviderIcons {
    pixels: i32,
    images: Vec<std::sync::Arc<RenderImage>>,
}

impl ProviderIcons {
    // Rasterize once at the display's physical resolution, including after a monitor change.
    fn prepare(&mut self, scale: f32, cx: &App) {
        let pixels = (MARK_SIZE * scale).round() as i32;
        if pixels == self.pixels {
            return;
        }
        let edge = DevicePixels(pixels);
        let renderer = cx.svg_renderer();
        self.images = MARKS
            .iter()
            .map(|bytes| {
                let mark = renderer
                    .parse_svg(bytes)
                    .expect("valid embedded provider mark");
                renderer
                    .render_parsed(&mark, SvgSize::ExactSize(size(edge, edge)))
                    .expect("render provider mark")
            })
            .collect();
        self.pixels = pixels;
    }

    fn tile(&self, index: usize) -> Div {
        row()
            .justify_center()
            .size(px(42.))
            .flex_shrink_0()
            .rounded(px(11.))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgba(0x00000014))
            .child(img(self.images[index].clone()).size(px(MARK_SIZE)))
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
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(45. * (1. - self.highlight.value())))
                            .h(px(41.))
                            .rounded_lg()
                            .bg(rgb(t.active)),
                    )
                    .children([(true, "Overview"), (false, "Integrations")].map(
                        |(overview, name)| {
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
                                .when(!active, |r| r.hover(|h| h.bg(rgba((t.ink << 8) | 11))))
                                .active(|h| h.opacity(0.7))
                                .cursor_pointer()
                                .child(icon(overview, color))
                                .child(name)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.navigate(overview);
                                    cx.notify()
                                }))
                        },
                    )),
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
        } else if i == 2 {
            "Cash account"
        } else if i == 0 {
            "Personal account"
        } else {
            "Current account"
        };
        let cancel = link.pending.is_some() || link.account.is_some();
        let message=link.message.or_else(||link.pending.as_ref().map(|_|"After approval, copy the full 127.0.0.1 address, even if the page fails to load. Paste it here only."));
        div()
            .child(
                self.provider_row(i, t, cx)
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
                        t.button(link.pending.is_some())
                            .id(("connect", i))
                            .active(|h| h.opacity(0.62))
                            .child(action)
                            .on_click(cx.listener(move |this, _, _, cx| this.connect(i, cx))),
                    ),
            )
            .when_some(message, |d, m| d.child(t.caption(m).px_5().pb_3()))
    }
    fn provider_row(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.hover[i].value();
        row()
            .id(("provider", i))
            .when(i == 0, |r| r.rounded_t(px(17.)))
            .when(i == BANKS.len() - 1, |r| r.rounded_b(px(17.)))
            .px_5()
            .gap_4()
            .h(px(82.))
            .when(i > 0, |r| r.border_t_1().border_color(rgb(t.rule)))
            .bg(rgba((t.ink << 8) | (p * 11.) as u32))
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.hover[i].set(*inside, 0.12);
                cx.notify()
            }))
            .child(self.icons.tile(i))
    }

    fn integrations(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let empty = self.connections.iter().all(|l| l.balance.is_none());
        let providers = div()
            .rounded(px(18.))
            .overflow_hidden()
            .border_1()
            .border_color(rgb(t.rule))
            .bg(rgb(t.rail))
            .children((0..BANKS.len()).map(|i| self.integration(i, t, cx)));
        let subtitle = if empty {
            "Connect an account to see your cash balance."
        } else {
            "Manage your connected cash accounts."
        };
        let setup = t
            .caption("Link a bank ↗")
            .id("setup")
            .text_size(px(13.))
            .cursor_pointer()
            .hover(|h| h.text_color(rgb(t.ink)))
            .on_click(|_, _, cx| cx.open_url("https://enablebanking.com/cp/applications"));
        let header = row()
            .justify_between()
            .mb_8()
            .child(
                div()
                    .flex_1()
                    .mr_5()
                    .child(heading("Integrations"))
                    .child(t.caption(subtitle).mt_2()),
            )
            .child(cards());
        let note = t
            .caption("Read-only access via Enable Banking. Only EUR cash balances are included.")
            .text_size(px(13.));
        div()
            .child(header)
            .child(
                row()
                    .justify_between()
                    .mb_3()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Accounts"))
                    .child(setup),
            )
            .child(providers)
            .child(
                row()
                    .mt_4()
                    .gap_2()
                    .child(div().text_color(rgb(t.muted)).child("ⓘ"))
                    .child(note),
            )
    }
    fn overview(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let mut page = div().child(heading("Overview"));
        let manage = t
            .button(true)
            .id("manage")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.navigate(false);
                cx.notify()
            }));
        let mut balances = self
            .connections
            .iter()
            .filter_map(|l| l.balance.as_ref().map(|b| b.cents));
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
        let total = balances.try_fold(0i64, i64::checked_add);
        page = page
            .child(t.caption("Total cash").mt_9())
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
                        .child(self.icons.tile(i))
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
        self.icons.prepare(window.scale_factor(), cx);
        let t = Theme::new(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let p = self
            .transition
            .map_or(1., |start| (start.elapsed().as_secs_f32() / 0.18).min(1.));
        let offset = (1. - p).powi(3);
        if p < 1. || self.highlight.running() || self.hover.iter().any(Motion::running) {
            window.request_animation_frame();
        }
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
                        div().flex().justify_center().p(px(42.)).child(
                            div()
                                .w_full()
                                .max_w(px(740.))
                                .relative()
                                .top(px(if self.reduced { 0. } else { offset * 5. }))
                                .opacity(1. - offset * 0.55)
                                .child(content),
                        ),
                    ),
            )
    }
}

use std::time::Instant;

// Retarget from the current value when a pointer reverses direction.
#[derive(Default)]
pub(crate) struct Motion {
    from: f32,
    to: f32,
    started: Option<Instant>,
    duration: f32,
}
impl Motion {
    fn value(&self) -> f32 {
        let Some(start) = self.started else {
            return self.to;
        };
        let p = (start.elapsed().as_secs_f32() / self.duration).min(1.);
        self.to + (self.from - self.to) * (1. - p).powi(3)
    }
    fn set(&mut self, on: bool, duration: f32) {
        self.from = self.value();
        self.to = if on { 1. } else { 0. };
        self.started = (duration > 0.).then(Instant::now);
        self.duration = duration;
    }
    fn running(&self) -> bool {
        self.started
            .is_some_and(|s| s.elapsed().as_secs_f32() < self.duration)
    }
}
impl Dashboard {
    pub fn navigate(&mut self, overview: bool) {
        if self.overview == overview {
            return;
        }
        self.overview = overview;
        self.transition = Some(Instant::now());
        self.highlight
            .set(overview, if self.reduced { 0. } else { 0.18 });
        self.hover = Default::default();
    }
}
