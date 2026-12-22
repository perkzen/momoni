use crate::ui::{
    components::{card, empty_card, feature_card, heading, mark, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};
use momoni_services::ConnectionStatus;
use std::time::Instant;
impl Dashboard {
    fn integration(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Div {
        let link = &self.finance.connections()[i];
        if !link.busy && !link.linked() && !link.pending() {
            return div()
                .child(
                    self.provider_row(i, t, cx)
                        .role(Role::Button)
                        .focusable()
                        .tab_stop(true)
                        .focus_visible(|r| r.bg(rgb(t.active)))
                        .cursor_pointer()
                        .aria_label(format!("Connect {}", BANKS[i].name))
                        .active(|s| s.opacity(0.65))
                        .child(provider_name(i, BANKS[i].provider.name, t))
                        .child(
                            row()
                                .gap_2()
                                .rounded_full()
                                .bg(rgb(t.ink).alpha(0.085))
                                .h(px(34.))
                                .px_4()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Connect")
                                .child(
                                    div()
                                        .relative()
                                        .left(px(2. * self.hover[i].value()))
                                        .child(self.icons.marks.symbol("Forward", 15.)),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selection = Some((i, Instant::now()));
                            this.hover = Default::default();
                            cx.notify();
                        })),
                )
                .when_some(link.message, |d, m| {
                    d.child(t.caption(m).px_3()).child(
                        t.caption(format!("{} setup ↗", BANKS[i].provider.name))
                            .id(("setup", i))
                            .px_3()
                            .py_2()
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(t.ink)))
                            .on_click(move |_, _, cx| cx.open_url(BANKS[i].provider.setup_url)),
                    )
                });
        }
        let count = link.accounts.len();
        let light = t.light();
        let (status, color) = match link.status() {
            ConnectionStatus::Checking => ("Checking…", t.muted),
            ConnectionStatus::Connected => ("Connected", if light { 0x16814c } else { 0x50c88a }),
            ConnectionStatus::Reconnect => ("Reconnect", if light { 0xb85806 } else { 0xffb454 }),
            ConnectionStatus::Error => {
                ("Connection error", if light { 0xbd3535 } else { 0xff8585 })
            }
        };
        let unit = if count == 1 { "account" } else { "accounts" };
        let access = if link.transactions_enabled {
            "Balances and transactions"
        } else {
            "Balances only"
        };
        let detail = format!("{count} {unit}  ·  {access}");
        let trigger = row()
            .id(("bank-options", i))
            .role(Role::Button)
            .focusable()
            .tab_stop(!link.busy)
            .focus_visible(|r| r.bg(rgb(t.active)))
            .size(px(34.))
            .justify_center()
            .gap(px(3.))
            .rounded(px(9.))
            .when(!link.busy, |s| s.cursor_pointer())
            .when(link.busy, |s| s.opacity(0.35))
            .aria_label(format!("{} options", BANKS[i].name))
            .hover(|s| s.bg(rgb(t.active)))
            .active(|s| s.opacity(0.65))
            .children((0..3).map(|_| div().size(px(4.)).rounded_full().bg(rgb(t.muted))))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if this.finance.connections()[i].busy {
                    return;
                }
                this.overlay = Some(crate::ui::BankOverlay::Menu(i, event.position()));
                cx.notify();
            }));
        div()
            .child(
                self.provider_row(i, t, cx)
                    .child(provider_name(i, detail, t))
                    .child(
                        row()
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
                                    .child(status),
                            ),
                    )
                    .child(trigger),
            )
            .when_some(link.message, |d, m| d.child(t.caption(m).px_3().pb_3()))
    }
    fn provider_row(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.hover[i].value();
        row()
            .id(("provider", i))
            .px_3()
            .gap_4()
            .min_h(px(76.))
            .py_3()
            .rounded(px(12.))
            .bg(rgba((t.ink << 8) | (p * 11.) as u32))
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.hover[i].set(*inside, if this.reduced { 0. } else { 0.12 });
                cx.notify()
            }))
            .child(self.icons.tile(i))
    }

    pub(in crate::ui) fn settings(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        div()
            .child(heading("Settings"))
            .child(self.integrations(t, cx))
    }

    fn integrations(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        if let Some((i, start)) = self.connecting {
            return self.progress(i, start, t, cx);
        }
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

    fn logos(&self, i: usize, start: Instant, t: Theme, active: bool) -> Div {
        let time = if self.reduced {
            1.
        } else {
            start.elapsed().as_secs_f32()
        };
        let shift = if active {
            0.
        } else {
            28. * (1. - (time / 0.38).min(1.)).powi(3)
        };
        row()
            .justify_center()
            .gap(px(6.))
            .child(
                div()
                    .relative()
                    .left(px(-shift))
                    .child(self.icons.tile_size(i, 56.)),
            )
            .children((0..5).map(|j| {
                let time = if active && !self.reduced {
                    time % 1.35
                } else {
                    time
                };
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
            )
    }

    fn progress(&self, i: usize, start: Instant, t: Theme, cx: &mut Context<Self>) -> Div {
        let link = &self.finance.connections()[i];
        let choosing = !link.choices().is_empty();
        let title = if choosing {
            "Choose accounts".to_string()
        } else if self.direct_login && link.busy {
            "Check your Trade Republic app".to_string()
        } else if link.pending() {
            "Waiting for approval".to_string()
        } else if link.linked() {
            "Syncing accounts".to_string()
        } else {
            format!("Connecting to {}", BANKS[i].name)
        };
        let mut page = empty_card(t)
            .child(self.logos(i, start, t, !choosing))
            .child(
                div()
                    .mt_5()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            );
        for (n, choice) in link.choices().iter().enumerate() {
            let checked = self.selected_accounts.contains(&n);
            let checkbox = crate::ui::components::checkbox(t, checked);
            page = page.child(
                row()
                    .id(("choice", n))
                    .mt_3()
                    .w(px(288.))
                    .justify_between()
                    .bg(rgb(t.rail))
                    .rounded(px(12.))
                    .p_4()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(t.active)))
                    .child(choice.label.clone())
                    .child(checkbox)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.selected_accounts.insert(n) {
                            this.selected_accounts.remove(&n);
                        }
                        cx.notify();
                    })),
            );
        }
        if choosing {
            let count = self.selected_accounts.len();
            let text = match count {
                0 => "Import accounts".to_owned(),
                1 => "Import 1 account".to_owned(),
                n => format!("Import {n} accounts"),
            };
            page = page.child(
                t.button(true)
                    .id("import-accounts")
                    .mt_6()
                    .px_6()
                    .py_3()
                    .child(text)
                    .when(count == 0, |button| button.opacity(0.35).cursor_default())
                    .when(count > 0, |button| {
                        button.on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(job) = this.finance.choose(i, &this.selected_accounts) {
                                this.run_job(i, job, cx);
                            }
                        }))
                    }),
            );
        }
        if link.pending() && self.receiver.is_some() {
            page = page.child(
                t.caption("Approve in your browser. Momoni will reopen automatically.")
                    .mt_2()
                    .max_w(px(280.))
                    .text_center(),
            );
        } else if link.pending() {
            page = page
                .child(
                    t.caption(
                        "Automatic return unavailable. Copy the full return URL after approval.",
                    )
                    .mt_2(),
                )
                .child(
                    t.button(true)
                        .id("paste")
                        .mt_6()
                        .child("Paste return URL")
                        .on_click(cx.listener(move |this, _, _, cx| this.connect(i, cx))),
                );
        }
        if let Some(message) = link.message {
            page = page.child(t.caption(message).mt_2().text_center());
        }
        if !link.busy {
            page = page.child(
                t.caption("Cancel")
                    .id("cancel")
                    .px_4()
                    .py_2()
                    .mt_3()
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(t.ink)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.finance.cancel_authorization(i);
                        this.selected_accounts.clear();
                        this.receiver = None;
                        this.connecting = None;
                        cx.notify();
                    })),
            );
        }
        page
    }

    fn confirmation(&self, i: usize, start: Instant, t: Theme, cx: &mut Context<Self>) -> Div {
        let logos = self.logos(i, start, t, false);
        empty_card(t)
            .py_8()
            .child(logos)
            .child(
                div()
                    .mt_5()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Connect {}", BANKS[i].name)),
            )
            .child(
                t.caption(format!(
                    "Read-only access to your EUR {} via {}.",
                    if matches!(BANKS[i].id, "otp" | "revolut") {
                        "balances and transactions"
                    } else {
                        "cash balances"
                    },
                    BANKS[i].provider.name
                ))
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
            .when(BANKS[i].id == "trade-republic", |d| {
                d.child(
                    t.caption("Unofficial sync · Experimental")
                        .id("tr-unofficial")
                        .mt_3()
                        .py_2()
                        .cursor_pointer()
                        .hover(|s| s.text_color(rgb(t.ink)))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            // Run the native modal outside GPUI's current view update.
                            cx.spawn(async move |this, cx| {
                                let Some(login) = crate::trade_login::prompt() else {
                                    return;
                                };
                                let _ = this.update(cx, |this, cx| {
                                    this.selection = None;
                                    if let Some(job) = this.finance.trade_login(i, login) {
                                        this.run_job(i, job, cx)
                                    }
                                    cx.notify()
                                });
                            })
                            .detach();
                        })),
                )
            })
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
        let banks = feature_card(t)
            .px_3()
            .pb_3()
            .child(section("Integrations"))
            .children((0..BANKS.len()).map(|i| {
                div()
                    .when(i > 0, |d| {
                        d.child(
                            div()
                                .ml(px(70.))
                                .mr_3()
                                .h(px(1.))
                                .bg(rgb(t.ink).alpha(0.075)),
                        )
                    })
                    .child(self.integration(i, t, cx))
            }));
        let security = card(t)
            .mt_4()
            .pt_5()
            .px_3()
            .pb_3()
            .child(section("Security"))
            .child(
                row()
                    .min_h(px(76.))
                    .p_3()
                    .gap_4()
                    .child(
                        row()
                            .size(px(42.))
                            .flex_shrink_0()
                            .justify_center()
                            .rounded(px(12.))
                            .bg(rgb(t.ink).alpha(0.07))
                            .child(self.icons.marks.symbol("Lock", 23.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("App lock"))
                            .child(t.caption("Touch ID or PIN").mt_1().text_size(px(13.))),
                    )
                    .child(
                        t.caption("Planned")
                            .rounded_full()
                            .px_3()
                            .py_1()
                            .bg(rgb(t.ink).alpha(0.065))
                            .text_size(px(12.)),
                    ),
            );
        div().child(banks).child(security)
    }
}

fn section(name: &'static str) -> Div {
    div()
        .px_3()
        .mb_2()
        .text_size(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(name)
}

fn provider_name(i: usize, detail: impl Into<SharedString>, t: Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(BANKS[i].name))
        .child(t.caption(detail).mt_1().text_size(px(13.)))
}
