//! Variable-height rows keep each date heading with its payment.
use super::{
    BANKS, Dashboard, Entry, Glow, Motion, Theme, bank_name, entry_name, row, spending::Selection,
};
use crate::ui::{
    empty::{Scene, words},
    merchants::Mark,
};
use chrono::{Datelike, Days, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::{euro, merchant};
use std::collections::HashMap;

#[derive(Clone)]
pub(in crate::ui) struct Transaction {
    pub(super) title: String,
    pub(in crate::ui) id: (usize, usize, String),
    pub(in crate::ui) name: String,
    pub(in crate::ui) label: String,
    pub(in crate::ui) category: String,
    pub(in crate::ui) route: Option<(&'static str, &'static str)>,
    pub(in crate::ui) mark: Mark,
    /// The label of the account. `Dashboard::account_name` shows it.
    pub(in crate::ui) account: String,
    pub(in crate::ui) date: NaiveDate,
    pub(in crate::ui) cents: i64,
    /// The bank has not booked it. Only payments count already.
    pub(in crate::ui) pending: bool,
}

impl Transaction {
    /// The line below the name.
    pub(in crate::ui) fn kind(&self) -> String {
        match (self.pending, self.category.as_str()) {
            (false, category) => category.into(),
            // The bank does not say yet what it was for.
            (true, "Other") => "Pending".into(),
            (true, category) => format!("{category}  ·  Pending"),
        }
    }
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
            } else if merchant::is_card_payment(&e.row.title) {
                Mark::Card
            } else {
                Mark::Payee
            },
            account: e.label.into(),
            date: e.date,
            cents: e.row.cents,
            pending: !e.row.settled,
        }
    }
}

#[derive(PartialEq)]
struct FilterKey {
    today: NaiveDate,
    account: Option<(usize, usize)>,
    month: Option<NaiveDate>,
    range: Option<(NaiveDate, NaiveDate)>,
    category: Option<String>,
    query: String,
    scope: Option<Selection>,
}

/// A payment without its date.
const ROW: f32 = 68.;
/// The text of a date, and the space below it.
const DATE: f32 = 21.;
const BELOW_DATE: f32 = 4.;

/// How long the list takes to settle after a filter changed, how far a new row
/// rises, and how much later than the one above it.
const SETTLE: f32 = 0.26;
const RISE: f32 = 8.;
const STEP: f32 = 0.02;

/// How far something still is below its place, and how much of it is missing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    below: f32,
    hidden: f32,
}

impl Place {
    fn scale(self, left: f32) -> Self {
        Self {
            below: self.below * left,
            hidden: self.hidden * left,
        }
    }
    fn apply(self, d: Div) -> Div {
        if self == Self::default() {
            return d;
        }
        d.relative().top(px(self.below)).opacity(1. - self.hidden)
    }
}

/// Where a row and the date above it set off.
#[derive(Clone, Copy, Debug, Default)]
struct Start {
    row: Place,
    date: Place,
    delay: f32,
}

/// The space above the date over a row, for the first row of each day.
fn date_gap(rows: &[Transaction], n: usize) -> Option<f32> {
    match n {
        0 => Some(12.),
        _ => (rows[n - 1].date != rows[n].date).then_some(24.),
    }
}

/// Rows and dates that were in view glide from where they are right now. The
/// others fade in. `view` is the height of the list.
fn starts(old: &Feed, rows: &[Transaction], view: f32) -> Vec<Start> {
    let (mut seen, mut dates) = (HashMap::new(), HashMap::new());
    let top = old.state.logical_scroll_top();
    let mut y = -f32::from(top.offset_in_item);
    for (n, row) in old.rows.iter().enumerate().skip(top.item_ix) {
        if y >= view {
            break;
        }
        let now = old.now(n);
        if let Some(gap) = date_gap(&old.rows, n) {
            dates.insert(row.date, (y + gap + now.date.below, now.date.hidden));
            y += gap + DATE + BELOW_DATE;
        }
        seen.insert(&row.id, (y + now.row.below, now.row.hidden));
        y += ROW;
    }
    let glide = |from: Option<&(f32, f32)>, to: f32| {
        from.map(|(y, hidden)| Place {
            below: y - to,
            hidden: *hidden,
        })
    };
    let mut starts = vec![];
    let (mut y, mut delay, mut rise) = (0., 0., RISE);
    for (n, row) in rows.iter().enumerate() {
        if y >= view {
            break;
        }
        let date_at = date_gap(rows, n).map(|gap| y + gap);
        if let Some(at) = date_at {
            y = at + DATE + BELOW_DATE;
        }
        let place = glide(seen.get(&row.id), y);
        match place {
            // New rows below it come up with it, so they never cross.
            Some(place) => rise = place.below.max(RISE),
            None => delay = (delay + STEP).min(5. * STEP),
        }
        let place = place.unwrap_or(Place {
            below: rise,
            hidden: 1.,
        });
        let date = date_at.and_then(|at| glide(dates.get(&row.date), at));
        starts.push(Start {
            row: place,
            date: date.unwrap_or(Place {
                hidden: 1.,
                ..place
            }),
            delay: if place.hidden > 0. { delay } else { 0. },
        });
        y += ROW;
    }
    starts
}

pub(super) struct Feed {
    key: FilterKey,
    revision: u64,
    rows: Vec<Transaction>,
    state: ListState,
    /// For the rows in view, after a filter changed.
    starts: Vec<Start>,
    /// How much of the way from there is left.
    left: Motion,
}

impl Feed {
    fn new(key: FilterKey, revision: u64, rows: Vec<Transaction>, old: Option<&Self>) -> Self {
        let state = ListState::new(rows.len(), ListAlignment::Top, px(240.))
            .with_uniform_item_height(px(ROW));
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
            starts: vec![],
            left: Motion::default(),
        }
    }

    /// Come in from what `old` shows right now.
    fn follow(&mut self, old: &Self) {
        if self.rows.is_empty() && old.rows.is_empty() {
            self.left = old.left;
            return;
        }
        let view = old.state.viewport_bounds().size.height;
        // Without rows there was no list to measure. This fills any window.
        let view = if old.rows.is_empty() {
            1600.
        } else {
            view.into()
        };
        self.starts = starts(old, &self.rows, view);
        self.left.arrive(SETTLE);
    }

    pub(super) fn moves(&self) -> bool {
        self.left.running()
    }

    fn now(&self, n: usize) -> Start {
        let start = self.starts.get(n).copied().unwrap_or_default();
        let left = self.left.late(start.delay);
        Start {
            row: start.row.scale(left),
            date: start.date.scale(left),
            delay: 0.,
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let f = &self.filters;
        let key = FilterKey {
            today,
            account: f.account,
            month: f.month,
            range: f.range,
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
            let old = f.feed.as_ref();
            let mut feed = Feed::new(key, revision, rows, old);
            if let Some(old) = old.filter(|old| old.key != feed.key) {
                // Typing is no shortcut here: the rows show what it does.
                let typed = old.key.query != feed.key.query;
                let animate = self.moves() || typed && !self.reduced;
                if animate && !self.arrival.running() {
                    feed.follow(old);
                }
            }
            self.filters.feed = Some(feed);
        }
        let f = &mut self.filters;
        let feed = f.feed.as_mut().expect("prepared transaction list");
        // It can set off after this frame was checked.
        if feed.moves() {
            window.request_animation_frame();
        }
        if std::mem::take(&mut f.reveal)
            && let Some(editor) = f.edit.get()
            && let Some(item_ix) = feed.rows.iter().position(|row| row.id == editor.payment.id)
        {
            feed.state.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
        }
        let page = div().flex_1().min_h_0().mt_2().w_full();
        if feed.rows.is_empty() {
            let left = feed.left.value();
            let room = window.viewport_size().height >= px(620.);
            return page
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(self.no_transactions(room, t, cx).opacity(1. - left));
        }
        let rows = list(
            feed.state.clone(),
            cx.processor(move |this, n, _, cx| this.transaction_row(n, t, cx).into_any()),
        );
        page.child(rows.size_full())
    }

    /// Says why the list is empty. The picture needs some room.
    fn no_transactions(&self, room: bool, t: Theme, cx: &mut Context<Self>) -> Div {
        let f = &self.filters;
        let query = f.search.as_ref().map(|field| field.read(cx).text().trim());
        let query = query.filter(|text| !text.is_empty());
        let filtered = f.account.is_some()
            || f.month.is_some()
            || f.range.is_some()
            || f.category.is_some()
            || f.spending.selection.is_some();
        let (scene, title, detail) = match query {
            Some(text) => {
                let mut short: String = text.chars().take(24).collect();
                if short.len() < text.len() {
                    short.push('…');
                }
                let detail = if filtered {
                    "There may be some outside your filters."
                } else {
                    "Try a shop, a category or an amount."
                };
                (Scene::Search, format!("No results for “{short}”"), detail)
            }
            None if filtered => (
                Scene::Search,
                "Nothing matches your filters".into(),
                "Try another period, account or category.",
            ),
            None => (
                Scene::Payments,
                "No payments yet".into(),
                "They show up here once your bank has some.",
            ),
        };
        let action = match (query.is_some(), filtered) {
            (_, true) => Some("Clear filters"),
            (true, false) => Some("Clear search"),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .px_4()
            .when(room, |d| d.child(self.scene(scene, t).mb(px(26.))))
            .child(words(title, detail, t))
            .children(action.map(|label| {
                t.button("clear-filters", false)
                    .mt_5()
                    .aria_label(label)
                    .child(label)
                    .on_click(cx.listener(|this, _, _, cx| this.open_transactions(None, cx)))
            }))
    }

    fn transaction_row(&self, n: usize, t: Theme, cx: &mut Context<Self>) -> Div {
        let feed = self.filters.feed.as_ref().expect("active transaction list");
        let e = &feed.rows[n];
        let today = feed.key.today;
        let payment = e.clone();
        let account = self.account_name(e.id.0, &e.account);
        let now = feed.now(n);
        let mut page = div().w_full();
        if let Some(gap) = date_gap(&feed.rows, n) {
            let day = if e.date == today {
                "Today".into()
            } else if e.date == today - Days::new(1) {
                "Yesterday".into()
            } else {
                let this_year = e.date.year() == today.year();
                let format = if this_year { "%A, %-d %B" } else { "%-d %B %Y" };
                e.date.format(format).to_string()
            };
            page = page.child(
                now.date.apply(
                    t.caption(day)
                        .mt(px(gap))
                        .px_2()
                        .h(px(DATE))
                        .mb(px(BELOW_DATE))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM),
                ),
            );
        }
        let credit = e.cents > 0;
        let amount = if credit {
            format!("+{}", euro(e.cents))
        } else {
            euro(e.cents)
        };
        let entry = now.row.apply(row());
        page = page.child(
            entry
                .id(("entry", n))
                .h(px(ROW))
                .px_2()
                .gap_4()
                .rounded(px(10.))
                .cursor_pointer()
                .glow(rgb(t.ink).alpha(0.055), 10.)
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
                        .child(t.caption(e.kind()).mt(px(2.)).text_size(px(13.))),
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
                                    r.text_color(rgb(t.gain()))
                                })
                                .when(e.pending, |r| r.text_color(rgb(t.muted)))
                                .child(amount),
                        )
                        .child(t.caption(account).text_size(px(13.)).mt(px(2.))),
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    w.blur(cx);
                    this.filters.menu.close(false);
                    this.open_category(payment.clone(), this.moves());
                    cx.notify()
                })),
        );

        page
    }
}

#[cfg(test)]
mod tests {
    use super::{DATE, Feed, FilterKey, Mark, Place, RISE, ROW, Transaction, starts};
    use gpui::{ListOffset, px};
    fn feed(start: usize, query: &str, old: Option<&Feed>) -> Feed {
        let key = FilterKey {
            today: Default::default(),
            account: None,
            month: None,
            range: None,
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
                pending: false,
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

    #[test]
    fn rows_that_stay_glide_and_new_ones_fade_in() {
        let old = feed(0, "", None);
        // Rows 3, 4 and 5 are left. The first two of them were in view.
        let mut new = feed(3, "cafe", Some(&old));
        let view = 5. * ROW;
        let from = starts(&old, &new.rows, view);
        let glide = |rows: f32, hidden| Place {
            below: rows * ROW,
            hidden,
        };
        assert_eq!(from[0].row, glide(3., 0.));
        assert_eq!(from[1].row, glide(3., 0.));
        assert_eq!(from[2].row, glide(3., 1.), "comes up with the others");
        assert_eq!(from[0].date, Place::default(), "the same day stays still");
        assert!(from[2].delay > 0. && from[0].delay == 0.);

        // The next letter goes on from where the rows are, without a jump.
        new.starts = from;
        new.left.target(1., 0.);
        let next = starts(&new, &new.rows, view);
        assert_eq!(next[0].row, glide(3., 0.));
        assert_eq!(next[2].row, glide(3., 1.));

        // Nothing stayed, so everything rises a little.
        let empty = Feed::new(new.key, 1, vec![], None);
        let fresh = starts(&empty, &old.rows, 3. * ROW + DATE);
        assert!(
            fresh
                .iter()
                .all(|s| s.row.below == RISE && s.row.hidden == 1.)
        );
        assert!(fresh[1].delay > fresh[0].delay);
    }
}
