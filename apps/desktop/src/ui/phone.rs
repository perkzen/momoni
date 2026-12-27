//! The Settings section that copies Momoni to the owner's iPhone.
use super::{
    Section, Setup,
    components::{pill, row, section_card, setting},
    screens::settings::{connect_page, note},
    theme::Theme,
};
use crate::{Dashboard, touch_id};
use gpui::{prelude::*, *};
use momoni_services::transfer::{Keychain, Offer, Progress};
use qrcodegen::{QrCode, QrCodeEcc};
use std::time::Duration;

/// The edge of one square of the code. A whole number stays sharp.
const SQUARE: f32 = 5.;
/// The white edge that a camera needs around it, in squares.
const QUIET: i32 = 4;

/// How far the copy is.
pub(crate) enum Handover {
    /// macOS asks for Touch ID or the password.
    Asking,
    /// The keys and sessions are read from Keychain.
    Preparing,
    Shown(Offer, QrCode),
    Sent,
    Failed(&'static str),
}

impl Handover {
    fn show(offer: Offer) -> Self {
        match QrCode::encode_text(offer.code(), QrCodeEcc::Medium) {
            Ok(code) => Self::Shown(offer, code),
            Err(_) => Self::Failed("Could not draw the code. Try again."),
        }
    }

    /// What happened to the code, once something did.
    fn next(&self) -> Option<Self> {
        let Self::Shown(offer, _) = self else {
            return None;
        };
        match offer.progress() {
            Progress::Waiting => None,
            Progress::Sent => Some(Self::Sent),
            Progress::Ended => Some(Self::Failed("The code ended. Show a new one.")),
        }
    }
}

/// Always dark on white, because not every camera reads the opposite.
fn picture(code: &QrCode) -> impl IntoElement + use<> {
    let size = code.size();
    // Neighbours in a row are one bar, without a seam between them.
    let mut bars = vec![];
    for y in 0..size {
        let mut x = 0;
        while x < size {
            let start = x;
            while x < size && code.get_module(x, y) {
                x += 1;
            }
            if x > start {
                bars.push((start, y, x - start));
            }
            x += 1;
        }
    }
    let edge = px((size + 2 * QUIET) as f32 * SQUARE);
    let at = |squares: i32| px((squares + QUIET) as f32 * SQUARE);
    div()
        .id("phone-code")
        .role(Role::Image)
        .aria_label("Code for your iPhone")
        .size(edge)
        .flex_shrink_0()
        .rounded(px(22.))
        .bg(rgb(0xffffff))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    for (x, y, width) in &bars {
                        let bar =
                            Bounds::new(bounds.origin + point(at(*x), at(*y)), size_of(*width));
                        window.paint_quad(fill(bar, rgb(0x000000)));
                    }
                },
            )
            .size_full(),
        )
}

fn size_of(squares: i32) -> Size<Pixels> {
    size(px(squares as f32 * SQUARE), px(SQUARE))
}

impl Dashboard {
    /// The code gives access to every account, so the Mac's owner has to agree
    /// each time, also without an app lock.
    fn show_phone_code(&mut self, cx: &mut Context<Self>) {
        self.setup = Setup::Phone(Handover::Asking);
        let ask = touch_id::owner("copy your accounts to your iPhone");
        self.ask(ask, cx, |this, yes, cx| {
            if !matches!(this.setup, Setup::Phone(Handover::Asking)) {
                return;
            }
            if yes {
                this.prepare_phone_code(cx);
            } else {
                this.end_handover();
            }
        });
    }

    fn prepare_phone_code(&mut self, cx: &mut Context<Self>) {
        let job = match self.finance.copy_job() {
            Ok(job) => job,
            Err(error) => {
                self.setup = Setup::Phone(Handover::Failed(error));
                return;
            }
        };
        self.setup = Setup::Phone(Handover::Preparing);
        let work = cx.background_spawn(async move { Offer::new(job.run(&Keychain)?) });
        cx.spawn(async move |this, cx| {
            let offer = work.await;
            let shown = this.update(cx, |this, cx| {
                // Leaving the page, or the app lock, ended it in the meantime.
                if matches!(this.setup, Setup::Phone(Handover::Preparing)) {
                    this.setup = Setup::Phone(offer.map_or_else(Handover::Failed, Handover::show));
                    cx.notify();
                }
            });
            if shown.is_err() {
                return;
            }
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let waits = this.update(cx, |this, cx| {
                    let Setup::Phone(stage) = &mut this.setup else {
                        return false;
                    };
                    if let Some(next) = stage.next() {
                        *stage = next;
                        cx.notify();
                    }
                    matches!(stage, Handover::Shown(..))
                });
                if !waits.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Nobody can use the code after this.
    pub(super) fn end_handover(&mut self) {
        if matches!(self.setup, Setup::Phone(_)) {
            self.setup = Setup::Open(Section::Phone);
        }
    }

    pub(super) fn phone_copy(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let stage = match &self.setup {
            Setup::Phone(stage) => Some(stage),
            _ => None,
        };
        let title = |words: &'static str| {
            div()
                .mt_6()
                .text_size(px(25.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(words)
        };
        let close = |id: &'static str, words: &'static str, cx: &mut Context<Self>| {
            t.button(id, false)
                .aria_label(words)
                .px_6()
                .py_3()
                .child(words)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.end_handover();
                    cx.notify();
                }))
        };
        match stage {
            Some(Handover::Shown(offer, code)) => {
                let code_text = offer.code().to_owned();
                connect_page()
                    .py_4()
                    .child(picture(code))
                    .child(title("Scan this with your iPhone"))
                    .child(
                        t.caption(
                            "In Momoni on your iPhone, open Settings → Integrations and tap Copy from your Mac.",
                        )
                        .mt_2()
                        .max_w(px(350.))
                        .text_center(),
                    )
                    .child(
                        row()
                            .mt_6()
                            .gap_3()
                            .child(close("cancel-phone", "Cancel", cx))
                            .child(
                                t.button("copy-phone-code", false)
                                    .aria_label("Copy code")
                                    .px_6()
                                    .py_3()
                                    .child("Copy code")
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            code_text.clone(),
                                        ));
                                    }),
                            ),
                    )
                    .child(
                        t.caption("It works once, for 5 minutes. It opens all your accounts, so do not share it.")
                            .mt_5()
                            .text_size(px(13.))
                            .text_center(),
                    )
            }
            Some(Handover::Sent) => connect_page()
                .child(self.icons.marks.symbol("Phone", 44.))
                .child(title("Copied to your iPhone"))
                .child(
                    t.caption(
                        "Both now use the same bank approval. When it ends, renew it on this Mac and copy again.",
                    )
                    .mt_2()
                    .max_w(px(350.))
                    .text_center(),
                )
                .child(div().mt_6().child(close("phone-done", "Done", cx))),
            _ => {
                let waiting = matches!(stage, Some(Handover::Asking | Handover::Preparing));
                let error = match stage {
                    Some(Handover::Failed(error)) => Some(*error),
                    _ => None,
                };
                div()
                    .child(
                        section_card(t).child(
                            setting(
                                self.icons.marks.setting_icon("Phone"),
                                "Copy to your iPhone",
                                "Accounts, history, bank access and keys",
                                t,
                            )
                            .child(
                                pill(t, "show-phone-code", "Show code")
                                    .when(waiting, |r| r.opacity(0.5).cursor_default())
                                    .child(if waiting { "Preparing…" } else { "Show code" })
                                    .when(!waiting, |r| {
                                        r.on_click(cx.listener(|this, _, _, cx| {
                                            this.show_phone_code(cx);
                                            cx.notify();
                                        }))
                                    }),
                            ),
                        ),
                    )
                    .children(error.map(|error| note(error, t).text_color(rgb(t.warn()))))
                    .child(note(
                        "Both need the same Wi-Fi. The copy goes directly to your iPhone, encrypted, and replaces what Momoni has there.",
                        t,
                    ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not everything, because GPUI has a `test` of its own.
    use super::{Handover, QUIET, QrCode, QrCodeEcc, SQUARE};
    use crate::{
        Dashboard,
        ui::{Page, Section, Setup},
    };

    fn on(stage: Handover) -> Dashboard {
        Dashboard {
            page: Page::Settings,
            setup: Setup::Phone(stage),
            ..Default::default()
        }
    }

    #[test]
    fn leaving_the_page_or_escape_ends_the_code() {
        let mut d = on(Handover::Preparing);
        d.escape();
        assert!(matches!(d.setup, Setup::Open(Section::Phone)));
        let mut d = on(Handover::Preparing);
        d.go(Page::Overview);
        assert!(matches!(d.setup, Setup::Top));
    }

    #[test]
    fn the_longest_code_fits_the_page() {
        let hosts = ["255.255.255.255"; 4].join("+");
        let text = format!("MOMONI1:{}:65535:{hosts}", "F".repeat(64));
        let code = QrCode::encode_text(&text, QrCodeEcc::Medium).unwrap();
        assert!((code.size() + 2 * QUIET) as f32 * SQUARE <= 260.);
    }
}
