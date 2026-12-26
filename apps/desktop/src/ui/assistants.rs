//! The Settings section that lets AI agents read Momoni through MCP.
use super::{
    backdrop::menu,
    components::{pill, row, section_card, setting, switch},
    motion::Motion,
    screens::settings::note,
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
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

/// What agents may do, as the tools in `apps/mcp` allow. The INR they update
/// is the one in Momoni, never the account at OTP.
const RIGHTS: [(bool, &str); 4] = [
    (true, "Read accounts, transactions and investments"),
    (true, "Update the INR shown in Momoni"),
    (true, "Import a Trade Republic export"),
    (false, "Change your real accounts or move money"),
];

/// The rights, while the pointer is on the info icon.
struct Rights([(Arc<RenderImage>, &'static str); 4], Theme);
impl Render for Rights {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.1;
        let lines = self.0.iter().map(|(mark, text)| {
            row()
                .gap(px(10.))
                .child(img(mark.clone()).size(px(13.)).flex_shrink_0())
                .child(*text)
        });
        let lines = menu(t, 14.)
            .px_4()
            .py_3()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(13.))
            .text_color(rgb(t.ink))
            .children(lines);
        // Below the pointer, clear of the icon.
        div().pt_3().child(lines)
    }
}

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

The command is one path, so quote it if it contains spaces or quotes. Add it for my user account, not only this project, and keep my other servers. It cannot move money. It can only change what Momoni shows: update my OTP INR, for example from a screenshot, and import a Trade Republic export from my Mac. It needs no keys or environment variables.

When it is added, tell me whether I need to restart you and suggest a first question.",
        server.display()
    )
}

/// Homebrew keeps every version in its own folder and deletes the old one on an
/// upgrade. Its `opt` link always leads to the current one.
fn lasting(app: PathBuf) -> PathBuf {
    let parts: Vec<_> = app.components().collect();
    let Some(cellar) = parts.iter().position(|p| p.as_os_str() == "Cellar") else {
        return app;
    };
    let (Some(name), Some(rest)) = (parts.get(cellar + 1), parts.get(cellar + 3..)) else {
        return app;
    };
    let mut path: PathBuf = parts[..cellar].iter().collect();
    path.push("opt");
    path.push(name);
    path.extend(rest);
    path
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
        cx.write_to_clipboard(ClipboardItem::new_string(setup_prompt(&lasting(app))));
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
        let lines = RIGHTS.map(|(can, text)| (marks.permission(can), text));
        let rights = row()
            .id("agent-rights")
            .role(Role::Image)
            .aria_label(
                RIGHTS
                    .map(|(can, text)| {
                        format!(
                            "{}: {text}. ",
                            if can { "Agents can" } else { "Agents cannot" }
                        )
                    })
                    .concat(),
            )
            // Easy to hit, without making the row higher.
            .size(px(26.))
            .my(px(-4.))
            .justify_center()
            .opacity(0.7)
            .hover(|s| s.opacity(1.))
            .child(marks.symbol("Info", 15.))
            .tooltip_show_delay(Duration::from_millis(80))
            .tooltip(move |_, cx| cx.new(|_| Rights(lines.clone(), t)).into());
        let card = section_card(t).child(
            setting(
                marks.assistants(t),
                row().gap(px(2.)).child("Agent access").child(rights),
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
        div().child(card).children(
            self.assistants
                .error
                .map(|error| note(error, t).text_color(rgb(t.warn()))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, lasting, setup_prompt};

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

    #[test]
    fn a_homebrew_path_survives_an_upgrade() {
        for (app, lasts) in [
            (
                "/opt/homebrew/Cellar/momoni/0.1.0/libexec/Momoni.app/Contents/MacOS/Momoni",
                "/opt/homebrew/opt/momoni/libexec/Momoni.app/Contents/MacOS/Momoni",
            ),
            (
                "/Applications/Momoni.app/Contents/MacOS/Momoni",
                "/Applications/Momoni.app/Contents/MacOS/Momoni",
            ),
            ("/Users/a/Cellar/Momoni", "/Users/a/Cellar/Momoni"),
        ] {
            assert_eq!(lasting(app.into()), Path::new(lasts));
        }
    }
}
