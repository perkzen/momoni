//! The Settings section that lets AI assistants read Momoni through MCP.
use super::{
    components::{card, row, rule, section, setting, switch},
    motion::Motion,
    theme::Theme,
};
use crate::Dashboard;
use gpui::{prelude::*, *};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const COPIED: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Assistants {
    switch: Motion,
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
    pub(super) fn animating(&self) -> bool {
        self.switch.running()
    }
}

/// Adds the server that ships next to the app to Claude Code.
fn setup_command(app: &Path) -> String {
    let server = app.with_file_name("momoni-mcp");
    let quoted = server.to_string_lossy().replace('\'', r"'\''");
    format!("claude mcp add --scope user momoni -- '{quoted}'")
}

impl Dashboard {
    fn toggle_assistants(&mut self) {
        let on = !self.finance.assistants();
        self.assistants.error = self.finance.set_assistants(on).err();
        let time = if self.reduced { 0. } else { 0.16 };
        self.assistants.switch.set(self.finance.assistants(), time);
    }

    fn copy_setup(&mut self, cx: &mut Context<Self>) {
        let Ok(app) = std::env::current_exe() else {
            self.assistants.error = Some("Could not find the Momoni app.");
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(setup_command(&app)));
        self.assistants.copied = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn assistant_access(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let on = self.finance.assistants();
        let copied = self.assistants.copied.is_some_and(|c| c.elapsed() < COPIED);
        card(t)
            .mt_4()
            .pt_5()
            .px_3()
            .pb_3()
            .child(section("Assistants"))
            .child(
                setting(
                    self.icons.marks.symbol("Assistant", 23.),
                    "Assistant access",
                    "Claude and others can read your data and send it to their provider",
                    t,
                )
                .child(
                    switch(
                        t,
                        "assistants",
                        "Assistant access",
                        on,
                        self.assistants.switch.value(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_assistants();
                        cx.notify();
                    })),
                ),
            )
            .when(on, |d| {
                d.child(rule(t)).child(
                    setting(
                        self.icons.marks.symbol("Terminal", 23.),
                        "Claude Code",
                        "Paste the command into your terminal",
                        t,
                    )
                    .child(
                        row().child(
                            t.button(false)
                                .id("copy-setup")
                                .role(Role::Button)
                                .focusable()
                                .tab_stop(true)
                                .focus_visible(|r| r.underline())
                                .child(if copied { "Copied" } else { "Copy command" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.copy_setup(cx);
                                    cx.notify();
                                })),
                        ),
                    ),
                )
            })
            .when_some(self.assistants.error, |d, error| {
                d.child(t.caption(error).px_3().pb_3())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, setup_command};

    #[test]
    fn setup_survives_spaces_and_quotes_in_the_path() {
        let app = Path::new("/Users/a/It's here/Momoni.app/Contents/MacOS/Momoni");
        assert_eq!(
            setup_command(app),
            r"claude mcp add --scope user momoni -- '/Users/a/It'\''s here/Momoni.app/Contents/MacOS/momoni-mcp'"
        );
    }
}
