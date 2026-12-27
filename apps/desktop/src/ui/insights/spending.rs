mod daily;
mod sankey;
mod scope;
mod subscriptions;
mod summary;
pub(in crate::ui) use daily::tick_label;
pub(in crate::ui) use subscriptions::{due, plan};

use super::{Dashboard, Entry, Glow, PILL, Page, Theme, money, row};
use crate::ui::{
    Motion,
    components::{feature_card, figure, section_card, segment, segments, trend},
    empty::{Scene, quiet},
    screens::overview::section_head,
};
use chrono::NaiveDate;
use gpui::{prelude::*, *};
use momoni_core::insights::{pretty, ranked};
use momoni_services::view;
pub(in crate::ui) use momoni_services::view::{Glance, whole_percent as percent};
use std::cell::Cell;

#[derive(Default)]
pub(super) struct State {
    pub(super) selection: Option<Selection>,
    hover: sankey::Highlight,
    lead: summary::Lead,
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
    pub(in crate::ui) fn light_dial(&mut self) {
        self.spending.lead.open();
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
            || self.lead.running()
    }

    pub(super) fn clear_report(&mut self) {
        self.report = None;
    }

    pub(super) fn clear_hover(&mut self) {
        self.hover = Default::default();
        self.lead.clear_hover();
    }

    pub(super) fn change_filter(&mut self, animate: bool) {
        if animate {
            self.refresh.set(true, 0.);
        }
        self.refresh.set(false, if animate { 0.19 } else { 0. });
    }
}

pub(super) use momoni_services::view::{Period, Selection};

#[derive(Clone, PartialEq, Eq)]
struct ReportKey {
    scope: Selection,
    period: Period,
    account: Option<(usize, usize)>,
    revision: u64,
}

/// The shared report, with what it was made for.
struct Report {
    key: ReportKey,
    data: view::Report,
}

impl Report {
    fn new(key: ReportKey, rows: &[Entry<'_>]) -> Self {
        let data = view::Report::new(key.scope.clone(), key.period, rows);
        Self { key, data }
    }
}

impl std::ops::Deref for Report {
    type Target = view::Report;
    fn deref(&self) -> &view::Report {
        &self.data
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
        .children(change.map(|delta| {
            let text = format!("{}%", delta.abs());
            trend(t, delta.cmp(&0), false, text).text_size(px(14.))
        }))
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
        self.filters.clear_search(cx);
        self.filters.category = None;
        self.filters.month = month;
        self.filters.range = None;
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
        // A hover or animation frame should never have to reclassify years
        // of transactions. Keep only the selected report while this page is open.
        while self
            .filters
            .spending
            .report
            .as_ref()
            .is_none_or(|r| r.key != key)
        {
            // Older months show what is saved, even if some accounts start later.
            let rows = self.recent_entries(period.first, period.today);
            let report = Report::new(key.clone(), &rows);
            let state = &mut self.filters.spending;
            state.clear_hover();
            if report.view.spent == 0 && !state.path.is_empty() {
                state.step_out_quietly();
                key.scope = state.scope();
            }
            state.report = Some(report);
        }
        let state = &mut self.filters.spending;
        if let Some(report) = &state.report {
            let whole = state.path.is_empty();
            state
                .lead
                .follow(whole, &report.current, state.refresh.running());
        }
        let state = &self.filters.spending;
        let data = state.report.as_ref().expect("prepared spending report");
        let current = &data.current;
        let scoped = !state.path.is_empty();
        let name = period.month.format("%B");
        if !data.any {
            let title = format!("No payments in {name}");
            let detail = "Choose another month or account at the top.";
            return page.child(self.empty_page(Scene::Month(period.month), title, detail, t));
        }
        page = page.children(self.month_summary(current, t, cx));
        let head = if scoped {
            row()
                .px_1()
                .mb_3()
                .gap_3()
                .justify_between()
                .child(self.breadcrumb(t, cx))
        } else {
            section_head("Spent")
        };
        // As high as the switch, so the card stays put when a step has none.
        page = page.child(
            head.min_h(px(36.))
                .when(current.spent > 0 && data.chart().is_none(), |head| {
                    head.child(self.chart_switch(t, cx))
                }),
        );
        let mut panel = feature_card(t).child(total(t, data.view.spent, data.comparison()));
        if current.spent == 0 {
            let text = format!("Nothing spent in {name}");
            panel = panel.child(quiet(period.month, t, &self.scene, text).h(px(180.)));
        } else if data.chart() != Some(true) || data.key.scope.day.is_none() {
            panel = panel.child(self.spending_chart(t, data, cx));
        }
        page = page.child(panel);
        if scoped {
            return page.child(self.purchases(data, t, cx));
        }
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
        page = page.child(section_head("Spending breakdown").mt_8().child(switch));
        let mut breakdown = section_card(t);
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
                    .px(px(12.))
                    .rounded(px(11.))
                    .text_size(px(14.))
                    .cursor_pointer()
                    .glow(rgb(t.ink).alpha(0.055), 11.)
                    .active(|r| r.opacity(0.8))
                    .child(
                        if merchants {
                            row()
                                .gap_3()
                                .child(self.icons.marks.tile_size(name, kind, t, 28.))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(label),
                                )
                        } else {
                            self.icons.marks.category_label(name)
                        }
                        .w(relative(0.31))
                        .min_w(px(144.)),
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
        page.child(breakdown)
            .child(self.subscriptions(&data.repeats, period.today, t, cx))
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
            .bg(rgb(self.1.raised))
            .text_color(rgb(self.1.ink))
            .text_size(px(13.))
            .child(self.0.clone())
    }
}
