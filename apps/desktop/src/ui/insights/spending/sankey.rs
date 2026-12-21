use super::{ChartHint, Dashboard, Report, Selection, Theme, money, percent, row};
use gpui::{prelude::*, *};
use momoni_core::insights::{Branch, Portion, pretty};
use std::{cell::Cell, rc::Rc};

use crate::ui::Motion;

#[derive(Default)]
pub(super) struct Highlight {
    active: Option<Target>,
    weights: Vec<(Target, Motion)>,
}

impl Highlight {
    pub(super) fn running(&self) -> bool {
        self.weights.iter().any(|(_, motion)| motion.running())
    }

    fn set(&mut self, next: Option<Target>, reduced: bool) -> bool {
        if self.active == next {
            return false;
        }
        // Retarget from the current intensities when the pointer crosses
        // several bands in a single gesture.
        self.active = next;
        let duration = if reduced { 0. } else { 0.14 };
        self.weights.retain(|(_, m)| m.value() > 0.);
        if let Some(target) = next
            && !self.weights.iter().any(|(t, _)| *t == target)
        {
            self.weights.push((target, Motion::default()));
        }
        for (target, m) in &mut self.weights {
            m.set(Some(*target) == next, duration);
        }
        true
    }

    fn snapshot(&self) -> Vec<(Target, f32)> {
        self.weights
            .iter()
            .map(|(target, m)| (*target, m.value()))
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Target(usize, Option<usize>);
impl Target {
    fn selection(self, branches: &[Branch], scope: &Selection) -> Selection {
        let branch = &branches[self.0];
        Selection {
            day: scope.day,
            categories: branch.category.names.clone(),
            merchants: self
                .1
                .map(|j| branch.merchants[j].names.clone())
                .unwrap_or_else(|| scope.merchants.clone()),
        }
    }

    fn related(self, other: Self) -> bool {
        self.0 == other.0 && (self.1.is_none() || other.1.is_none() || self.1 == other.1)
    }
}

#[derive(Clone, Copy, Debug)]
struct Band {
    target: Target,
    from: f32,
    to: f32,
    width: f32,
}

struct Layout {
    height: f32,
    categories: Vec<Band>,
    merchants: Vec<Band>,
}

const GAP: f32 = 8.;
const LABEL: f32 = 44.;

impl Layout {
    fn new(groups: &[Branch], total: i128) -> Self {
        // The entire chart shares one pixels-per-cent scale. Reserve room around
        // narrow ribbons for labels, never inflate small payments to fit text.
        let width =
            |portion: &Portion, ink: f32| ink * (portion.cents as f64 / total as f64) as f32;
        let space = |shop: &Portion, ink| (width(shop, ink) + 10.).max(LABEL);
        let group_height =
            |g: &Branch, ink| g.merchants.iter().map(|m| space(m, ink)).sum::<f32>() + GAP;
        let height = |ink| groups.iter().map(|g| group_height(g, ink)).sum::<f32>();
        // Keep a single purchase compact. The labels set the smallest possible
        // height, so leave room on top of it for the ribbons themselves.
        let count = groups.iter().map(|g| g.merchants.len()).sum::<usize>();
        let limit = height(0.) + 112.;
        let mut ink = (count as f32 * 64.).min(226.);
        if height(ink) > limit {
            let (mut lo, mut hi) = (0., ink);
            for _ in 0..12 {
                let mid = (lo + hi) * 0.5;
                if height(mid) > limit {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            ink = lo;
        }
        let slot_height = |category: &Portion| width(category, ink).max(LABEL) + 12.;
        let middle_height = groups.iter().map(|g| slot_height(&g.category)).sum::<f32>();
        let shops_height = height(ink);
        let height = shops_height
            .max(middle_height)
            .max((count as f32 * 90.).clamp(124., 270.));
        let extra = (height - shops_height) / groups.len() as f32;
        let mut root = (height - ink) * 0.5;
        let mut middle = (height - middle_height) * 0.5;
        let mut cursor = extra * 0.5 + GAP * 0.5;
        let mut categories = vec![];
        let mut merchants = vec![];
        for (i, g) in groups.iter().enumerate() {
            let size = width(&g.category, ink);
            let slot = slot_height(&g.category);
            // Pull each category slightly toward its merchants to soften the
            // bends while keeping the category labels evenly separated.
            let midpoint = middle + slot * 0.5;
            let destination = cursor + (group_height(g, ink) - GAP) * 0.5;
            let center = midpoint + (destination - midpoint) * 0.22;
            middle += slot;
            let category = Band {
                target: Target(i, None),
                from: root,
                to: center - size * 0.5,
                width: size,
            };
            categories.push(category);
            let mut source = category.to;
            for (j, m) in g.merchants.iter().enumerate() {
                let w = width(m, ink);
                let slot = space(m, ink);
                merchants.push(Band {
                    target: Target(i, Some(j)),
                    from: source,
                    to: cursor + (slot - w) * 0.5,
                    width: w,
                });
                cursor += slot;
                source += w;
            }
            cursor += GAP + extra;
            root += size;
        }
        Self {
            height,
            categories,
            merchants,
        }
    }

    /// Show the chart from a camera, keeping the ribbons exact for hit testing.
    fn project(&mut self, (scale, offset): (f32, f32)) {
        for band in self.categories.iter_mut().chain(&mut self.merchants) {
            band.from = band.from * scale + offset;
            band.to = band.to * scale + offset;
            band.width *= scale;
        }
    }
}

impl Band {
    fn middle(self) -> f32 {
        self.to + self.width * 0.5
    }

    fn paint(self, bounds: Bounds<Pixels>, fill: Background, window: &mut Window) {
        let left = bounds.left();
        let right = bounds.right();
        let mid = (left + right) * 0.5;
        let start = bounds.top() + px(self.from);
        let end = bounds.top() + px(self.to);
        let w = px(self.width);
        let mut path = PathBuilder::fill();
        path.move_to(point(left, start));
        path.cubic_bezier_to(point(right, end), point(mid, start), point(mid, end));
        path.line_to(point(right, end + w));
        path.cubic_bezier_to(
            point(left, start + w),
            point(mid, end + w),
            point(mid, start + w),
        );
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, fill);
        }
    }
}

fn hit(bands: &[Band], bounds: Bounds<Pixels>, position: Point<Pixels>) -> Option<Target> {
    if !bounds.contains(&position) || bounds.size.width <= px(0.) {
        return None;
    }
    let x = (position.x - bounds.left()) / bounds.size.width;
    let y = f32::from(position.y - bounds.top());
    // Invert the horizontal cubic (control points at half width) to get
    // the precise vertical position even where the ribbons bend sharply.
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..12 {
        let u = (lo + hi) * 0.5;
        if u * (1.5 + u * (u - 1.5)) < x {
            lo = u
        } else {
            hi = u
        }
    }
    let blend = lo * lo * (3. - 2. * lo);
    bands
        .iter()
        .find(|b| {
            let edge = b.from + (b.to - b.from) * blend;
            y >= edge && y < edge + b.width
        })
        .map(|b| b.target)
}

fn title(portion: &Portion, target: Target) -> String {
    match portion.names.as_slice() {
        [one] => pretty(one).into_owned(),
        many if target.1.is_none() => format!("{} categories", many.len()),
        many if target.1 == Some(0) => format!("{} merchants", many.len()),
        many => format!("{} more", many.len()),
    }
}

struct Diagram {
    scope: Selection,
    /// Inside one category, its merchants are the only stage.
    single: bool,
    labels: f32,
    total: i128,
    groups: Vec<Branch>,
    layout: Layout,
    weights: Vec<(Target, f32)>,
    hovering: bool,
    theme: Theme,
}

impl Diagram {
    fn accent(&self, target: Target) -> u32 {
        let names = &self.groups[target.0].category.names;
        self.theme
            .category(if names.len() == 1 { &names[0] } else { "" })
    }
    fn emphasis(&self, target: Target) -> f32 {
        self.weights
            .iter()
            .map(|(other, weight)| {
                if target.related(*other) {
                    *weight
                } else {
                    -*weight
                }
            })
            .sum::<f32>()
            .clamp(-1., 1.)
    }

    fn gradient(&self, target: Target) -> Background {
        let accent = rgb(self.accent(target));
        let level = self.emphasis(target);
        let strength = if level < 0. {
            1. + 0.73 * level
        } else {
            1. + 0.30 * level
        };
        // The same hue from end to end. Only its strength grows with the flow.
        let (start, end) = match (target.1.is_some(), self.theme.light()) {
            (true, false) => (0.34, 0.70),
            (true, true) => (0.28, 0.58),
            (false, false) => (0.24, 0.56),
            (false, true) => (0.18, 0.46),
        };
        let start = accent.alpha(strength * start);
        let end = accent.alpha(strength * end);
        linear_gradient(
            90.,
            linear_color_stop(start, 0.),
            linear_color_stop(end, 1.),
        )
    }
    fn open(
        &self,
        dashboard: &mut Dashboard,
        target: Target,
        ev: &ClickEvent,
        cx: &mut Context<Dashboard>,
    ) {
        let band = self
            .bands(target.1.is_some())
            .iter()
            .find(|b| b.target == target)
            .map(|b| (b.to, b.width));
        let animate = !matches!(ev, ClickEvent::Keyboard(_));
        let scope = target.selection(&self.groups, &self.scope);
        dashboard.drill(scope, band, animate, cx);
    }
    fn bands(&self, shops: bool) -> &[Band] {
        if shops {
            &self.layout.merchants
        } else {
            &self.layout.categories
        }
    }

    fn ribbons(self: &Rc<Self>, shops: bool, cx: &mut Context<Dashboard>) -> Stateful<Div> {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let target = {
            let graph = self.clone();
            let bounds = bounds.clone();
            move |p| hit(graph.bands(shops), bounds.get(), p)
        };
        let hover = target.clone();
        let graph = self.clone();
        let on_click = self.clone();
        div()
            .id(if shops {
                "merchant-flows"
            } else {
                "category-flows"
            })
            .flex_1()
            .min_w_0()
            .h_full()
            .when(self.hovering, |d| d.cursor_pointer())
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |bounds, _, window, _| {
                        for &band in graph.bands(shops) {
                            band.paint(bounds, graph.gradient(band.target), window);
                        }
                    },
                )
                .size_full(),
            )
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                cx.stop_propagation();
                this.hover_flow(hover(ev.position), cx);
            }))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if let Some(target) = target(ev.position()) {
                    on_click.open(this, target, ev, cx);
                }
            }))
    }

    fn labels(
        self: &Rc<Self>,
        shops: bool,
        dashboard: &Dashboard,
        cx: &mut Context<Dashboard>,
    ) -> Div {
        let t = self.theme;
        let mut column = div()
            .relative()
            .flex_shrink_0()
            .opacity(self.labels)
            .w(px(if shops { 182. } else { 154. }))
            .h_full();
        for (n, &band) in self.bands(shops).iter().enumerate() {
            let target = band.target;
            let branch = &self.groups[target.0];
            let portion = target.1.map_or(&branch.category, |j| &branch.merchants[j]);
            let label = title(portion, target);
            let accent = self.accent(target);
            let emphasis = self.emphasis(target);
            let muted = -emphasis.min(0.);
            let rail = div()
                .absolute()
                .left_0()
                .top(px(band.to))
                .h(px(band.width.max(1.)))
                .w(px(if shops { 5. } else { 6. }))
                .rounded(px(2.))
                .bg(rgb(accent))
                .opacity(1. - muted * 0.64);
            column = column.child(rail);

            let graph = self.clone();
            let value = money(portion.cents);
            let share = percent(portion.cents as f32 / self.total as f32);
            let hint = if portion.names.len() == 1 {
                format!("{label}  ·  {value}  ·  {share}")
            } else {
                let mut names = portion
                    .names
                    .iter()
                    .take(5)
                    .map(|name| pretty(name).into_owned())
                    .collect::<Vec<_>>();
                if portion.names.len() > 5 {
                    names.push(format!("+{} more", portion.names.len() - 5));
                }
                names.join("\n")
            };
            let mut item = row()
                .id((if shops { "shop" } else { "group" }, n))
                .absolute()
                .left_0()
                .right_0()
                .top(px(band.middle() - band.width.max(42.) * 0.5))
                .h(px(band.width.max(42.)))
                .pl(px(if shops { 16. } else { 20. }))
                .pr_1()
                .gap_2()
                .cursor_pointer()
                .aria_label(format!("{label}, {value}, {share}"))
                .when(portion.names.len() > 1 || label.chars().count() > 17, |r| {
                    r.tooltip(move |_, cx| cx.new(|_| ChartHint(hint.clone(), t)).into())
                })
                .opacity(1. - muted * 0.39)
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.hover_flow(Some(target), cx)
                }))
                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                    graph.open(this, target, ev, cx)
                }));
            if shops {
                item = item.child(if portion.names.len() == 1 {
                    dashboard.icons.marks.tile_size(
                        &portion.names[0],
                        &branch.category.names[0],
                        t,
                        29.,
                    )
                } else {
                    let kind = &branch.category.names[0];
                    let icon = |name: &str| dashboard.icons.marks.tile_size(name, kind, t, 20.);
                    div()
                        .size(px(29.))
                        .relative()
                        .child(icon(&portion.names[1]))
                        .child(
                            div()
                                .absolute()
                                .bottom(px(-2.))
                                .right(px(-2.))
                                .rounded(px(8.))
                                .p(px(2.))
                                .bg(rgb(t.rail))
                                .child(icon(&portion.names[0])),
                        )
                });
            }
            let others = if shops { portion.names.len() - 1 } else { 0 };
            let name = if others > 0 {
                pretty(&portion.names[0]).into_owned()
            } else {
                label
            };
            let title = row()
                .gap_1()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(if shops {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::SEMIBOLD
                        })
                        .text_size(px(if shops { 13. } else { 14. }))
                        .child(name),
                )
                .when(others > 0, |r| {
                    r.child(
                        t.caption(format!("+{others}"))
                            .text_size(px(12.))
                            .flex_shrink_0(),
                    )
                });
            column = column.child(
                item.child(
                    div().flex_1().min_w_0().child(title).child(
                        row()
                            .gap(px(5.))
                            .mt(px(1.))
                            .child(t.caption(value).truncate().text_size(px(13.)))
                            .when(!shops || emphasis > 0., |r| {
                                r.child(
                                    t.caption(format!("· {share}"))
                                        .text_size(px(12.))
                                        .opacity(if shops { emphasis } else { 1. })
                                        .flex_shrink_0(),
                                )
                            }),
                    ),
                ),
            );
        }
        column
    }
}

impl Dashboard {
    fn hover_flow(&mut self, next: Option<Target>, cx: &mut Context<Self>) {
        if !self.filters.menu.is_open() && self.filters.spending.hover.set(next, self.reduced) {
            cx.notify();
        }
    }
    pub(super) fn spending_flow(
        &self,
        t: Theme,
        data: &Report,
        cx: &mut Context<Self>,
    ) -> (f32, Stateful<Div>) {
        let state = &self.filters.spending;
        let scope = data.key.scope.clone();
        let single = scope.categories.len() == 1;
        let groups = if single {
            data.view.flow(1, 10)
        } else {
            data.view.flow(6, 9)
        };
        let mut layout = Layout::new(&groups, data.view.spent);
        let height = layout.height;
        let zoom = state.zoom.value();
        let camera = state.camera.filter(|_| state.zoom.running());
        if let Some(camera) = camera {
            layout.project(camera.view(height, zoom));
        }
        let top = layout.categories[0].from;
        let ink = layout.categories.iter().map(|b| b.width).sum::<f32>();
        let graph = Rc::new(Diagram {
            scope,
            single,
            // Text cannot stretch, so it joins once the ribbons have settled.
            labels: camera.map_or(1., |_| (1. - zoom * 5.).max(0.)),
            total: data.view.spent,
            groups,
            layout,
            weights: state.hover.snapshot(),
            hovering: state.hover.active.is_some(),
            theme: t,
        });
        let chart = div()
            .flex()
            .h(px(height))
            .w_full()
            .id("flow-chart")
            .on_mouse_move(cx.listener(|this, _, _, cx| this.hover_flow(None, cx)))
            .on_scroll(cx.listener(|this, _, _, cx| this.hover_flow(None, cx)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.hover_flow(None, cx)
                }
            }))
            .child(
                div().relative().flex_shrink_0().w(px(6.)).h_full().child(
                    div()
                        .absolute()
                        .top(px(top))
                        .h(px(ink))
                        .w_full()
                        .rounded(px(2.))
                        .bg(rgb(if graph.single {
                            graph.accent(Target(0, None))
                        } else {
                            t.muted
                        })),
                ),
            )
            .when(!graph.single, |chart| {
                chart
                    .child(graph.ribbons(false, cx))
                    .child(graph.labels(false, self, cx))
            })
            .child(graph.ribbons(true, cx))
            .child(graph.labels(true, self, cx));
        (height, chart)
    }
}

#[cfg(test)]
mod tests {
    use super::{Band, Branch, Highlight, Layout, Portion, Target, hit};
    use gpui::{Bounds, point, px, size};

    fn branch(shops: &[i128]) -> Branch {
        let portion = |cents| Portion {
            names: vec!["Example".into()],
            cents,
        };
        Branch {
            category: portion(shops.iter().sum()),
            merchants: shops.iter().copied().map(portion).collect(),
        }
    }

    #[test]
    fn reduced_motion_highlights_paths_immediately_and_stops_on_exit() {
        let mut highlight = Highlight::default();
        let shop = Target(2, Some(0));
        assert!(highlight.set(Some(shop), true));
        assert!(!highlight.running());
        assert_eq!(highlight.snapshot(), vec![(shop, 1.)]);
        assert!(!highlight.set(Some(shop), true));
        assert!(shop.related(Target(2, None)));
        assert!(!shop.related(Target(2, Some(1))));
        assert!(!shop.related(Target(1, None)));
        assert!(highlight.set(None, true));
        assert!(!highlight.running());
        assert!(highlight.snapshot().iter().all(|(_, weight)| *weight == 0.));
    }

    #[test]
    fn one_merchant_stays_compact_and_centered() {
        let chart = Layout::new(&[branch(&[1])], 1);
        assert!(chart.height < 150.);
        for band in chart.categories.iter().chain(&chart.merchants) {
            assert!((band.from - band.to).abs() < 0.001);
            assert!((band.middle() - chart.height * 0.5).abs() < 0.001);
        }
    }

    #[test]
    fn skewed_flows_conserve_width_and_leave_room_for_every_label() {
        let groups = [
            branch(&[100_000, 10]),
            branch(&[20]),
            branch(&[10, 5]),
            branch(&[2, 1]),
            branch(&[1, 1]),
        ];
        let total = groups.iter().map(|g| g.category.cents).sum();
        let layout = Layout::new(&groups, total);
        let count = groups.iter().map(|g| g.merchants.len()).sum::<usize>();
        let floor = count as f32 * super::LABEL + groups.len() as f32 * super::GAP;
        assert!(layout.height <= floor + 113.);
        assert!(layout.categories[0].width > 100.);
        for col in [&layout.categories, &layout.merchants] {
            for pair in col.windows(2) {
                assert!(pair[0].from + pair[0].width <= pair[1].from + 0.001);
                assert!(pair[0].middle() + 42. <= pair[1].middle());
            }
            assert!(col.first().unwrap().middle() >= 21.);
            assert!(col.last().unwrap().middle() <= layout.height - 21.);
        }
        for band in &layout.categories {
            let width = layout
                .merchants
                .iter()
                .filter(|m| m.target.related(band.target))
                .map(|m| m.width)
                .sum::<f32>();
            assert!((width - band.width).abs() < 0.001);
        }
    }

    #[test]
    fn follows_bezier_bend_with_nonzero_window_offset() {
        let bounds = Bounds::new(point(px(10.), px(40.)), size(px(320.), px(100.)));
        let bands = [Band {
            target: Target(1, Some(2)),
            from: 0.,
            to: 80.,
            width: 4.,
        }];
        // At t = 1/4, x = 0.296875 and y = 0.15625 in curve coordinates.
        let at = |x, y| hit(&bands, bounds, point(px(x), px(y)));
        assert_eq!(at(105., 54.), Some(bands[0].target));
        assert_eq!(at(105., 66.), None);
        assert_eq!(at(1., 42.), None);
        assert_eq!(at(170., 82.), Some(bands[0].target));
    }
}
