//! What renews, when, for how much, and from which account.
use super::{Dashboard, Selection, Theme, money, row};
use crate::BANKS;
use chrono::NaiveDate;
use gpui::{prelude::*, *};
use momoni_core::{
    euro,
    insights::{Kind, Recurring, pretty},
};

/// The bank statement names the company, not always the plan people know.
pub(in crate::ui) fn plan(item: &Recurring) -> String {
    match (item.kind, item.name.as_str()) {
        (Kind::Bill, name) => pretty(name).into_owned(),
        (_, "Wolt") => "Wolt+".into(),
        (_, "OpenAI") => "ChatGPT".into(),
        (_, name) => pretty(name).into_owned(),
    }
}

fn cadence(months: u32) -> String {
    match months {
        1 => "Monthly".into(),
        n => format!("Every {n} months"),
    }
}

pub(in crate::ui) fn due(next: NaiveDate, today: NaiveDate) -> String {
    match (next - today).num_days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        n if n > 1 => format!("In {n} days"),
        _ => "Expected".into(),
    }
}

impl Dashboard {
    pub(super) fn subscriptions(
        &self,
        items: &[Recurring],
        today: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut out = div();
        for (kind, title) in [
            (Kind::Subscription, "Subscriptions"),
            (Kind::Bill, "Regular bills"),
            (Kind::Once, "Charged once so far"),
        ] {
            let group = items
                .iter()
                .enumerate()
                .filter(|(_, r)| r.kind == kind)
                .collect::<Vec<_>>();
            if group.is_empty() {
                continue;
            }
            let yearly = group.iter().map(|(_, r)| r.yearly()).sum::<i128>();
            let summary = match kind {
                Kind::Once => "Counted as a subscription if it renews".into(),
                _ => format!("{} a year", money(yearly)),
            };
            out = out.child(
                row()
                    .mt_8()
                    .px_1()
                    .mb_3()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(t.caption(summary).text_size(px(13.)).mt(px(1.))),
                    )
                    .when(kind != Kind::Once, |r| {
                        r.child(
                            row()
                                .items_end()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(20.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(money((yearly + 6) / 12)),
                                )
                                .child(t.caption("/ month").text_size(px(13.)).pb(px(3.))),
                        )
                    }),
            );
            let mut card = div()
                .rounded(px(16.))
                .bg(rgb(t.rail))
                .border_1()
                .border_color(rgb(t.ink).alpha(0.065))
                .p(px(6.));
            for (i, item) in group {
                card = card.child(self.subscription(i, item, today, t, cx));
            }
            out = out.child(card);
        }
        out
    }

    fn subscription(
        &self,
        index: usize,
        item: &Recurring,
        today: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let scope = Selection {
            categories: vec![item.category.clone()],
            merchants: vec![item.name.clone()],
            ..Default::default()
        };
        let account = item.account.rsplit(" · ").next().unwrap_or_default();
        let source = format!(
            "{}  ·  {} {account}",
            cadence(item.every_months),
            BANKS[item.bank].name
        );
        let once = item.kind == Kind::Once;
        let column = |top: Div, below: String| {
            div()
                .flex_shrink_0()
                .text_right()
                .child(top)
                .child(t.caption(below).text_size(px(12.5)).mt(px(1.)))
        };
        let when = if once {
            column(
                div().child(item.last.format("%-d %b").to_string()),
                "Charged".into(),
            )
        } else {
            column(
                div().child(item.next.format("%-d %b").to_string()),
                due(item.next, today),
            )
        };
        let change = item.previous.map(|before| {
            let up = item.cents > before;
            let color = match (up, t.light()) {
                (true, true) => 0xa8501f,
                (true, false) => 0xe8a071,
                (false, true) => 0x067656,
                (false, false) => 0x6fcfa6,
            };
            div()
                .px(px(7.))
                .py(px(1.))
                .rounded_full()
                .flex_shrink_0()
                .bg(rgb(color).alpha(0.13))
                .text_color(rgb(color))
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .child(format!(
                    "{} from {}",
                    if up { "Up" } else { "Down" },
                    euro(before)
                ))
        });
        row()
            .id(("subscription", index))
            .h(px(60.))
            .px(px(10.))
            .gap_3()
            .rounded(px(11.))
            .cursor_pointer()
            .hover(|r| r.bg(rgb(t.ink).alpha(0.05)))
            .active(|r| r.opacity(0.8))
            .child(
                self.icons
                    .marks
                    .tile_size(&item.name, &item.category, t, 38.),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        row()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(plan(item)),
                            )
                            .children(change),
                    )
                    .child(
                        t.caption(if once {
                            format!("{} {account}", BANKS[item.bank].name)
                        } else {
                            source
                        })
                        .truncate()
                        .text_size(px(12.5))
                        .mt(px(1.)),
                    ),
            )
            .child(when.w(px(84.)))
            .child(
                column(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(euro(item.cents)),
                    match item.every_months {
                        _ if once => String::new(),
                        1 => "per month".into(),
                        n => format!("per {n} months"),
                    },
                )
                .w(px(104.)),
            )
            .on_click(
                cx.listener(move |this, _, _, cx| this.show_spending(None, scope.clone(), cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{cadence, due};

    #[test]
    fn dates_and_cadence_read_naturally() {
        let day = |s: &str| s.parse().unwrap();
        let today = day("2026-03-21");
        for (next, text) in [
            ("2026-03-21", "Today"),
            ("2026-03-22", "Tomorrow"),
            ("2026-04-01", "In 11 days"),
            ("2026-03-19", "Expected"),
        ] {
            assert_eq!(due(day(next), today), text);
        }
        assert_eq!(cadence(1), "Monthly");
        assert_eq!(cadence(2), "Every 2 months");
    }
}
