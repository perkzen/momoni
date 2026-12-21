//! Total cash over time. Days are straight segments between end-of-day totals.
use super::Overview;
use crate::{
    Dashboard,
    ui::{
        components::row,
        insights::{scale_for, tick_label},
        theme::Theme,
    },
};
use chrono::NaiveDate;
use gpui::{prelude::*, *};

const HEIGHT: f32 = 176.;
const AXIS: f32 = 30.;
const DATES: usize = 5;

/// Readable bounds around the line: the floor, the step and the step count.
/// The floor is not zero, so the axis always carries its labels.
fn scale(days: &[(NaiveDate, i64)]) -> (i128, i128, i128) {
    let values = || days.iter().map(|(_, cents)| i128::from(*cents));
    let low = values().min().unwrap_or(0);
    let high = values().max().unwrap_or(0);
    let span = (high - low).max(100);
    let (step, _) = scale_for(span * 5 / 3);
    let floor = low.div_euclid(step) * step;
    let count = (high - floor + step - 1).div_euclid(step).max(1);
    (floor, step, count)
}

fn nearest(x: f32, width: f32, count: usize) -> usize {
    let last = count.saturating_sub(1);
    ((x / width.max(1.)).clamp(0., 1.) * last as f32).round() as usize
}

pub(super) fn chart(
    state: &Overview,
    days: &[(NaiveDate, i64)],
    t: Theme,
    cx: &mut Context<Dashboard>,
) -> Div {
    let (floor, step, count) = scale(days);
    let color = rgb(t.accent());
    let strength = if t.light() { 0.28 } else { 0.34 };
    let last = days.len() - 1;
    let spots = days
        .iter()
        .enumerate()
        .map(|(i, (_, cents))| {
            let up = (i128::from(*cents) - floor) as f32 / (step * count) as f32;
            (i as f32 / last as f32, HEIGHT * (1. - up))
        })
        .collect::<Vec<_>>();
    let mut plot = div()
        .id("balance-chart")
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(HEIGHT + AXIS));
    let mut labels = div()
        .relative()
        .flex_shrink_0()
        .w(px(58.))
        .h(px(HEIGHT + AXIS));
    for tick in 0..=count {
        let y = HEIGHT * (1. - tick as f32 / count as f32);
        plot = plot.child(
            div()
                .absolute()
                .top(px(y))
                .w_full()
                .h(px(1.))
                .bg(rgb(t.ink).alpha(0.06)),
        );
        labels = labels.child(
            t.caption(tick_label(floor + step * tick))
                .text_size(px(12.))
                .absolute()
                .top(px(y - 9.))
                .left_0(),
        );
    }
    let dates = DATES.min(days.len());
    for n in 0..dates {
        let index = n * last / (dates - 1);
        let label = t
            .caption(days[index].0.format("%-d %b").to_string())
            .text_size(px(12.))
            .w(px(60.));
        let label = match n {
            0 => label,
            n if n == dates - 1 => label.ml(px(-60.)).text_right(),
            _ => label.ml(px(-30.)).text_center(),
        };
        plot = plot.child(
            div()
                .absolute()
                .top(px(HEIGHT + 12.))
                .left(relative(spots[index].0))
                .child(label),
        );
    }
    let line = spots.clone();
    let bounds = state.bounds.clone();
    plot = plot.child(
        canvas(
            move |b, _, _| bounds.set(b),
            move |bounds, _, window, _| {
                let at = |(x, y): (f32, f32)| {
                    point(bounds.left() + bounds.size.width * x, bounds.top() + px(y))
                };
                let mut wash = PathBuilder::fill();
                let mut path = PathBuilder::stroke(px(2.));
                wash.move_to(at((0., HEIGHT)));
                for (i, &spot) in line.iter().enumerate() {
                    wash.line_to(at(spot));
                    if i == 0 {
                        path.move_to(at(spot));
                    } else {
                        path.line_to(at(spot));
                    }
                }
                wash.line_to(at((1., HEIGHT)));
                wash.close();
                if let Ok(wash) = wash.build() {
                    // Strongest at the line and gone by the baseline.
                    window.paint_path(
                        wash,
                        linear_gradient(
                            180.,
                            linear_color_stop(color.alpha(strength), 0.),
                            linear_color_stop(color.alpha(0.), 1.),
                        ),
                    );
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(HEIGHT)),
    );
    let hover = state.hover.filter(|i| *i <= last);
    let (x, y) = spots[hover.unwrap_or(last)];
    if hover.is_some() {
        plot = plot.child(
            div()
                .absolute()
                .top_0()
                .left(relative(x))
                .w(px(1.))
                .h(px(HEIGHT))
                .bg(rgb(t.ink).alpha(0.22)),
        );
    }
    plot = plot.child(
        div()
            .absolute()
            .left(relative(x))
            .top(px(y - 5.))
            .ml(px(-5.))
            .size(px(10.))
            .rounded_full()
            .bg(color)
            .border_2()
            .border_color(rgb(t.rail)),
    );
    let bounds = state.bounds.clone();
    let count = days.len();
    let plot = plot
        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
            let area = bounds.get();
            let x = f32::from(ev.position.x - area.left());
            this.hover_day(Some(nearest(x, f32::from(area.size.width), count)), cx);
        }))
        .on_hover(cx.listener(|this, over: &bool, _, cx| {
            if !over {
                this.hover_day(None, cx);
            }
        }));
    row().w_full().gap_3().child(labels).child(plot)
}

impl Dashboard {
    fn hover_day(&mut self, day: Option<usize>, cx: &mut Context<Self>) {
        if self.overview.hover != day {
            self.overview.hover = day;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{nearest, scale};
    use chrono::NaiveDate;

    #[test]
    fn scale_encloses_every_balance() {
        for values in [
            vec![0, 0],
            vec![123_456, 123_456],
            vec![-4_200, 9_900],
            vec![250_000, 612_345, 401_000],
            vec![-90_000, -10_000],
        ] {
            let days = values
                .iter()
                .map(|cents| (NaiveDate::default(), *cents))
                .collect::<Vec<_>>();
            let (floor, step, count) = scale(&days);
            assert!((1..=5).contains(&count), "{values:?}");
            for cents in values {
                assert!((floor..=floor + step * count).contains(&i128::from(cents)));
            }
        }
    }

    #[test]
    fn pointer_snaps_to_the_closest_day() {
        assert_eq!(nearest(-4., 290., 30), 0);
        assert_eq!(nearest(14., 290., 30), 1);
        assert_eq!(nearest(400., 290., 30), 29);
        assert_eq!(nearest(5., 0., 1), 0);
    }
}
