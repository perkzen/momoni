mod daily;
mod sankey;
mod scope;
mod subscriptions;

use super::{Dashboard, Entry, Page, Theme, money, row};
use crate::ui::Motion;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::insights::{Recurring, Summary, pretty, ranked, recurring};
use std::{cell::Cell, collections::HashMap};

#[derive(Default)]
pub(super) struct State {
    pub(super) selection: Option<Selection>,
    hover: sankey::Highlight,
    view: Motion,
    breakdown: Motion,
    refresh: Motion,
    report: Option<Report>,
    // Steps into the chart. The last one is on screen.
    path: Vec<scope::Level>,
    // Falls from one to zero while the chart zooms.
    zoom: Motion,
    camera: Option<scope::Camera>,
    height: Cell<f32>,
    previous_height: f32,
    scroll: ScrollHandle,
}

impl super::Filters {
    pub(in crate::ui) fn spending_scroll(&self) -> &ScrollHandle {
        &self.spending.scroll
    }
    /// Choosing Spending again returns to the whole month.
    pub(in crate::ui) fn spending_root(&mut self) {
        self.spending.path.clear();
        self.spending.scroll.set_offset(Point::default());
    }
}

impl State {
    pub(super) fn animating(&self) -> bool {
        self.view.running()
            || self.breakdown.running()
            || self.refresh.running()
            || self.zoom.running()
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
#[derive(Default, Clone, Debug, PartialEq, Eq)]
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

    fn parts(&self) -> Vec<String> {
        let mut parts = vec![];
        if let Some(day) = self.day {
            parts.push(day.format("%-d %B").to_string());
        }
        for (names, label) in [
            (&self.categories, "categories"),
            (&self.merchants, "merchants"),
        ] {
            match names.as_slice() {
                [] => (),
                [name] => parts.push(pretty(name).into_owned()),
                _ => parts.push(format!("{} {label}", names.len())),
            }
        }
        parts
    }

    pub(super) fn label(&self) -> String {
        let mut parts = vec!["Spending".to_string()];
        parts.extend(self.parts());
        parts.join("  /  ")
    }

    /// What this selection adds to the one it was opened from.
    fn step(&self, parent: &Self) -> String {
        let added = Self {
            day: self.day.filter(|_| parent.day != self.day),
            categories: if parent.categories == self.categories {
                vec![]
            } else {
                self.categories.clone()
            },
            merchants: if parent.merchants == self.merchants {
                vec![]
            } else {
                self.merchants.clone()
            },
        };
        added.parts().join(" · ")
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

#[derive(Clone, PartialEq, Eq)]
struct ReportKey {
    scope: Selection,
    period: Period,
    account: Option<(usize, usize)>,
    revision: u64,
}

struct Purchase {
    bank: usize,
    slot: usize,
    id: String,
    date: NaiveDate,
    title: String,
    name: String,
    label: String,
    category: String,
    account: String,
    cents: i128,
}

struct Report {
    key: ReportKey,
    /// The whole month.
    current: Summary,
    /// The selected part of it.
    view: Summary,
    prior: i128,
    booked: bool,
    repeats: Vec<Recurring>,
    /// Newest first, only for a selected part.
    purchases: Vec<Purchase>,
    /// Where each merchant's money mostly went, for its icon.
    kinds: HashMap<String, String>,
}

impl Report {
    fn new(key: ReportKey, rows: &[Entry<'_>]) -> Self {
        let period = key.period;
        let month = period.month;
        let end = period.end();
        let previous = (month - Months::new(1))..=period.previous_end();
        let scoped = key.scope != Selection::default();
        let mut current = Summary::default();
        let mut view = Summary::default();
        let mut prior = 0;
        let mut booked = false;
        let mut purchases = vec![];
        let mut kinds = HashMap::new();
        for e in rows.iter().filter(|e| e.row.settled) {
            let selected = key.scope.matches(e);
            if (month..=end).contains(&e.date) {
                current.add(e);
                booked = true;
                if e.outflow() {
                    kinds
                        .entry(e.display_name().to_owned())
                        .or_insert_with(|| e.category.to_owned());
                }
                if selected {
                    view.add(e);
                }
                if selected && scoped {
                    purchases.push(Purchase {
                        bank: e.bank,
                        slot: e.slot,
                        id: e.row.id.clone(),
                        date: e.date,
                        title: e.row.title.clone(),
                        name: e.display_name().to_owned(),
                        label: e.label().into_owned(),
                        category: e.category.to_owned(),
                        account: e.label.rsplit(" · ").next().unwrap_or("").to_owned(),
                        cents: -i128::from(e.row.cents),
                    });
                }
            } else if previous.contains(&e.date) && selected {
                prior -= i128::from(e.row.cents);
            }
        }
        Self {
            repeats: if scoped {
                vec![]
            } else {
                recurring(rows, period.today)
            },
            key,
            current,
            view,
            prior,
            booked,
            purchases,
            kinds,
        }
    }

    fn comparison(&self) -> (Option<i64>, String) {
        let (delta, mut text) = if self.key.scope.day.is_some() {
            Default::default()
        } else {
            self.key.period.comparison(self.view.spent, self.prior)
        };
        if self.key.scope != Selection::default() {
            let share = percent(self.view.spent as f32 / self.current.spent as f32);
            if !text.is_empty() {
                text += "  ·  ";
            }
            text += &format!("{share} of the month");
        }
        (delta, text)
    }

    /// One merchant has no flow to show, and one day has no days to compare.
    fn chart(&self) -> Option<bool> {
        let flow = self.key.scope == Selection::default() || self.view.merchants.len() > 1;
        match (flow, self.key.scope.day.is_none()) {
            (true, true) => None,
            (true, false) => Some(false),
            (false, _) => Some(true),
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
                    let light = t.light();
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
                    .bg(rgb(if t.light() { t.paper } else { 0x424246 }))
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

    fn spending_chart(&self, t: Theme, data: &Report, cx: &mut Context<Self>) -> Div {
        let state = &self.filters.spending;
        let forced = data.chart();
        let daily = forced.unwrap_or(state.view.to == 1.);
        let position = forced.map_or(state.view.value(), |daily| f32::from(u8::from(daily)));
        let switching = (f32::from(u8::from(daily)) - position).abs();
        let zoom = state.zoom.value();
        let mut fade = switching.max(state.refresh.value());
        // Only a flow can be zoomed. Other steps use the short fade.
        if daily || state.camera.is_none() {
            fade = fade.max(zoom);
        }
        // Keep only the selected view interactive. Both layouts contribute to
        // the height during the short resize, without overlaying two charts.
        let mut frame = div()
            .mt(px(12.))
            .relative()
            .overflow_hidden()
            .opacity(1. - fade * 0.6);
        let mut height = daily::HEIGHT;
        if position < 1. || !daily {
            let (flow_height, flow) = self.spending_flow(t, data, cx);
            height += (flow_height - daily::HEIGHT) * (1. - position);
            if !daily {
                frame = frame.child(flow.absolute().left_0().top(px(fade * 6.)));
            }
        }
        if daily {
            let bars = daily::chart(t, data, 1. - fade, cx);
            frame = frame.child(bars.absolute().left_0().top_0());
        }
        height += (state.previous_height - height) * zoom;
        state.height.set(height);
        frame.h(px(height))
    }

    fn show_spending(
        &mut self,
        month: Option<NaiveDate>,
        scope: Selection,
        cx: &mut Context<Self>,
    ) {
        self.filters.reset_scope();
        self.filters.query.clear();
        self.filters.category = None;
        self.filters.month = month;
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
        let mut key = ReportKey {
            scope: self.filters.spending.scope(),
            period,
            account: self.filters.account,
            revision: self.finance.activity_revision(),
        };
        // A hover or animation frame should never have to reclassify 90 days
        // of transactions. Keep only the selected report while this page is open.
        while self
            .filters
            .spending
            .report
            .as_ref()
            .is_none_or(|r| r.key != key)
        {
            let rows = self.recent_entries(period.start, period.today);
            let report = Report::new(key.clone(), &rows);
            let state = &mut self.filters.spending;
            state.clear_hover();
            if report.view.spent == 0 && !state.path.is_empty() {
                state.step_out_quietly();
                key.scope = state.scope();
            }
            state.report = Some(report);
        }
        let state = &self.filters.spending;
        let data = state.report.as_ref().expect("prepared spending report");
        let current = &data.current;
        let scoped = !state.path.is_empty();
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
        if scoped {
            panel = panel.child(self.breadcrumb(t, cx));
        }
        panel = panel.child(
            row()
                .gap_2()
                .child(total(t, data.view.spent, data.comparison()))
                .when(current.spent > 0 && data.chart().is_none(), |row| {
                    row.child(self.chart_switch(t, cx))
                }),
        );
        if current.spent == 0 {
            panel = panel.child(empty("No spending this month"));
        } else if data.chart() != Some(true) || data.key.scope.day.is_none() {
            panel = panel.child(self.spending_chart(t, data, cx));
        }
        page = page.child(panel);
        if scoped {
            return page.child(self.purchases(data, t, cx));
        }
        page = page.child(
            row().mt_6().px_1().gap_3().children(
                [
                    ("Income", Some(money(current.incoming))),
                    (
                        "From people",
                        (current.from_people > 0).then(|| money(current.from_people)),
                    ),
                    ("Refunds", Some(money(current.refunds))),
                    ("Net cash flow", Some(money(current.net()))),
                    (
                        "Savings rate",
                        Some(
                            current
                                .savings_rate()
                                .map(|r| format!("{r:.0}%"))
                                .unwrap_or("—".into()),
                        ),
                    ),
                ]
                .into_iter()
                .filter_map(|(label, value)| Some((label, value?)))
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
            let kind = if merchants {
                data.kinds.get(name).map_or("Other", String::as_str)
            } else {
                name
            };
            let color = t.category(kind);
            let names = vec![name.to_string()];
            let scope = if merchants {
                Selection {
                    merchants: names,
                    ..Default::default()
                }
            } else {
                Selection {
                    categories: names,
                    ..Default::default()
                }
            };
            page =
                page.child(
                    row()
                        .id(("breakdown-row", index))
                        .gap_3()
                        .h(px(52.))
                        .px_2()
                        .rounded(px(10.))
                        .cursor_pointer()
                        .hover(|r| r.bg(rgb(t.rail)))
                        .active(|r| r.opacity(0.8))
                        .child(if merchants {
                            self.icons.marks.tile_size(name, kind, t, 32.)
                        } else {
                            self.icons.marks.badge(name, t, 32.)
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(pretty(name).into_owned()),
                        )
                        .child(
                            div()
                                .w(relative(0.28))
                                .rounded_full()
                                .bg(rgb(t.ink).alpha(0.07))
                                .child(
                                    div()
                                        .rounded_full()
                                        .h(px(5.))
                                        .min_w(px(3.))
                                        .w(relative(share))
                                        .bg(rgb(color)),
                                ),
                        )
                        .child(t.caption(percent(share)).w(px(48.)).text_right())
                        .child(
                            div()
                                .min_w(px(100.))
                                .text_right()
                                .font_weight(FontWeight::MEDIUM)
                                .child(money(value)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.drill(scope.clone(), None, true, cx)
                        })),
                );
        }
        page = page.child(self.subscriptions(&data.repeats, period.today, t, cx));
        page.child(
            t.caption(
                "Booked EUR payments. Transfers between your own accounts are not spending. Money from people is not income, but it counts in net cash flow.",
            )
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
                route: None,
            })
        };
        assert!(matches(day, "Dining", true, -500));
        assert!(!matches(day.pred_opt().unwrap(), "Dining", true, -500));
        assert!(!matches(day, "Transfer", true, -500));
        assert!(!matches(day, "Dining", false, -500));
        assert!(!matches(day, "Refund", true, 500));
        assert_eq!(filter.label(), "Spending  /  5 March");
        let shop = Selection {
            merchants: vec!["ANA NOVAK".into()],
            ..filter.clone()
        };
        assert_eq!(shop.step(&filter), "Ana Novak");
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
                route: None,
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
