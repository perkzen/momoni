//! A small calendar to pick the first and the last day of something.
use super::{
    backdrop::menu,
    components::{Glow, PILL, row},
    motion::Layer,
    screens::overview::{Period, short},
    theme::Theme,
};
use crate::{Dashboard, ui::Page};
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

const DAY: f32 = 34.;
/// Six weeks under the names of the days. The months take the same room.
const PAGE: f32 = 6. * DAY + 50.;

type Range = (NaiveDate, NaiveDate);

/// The years only when they are not both this one.
pub(super) fn span_name(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> String {
    if from == to {
        return short(to, today);
    }
    if from.year() == to.year() {
        format!("{} – {}", from.format("%-d %b"), short(to, today))
    } else {
        format!("{} – {}", from.format("%-d %b %Y"), to.format("%-d %b %Y"))
    }
}

fn first_of(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.day0().into())
}

struct Calendar {
    known: Range,
    picked: Option<Range>,
    single: bool,
    /// The first day of the month on show.
    month: NaiveDate,
    /// The months of a year are on show, to reach one far back.
    year: bool,
    from: Option<NaiveDate>,
    /// The day under the pointer or reached with the arrow keys.
    cursor: NaiveDate,
}

impl Calendar {
    fn new(known: Range, picked: Option<Range>, single: bool) -> Self {
        let cursor = picked.map_or(known.1, |(_, to)| to.clamp(known.0, known.1));
        Self {
            known,
            picked,
            single,
            month: first_of(cursor),
            year: false,
            from: None,
            cursor,
        }
    }

    /// The first pick starts a range, the second one ends it.
    fn pick(&mut self, day: NaiveDate) -> Option<Range> {
        self.cursor = day;
        match self.from {
            Some(from) if from != day || self.single => Some((from.min(day), from.max(day))),
            _ => {
                self.from = Some(day);
                None
            }
        }
    }

    fn step(&mut self, key: &str) -> bool {
        let (first, last) = self.known;
        let day = self.cursor;
        let to = match key {
            "left" => day - Days::new(1),
            "right" => day + Days::new(1),
            "up" => day - Days::new(7),
            "down" => day + Days::new(7),
            "pageup" => day - Months::new(1),
            "pagedown" => day + Months::new(1),
            "home" => first,
            "end" => last,
            _ => return false,
        };
        self.cursor = to.clamp(first, last);
        self.month = first_of(self.cursor);
        self.year = false;
        true
    }
}

#[derive(Default)]
pub(crate) struct Picker {
    layer: Layer<Calendar>,
    /// The button that opened it, when a click on it has to close it again.
    trigger: Rc<Cell<Bounds<Pixels>>>,
}

impl Picker {
    pub(super) fn trigger(&self) -> Rc<Cell<Bounds<Pixels>>> {
        self.trigger.clone()
    }
    pub(super) fn is_open(&self) -> bool {
        self.layer.is_open()
    }
    /// Asked every frame, because it also removes a calendar that has faded out.
    pub(super) fn moves(&mut self) -> bool {
        self.layer.moves()
    }
    /// False when it was not open.
    pub(super) fn close(&mut self, animate: bool) -> bool {
        self.layer.close(animate)
    }
    /// `known` are the first and the last day that can be picked. With `single`
    /// one day may be both ends.
    pub(super) fn open(
        &mut self,
        known: Range,
        picked: Option<Range>,
        single: bool,
        animate: bool,
    ) {
        self.trigger.set(Bounds::default());
        self.layer
            .open(Calendar::new(known, picked, single), animate);
    }
}

impl Dashboard {
    fn pick_day(&mut self, day: NaiveDate, cx: &mut Context<Self>) {
        let animate = self.moves();
        if let Some(calendar) = self.calendar.layer.get_mut()
            && let Some((from, to)) = calendar.pick(day)
        {
            match self.page {
                Page::Overview => self.show_period(Period::Between(from, to), animate, cx),
                _ => self.filters.show_range((from, to)),
            }
            self.calendar.close(animate);
        }
        cx.notify();
    }

    /// Enter on the button picks the day the arrow keys went to.
    pub(super) fn calendar_enter(&mut self, click: &ClickEvent, cx: &mut Context<Self>) -> bool {
        let day = self.calendar.layer.get().map(|calendar| calendar.cursor);
        match day {
            Some(day) if matches!(click, ClickEvent::Keyboard(_)) => {
                self.pick_day(day, cx);
                true
            }
            _ => false,
        }
    }

    pub(super) fn calendar_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let calendar = self.calendar.layer.get_mut();
        let used = calendar.is_some_and(|c| c.step(&ev.keystroke.key));
        if used {
            cx.stop_propagation();
            cx.notify();
        }
        used
    }

    /// Hangs `below` the top of the control it is put into.
    pub(super) fn calendar_panel(
        &self,
        below: f32,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let calendar = self.calendar.layer.drawn()?;
        let open = self.calendar.is_open();
        let progress = self.calendar.layer.progress();
        let panel = self
            .month_page(calendar, calendar.picked, t, cx)
            .opacity(progress)
            .on_mouse_down_out(cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                let animate = this.moves();
                if !open || this.calendar.trigger.get().contains(&ev.position) {
                    return;
                }
                this.calendar.close(animate);
                cx.stop_propagation();
                cx.notify();
            }));
        let anchor = anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(10.))
            .child(panel);
        Some(
            div()
                .absolute()
                .right_0()
                .top(px(below + progress * 6.))
                .size(px(0.))
                .child(deferred(anchor).priority(1)),
        )
    }

    fn month_page(
        &self,
        calendar: &Calendar,
        picked: Option<(NaiveDate, NaiveDate)>,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let month = calendar.month;
        let (first, today) = calendar.known;
        let turn = |name: &'static str, icon: &str, to: NaiveDate, cx: &mut Context<Self>| {
            let able = to >= first_of(first) && to <= today;
            let name = if calendar.year {
                name.replace("month", "year")
            } else {
                name.to_owned()
            };
            row()
                .id(SharedString::from(name.clone()))
                .role(Role::Button)
                .aria_label(name)
                .size(px(30.))
                .justify_center()
                .rounded_full()
                .child(self.icons.marks.symbol(icon, 16.))
                .when(!able, |r| r.opacity(0.25))
                .when(able, |r| {
                    r.cursor_pointer()
                        .glow(rgb(t.ink).alpha(0.08), PILL)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(calendar) = this.calendar.layer.get_mut() {
                                calendar.month = to;
                                cx.notify();
                            }
                        }))
                })
        };
        let (back, on) = if calendar.year {
            // December of the year before, and January of the next one.
            let january = month - Months::new(month.month0());
            (january - Months::new(1), january + Months::new(12))
        } else {
            (month - Months::new(1), month + Months::new(1))
        };
        let title = month.format(if calendar.year { "%Y" } else { "%B %Y" });
        let head = row()
            .justify_between()
            .child(turn("Previous month", "Back", back, cx))
            .child(
                row()
                    .id("calendar-title")
                    .role(Role::Button)
                    .aria_label("Choose a month")
                    .h(px(30.))
                    .px_3()
                    .gap(px(5.))
                    .rounded_full()
                    .cursor_pointer()
                    .glow(rgb(t.ink).alpha(0.08), PILL)
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_string())
                    .child(self.icons.marks.symbol(
                        if calendar.year {
                            "ChevronUp"
                        } else {
                            "Chevron"
                        },
                        13.,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(calendar) = this.calendar.layer.get_mut() {
                            calendar.year = !calendar.year;
                            cx.notify();
                        }
                    })),
            )
            .child(turn("Next month", "Forward", on, cx));
        let names = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .map(|name| t.caption(name).w(px(DAY)).text_center().text_size(px(11.5)));
        let range = match calendar.from {
            Some(from) => Some((from.min(calendar.cursor), from.max(calendar.cursor))),
            None => picked,
        };
        let top = month - Days::new(month.weekday().num_days_from_monday().into());
        // Always six weeks, so the panel keeps its height.
        let weeks = (0..6).map(|week| {
            row().children((0..7).map(|day| {
                let day = top + Days::new(week * 7 + day);
                self.day_cell(day, month, first, today, range, calendar.cursor, t, cx)
            }))
        });
        let days = div()
            .child(row().mt_2().mb_1().children(names))
            .child(div().flex().flex_col().gap(px(2.)).children(weeks));
        let page = if calendar.year {
            self.year_page(month, first, today, t, cx)
        } else {
            days
        };
        let hint = if calendar.from.is_some() {
            "Choose the last day"
        } else {
            "Choose the first day"
        };
        menu(t, 16.)
            .id("calendar")
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .p(px(12.))
            .child(head)
            .child(page.w(px(7. * DAY)).h(px(PAGE)))
            .child(t.caption(hint).text_size(px(12.)).text_center().mt_2())
    }

    fn year_page(
        &self,
        month: NaiveDate,
        first: NaiveDate,
        today: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let january = month - Months::new(month.month0());
        let cell = |n: u32| {
            let at = january + Months::new(n);
            let able = (first_of(first)..=today).contains(&at);
            row()
                .id(("month", n as usize))
                .role(Role::Button)
                .aria_label(at.format("%B %Y").to_string())
                .flex_1()
                .h(px(48.))
                .justify_center()
                .rounded(px(12.))
                .text_size(px(13.))
                .child(at.format("%b").to_string())
                .when(at == month, |d| {
                    d.bg(rgb(t.ink).alpha(0.12))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!able, |d| d.opacity(0.28))
                .when(able, |d| {
                    d.cursor_pointer()
                        .glow(rgb(t.ink).alpha(0.08), 12.)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(calendar) = this.calendar.layer.get_mut() {
                                calendar.month = at;
                                calendar.year = false;
                                cx.notify();
                            }
                        }))
                })
        };
        let rows = (0..4).map(|line| row().children((0..3).map(|n| cell(line * 3 + n))));
        div()
            .flex()
            .flex_col()
            .justify_center()
            .gap_2()
            .children(rows)
    }

    #[allow(clippy::too_many_arguments)]
    fn day_cell(
        &self,
        day: NaiveDate,
        month: NaiveDate,
        first: NaiveDate,
        today: NaiveDate,
        range: Option<(NaiveDate, NaiveDate)>,
        cursor: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if first_of(day) != month {
            return div().size(px(DAY)).into_any_element();
        }
        let able = (first..=today).contains(&day);
        let end = range.is_some_and(|(from, to)| day == from || day == to);
        let band = range.filter(|(from, to)| from != to && (*from..=*to).contains(&day));
        div()
            .relative()
            .size(px(DAY))
            // One band behind the days, which starts and stops under the ends.
            .when_some(band, |d, (from, to)| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .left(px(if day == from { DAY / 2. } else { 0. }))
                        .right(px(if day == to { DAY / 2. } else { 0. }))
                        .bg(rgb(t.ink).alpha(0.09)),
                )
            })
            .child(
                row()
                    .id(("day", day.num_days_from_ce() as usize))
                    .relative()
                    .role(Role::Button)
                    .aria_label(day.format("%-d %B %Y").to_string())
                    .aria_selected(end)
                    .size_full()
                    .justify_center()
                    .rounded_full()
                    .text_size(px(13.))
                    .when(end, |d| {
                        d.bg(rgb(t.ink))
                            .text_color(rgb(t.paper))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!end && able && day == cursor, |d| {
                        d.bg(rgb(t.ink).alpha(0.12))
                    })
                    .when(!able, |d| d.opacity(0.28))
                    .child(day.day().to_string())
                    .when(able, |d| {
                        d.cursor_pointer()
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                if let Some(calendar) = this.calendar.layer.get_mut()
                                    && calendar.cursor != day
                                {
                                    calendar.cursor = day;
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| this.pick_day(day, cx)))
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Calendar, span_name};
    use chrono::NaiveDate;

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn two_days_make_a_range_in_either_order() {
        let known = (day("2025-01-01"), day("2026-12-24"));
        let june = day("2026-06-08");
        let mut calendar = Calendar::new(known, None, false);
        assert_eq!(calendar.pick(june), None);
        assert_eq!(calendar.pick(june), None, "one day has no line");
        let range = (day("2026-03-03"), june);
        assert_eq!(calendar.pick(range.0), Some(range));
        // A list can show one day.
        let mut calendar = Calendar::new(known, Some(range), true);
        assert_eq!(calendar.month, day("2026-06-01"));
        assert_eq!(calendar.pick(june), None);
        assert_eq!(calendar.pick(june), Some((june, june)));
    }

    #[test]
    fn keys_stay_within_the_known_days() {
        let (first, last) = (day("2026-01-30"), day("2026-12-24"));
        let mut calendar = Calendar::new((first, last), None, false);
        calendar.step("right");
        assert_eq!(calendar.cursor, last);
        calendar.step("pageup");
        assert_eq!(calendar.month, day("2026-11-01"));
        calendar.step("home");
        calendar.step("up");
        assert_eq!(
            (calendar.cursor, calendar.month),
            (first, day("2026-01-01"))
        );
        assert!(!calendar.step("a"));
    }

    #[test]
    fn ranges_name_a_year_when_it_matters() {
        let name = |from, to| span_name(day(from), day(to), day("2026-12-24"));
        assert_eq!(name("2026-03-03", "2026-06-08"), "3 Mar – 8 Jun");
        assert_eq!(name("2026-03-03", "2026-03-03"), "3 Mar");
        assert_eq!(name("2025-03-03", "2025-06-08"), "3 Mar – 8 Jun 2025");
        assert_eq!(name("2025-12-20", "2026-01-08"), "20 Dec 2025 – 8 Jan 2026");
    }
}
