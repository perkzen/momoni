//! Import a transaction export, from the file picker or dropped on the window.
use super::{Motion, Page, components::row, theme::Theme};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};
use momoni_services::import::{Imported, read};
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Busy,
    Done,
    Failed,
}

/// How an import or a refresh went. It goes away by itself or with a click.
pub(crate) struct Notice {
    text: SharedString,
    tone: Tone,
    position: Motion,
    /// Dropping it stops the timer of a notice that was replaced.
    _timer: Task<()>,
}

/// The one bank without a connection.
pub(super) fn bank() -> usize {
    BANKS
        .iter()
        .position(|bank| bank.provider.is_none())
        .expect("a bank that imports files")
}

fn result(imported: &Imported) -> String {
    let payments = |n| if n == 1 { "payment" } else { "payments" };
    match imported.new {
        0 if imported.shares => "Added your shares".into(),
        0 => "Nothing new in this file".into(),
        n if imported.first => format!(
            "Imported {n} {}. Check that the balance matches {}.",
            payments(n),
            BANKS[imported.bank].name
        ),
        n => format!("{n} new {}", payments(n)),
    }
}

impl Dashboard {
    pub(super) fn choose_export(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picker.await {
                let _ = this.update(cx, |this, cx| this.import_files(paths, cx));
            }
        })
        .detach();
    }

    fn import_files(&mut self, mut paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        // Without the saved data an import would be lost when Momoni quits.
        if self.startup_error.is_some() || self.guard.locked() {
            return;
        }
        let Some(path) = paths.pop() else {
            return;
        };
        if !paths.is_empty() {
            return self.notify(Err("Drop one file at a time.".into()), cx);
        }
        let work = cx.background_spawn(async move { read(&path) });
        cx.spawn(async move |this, cx| {
            let export = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.guard.locked() {
                    return;
                }
                let imported = export.and_then(|export| this.finance.import(export));
                if imported.as_ref().is_ok_and(|done| done.shares) {
                    this.check_prices(cx);
                }
                if imported.as_ref().is_ok_and(|done| done.first) {
                    this.go(Page::Overview);
                }
                this.notify(imported.map(|done| result(&done)).map_err(Into::into), cx);
            });
        })
        .detach();
    }

    pub(super) fn notify(&mut self, outcome: Result<String, String>, cx: &mut Context<Self>) {
        match outcome {
            Ok(text) => self.announce(text, Tone::Done, cx),
            Err(text) => self.announce(text, Tone::Failed, cx),
        }
    }

    pub(super) fn announce(&mut self, text: String, tone: Tone, cx: &mut Context<Self>) {
        // One that is already there only changes what it says.
        let shown = self.notice.as_ref().map(|n| n.position);
        let mut position = shown.unwrap_or_default();
        position.set(true, if self.reduced { 0. } else { 0.22 });
        let seconds = match tone {
            // The result replaces it long before.
            Tone::Busy => 300,
            Tone::Done => 5,
            Tone::Failed => 9,
        };
        self.notice = Some(Notice {
            text: text.into(),
            tone,
            position,
            _timer: cx.spawn(async move |this, cx| {
                let time = Duration::from_secs(seconds);
                cx.background_executor().timer(time).await;
                let _ = this.update(cx, |this, cx| this.dismiss_notice(cx));
            }),
        });
        cx.notify();
    }

    fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        if let Some(notice) = &mut self.notice {
            notice
                .position
                .set(false, if self.reduced { 0. } else { 0.15 });
        }
        cx.notify();
    }

    /// Whether the notice still moves. One that has left is removed.
    pub(super) fn notice_moves(&mut self) -> bool {
        let moves = self.notice.as_ref().is_some_and(|n| n.position.running());
        if !moves && self.notice.as_ref().is_some_and(|n| n.position.to == 0.) {
            self.notice = None;
        }
        moves
    }

    pub(super) fn drop_files(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        self.import_files(paths.paths().to_vec(), cx);
    }

    /// Covers the window while a file is over it. Place it below the dialogs,
    /// which block a drop.
    pub(super) fn drop_hint(&self, t: Theme) -> impl IntoElement {
        div()
            .invisible()
            .drag_over::<ExternalPaths>(|hint, _, _, _| hint.visible())
            .absolute()
            .inset_0()
            .p(px(14.))
            .bg(rgb(t.page))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .rounded(px(18.))
                    .border_2()
                    .border_dashed()
                    .border_color(rgb(t.ink).alpha(0.28))
                    .child(self.icons.tile_size(bank(), 56.))
                    .child(
                        div()
                            .mt_5()
                            .text_size(px(25.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Drop to import"),
                    )
                    .child(
                        t.caption(format!("Transaction export from {}", BANKS[bank()].name))
                            .mt_2(),
                    ),
            )
    }

    pub(super) fn toast(&self, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let notice = self.notice.as_ref()?;
        let position = notice.position.value();
        let toast = row()
            .absolute()
            .bottom(px(24. - 10. * (1. - position)))
            .left_0()
            .right_0()
            .justify_center()
            .opacity(position)
            .child(
                row()
                    .id("notice")
                    .role(Role::Status)
                    .aria_label(notice.text.clone())
                    .occlude()
                    .gap(px(10.))
                    .max_w(px(560.))
                    .px(px(16.))
                    .py(px(11.))
                    .rounded(px(14.))
                    .bg(rgb(t.raised))
                    .border_1()
                    .border_color(rgb(t.rule))
                    .shadow_lg()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .child(match notice.tone {
                        Tone::Busy => self.arrows(t).size(px(16.)).into_any_element(),
                        Tone::Done => self.icons.marks.glyph("Check", 18.).into_any_element(),
                        Tone::Failed => div()
                            .flex_shrink_0()
                            .size(px(7.))
                            .rounded_full()
                            .bg(rgb(t.bad()))
                            .into_any_element(),
                    })
                    .child(notice.text.clone())
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss_notice(cx))),
            );
        Some(toast)
    }
}

#[cfg(test)]
mod tests {
    use super::{Imported, bank, result};

    #[test]
    fn the_result_says_what_changed() {
        let imported = |new, first, shares| {
            result(&Imported {
                bank: bank(),
                new,
                first,
                shares,
            })
        };
        let text = |new, first| imported(new, first, false);
        assert_eq!(imported(0, false, true), "Added your shares");
        assert_eq!(imported(2, false, true), "2 new payments");
        assert_eq!(
            text(28, true),
            "Imported 28 payments. Check that the balance matches Trade Republic."
        );
        assert_eq!(text(1, false), "1 new payment");
        assert_eq!(text(4, false), "4 new payments");
        assert_eq!(text(0, false), "Nothing new in this file");
    }
}
