use crate::ui::{
    Setup,
    components::{heading, mark, more, row, rule, section, section_card, status},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};
use momoni_services::{Connection, ConnectionStatus};
use std::{collections::BTreeSet, time::Instant};
/// Sits on the window itself, without a card.
pub(in crate::ui) fn connect_page() -> Div {
    div().flex().flex_col().items_center().py(px(56.)).px_5()
}

impl Dashboard {
    fn integration(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Div {
        let link = &self.finance.connections()[i];
        let provider = BANKS[i].provider;
        let action = if provider.is_some() {
            "Connect"
        } else {
            "Import"
        };
        if !link.busy && !link.linked() && !link.pending() {
            return div()
                .child(
                    self.provider_row(i, t, cx)
                        .role(Role::Button)
                        .focusable()
                        .tab_stop(true)
                        .focus_visible(|r| r.bg(rgb(t.active)))
                        .cursor_pointer()
                        .aria_label(format!("{action} {}", BANKS[i].name))
                        .active(|s| s.opacity(0.65))
                        .child(provider_name(
                            i,
                            provider.map_or("Transaction export", |p| p.name),
                            t,
                        ))
                        .child(
                            row()
                                .gap_2()
                                .rounded_full()
                                .bg(rgb(t.ink).alpha(0.085))
                                .h(px(34.))
                                .px_4()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(action)
                                .child(
                                    div()
                                        .relative()
                                        .left(px(2. * self.hover[i].value()))
                                        .child(self.icons.marks.symbol("Forward", 15.)),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.setup = Setup::bank(i);
                            this.hover = Default::default();
                            cx.notify();
                        })),
                )
                .when_some(link.message, |d, m| {
                    d.child(t.caption(m).px_3())
                        .children(provider.map(|provider| {
                            t.caption(format!("{} setup ↗", provider.name))
                                .id(("setup", i))
                                .px_3()
                                .py_2()
                                .cursor_pointer()
                                .hover(|s| s.text_color(rgb(t.ink)))
                                .on_click(move |_, _, cx| cx.open_url(provider.setup_url))
                        }))
                });
        }
        let count = link.accounts.len();
        let (name, color) = match link.status() {
            ConnectionStatus::Checking => ("Checking…", t.muted),
            ConnectionStatus::Connected => (
                if provider.is_some() {
                    "Connected"
                } else {
                    "Imported"
                },
                t.good(),
            ),
            ConnectionStatus::Reconnect => ("Reconnect", t.warn()),
            ConnectionStatus::Limited => ("Paused", t.muted),
            ConnectionStatus::Error => ("Connection error", t.bad()),
        };
        let unit = if count == 1 { "account" } else { "accounts" };
        let access = if link.transactions_enabled {
            "Balances and transactions"
        } else {
            "Balances only"
        };
        let detail = match (link.status(), link.message) {
            (ConnectionStatus::Limited, _) => {
                let next = link.next_check();
                let next = next.filter(|at| *at > chrono::Utc::now().timestamp());
                match next.and_then(super::overview::updated_at) {
                    Some(time) => format!("Bank limit reached  ·  Updates after {time}"),
                    None => "Bank limit reached  ·  Updates soon".into(),
                }
            }
            (_, Some(message)) => message.into(),
            _ if provider.is_none() => last_payment(link).unwrap_or_default(),
            _ => format!("{count} {unit}  ·  {access}"),
        };
        let label = format!("{} options", BANKS[i].name);
        let trigger = more(t, ("bank-options", i), label, !link.busy).on_click(cx.listener(
            move |this, event: &ClickEvent, _, cx| {
                if this.finance.connections()[i].busy {
                    return;
                }
                this.overlay = Some(crate::ui::BankOverlay::Menu(i, event.position()));
                cx.notify();
            },
        ));
        div().child(
            self.provider_row(i, t, cx)
                .child(provider_name(i, detail, t))
                .child(status(name, color))
                .child(trigger),
        )
    }
    fn provider_row(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.hover[i].value();
        row()
            .id(("provider", i))
            .px_3()
            .gap_4()
            .min_h(px(crate::ui::components::SETTING_HEIGHT))
            .py_2()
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
        let (i, start, back) = match &self.setup {
            Setup::List => return self.bank_list(t, cx),
            Setup::Binance { since } => return self.binance_setup(*since, t, cx),
            Setup::Connecting {
                bank,
                since,
                chosen,
                receiver,
            } => return self.progress(*bank, *since, chosen, receiver.is_some(), t, cx),
            Setup::Bank { bank, since, back } => (*bank, *since, *back),
        };
        let confirmation = self.confirmation(i, start, t, cx);
        let Some(back) = back else {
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

    pub(in crate::ui) fn logos(&self, tile: Div, start: Instant, t: Theme, active: bool) -> Div {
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
            .child(div().relative().left(px(-shift)).child(tile))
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

    fn progress(
        &self,
        i: usize,
        start: Instant,
        chosen: &BTreeSet<usize>,
        listening: bool,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let link = &self.finance.connections()[i];
        let choosing = !link.choices().is_empty();
        let title = if choosing {
            "Choose accounts".to_string()
        } else if link.pending() {
            "Waiting for approval".to_string()
        } else if link.linked() {
            "Syncing accounts".to_string()
        } else {
            format!("Connecting to {}", BANKS[i].name)
        };
        let mut page = connect_page()
            .child(self.logos(self.icons.tile_size(i, 56.), start, t, !choosing))
            .child(
                div()
                    .mt_5()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            );
        for (n, choice) in link.choices().iter().enumerate() {
            let checked = chosen.contains(&n);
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
                        this.setup.choose(n);
                        cx.notify();
                    })),
            );
        }
        if choosing {
            let count = chosen.len();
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
                            if let Setup::Connecting { chosen, .. } = &this.setup
                                && let Some(job) = this.finance.choose(i, chosen)
                            {
                                this.run_job(i, job, cx);
                            }
                        }))
                    }),
            );
        }
        if link.pending() && listening {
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
                        this.setup = Setup::List;
                        cx.notify();
                    })),
            );
        }
        page
    }

    fn confirmation(&self, i: usize, start: Instant, t: Theme, cx: &mut Context<Self>) -> Div {
        let (title, detail, action) = match BANKS[i].provider {
            Some(provider) => (
                format!("Connect {}", BANKS[i].name),
                format!(
                    "Read-only access to your EUR balances and transactions via {}.",
                    provider.name
                ),
                "Continue ↗",
            ),
            None => (
                format!("Import {}", BANKS[i].name),
                "In the Trade Republic app, open Profile → Statements → Transaction export and choose all transactions. Then drop the CSV file here.".into(),
                "Choose CSV file",
            ),
        };
        connect_page()
            .py_8()
            .child(self.logos(self.icons.tile_size(i, 56.), start, t, false))
            .child(
                div()
                    .mt_5()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(t.caption(detail).mt_2().max_w(px(330.)).text_center())
            .child(
                t.button(true)
                    .id("continue")
                    .mt_6()
                    .px_6()
                    .py_3()
                    .child(action)
                    .active(|s| s.opacity(0.7))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if BANKS[i].provider.is_none() {
                            return this.choose_export(cx);
                        }
                        this.setup = Setup::List;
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
                        match &mut this.setup {
                            Setup::Bank { back, .. } if !this.reduced => {
                                *back = Some(Instant::now())
                            }
                            setup => setup.leave(),
                        }
                        cx.notify();
                    })),
            )
    }

    fn bank_list(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let banks = section_card(t).children((0..BANKS.len()).map(|i| {
            div()
                .when(i > 0, |d| d.child(rule(t)))
                .child(self.integration(i, t, cx))
        }));
        let banks = banks.child(rule(t)).child(self.binance_row(t, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(section("Integrations", t).child(banks))
            .children(self.investment_settings(t, cx))
            .child(self.appearance_settings(t, cx))
            .child(self.security(t, cx))
            .child(self.assistant_access(t, cx))
    }
}

/// An import is as recent as its last payment.
fn last_payment(link: &Connection) -> Option<String> {
    let rows = link.accounts.iter().flat_map(|a| &a.activity);
    let last = rows.map(|row| row.timestamp).max()?;
    let day = chrono::DateTime::from_timestamp(last, 0)?;
    Some(day.format("Payments up to %-d %b %Y").to_string())
}

fn provider_name(i: usize, detail: impl Into<SharedString>, t: Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(BANKS[i].name))
        .child(t.caption(detail).mt_1().text_size(px(13.)))
}
