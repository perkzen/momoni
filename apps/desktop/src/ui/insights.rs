mod editor;
mod select;
mod spending;
mod transactions;
use select::Value;
pub(super) use spending::percent as whole_percent;
pub(super) use spending::{Glance, change_note, due, plan, scale_for, tick_label};
pub(super) use transactions::Transaction;

use super::{
    Layer, Motion, Page, Section,
    calendar::span_name,
    components::{Glow, PILL, card, heading, row, veil},
    empty::Scene,
    field::{self, Field},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{Datelike, Days, Local, NaiveDate};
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
    /// Own first and last day for Transactions, instead of a month.
    range: Option<(NaiveDate, NaiveDate)>,
    /// The first day with a payment, and today.
    known: Option<(NaiveDate, NaiveDate)>,
    search: Option<Entity<Field>>,
    category: Option<String>,
    edit: Layer<editor::Editor>,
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
/// The bank, with the end of the account number only when the bank has several.
fn account_name(bank: &str, label: &str, several: bool) -> String {
    match label.rsplit_once(" · ") {
        Some((_, number)) if several => format!("{bank} {}", number.replace("••••", "••")),
        _ => bank.into(),
    }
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
        self.menu.running()
            || self.spending.animating()
            || self.feed.as_ref().is_some_and(transactions::Feed::moves)
    }
    /// Whether the category picker still moves.
    pub(super) fn edit_moves(&mut self) -> bool {
        self.edit.moves()
    }
    pub(crate) fn close_menu(&mut self) -> bool {
        let visible = self.menu.is_open() || self.menu.running();
        self.menu.close(false);
        visible
    }

    pub(crate) fn dismiss(&mut self) {
        self.menu.close(false);
        self.edit.close(false);
        self.feed = None;
        self.reveal = false;
        self.spending.clear_hover();
    }
    pub(super) fn clear_report(&mut self) {
        self.spending.clear_report();
    }
    /// Close whatever is on top. False when nothing was open.
    pub(super) fn close_top(&mut self) -> bool {
        self.close_menu() || self.edit.close(false)
    }
    fn clear_search(&self, cx: &mut App) {
        if let Some(field) = &self.search {
            field.update(cx, Field::clear);
        }
    }
    pub(super) fn searching(&self, window: &Window, cx: &App) -> bool {
        self.search
            .as_ref()
            .is_some_and(|field| field.read(cx).focused(window))
    }
    fn range_name(&self) -> String {
        match (self.range, self.known) {
            (Some((from, to)), Some((_, today))) => span_name(from, to, today),
            _ => "Custom range".into(),
        }
    }
    /// Own days take the place of a month.
    pub(super) fn show_range(&mut self, range: (NaiveDate, NaiveDate)) {
        self.spending.selection = None;
        self.month = None;
        self.range = Some(range);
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
            && self
                .range
                .is_none_or(|(from, to)| (from..=to).contains(&e.date))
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
    pub(super) fn account_name(&self, bank: usize, label: &str) -> String {
        let accounts = &self.finance.connections()[bank].accounts;
        let several = accounts.iter().filter(|a| !a.hidden).count() > 1;
        account_name(BANKS[bank].name, label, several)
    }
    /// Open the whole list, with the category picker open for a given payment.
    pub(super) fn open_transactions(&mut self, edit: Option<Transaction>, cx: &mut Context<Self>) {
        self.filters.reset_scope();
        self.filters.clear_search(cx);
        self.filters.account = None;
        self.filters.category = None;
        self.filters.month = None;
        self.filters.range = None;
        self.go(Page::Transactions);
        if let Some(payment) = edit {
            self.open_category(payment, self.moves());
            self.filters.reveal = true;
        }
        cx.notify();
    }

    fn search_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Field> {
        self.filters
            .search
            .get_or_insert_with(|| {
                let field = cx.new(|cx| Field::new(window, cx));
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                field
            })
            .clone()
    }

    /// Cmd-F goes to the search from any page, unless a dialog is open.
    pub(super) fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_open() || self.guard.asking() || self.filters.edit.is_open() {
            return;
        }
        if self.page != Page::Transactions {
            self.keys = true;
            self.go(Page::Transactions);
        }
        self.filters.menu.close(false);
        self.search_field(window, cx)
            .update(cx, |field, cx| field.start(window, cx));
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

    pub(super) fn insights(
        &mut self,
        t: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let spending = self.page == Page::Spending;
        let today = Local::now().date_naive();
        let current = today.with_day(1).unwrap();
        // Every month with a payment, and always this one.
        let mut start = today;
        let mut months = std::collections::BTreeSet::from([current]);
        for link in self.finance.connections() {
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                let dates = account
                    .activity
                    .iter()
                    .filter_map(momoni_core::insights::booking_date);
                for date in dates.filter(|date| *date <= today) {
                    start = start.min(date);
                    months.insert(date.with_day(1).unwrap());
                }
            }
        }
        self.filters.month = self.filters.month.filter(|m| months.contains(m));
        let month = self.filters.month.unwrap_or(current);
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
                    banks.push((i, slot, self.account_name(i, &a.label)));
                    stale |= live && (a.cached || a.error.is_some() || l.message.is_some());
                }
            }
        }
        let header = heading(if spending { "Spending" } else { "Transactions" });
        let mut page = div();
        if banks.is_empty() {
            let (scene, title) = if spending {
                (Scene::Spending, "See where your money goes")
            } else {
                (Scene::Payments, "Every payment in one list")
            };
            let linked = self.finance.connections().iter().any(|l| l.linked());
            let detail = match (needs.is_empty(), spending) {
                (false, _) => "Momoni needs your permission to read your payments.",
                _ if linked => "No payments from the accounts you show.",
                (_, true) => "Connect a bank to see your month by category and shop.",
                (_, false) => "Connect a bank to see and search your payments.",
            };
            page = self.empty_page(scene, title, detail, t);
            if needs.is_empty() {
                self.filters.clear_report();
                let action = if linked {
                    "Manage integrations"
                } else {
                    "Connect a bank"
                };
                return div()
                    .child(header)
                    .child(page.child(self.settings_button(action, t, cx).mt_5()));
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
                        t.button(("enable-history", i), banks.is_empty())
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
                        crate::ui::components::link(t, "integrations-link", "Manage integrations")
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
            periods.push((Value::Month(None), "All time".to_string()));
            periods.push((Value::Range, "Custom range".to_string()));
        }
        for &date in months.iter().rev() {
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
        let months = if spending {
            let around = [
                months.range(..month).next_back().copied(),
                months.range(month + Days::new(1)..).next().copied(),
            ];
            self.month_steps(t, month, around, periods, cx)
        } else {
            let selected = match self.filters.range {
                Some(_) => Value::Range,
                None => Value::Month(selected),
            };
            self.filters.known = Some((start, today));
            self.filter_select(t, selected, periods, cx)
                .children(self.calendar_panel(39., t, cx))
        };
        let header = header.child(row().gap_2().child(accounts).child(months));
        let outer = div().child(header).child(page);
        if spending {
            let period = spending::Period {
                month,
                first: start,
                start: self
                    .finance
                    .complete_from(self.filters.account, today)
                    .unwrap_or(start),
                today,
            };
            let page = self.report(outer, t, period, cx);
            // The report can start the dial after this frame was checked.
            if self.filters.spending.animating() {
                window.request_animation_frame();
            }
            return page;
        }
        let field = self.search_field(window, cx);
        let query = field.read(cx).text().to_lowercase();
        let marks = &self.icons.marks;
        let icons = [marks.symbol("Search", 16.), marks.symbol("Close", 12.)];
        let search = field::search(&field, "Search transactions", icons, t, window, cx);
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
        let mut page = card(t).p_3().child(
            row()
                .p_1()
                .gap_2()
                .flex_wrap()
                .child(search.flex_1().min_w(px(206.)))
                .child(categories),
        );
        if let Some(scope) = &self.filters.spending.selection {
            page = page.child(
                row().mt_3().child(
                    t.button("clear-spending-scope", false)
                        .flex()
                        .items_center()
                        .gap_2()
                        .max_w_full()
                        .px_3()
                        .py_2()
                        .text_size(px(12.))
                        .child(div().min_w_0().truncate().child(scope.label()))
                        .child(self.icons.marks.symbol("Close", 10.))
                        .aria_label("Clear spending filter")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filters.reset_scope();
                            cx.notify();
                        })),
                ),
            );
        }
        let feed = self.transaction_list(start, today, query, t, window, cx);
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
    use super::{Entry, Filters, account_name};
    #[test]
    fn accounts_have_a_number_only_when_a_bank_has_several() {
        let label = "Current · EUR · •••• 1111";
        assert_eq!(account_name("Revolut", label, true), "Revolut •• 1111");
        assert_eq!(account_name("Revolut", label, false), "Revolut");
        assert_eq!(
            account_name("Trade Republic", "Cash", true),
            "Trade Republic"
        );
    }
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
        let day = |s: &str| s.parse().unwrap();
        let mut f = Filters::default();
        assert!(f.matches(&e, "cafe"));
        f.month = Some("2026-11-01".parse().unwrap());
        assert!(!f.matches(&e, "cafe"));
        f.month = Some("2026-12-01".parse().unwrap());
        f.show_range((day("2026-11-20"), day("2026-12-01")));
        assert!(f.month.is_none() && f.matches(&e, "cafe"));
        f.show_range((day("2026-12-02"), day("2026-12-24")));
        assert!(!f.matches(&e, "cafe"));
        f.show_range((day("2026-12-01"), day("2026-12-01")));
        f.category = Some("Dining".into());
        assert!(f.matches(&e, "3.50"));
        assert!(!f.matches(&e, "lidl"));
        f.category = Some("Shopping".into());
        assert!(!f.matches(&e, "cafe"));
    }
}
