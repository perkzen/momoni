//! Settings: a list of sections, and the header above each of them.
mod integrations;

use crate::ui::{
    Section, Setup,
    components::{Glow, PILL, PLAIN_HEIGHT, RULE, SETTING_ICON, heading, lined_card, plain, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};
pub(in crate::ui) use integrations::connect_page;
use momoni_services::ConnectionStatus;

/// The name of a group, above its card.
pub(in crate::ui) fn group(name: &'static str, t: Theme) -> Div {
    let name = t.caption(name).text_size(px(13.));
    name.font_weight(FontWeight::MEDIUM).px(px(18.)).mb_2()
}

/// A group of plain rows that opens under the switch it depends on. It takes
/// no clicks until it is open.
pub(in crate::ui) fn opening_group(
    name: &'static str,
    shown: f32,
    rows: Vec<Div>,
    t: Theme,
) -> Div {
    let count = rows.len() as f32;
    // The space above it, its name, the edge of its card and the rows.
    let height = 24. + 29. + 12. + count * PLAIN_HEIGHT + (count - 1.) * RULE;
    div()
        .relative()
        .pt_6()
        .opacity(shown)
        .child(group(name, t))
        .child(lined_card(t, SETTING_ICON, rows))
        .when(shown < 1., |d| {
            // The rows reach below the shortened group, so cover them whole.
            let cover = div().absolute().top_0().left_0().right_0().h(px(height));
            d.h(px(height * shown)).child(cover.occlude())
        })
}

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
    const ALL: [Self; 5] = [
        Self::Integrations,
        Self::Appearance,
        Self::Security,
        Self::Phone,
        Self::Assistants,
    ];
    fn title(self) -> &'static str {
        match self {
            Self::Integrations => "Integrations",
            Self::Appearance => "Appearance",
            Self::Security => "Security",
            Self::Phone => "iPhone",
            Self::Assistants => "AI agents",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Integrations => "Bank",
            Self::Appearance => "Theme",
            Self::Security => "Lock",
            Self::Phone => "Phone",
            Self::Assistants => "Assistants",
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
                        Section::Appearance => self.appearance_settings(t, cx),
                        Section::Security => self.security(t, cx),
                        Section::Phone => self.phone_copy(t, cx),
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
        // Connecting is a step with a title of its own. The name of the section
        // comes back together with its list.
        let (title, shown) = match self.setup {
            Setup::Connecting { .. } | Setup::Binance { .. } | Setup::Bank { back: None, .. } => {
                ("", 0.)
            }
            Setup::Bank { back: Some(at), .. } => {
                (section.title(), (at.elapsed().as_secs_f32() / 0.2).min(1.))
            }
            Setup::Top | Setup::Open(_) | Setup::Phone(_) => (section.title(), 1.),
        };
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
            .child(heading(title).opacity(shown))
    }

    fn section_list(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let rows = Section::ALL.map(|section| self.section_row(section, t, cx));
        lined_card(t, SETTING_ICON, rows)
    }

    /// Only the name, and a dot when something inside needs a look.
    fn section_row(&self, section: Section, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = section.title();
        let marks = &self.icons.marks;
        let problem = self.section_problem(section);
        let label = match &problem {
            Some(problem) => format!("{title}, {problem}"),
            None => title.into(),
        };
        plain(marks.setting_icon(section.icon()), title)
            .id(title)
            .role(Role::Button)
            .aria_label(label)
            .focusable()
            .tab_stop(true)
            .rounded(px(14.))
            .cursor_pointer()
            .glow(rgb(t.ink).alpha(0.045), 14.)
            .focus_visible(|r| r.bg(rgb(t.active)))
            .active(|r| r.bg(rgb(t.ink).alpha(0.05)))
            .when(problem.is_some(), |r| {
                r.child(div().size(px(7.)).rounded_full().bg(rgb(t.warn())))
            })
            .child(div().opacity(0.6).child(marks.symbol("Forward", 17.)))
            .on_click(cx.listener(move |this, event, _, cx| {
                this.show_setup(Setup::Open(section), event);
                cx.notify();
            }))
    }

    /// What needs a look inside a section.
    fn section_problem(&self, section: Section) -> Option<String> {
        match section {
            Section::Integrations => self.integrations_problem(),
            Section::Appearance => self.appearance_error.map(Into::into),
            Section::Security => self.guard.error().map(Into::into),
            Section::Phone => None,
            Section::Assistants => self.assistants.error().map(Into::into),
        }
    }

    fn integrations_problem(&self) -> Option<String> {
        let links = self.finance.connections();
        let with = |status| {
            let of = links.iter().zip(BANKS);
            let of = of.filter(move |(link, _)| link.linked() && link.status() == status);
            of.map(|(_, bank)| bank.name).collect::<Vec<_>>()
        };
        let ended = with(ConnectionStatus::Reconnect);
        if !ended.is_empty() {
            return Some(format!("Reconnect {}", list(&ended)));
        }
        let mut failed = with(ConnectionStatus::Error);
        let coins = self.finance.binance();
        if coins.connected && !coins.busy && coins.failed() && coins.paused().is_none() {
            failed.push("Binance");
        }
        if !failed.is_empty() {
            return Some(format!("Could not update {}", list(&failed)));
        }
        self.price_problem().map(Into::into)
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
