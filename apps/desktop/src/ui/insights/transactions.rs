//! Variable-height rows keep each date heading with its payment.
use super::{BANKS, Dashboard, Entry, Theme, bank_name, entry_name, row, spending::Selection};
use crate::ui::merchants::Mark;
use chrono::{Days, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::euro;

#[derive(Clone)]
pub(in crate::ui) struct Transaction {
    pub(super) title: String,
    pub(in crate::ui) id: (usize, usize, String),
    pub(in crate::ui) name: String,
    pub(in crate::ui) label: String,
    pub(in crate::ui) category: String,
    pub(in crate::ui) route: Option<(&'static str, &'static str)>,
    pub(in crate::ui) mark: Mark,
    pub(in crate::ui) account: String,
    pub(in crate::ui) date: NaiveDate,
    pub(in crate::ui) cents: i64,
}

impl From<&Entry<'_>> for Transaction {
    fn from(e: &Entry<'_>) -> Self {
        Self {
            title: e.row.title.clone(),
            id: (e.bank, e.slot, e.row.id.clone()),
            name: e.display_name().to_owned(),
            label: entry_name(e),
            category: e.category.to_owned(),
            route: e.route.map(|r| (bank_name(r.from), bank_name(r.to))),
            mark: if e.of_shares() {
                Mark::Shares
            } else if matches!(e.row.kind.as_str(), "Interest" | "Reward") {
                Mark::Bank(BANKS[e.bank].name)
            } else {
                Mark::Payee
            },
            account: format!(
                "{}  {}",
                BANKS[e.bank].name,
                e.label.rsplit(" · ").next().unwrap_or("")
            ),
            date: e.date,
            cents: e.row.cents,
        }
    }
}

#[derive(PartialEq)]
struct FilterKey {
    today: NaiveDate,
    account: Option<(usize, usize)>,
    month: Option<NaiveDate>,
    category: Option<String>,
    query: String,
    scope: Option<Selection>,
}

pub(super) struct Feed {
    key: FilterKey,
    revision: u64,
    rows: Vec<Transaction>,
    state: ListState,
}

impl Feed {
    fn new(key: FilterKey, revision: u64, rows: Vec<Transaction>, old: Option<&Self>) -> Self {
        let state = ListState::new(rows.len(), ListAlignment::Top, px(240.))
            .with_uniform_item_height(px(68.));
        // Preserve the first visible payment across a sync or category edit.
        if let Some(old) = old.filter(|feed| feed.key == key) {
            let mut top = old.state.logical_scroll_top();
            if let Some(first) = old.rows.get(top.item_ix) {
                top.item_ix = rows
                    .iter()
                    .position(|row| row.id == first.id)
                    .unwrap_or(top.item_ix.min(rows.len().saturating_sub(1)));
                state.scroll_to(top);
            }
        }
        Self {
            key,
            revision,
            rows,
            state,
        }
    }
}

impl Dashboard {
    pub(super) fn transaction_list(
        &mut self,
        start: NaiveDate,
        today: NaiveDate,
        query: String,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Option<List> {
        let f = &self.filters;
        let key = FilterKey {
            today,
            account: f.account,
            month: f.month,
            category: f.category.clone(),
            query,
            scope: f.spending.selection.clone(),
        };
        let revision = self.finance.activity_revision();
        if f.feed
            .as_ref()
            .is_none_or(|feed| feed.key != key || feed.revision != revision)
        {
            let rows = self
                .recent_entries(start, today)
                .iter()
                .filter(|e| f.matches(e, &key.query))
                .map(Transaction::from)
                .collect::<Vec<_>>();
            self.filters.feed = Some(Feed::new(key, revision, rows, f.feed.as_ref()));
        }
        let f = &mut self.filters;
        let feed = f.feed.as_mut()?;
        if std::mem::take(&mut f.reveal)
            && let Some(editor) = &f.edit
            && let Some(item_ix) = feed.rows.iter().position(|row| row.id == editor.payment.id)
        {
            feed.state.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
        }
        if feed.rows.is_empty() {
            return None;
        }
        Some(
            list(
                feed.state.clone(),
                cx.processor(move |this, n, _, cx| this.transaction_row(n, t, cx).into_any()),
            )
            .flex_1()
            .min_h_0()
            .mt_2()
            .w_full(),
        )
    }

    fn transaction_row(&self, n: usize, t: Theme, cx: &mut Context<Self>) -> Div {
        let feed = self.filters.feed.as_ref().expect("active transaction list");
        let e = &feed.rows[n];
        let today = feed.key.today;
        let payment = e.clone();
        let mut page = div().w_full();
        if n == 0 || feed.rows[n - 1].date != e.date {
            let day = if e.date == today {
                "Today".into()
            } else if e.date == today - Days::new(1) {
                "Yesterday".into()
            } else {
                e.date.format("%A, %-d %B").to_string()
            };
            page = page.child(
                row()
                    .when(n == 0, |r| r.mt_3())
                    .when(n > 0, |r| r.mt_5())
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
        }
        let credit = e.cents > 0;
        let amount = if credit {
            format!("+{}", euro(e.cents))
        } else {
            euro(e.cents)
        };
        page = page.child(
            row()
                .id(("entry", n))
                .h(px(68.))
                .px_2()
                .gap_4()
                .rounded(px(10.))
                .cursor_pointer()
                .hover(|r| r.bg(rgb(t.ink).alpha(0.055)))
                .child(self.icons.marks.payment(e, t, t.rail))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(e.label.clone()),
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
                                    r.text_color(rgb(if t.light() { 0x19744e } else { 0x79c6a1 }))
                                })
                                .child(amount),
                        )
                        .child(t.caption(e.account.clone()).text_size(px(12.)).mt(px(2.))),
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.blur(cx);
                    this.filters.menu.close(false);
                    this.open_category(payment.clone());
                    cx.notify()
                })),
        );

        page
    }
}

#[cfg(test)]
mod tests {
    use super::{Feed, FilterKey, Mark, Transaction};
    use gpui::{ListOffset, px};
    fn feed(start: usize, query: &str, old: Option<&Feed>) -> Feed {
        let key = FilterKey {
            today: Default::default(),
            account: None,
            month: None,
            category: None,
            query: query.into(),
            scope: None,
        };
        let rows = (start..125)
            .map(|id| Transaction {
                id: (0, 0, id.to_string()),
                name: "Cafe".into(),
                label: "Cafe".into(),
                title: "Cafe".into(),
                category: "Dining".into(),
                route: None,
                mark: Mark::Payee,
                account: String::new(),
                date: Default::default(),
                cents: -350,
            })
            .collect();
        Feed::new(key, 1, rows, old)
    }
    #[test]
    fn full_list_preserves_anchor_on_sync_and_resets_on_filter_change() {
        let original = feed(2, "", None);
        assert_eq!(original.state.item_count(), 123);
        original.state.scroll_to(ListOffset {
            item_ix: 80,
            offset_in_item: px(12.),
        });
        let synced = feed(0, "", Some(&original));
        let top = synced.state.logical_scroll_top();
        assert_eq!(top.item_ix, 82);
        assert_eq!(top.offset_in_item, px(12.));
        let filtered = feed(0, "cafe", Some(&synced));
        assert_eq!(filtered.state.logical_scroll_top().item_ix, 0);
    }
}
