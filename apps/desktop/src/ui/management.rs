use super::{
    Page,
    components::{checkbox, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};

pub(crate) enum BankOverlay {
    Menu(usize, Point<Pixels>),
    Binance(Point<Pixels>),
    Manage {
        bank: usize,
        hidden: Vec<bool>,
        error: Option<&'static str>,
    },
}

impl Dashboard {
    pub(super) fn bank_overlay(
        &self,
        overlay: &BankOverlay,
        t: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let backdrop = div()
            .size_full()
            .absolute()
            .inset_0()
            .id("dismiss-overlay")
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.overlay = None;
                cx.notify();
            }));
        let panel = div()
            .occlude()
            .bg(rgb(t.rail))
            .border_1()
            .border_color(rgb(t.rule))
            .rounded(px(14.))
            .shadow_lg();
        let root = div()
            .size_full()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center();
        let viewport = window.viewport_size();
        // Opens upwards when there is no room below.
        let menu = |panel: Div, point: &Point<Pixels>, height: f32| {
            let top = if point.y + px(height + 24.) > viewport.height {
                point.y - px(height + 13.)
            } else {
                point.y + px(18.)
            };
            let left = (point.x - px(195.)).clamp(px(8.), viewport.width - px(220.));
            panel
                .absolute()
                .top(top.max(px(8.)))
                .left(left)
                .w(px(212.))
                .p(px(5.))
        };
        let item = |id: ElementId, name: &'static str, danger: bool| {
            div()
                .id(id)
                .cursor_pointer()
                .rounded(px(8.))
                .text_size(px(14.))
                .px_3()
                .py_2()
                .hover(|s| s.bg(rgb(t.active)))
                .when(danger, |d| {
                    d.text_color(rgb(if t.light() { 0xbd3535 } else { 0xff8585 }))
                })
                .child(name)
        };
        match overlay {
            BankOverlay::Menu(index, point) => {
                let i = *index;
                let live = BANKS[i].provider.is_some();
                let height = if live { 172. } else { 129. };
                let menu = menu(panel, point, height).children(
                    [
                        "Manage accounts",
                        if live { "Refresh" } else { "Import CSV" },
                        if self.finance.connections()[i].transactions_enabled {
                            "Renew access"
                        } else {
                            "Enable transactions"
                        },
                        if live { "Disconnect" } else { "Remove" },
                    ]
                    .into_iter()
                    .enumerate()
                    .filter(move |(n, _)| *n != 2 || live)
                    .map(|(index, name)| {
                        item(("bank-action", index).into(), name, index == 3).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.overlay = None;
                                match index {
                                    0 => {
                                        this.overlay = Some(BankOverlay::Manage {
                                            bank: i,
                                            hidden: this.finance.connections()[i]
                                                .accounts
                                                .iter()
                                                .map(|a| a.hidden)
                                                .collect(),
                                            error: None,
                                        })
                                    }
                                    1 if live => this.connect(i, cx),
                                    1 => this.choose_export(cx),
                                    2 => this.confirm_transactions(i, window, cx),
                                    _ => this.confirm_disconnect(i, window, cx),
                                }
                                cx.notify();
                            },
                        ))
                    }),
                );
                root.child(backdrop).child(menu)
            }
            BankOverlay::Binance(point) => {
                let menu = menu(panel, point, 129.).children(
                    ["Refresh", "Change key…", "Disconnect"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, name)| {
                            item(("binance-action", index).into(), name, index == 2).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.overlay = None;
                                    match index {
                                        0 => this.refresh_binance(cx),
                                        1 => this.binance.open(),
                                        _ => this.confirm_binance_disconnect(window, cx),
                                    }
                                    cx.notify();
                                }),
                            )
                        }),
                );
                root.child(backdrop).child(menu)
            }
            BankOverlay::Manage {
                bank,
                hidden,
                error,
            } => {
                let i = *bank;
                let accounts = &self.finance.connections()[i].accounts;
                let list = div()
                    .id("account-visibility")
                    .max_h(px(212.))
                    .overflow_y_scroll()
                    .children(accounts.iter().enumerate().map(|(slot, account)| {
                        row()
                            .id(("visible", slot))
                            .h(px(50.))
                            .px_2()
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(t.active)))
                            .justify_between()
                            .child(account.label.clone())
                            .child(checkbox(t, !hidden[slot]))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(BankOverlay::Manage { hidden, .. }) = &mut this.overlay
                                {
                                    hidden[slot] = !hidden[slot];
                                    cx.notify();
                                }
                            }))
                    }));
                let dialog = panel
                    .w(px(386.))
                    .p_6()
                    .child(
                        row().gap_3().child(self.icons.tile(i)).child(
                            div()
                                .text_size(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(BANKS[i].name),
                        ),
                    )
                    .child(
                        t.caption("Include in Overview and total cash")
                            .mt_5()
                            .mb_2(),
                    )
                    .child(list)
                    .when_some(*error, |d, message| d.child(t.caption(message).mt_2()))
                    .child(
                        row()
                            .justify_end()
                            .gap_2()
                            .mt_5()
                            .child(
                                t.button(false)
                                    .id("cancel-management")
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlay = None;
                                        cx.notify();
                                    })),
                            )
                            .child(t.button(true).id("save-management").child("Save").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(BankOverlay::Manage { hidden, error, .. }) =
                                        &mut this.overlay
                                    {
                                        match this.finance.set_hidden(i, hidden) {
                                            Ok(()) => this.overlay = None,
                                            Err(message) => *error = Some(message),
                                        }
                                        cx.notify();
                                    }
                                }),
                            )),
                    );
                root.child(backdrop.bg(rgba(0x00000080))).child(dialog)
            }
        }
    }

    pub(super) fn confirm_transactions(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.connecting.is_some() {
            self.go(Page::Settings);
            cx.notify();
            return;
        }
        let answer=window.prompt(PromptLevel::Info,
            &format!("Sync {} transactions?",BANKS[i].name),
            Some("Approve the same accounts at your bank. Momoni will read balances and up to 90 days of booked EUR transactions, including hidden accounts. History is saved locally without encryption. Your bank may replace the previous consent."),
            &["Cancel","Continue"],cx);
        cx.spawn(async move |this, cx| {
            if let Ok(1) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    if this.guard.locked() {
                        return;
                    }
                    if let Some(job) = this.finance.upgrade_transactions(i) {
                        this.go(Page::Settings);
                        this.run_job(i, job, cx)
                    }
                });
            }
        })
        .detach();
    }

    fn confirm_disconnect(&self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let kept = if BANKS[i].id == "otp" && self.finance.investments().tracking {
            " Your INR deposits stay in Investments."
        } else {
            ""
        };
        let (action, detail) = if BANKS[i].provider.is_some() {
            (
                "Disconnect",
                format!(
                    "This removes the saved session, activity and balance history from this Mac.{kept} To revoke access, use your bank or Enable Banking."
                ),
            )
        } else {
            ("Remove", "This removes its payments, shares and balance history from this Mac. You can import the export again.".into())
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("{action} {} from Momoni?", BANKS[i].name),
            Some(&detail),
            &["Cancel", action],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(1) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    if this.guard.locked() {
                        return;
                    }
                    this.finance.clear(i);
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
