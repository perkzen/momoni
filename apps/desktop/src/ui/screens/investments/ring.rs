//! How all investments split up, as a ring with one arc for each of them.
use super::percent;
use crate::{
    Dashboard,
    ui::{Motion, components::row, insights::money, theme::Theme},
};
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    f32::consts::{FRAC_PI_2, TAU},
    rc::Rc,
};

const EDGE: f32 = 204.;
const BAND: f32 = 17.;
/// How much wider the arc under the pointer is, on its outside.
const LIFT: f32 = 5.;
/// The space between two arcs, along the middle of the band.
const GAP: f32 = 4.;
const CORNER: f32 = 5.;
/// Hues that stay apart from each other. Smaller holdings share a neutral one.
const HUES: [&str; 7] = [
    "Transport",
    "Taxes",
    "Groceries",
    "People",
    "Shopping",
    "Dining",
    "Travel",
];

#[derive(Default)]
pub(crate) struct Allocation {
    pub(super) hover: Option<usize>,
    /// The part of the ring that is not drawn yet when the page opens.
    hidden: Motion,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Allocation {
    pub(in crate::ui) fn animating(&self) -> bool {
        self.hidden.running()
    }
    pub(in crate::ui) fn clear_hover(&mut self) {
        self.hover = None;
    }
    pub(in crate::ui) fn open(&mut self) {
        self.hidden.target(1., 0.);
        self.hidden.target(0., 0.28);
    }
}

/// One holding, or the uninvested cash.
pub(super) struct Part {
    pub(super) isin: Option<String>,
    pub(super) name: String,
    pub(super) value: i128,
    pub(super) color: u32,
    pub(super) share: f32,
}

/// Fill in shares and hues. An investment keeps its hue in every account and
/// when prices move, as long as it stays among the largest.
pub(super) fn finish(parts: &mut [Part], t: Theme) {
    let total: i128 = parts.iter().map(|p| p.value.max(0)).sum();
    let mut sizes: BTreeMap<&str, i128> = BTreeMap::new();
    for part in parts.iter() {
        if let Some(isin) = &part.isin {
            *sizes.entry(isin).or_default() += part.value;
        }
    }
    let mut largest: Vec<_> = sizes.into_iter().collect();
    largest.sort_by_key(|(_, value)| std::cmp::Reverse(*value));
    let hues: BTreeSet<String> = largest
        .iter()
        .take(HUES.len())
        .map(|(isin, _)| (*isin).to_owned())
        .collect();
    for part in parts {
        part.share = part.value.max(0) as f32 / total.max(1) as f32;
        part.color = match &part.isin {
            Some(isin) => match hues.iter().position(|known| known == isin) {
                Some(i) => t.category(HUES[i]),
                None => t.category("Other"),
            },
            None if t.light() => 0xc3c6cf,
            None => 0x565963,
        };
    }
}

/// Start and length of every arc, in turns of the ring from the top. Tiny
/// parts get enough room to be seen, taken from the larger ones.
fn arcs(shares: &[f32]) -> Vec<(f32, f32)> {
    let shown = shares.iter().filter(|s| **s > 0.).count().max(1) as f32;
    let least = (0.018_f32).min(0.5 / shown);
    let raised = |s: f32| if s > 0. { s.max(least) } else { 0. };
    let small: f32 = shares.iter().filter(|s| **s > 0. && **s <= least).count() as f32 * least;
    let large: f32 = shares.iter().filter(|s| **s > least).sum();
    let mut start = 0.;
    shares
        .iter()
        .map(|&share| {
            let length = if share > least {
                // Scaling can push a part just below the minimum, never to zero.
                share * (1. - small) / large
            } else {
                raised(share)
            };
            let arc = (start, length);
            start += length;
            arc
        })
        .collect()
}

/// The arc under a point measured from the centre.
fn hit(arcs: &[(f32, f32)], x: f32, y: f32) -> Option<usize> {
    let radius = x.hypot(y);
    let outer = EDGE / 2.;
    if !(outer - LIFT - BAND - 6. ..=outer + 2.).contains(&radius) {
        return None;
    }
    let turn = (y.atan2(x) + FRAC_PI_2).rem_euclid(TAU) / TAU;
    arcs.iter()
        .position(|(start, length)| *length > 0. && (*start..start + length).contains(&turn))
}

/// A band with rounded corners between two angles.
fn segment(center: Point<Pixels>, inner: f32, outer: f32, from: f32, to: f32) -> PathBuilder {
    let at = |radius: f32, angle: f32| {
        center + point(px(radius * angle.cos()), px(radius * angle.sin()))
    };
    let middle = (inner + outer) / 2.;
    let corner = CORNER.min((to - from) * middle / 2.);
    let (far, near) = (corner / outer, corner / inner);
    let mut path = PathBuilder::fill();
    let sweep = |path: &mut PathBuilder, radius: f32, a: f32, b: f32| {
        let steps = ((b - a).abs() / 0.035).ceil().max(1.) as usize;
        for i in 1..=steps {
            path.line_to(at(radius, a + (b - a) * i as f32 / steps as f32));
        }
    };
    path.move_to(at(outer, from + far));
    sweep(&mut path, outer, from + far, to - far);
    path.curve_to(at(outer - corner, to), at(outer, to));
    path.line_to(at(inner + corner, to));
    path.curve_to(at(inner, to - near), at(inner, to));
    sweep(&mut path, inner, to - near, from + near);
    path.curve_to(at(inner + corner, from), at(inner, from));
    path.line_to(at(outer - corner, from));
    path.curve_to(at(outer, from + far), at(outer, from));
    path.close();
    path
}

fn lighter(color: u32) -> Rgba {
    let c = rgb(color);
    let mix = |v: f32| v + (1. - v) * 0.24;
    Rgba {
        r: mix(c.r),
        g: mix(c.g),
        b: mix(c.b),
        a: 1.,
    }
}

impl Dashboard {
    pub(super) fn hover_investment(&mut self, next: Option<usize>, cx: &mut Context<Self>) {
        if self.allocation.hover != next {
            self.allocation.hover = next;
            cx.notify();
        }
    }

    pub(super) fn ring(&self, parts: &[Part], t: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let state = &self.allocation;
        let shares: Vec<_> = parts.iter().map(|p| p.share).collect();
        let arcs = arcs(&shares);
        let hovered = state
            .hover
            .filter(|i| shares.get(*i).is_some_and(|s| *s > 0.));
        let shown = 1. - state.hidden.value();
        let colors: Vec<_> = parts.iter().map(|p| p.color).collect();
        let only = shares.iter().filter(|s| **s > 0.).count() == 1;
        let track = rgb(t.ink).alpha(0.07);
        let painted = arcs.clone();
        let bounds = state.bounds.clone();
        let ring = canvas(
            move |b, _, _| bounds.set(b),
            move |bounds, _, window, _| {
                let center = bounds.center();
                let outer = EDGE / 2. - LIFT;
                let inner = outer - BAND;
                let gap = if only { 0. } else { GAP / (outer - BAND / 2.) };
                if colors.is_empty() || painted.iter().all(|(_, length)| *length == 0.) {
                    let path = segment(center, inner, outer, 0., TAU).build();
                    if let Ok(path) = path {
                        window.paint_path(path, track);
                    }
                    return;
                }
                for (i, (start, length)) in painted.iter().enumerate() {
                    let from = start * TAU * shown + gap / 2. - FRAC_PI_2;
                    let to = (start + length) * TAU * shown - gap / 2. - FRAC_PI_2;
                    if to - from <= 0.004 {
                        continue;
                    }
                    let lift = if hovered == Some(i) { LIFT } else { 0. };
                    let alpha = if hovered.is_some_and(|h| h != i) {
                        0.28
                    } else {
                        1.
                    };
                    if let Ok(path) = segment(center, inner, outer + lift, from, to).build() {
                        let fill = linear_gradient(
                            160.,
                            linear_color_stop(lighter(colors[i]).alpha(alpha), 0.),
                            linear_color_stop(rgb(colors[i]).alpha(alpha), 0.9),
                        );
                        window.paint_path(path, fill);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        let (above, amount, below) = match hovered.map(|i| &parts[i]) {
            Some(part) => (part.name.clone(), money(part.value), percent(part.share)),
            None => {
                let count = parts.iter().filter(|p| p.isin.is_some()).count();
                let noun = if count == 1 { "holding" } else { "holdings" };
                (String::new(), count.to_string(), noun.to_owned())
            }
        };
        let size = if hovered.is_some() { 20. } else { 30. };
        let bounds = state.bounds.clone();
        row()
            .id("allocation")
            .relative()
            .flex_shrink_0()
            .size(px(EDGE))
            .justify_center()
            .child(ring)
            .child(
                div()
                    .w(px(EDGE - 2. * (LIFT + BAND) - 26.))
                    .text_center()
                    .when(hovered.is_some(), |d| {
                        d.child(t.caption(above).text_size(px(12.5)).truncate())
                    })
                    .child(
                        div()
                            .text_size(px(size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(amount),
                    )
                    .child(t.caption(below).text_size(px(12.5))),
            )
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                let from = ev.position - bounds.get().center();
                this.hover_investment(hit(&arcs, f32::from(from.x), f32::from(from.y)), cx);
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.hover_investment(None, cx);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{EDGE, Part, Theme, arcs, finish, hit};

    #[test]
    fn arcs_fill_the_ring_and_small_parts_stay_visible() {
        for shares in [
            vec![1.],
            vec![0.5, 0.3, 0.2],
            vec![0.98, 0.0001, 0.0199, 0.],
            vec![1. / 60.; 60],
        ] {
            let arcs = arcs(&shares);
            let total: f32 = arcs.iter().map(|a| a.1).sum();
            assert!((total - 1.).abs() < 0.001, "{shares:?} {total}");
            for (share, (_, length)) in shares.iter().zip(&arcs) {
                assert_eq!(*share > 0., *length > 0.005);
            }
        }
        assert!(arcs(&[0., 0.]).iter().all(|a| a.1 == 0.));
    }

    #[test]
    fn pointer_finds_the_arc() {
        let arcs = arcs(&[0.5, 0.25, 0.25]);
        let r = EDGE / 2. - 14.;
        assert_eq!(hit(&arcs, r, 0.), Some(0));
        assert_eq!(hit(&arcs, -r * 0.7, r * 0.7), Some(1));
        assert_eq!(hit(&arcs, -r * 0.7, -r * 0.7), Some(2));
        assert_eq!(hit(&arcs, 0., 0.), None);
        assert_eq!(hit(&arcs, EDGE, 0.), None);
    }

    #[test]
    fn hues_do_not_change_when_prices_move() {
        let make = |values: [i128; 3]| {
            let mut parts: Vec<_> = ["B", "A", "B"]
                .into_iter()
                .zip(values)
                .map(|(isin, value)| Part {
                    isin: Some(isin.into()),
                    name: isin.into(),
                    value,
                    color: 0,
                    share: 0.,
                })
                .collect();
            finish(&mut parts, Theme::new(true));
            parts
        };
        let (first, later) = (make([100, 50, 50]), make([10, 500, 5]));
        assert_eq!(first[0].share, 0.5);
        assert_eq!(first[0].color, first[2].color);
        assert_ne!(first[0].color, first[1].color);
        for (a, b) in first.iter().zip(&later) {
            assert_eq!(a.color, b.color);
        }
    }
}
