//! Settings: a list of sections, and the header above each of them.
mod integrations;

use crate::ui::{
    Section, Setup,
    components::{Glow, PILL, SETTING_HEIGHT, SETTING_ICON, heading, lined_card, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};
pub(in crate::ui) use integrations::connect_page;
use momoni_services::{Appearance, ConnectionStatus};

/// A quiet remark under a card.
pub(in crate::ui) fn note(text: impl Into<SharedString>, t: Theme) -> Div {
    t.caption(text).text_size(px(13.)).px(px(18.)).mt_3()
}

/// The names in a sentence: one, two and three.
fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [name] => (*name).into(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::Integrations => "Integrations",
            Self::Prices => "Prices",
            Self::Appearance => "Appearance",
            Self::Security => "Security",
            Self::Assistants => "Assistants",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Integrations => "Bank",
            Self::Appearance => "Theme",
            Self::Security => "Lock",
            Self::Prices | Self::Assistants => self.title(),
        }
    }
}

impl Dashboard {
    pub(in crate::ui) fn settings(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let page = match self.setup.section() {
            None => div()
                .child(heading("Settings"))
                .child(self.section_list(t, cx)),
            Some(section) => {
                div()
                    .child(self.section_heading(section, t, cx))
                    .child(match section {
                        Section::Integrations => self.integrations(t, cx),
                        Section::Prices => self.investment_settings(t, cx),
                        Section::Appearance => self.appearance_settings(t, cx),
                        Section::Security => self.security(t, cx),
                        Section::Assistants => self.assistant_access(t, cx),
                    })
            }
        };
        div()
            .flex()
            .justify_center()
            .child(page.w_full().max_w(px(720.)))
    }

    fn section_heading(&self, section: Section, t: Theme, cx: &mut Context<Self>) -> Div {
        // A running connection is left with Cancel, which also ends it.
        let back = !matches!(self.setup, Setup::Connecting { .. });
        row()
            .gap(px(14.))
            .when(back, |d| {
                d.child(
                    row()
                        .id("settings-back")
                        .role(Role::Button)
                        .aria_label("Back")
                        .focusable()
                        .tab_stop(true)
                        .mb_5()
                        .size(px(36.))
                        .flex_shrink_0()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(rgba(0))
                        .bg(rgb(t.ink).alpha(0.065))
                        .cursor_pointer()
                        .glow(rgb(t.ink).alpha(0.07), PILL)
                        .focus_visible(|r| r.border_color(rgb(t.ink)))
                        .active(|r| r.opacity(0.65))
                        .child(self.icons.marks.symbol("Back", 18.))
                        .on_click(cx.listener(|this, event, _, cx| {
                            this.setup_back(event);
                            cx.notify();
                        })),
                )
            })
            .child(heading(section.title()))
    }

    fn section_list(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let money = [
            Some(self.section_row(Section::Integrations, self.integrations_state(), t, cx)),
            self.can_price()
                .then(|| self.section_row(Section::Prices, self.prices_state(), t, cx)),
        ];
        let app = [
            (Section::Appearance, self.appearance_state()),
            (Section::Security, self.security_state()),
            (Section::Assistants, self.assistants_state()),
        ]
        .map(|(section, state)| self.section_row(section, state, t, cx));
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(lined_card(t, SETTING_ICON, money.into_iter().flatten()))
            .child(lined_card(t, SETTING_ICON, app))
    }

    /// `state` is what is going on, or an error that needs a look.
    fn section_row(
        &self,
        section: Section,
        state: Result<String, String>,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let title = section.title();
        let marks = &self.icons.marks;
        let (state, color) = match state {
            Ok(state) => (state, t.muted),
            Err(problem) => (problem, t.warn()),
        };
        row()
            .id(title)
            .role(Role::Button)
            .aria_label(format!("{title}, {state}"))
            .focusable()
            .tab_stop(true)
            .min_h(px(SETTING_HEIGHT))
            .px_3()
            .py_2()
            .gap_4()
            .rounded(px(14.))
            .cursor_pointer()
            .glow(rgb(t.ink).alpha(0.045), 14.)
            .focus_visible(|r| r.bg(rgb(t.active)))
            .active(|r| r.bg(rgb(t.ink).alpha(0.05)))
            .child(marks.setting_icon(section.icon()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        t.caption(state)
                            .truncate()
                            .mt_1()
                            .text_size(px(13.))
                            .text_color(rgb(color)),
                    ),
            )
            .child(div().opacity(0.6).child(marks.symbol("Forward", 17.)))
            .on_click(cx.listener(move |this, event, _, cx| {
                this.show_setup(Setup::Open(section), event);
                cx.notify();
            }))
    }

    /// Who is connected, or who needs a look.
    fn integrations_state(&self) -> Result<String, String> {
        let links = self.finance.connections();
        let with = |status| {
            let of = links.iter().zip(BANKS);
            let of = of.filter(move |(link, _)| link.linked() && link.status() == status);
            of.map(|(_, bank)| bank.name).collect::<Vec<_>>()
        };
        let coins = self.finance.binance();
        let ended = with(ConnectionStatus::Reconnect);
        if !ended.is_empty() {
            return Err(format!("Reconnect {}", list(&ended)));
        }
        let mut failed = with(ConnectionStatus::Error);
        if coins.connected && !coins.busy && coins.failed() && coins.paused().is_none() {
            failed.push("Binance");
        }
        if !failed.is_empty() {
            return Err(format!("Could not update {}", list(&failed)));
        }
        let linked = links.iter().zip(BANKS).filter(|(link, _)| link.linked());
        let mut names: Vec<_> = linked.map(|(_, bank)| bank.name).collect();
        names.extend(coins.connected.then_some("Binance"));
        Ok(if names.is_empty() {
            "Connect your banks and Binance".into()
        } else {
            list(&names)
        })
    }

    fn appearance_state(&self) -> Result<String, String> {
        if let Some(error) = self.appearance_error {
            return Err(error.into());
        }
        Ok(match self.finance.appearance() {
            Appearance::System => "Follows your Mac",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::list;

    #[test]
    fn names_read_like_a_sentence() {
        for (names, text) in [
            (&["Revolut"][..], "Revolut"),
            (&["Revolut", "Binance"], "Revolut and Binance"),
            (&["A", "B", "C"], "A, B and C"),
        ] {
            assert_eq!(list(names), text);
        }
    }
}
