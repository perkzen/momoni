mod chart;

use super::investments::percent;
use crate::ui::{
    Motion, Page, Section,
    components::{Glow, card, feature_card, figure, heading, link, row, segment, segments},
    empty::{Scene, quiet},
    insights::{Glance, Transaction, change_note, due, money, plan, whole_percent},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime};
use gpui::{prelude::*, *};
use momoni_core::{euro, insights::pretty};
use std::{cell::Cell, rc::Rc};

const RECENT: usize = 6;
/// One account, and the least one category needs beside it.
const ACCOUNT: f32 = 60.;
const CATEGORY: f32 = 34.;
const SHORT: usize = 30;
const LONG: usize = 90;
const YEAR: usize = momoni_services::YEAR as usize;
/// The chart offers a year once about half of it is known.
const MOST: usize = 180;
/// A line needs a couple of weeks before it says anything.
const MINIMUM: usize = 14;

#[derive(Default)]
pub(crate) struct Overview {
    /// Zero for 30 days, one for 90 days, two for a year.
    range: Motion,
    hover: Option<usize>,
    /// The part of this month's spending under the pointer, in bar order.
    part: Option<usize>,
    /// The part of net worth under the pointer, in bar order.
    asset: Option<usize>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// What is still missing of the net worth bar when the page opens.
    hidden: Motion,
    report: Option<Rc<Report>>,
}

impl Overview {
    pub(in crate::ui) fn animating(&self) -> bool {
        self.range.running() || self.hidden.running()
    }
    pub(in crate::ui) fn open(&mut self) {
        self.hidden.arrive(0.28);
    }
    pub(in crate::ui) fn clear_hover(&mut self) {
        self.hover = None;
        self.part = None;
        self.asset = None;
    }
}

/// One part of net worth. The amount is missing while a balance is.
struct Asset {
    name: &'static str,
    value: Option<i128>,
    color: Rgba,
}

/// The sum, unless a part of it is unknown.
fn net_worth(values: &[Option<i128>]) -> Option<i128> {
    values.iter().copied().sum()
}

/// How much of the sum each part is. A debt has no share of a whole, so there
/// are none when any part is below zero.
fn split(values: &[Option<i128>]) -> Option<Vec<f32>> {
    let total = net_worth(values).filter(|total| *total > 0)?;
    values
        .iter()
        .map(|value| value.filter(|v| *v >= 0).map(|v| v as f32 / total as f32))
        .collect()
}

/// How many categories fill the card next to this many accounts. The amount and
/// the bar above them take a little more than one account.
fn fitting(accounts: usize) -> usize {
    let room = accounts as f32 * ACCOUNT - 67.;
    ((room / CATEGORY) as usize).clamp(3, 7)
}

/// Everything derived from activity, so a hover never classifies it again.
struct Report {
    revision: u64,
    today: NaiveDate,
    history: Vec<(NaiveDate, i64)>,
    glance: Glance,
    recent: Vec<Transaction>,
}

pub(in crate::ui) fn updated_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    let format = if time.date_naive() == Local::now().date_naive() {
        "%H:%M"
    } else {
        "%-d %b, %H:%M"
    };
    Some(time.format(format).to_string())
}

/// How fresh something is: the time today, then only the day.
pub(in crate::ui) fn fresh_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    Some(moment(time.naive_local(), Local::now().date_naive()))
}

fn moment(time: NaiveDateTime, today: NaiveDate) -> String {
    let format = if time.date() == today {
        "%H:%M"
    } else {
        "%-d %b"
    };
    time.format(format).to_string()
}

/// The account under the name of its bank.
fn account_kind(label: &str) -> String {
    match label {
        // The Trade Republic export: its shares are in Investments.
        "Cash" => "Uninvested cash".into(),
        _ => label
            .replace(" · EUR", "")
            .replace(" · ", " ")
            .replace("••••", "••"),
    }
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
        _ if date.year() != today.year() => short(date, today),
        _ => date.format("%a, %-d %b").to_string(),
    }
}

/// The year only when it is another one.
fn short(date: NaiveDate, today: NaiveDate) -> String {
    let format = if date.year() == today.year() {
        "%-d %b"
    } else {
        "%-d %b %Y"
    };
    date.format(format).to_string()
}

fn title(s: &'static str) -> Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s)
}

fn list_row(id: impl Into<ElementId>, lit: bool, t: Theme) -> Stateful<Div> {
    row()
        .id(id)
        .px(px(10.))
        .gap_3()
        .rounded(px(11.))
        .cursor_pointer()
        .glow_or(lit, rgb(t.ink).alpha(0.07), 11.)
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
        let start = today - Days::new((LONG - 1) as u64);
        let mut rows = self.finance.entries();
        rows.retain(|e| e.date >= start && e.date <= today);
        let recent = rows.iter().take(RECENT).map(Transaction::from).collect();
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
        let refresh = self.refresh_button(t, cx);
        let header = heading("Overview");
        let mut accounts = self
            .finance
            .connections()
            .iter()
            .flat_map(|c| &c.accounts)
            .peekable();
        let empty = accounts.peek().is_none();
        if empty || accounts.all(|a| a.hidden) {
            return div()
                .child(header.children(refresh))
                .children(self.net_worth(false, t, cx))
                .children(self.investment_summary(t, cx).map(|d| d.mb_4()))
                .child(self.nothing_to_show(empty, t, cx));
        }
        let mut enabled = false;
        let mut stale = false;
        for (i, link) in self.finance.connections().iter().enumerate() {
            let live = BANKS[i].provider.is_some();
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                if link.transactions_enabled || !account.activity.is_empty() {
                    enabled = true;
                    stale |= live
                        && (account.cached || link.message.is_some() || account.error.is_some());
                }
            }
        }
        let data = self.overview_report();
        let spans: &[usize] = if data.history.len() >= MOST {
            &[SHORT, LONG, YEAR]
        } else {
            &[SHORT, LONG]
        };
        if self.overview.range.to as usize >= spans.len() {
            self.overview.range.target(1., 0.);
        }
        let chosen = self.overview.range.to as usize;
        let page = div().child(
            header.child(
                row()
                    .gap_2()
                    .when(!data.history.is_empty(), |r| {
                        let width = 74.;
                        r.child(segments(t, width, self.overview.range.value()).children(
                            spans.iter().enumerate().map(|(i, days)| {
                                let active = chosen == i;
                                let label = SharedString::from(match *days {
                                    YEAR => "1 year".into(),
                                    days => format!("{days} days"),
                                });
                                segment(t, ("range", i), label.clone(), width, active)
                                    .child(label)
                                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                                        if !active {
                                            let animate = !this.reduced
                                                && !matches!(ev, ClickEvent::Keyboard(_));
                                            this.overview.hover = None;
                                            this.overview
                                                .range
                                                .target(i as f32, if animate { 0.19 } else { 0. });
                                            cx.notify();
                                        }
                                    }))
                            }),
                        ))
                    })
                    .children(refresh),
            ),
        );
        let net_worth = self.net_worth(true, t, cx);
        let balance = self.balance(&data, net_worth.is_some(), t, cx);
        let mut page = page.children(net_worth).children(balance).child(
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
        page = page.children(self.investment_summary(t, cx));
        if enabled {
            page = page
                .children(self.upcoming(&data, t, cx))
                .child(self.recent(&data, stale, t, cx));
        }
        page
    }

    fn nothing_to_show(&self, empty: bool, t: Theme, cx: &mut Context<Self>) -> Div {
        let (name, detail, action) = if empty {
            (
                "All your money in one place",
                "Connect a bank to start. Momoni can only read, never pay.",
                "Connect a bank",
            )
        } else {
            (
                "All accounts are hidden",
                "Choose which ones to show and count.",
                "Manage accounts",
            )
        };
        let button = self.settings_button(action, t, cx);
        // With investments above, the page is not empty.
        if !self.investment_values().is_empty() {
            let icon = self.icons.marks.badge("Bank", t, 40.);
            return self.empty_row(icon, name, detail, t).child(button.mt_4());
        }
        self.empty_page(Scene::Accounts, name, detail, t)
            .child(button.mt_5())
    }

    fn hover_asset(&mut self, asset: usize, over: bool, cx: &mut Context<Self>) {
        let next = over.then_some(asset);
        // Leaving one part must not clear the one just entered.
        if self.overview.asset != next && (over || self.overview.asset == Some(asset)) {
            self.overview.asset = next;
            cx.notify();
        }
    }

    /// Cash and all investments in one total. None without investments, when
    /// total cash already says everything.
    fn net_worth(&self, cash: bool, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let investments = self.investment_values();
        if investments.is_empty() {
            return None;
        }
        // Cash has the colour of its line in the chart below.
        let mut assets = vec![];
        if cash {
            assets.push(Asset {
                name: "Cash",
                value: self.finance.total_cents().map(i128::from),
                color: rgb(t.accent()),
            });
        }
        assets.extend(investments.into_iter().map(|(name, value, account)| Asset {
            name,
            value,
            color: rgb(t.account(account)),
        }));
        let values: Vec<_> = assets.iter().map(|a| a.value).collect();
        let total = net_worth(&values);
        let shares = split(&values);
        let hovered = self.overview.asset.filter(|i| *i < assets.len());
        let faded = move |i: usize| hovered.is_some_and(|h| h != i);
        let bar = shares.as_ref().map(|shares| {
            let shown: Vec<_> = (0..assets.len()).filter(|i| shares[*i] > 0.).collect();
            let last = shown.last().copied();
            let width = relative(1. - self.overview.hidden.value());
            let parts = row().w(width).children(shown.into_iter().map(|i| {
                let on = hovered == Some(i);
                // The target is taller than the bar and leaves no gap to fall into.
                row()
                    .id(("asset-part", i))
                    .h(px(24.))
                    .min_w(px(7.))
                    .flex_basis(relative(shares[i]))
                    .flex_shrink(1.)
                    .when(Some(i) != last, |d| d.pr(px(3.)))
                    .child(
                        div()
                            .w_full()
                            .h(px(if on { 14. } else { 10. }))
                            .rounded(px(if on { 4. } else { 3. }))
                            .bg(assets[i].color)
                            .when(faded(i), |d| d.opacity(0.35)),
                    )
                    .on_hover(
                        cx.listener(move |this, over: &bool, _, cx| this.hover_asset(i, *over, cx)),
                    )
            }));
            div().mt_4().child(parts)
        });
        let legend = assets.iter().enumerate().map(|(i, asset)| {
            let share = shares.as_ref().map(|shares| percent(shares[i]));
            div()
                .id(("asset", i))
                .flex_1()
                .min_w(px(180.))
                .px(px(12.))
                .py(px(9.))
                .rounded(px(11.))
                .glow_or(hovered == Some(i), rgb(t.ink).alpha(0.07), 11.)
                .child(
                    row()
                        .gap_2()
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(px(8.))
                                .rounded_full()
                                .bg(asset.color),
                        )
                        .child(t.caption(asset.name).truncate().text_size(px(13.))),
                )
                .child(
                    row()
                        .mt(px(3.))
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(asset.value.map_or_else(|| "Unavailable".into(), money)),
                        )
                        .children(share.map(|s| t.caption(s).text_size(px(12.5)))),
                )
                .on_hover(
                    cx.listener(move |this, over: &bool, _, cx| this.hover_asset(i, *over, cx)),
                )
                // Cash is already open right below.
                .when(!cash || i > 0, |d| {
                    d.cursor_pointer()
                        .active(|d| d.opacity(0.8))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.go(Page::Investments);
                            cx.notify();
                        }))
                })
        });
        Some(
            feature_card(t)
                .mb_4()
                .child(t.caption("Net worth"))
                .child(
                    row()
                        .flex_wrap()
                        .gap_x_3()
                        .child(figure(
                            t,
                            total.map_or_else(|| "Unavailable".into(), money),
                            46.,
                        ))
                        .when(total.is_none(), |r| {
                            r.child(t.caption("Waiting for a balance from every account"))
                        }),
                )
                .children(bar)
                .children(
                    self.binance_note()
                        .map(|note| t.caption(note).text_size(px(13.)).mt_3()),
                )
                .child(
                    // The text lines up with the total, the highlight goes past it.
                    div()
                        .mt_2()
                        .mx(px(-12.))
                        .flex()
                        .flex_wrap()
                        .gap_x_2()
                        .children(legend),
                ),
        )
    }

    /// Total cash and its line. Under net worth there is no card without a
    /// line, because the amount is already above.
    fn balance(&self, data: &Report, below: bool, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.overview;
        let all = data.history.len();
        let span = [SHORT, LONG, YEAR][(state.range.to as usize).min(2)];
        let days = &data.history[all.saturating_sub(span)..];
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
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(signed(now.saturating_sub(*before))),
                )
                .child(t.caption(format!("since {}", short(*first, data.today)))),
            (None, _, None) => row().child(t.caption("Waiting for a balance from every account")),
            _ => row(),
        };
        if below && days.is_empty() {
            return None;
        }
        let hero = if below {
            card(t).px(px(24.)).py(px(18.))
        } else {
            feature_card(t)
        };
        let hero = hero.child(
            div().min_w_0().child(t.caption("Total cash")).child(
                row()
                    .flex_wrap()
                    .gap_x_3()
                    .child(figure(
                        t,
                        total.map(euro).unwrap_or_else(|| "Unavailable".into()),
                        if below { 28. } else { 40. },
                    ))
                    .child(note),
            ),
        );
        if days.is_empty() {
            return Some(hero);
        }
        let fade = (state.range.to - state.range.value()).abs().min(1.);
        let note = if below {
            "Cash in connected accounts, without investments. Past days are estimated from booked transactions."
        } else {
            "Connected accounts only. Past days are estimated from booked transactions."
        };
        Some(
            hero.child(
                div()
                    .mt_6()
                    .opacity(1. - fade * 0.6)
                    .child(chart::chart(state, days, span, t, cx)),
            )
            .child(t.caption(note).text_size(px(12.)).mt_2()),
        )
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
                        this.open_settings(Section::Integrations);
                        cx.notify()
                    })),
                ),
        );
        for (i, connection) in self.finance.connections().iter().enumerate() {
            for account in connection.accounts.iter().filter(|a| !a.hidden) {
                let stale =
                    account.cached || account.error.is_some() || connection.message.is_some();
                let (amount, status) = match &account.balance {
                    Some(balance) => (
                        euro(balance.cents),
                        if connection.busy {
                            "Updating…".into()
                        } else {
                            match account.updated_at.and_then(fresh_at) {
                                Some(at) if stale => format!("Not updated since {at}"),
                                Some(at) => format!("Updated {at}"),
                                None => String::new(),
                            }
                        },
                    ),
                    None => ("—".to_string(), "Balance unavailable".into()),
                };
                out = out.child(
                    row()
                        .h(px(ACCOUNT))
                        .px(px(12.))
                        .gap_3()
                        .child(self.icons.tile_size(i, 38.))
                        .child(labels(t, BANKS[i].name, account_kind(&account.label)))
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
        let accounts = self.finance.connections().iter().flat_map(|c| &c.accounts);
        let count = fitting(accounts.filter(|a| !a.hidden).count());
        let top = &data.categories[..data.categories.len().min(count)];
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
                let percent = whole_percent(share(*cents));
                row().child(t.caption(format!("{name}  ·  {percent} of the month")))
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
                        link(t, "open-spending", "Spending")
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
        let out = card(t).flex().flex_col().p(px(6.)).pb(px(8.)).child(head);
        if data.spent == 0 {
            let month = Local::now().date_naive().with_day(1).expect("a first day");
            let text = "Nothing spent yet this month";
            return out.child(quiet(month, t, &self.scene, text).flex_1().py_4());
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
        // The rows share the height of the accounts beside them.
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .children(top.iter().enumerate().map(|(i, (name, cents))| {
                    let category = name.clone();
                    list_row(("top-category", i), hovered == Some(i), t)
                        .flex_1()
                        .min_h(px(CATEGORY))
                        .max_h(px(46.))
                        .px(px(12.))
                        .child(self.icons.marks.category_label(name).flex_1())
                        .child(t.caption(whole_percent(share(*cents))).text_size(px(13.)))
                        .child(
                            div()
                                .min_w(px(78.))
                                .text_right()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(money(*cents)),
                        )
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            this.hover_part(i, *over, cx)
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_spending(Some(category.clone()), cx)
                        }))
                })),
        )
    }

    fn upcoming(&self, data: &Report, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let items = &data.glance.upcoming;
        if items.is_empty() {
            return None;
        }
        Some(
            div()
                .mt_8()
                .child(title("Coming up").px_1().mb_3())
                // One card each, so a price never reads as the next charge's.
                .child(div().flex().flex_wrap().gap_4().children(
                    items.iter().take(3).enumerate().map(|(i, item)| {
                        let (name, category) = (item.name.clone(), item.category.clone());
                        card(t).p(px(6.)).flex_1().min_w(px(214.)).child(
                            list_row(("upcoming", i), false, t)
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
                    link(t, "all-transactions", "See all")
                        .on_click(cx.listener(|this, _, _, cx| this.open_transactions(None, cx))),
                ),
        );
        if data.recent.is_empty() {
            let (name, detail) = if stale {
                (
                    "Transaction history unavailable",
                    "Check the connection in Settings.",
                )
            } else {
                (
                    "No payments yet",
                    "They show up here once your bank has some.",
                )
            };
            let icon = self.icons.marks.badge("Tags", t, 40.);
            return out.child(self.empty_row(icon, name, detail, t));
        }
        out.child(
            card(t)
                .p(px(6.))
                .children(data.recent.iter().enumerate().map(|(i, item)| {
                    let payment = item.clone();
                    let received = item.cents > 0 && item.category != "Transfer";
                    list_row(("recent", i), false, t)
                        .h(px(58.))
                        .child(self.icons.marks.payment(item, t, t.rail))
                        .child(labels(
                            t,
                            item.label.clone(),
                            format!("{}  ·  {}", day_name(item.date, data.today), item.kind()),
                        ))
                        .child(amounts(
                            t,
                            div()
                                .when(received, |d| d.text_color(rgb(t.gain())))
                                .when(item.pending, |d| d.text_color(rgb(t.muted)))
                                .child(signed(item.cents)),
                            self.account_name(item.id.0, &item.account),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_transactions(Some(payment.clone()), cx)
                        }))
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{account_kind, day_name, fitting, moment, net_worth, signed, split};

    #[test]
    fn categories_fill_the_height_of_the_accounts() {
        assert_eq!([1, 2, 3, 4, 5, 20].map(fitting), [3, 3, 3, 5, 6, 7]);
    }

    #[test]
    fn net_worth_adds_cash_and_investments() {
        let all = [Some(50_000), Some(30_000), Some(20_000)];
        assert_eq!(net_worth(&all), Some(100_000));
        assert_eq!(split(&all), Some(vec![0.5, 0.3, 0.2]));
        // One missing balance makes the sum unknown, not smaller.
        let waiting = [None, Some(30_000)];
        assert_eq!((net_worth(&waiting), split(&waiting)), (None, None));
        // An overdraft counts against the sum, and there is no whole to split.
        let overdrawn = [Some(-10_000), Some(30_000)];
        assert_eq!(net_worth(&overdrawn), Some(20_000));
        assert_eq!(split(&overdrawn), None);
        assert_eq!(split(&[Some(0), Some(0)]), None);
    }

    #[test]
    fn accounts_read_without_the_currency() {
        assert_eq!(account_kind("Cash"), "Uninvested cash");
        let current = account_kind("Current · EUR · •••• 1111");
        assert_eq!(current, "Current •• 1111");
    }

    #[test]
    fn dates_and_changes_read_naturally() {
        let day = |s: &str| s.parse().unwrap();
        let today = day("2026-03-02");
        assert_eq!(day_name(today, today), "Today");
        assert_eq!(day_name(day("2026-03-01"), today), "Yesterday");
        assert_eq!(day_name(day("2026-02-27"), today), "Fri, 27 Feb");
        let at = |s: &str| moment(s.parse().unwrap(), today);
        assert_eq!(at("2026-03-02T09:05:00"), "09:05");
        assert_eq!(at("2026-03-01T23:59:00"), "1 Mar");
        assert_eq!(at("2026-02-27T09:05:00"), "27 Feb");
        assert_eq!(signed(1250), "+€12.50");
        assert_eq!(signed(-1250), "−€12.50");
        assert_eq!(signed(0), "€0.00");
    }
}
