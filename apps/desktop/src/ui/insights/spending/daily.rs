use super::{ChartHint, Dashboard, NaiveDate, Selection, Summary, Theme, money, row};
use chrono::Datelike;
use gpui::{prelude::*, *};

pub(super) const HEIGHT: f32 = 308.;

// Use whole cents so very small totals cannot produce duplicate tick labels.
// Prefer 3–5 intervals with readable multiples, e.g. €100 for a €258 peak.
fn scale_for(peak: i128) -> (i128, i128) {
    let peak = peak.max(1);
    let minimum = (peak + 4) / 5;
    let base = 10_i128.pow(minimum.ilog10());
    let step = [1, 2, 5, 10]
        .into_iter()
        .map(|n| n * base)
        .find(|step| *step >= minimum)
        .unwrap();
    (step, (peak + step - 1) / step)
}

fn tick_label(cents: i128) -> String {
    if cents % 100 == 0 {
        format!("€{}", cents / 100)
    } else {
        money(cents)
    }
}

fn label_day(day: u32, first: u32, end: u32) -> bool {
    end - first < 8
        || day == first
        || day == end
        || (day.is_multiple_of(5) && day - first >= 3 && end - day >= 3)
}

pub(super) fn chart(
    t: Theme,
    summary: &Summary,
    first: NaiveDate,
    end: NaiveDate,
    progress: f32,
    cx: &mut Context<Dashboard>,
) -> Div {
    let (step, ticks) = scale_for(summary.daily.values().copied().max().unwrap_or(1));
    let ceiling = step * ticks;
    let month = first.with_day(1).unwrap();
    let days = end.day() - first.day() + 1;
    let light = t.paper == 0xffffff;
    let color = rgb(if light { 0x5169df } else { 0xa999ff });
    let accent = rgb(if light { 0x688dfc } else { 0x69bbff });
    let height = HEIGHT - 54.;
    let mut plot = div().relative().flex_1().min_w_0().flex().h(px(height));
    let mut scale = div().relative().h(px(height)).mr_3().w(px(62.));
    for tick in 0..=ticks {
        let y = px(height * (1. - tick as f32 / ticks as f32));
        plot = plot.child(
            div()
                .absolute()
                .top(y)
                .w_full()
                .h(px(1.))
                .bg(rgb(t.ink).alpha(0.08)),
        );
        let label = tick_label(step * tick);
        scale = scale.child(
            t.caption(label)
                .text_size(px(12.))
                .absolute()
                .top(y - px(9.))
                .right_0(),
        );
    }
    for day in first.day()..=end.day() {
        let amount = summary.daily.get(&day).copied().unwrap_or_default();
        let label = format!("{} {day}  ·  {}", first.format("%b"), money(amount));
        let fraction = amount as f32 / ceiling as f32;
        let date = first.with_day(day).unwrap();
        let show_label = label_day(day, first.day(), end.day());
        let index = (day - first.day()) as f32 / days as f32;
        let growth = ((progress - index * 0.15) / (1. - index * 0.15)).clamp(0., 1.);
        plot = plot.child(
            div()
                .id(("day", day as usize))
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_end()
                .justify_center()
                .px(px(2.))
                .rounded(px(6.))
                .aria_label(label.clone())
                .tooltip(move |_, cx| cx.new(|_| ChartHint(label.clone(), t)).into())
                .when(amount > 0, |r| {
                    r.cursor_pointer()
                        .hover(|r| r.bg(rgb(t.ink).alpha(0.055)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show_spending(
                                month,
                                Selection {
                                    day: Some(date),
                                    ..Default::default()
                                },
                                cx,
                            )
                        }))
                })
                .child(
                    div()
                        .w_full()
                        .max_w(px(31.))
                        .h(px((height * fraction * (0.55 + growth * 0.45)).max(2.)))
                        .rounded(px(5.))
                        .bg(rgb(t.rule))
                        .when(amount > 0, |r| {
                            r.bg(linear_gradient(
                                180.,
                                linear_color_stop(accent, 0.),
                                linear_color_stop(color.alpha(0.65), 1.),
                            ))
                        }),
                )
                .when(show_label, |r| {
                    r.child(
                        t.caption(day.to_string())
                            .absolute()
                            .top(px(height + 10.))
                            .text_size(px(12.)),
                    )
                }),
        );
    }
    row()
        .w_full()
        .h(px(HEIGHT))
        .pb(px(16.))
        .child(scale)
        .child(plot)
}

#[cfg(test)]
mod tests {
    use super::{label_day, scale_for, tick_label};

    #[test]
    fn scale_encloses_the_peak_and_uses_distinct_labels() {
        for peak in [
            1,
            7,
            45,
            99,
            123,
            508,
            2_500,
            25_750,
            600_000,
            i128::from(i64::MAX),
        ] {
            let (step, ticks) = scale_for(peak);
            assert!((1..=5).contains(&ticks));
            assert!(step * ticks >= peak && step * (ticks - 1) < peak);
            for tick in 1..=ticks {
                assert_ne!(tick_label(step * tick), tick_label(step * (tick - 1)));
            }
        }
        assert_eq!(scale_for(25_750), (10_000, 3));
        assert_eq!(tick_label(100), "€1");
        assert_eq!(tick_label(50), "€0.50");
    }

    #[test]
    fn dates_keep_the_endpoints_of_a_partial_month() {
        let labels = (12..=31)
            .filter(|day| label_day(*day, 12, 31))
            .collect::<Vec<_>>();
        assert_eq!(labels, [12, 15, 20, 25, 31]);
        assert!(label_day(1, 1, 1));
    }
}
