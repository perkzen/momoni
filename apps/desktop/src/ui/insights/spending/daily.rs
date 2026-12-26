use super::{Dashboard, Glow, Report, Selection, Theme, money, row};
use chrono::Datelike;
use gpui::{prelude::*, *};
use momoni_core::insights::{pretty, ranked};
use std::collections::BTreeMap;

pub(super) const HEIGHT: f32 = 308.;
/// Surface showing between the categories of a bar.
const SEAM: f32 = 1.5;

// Use whole cents so very small totals cannot produce duplicate tick labels.
// Prefer 3–5 intervals with readable multiples, e.g. €100 for a €258 peak.
pub(in crate::ui) fn scale_for(peak: i128) -> (i128, i128) {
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

pub(in crate::ui) fn tick_label(cents: i128) -> String {
    let label = money(cents);
    label.strip_suffix(".00").unwrap_or(&label).to_owned()
}

fn label_day(day: u32, first: u32, end: u32) -> bool {
    end - first < 8
        || day == first
        || day == end
        || (day.is_multiple_of(5) && day - first >= 3 && end - day >= 3)
}

/// One day's categories in the order of the whole month, so a colour keeps its
/// place from bar to bar.
fn split(day: &BTreeMap<String, i128>, order: &[(&str, i128)]) -> Vec<(String, i128)> {
    order
        .iter()
        .filter_map(|(name, _)| Some(((*name).to_owned(), *day.get(*name)?)))
        .filter(|(_, cents)| *cents > 0)
        .collect()
}

/// The first part is at the bottom. Seams come out of the parts, so the bar
/// keeps the exact height of its total.
fn stack(t: Theme, parts: &[(String, i128)], total: i128, height: f32) -> Div {
    let sizes = parts
        .iter()
        .map(|(_, cents)| height * (*cents as f64 / total as f64) as f32)
        .collect::<Vec<_>>();
    let mut top = height;
    div()
        .relative()
        .w_full()
        .max_w(px(31.))
        .h(px(height))
        .children(parts.iter().enumerate().map(|(i, (name, _))| {
            let size = sizes[i];
            top = (top - size).max(0.);
            // A sliver has no room for a seam, on either side of it.
            let above = sizes.get(i + 1).copied().unwrap_or_default();
            let seam = if size.min(above) > SEAM * 2. {
                SEAM
            } else {
                0.
            };
            let start = top + seam;
            // Every part is a window onto a bar of its colour. The corners stay
            // round even when the part at the top is thinner than they are.
            div()
                .absolute()
                .top(px(start))
                .left_0()
                .w_full()
                .h(px(size - seam))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top(px(-start))
                        .left_0()
                        .w_full()
                        .h(px(height))
                        .rounded_t(px(4.))
                        .bg(rgb(t.category(name))),
                )
        }))
}

/// The day's total and what it went to, in the order of the bar.
struct DayHint {
    title: String,
    parts: Vec<(String, i128)>,
    theme: Theme,
}

impl Render for DayHint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(t.rule))
            .shadow_md()
            .px_3()
            .py_2()
            .bg(rgb(t.raised))
            .text_color(rgb(t.ink))
            .text_size(px(13.))
            .child(self.title.clone())
            .children(self.parts.iter().rev().map(|(name, cents)| {
                row()
                    .gap_2()
                    .child(
                        div()
                            .size(px(8.))
                            .flex_shrink_0()
                            .rounded(px(2.))
                            .bg(rgb(t.category(name))),
                    )
                    .child(
                        t.caption(pretty(name).into_owned())
                            .text_size(px(13.))
                            .flex_1()
                            .pr_4(),
                    )
                    .child(money(*cents))
            }))
    }
}

pub(super) fn chart(t: Theme, data: &Report, progress: f32, cx: &mut Context<Dashboard>) -> Div {
    let summary = &data.view;
    let period = &data.key.period;
    let (first, end) = (period.month.max(period.start), period.end());
    let peak = summary.daily.values().map(|day| day.values().sum()).max();
    let (step, ticks) = scale_for(peak.unwrap_or(1));
    let ceiling = step * ticks;
    let days = end.day() - first.day() + 1;
    let order = ranked(&summary.categories);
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
        let parts = summary
            .daily
            .get(&day)
            .map_or_else(Vec::new, |spent| split(spent, &order));
        let amount = parts.iter().map(|(_, cents)| cents).sum::<i128>();
        let label = format!("{} {day}  ·  {}", first.format("%b"), money(amount));
        let fraction = amount as f32 / ceiling as f32;
        let date = first.with_day(day).unwrap();
        let show_label = label_day(day, first.day(), end.day());
        let index = (day - first.day()) as f32 / days as f32;
        let growth = ((progress - index * 0.15) / (1. - index * 0.15)).clamp(0., 1.);
        let size = (height * fraction * (0.55 + growth * 0.45)).max(2.);
        let bar = if amount > 0 {
            stack(t, &parts, amount, size)
        } else {
            div()
                .w_full()
                .max_w(px(31.))
                .h(px(size))
                .rounded_t(px(4.))
                .bg(rgb(t.rule))
        };
        let scope = Selection {
            day: Some(date),
            ..data.key.scope.clone()
        };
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
                .tooltip(move |_, cx| {
                    cx.new(|_| DayHint {
                        title: label.clone(),
                        parts: parts.clone(),
                        theme: t,
                    })
                    .into()
                })
                .when(amount > 0, |r| {
                    r.cursor_pointer()
                        .glow(rgb(t.ink).alpha(0.055), 6.)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.drill(scope.clone(), None, true, cx)
                        }))
                })
                .child(bar)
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
    use super::{label_day, scale_for, split, tick_label};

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
    fn a_day_keeps_the_order_of_the_month() {
        let day = [("Dining", 900), ("Groceries", 100), ("Travel", 0)]
            .map(|(name, cents)| (name.to_owned(), cents))
            .into();
        let month = [
            ("Groceries", 5_000),
            ("People", 4_000),
            ("Dining", 900),
            ("Travel", 0),
        ];
        let parts = split(&day, &month);
        assert_eq!(parts, [("Groceries".into(), 100), ("Dining".into(), 900)]);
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
