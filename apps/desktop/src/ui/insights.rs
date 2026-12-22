mod select;
mod spending;
use select::Value;
pub(super) use spending::{Glance, change_note, due, plan, scale_for, tick_label};

use super::{
    Page,
    components::{card, heading, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::{
    euro,
    insights::{CATEGORIES, Entry, Route},
};
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(crate) struct Filters {
    spending: spending::State,
    menu: select::Menu,
    account: Option<(usize, usize)>,
    month: Option<NaiveDate>,
    query: String,
    category: Option<String>,
    focus: Option<FocusHandle>,
    pub(crate) edit: Option<(usize, usize, String)>,
    scroll: ScrollHandle,
    /// Set until the row opened from another page has been brought into view.
    reveal: Rc<Cell<bool>>,
    more: usize,
    error: Option<&'static str>,
}
pub(super) fn money(n: i128) -> String {
    i64::try_from(n).map(euro).unwrap_or_else(|_| "—".into())
}
pub(super) fn bank_name(id: &str) -> &'static str {
    BANKS.iter().find(|b| b.id == id).map_or("Bank", |b| b.name)
}
/// Say where the user's own money went instead of repeating their name.
pub(super) fn entry_name(e: &Entry<'_>) -> String {
    match e.route {
        Some(Route { from, to }) if from == to => format!("Between {} accounts", bank_name(to)),
        Some(Route { from, to }) => format!("{} → {}", bank_name(from), bank_name(to)),
        None => e.label().into_owned(),
    }
}
fn pill(t: Theme, active: bool, title: impl Into<SharedString>) -> Div {
    t.button(active)
        .px_3()
        .py_2()
        .text_size(px(12.))
        .child(title.into())
}
impl Filters {
    pub(super) fn animating(&self) -> bool {
        self.menu.running() || self.spending.animating()
    }
    pub(super) fn list_scroll(&self) -> &ScrollHandle {
        &self.scroll
    }
    pub(crate) fn close_menu(&mut self) -> bool {
        let visible = self.menu.is_open() || self.menu.running();
        self.menu.close(false);
        visible
    }

    pub(crate) fn dismiss(&mut self) {
        self.menu.close(false);
        self.edit = None;
        self.spending.clear_hover();
    }
    pub(super) fn clear_report(&mut self) {
        self.spending.clear_report();
    }
    /// Close whatever is on top. False when nothing was open.
    pub(super) fn close_top(&mut self) -> bool {
        self.close_menu() || self.edit.take().is_some()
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
                    "{} {} {} {} {} {}",
                    entry_name(e),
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
    /// Open the whole list, with one payment expanded if given.
    pub(super) fn open_transactions(
        &mut self,
        edit: Option<(usize, usize, String)>,
        cx: &mut Context<Self>,
    ) {
        self.filters.reset_scope();
        self.filters.query.clear();
        self.filters.account = None;
        self.filters.category = None;
        self.filters.month = None;
        self.filters.error = None;
        self.go(Page::Transactions);
        self.filters.reveal.set(edit.is_some());
        self.filters.edit = edit;
        cx.notify();
    }

    fn category_editor(
        &self,
        t: Theme,
        id: (usize, usize, &str),
        debit: bool,
        current: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let (bank, slot, title) = id;
        let mut options = row().flex_wrap().gap_2().mt_2().mb_3();
        for (j, &cat) in CATEGORIES
            .iter()
            .chain(std::iter::once(&"Automatic"))
            .enumerate()
        {
            let credit_only = matches!(cat, "Income" | "Refund");
            let either = matches!(cat, "Transfer" | "People" | "Automatic");
            if !either && credit_only == debit {
                continue;
            }
            let title = title.to_owned();
            options = options.child(pill(t, current == cat, cat).id(("category", j)).on_click(
                cx.listener(move |this, _, _, cx| {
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
                }),
            ));
        }
        div()
            .child(
                t.caption(if debit {
                    "Category for matching entries on this account. Transfer does not count as spending."
                } else {
                    "Category for matching entries on this account"
                })
                .text_size(px(13.))
                .mt_3(),
            )
            .child(options)
    }

    fn recent_entries(&self, start: NaiveDate, today: NaiveDate) -> Vec<Entry<'_>> {
        self.finance
            .entries()
            .into_iter()
            .filter(|e| {
                e.date >= start
                    && e.date <= today
                    && self.filters.account.is_none_or(|id| id == (e.bank, e.slot))
            })
            .collect()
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
        let header = heading(if spending { "Spending" } else { "Transactions" });
        let mut page = div();
        if banks.is_empty() {
            page = self.empty_state(
                t,
                "Bring in your transactions",
                "Approve read-only access to see up to 90 days of booked EUR activity.",
            );
            if needs.is_empty() {
                self.filters.clear_report();
                return div()
                    .child(header)
                    .child(page.child(self.settings_button("Manage integrations", t, cx).mt_5()));
            }
        }
        if !needs.is_empty() {
            page = page.child(
                row()
                    .gap_2()
                    .when(banks.is_empty(), |r| r.mt_5())
                    .when(!banks.is_empty(), |r| r.mb_4())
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
                    .when(banks.is_empty(), |r| r.mt_4())
                    .when(!banks.is_empty(), |r| r.mb_4())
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
                self.filters.clear_report();
                return div().child(header).child(page);
            }
        }
        if self
            .filters
            .account
            .is_some_and(|id| !banks.iter().any(|(i, j, _)| id == (*i, *j)))
        {
            self.filters.account = None
        }
        // Keep both filters on the title row when the sidebar is expanded.
        let compact = window.viewport_size().width - self.sidebar_size() < px(700.);
        let accounts = self.filter_select(
            t,
            Value::Account(self.filters.account),
            std::iter::once((Value::Account(None), "All accounts".into()))
                .chain(
                    banks
                        .into_iter()
                        .map(|(i, slot, name)| (Value::Account(Some((i, slot))), name)),
                )
                .collect(),
            cx,
        );
        let mut periods = Vec::new();
        if !spending {
            periods.push((Value::Month(None), "90 days".to_string()));
        }
        for k in 0..4 {
            let date = current - Months::new(k);
            if date < start.with_day(1).unwrap() {
                break;
            }
            periods.push((
                Value::Month(Some(date)),
                date.format(if compact { "%b %Y" } else { "%B %Y" })
                    .to_string(),
            ));
        }
        let selected = if spending {
            Some(month)
        } else {
            self.filters.month
        };
        let months = self.filter_select(t, Value::Month(selected), periods, cx);
        let header = header.child(row().gap_2().child(accounts).child(months));
        let outer = div().child(header).child(page);
        if spending {
            return self.report(
                outer,
                t,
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
            .get_or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let focused = focus.is_focused(window);
        let query = self.filters.query.to_lowercase();
        let search = row()
            .id("search")
            .track_focus(&focus)
            .role(Role::SearchInput)
            .aria_label("Search transactions")
            .flex_1()
            .min_w_0()
            .cursor_text()
            .rounded_full()
            .px_3()
            .h(px(38.))
            .gap_2()
            .child(self.icons.marks.symbol("Search", 16.))
            .border_1()
            .border_color(rgb(if focused { t.muted } else { t.rule }))
            .bg(rgb(t.ink).alpha(0.035))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .text_color(rgb(if query.is_empty() { t.muted } else { t.ink }))
                    .child(if query.is_empty() && !focused {
                        "Search transactions".into()
                    } else {
                        self.filters.query.clone()
                    }),
            )
            .when(focused, |r| {
                r.child(div().w(px(1.)).h(px(16.)).ml_1().bg(rgb(t.ink)))
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                this.filters.menu.close(false);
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
        let categories = self.filter_select(
            t,
            Value::Category(
                CATEGORIES
                    .iter()
                    .copied()
                    .find(|c| Some(*c) == self.filters.category.as_deref()),
            ),
            std::iter::once((Value::Category(None), "All categories".into()))
                .chain(
                    CATEGORIES
                        .iter()
                        .map(|&name| (Value::Category(Some(name)), name.to_owned())),
                )
                .collect(),
            cx,
        );
        let search_bar =
            row()
                .flex_1()
                .min_w(px(206.))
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
        let mut page = card(t).p_3().child(
            row()
                .p_1()
                .gap_2()
                .flex_wrap()
                .child(search_bar)
                .child(categories),
        );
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
        if let Some(e) = self.filters.error {
            page = page.child(t.caption(e))
        }
        let rows = self.recent_entries(start, today);
        let selected = rows
            .iter()
            .filter(|e| self.filters.matches(e, &query))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            return outer
                .child(page.child(t.caption("No matching transactions").p_6().text_center()));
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
                        .mt_5()
                        .px_2()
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
            let name = entry_name(e);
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
                    .when(editing, |r| r.bg(rgb(t.ink).alpha(0.055)))
                    .hover(|r| r.bg(rgb(t.ink).alpha(0.055)))
                    .child(match e.route {
                        Some(r) => {
                            self.icons
                                .marks
                                .route(bank_name(r.from), bank_name(r.to), t, t.rail)
                        }
                        None => self.icons.marks.tile(e.display_name(), e.category, t),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name.clone()),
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
                                        r.text_color(rgb(if t.light() {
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
                        this.filters.menu.close(false);
                        this.filters.edit = (!editing).then(|| id.clone());
                        this.filters.error = None;
                        cx.notify()
                    })),
            );
            if editing {
                if name != e.row.title {
                    page = page.child(t.caption(e.row.title.clone()).text_size(px(13.)).mt_2())
                }
                let (scroll, reveal) = (self.filters.scroll.clone(), self.filters.reveal.clone());
                page = page.child(
                    self.category_editor(t, (bank, slot, &e.row.title), debit, e.category, cx)
                        .relative()
                        .child(
                            canvas(
                                move |bounds, window, _| {
                                    let below =
                                        bounds.bottom() + px(24.) - window.viewport_size().height;
                                    if reveal.take() && below > px(0.) {
                                        let offset = scroll.offset();
                                        scroll.set_offset(point(offset.x, offset.y - below));
                                        window.request_animation_frame();
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        ),
                );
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
        outer.child(page)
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
            route: None,
            bank: 0,
            slot: 0,
            label: "Personal",
            category: "Dining",
            date: "2026-12-01".parse().unwrap(),
        };
        let own = |from, to| Entry {
            route: Some(super::Route { from, to }),
            category: "Transfer",
            ..e
        };
        let sent = own("revolut", "trade-republic");
        assert_eq!(super::entry_name(&sent), "Revolut → Trade Republic");
        assert!(Filters::default().matches(&sent, "trade republic"));
        assert_eq!(
            super::entry_name(&own("revolut", "revolut")),
            "Between Revolut accounts"
        );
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
