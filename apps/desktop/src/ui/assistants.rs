//! The Settings section that lets AI agents read Momoni through MCP.
use super::{
    components::{lined_card, pill, plain, row, section_card, setting, switch},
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

const MARK: f32 = 24.;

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
const CAN: [&str; 3] = [
    "See accounts and transactions",
    "See spending and subscriptions",
    "See and change your OTP INR",
];
const CANNOT: [&str; 3] = [
    "Move money or trade",
    "Change accounts or transactions",
    "See your other holdings",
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
        div()
            .child(card)
            .children(
                self.assistants
                    .error
                    .map(|error| note(error, t).text_color(rgb(t.warn()))),
            )
            .child(
                div()
                    .mt_6()
                    .grid()
                    .grid_cols(2)
                    .gap_3()
                    .child(self.rights("Agents can", CAN, Some(shown), t))
                    .child(self.rights("Agents cannot", CANNOT, None, t)),
            )
    }

    /// Checks turn green with the access they depend on. Without one, crosses.
    fn rights(
        &self,
        name: &'static str,
        rights: [&'static str; 3],
        access: Option<f32>,
        t: Theme,
    ) -> Div {
        let marks = &self.icons.marks;
        let layer = || row().absolute().inset_0().justify_center().rounded_full();
        let rows = rights.map(|right| {
            let quiet = if access.is_some() { "Check" } else { "Close" };
            let shown = access.unwrap_or(0.);
            let quiet = layer()
                .bg(rgb(t.ink).alpha(0.07))
                .opacity(1. - shown)
                .child(marks.symbol(quiet, 13.));
            let green = layer()
                .bg(rgb(t.good()).alpha(0.16))
                .opacity(shown)
                .child(marks.glyph("Check", 13.));
            let mark = div().relative().size(px(MARK)).flex_shrink_0();
            plain(mark.child(quiet).child(green), right)
        });
        div().child(group(name, t)).child(lined_card(t, MARK, rows))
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
