use super::{
    Page,
    components::{heading, row, section},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::{
    euro,
    insights::{CATEGORIES, Entry, Summary, ranked, recurring},
    merchant,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterMenu {
    Account,
    Month,
    Category,
}

#[derive(Default)]
pub(crate) struct Filters {
    menu: Option<FilterMenu>,
    account: Option<(usize, usize)>,
    month: Option<NaiveDate>,
    query: String,
    category: Option<String>,
    focus: Option<FocusHandle>,
    pub(crate) edit: Option<(usize, usize, String)>,
    more: usize,
    error: Option<&'static str>,
}
fn money(n: i128) -> String {
    i64::try_from(n).map(euro).unwrap_or_else(|_| "—".into())
}
fn pill(t: Theme, active: bool, title: impl Into<SharedString>) -> Div {
    t.button(active)
        .px_3()
        .py_2()
        .text_size(px(12.))
        .child(title.into())
}
fn stat(t: Theme, label: &'static str, value: String) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(t.caption(label).text_size(px(12.)))
        .child(
            div()
                .mt_1()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(17.))
                .truncate()
                .child(value),
        )
}

impl Filters {
    fn matches(&self, e: &Entry<'_>, query: &str) -> bool {
        self.month.is_none_or(|m| e.date.with_day(1) == Some(m))
            && self.category.as_deref().is_none_or(|cat| cat == e.category)
            && (query.is_empty()
                || format!(
                    "{} {} {} {} {}",
                    merchant::display(&e.row.title),
                    e.row.title,
                    e.category,
                    e.label,
                    euro(e.row.cents)
                )
                .to_lowercase()
                .contains(query))
    }
}
impl Dashboard {
    pub(super) fn insights(&mut self, t: Theme, window: &Window, cx: &mut Context<Self>) -> Div {
        let spending = self.page == Page::Spending;
        let today = Local::now().date_naive();
        let start = today - Days::new(89);
        let current = today.with_day(1).unwrap();
        let month = self
            .filters
            .month
            .unwrap_or(current)
            .clamp(start.with_day(1).unwrap(), current);
        if self.filters.month.is_some() {
            self.filters.month = Some(month);
        }
        let mut page = div().child(heading(if spending { "Spending" } else { "Transactions" }));
        let mut banks = vec![];
        let mut needs = vec![];
        let mut stale = false;
        for (i, l) in self.finance.connections().iter().enumerate() {
            if !matches!(BANKS[i].id, "otp" | "revolut") || !l.linked() {
                continue;
            }
            if !l.transactions_enabled && !l.busy {
                needs.push(i)
            }
            for (slot, a) in l.accounts.iter().enumerate().filter(|(_, a)| !a.hidden) {
                if l.transactions_enabled || !a.activity.is_empty() {
                    banks.push((
                        i,
                        slot,
                        format!(
                            "{} {}",
                            BANKS[i].name,
                            a.label.split(" · ").last().unwrap_or("")
                        ),
                    ));
                    stale |= a.cached || a.error.is_some() || l.message.is_some();
                }
            }
        }
        if banks.is_empty() {
            page = page
                .child(div().mt_9().child(self.icons.connections(t)))
                .child(
                    div()
                        .mt_6()
                        .text_size(px(21.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Bring in your transactions"),
                )
                .child(
                    t.caption(
                        "Approve read-only access to see up to 90 days of booked EUR activity.",
                    )
                    .mt_2(),
                );
        }
        if !needs.is_empty() {
            page = page.child(
                row()
                    .gap_2()
                    .mt_5()
                    .flex_wrap()
                    .children(needs.into_iter().map(|i| {
                        t.button(banks.is_empty())
                            .id(("enable-history", i))
                            .child(format!("Enable {} transactions", BANKS[i].name))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_transactions(i, window, cx)
                            }))
                    })),
            );
        }
        if banks.is_empty() || stale {
            page = page.child(
                row()
                    .mt_4()
                    .gap_3()
                    .when(stale, |r| {
                        r.child(t.caption("Showing saved activity. Check bank permissions."))
                    })
                    .child(
                        t.caption("Manage integrations →")
                            .cursor_pointer()
                            .id("integrations-link")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.navigate(false);
                                cx.notify()
                            })),
                    ),
            );
            if banks.is_empty() {
                return page;
            }
        }
        if self
            .filters
            .account
            .is_some_and(|id| !banks.iter().any(|(i, j, _)| id == (*i, *j)))
        {
            self.filters.account = None
        }
        let account_title = banks
            .iter()
            .find(|(i, j, _)| self.filters.account == Some((*i, *j)))
            .map(|(_, _, name)| name.clone())
            .unwrap_or("All accounts".into());
        let mut accounts = row().mt_3().flex_wrap().gap_2();
        for (index, (id, name)) in std::iter::once((None, "All accounts".to_string()))
            .chain(banks.into_iter().map(|(i, j, name)| (Some((i, j)), name)))
            .enumerate()
        {
            accounts = accounts.child(
                pill(t, self.filters.account == id, name)
                    .id(("account", index))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.menu = None;
                        this.filters.account = id;
                        this.filters.more = 0;
                        this.filters.edit = None;
                        cx.notify()
                    })),
            );
        }
        let mut months = row().mt_3().gap_2().flex_wrap();
        for k in 0..=4 {
            let d = if k == 0 {
                if spending {
                    continue;
                }
                None
            } else {
                Some(current - Months::new(k - 1))
            };
            if d.is_some_and(|date| date < start.with_day(1).unwrap()) {
                continue;
            }
            let label = d
                .map(|date| date.format("%b %Y").to_string())
                .unwrap_or("90 days".into());
            months = months.child(
                pill(
                    t,
                    if spending {
                        d == Some(month)
                    } else {
                        self.filters.month == d
                    },
                    label,
                )
                .id(("month", k as usize))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filters.menu = None;
                    this.filters.month = d;
                    this.filters.more = 0;
                    this.filters.edit = None;
                    cx.notify()
                })),
            );
        }

        let rows = self
            .finance
            .entries()
            .into_iter()
            .filter(|e| {
                e.date >= start
                    && e.date <= today
                    && self.filters.account.is_none_or(|id| id == (e.bank, e.slot))
            })
            .collect::<Vec<_>>();
        if spending {
            return self.report(
                page.child(accounts).child(months),
                t,
                &rows,
                month,
                start,
                today,
                cx,
            );
        }
        let focus = self
            .filters
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        let focused = focus.is_focused(window);
        let query = self.filters.query.to_lowercase();
        let search = row()
            .id("search")
            .track_focus(&focus)
            .flex_1()
            .min_w_0()
            .cursor_text()
            .rounded(px(9.))
            .px_3()
            .h(px(38.))
            .gap_2()
            .child(self.icons.marks.symbol("Search", 16.))
            .border_1()
            .border_color(rgb(if focused { t.muted } else { t.rule }))
            .bg(rgb(t.rail))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .text_color(rgb(if query.is_empty() { t.muted } else { t.ink }))
                    .child(if query.is_empty() {
                        "Search transactions".into()
                    } else {
                        self.filters.query.clone()
                    }),
            )
            .when(focused, |r| {
                r.child(div().w(px(1.)).h(px(16.)).ml_1().bg(rgb(t.ink)))
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                this.filters.menu = None;
                focus.focus(w, cx);
                cx.notify()
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                let k = &e.keystroke;
                let q = &mut this.filters.query;
                match k.key.as_str() {
                    "backspace" => {
                        q.pop();
                    }
                    "enter" | "escape" => w.blur(cx),
                    "v" if k.modifiers.platform => {
                        if let Some(s) = cx.read_from_clipboard().and_then(|item| item.text()) {
                            q.extend(s.chars().filter(|c| !c.is_control()).take(100))
                        }
                    }
                    _ if !k.modifiers.platform && !k.modifiers.control && q.len() < 128 => {
                        if let Some(s) = &k.key_char {
                            q.push_str(s)
                        }
                    }
                    _ => return,
                }
                this.filters.more = 0;
                this.filters.edit = None;
                cx.notify()
            }));
        let month_title = self
            .filters
            .month
            .map(|date| date.format("%b %Y").to_string())
            .unwrap_or("90 days".into());
        let mut tools = row()
            .mt_6()
            .gap_2()
            .child(search)
            .when(!query.is_empty(), |r| {
                r.child(
                    t.caption("×")
                        .text_size(px(20.))
                        .id("clear-query")
                        .px_1()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filters.query.clear();
                            this.filters.more = 0;
                            cx.notify()
                        })),
                )
            });
        for (menu, label, active) in [
            (
                FilterMenu::Account,
                account_title,
                self.filters.account.is_some(),
            ),
            (FilterMenu::Month, month_title, self.filters.month.is_some()),
            (
                FilterMenu::Category,
                self.filters.category.clone().unwrap_or("Category".into()),
                self.filters.category.is_some(),
            ),
        ] {
            let open = self.filters.menu == Some(menu);
            tools = tools.child(
                row()
                    .id(("filter", menu as usize))
                    .px_3()
                    .h(px(38.))
                    .gap_2()
                    .cursor_pointer()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(rgb(if open { t.muted } else { t.rule }))
                    .bg(rgb(if active || open { t.active } else { t.paper }))
                    .hover(|r| r.bg(rgb(t.rail)))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label)
                    .child(self.icons.marks.symbol("Chevron", 14.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.blur(cx);
                        this.filters.menu = (!open).then_some(menu);
                        this.filters.edit = None;
                        cx.notify()
                    })),
            );
        }
        page = page.child(tools);
        if let Some(menu) = self.filters.menu {
            let choices = match menu {
                FilterMenu::Account => accounts,
                FilterMenu::Month => months,
                FilterMenu::Category => row().flex_wrap().mt_3().gap_2().children(
                    std::iter::once(None)
                        .chain(CATEGORIES.iter().copied().map(Some))
                        .enumerate()
                        .map(|(i, cat)| {
                            pill(
                                t,
                                self.filters.category.as_deref() == cat,
                                cat.unwrap_or("All categories"),
                            )
                            .id(("category-filter", i))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.filters.category = cat.map(str::to_owned);
                                    this.filters.menu = None;
                                    this.filters.more = 0;
                                    cx.notify()
                                },
                            ))
                        }),
                ),
            };
            page = page.child(choices)
        }
        if let Some(e) = self.filters.error {
            page = page.child(t.caption(e))
        }
        let selected = rows
            .iter()
            .filter(|e| self.filters.matches(e, &query))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            return page.child(t.caption("No matching transactions").mt_6());
        }
        let limit = 30 + self.filters.more;
        let mut last_day = None;
        for (n, e) in selected.iter().take(limit).enumerate() {
            let (bank, slot) = (e.bank, e.slot);
            let id = (bank, slot, e.row.id.clone());
            let editing = self.filters.edit.as_ref() == Some(&id);
            let debit = e.row.cents < 0;
            if last_day != Some(e.date) {
                let day = if e.date == today {
                    "Today".into()
                } else if e.date == today - Days::new(1) {
                    "Yesterday".into()
                } else {
                    e.date.format("%A, %-d %B").to_string()
                };
                page = page.child(
                    row()
                        .mt_7()
                        .mb_1()
                        .gap_3()
                        .child(
                            t.caption(day)
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(div().flex_1().h(px(1.)).bg(rgb(t.rule))),
                );
                last_day = Some(e.date);
            }
            let account = format!(
                "{}  {}",
                BANKS[bank].name,
                e.label.rsplit(" · ").next().unwrap_or("")
            );
            let name = merchant::display(&e.row.title);
            let credit = e.row.cents > 0;
            let amount = if credit {
                format!("+{}", euro(e.row.cents))
            } else {
                euro(e.row.cents)
            };
            page = page.child(
                row()
                    .id(("entry", n))
                    .h(px(68.))
                    .px_2()
                    .gap_4()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .when(editing, |r| r.bg(rgb(t.rail)))
                    .hover(|r| r.bg(rgb(t.rail)))
                    .child(self.icons.marks.tile(&e.row.title, e.category, t))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name.to_owned()),
                            )
                            .child(
                                t.caption(e.category.to_owned())
                                    .mt(px(2.))
                                    .text_size(px(13.)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .when(credit && e.category != "Transfer", |r| {
                                        r.text_color(rgb(if t.paper == 0xffffff {
                                            0x19744e
                                        } else {
                                            0x79c6a1
                                        }))
                                    })
                                    .child(amount),
                            )
                            .child(t.caption(account).text_size(px(12.)).mt(px(2.))),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.blur(cx);
                        this.filters.menu = None;
                        this.filters.edit = (!editing).then(|| id.clone());
                        this.filters.error = None;
                        cx.notify()
                    })),
            );
            if editing {
                if name != e.row.title {
                    page = page.child(t.caption(e.row.title.clone()).text_size(px(13.)).mt_2())
                }
                let mut options = row().flex_wrap().gap_2().mt_2().mb_3();
                for (j, &cat) in CATEGORIES
                    .iter()
                    .chain(std::iter::once(&"Automatic"))
                    .enumerate()
                {
                    if debit && matches!(cat, "Income" | "Refund")
                        || !debit && !matches!(cat, "Transfer" | "Income" | "Refund" | "Automatic")
                    {
                        continue;
                    }
                    let title = e.row.title.clone();
                    options = options.child(
                        pill(t, e.category == cat, cat)
                            .id(("category", j))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.filters.error = this
                                    .finance
                                    .categorize(
                                        bank,
                                        slot,
                                        &title,
                                        debit,
                                        (cat != "Automatic").then_some(cat),
                                    )
                                    .err();
                                this.filters.edit = None;
                                cx.notify();
                            })),
                    );
                }
                page = page
                    .child(
                        t.caption("Category for matching entries on this account")
                            .mt_3(),
                    )
                    .child(options);
            }
        }
        if selected.len() > limit {
            page = page.child(
                t.button(false)
                    .id("more")
                    .mt_4()
                    .child("Show more")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.filters.more += 30;
                        cx.notify()
                    })),
            )
        }
        page
    }

    fn report(
        &self,
        mut page: Div,
        t: Theme,
        rows: &[Entry<'_>],
        month: NaiveDate,
        start: NaiveDate,
        today: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Div {
        let end = (month + Months::new(1) - Days::new(1)).min(today);
        let previous = month - Months::new(1);
        let prior_end = if end == today {
            end - Months::new(1)
        } else {
            month - Days::new(1)
        };
        let mut current = Summary::default();
        let mut prior = Summary::default();
        let mut count = 0;
        for e in rows {
            if (month..=end).contains(&e.date) {
                current.add(e);
                count += 1
            }
            if (previous..=prior_end).contains(&e.date) {
                prior.add(e)
            }
        }
        if count == 0 {
            return page.child(t.caption("No booked transactions this month").mt_8());
        }
        let comparison = if previous >= start && prior.spent > 0 {
            format!(
                "{:+.0}% vs {} 1–{}",
                100. * (current.spent - prior.spent) as f64 / prior.spent as f64,
                previous.format("%b"),
                prior_end.day()
            )
        } else {
            format!(
                "{} – {}",
                month.max(start).format("%d %b"),
                end.format("%d %b")
            )
        };
        page = page
            .child(
                t.caption("Money spent · Excludes identified transfers")
                    .mt_8(),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(38.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(money(current.spent)),
                    )
                    .child(t.caption(comparison)),
            );
        let peak = current.daily.values().copied().max().unwrap_or(1).max(1);
        let mut bars = div().flex().items_end().gap(px(5.)).mt_5().h(px(78.));
        for day in month.max(start).day()..=end.day() {
            let amount = current.daily.get(&day).copied().unwrap_or_default();
            bars = bars.child(
                div().flex_1().min_w_0().child(
                    div()
                        .h(px((74. * amount as f32 / peak as f32).max(3.)))
                        .rounded(px(3.))
                        .bg(rgb(if amount == 0 { t.rule } else { t.ink })),
                ),
            );
        }
        page = page
            .child(bars)
            .child(
                row()
                    .mt_1()
                    .justify_between()
                    .child(t.caption(month.max(start).format("%d %b").to_string()))
                    .child(t.caption(end.format("%d %b").to_string())),
            )
            .child(
                row()
                    .mt_6()
                    .gap_3()
                    .flex_wrap()
                    .child(stat(t, "Income", money(current.incoming)))
                    .child(stat(t, "Refunds", money(current.refunds)))
                    .child(stat(t, "Net cash flow", money(current.net())))
                    .child(stat(
                        t,
                        "Savings rate",
                        current
                            .savings_rate()
                            .map(|r| format!("{r:.0}%"))
                            .unwrap_or("—".into()),
                    )),
            );
        for (label, map) in [
            ("Categories", &current.categories),
            ("Top merchants", &current.merchants),
        ] {
            if map.is_empty() {
                continue;
            }
            page = page.child(section(label, t).mt_8());
            for (index, (name, value)) in ranked(map)
                .into_iter()
                .take(if label == "Categories" { usize::MAX } else { 8 })
                .enumerate()
            {
                let name = name.to_owned();
                let share = value as f32 / current.spent as f32;
                page = page.child(
                    row()
                        .id((label, index))
                        .gap_4()
                        .h(px(44.))
                        .cursor_pointer()
                        .hover(|r| r.bg(rgb(t.rail)))
                        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        .child(
                            div()
                                .w(relative(0.33))
                                .rounded_full()
                                .bg(rgb(t.rule))
                                .child(
                                    div()
                                        .rounded_full()
                                        .h(px(5.))
                                        .w(relative(share))
                                        .bg(rgb(t.muted)),
                                ),
                        )
                        .child(
                            t.caption(format!("{:.0}%", 100. * share))
                                .w(px(45.))
                                .text_right(),
                        )
                        .child(div().min_w(px(96.)).text_right().child(money(value)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.filters.month = Some(month);
                            this.filters.more = 0;
                            this.filters.category = (label == "Categories").then(|| name.clone());
                            this.filters.query = if label == "Top merchants" {
                                name.clone()
                            } else {
                                String::new()
                            };
                            this.go(Page::Transactions);
                            cx.notify()
                        })),
                );
            }
        }
        let repeats = recurring(rows, end);
        if !repeats.is_empty() {
            page = page.child(section("Likely recurring payments", t).mt_8());
            for (name, value) in repeats {
                page = page.child(
                    row()
                        .justify_between()
                        .h(px(42.))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(money(value)),
                )
            }
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Filters};
    #[test]
    fn filters_intersect_month_category_and_search() {
        let a = momoni_core::Activity {
            title: "Corner Cafe".to_string(),
            cents: -350,
            ..Default::default()
        };
        let e = Entry {
            row: &a,
            bank: 0,
            slot: 0,
            label: "Personal",
            category: "Dining",
            date: "2026-12-01".parse().unwrap(),
        };
        let mut f = Filters::default();
        assert!(f.matches(&e, "cafe"));
        f.month = Some("2026-11-01".parse().unwrap());
        assert!(!f.matches(&e, "cafe"));
        f.month = Some("2026-12-01".parse().unwrap());
        f.category = Some("Dining".into());
        assert!(f.matches(&e, "3.50"));
        assert!(!f.matches(&e, "lidl"));
        f.category = Some("Shopping".into());
        assert!(!f.matches(&e, "cafe"));
    }
}
