mod daily;
mod sankey;

use super::{Dashboard, Entry, Page, Theme, money, row};
use crate::ui::Motion;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::insights::{Summary, ranked, recurring};

#[derive(Default)]
pub(super) struct State {
    pub(super) selection: Option<Selection>,
    hover: sankey::Highlight,
    view: Motion,
    breakdown: Motion,
    refresh: Motion,
    report: Option<Report>,
}

impl State {
    pub(super) fn animating(&self) -> bool {
        self.view.running()
            || self.breakdown.running()
            || self.refresh.running()
            || self.hover.running()
    }

    pub(super) fn clear_report(&mut self) {
        self.report = None;
    }

    pub(super) fn clear_hover(&mut self) {
        self.hover = Default::default();
    }

    pub(super) fn change_filter(&mut self, animate: bool) {
        if animate {
            self.refresh.set(true, 0.);
        }
        self.refresh.set(false, if animate { 0.19 } else { 0. });
    }
}

// A chart click is an exact intersection, not a free-text search. Keep the
// company name and its category separate (e.g. fuel vs food at a gas station).
#[derive(Default, Clone)]
pub(super) struct Selection {
    day: Option<NaiveDate>,
    categories: Vec<String>,
    merchants: Vec<String>,
}

impl Selection {
    pub(super) fn matches(&self, e: &Entry<'_>) -> bool {
        e.row.settled
            && e.outflow()
            && self.day.is_none_or(|date| date == e.date)
            && (self.categories.is_empty() || self.categories.iter().any(|c| c == e.category))
            && (self.merchants.is_empty() || {
                let name = e.display_name();
                self.merchants.iter().any(|m| m == name)
            })
    }

    pub(super) fn label(&self) -> String {
        let mut parts = vec!["Spending".to_string()];
        if let Some(day) = self.day {
            parts.push(day.format("%-d %B").to_string());
        }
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

#[derive(Clone, Copy, PartialEq, Eq)]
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

    fn comparison(&self, spent: i128, prior: i128) -> (Option<i64>, String) {
        let previous = self.month - Months::new(1);
        let end = self.end();
        if previous < self.start || prior == 0 {
            return (
                None,
                format!(
                    "{} – {}",
                    self.month.max(self.start).format("%-d %b"),
                    end.format("%-d %b")
                ),
            );
        }
        let period = if self.previous_end().succ_opt() == Some(self.month) {
            previous.format("%B").to_string()
        } else if self.previous_end() == previous {
            previous.format("%b 1").to_string()
        } else {
            format!("{} 1–{}", previous.format("%b"), self.previous_end().day())
        };
        let delta = (100. * (spent - prior) as f64 / prior as f64).round() as i64;
        (Some(delta), format!("vs {period}"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ReportKey {
    period: Period,
    account: Option<(usize, usize)>,
    revision: u64,
}

struct Report {
    key: ReportKey,
    current: Summary,
    prior: i128,
    booked: bool,
    repeats: Vec<(String, i128)>,
}

impl Report {
    fn new(key: ReportKey, rows: &[Entry<'_>]) -> Self {
        let period = key.period;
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
        Self {
            key,
            current,
            prior,
            booked,
            repeats: recurring(rows, end),
        }
    }
}

fn total(t: Theme, amount: i128, comparison: (Option<i64>, String)) -> Div {
    let (change, period) = comparison;
    let amount = money(amount);
    let cents = amount.find('.').map(|i| {
        (
            i..amount.len(),
            HighlightStyle {
                color: Some(rgb(t.muted).into()),
                ..Default::default()
            },
        )
    });
    row()
        .min_w_0()
        .flex_1()
        .flex_wrap()
        .gap_x_3()
        .gap_y_1()
        .child(
            div()
                .text_size(px(37.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(StyledText::new(amount).with_highlights(cents)),
        )
        .child(
            row()
                .gap_2()
                .when_some(change, |r, delta| {
                    let light = t.paper == 0xffffff;
                    let tint = match delta.cmp(&0) {
                        std::cmp::Ordering::Less => {
                            if light {
                                0x067656
                            } else {
                                0x61e0b0
                            }
                        }
                        std::cmp::Ordering::Greater => {
                            if light {
                                0xb6472f
                            } else {
                                0xff9a86
                            }
                        }
                        std::cmp::Ordering::Equal => t.muted,
                    };
                    let text = if delta == 0 {
                        "0%".to_string()
                    } else {
                        format!("{delta:+}%").replace('-', "−")
                    };
                    r.child(
                        div()
                            .px_2()
                            .py(px(3.))
                            .rounded_full()
                            .bg(rgb(tint).alpha(0.11))
                            .text_color(rgb(tint))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text),
                    )
                })
                .child(t.caption(period).text_size(px(13.))),
        )
}

impl Dashboard {
    fn chart_switch(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let view = &self.filters.spending.view;
        let width = 79.;
        row()
            .relative()
            .flex_shrink_0()
            .rounded_full()
            .p(px(3.))
            .bg(rgb(t.ink).alpha(0.065))
            .child(
                div()
                    .absolute()
                    .left(px(3. + view.value() * width))
                    .top(px(3.))
                    .w(px(width))
                    .h(px(30.))
                    .rounded_full()
                    .bg(rgb(if t.paper == 0xffffff {
                        t.paper
                    } else {
                        0x424246
                    }))
                    .shadow_sm(),
            )
            .children(["Flow", "Daily"].into_iter().enumerate().map(|(i, name)| {
                let daily = i == 1;
                let active = daily == (view.to == 1.);
                row()
                    .id(("chart", i))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .aria_label(name)
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(|r| r.border_1().border_color(rgb(t.muted)))
                    .justify_center()
                    .w(px(width))
                    .h(px(30.))
                    .gap(px(5.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .rounded_full()
                    .cursor_pointer()
                    .when(!active, |r| {
                        r.text_color(rgb(t.muted))
                            .hover(|h| h.text_color(rgb(t.ink)))
                    })
                    .active(|r| r.opacity(0.74))
                    .child(self.icons.marks.symbol(name, 16.))
                    .child(name)
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        if !active {
                            this.filters.dismiss();
                            let animate = !this.reduced && !matches!(ev, ClickEvent::Keyboard(_));
                            this.filters
                                .spending
                                .view
                                .set(daily, if animate { 0.21 } else { 0. });
                            cx.notify();
                        }
                    }))
            }))
    }

    fn spending_chart(
        &self,
        t: Theme,
        current: &Summary,
        period: &Period,
        cx: &mut Context<Self>,
    ) -> Div {
        let state = &self.filters.spending;
        let position = state.view.value();
        let switching = (state.view.to - position).abs();
        let refresh = state.refresh.value();
        let fade = switching.max(refresh);
        // Keep only the selected view interactive. Both layouts contribute to
        // the height during the short resize, without overlaying two charts.
        let mut frame = div()
            .mt(px(12.))
            .relative()
            .overflow_hidden()
            .opacity(1. - fade * 0.6);
        let mut height = daily::HEIGHT;
        if position < 1. || state.view.to == 0. {
            let (flow_height, flow) = self.spending_flow(t, current, period.month, cx);
            height += (flow_height - daily::HEIGHT) * (1. - position);
            if state.view.to == 0. {
                frame = frame.child(flow.absolute().left_0().top(px(fade * 6.)));
            }
        }
        if state.view.to == 1. {
            let bars = daily::chart(
                t,
                current,
                period.month.max(period.start),
                period.end(),
                1. - fade,
                cx,
            );
            frame = frame.child(bars.absolute().left_0().top_0());
        }
        frame.h(px(height))
    }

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
        &mut self,
        mut page: Div,
        t: Theme,
        period: Period,
        cx: &mut Context<Self>,
    ) -> Div {
        let month = period.month;
        let key = ReportKey {
            period,
            account: self.filters.account,
            revision: self.finance.activity_revision(),
        };
        // A hover or animation frame should never have to reclassify 90 days
        // of transactions. Keep only the selected report while this page is open.
        if self
            .filters
            .spending
            .report
            .as_ref()
            .is_none_or(|r| r.key != key)
        {
            let rows = self.recent_entries(period.start, period.today);
            self.filters.spending.report = Some(Report::new(key, &rows));
            self.filters.spending.clear_hover();
        }
        let state = &self.filters.spending;
        let data = state.report.as_ref().expect("prepared spending report");
        let current = &data.current;
        let empty =
            |message: &'static str| row().h(px(220.)).justify_center().child(t.caption(message));
        let mut panel = div()
            .mt_4()
            .rounded(px(20.))
            .bg(rgb(t.rail))
            .border_1()
            .border_color(rgb(t.ink).alpha(0.065))
            .px(px(24.))
            .py(px(18.));
        if !data.booked {
            return page.child(panel.child(empty("No booked transactions this month")));
        }
        panel = panel.child(
            row()
                .gap_2()
                .child(total(
                    t,
                    current.spent,
                    period.comparison(current.spent, data.prior),
                ))
                .when(current.spent > 0, |row| row.child(self.chart_switch(t, cx))),
        );
        if current.spent == 0 {
            panel = panel.child(empty("No spending this month"));
        } else {
            panel = panel.child(self.spending_chart(t, current, &period, cx));
        }
        page = page.child(panel);
        page = page.child(
            row().mt_6().px_1().gap_3().children(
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
        let merchants = state.breakdown.to == 1.;
        page =
            page.child(
                row()
                    .mt_8()
                    .relative()
                    .gap_5()
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left(px(state.breakdown.value() * 100.))
                            .h(px(2.))
                            .w(px(80.))
                            .rounded_full()
                            .bg(rgb(t.ink)),
                    )
                    .border_b_1()
                    .border_color(rgb(t.rule))
                    .children(["Categories", "Merchants"].into_iter().enumerate().map(
                        |(i, label)| {
                            let active = merchants == (i == 1);
                            div()
                                .id(("breakdown", i))
                                .pb_3()
                                .w(px(80.))
                                .text_center()
                                .focusable()
                                .tab_stop(true)
                                .role(Role::Tab)
                                .aria_selected(active)
                                .aria_label(label)
                                .focus_visible(|r| r.text_color(rgb(t.ink)).underline())
                                .cursor_pointer()
                                .font_weight(FontWeight::SEMIBOLD)
                                .when(!active, |r| {
                                    r.text_color(rgb(t.muted))
                                        .hover(|h| h.text_color(rgb(t.ink)))
                                })
                                .child(label)
                                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                                    if !active {
                                        let animate =
                                            !this.reduced && !matches!(ev, ClickEvent::Keyboard(_));
                                        this.filters
                                            .spending
                                            .breakdown
                                            .set(i == 1, if animate { 0.17 } else { 0. });
                                        cx.notify();
                                    }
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
        if !data.repeats.is_empty() {
            page =
                page.child(crate::ui::components::section("Likely recurring payments", t).mt_8());
            for (name, value) in &data.repeats {
                page = page.child(
                    row()
                        .justify_between()
                        .gap_4()
                        .h(px(42.))
                        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        .child(money(*value)),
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
        assert_eq!(
            period.comparison(120, 100),
            (Some(20), "vs Feb 1–21".into())
        );
        period.today = "2026-03-31".parse().unwrap();
        assert_eq!(
            period.comparison(90, 100),
            (Some(-10), "vs February".into())
        );
        period.month = "2026-02-01".parse().unwrap();
        assert_eq!(period.comparison(100, 100), (Some(0), "vs January".into()));
        period.month = "2026-01-01".parse().unwrap();
        assert_eq!(period.comparison(70, 100), (None, "1 Jan – 31 Jan".into()));
        period.month = "2025-12-01".parse().unwrap();
        assert_eq!(period.comparison(70, 0), (None, "23 Dec – 31 Dec".into()));
    }

    #[test]
    fn daily_selection_only_matches_booked_spending_on_that_date() {
        let day = "2026-03-05".parse().unwrap();
        let filter = Selection {
            day: Some(day),
            ..Default::default()
        };
        let matches = |date, category: &str, settled, cents| {
            let row = Activity {
                cents,
                settled,
                ..Default::default()
            };
            filter.matches(&Entry {
                bank: 0,
                slot: 0,
                label: "",
                date,
                category,
                row: &row,
            })
        };
        assert!(matches(day, "Dining", true, -500));
        assert!(!matches(day.pred_opt().unwrap(), "Dining", true, -500));
        assert!(!matches(day, "Transfer", true, -500));
        assert!(!matches(day, "Dining", false, -500));
        assert!(!matches(day, "Refund", true, 500));
        assert_eq!(filter.label(), "Spending  /  5 March");
    }

    #[test]
    fn selection_intersects_exact_merchant_and_category_for_booked_spending() {
        let filter = Selection {
            categories: vec!["Fuel".into(), "Transport".into()],
            merchants: vec!["Petrol".into(), "Shell".into()],
            ..Default::default()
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
