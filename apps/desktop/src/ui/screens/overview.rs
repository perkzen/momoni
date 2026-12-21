mod chart;

use crate::ui::{
    Motion,
    components::{card, figure, heading, link, row, segment, segments},
    insights::{Glance, bank_name, change_note, due, entry_name, money, plan},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{DateTime, Days, Local, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::{euro, insights::pretty};
use std::{cell::Cell, rc::Rc};

const RECENT: usize = 6;
const TOP: usize = 3;
const SHORT: usize = 30;
/// A line needs a couple of weeks before it says anything.
const MINIMUM: usize = 14;

#[derive(Default)]
pub(crate) struct Overview {
    /// Zero for 30 days, one for the whole history.
    range: Motion,
    hover: Option<usize>,
    /// The part of this month's spending under the pointer, in bar order.
    part: Option<usize>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    report: Option<Rc<Report>>,
    trades: usize,
}

impl Overview {
    pub(in crate::ui) fn animating(&self) -> bool {
        self.range.running()
    }
    pub(in crate::ui) fn clear_hover(&mut self) {
        self.hover = None;
        self.part = None;
    }
}

/// Everything derived from activity, so a hover never classifies it again.
struct Report {
    revision: u64,
    today: NaiveDate,
    history: Vec<(NaiveDate, i64)>,
    glance: Glance,
    recent: Vec<Recent>,
}

struct Recent {
    id: (usize, usize, String),
    name: String,
    label: String,
    category: String,
    route: Option<(&'static str, &'static str)>,
    account: String,
    date: NaiveDate,
    cents: i64,
}

fn updated_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    let format = if time.date_naive() == Local::now().date_naive() {
        "%H:%M"
    } else {
        "%-d %b, %H:%M"
    };
    Some(time.format(format).to_string())
}

fn signed(cents: i64) -> String {
    if cents > 0 {
        format!("+{}", euro(cents))
    } else {
        euro(cents)
    }
}

fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => date.format("%a, %-d %b").to_string(),
    }
}

fn title(s: &'static str) -> Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s)
}

fn list_row(id: impl Into<ElementId>, t: Theme) -> Stateful<Div> {
    row()
        .id(id)
        .px(px(10.))
        .gap_3()
        .rounded(px(11.))
        .cursor_pointer()
        .hover(|r| r.bg(rgb(t.ink).alpha(0.07)))
        .active(|r| r.opacity(0.8))
}

/// A name over a quieter line, taking the free width of its row.
fn labels(t: Theme, name: impl IntoElement, below: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
        .child(t.caption(below).truncate().text_size(px(12.5)).mt(px(1.)))
}

fn amounts(t: Theme, amount: impl IntoElement, below: impl Into<SharedString>) -> Div {
    div()
        .flex_shrink_0()
        .text_right()
        .child(div().font_weight(FontWeight::MEDIUM).child(amount))
        .child(t.caption(below).text_size(px(12.5)).mt(px(1.)))
}

impl Dashboard {
    fn overview_report(&mut self) -> Rc<Report> {
        let today = Local::now().date_naive();
        let revision = self.finance.activity_revision();
        if let Some(report) = &self.overview.report
            && report.revision == revision
            && report.today == today
        {
            return report.clone();
        }
        let start = today - Days::new(89);
        let mut rows = self.finance.entries();
        rows.retain(|e| e.date >= start && e.date <= today);
        let recent = rows
            .iter()
            .take(RECENT)
            .map(|e| Recent {
                id: (e.bank, e.slot, e.row.id.clone()),
                name: e.display_name().to_owned(),
                label: entry_name(e),
                category: e.category.to_owned(),
                route: e.route.map(|r| (bank_name(r.from), bank_name(r.to))),
                account: format!(
                    "{}  {}",
                    BANKS[e.bank].name,
                    e.label.rsplit(" · ").next().unwrap_or("")
                ),
                date: e.date,
                cents: e.row.cents,
            })
            .collect();
        let report = Rc::new(Report {
            revision,
            today,
            history: self
                .finance
                .cash_history(today)
                .filter(|days| days.len() >= MINIMUM)
                .unwrap_or_default(),
            glance: Glance::new(&rows, today),
            recent,
        });
        self.overview.clear_hover();
        self.overview.report = Some(report.clone());
        report
    }

    pub(in crate::ui) fn home(&mut self, t: Theme, cx: &mut Context<Self>) -> Div {
        let page = div().child(heading("Overview"));
        let mut accounts = self
            .finance
            .connections()
            .iter()
            .flat_map(|c| &c.accounts)
            .peekable();
        let empty = accounts.peek().is_none();
        if empty || accounts.all(|a| a.hidden) {
            return page.child(self.nothing_to_show(empty, t, cx));
        }
        let mut enabled = false;
        let mut stale = false;
        for (link, bank) in self.finance.connections().iter().zip(BANKS) {
            if !matches!(bank.id, "otp" | "revolut") {
                continue;
            }
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                if link.transactions_enabled || !account.activity.is_empty() {
                    enabled = true;
                    stale |= account.cached || link.message.is_some() || account.error.is_some();
                }
            }
        }
        let data = self.overview_report();
        let mut page = page.child(self.balance(&data, t, cx)).child(
            // Two columns while both fit, otherwise one above the other.
            div()
                .mt_4()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(self.accounts(t, cx).flex_1().min_w(px(330.)))
                .when(enabled, |d| {
                    d.child(
                        self.this_month(&data.glance, t, cx)
                            .flex_1()
                            .min_w(px(330.)),
                    )
                }),
        );
        if enabled {
            page = page
                .children(self.upcoming(&data, t, cx))
                .child(self.recent(&data, stale, t, cx));
        }
        page.child(self.trade_activity(t, cx))
    }

    fn nothing_to_show(&self, empty: bool, t: Theme, cx: &mut Context<Self>) -> Div {
        let (name, detail, action) = if empty {
            (
                "No accounts connected",
                "Your balances will appear here once you connect a bank.",
                "Go to integrations",
            )
        } else {
            (
                "All accounts are hidden",
                "Choose which accounts to show and count.",
                "Manage accounts",
            )
        };
        div()
            .mt(px(90.))
            .flex()
            .flex_col()
            .items_center()
            .child(self.icons.connections(t))
            .child(
                div()
                    .mt_6()
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(t.caption(detail).mt_2().mb_5())
            .child(
                t.button(true)
                    .id("manage")
                    .active(|r| r.opacity(0.74))
                    .child(action)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate(false);
                        cx.notify()
                    })),
            )
    }

    fn balance(&self, data: &Report, t: Theme, cx: &mut Context<Self>) -> Div {
        let state = &self.overview;
        let all = data.history.len();
        let long = state.range.to == 1. || all <= SHORT;
        let days = &data.history[if long { 0 } else { all - SHORT }..];
        let hovered = state.hover.and_then(|i| days.get(i));
        let total = hovered
            .map(|(_, cents)| *cents)
            .or_else(|| self.finance.total_cents());
        let note = match (hovered, days.first(), total) {
            (Some((date, _)), ..) => row().child(t.caption(day_name(*date, data.today))),
            (None, Some((first, before)), Some(now)) => row()
                .gap_2()
                .child(
                    // Moving savings elsewhere is not a loss, so this stays neutral.
                    div()
                        .px_2()
                        .py(px(3.))
                        .rounded_full()
                        .bg(rgb(t.ink).alpha(0.07))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(signed(now.saturating_sub(*before))),
                )
                .child(t.caption(format!("since {}", first.format("%-d %b")))),
            (None, _, None) => row().child(t.caption("Waiting for a balance from every account")),
            _ => row(),
        };
        let mut hero = card(t).mt_5().px(px(24.)).pt(px(20.)).pb(px(18.)).child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div().min_w_0().child(t.caption("Total cash")).child(
                        row()
                            .flex_wrap()
                            .gap_x_3()
                            .child(figure(
                                t,
                                total.map(euro).unwrap_or_else(|| "Unavailable".into()),
                                40.,
                            ))
                            .child(note),
                    ),
                )
                .when(all > SHORT, |r| {
                    let width = 74.;
                    r.child(segments(t, width, state.range.value()).children(
                        [SHORT, all].into_iter().enumerate().map(|(i, days)| {
                            let active = long == (i == 1);
                            let label = SharedString::from(format!("{days} days"));
                            segment(t, ("range", i), label.clone(), width, active)
                                .child(label)
                                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                                    if !active {
                                        let animate =
                                            !this.reduced && !matches!(ev, ClickEvent::Keyboard(_));
                                        this.overview.hover = None;
                                        this.overview
                                            .range
                                            .set(i == 1, if animate { 0.19 } else { 0. });
                                        cx.notify();
                                    }
                                }))
                        }),
                    ))
                }),
        );
        if days.is_empty() {
            return hero;
        }
        let fade = (state.range.to - state.range.value()).abs();
        hero = hero
            .child(
                div()
                    .mt_6()
                    .opacity(1. - fade * 0.6)
                    .child(chart::chart(state, days, t, cx)),
            )
            .child(
                t.caption(
                    "Connected accounts only. Past days are estimated from booked transactions.",
                )
                .text_size(px(12.))
                .mt_2(),
            );
        hero
    }

    fn accounts(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let mut out = card(t).p(px(6.)).pb(px(8.)).child(
            row()
                .justify_between()
                .px(px(12.))
                .pt(px(10.))
                .pb(px(6.))
                .child(title("Accounts"))
                .child(
                    link(t, "manage", "Manage").on_click(cx.listener(|this, _, _, cx| {
                        this.navigate(false);
                        cx.notify()
                    })),
                ),
        );
        for (i, connection) in self.finance.connections().iter().enumerate() {
            for account in connection.accounts.iter().filter(|a| !a.hidden) {
                let time = account.updated_at.and_then(updated_at).unwrap_or_default();
                let (amount, status) = match &account.balance {
                    Some(balance) => (
                        euro(balance.cents),
                        if connection.busy {
                            "Updating…".into()
                        } else if account.cached
                            || account.error.is_some()
                            || connection.message.is_some()
                        {
                            format!("Last known  ·  {time}")
                        } else {
                            let kind = if balance.kind.to_lowercase().contains("booked") {
                                "Booked"
                            } else {
                                balance.kind.as_str()
                            };
                            format!("{kind}  ·  {time}")
                        },
                    ),
                    None => ("—".to_string(), "Balance unavailable".into()),
                };
                let label = account.label.replace(" · EUR", "").replace(" · ", "  ·  ");
                out = out.child(
                    row()
                        .h(px(60.))
                        .px(px(12.))
                        .gap_3()
                        .child(self.icons.tile_size(i, 38.))
                        .child(labels(t, BANKS[i].name, label))
                        .child(amounts(t, amount, status)),
                );
            }
        }
        out
    }

    fn hover_part(&mut self, part: usize, over: bool, cx: &mut Context<Self>) {
        let next = over.then_some(part);
        // Leaving one part must not clear the one just entered.
        if self.overview.part != next && (over || self.overview.part == Some(part)) {
            self.overview.part = next;
            cx.notify();
        }
    }

    fn this_month(&self, data: &Glance, t: Theme, cx: &mut Context<Self>) -> Div {
        let top = &data.categories[..data.categories.len().min(TOP)];
        let rest = data.spent - top.iter().map(|(_, cents)| cents).sum::<i128>();
        let share = |cents: i128| cents as f32 / data.spent.max(1) as f32;
        let mut parts = top
            .iter()
            .map(|(name, cents)| (Some(name.clone()), *cents, rgb(t.category(name))))
            .collect::<Vec<_>>();
        if rest > 0 {
            let quiet = if t.light() { 0xd6d6d8 } else { 0x37373a };
            parts.push((None, rest, rgb(quiet)));
        }
        let hovered = self.overview.part.filter(|i| *i < parts.len());
        let note = match hovered.map(|i| &parts[i]) {
            Some((name, cents, _)) => {
                let name = match name {
                    Some(name) => pretty(name).into_owned(),
                    None => "Everything else".into(),
                };
                let percent = (share(*cents) * 100.).round();
                row().child(t.caption(format!("{name}  ·  {percent}% of the month")))
            }
            None => change_note(t, data.change, data.period.clone()),
        };
        let head = div()
            .px(px(12.))
            .pt(px(10.))
            .child(
                row()
                    .justify_between()
                    .child(title("Spent this month"))
                    .child(
                        link(t, "open-spending", "Spending →")
                            .on_click(cx.listener(|this, _, _, cx| this.open_spending(None, cx))),
                    ),
            )
            .child(
                row()
                    .mt_1()
                    .flex_wrap()
                    .gap_x_3()
                    .child(figure(
                        t,
                        money(hovered.map_or(data.spent, |i| parts[i].1)),
                        26.,
                    ))
                    .child(note),
            );
        let out = card(t).p(px(6.)).pb(px(8.)).child(head);
        if data.spent == 0 {
            return out.child(t.caption("No spending yet").px(px(12.)).py_4());
        }
        let last = parts.len() - 1;
        out.child(
            row()
                .mx(px(12.))
                .mt(px(5.))
                .mb(px(1.))
                .children(
                    parts
                        .into_iter()
                        .enumerate()
                        .map(|(i, (category, cents, color))| {
                            // The target is taller than the bar and leaves no gap to fall into.
                            row()
                                .id(("month-part", i))
                                .h(px(20.))
                                .min_w(px(5.))
                                .flex_basis(relative(share(cents)))
                                .flex_shrink(1.)
                                .when(i < last, |d| d.pr(px(2.)))
                                .cursor_pointer()
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(if hovered == Some(i) { 10. } else { 6. }))
                                        .rounded(px(if hovered == Some(i) { 3. } else { 2. }))
                                        .bg(color)
                                        .when(hovered.is_some_and(|h| h != i), |d| d.opacity(0.35)),
                                )
                                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                                    this.hover_part(i, *over, cx)
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_spending(category.clone(), cx)
                                }))
                        }),
                ),
        )
        .children(top.iter().enumerate().map(|(i, (name, cents))| {
            let category = name.clone();
            list_row(("top-category", i), t)
                .h(px(36.))
                .px(px(12.))
                .when(hovered == Some(i), |r| r.bg(rgb(t.ink).alpha(0.07)))
                .child(self.icons.marks.badge(name, t, 24.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(pretty(name).into_owned()),
                )
                .child(div().font_weight(FontWeight::MEDIUM).child(money(*cents)))
                .on_hover(
                    cx.listener(move |this, over: &bool, _, cx| this.hover_part(i, *over, cx)),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.open_spending(Some(category.clone()), cx)
                    }),
                )
        }))
    }

    fn upcoming(&self, data: &Report, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let items = &data.glance.upcoming;
        if items.is_empty() {
            return None;
        }
        Some(
            div()
                .mt_8()
                .child(
                    row()
                        .px_1()
                        .mb_3()
                        .justify_between()
                        .child(title("Coming up"))
                        .child(t.caption("Expected charges").text_size(px(13.))),
                )
                // One card each, so a price never reads as the next charge's.
                .child(div().flex().flex_wrap().gap_4().children(
                    items.iter().take(3).enumerate().map(|(i, item)| {
                        let (name, category) = (item.name.clone(), item.category.clone());
                        card(t).p(px(6.)).flex_1().min_w(px(214.)).child(
                            list_row(("upcoming", i), t)
                                .h(px(56.))
                                .child(self.icons.marks.tile_size(
                                    &item.name,
                                    &item.category,
                                    t,
                                    38.,
                                ))
                                .child(labels(t, plan(item), due(item.next, data.today)))
                                .child(amounts(
                                    t,
                                    euro(item.cents),
                                    item.next.format("%-d %b").to_string(),
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_charge(name.clone(), category.clone(), cx)
                                })),
                        )
                    }),
                )),
        )
    }

    fn recent(&self, data: &Report, stale: bool, t: Theme, cx: &mut Context<Self>) -> Div {
        let out = div().mt_8().child(
            row()
                .px_1()
                .mb_3()
                .justify_between()
                .child(
                    row()
                        .gap_3()
                        .child(title("Recent transactions"))
                        .when(stale, |r| {
                            r.child(t.caption("Last saved activity").text_size(px(13.)))
                        }),
                )
                .child(
                    link(t, "all-transactions", "See all →")
                        .on_click(cx.listener(|this, _, _, cx| this.open_transactions(None, cx))),
                ),
        );
        if data.recent.is_empty() {
            return out.child(t.caption(if stale {
                "Transaction history unavailable"
            } else {
                "No booked EUR transactions"
            }));
        }
        out.child(
            card(t)
                .p(px(6.))
                .children(data.recent.iter().enumerate().map(|(i, item)| {
                    let id = item.id.clone();
                    let received = item.cents > 0 && item.category != "Transfer";
                    let green = if t.light() { 0x19744e } else { 0x79c6a1 };
                    list_row(("recent", i), t)
                        .h(px(58.))
                        .child(match item.route {
                            Some((from, to)) => self.icons.marks.route(from, to, t, t.rail),
                            None => self.icons.marks.tile(&item.name, &item.category, t),
                        })
                        .child(labels(
                            t,
                            item.label.clone(),
                            format!("{}  ·  {}", day_name(item.date, data.today), item.category),
                        ))
                        .child(amounts(
                            t,
                            div()
                                .when(received, |d| d.text_color(rgb(green)))
                                .child(signed(item.cents)),
                            item.account.clone(),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_transactions(Some(id.clone()), cx)
                        }))
                })),
        )
    }

    /// Trade Republic events have their own rules and appear only here.
    fn trade_activity(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let limit = RECENT + self.overview.trades;
        let mut out = div();
        for account in self
            .finance
            .connections()
            .iter()
            .zip(BANKS)
            .filter(|(_, b)| b.id == "trade-republic")
            .flat_map(|(l, _)| &l.accounts)
            .filter(|a| !a.hidden && !a.activity.is_empty())
        {
            let spent = account.activity.iter().map(|a| a.spending()).sum::<i128>();
            out = out
                .child(
                    row()
                        .mt_8()
                        .px_1()
                        .mb_3()
                        .justify_between()
                        .child(title("Trade Republic activity"))
                        .child(
                            t.caption(format!("Net card spend  {}", money(spent)))
                                .text_size(px(13.)),
                        ),
                )
                .child(
                    card(t)
                        .p(px(6.))
                        .children(account.activity.iter().take(limit).map(|item| {
                            let date = DateTime::from_timestamp(item.timestamp, 0)
                                .map(|d| d.with_timezone(&Local).format("%-d %b %Y").to_string())
                                .unwrap_or_default();
                            row()
                                .h(px(58.))
                                .px(px(10.))
                                .gap_3()
                                .child(self.icons.marks.tile(&item.title, "Other", t))
                                .child(labels(t, item.title.clone(), item.kind.clone()))
                                .child(amounts(
                                    t,
                                    signed(item.cents),
                                    if item.settled {
                                        date
                                    } else {
                                        format!("{date}  ·  Unconfirmed")
                                    },
                                ))
                        })),
                )
                .when(account.activity.len() > limit, |d| {
                    d.child(
                        div().flex().child(
                            t.button(false)
                                .id("more-trades")
                                .mt_4()
                                .child("Show more")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.overview.trades += 30;
                                    cx.notify()
                                })),
                        ),
                    )
                });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{day_name, signed};

    #[test]
    fn dates_and_changes_read_naturally() {
        let day = |s: &str| s.parse().unwrap();
        let today = day("2026-03-02");
        assert_eq!(day_name(today, today), "Today");
        assert_eq!(day_name(day("2026-03-01"), today), "Yesterday");
        assert_eq!(day_name(day("2026-02-27"), today), "Fri, 27 Feb");
        assert_eq!(signed(1250), "+€12.50");
        assert_eq!(signed(-1250), "−€12.50");
        assert_eq!(signed(0), "€0.00");
    }
}
