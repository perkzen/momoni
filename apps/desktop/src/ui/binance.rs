//! The Binance row in Settings, and the steps for a key that can only read.
use super::{
    BankOverlay, Motion,
    components::{SETTING_HEIGHT, more, pill, row, status},
    screens::{overview::updated_at, settings::connect_page},
    theme::Theme,
};
use crate::{
    Dashboard,
    form::{Field, Form},
};
use gpui::{prelude::*, *};
use momoni_services::binance::{CoinJob, SETUP_URL};
use std::time::Instant;

const STEPS: [(&str, &str); 4] = [
    (
        "Create a key",
        "In Binance, open API Management and choose Create API, then System generated.",
    ),
    (
        "Leave only “Enable Reading” on",
        "Do not turn on trading, transfers or withdrawals. Momoni refuses a key that can do more than read.",
    ),
    (
        "Skip the IP restriction",
        "A key that can only read works without one.",
    ),
    (
        "Copy both parts here",
        "Binance shows the secret key only once.",
    ),
];

#[derive(Default)]
pub(crate) struct BinanceSetup {
    /// When the setup page opened.
    since: Option<Instant>,
    hover: Motion,
}
impl BinanceSetup {
    pub(super) fn open(&mut self) {
        self.since = Some(Instant::now());
        self.hover = Motion::default();
    }
    pub(super) fn close(&mut self) {
        self.since = None;
    }
    pub(super) fn animating(&self, busy: bool) -> bool {
        let page = |start: Instant| busy || start.elapsed().as_secs_f32() < 1.;
        self.since.is_some_and(page) || self.hover.running()
    }
}

impl Dashboard {
    /// Also runs with the other automatic checks. Does nothing without a key
    /// and while Binance wants a pause.
    pub(crate) fn refresh_binance(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.finance.refresh_binance() {
            self.run_binance(job, cx);
        }
    }

    fn run_binance(&mut self, job: CoinJob, cx: &mut Context<Self>) {
        cx.notify();
        let work = cx.background_spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                let new = done.new_key();
                if this.finance.finish_binance(done) && new {
                    this.binance.close();
                }
                this.read_coin_history(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The first time takes a few minutes, so every list is saved on its own.
    fn read_coin_history(&mut self, cx: &mut Context<Self>) {
        let mut next = self.finance.read_coin_history();
        cx.spawn(async move |this, cx| {
            while let Some(job) = next {
                let done = cx.background_spawn(async move { job.run() }).await;
                let Ok(following) = this.update(cx, |this, cx| {
                    cx.notify();
                    this.finance.finish_coin_history(done)
                }) else {
                    break;
                };
                next = following;
            }
        })
        .detach();
    }

    /// Ask for both parts of the key until they can be sent, or are cancelled.
    fn paste_binance_key(&self, cx: &mut Context<Self>) {
        let mut form = Form {
            title: "Paste your Binance key".into(),
            detail: "Momoni first asks Binance what this key may do. Only a key that can just read is saved, and only in Keychain."
                .into(),
            action: "Connect",
            fields: vec![
                Field::secret("API key", "64 letters and digits"),
                Field::secret("Secret key", "64 letters and digits"),
            ],
            error: None,
        };
        cx.spawn(async move |this, cx| {
            while form.ask() {
                let sent = this.update(cx, |this, cx| {
                    let &[key, secret] = form.values().as_slice() else {
                        return Ok(());
                    };
                    if this.guard.locked() {
                        return Ok(());
                    }
                    let job = this.finance.connect_binance(key, secret)?;
                    let copied = cx.read_from_clipboard().and_then(|item| item.text());
                    if copied.is_some_and(|text| [key, secret].contains(&text.trim())) {
                        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                    }
                    this.run_binance(job, cx);
                    Ok(())
                });
                match sent {
                    Ok(Err(error)) => form.error = Some(error),
                    _ => return,
                }
            }
        })
        .detach();
    }

    pub(super) fn confirm_binance_disconnect(&self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            "Disconnect Binance from Momoni?",
            Some("This removes the key from Keychain and the saved coins and prices from this Mac. Nothing changes at Binance. To delete the key there too, open API Management."),
            &["Cancel", "Disconnect"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(1) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    if !this.guard.locked() {
                        this.investing = this.finance.disconnect_binance().err();
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// What is going on, for Settings and the card in Investments.
    pub(super) fn binance_state(&self) -> String {
        let data = self.finance.binance();
        let updated = data.updated_at().and_then(updated_at);
        if data.busy {
            return "Updating…".into();
        }
        if let Some(until) = data.paused().and_then(updated_at) {
            let shown = updated.map_or(String::new(), |at| format!("  ·  Values from {at}"));
            return format!("Binance asked for a pause until {until}{shown}");
        }
        match (data.failed().then_some(data.message).flatten(), updated) {
            (Some(error), Some(at)) => format!("{error} Showing values from {at}."),
            (Some(error), None) => error.into(),
            (None, Some(at)) => format!("Updated {at}"),
            (None, None) => "Waiting for the first values".into(),
        }
    }

    pub(super) fn binance_row(&self, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let data = self.finance.binance();
        let p = self.binance.hover.value();
        let base = row()
            .id("binance")
            .px_3()
            .gap_4()
            .min_h(px(SETTING_HEIGHT))
            .py_2()
            .rounded(px(12.))
            .bg(rgba((t.ink << 8) | (p * 11.) as u32))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                let duration = if this.reduced { 0. } else { 0.12 };
                this.binance.hover.set(*inside, duration);
                cx.notify()
            }))
            .child(self.icons.marks.binance(42.));
        let name = |detail: String| {
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Binance"))
                .child(t.caption(detail).mt_1().text_size(px(13.)))
        };
        if !data.connected {
            return base
                .role(Role::Button)
                .focusable()
                .tab_stop(true)
                .focus_visible(|r| r.bg(rgb(t.active)))
                .cursor_pointer()
                .aria_label("Connect Binance")
                .active(|s| s.opacity(0.65))
                .child(name("Crypto, with a read-only key".into()))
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
                                .left(px(2. * p))
                                .child(self.icons.marks.symbol("Forward", 15.)),
                        ),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.binance.open();
                    cx.notify();
                }));
        }
        let light = t.light();
        let (state, color) = if data.busy {
            ("Checking…", t.muted)
        } else if data.paused().is_some() {
            ("Paused", t.muted)
        } else if data.failed() {
            ("Not updated", if light { 0xb85806 } else { 0xffb454 })
        } else {
            ("Connected", if light { 0x16814c } else { 0x50c88a })
        };
        let detail = match data.coins().len() {
            _ if data.busy || data.failed() || data.paused().is_some() => self.binance_state(),
            1 => format!("1 coin  ·  {}", self.binance_state()),
            n => format!("{n} coins  ·  {}", self.binance_state()),
        };
        base.child(name(detail)).child(status(state, color)).child(
            more(t, "binance-options", "Binance options", !data.busy).on_click(cx.listener(
                |this, event: &ClickEvent, _, cx| {
                    if !this.finance.binance().busy {
                        this.overlay = Some(BankOverlay::Binance(event.position()));
                        cx.notify();
                    }
                },
            )),
        )
    }

    /// Steps for the key, while the page is open.
    pub(super) fn binance_setup(&self, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let start = self.binance.since?;
        let data = self.finance.binance();
        let steps = STEPS.iter().enumerate().map(|(i, (title, detail))| {
            div()
                .flex()
                .gap_3()
                .child(
                    row()
                        .flex_shrink_0()
                        .size(px(24.))
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(t.ink).alpha(0.085))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child((i + 1).to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::MEDIUM).child(*title))
                        .child(t.caption(*detail).text_size(px(13.)).mt(px(2.))),
                )
        });
        let page = connect_page()
            .py_8()
            .child(self.logos(self.icons.marks.binance(56.), start, t, data.busy))
            .child(
                div()
                    .mt_5()
                    .text_size(px(25.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if data.connected {
                        "Change the Binance key"
                    } else {
                        "Connect Binance"
                    }),
            )
            .child(
                t.caption("Momoni reads your coins and their prices. It cannot trade, transfer or withdraw.")
                    .mt_2()
                    .max_w(px(360.))
                    .text_center(),
            )
            .child(
                div()
                    .mt_6()
                    .w_full()
                    .max_w(px(410.))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .children(steps),
            )
            // What went wrong with the key that was just pasted.
            .children(data.message.map(|message| {
                div()
                    .mt_5()
                    .max_w(px(410.))
                    .px_4()
                    .py_3()
                    .rounded(px(12.))
                    .bg(rgb(t.ink).alpha(0.065))
                    .text_size(px(13.5))
                    .child(message)
            }));
        if data.busy {
            return Some(page.child(t.caption("Checking what this key may do…").mt_6()));
        }
        Some(
            page.child(
                row()
                    .mt_6()
                    .gap_3()
                    .child(
                        pill(t, "open-binance", "Open Binance ↗")
                            .h(px(44.))
                            .px_6()
                            .text_size(px(15.))
                            .child("Open Binance ↗")
                            .on_click(|_, _, cx| cx.open_url(SETUP_URL)),
                    )
                    .child(
                        t.button(true)
                            .id("paste-binance")
                            .role(Role::Button)
                            .aria_label("Paste key")
                            .focusable()
                            .tab_stop(true)
                            .px_6()
                            .py_3()
                            .child("Paste key…")
                            .active(|s| s.opacity(0.7))
                            .on_click(cx.listener(|this, _, _, cx| this.paste_binance_key(cx))),
                    ),
            )
            .child(
                t.caption("Back")
                    .id("binance-back")
                    .cursor_pointer()
                    .px_4()
                    .py_2()
                    .mt_1()
                    .hover(|s| s.text_color(rgb(t.ink)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.binance.close();
                        cx.notify();
                    })),
            ),
        )
    }
}
