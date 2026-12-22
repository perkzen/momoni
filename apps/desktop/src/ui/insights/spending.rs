mod daily;
mod sankey;
mod scope;
mod subscriptions;
pub(in crate::ui) use daily::{scale_for, tick_label};
pub(in crate::ui) use subscriptions::{due, plan};

use super::{Dashboard, Entry, Page, Theme, money, row};
use crate::ui::{
    Motion,
    components::{card, feature_card, figure, segment, segments},
};
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::insights::{Kind, Recurring, Summary, pretty, ranked, recurring};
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

/// This month across every visible account, for Overview.
pub(in crate::ui) struct Glance {
    pub(in crate::ui) spent: i128,
    pub(in crate::ui) change: Option<i64>,
    pub(in crate::ui) period: String,
    /// Largest first.
    pub(in crate::ui) categories: Vec<(String, i128)>,
    /// Expected charges, soonest first.
    pub(in crate::ui) upcoming: Vec<Recurring>,
}

impl Glance {
    pub(in crate::ui) fn new(rows: &[Entry<'_>], today: NaiveDate) -> Self {
        let report = Report::new(
            ReportKey {
                scope: Selection::default(),
                period: Period {
                    month: today.with_day(1).unwrap(),
                    start: today - Days::new(89),
                    today,
                },
                account: None,
                revision: 0,
            },
            rows,
        );
        let (change, period) = report.comparison();
        let mut upcoming = report.repeats;
        upcoming.retain(|r| r.kind != Kind::Once && r.next >= today);
        upcoming.sort_by_key(|r| r.next);
        Self {
            spent: report.current.spent,
            change,
            period,
            categories: ranked(&report.current.categories)
                .into_iter()
                .map(|(name, cents)| (name.to_owned(), cents))
                .collect(),
            upcoming,
        }
    }
}

fn total(t: Theme, amount: i128, comparison: (Option<i64>, String)) -> Div {
    let (change, period) = comparison;
    row()
        .min_w_0()
        .flex_1()
        .flex_wrap()
        .gap_x_3()
        .gap_y_1()
        .child(figure(t, money(amount), 37.))
        .child(change_note(t, change, period))
}

/// How spending moved. Less is green.
pub(in crate::ui) fn change_note(t: Theme, change: Option<i64>, period: String) -> Div {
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
        .child(t.caption(period).text_size(px(13.)))
}

impl Dashboard {
    fn chart_switch(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let view = &self.filters.spending.view;
        let width = 79.;
        segments(t, width, view.value()).children(["Flow", "Daily"].into_iter().enumerate().map(
            |(i, name)| {
                let daily = i == 1;
                let active = daily == (view.to == 1.);
                segment(t, ("chart", i), name.into(), width, active)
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
            },
        ))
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

    /// Open this month for every account, inside one category if given.
    pub(in crate::ui) fn open_spending(
        &mut self,
        category: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.filters.account = None;
        self.filters.month = None;
        self.go(Page::Spending);
        self.filters.spending_root();
        if let Some(category) = category {
            let scope = Selection {
                categories: vec![category],
                ..Default::default()
            };
            self.drill(scope, None, false, cx);
        }
        cx.notify();
    }

    /// Every payment behind an expected charge.
    pub(in crate::ui) fn open_charge(
        &mut self,
        name: String,
        category: String,
        cx: &mut Context<Self>,
    ) {
        self.filters.account = None;
        let scope = Selection {
            categories: vec![category],
            merchants: vec![name],
            ..Default::default()
        };
        self.show_spending(None, scope, cx);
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
        let mut panel = feature_card(t);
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
            card(t)
                .mt_4()
                .px_5()
                .py_4()
                .flex()
                .flex_wrap()
                .gap_3()
                .children(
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
                            .min_w(px(112.))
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
        let switch = segments(t, 94., state.breakdown.value()).children(
            ["Categories", "Merchants"]
                .into_iter()
                .enumerate()
                .map(|(i, label)| {
                    let active = merchants == (i == 1);
                    segment(t, ("breakdown", i), label.into(), 94., active)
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
                }),
        );
        let mut breakdown = card(t).mt_4().p_4().child(
            row()
                .justify_between()
                .px_2()
                .mb_3()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Spending breakdown"),
                )
                .child(switch),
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
            let label = pretty(name).into_owned();
            let amount = money(value);
            let percentage = percent(share);
            breakdown = breakdown.child(
                row()
                    .id(("breakdown-row", index))
                    .group("breakdown-row")
                    .role(Role::Button)
                    .aria_label(format!("{label}, {amount}, {percentage}"))
                    .gap_3()
                    .h(px(46.))
                    .px_2()
                    .rounded(px(9.))
                    .text_size(px(14.))
                    .cursor_pointer()
                    .hover(|r| r.bg(rgb(t.ink).alpha(0.055)))
                    .active(|r| r.opacity(0.8))
                    .child(
                        row()
                            .w(relative(0.31))
                            .min_w(px(144.))
                            .gap_3()
                            .child(if merchants {
                                self.icons.marks.tile_size(name, kind, t, 28.)
                            } else {
                                row()
                                    .justify_center()
                                    .w(px(20.))
                                    .flex_shrink_0()
                                    .child(self.icons.marks.symbol(name, 19.))
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .rounded_full()
                            .bg(rgb(t.ink).alpha(0.065))
                            .child(
                                div()
                                    .rounded_full()
                                    .h(px(5.))
                                    .min_w(px(3.))
                                    .w(relative(share))
                                    .bg(rgb(color)),
                            ),
                    )
                    .child(
                        t.caption(percentage)
                            .text_size(px(13.))
                            .w(px(44.))
                            .text_right(),
                    )
                    .child(
                        div()
                            .min_w(px(100.))
                            .text_right()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(amount),
                    )
                    .child(
                        row()
                            .opacity(0.4)
                            .group_hover("breakdown-row", |r| r.opacity(1.))
                            .child(self.icons.marks.symbol("Forward", 14.)),
                    )
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        this.drill(
                            scope.clone(),
                            None,
                            !matches!(ev, ClickEvent::Keyboard(_)),
                            cx,
                        )
                    })),
            );
        }
        page = page
            .child(breakdown)
            .child(self.subscriptions(&data.repeats, period.today, t, cx));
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
