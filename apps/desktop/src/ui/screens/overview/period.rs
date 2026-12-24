//! Which days the cash chart shows: the last ones, all of them, or two days
//! picked in the calendar.
use crate::{
    Dashboard,
    ui::{
        calendar::span_name,
        components::{Glow, PILL, row, segment, segments},
        sidebar::SidebarHint,
        theme::Theme,
    },
};
use chrono::NaiveDate;
use gpui::{prelude::*, *};

/// The total at the end of each day, without gaps.
type History = [(NaiveDate, i64)];

const YEAR: usize = 365;
const WIDTH: f32 = 46.;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(in crate::ui) enum Period {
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

    /// What the switch says, and what it means.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Month => ("1M", "30 days"),
            Self::Quarter => ("3M", "90 days"),
            Self::Year => ("1Y", "1 year"),
            Self::All => ("All", "All time"),
            Self::Between(..) => ("", "Custom range"),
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

impl Dashboard {
    pub(in crate::ui) fn show_period(
        &mut self,
        period: Period,
        animate: bool,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.overview;
        if state.period != period {
            state.period = period;
            state.hover = None;
            state.fresh.arrive(if animate { 0.22 } else { 0. });
        }
        self.calendar.close(animate);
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
            let (name, label) = period.names();
            segment(t, ("range", i), label.into(), WIDTH, active)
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
        let open = self.calendar.is_open();
        let picked = match self.overview.period {
            Period::Between(from, to) => Some((from, to)),
            _ => None,
        };
        let name = picked.map(|(from, to)| span_name(from, to, today));
        let frame = self.calendar.trigger();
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
                r.tooltip(move |_, cx| cx.new(|_| SidebarHint("Custom range".into(), t)).into())
            })
            .when_some(name, |r, name| r.px(px(13.)).child(name))
            .child(
                canvas(move |bounds, _, _| frame.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .on_click(cx.listener(move |this, click: &ClickEvent, _, cx| {
                if !this.calendar_enter(click, cx) {
                    let animate = this.moves();
                    if !this.calendar.close(animate) {
                        // One day has no line.
                        this.calendar.open((first, today), picked, false, animate);
                    }
                }
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.calendar_key(ev, cx);
            }));
        let control = div().relative().flex_shrink_0().child(trigger);
        control.children(self.calendar_panel(37., t, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::Period;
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
}
