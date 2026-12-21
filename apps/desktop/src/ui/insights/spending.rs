mod sankey;

use super::{Dashboard, Entry, Page, Theme, money, row};
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::insights::{Summary, ranked, recurring};

#[derive(Default)]
pub(super) struct State {
    pub(super) selection: Option<Selection>,
    pub(super) hover: Option<sankey::Target>,
    daily: bool,
    merchants: bool,
}

// A chart click is an exact intersection, not a free-text search. Keep the
// company name and its category separate (e.g. fuel vs food at a gas station).
#[derive(Default, Clone)]
pub(super) struct Selection {
    categories: Vec<String>,
    merchants: Vec<String>,
}

impl Selection {
    pub(super) fn matches(&self, e: &Entry<'_>) -> bool {
        e.row.settled
            && e.outflow()
            && (self.categories.is_empty() || self.categories.iter().any(|c| c == e.category))
            && (self.merchants.is_empty() || {
                let name = e.display_name();
                self.merchants.iter().any(|m| m == name)
            })
    }

    pub(super) fn label(&self) -> String {
        let mut parts = vec!["Spending".to_string()];
        for (names, label) in [
            (&self.categories, "categories"),
            (&self.merchants, "merchants"),
        ] {
            match names.as_slice() {
                [] => (),
                [name] => parts.push(name.clone()),
                _ => parts.push(format!("{} {label}", names.len())),
            }
        }
        parts.join("  /  ")
    }
}

pub(super) struct Period {
    pub(super) month: NaiveDate,
    pub(super) start: NaiveDate,
    pub(super) today: NaiveDate,
}

impl Period {
    fn end(&self) -> NaiveDate {
        (self.month + Months::new(1) - Days::new(1)).min(self.today)
    }
    fn previous_end(&self) -> NaiveDate {
        if self.end() == self.today {
            self.today - Months::new(1)
        } else {
            self.month - Days::new(1)
        }
    }

    fn comparison(&self, spent: i128, prior: i128) -> String {
        let previous = self.month - Months::new(1);
        let end = self.end();
        if previous < self.start || prior == 0 {
            return format!(
                "{} – {}",
                self.month.max(self.start).format("%-d %b"),
                end.format("%-d %b")
            );
        }
        let period = if self.previous_end().succ_opt() == Some(self.month) {
            previous.format("%B").to_string()
        } else if self.previous_end() == previous {
            previous.format("%b 1").to_string()
        } else {
            format!("{} 1–{}", previous.format("%b"), self.previous_end().day())
        };
        let delta = (100. * (spent - prior) as f64 / prior as f64).round();
        if delta == 0. {
            format!("0% vs {period}")
        } else {
            format!("{delta:+.0}% vs {period}")
        }
    }
}

impl Dashboard {
    fn show_spending(&mut self, month: NaiveDate, scope: Selection, cx: &mut Context<Self>) {
        self.filters.reset_scope();
        self.filters.query.clear();
        self.filters.category = None;
        self.filters.month = Some(month);
        self.filters.spending.selection = Some(scope);
        self.go(Page::Transactions);
        cx.notify();
    }

    pub(super) fn report(
        &self,
        mut page: Div,
        t: Theme,
        rows: &[Entry<'_>],
        period: Period,
        cx: &mut Context<Self>,
    ) -> Div {
        let month = period.month;
        let end = period.end();
        let previous = (month - Months::new(1))..=period.previous_end();
        let mut current = Summary::default();
        let mut prior = 0;
        let mut booked = false;
        for e in rows.iter().filter(|e| e.row.settled) {
            if (month..=end).contains(&e.date) {
                current.add(e);
                booked = true;
            } else if previous.contains(&e.date) && e.outflow() {
                prior -= i128::from(e.row.cents);
            }
        }
        let empty =
            |message: &'static str| row().h(px(220.)).justify_center().child(t.caption(message));
        if !booked {
            return page.child(empty("No booked transactions this month"));
        }
        let state = &self.filters.spending;
        let switch = row().rounded(px(9.)).p(px(3.)).bg(rgb(t.active)).children(
            ["Flow", "Daily"].into_iter().enumerate().map(|(i, name)| {
                let active = state.daily == (i == 1);
                row()
                    .id(("chart", i))
                    .justify_center()
                    .w(px(66.))
                    .h(px(28.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .rounded(px(7.))
                    .cursor_pointer()
                    .aria_label(name)
                    .when(active, |r| r.bg(rgb(t.paper)))
                    .when(!active, |r| {
                        r.text_color(rgb(t.muted))
                            .hover(|h| h.text_color(rgb(t.ink)))
                    })
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.dismiss();
                        this.filters.spending.daily = i == 1;
                        cx.notify();
                    }))
            }),
        );
        page = page.child(
            row()
                .mt_5()
                .justify_between()
                .child(
                    row()
                        .flex_wrap()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(36.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(money(current.spent)),
                        )
                        .child(
                            t.caption(period.comparison(current.spent, prior))
                                .text_size(px(13.)),
                        ),
                )
                .when(current.spent > 0, |row| row.child(switch)),
        );
        if current.spent == 0 {
            page = page.child(empty("No spending this month"));
        } else if state.daily {
            page = page.child(daily_chart(
                t,
                &current,
                period.month.max(period.start),
                end,
            ));
        } else {
            page = page.child(self.spending_flow(t, &current, month, cx));
        }
        page = page.child(
            row()
                .mt_6()
                .pt_5()
                .border_t_1()
                .border_color(rgb(t.rule))
                .gap_3()
                .children(
                    [
                        ("Income", money(current.incoming)),
                        ("Refunds", money(current.refunds)),
                        ("Net cash flow", money(current.net())),
                        (
                            "Savings rate",
                            current
                                .savings_rate()
                                .map(|r| format!("{r:.0}%"))
                                .unwrap_or("—".into()),
                        ),
                    ]
                    .into_iter()
                    .map(|(label, value)| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(t.caption(label).text_size(px(13.)))
                            .child(
                                div()
                                    .mt_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(17.))
                                    .truncate()
                                    .child(value),
                            )
                    }),
                ),
        );
        if current.spent == 0 {
            return page;
        }
        let merchants = state.merchants;
        page =
            page.child(
                row()
                    .mt_9()
                    .gap_5()
                    .border_b_1()
                    .border_color(rgb(t.rule))
                    .children(["Categories", "Merchants"].into_iter().enumerate().map(
                        |(i, label)| {
                            let active = merchants == (i == 1);
                            div()
                                .id(("breakdown", i))
                                .pb_3()
                                .cursor_pointer()
                                .font_weight(FontWeight::SEMIBOLD)
                                .border_b_2()
                                .border_color(rgb(if active { t.ink } else { t.paper }))
                                .when(!active, |r| {
                                    r.text_color(rgb(t.muted))
                                        .hover(|h| h.text_color(rgb(t.ink)))
                                })
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.filters.spending.merchants = i == 1;
                                    cx.notify();
                                }))
                        },
                    )),
            );
        let map = if merchants {
            &current.merchants
        } else {
            &current.categories
        };
        for (index, (name, value)) in ranked(map).into_iter().enumerate() {
            let share = value as f32 / current.spent as f32;
            let name = name.to_string();
            let color = if merchants {
                t.muted
            } else {
                sankey::color(&name, t)
            };
            let scope = if merchants {
                Selection {
                    merchants: vec![name.clone()],
                    ..Default::default()
                }
            } else {
                Selection {
                    categories: vec![name.clone()],
                    ..Default::default()
                }
            };
            page = page.child(
                row()
                    .id(("breakdown-row", index))
                    .gap_3()
                    .h(px(if merchants { 50. } else { 44. }))
                    .cursor_pointer()
                    .hover(|r| r.bg(rgb(t.rail)))
                    .when(merchants, |r| {
                        r.child(self.icons.marks.tile_size(&name, "Other", t, 30.))
                    })
                    .when(!merchants, |r| {
                        r.child(div().size(px(9.)).rounded_full().bg(rgb(color)))
                    })
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        div()
                            .w(relative(0.30))
                            .rounded_full()
                            .bg(rgb(t.rule))
                            .child(
                                div()
                                    .rounded_full()
                                    .h(px(5.))
                                    .w(relative(share))
                                    .bg(rgb(color)),
                            ),
                    )
                    .child(t.caption(percent(share)).w(px(48.)).text_right())
                    .child(div().min_w(px(100.)).text_right().child(money(value)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_spending(month, scope.clone(), cx)
                    })),
            );
        }
        let repeats = recurring(rows, end);
        if !repeats.is_empty() {
            page =
                page.child(crate::ui::components::section("Likely recurring payments", t).mt_8());
            for (name, value) in repeats {
                page = page.child(
                    row()
                        .justify_between()
                        .gap_4()
                        .h(px(42.))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(money(value)),
                );
            }
        }
        page.child(
            t.caption("Booked EUR spending excludes transfers. Refunds are shown separately.")
                .text_size(px(12.))
                .mt_6(),
        )
    }
}

fn percent(share: f32) -> String {
    if share > 0. && share < 0.01 {
        "<1%".into()
    } else {
        format!("{:.0}%", share * 100.)
    }
}

struct ChartHint(String, Theme);
impl Render for ChartHint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(310.))
            .rounded_md()
            .border_1()
            .border_color(rgb(self.1.rule))
            .shadow_md()
            .px_3()
            .py_2()
            .bg(rgb(self.1.rail))
            .text_color(rgb(self.1.ink))
            .text_size(px(13.))
            .child(self.0.clone())
    }
}

fn daily_chart(t: Theme, summary: &Summary, first: NaiveDate, end: NaiveDate) -> Div {
    let peak = summary.daily.values().copied().max().unwrap_or(1).max(1);
    let mut bars = div().flex().mt_6().h(px(208.));
    for day in first.day()..=end.day() {
        let amount = summary.daily.get(&day).copied().unwrap_or_default();
        let label = format!("{} {day}  ·  {}", first.format("%b"), money(amount));
        bars = bars.child(
            div()
                .id(("day", day as usize))
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_end()
                .px(px(2.))
                .rounded(px(4.))
                .hover(|r| r.bg(rgb(t.rail)))
                .aria_label(label.clone())
                .tooltip(move |_, cx| cx.new(|_| ChartHint(label.clone(), t)).into())
                .child(
                    div()
                        .w_full()
                        .h(px((200. * amount as f32 / peak as f32).max(3.)))
                        .rounded(px(4.))
                        .bg(rgb(if amount == 0 { t.rule } else { t.ink })),
                ),
        );
    }
    let days = end.day() - first.day() + 1;
    div()
        .w_full()
        .max_w(px(days as f32 * 60.))
        .child(bars)
        .child(
            row()
                .mt_2()
                .justify_between()
                .child(t.caption(first.format("%-d %b").to_string()))
                .when(first != end, |r| {
                    r.child(t.caption(end.format("%-d %b").to_string()))
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::{Entry, Period, Selection};
    use momoni_core::Activity;

    #[test]
    fn compares_matching_days_and_skips_partial_history() {
        let mut period = Period {
            month: "2026-03-01".parse().unwrap(),
            today: "2026-03-21".parse().unwrap(),
            start: "2025-12-23".parse().unwrap(),
        };
        assert_eq!(period.comparison(120, 100), "+20% vs Feb 1–21");
        period.today = "2026-03-31".parse().unwrap();
        assert_eq!(period.comparison(90, 100), "-10% vs February");
        period.month = "2026-02-01".parse().unwrap();
        assert_eq!(period.comparison(100, 100), "0% vs January");
        period.month = "2026-01-01".parse().unwrap();
        assert_eq!(period.comparison(70, 100), "1 Jan – 31 Jan");
        period.month = "2025-12-01".parse().unwrap();
        assert_eq!(period.comparison(70, 0), "23 Dec – 31 Dec");
    }

    #[test]
    fn selection_intersects_exact_merchant_and_category_for_booked_spending() {
        let filter = Selection {
            categories: vec!["Fuel".into(), "Transport".into()],
            merchants: vec!["Petrol".into(), "Shell".into()],
        };
        let matches = |title: &str, category: &str, settled, cents| {
            let row = Activity {
                title: title.into(),
                cents,
                settled,
                ..Default::default()
            };
            filter.matches(&Entry {
                bank: 0,
                slot: 0,
                label: "",
                date: "2026-02-01".parse().unwrap(),
                category,
                row: &row,
            })
        };
        assert!(matches("PETROL BS", "Fuel", true, -800));
        assert!(matches("Shell", "Transport", true, -20));
        assert!(!matches("Seashell", "Fuel", true, -20));
        assert!(!matches("Shell", "Dining", true, -20));
        assert!(!matches("Shell", "Fuel", false, -20));
        assert!(!matches("Shell", "Fuel", true, 20));
    }
}
