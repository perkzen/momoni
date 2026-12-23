mod editor;
mod select;
mod spending;
mod transactions;
use select::Value;
pub(super) use spending::{Glance, change_note, due, plan, scale_for, tick_label};
pub(super) use transactions::Transaction;

use super::{
    Page, Section,
    components::{card, heading, row},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::{
    euro,
    insights::{CATEGORIES, Entry, Route},
    investments::{INR, INR_NAME},
};

#[derive(Default)]
pub(crate) struct Filters {
    spending: spending::State,
    menu: select::Menu,
    account: Option<(usize, usize)>,
    month: Option<NaiveDate>,
    query: String,
    category: Option<String>,
    focus: Option<FocusHandle>,
    edit: Option<editor::Editor>,
    feed: Option<transactions::Feed>,
    reveal: bool,
    more: usize,
}
pub(super) fn money(n: i128) -> String {
    i64::try_from(n).map(euro).unwrap_or_else(|_| "—".into())
}
pub(super) fn bank_name(id: &str) -> &'static str {
    if id == INR {
        return INR_NAME;
    }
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
impl Filters {
    pub(super) fn animating(&self) -> bool {
        self.menu.running() || self.spending.animating()
    }
    pub(crate) fn close_menu(&mut self) -> bool {
        let visible = self.menu.is_open() || self.menu.running();
        self.menu.close(false);
        visible
    }

    pub(crate) fn dismiss(&mut self) {
        self.menu.close(false);
        self.edit = None;
        self.feed = None;
        self.reveal = false;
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
    /// Open the whole list, with the category picker open for a given payment.
    pub(super) fn open_transactions(&mut self, edit: Option<Transaction>, cx: &mut Context<Self>) {
        self.filters.reset_scope();
        self.filters.query.clear();
        self.filters.account = None;
        self.filters.category = None;
        self.filters.month = None;
        self.go(Page::Transactions);
        if let Some(payment) = edit {
            self.open_category(payment);
            self.filters.reveal = true;
        }
        cx.notify();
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
            let live = BANKS[i].provider.is_some();
            if live && l.linked() && !l.transactions_enabled && !l.busy {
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
                    stale |= live && (a.cached || a.error.is_some() || l.message.is_some());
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
                                this.open_settings(Section::Integrations);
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
            let period = spending::Period {
                month,
                start,
                today,
            };
            let page = self.report(outer, t, period, cx);
            // The report can start the dial after this frame was checked.
            if self.filters.spending.animating() {
                window.request_animation_frame();
            }
            return page;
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
            .border_color(if focused { rgb(t.muted) } else { rgba(0) })
            .bg(rgb(t.ink).alpha(0.055))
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
        let Some(feed) = self.transaction_list(start, today, query, t, cx) else {
            return outer
                .child(page.child(t.caption("No matching transactions").p_6().text_center()));
        };
        // Keep the filters above the virtual list. Only the list scrolls.
        outer
            .flex()
            .flex_col()
            .h(window.viewport_size().height - px(64.))
            .child(page.flex().flex_col().flex_1().min_h(px(190.)).child(feed))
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
