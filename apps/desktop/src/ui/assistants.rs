//! The Settings section that lets AI assistants read Momoni through MCP.
use super::{
    components::{pill, reveal, section, section_card, setting, switch},
    motion::Motion,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Assistant {
    Claude,
    Codex,
    Other,
}

impl Assistant {
    const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Other];

    /// What to copy so this assistant can start the server that ships next to the app.
    fn setup(self, app: &Path) -> String {
        let server = app.with_file_name("momoni-mcp");
        let server = server.to_string_lossy();
        let quoted = server.replace('\'', r"'\''");
        match self {
            Self::Claude => format!("claude mcp add --scope user momoni -- '{quoted}'"),
            Self::Codex => format!("codex mcp add momoni -- '{quoted}'"),
            Self::Other => server.into_owned(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Assistants {
    switch: Motion,
    /// Fades in the confirmation on the button that was pressed.
    confirm: Motion,
    copied: Option<(Assistant, Instant)>,
    scroll: ScrollHandle,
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
    pub(super) fn animating(&self) -> bool {
        self.switch.running() || self.confirm.running()
    }
    /// Settings opens at the top, like every other page.
    pub(super) fn scroll_to_top(&self) {
        self.scroll.set_offset(Point::default());
    }
    /// Settings follows the rows down while they open at the end of the page.
    pub(super) fn scroll(&self) -> &ScrollHandle {
        if self.switch.running() && self.switch.to == 1. {
            self.scroll.scroll_to_bottom();
        }
        &self.scroll
    }
    fn copied(&self, assistant: Assistant) -> bool {
        self.copied
            .is_some_and(|(a, at)| a == assistant && at.elapsed() < COPIED)
    }
}

impl Dashboard {
    fn toggle_assistants(&mut self) {
        let on = !self.finance.assistants();
        self.assistants.error = self.finance.set_assistants(on).err();
        self.assistants.copied = None;
        let time = if self.reduced { 0. } else { 0.18 };
        let on = self.finance.assistants();
        self.assistants.switch.set(on, time);
        if on {
            self.assistants.scroll.scroll_to_bottom();
        }
    }

    fn copy_setup(&mut self, assistant: Assistant, cx: &mut Context<Self>) {
        let Ok(app) = std::env::current_exe() else {
            self.assistants.error = Some("Could not find the Momoni app.");
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(assistant.setup(&app)));
        self.assistants.copied = Some((assistant, Instant::now()));
        self.assistants.confirm.set(false, 0.);
        let time = if self.reduced { 0. } else { 0.16 };
        self.assistants.confirm.set(true, time);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn assistant(&self, assistant: Assistant, t: Theme, cx: &mut Context<Self>) -> Div {
        let copied = self.assistants.copied(assistant);
        let (tile, name, detail, id, label, next) = match assistant {
            Assistant::Claude => (
                "Claude",
                "Claude Code",
                "Anthropic",
                "copy-claude",
                "Copy command",
                "Paste it into your terminal",
            ),
            Assistant::Codex => (
                "Codex",
                "Codex",
                "OpenAI",
                "copy-codex",
                "Copy command",
                "Paste it into your terminal",
            ),
            Assistant::Other => (
                "MCP",
                "Other assistants",
                "Any app that runs local MCP servers",
                "copy-path",
                "Copy path",
                "Paste it as the server command",
            ),
        };
        let marks = &self.icons.marks;
        setting(
            marks.setting_tile(tile, 42.),
            name,
            if copied { next } else { detail },
            t,
        )
        .child(
            pill(t, id, label)
                .aria_label(format!("{label} for {name}"))
                // The label swap must not move the button.
                .w(px(142.))
                .px_0()
                .child(if copied {
                    div()
                        .opacity(self.assistants.confirm.value())
                        .child(marks.glyph("Check", 15.))
                } else {
                    div().child(marks.symbol("Copy", 15.))
                })
                .child(if copied { "Copied" } else { label })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.copy_setup(assistant, cx);
                    cx.notify();
                })),
        )
    }

    pub(super) fn assistant_access(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let on = self.finance.assistants();
        let open = self.assistants.switch.value();
        section("Assistants", t).child(
            section_card(t)
                .child(
                    setting(
                        self.icons
                            .marks
                            .assistants(if t.light() { t.rail } else { 0x24262b }),
                        "Assistant access",
                        "Assistants read your data and send it to their AI provider",
                        t,
                    )
                    .child(
                        switch(t, "assistants", "Assistant access", on, open).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.toggle_assistants();
                                cx.notify();
                            }),
                        ),
                    ),
                )
                .when(open > 0., |d| {
                    let rows = Assistant::ALL.map(|a| self.assistant(a, t, cx));
                    d.child(reveal(t, open, rows.into()))
                })
                .when_some(self.assistants.error, |d, error| {
                    d.child(t.caption(error).px_3().pb_3())
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Assistant, Path};

    #[test]
    fn setup_survives_spaces_and_quotes_in_the_path() {
        let app = Path::new("/Users/a/It's here/Momoni.app/Contents/MacOS/Momoni");
        let quoted = r"'/Users/a/It'\''s here/Momoni.app/Contents/MacOS/momoni-mcp'";
        assert_eq!(
            Assistant::Claude.setup(app),
            format!("claude mcp add --scope user momoni -- {quoted}")
        );
        assert_eq!(
            Assistant::Codex.setup(app),
            format!("codex mcp add momoni -- {quoted}")
        );
        // Pasted into a settings field, not a shell.
        assert_eq!(
            Assistant::Other.setup(app),
            "/Users/a/It's here/Momoni.app/Contents/MacOS/momoni-mcp"
        );
    }
}
