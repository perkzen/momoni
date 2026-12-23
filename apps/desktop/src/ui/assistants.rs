//! The Settings section that lets AI agents read Momoni through MCP.
use super::{
    components::{TILE, lined_card, pill, plain, row, section_card, setting, switch},
    motion::Motion,
    screens::settings::{group, note},
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// Long enough to read where to paste.
const COPIED: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(crate) struct Assistants {
    switch: Motion,
    /// Fades in the check mark after copying.
    confirm: Motion,
    copied: Option<Instant>,
    error: Option<&'static str>,
}

impl Assistants {
    pub(crate) fn new(on: bool) -> Self {
        let mut switch = Motion::default();
        switch.set(on, 0.);
        Self {
            switch,
            ..Default::default()
        }
    }
    pub(super) fn error(&self) -> Option<&'static str> {
        self.error
    }
    pub(super) fn animating(&self) -> bool {
        self.switch.running() || self.confirm.running()
    }
}

/// What agents may do, as the tools in `apps/mcp` allow.
const RIGHTS: [(&str, &str, &str); 4] = [
    ("Wallet", "Accounts and transactions", "Read"),
    ("Daily", "OTP INR", "Read and change"),
    ("Shares", "Trade Republic shares and Binance", "No access"),
    ("Transfer", "Moving money", "Never"),
];

/// Asks any agent to add the server that ships next to the app. Each one
/// knows its own configuration, so Momoni does not have to.
fn setup_prompt(app: &Path) -> String {
    let server = app.with_file_name("momoni-mcp");
    format!(
        "Add Momoni, my personal finance app, to your MCP servers so you can answer questions about my money.

Name: momoni
Transport: stdio
Command: {}
Arguments: none

The command is one path, so quote it if it contains spaces or quotes. Add it for my user account, not only this project, and keep my other servers. It cannot move money, and the only thing it can change is my OTP INR in Momoni, for example from a screenshot. It needs no keys or environment variables.

When it is added, tell me whether I need to restart you and suggest a first question.",
        server.display()
    )
}

impl Dashboard {
    fn toggle_assistants(&mut self) {
        let on = !self.finance.assistants();
        self.assistants.error = self.finance.set_assistants(on).err();
        self.assistants.copied = None;
        let time = if self.moves() { 0.16 } else { 0. };
        self.assistants.switch.set(self.finance.assistants(), time);
    }

    fn copy_setup(&mut self, cx: &mut Context<Self>) {
        // The button is still fading out just after access is turned off.
        if !self.finance.assistants() {
            return;
        }
        let Ok(app) = std::env::current_exe() else {
            self.assistants.error = Some("Could not find the Momoni app.");
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(setup_prompt(&app)));
        self.assistants.copied = Some(Instant::now());
        self.assistants.confirm.set(false, 0.);
        let time = if self.moves() { 0.16 } else { 0. };
        self.assistants.confirm.set(true, time);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn assistant_access(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let on = self.finance.assistants();
        let shown = self.assistants.switch.value();
        let copied = self.assistants.copied.is_some_and(|c| c.elapsed() < COPIED);
        let marks = &self.icons.marks;
        let card = section_card(t).child(
            setting(
                marks.assistants(t),
                "Agent access",
                if copied {
                    "Paste it into your agent"
                } else {
                    "What agents read goes to their AI provider"
                },
                t,
            )
            .when(shown > 0., |d| {
                d.child(
                    pill(t, "copy-setup", "Copy prompt")
                        // The label swap must not move the button.
                        .w(px(132.))
                        .px_0()
                        .opacity(shown)
                        .child(if copied {
                            div()
                                .opacity(self.assistants.confirm.value())
                                .child(marks.glyph("Check", 15.))
                        } else {
                            div().child(marks.symbol("Copy", 15.))
                        })
                        .child(if copied { "Copied" } else { "Copy prompt" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.copy_setup(cx);
                            cx.notify();
                        })),
                )
            })
            .child(
                switch(t, "assistants", "Agent access", on, shown).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.toggle_assistants();
                        cx.notify();
                    },
                )),
            ),
        );
        let rights = RIGHTS.map(|(icon, name, right)| {
            // As wide as the icon above, so the names line up.
            let symbol = marks.symbol(icon, 22.);
            let icon = row().w(px(TILE)).justify_center().child(symbol);
            plain(icon, name).child(t.caption(right).text_size(px(13.)))
        });
        div()
            .child(card)
            .children(
                self.assistants
                    .error
                    .map(|error| note(error, t).text_color(rgb(t.warn()))),
            )
            .child(group("What agents can do", t).mt_6())
            .child(lined_card(t, TILE, rights))
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, setup_prompt};

    #[test]
    fn prompt_names_the_bundled_server_and_no_agent() {
        let prompt = setup_prompt(Path::new(
            "/Users/a/It's here/Momoni.app/Contents/MacOS/Momoni",
        ));
        assert!(
            prompt.contains("\nCommand: /Users/a/It's here/Momoni.app/Contents/MacOS/momoni-mcp\n")
        );
        for name in ["claude", "codex", "antigravity"] {
            assert!(!prompt.to_lowercase().contains(name));
        }
    }
}
