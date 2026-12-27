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

const WIDTH: f32 = 46.;
pub(in crate::ui) use momoni_services::view::ChartPeriod as Period;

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
