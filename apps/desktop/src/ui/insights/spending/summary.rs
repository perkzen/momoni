//! The month in one card: what came in, what went out and what is left.
use super::{Dashboard, Theme, feature_card, figure, money, row};
use crate::ui::Motion;
use gpui::{prelude::*, *};
use momoni_core::insights::Summary;
use std::{cell::Cell, f32::consts::PI, rc::Rc};

const EDGE: f32 = 172.;
const TICKS: usize = 55;
/// The dial leaves a quarter of the circle open at the bottom.
const SWEEP: f32 = 1.5 * PI;
const START: f32 = 0.75 * PI;
const GAP: f32 = 16.;

#[derive(Default)]
pub(super) struct Lead {
    hover: Option<Part>,
    /// How much of the dial is lit.
    dial: Motion,
    fresh: bool,
    /// One on the whole month, zero inside a part of the chart.
    shown: Motion,
    height: Rc<Cell<f32>>,
}

impl Lead {
    pub(super) fn running(&self) -> bool {
        self.dial.running() || self.shown.running()
    }

    pub(super) fn clear_hover(&mut self) {
        self.hover = None;
    }

    /// The page opens: light the dial from zero.
    pub(super) fn open(&mut self) {
        self.dial.target(0., 0.);
        self.fresh = true;
    }

    /// Slide away while the chart zooms in. `scrolled` is already out of view,
    /// so starting without it keeps the chart where it was.
    pub(super) fn leave(&mut self, scrolled: f32, animate: bool) {
        if self.shown.to == 0. {
            return;
        }
        let height = self.height.get().max(1.);
        self.shown
            .target((1. - scrolled / height).clamp(0., 1.), 0.);
        self.shown.target(0., if animate { 0.26 } else { 0. });
    }

    pub(super) fn enter(&mut self, animate: bool) {
        self.shown.target(1., if animate { 0.26 } else { 0. });
    }

    /// Follow the report on screen. Only a new choice moves the dial.
    pub(super) fn follow(&mut self, whole: bool, month: &Summary, animate: bool) {
        let shown = f32::from(u8::from(whole));
        if self.shown.to != shown {
            self.shown.target(shown, 0.);
        }
        let lit = lit(month);
        if self.dial.to != lit {
            let animate = animate || self.fresh;
            self.dial.target(lit, if animate { 0.28 } else { 0. });
        }
        self.fresh = false;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Income,
    People,
    Refunds,
    Spent,
    Kept,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Self::Income => "Income",
            Self::People => "From people",
            Self::Refunds => "Refunds",
            Self::Spent => "Spent",
            Self::Kept => "Net cash flow",
        }
    }

    fn cents(self, month: &Summary) -> i128 {
        match self {
            Self::Income => month.incoming,
            Self::People => month.from_people,
            Self::Refunds => month.refunds,
            Self::Spent => month.spent,
            Self::Kept => month.net(),
        }
    }

    /// Income and what is left of it share a colour. Spent money is neutral.
    fn color(self, t: Theme) -> u32 {
        match self {
            Self::Income | Self::Kept => t.good(),
            Self::People => t.category("People"),
            Self::Refunds => t.accent(),
            Self::Spent => t.muted,
        }
    }
}

/// Money in above money out, as shares of the longer one.
fn bars(month: &Summary) -> [Vec<(Part, f32)>; 2] {
    let came = month.incoming + month.from_people + month.refunds;
    let scale = came.max(month.spent).max(1) as f32;
    [
        vec![Part::Income, Part::People, Part::Refunds],
        vec![Part::Spent, Part::Kept],
    ]
    .map(|parts| {
        parts
            .into_iter()
            .map(|part| (part, part.cents(month) as f32 / scale))
            .filter(|(_, share)| *share > 0.)
            .collect()
    })
}

fn lit(month: &Summary) -> f32 {
    month
        .savings_rate()
        .map_or(0., |rate| (rate as f32 / 100.).clamp(0., 1.))
}

fn rate(month: &Summary) -> String {
    // With hardly any income the exact number says nothing and does not fit.
    match month.savings_rate().map(|rate| rate.round() as i64) {
        None => "—".into(),
        Some(1000..) => ">999%".into(),
        Some(..=-1000) => "<−999%".into(),
        Some(rate) => format!("{rate}%").replace('-', "−"),
    }
}

impl Dashboard {
    fn hover_month(&mut self, part: Part, over: bool, cx: &mut Context<Self>) {
        let hover = &mut self.filters.spending.lead.hover;
        let next = over.then_some(part);
        // Leaving one part must not clear the one just entered.
        if *hover != next && (over || *hover == Some(part)) {
            *hover = next;
            cx.notify();
        }
    }

    /// Nothing while a part of the chart is open.
    pub(super) fn month_summary(
        &self,
        month: &Summary,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let lead = &self.filters.spending.lead;
        let shown = lead.shown.value();
        if shown == 0. {
            return None;
        }
        let card = self.summary_card(month, t, cx);
        if shown < 1. {
            // It leaves upwards, as if scrolled away, and takes no clicks.
            return Some(
                div()
                    .relative()
                    .h(px(lead.height.get() * shown))
                    .overflow_hidden()
                    .opacity(shown)
                    .child(card.absolute().bottom(px(GAP)).left_0().w_full())
                    .child(div().absolute().inset_0().occlude()),
            );
        }
        let height = lead.height.clone();
        Some(
            div().relative().pb(px(GAP)).child(card).child(
                canvas(
                    move |b, _, _| height.set(f32::from(b.size.height)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
                .size_full(),
            ),
        )
    }

    fn summary_card(&self, month: &Summary, t: Theme, cx: &mut Context<Self>) -> Div {
        let hovered = self.filters.spending.lead.hover;
        let bars = bars(month).into_iter().map(|parts| {
            let last = parts.len().saturating_sub(1);
            row()
                .w_full()
                .h(px(20.))
                .when(parts.is_empty(), |d| {
                    d.child(
                        div()
                            .w_full()
                            .h(px(12.))
                            .rounded(px(4.))
                            .bg(rgb(t.ink).alpha(0.065)),
                    )
                })
                .children(parts.into_iter().enumerate().map(|(i, (part, share))| {
                    let color = rgb(part.color(t));
                    let on = hovered == Some(part);
                    row()
                        .id(("month-bar", part as usize))
                        .h_full()
                        .min_w(px(7.))
                        .flex_basis(relative(share))
                        .flex_shrink(1.)
                        .when(i != last, |d| d.pr(px(3.)))
                        .child(
                            div()
                                .w_full()
                                .h(px(if on { 16. } else { 12. }))
                                .rounded(px(4.))
                                .bg(linear_gradient(
                                    90.,
                                    linear_color_stop(color.alpha(0.62), 0.),
                                    linear_color_stop(color, 1.),
                                ))
                                .when(hovered.is_some_and(|h| h != part), |d| d.opacity(0.35)),
                        )
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            this.hover_month(part, *over, cx)
                        }))
                }))
        });
        // A zero has no part in the bars, except when it is the whole answer.
        let legend = [Part::Income, Part::People, Part::Refunds, Part::Spent]
            .into_iter()
            .filter(|part| matches!(part, Part::Income | Part::Spent) || part.cents(month) > 0)
            .map(|part| {
                div()
                    .id(("month-part", part as usize))
                    .flex_1()
                    .min_w(px(116.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(11.))
                    .when(hovered == Some(part), |d| d.bg(rgb(t.ink).alpha(0.07)))
                    .child(
                        row()
                            .gap_2()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(8.))
                                    .rounded_full()
                                    .bg(rgb(part.color(t))),
                            )
                            .child(t.caption(part.name()).truncate().text_size(px(13.))),
                    )
                    .child(
                        div()
                            .mt(px(3.))
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(money(part.cents(month))),
                    )
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        this.hover_month(part, *over, cx)
                    }))
            });
        feature_card(t).child(
            row()
                .flex_wrap()
                .gap_x(px(36.))
                .gap_y_4()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(280.))
                        .child(t.caption(Part::Kept.name()))
                        .child(figure(t, money(month.net()), 46.))
                        .child(div().mt_2().children(bars))
                        .child(
                            // The text lines up with the total, the highlight goes past it.
                            div()
                                .mt_1()
                                .mx(px(-12.))
                                .flex()
                                .flex_wrap()
                                .children(legend),
                        ),
                )
                .child(self.savings_dial(month, t, cx)),
        )
    }

    fn savings_dial(&self, month: &Summary, t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let lead = &self.filters.spending.lead;
        let value = lead.dial.value();
        let faded = lead.hover.is_some_and(|part| part != Part::Kept);
        let color = rgb(Part::Kept.color(t));
        let rate = rate(month);
        let size = if rate.chars().count() > 4 { 25. } else { 32. };
        let track = rgb(t.ink).alpha(0.13);
        let ticks = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let center = bounds.center();
                let lit = (value * TICKS as f32).ceil() as usize;
                for i in 0..TICKS {
                    let angle = START + SWEEP * i as f32 / (TICKS - 1) as f32;
                    // The last lit tick stands out like a needle.
                    let tip = if i + 1 == lit { 7. } else { 0. };
                    let end = |radius: f32| {
                        center + point(px(radius * angle.cos()), px(radius * angle.sin()))
                    };
                    let mut path = PathBuilder::stroke(px(2.6));
                    path.move_to(end(EDGE / 2. - 19. - tip));
                    path.line_to(end(EDGE / 2. - 5.));
                    if let Ok(path) = path.build() {
                        let paint = if i < lit {
                            color.alpha(0.25 + 0.75 * (i as f32 + 1.) / lit as f32)
                        } else {
                            track
                        };
                        window.paint_path(path, paint);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        row()
            .id("savings-dial")
            .relative()
            .flex_shrink_0()
            .size(px(EDGE))
            .justify_center()
            .when(faded, |d| d.opacity(0.45))
            // A soft light behind the number, stronger the more is left.
            .child(
                div()
                    .absolute()
                    .inset(px(EDGE / 2. - 14.))
                    .rounded_full()
                    .shadow(vec![BoxShadow {
                        color: color
                            .alpha(value * if t.light() { 0.16 } else { 0.22 })
                            .into(),
                        offset: Point::default(),
                        blur_radius: px(38.),
                        spread_radius: px(16.),
                        inset: false,
                    }]),
            )
            .child(ticks)
            .child(
                div()
                    .relative()
                    .text_center()
                    .child(
                        div()
                            .text_size(px(size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(rate),
                    )
                    .child(t.caption("Savings rate").text_size(px(12.5))),
            )
            .on_hover(
                cx.listener(|this, over: &bool, _, cx| this.hover_month(Part::Kept, *over, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Lead, Part, bars, lit, rate};
    use momoni_core::insights::Summary;

    fn month(incoming: i128, from_people: i128, refunds: i128, spent: i128) -> Summary {
        let mut month = Summary::default();
        month.incoming = incoming;
        month.from_people = from_people;
        month.refunds = refunds;
        month.spent = spent;
        month
    }

    #[test]
    fn both_bars_share_one_scale() {
        let [came, went] = bars(&month(600, 150, 50, 200));
        assert_eq!(
            came,
            [
                (Part::Income, 0.75),
                (Part::People, 0.1875),
                (Part::Refunds, 0.0625)
            ]
        );
        assert_eq!(went, [(Part::Spent, 0.25), (Part::Kept, 0.75)]);
        // Spending more than came in fills the lower bar and keeps nothing.
        let [came, went] = bars(&month(100, 0, 0, 400));
        assert_eq!(came, [(Part::Income, 0.25)]);
        assert_eq!(went, [(Part::Spent, 1.)]);
        assert!(bars(&month(0, 0, 0, 0)).iter().all(Vec::is_empty));
    }

    #[test]
    fn dial_stays_in_range_and_the_number_does_not() {
        for (values, fill, text) in [
            ((1000, 0, 0, 420), 0.58, "58%"),
            ((1000, 500, 0, 100), 1., "140%"),
            ((1000, 0, 0, 1500), 0., "−50%"),
            ((1000, 0, 0, 1001), 0., "0%"),
            ((0, 500, 0, 100), 0., "—"),
            ((3, 0, 0, 90_000), 0., "<−999%"),
            ((3, 90_000, 0, 0), 1., ">999%"),
        ] {
            let month = month(values.0, values.1, values.2, values.3);
            assert!((lit(&month) - fill).abs() < 0.001, "{text}");
            assert_eq!(rate(&month), text);
        }
    }

    #[test]
    fn leaving_starts_from_what_is_still_on_screen() {
        for (scrolled, left) in [(0., 1.), (50., 0.75), (900., 0.)] {
            let mut lead = Lead::default();
            lead.height.set(200.);
            lead.enter(false);
            lead.leave(scrolled, true);
            assert!((lead.shown.value() - left).abs() < 0.02, "{scrolled}");
            assert_eq!(lead.shown.to, 0.);
        }
    }
}
