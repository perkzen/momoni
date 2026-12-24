//! Which days the cash chart shows: the last ones, all of them, or two days
//! picked in a small calendar.
use super::short;
use crate::{
    Dashboard,
    ui::{
        backdrop::menu,
        components::{Glow, PILL, row, segment, segments},
        motion::Layer,
        sidebar::SidebarHint,
        theme::Theme,
    },
};
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

/// The total at the end of each day, without gaps.
type History = [(NaiveDate, i64)];

const YEAR: usize = 365;
const WIDTH: f32 = 74.;
const DAY: f32 = 34.;
/// Six weeks under the names of the days. The months take the same room.
const PAGE: f32 = 6. * DAY + 50.;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Period {
    #[default]
    Month,
    Quarter,
    Year,
    All,
    /// Both days are included, the earlier one first.
    Between(NaiveDate, NaiveDate),
}

impl Period {
    /// The choices that differ from each other with this many known days.
    fn offered(known: usize) -> Vec<Self> {
        let mut all = vec![Self::Month, Self::Quarter];
        if known > YEAR {
            all.push(Self::Year);
        }
        if known > 90 {
            all.push(Self::All);
        }
        all
    }

    fn name(self) -> &'static str {
        match self {
            Self::Month => "30 days",
            Self::Quarter => "90 days",
            Self::Year => "1 year",
            Self::All => "All time",
            Self::Between(..) => "Custom",
        }
    }

    /// The known days of it, and how many days wide the chart is.
    pub(super) fn cut(self, history: &History) -> (&History, usize) {
        let last = |span: usize| (&history[history.len().saturating_sub(span)..], span);
        match self {
            Self::Month => last(30),
            Self::Quarter => last(90),
            Self::Year => last(YEAR),
            Self::All => last(history.len()),
            Self::Between(from, to) => {
                let start = history.partition_point(|(day, _)| *day < from);
                let end = history.partition_point(|(day, _)| *day <= to);
                let days = &history[start..end];
                (days, days.len())
            }
        }
    }

    /// What to show once other days are known, such as after hiding an account.
    pub(super) fn fit(self, history: &History) -> Self {
        let fits = match self {
            Self::Between(..) => self.cut(history).1 > 1,
            _ => Self::offered(history.len()).contains(&self),
        };
        if fits { self } else { Self::default() }
    }
}

/// The years only when they are not both this one.
fn span_name(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> String {
    if from.year() == to.year() {
        format!("{} – {}", from.format("%-d %b"), short(to, today))
    } else {
        format!("{} – {}", from.format("%-d %b %Y"), to.format("%-d %b %Y"))
    }
}

fn first_of(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.day0().into())
}

pub(super) struct Calendar {
    /// The first day of the month on show.
    month: NaiveDate,
    /// The months of a year are on show, to reach one far back.
    year: bool,
    from: Option<NaiveDate>,
    /// The day under the pointer or reached with the arrow keys.
    cursor: NaiveDate,
}

impl Calendar {
    fn new(cursor: NaiveDate) -> Self {
        Self {
            month: first_of(cursor),
            year: false,
            from: None,
            cursor,
        }
    }

    /// The first pick starts a range, the second one ends it.
    fn pick(&mut self, day: NaiveDate) -> Option<Period> {
        self.cursor = day;
        match self.from {
            // One day has no line.
            Some(from) if from != day => Some(Period::Between(from.min(day), from.max(day))),
            _ => {
                self.from = Some(day);
                None
            }
        }
    }

    fn step(&mut self, key: &str, first: NaiveDate, last: NaiveDate) -> bool {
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
pub(super) struct Picker {
    pub(super) calendar: Layer<Calendar>,
    trigger: Rc<Cell<Bounds<Pixels>>>,
}

impl Dashboard {
    fn show_period(&mut self, period: Period, animate: bool, cx: &mut Context<Self>) {
        let state = &mut self.overview;
        if state.period != period {
            state.period = period;
            state.hover = None;
            state.fresh.arrive(if animate { 0.22 } else { 0. });
        }
        state.picker.calendar.close(animate);
        cx.notify();
    }

    fn pick_day(&mut self, day: NaiveDate, cx: &mut Context<Self>) {
        let animate = self.moves();
        if let Some(calendar) = self.overview.picker.calendar.get_mut()
            && let Some(period) = calendar.pick(day)
        {
            self.show_period(period, animate, cx);
        }
        cx.notify();
    }

    pub(super) fn period_control(
        &mut self,
        history: &History,
        today: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let offered = Period::offered(history.len());
        let chosen = offered.iter().position(|p| *p == self.overview.period);
        let slider = &mut self.overview.slider;
        if let Some(i) = chosen
            && slider.to != i as f32
        {
            slider.target(i as f32, 0.);
        }
        let position = chosen.map(|_| slider.value());
        let choices = offered.into_iter().enumerate().map(|(i, period)| {
            let active = chosen == Some(i);
            let name = period.name();
            segment(t, ("range", i), name.into(), WIDTH, active)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let animate = this.moves();
                    // It has nowhere to slide from while own days are shown.
                    let time = if animate && chosen.is_some() {
                        0.19
                    } else {
                        0.
                    };
                    this.overview.slider.target(i as f32, time);
                    this.show_period(period, animate, cx);
                }))
        });
        let choices = segments(t, WIDTH, position).children(choices);
        row()
            .gap_2()
            .child(choices)
            .child(self.own_days(history[0].0, today, t, cx))
    }

    /// The button with the calendar, which also names the picked days.
    fn own_days(
        &self,
        first: NaiveDate,
        today: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let picker = &self.overview.picker;
        let open = picker.calendar.is_open();
        let name = match self.overview.period {
            Period::Between(from, to) => Some(span_name(from, to, today)),
            _ => None,
        };
        let shown = match self.overview.period {
            Period::Between(_, to) => to,
            _ => today,
        };
        let frame = picker.trigger.clone();
        let lit = open || name.is_some();
        let trigger = row()
            .id("own-days")
            .relative()
            .role(Role::Button)
            .aria_label(match &name {
                Some(name) => format!("Custom range, {name}"),
                None => "Custom range".into(),
            })
            .aria_expanded(open)
            .focusable()
            .tab_stop(true)
            .border_1()
            .border_color(rgba(0))
            .focus_visible(|r| r.border_color(rgb(t.ink)))
            .flex_shrink_0()
            .justify_center()
            .h(px(36.))
            .min_w(px(36.))
            .gap(px(7.))
            .rounded_full()
            .bg(rgb(t.ink).alpha(if lit { 0.13 } else { 0.065 }))
            .glow(rgb(t.ink).alpha(0.045), PILL)
            .active(|r| r.opacity(0.74))
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.icons.marks.symbol("Calendar", 16.))
            .when(!lit, |r| {
                r.tooltip(move |_, cx| cx.new(|_| SidebarHint("Custom range", t)).into())
            })
            .when_some(name, |r, name| r.px(px(13.)).child(name))
            .child(
                canvas(move |bounds, _, _| frame.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .on_click(cx.listener(move |this, click: &ClickEvent, _, cx| {
                let animate = this.moves();
                let calendar = &mut this.overview.picker.calendar;
                match calendar.get() {
                    Some(open) if matches!(click, ClickEvent::Keyboard(_)) => {
                        let day = open.cursor;
                        return this.pick_day(day, cx);
                    }
                    Some(_) => {
                        calendar.close(animate);
                    }
                    None => calendar.open(Calendar::new(shown), animate),
                }
                cx.notify();
            }))
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                let calendar = this.overview.picker.calendar.get_mut();
                if calendar.is_some_and(|c| c.step(&ev.keystroke.key, first, today)) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        let control = div().relative().flex_shrink_0().child(trigger);
        let Some(calendar) = picker.calendar.drawn() else {
            return control;
        };
        let progress = picker.calendar.progress();
        let panel = self
            .month_page(calendar, first, today, t, cx)
            .opacity(progress)
            .on_mouse_down_out(cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                let animate = this.moves();
                let picker = &mut this.overview.picker;
                if !open || picker.trigger.get().contains(&ev.position) {
                    return;
                }
                picker.calendar.close(animate);
                cx.stop_propagation();
                cx.notify();
            }));
        control.child(
            div()
                .absolute()
                .right_0()
                .top(px(37. + progress * 6.))
                .size(px(0.))
                .child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .snap_to_window_with_margin(px(10.))
                            .child(panel),
                    )
                    .priority(1),
                ),
        )
    }

    fn month_page(
        &self,
        calendar: &Calendar,
        first: NaiveDate,
        today: NaiveDate,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let month = calendar.month;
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
                            if let Some(calendar) = this.overview.picker.calendar.get_mut() {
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
                        if let Some(calendar) = this.overview.picker.calendar.get_mut() {
                            calendar.year = !calendar.year;
                            cx.notify();
                        }
                    })),
            )
            .child(turn("Next month", "Forward", on, cx));
        let names = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .map(|name| t.caption(name).w(px(DAY)).text_center().text_size(px(11.5)));
        let range = match (calendar.from, self.overview.period) {
            (Some(from), _) => Some((from.min(calendar.cursor), from.max(calendar.cursor))),
            (None, Period::Between(from, to)) => Some((from, to)),
            _ => None,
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
                            if let Some(calendar) = this.overview.picker.calendar.get_mut() {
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
                                if let Some(calendar) = this.overview.picker.calendar.get_mut()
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
    use super::{Calendar, Period, span_name};
    use chrono::{Days, NaiveDate};

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn known(days: u64) -> Vec<(NaiveDate, i64)> {
        let first = day("2026-12-24") - Days::new(days - 1);
        (0..days).map(|i| (first + Days::new(i), 0)).collect()
    }

    #[test]
    fn choices_never_show_the_same_days_twice() {
        use Period::*;
        assert_eq!(Period::offered(60), [Month, Quarter]);
        assert_eq!(Period::offered(269), [Month, Quarter, All]);
        assert_eq!(Period::offered(365), [Month, Quarter, All]);
        assert_eq!(Period::offered(731), [Month, Quarter, Year, All]);
    }

    #[test]
    fn a_period_is_cut_from_the_known_days() {
        let history = known(400);
        let cut = |period: Period| {
            let (days, span) = period.cut(&history);
            (days.len(), span)
        };
        assert_eq!(cut(Period::Year), (365, 365));
        assert_eq!(cut(Period::All), (400, 400));
        assert_eq!(Period::Quarter.cut(&known(20)).1, 90);
        let own = Period::Between(day("2026-03-01"), day("2026-03-31"));
        let (days, span) = own.cut(&history);
        assert_eq!((days[0].0, span), (day("2026-03-01"), 31));
        assert_eq!(days[30].0, day("2026-03-31"));
        // Other days can be known later on.
        assert_eq!(own.fit(&history), own);
        assert_eq!(own.fit(&known(100)), Period::Month);
        assert_eq!(Period::Year.fit(&known(100)), Period::Month);
        assert_eq!(own.fit(&[]), Period::Month);
    }

    #[test]
    fn two_days_make_a_range_in_either_order() {
        let mut calendar = Calendar::new(day("2026-12-24"));
        assert_eq!(calendar.pick(day("2026-06-08")), None);
        assert_eq!(
            calendar.pick(day("2026-06-08")),
            None,
            "one day has no line"
        );
        let range = Period::Between(day("2026-03-03"), day("2026-06-08"));
        assert_eq!(calendar.pick(day("2026-03-03")), Some(range));
    }

    #[test]
    fn keys_stay_within_the_known_days() {
        let (first, last) = (day("2026-01-30"), day("2026-12-24"));
        let mut calendar = Calendar::new(last);
        calendar.step("right", first, last);
        assert_eq!(calendar.cursor, last);
        calendar.step("pageup", first, last);
        assert_eq!(calendar.month, day("2026-11-01"));
        calendar.step("home", first, last);
        calendar.step("up", first, last);
        assert_eq!(
            (calendar.cursor, calendar.month),
            (first, day("2026-01-01"))
        );
        assert!(!calendar.step("a", first, last));
    }

    #[test]
    fn ranges_name_a_year_when_it_matters() {
        let name = |from, to| span_name(day(from), day(to), day("2026-12-24"));
        assert_eq!(name("2026-03-03", "2026-06-08"), "3 Mar – 8 Jun");
        assert_eq!(name("2025-03-03", "2025-06-08"), "3 Mar – 8 Jun 2025");
        assert_eq!(name("2025-12-20", "2026-01-08"), "20 Dec 2025 – 8 Jan 2026");
    }
}
