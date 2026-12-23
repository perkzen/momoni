use super::{
    Page, Setup,
    backdrop::menu as menu_surface,
    components::{Glow, checkbox, row, veil},
    theme::{Cards, Theme},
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

/// One line in a menu. Choosing it closes the menu first.
fn choice(
    name: &'static str,
    t: Theme,
    cx: &mut Context<Dashboard>,
    run: impl Fn(&mut Dashboard, &mut Window, &mut Context<Dashboard>) + 'static,
) -> Stateful<Div> {
    div()
        .id(name)
        .cursor_pointer()
        .rounded(px(8.))
        .text_size(px(14.))
        .px_3()
        .py_2()
        .glow(rgb(t.ink).alpha(0.08), 8.)
        .child(name)
        .on_click(cx.listener(move |this, _, window, cx| {
            // A second click while the menu fades out must not run it again.
            if this.overlay.close(this.moves()) {
                run(this, window, cx);
                cx.notify();
            }
        }))
}

impl Dashboard {
    pub(super) fn bank_overlay(
        &self,
        t: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let overlay = self.overlay.drawn()?;
        let open = self.overlay.is_open();
        let shown = self.overlay.progress();
        let dialog = matches!(overlay, BankOverlay::Manage { .. });
        let backdrop = veil("dismiss-overlay", shown, open)
            .when(!dialog, |d| d.bg(rgba(0)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.overlay.close(this.moves());
                cx.notify();
            }));
        // Dialogs hold more text and stay solid.
        let look = if dialog {
            Theme {
                cards: Cards::Flat,
                ..t
            }
        } else {
            t
        };
        let panel = menu_surface(look, 14.).occlude().opacity(shown);
        let root = div()
            .size_full()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center();
        let viewport = window.viewport_size();
        // Opens upwards when there is no room below.
        let menu = |panel: Div, point: &Point<Pixels>, choices: Vec<Stateful<Div>>| {
            let height = 43. * choices.len() as f32;
            // It comes from the button.
            let slide = px(6. * (1. - shown));
            let top = if point.y + px(height + 24.) > viewport.height {
                point.y - px(height + 13.) + slide
            } else {
                point.y + px(18.) - slide
            };
            let left = (point.x - px(195.)).clamp(px(8.), viewport.width - px(220.));
            panel
                .absolute()
                .top(top.max(px(8.)))
                .left(left)
                .w(px(212.))
                .p(px(5.))
                .children(choices)
        };
        Some(match overlay {
            BankOverlay::Menu(index, point) => {
                root.child(backdrop)
                    .child(menu(panel, point, self.bank_choices(*index, t, cx)))
            }
            BankOverlay::Binance(point) => {
                let choices = vec![
                    choice("Refresh", t, cx, |this, _, cx| this.refresh_binance(cx)),
                    choice("Change key…", t, cx, |this, _, _| {
                        this.setup = Setup::binance();
                    }),
                    choice("Disconnect", t, cx, |this, window, cx| {
                        this.confirm_binance_disconnect(window, cx)
                    })
                    .text_color(rgb(t.bad())),
                ];
                root.child(backdrop).child(menu(panel, point, choices))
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
                            .glow(rgb(t.ink).alpha(0.08), 8.)
                            .justify_between()
                            .child(account.label.clone())
                            .child(checkbox(t, !hidden[slot]))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(BankOverlay::Manage { hidden, .. }) =
                                    this.overlay.get_mut()
                                {
                                    hidden[slot] = !hidden[slot];
                                    cx.notify();
                                }
                            }))
                    }));
                let dialog = panel
                    .relative()
                    .top(px(10. * (1. - shown)))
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
                                t.button("cancel-management", false)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlay.close(this.moves());
                                        cx.notify();
                                    })),
                            )
                            .child(t.button("save-management", true).child("Save").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(BankOverlay::Manage { hidden, error, .. }) =
                                        this.overlay.get_mut()
                                    {
                                        match this.finance.set_hidden(i, hidden) {
                                            Ok(()) => {
                                                this.overlay.close(this.moves());
                                            }
                                            Err(message) => *error = Some(message),
                                        }
                                        cx.notify();
                                    }
                                }),
                            )),
                    );
                root.child(backdrop).child(dialog)
            }
        })
    }

    fn bank_choices(&self, i: usize, t: Theme, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let manage = choice("Manage accounts", t, cx, move |this, _, _| {
            let accounts = &this.finance.connections()[i].accounts;
            let manage = BankOverlay::Manage {
                bank: i,
                hidden: accounts.iter().map(|a| a.hidden).collect(),
                error: None,
            };
            this.overlay.open(manage, this.moves());
        });
        let live = BANKS[i].provider.is_some();
        let remove = if live { "Disconnect" } else { "Remove" };
        let remove = choice(remove, t, cx, move |this, window, cx| {
            this.confirm_disconnect(i, window, cx)
        })
        .text_color(rgb(t.bad()));
        if !live {
            let import = choice("Import CSV", t, cx, |this, _, cx| this.choose_export(cx));
            return vec![manage, import, remove];
        }
        let access = if self.finance.connections()[i].transactions_enabled {
            "Renew access"
        } else {
            "Enable transactions"
        };
        vec![
            manage,
            choice("Refresh", t, cx, move |this, _, cx| this.connect(i, cx)),
            choice(access, t, cx, move |this, window, cx| {
                this.confirm_transactions(i, window, cx)
            }),
            remove,
        ]
    }

    pub(super) fn confirm_transactions(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.setup, Setup::Connecting { .. }) {
            self.go(Page::Settings);
            cx.notify();
            return;
        }
        self.confirm(
            (
                &format!("Sync {} transactions?", BANKS[i].name),
                "Approve the same accounts at your bank. Momoni will read balances and up to 90 days of booked EUR transactions, including hidden accounts. History is saved locally without encryption. Your bank may replace the previous consent.",
                "Continue",
            ),
            PromptLevel::Info,
            move |this, cx| {
                if let Some(job) = this.finance.upgrade_transactions(i) {
                    this.go(Page::Settings);
                    this.run_job(i, job, cx)
                }
            },
            window,
            cx,
        );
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
        self.confirm(
            (
                &format!("{action} {} from Momoni?", BANKS[i].name),
                &detail,
                action,
            ),
            PromptLevel::Warning,
            move |this, _| this.finance.clear(i),
            window,
            cx,
        );
    }
}
