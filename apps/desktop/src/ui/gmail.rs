//! The Gmail row in Settings, which brings in Trade Republic statements.
use super::{
    BankOverlay,
    components::{pill, status},
    theme::Theme,
};
use crate::{BANKS, Dashboard, gmail_login};
use gpui::{prelude::*, *};
use momoni_services::gmail::{Job, REFUSED};

impl Dashboard {
    pub(crate) fn run_gmail(&mut self, job: Job, cx: &mut Context<Self>) {
        cx.notify();
        let work = cx.background_spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let completion = work.await;
            let _ = this.update(cx, |this, cx| {
                this.finance.finish_gmail(completion);
                cx.notify();
            });
        })
        .detach();
    }

    /// Native prompts run outside GPUI's current view update.
    fn ask_gmail<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        ask: impl FnOnce(&mut AsyncApp) -> Option<T> + 'static,
        then: impl FnOnce(&mut Self, T) -> Option<Job> + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let Some(answer) = ask(cx) else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.guard.locked() {
                    return;
                }
                if let Some(job) = then(this, answer) {
                    this.run_gmail(job, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connect_gmail(&self, cx: &mut Context<Self>) {
        self.ask_gmail(
            cx,
            |cx| gmail_login::connect(|url| cx.update(|cx| cx.open_url(url))),
            |this, login| this.finance.connect_gmail(login),
        );
    }

    pub(super) fn gmail_action(&mut self, action: usize, cx: &mut Context<Self>) {
        match action {
            0 if self.finance.gmail().message == Some(REFUSED) => self.connect_gmail(cx),
            0 => {
                if let Some(job) = self.finance.check_gmail(true) {
                    self.run_gmail(job, cx);
                }
            }
            _ => self.finance.disconnect_gmail(),
        }
    }

    pub(super) fn gmail_actions(&self) -> [&'static str; 2] {
        let refused = self.finance.gmail().message == Some(REFUSED);
        [
            if refused {
                "Sign in again"
            } else {
                "Check now"
            },
            "Disconnect",
        ]
    }

    pub(super) fn gmail(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let gmail = self.finance.gmail();
        let payments = self
            .finance
            .connections()
            .iter()
            .zip(BANKS)
            .filter(|(_, bank)| bank.id == "trade-republic")
            .flat_map(|(link, _)| &link.accounts)
            .map(|account| account.statements.len())
            .sum::<usize>();
        let detail: SharedString = match payments {
            _ if gmail.locked() || !gmail.connected() => gmail.summary().into(),
            0 => gmail.summary().into(),
            1 => "1 Trade Republic payment".into(),
            n => format!("{n} Trade Republic payments").into(),
        };
        let light = t.light();
        let state = if gmail.busy {
            Some(("Checking…", t.muted))
        } else if !gmail.connected() {
            None
        } else if gmail.message == Some(REFUSED) {
            Some(("Reconnect", if light { 0xb85806 } else { 0xffb454 }))
        } else if gmail.message.is_some() {
            Some(("Needs attention", if light { 0xb85806 } else { 0xffb454 }))
        } else {
            Some(("Connected", if light { 0x16814c } else { 0x50c88a }))
        };
        let line = super::components::setting(self.icons.marks.gmail(), "Gmail", detail, t).when(
            !gmail.busy && !gmail.connected(),
            |d| {
                d.child(
                    pill(t, "connect-gmail", "Connect Gmail")
                        .child("Connect")
                        .child(self.icons.marks.symbol("Forward", 15.))
                        .on_click(cx.listener(|this, _, _, cx| this.connect_gmail(cx))),
                )
            },
        );
        let line = if gmail.locked() && !gmail.busy {
            line.child(
                pill(t, "unlock-statements", "Add statement password")
                    .child("Add password")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ask_gmail(
                            cx,
                            |_| gmail_login::statement_password(),
                            |this, password| this.finance.unlock_statements(password),
                        )
                    })),
            )
        } else {
            line.children(state.map(|(name, color)| status(name, color)))
        };
        let busy = gmail.busy;
        div()
            .child(line.when(gmail.connected(), |d| {
                d.child(
                    super::components::more(t, "gmail-options", "Gmail options", !busy).on_click(
                        cx.listener(move |this, event: &ClickEvent, _, cx| {
                            if !this.finance.gmail().busy {
                                this.overlay = Some(BankOverlay::Gmail(event.position()));
                                cx.notify();
                            }
                        }),
                    ),
                )
            }))
            .when_some(gmail.message, |d, m| d.child(t.caption(m).px_3().pb_3()))
    }
}
