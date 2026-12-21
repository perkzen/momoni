mod spending;

use super::{
    Page,
    components::{heading, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::{
    euro,
    insights::{CATEGORIES, Entry},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterMenu {
    Account,
    Month,
    Category,
}

#[derive(Default)]
pub(crate) struct Filters {
    spending: spending::State,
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
impl Filters {
    pub(crate) fn dismiss(&mut self) {
        self.menu = None;
        self.edit = None;
        self.spending.hover = None;
    }
    pub(super) fn reset_scope(&mut self) {
        self.dismiss();
        self.more = 0;
        self.spending.selection = None;
    }
    fn matches(&self, e: &Entry<'_>, query: &str) -> bool {
        self.spending
            .selection
            .as_ref()
            .is_none_or(|scope| scope.matches(e))
            && self.month.is_none_or(|m| e.date.with_day(1) == Some(m))
            && self.category.as_deref().is_none_or(|cat| cat == e.category)
            && (query.is_empty()
                || format!(
                    "{} {} {} {} {}",
                    e.display_name(),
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
    fn filter_button(
        &self,
        t: Theme,
        menu: FilterMenu,
        label: String,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.filters.menu == Some(menu);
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
            }))
    }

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
        let mut page = div();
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
        if banks.is_empty() || !spending {
            page = page.child(heading(if spending { "Spending" } else { "Transactions" }));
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
                        this.filters.reset_scope();
                        this.filters.account = id;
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
                    this.filters.reset_scope();
                    this.filters.month = d;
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
            let mut header = row().justify_between().child(heading("Spending")).child(
                row()
                    .gap_2()
                    .child(self.filter_button(
                        t,
                        FilterMenu::Account,
                        account_title,
                        self.filters.account.is_some(),
                        cx,
                    ))
                    .child(self.filter_button(
                        t,
                        FilterMenu::Month,
                        month.format("%b %Y").to_string(),
                        false,
                        cx,
                    )),
            );
            header = header.flex_wrap().gap_2();
            let header = div().child(header).child(page);
            let page = match self.filters.menu {
                Some(FilterMenu::Account) => header.child(accounts.justify_end()),
                Some(FilterMenu::Month) => header.child(months.justify_end()),
                _ => header,
            };
            return self.report(
                page,
                t,
                &rows,
                spending::Period {
                    month,
                    start,
                    today,
                },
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
            tools = tools.child(self.filter_button(t, menu, label, active, cx));
        }
        page = page.child(tools);
        if let Some(scope) = &self.filters.spending.selection {
            page = page.child(
                row().mt_3().child(
                    t.button(false)
                        .flex()
                        .items_center()
                        .gap_2()
                        .max_w_full()
                        .px_3()
                        .py_2()
                        .text_size(px(12.))
                        .child(div().min_w_0().truncate().child(scope.label()))
                        .child("×")
                        .id("clear-spending-scope")
                        .aria_label("Clear spending filter")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filters.reset_scope();
                            cx.notify();
                        })),
                ),
            );
        }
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
                                    this.filters.reset_scope();
                                    this.filters.category = cat.map(str::to_owned);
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
            let name = e.display_name();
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
                    .child(self.icons.marks.tile(name, e.category, t))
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
