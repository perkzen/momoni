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
    wires: Option<std::sync::Arc<RenderImage>>,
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
        let wires = renderer
            .parse_svg(include_bytes!("../assets/connections.svg"))
            .expect("valid connection illustration");
        self.wires = Some(
            renderer
                .render_parsed(
                    &wires,
                    SvgSize::ExactSize(size(DevicePixels(pixels * 5), DevicePixels(pixels * 3))),
                )
                .expect("render connections"),
        );
        self.pixels = pixels;
    }

    fn tile(&self, index: usize) -> Div {
        self.tile_size(index, 42.)
    }
    fn tile_size(&self, index: usize, edge: f32) -> Div {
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

    fn connections(&self, t: Theme) -> Div {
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
    fn sidebar(&self, t: Theme, cx: &mut Context<Self>) -> Div {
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
    fn integration(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Div {
        let link = &self.connections[i];
        if !link.busy && link.account.is_none() && link.pending.is_none() {
            return div()
                .child(
                    self.provider_row(i, t, cx)
                        .cursor_pointer()
                        .aria_label(format!("Connect {}", BANKS[i]))
                        .active(|s| s.opacity(0.65))
                        .child(
                            div()
                                .flex_1()
                                .font_weight(FontWeight::MEDIUM)
                                .child(BANKS[i]),
                        )
                        .child(
                            div()
                                .relative()
                                .left(px(3. * self.hover[i].value()))
                                .text_size(px(23.))
                                .text_color(rgb(t.muted))
                                .child("›"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selection = Some((i, Instant::now()));
                            this.hover = Default::default();
                            cx.notify();
                        })),
                )
                .when_some(link.message, |d, m| {
                    d.child(t.caption(m).px_3()).child(
                        t.caption("Enable Banking setup ↗")
                            .id(("setup", i))
                            .px_3()
                            .py_2()
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(t.ink)))
                            .on_click(|_, _, cx| {
                                cx.open_url("https://enablebanking.com/cp/applications")
                            }),
                    )
                });
        }
        let action = if link.busy {
            "Connecting…"
        } else if link.pending.is_some() {
            "Paste return URL"
        } else {
            "Refresh"
        };
        let status = if link.balance.is_some() {
            Some("Connected · EUR")
        } else if link.pending.is_some() {
            Some("Waiting for approval")
        } else {
            None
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
                            .when_some(status, |d, label| d.child(t.caption(label).mt_1())),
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
            .when_some(message, |d, m| d.child(t.caption(m).px_3().pb_3()))
    }
    fn provider_row(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.hover[i].value();
        row()
            .id(("provider", i))
            .px_3()
            .gap_4()
            .h(px(74.))
            .border_t_1()
            .border_color(rgb(t.rule))
            .bg(rgba((t.ink << 8) | (p * 11.) as u32))
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.hover[i].set(*inside, if this.reduced { 0. } else { 0.12 });
                cx.notify()
            }))
            .child(self.icons.tile(i))
    }

    fn integrations(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let Some((i, start)) = self.selection else {
            return self.bank_list(t, cx);
        };
        let confirmation = self.confirmation(i, start, t, cx);
        let Some(back) = self.returning else {
            return confirmation;
        };
        // Keep both views centered independently while their heights differ.
        let elapsed = back.elapsed().as_secs_f32();
        let exit = (elapsed / 0.125).min(1.);
        let enter = ((elapsed - 0.045) / 0.175).clamp(0., 1.);
        div()
            .relative()
            .child(
                self.bank_list(t, cx)
                    .relative()
                    .left(px(-16. * (1. - enter).powi(3)))
                    .opacity(1. - (1. - enter).powi(2)),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        confirmation
                            .relative()
                            .left(px(14. * exit * exit))
                            .opacity(1. - exit),
                    ),
            )
            .child(div().absolute().inset_0().occlude())
    }

    fn confirmation(&self, i: usize, start: Instant, t: Theme, cx: &mut Context<Self>) -> Div {
        let time = if self.reduced {
            1.
        } else {
            start.elapsed().as_secs_f32()
        };
        let shift = 28. * (1. - (time / 0.38).min(1.)).powi(3);
        let logos = row()
            .justify_center()
            .gap(px(6.))
            .child(
                div()
                    .relative()
                    .left(px(-shift))
                    .child(self.icons.tile_size(i, 56.)),
            )
            .children((0..5).map(|j| {
                let phase = ((time - 0.2 - j as f32 * 0.075) / 0.5).clamp(0., 1.);
                let pulse = (std::f32::consts::PI * phase).sin();
                div()
                    .size(px(4.))
                    .rounded_full()
                    .bg(rgb(t.ink))
                    .opacity(0.34 + 0.65 * pulse)
            }))
            .child(
                row()
                    .relative()
                    .left(px(shift))
                    .size(px(56.))
                    .justify_center()
                    .rounded(px(17.))
                    .bg(rgb(0x202023))
                    .border_1()
                    .border_color(rgb(0x39393c))
                    .child(mark()),
            );
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(logos)
            .child(
                div()
                    .mt_5()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Connect {}", BANKS[i])),
            )
            .child(
                t.caption("Read-only access to your EUR cash balance via Enable Banking.")
                    .mt_2()
                    .max_w(px(275.))
                    .text_center(),
            )
            .child(
                t.button(true)
                    .id("continue")
                    .mt_6()
                    .px_6()
                    .py_3()
                    .child("Continue ↗")
                    .active(|s| s.opacity(0.7))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection = None;
                        this.connect(i, cx);
                    })),
            )
            .child(
                t.caption("Back")
                    .id("back")
                    .cursor_pointer()
                    .px_4()
                    .py_2()
                    .mt_1()
                    .hover(|s| s.text_color(rgb(t.ink)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.reduced {
                            this.selection = None;
                        } else {
                            this.returning = Some(Instant::now());
                        }
                        cx.notify();
                    })),
            )
    }

    fn bank_list(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let connected = self
            .connections
            .iter()
            .any(|c| c.account.is_some() || c.balance.is_some());
        div()
            .child(
                div()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb_5()
                    .child(if connected {
                        "Integrations"
                    } else {
                        "Connect a bank"
                    }),
            )
            .children((0..BANKS.len()).map(|i| self.integration(i, t, cx)))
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
                    .child(self.icons.connections(t))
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
        if self
            .returning
            .is_some_and(|start| start.elapsed().as_secs_f32() >= 0.220)
        {
            self.selection = None;
            self.returning = None;
        }
        if self.returning.is_some()
            || (!self.reduced
                && self
                    .selection
                    .is_some_and(|(_, start)| start.elapsed().as_secs_f32() < 1.))
            || p < 1.
            || self.sidebar_width.running()
            || self.highlight.running()
            || self.hover.iter().any(Motion::running)
        {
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
                                .max_w(px(if self.overview { 740. } else { 440. }))
                                .when(!self.overview, |d| {
                                    d.min_h(window.viewport_size().height - px(84.))
                                        .flex()
                                        .flex_col()
                                        .justify_center()
                                })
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
        self.selection = None;
        self.returning = None;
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
