use super::{ChartHint, Dashboard, NaiveDate, Selection, Summary, Theme, money, percent, row};
use gpui::{prelude::*, *};
use momoni_core::insights::{Branch, Portion};
use std::{cell::Cell, rc::Rc};

pub(super) fn color(name: &str, t: Theme) -> u32 {
    let (dark, light) = match name {
        "Groceries" => (0x71d2ae, 0x269574),
        "Dining" => (0xffb27a, 0xe18442),
        "Transport" => (0x89b6ff, 0x477acb),
        "Shopping" => (0xb3a0fb, 0x8662cf),
        "Travel" => (0x73cde2, 0x1895ac),
        "Health" => (0xf9a3bc, 0xc3577c),
        "Entertainment" => (0xec8db1, 0xc3598d),
        "Fuel" => (0xeaca7a, 0xc39733),
        "Subscriptions" => (0x88a1ff, 0x5c75cf),
        "Bills" => (0x6cc9ce, 0x228d97),
        "Taxes" => (0xc3ac91, 0x9f7756),
        "Cash" => (0xb1cf82, 0x7d9e40),
        "Other" => (0x9eaec8, 0x75889f),
        _ => (0xa5a5af, 0x83838d),
    };
    if t.paper == 0xffffff { light } else { dark }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::ui::insights) struct Target(usize, Option<usize>);
impl Target {
    fn selection(self, branches: &[Branch]) -> Selection {
        let branch = &branches[self.0];
        Selection {
            categories: branch.category.names.clone(),
            merchants: self
                .1
                .map(|j| branch.merchants[j].names.clone())
                .unwrap_or_default(),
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
        // Keep a single purchase compact, and fit the nine most detailed
        // endpoints in the default window even if one dominates the month.
        let count = groups.iter().map(|g| g.merchants.len()).sum::<usize>();
        let mut ink = (count as f32 * 64.).min(226.);
        if height(ink) > 456. {
            let (mut lo, mut hi) = (0., ink);
            for _ in 0..12 {
                let mid = (lo + hi) * 0.5;
                if height(mid) > 456. {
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
}

impl Band {
    fn middle(self) -> f32 {
        self.to + self.width * 0.5
    }

    fn paint(self, bounds: Bounds<Pixels>, color: u32, alpha: f32, window: &mut Window) {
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
            window.paint_path(path, rgb(color).alpha(alpha));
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
        [one] => one.clone(),
        many if target.1.is_none() => format!("{} categories", many.len()),
        many if target.1 == Some(0) => format!("{} merchants", many.len()),
        many => format!("{} more", many.len()),
    }
}

struct Diagram {
    month: NaiveDate,
    total: i128,
    groups: Vec<Branch>,
    layout: Layout,
    hover: Option<Target>,
    theme: Theme,
}

impl Diagram {
    fn accent(&self, target: Target) -> u32 {
        let names = &self.groups[target.0].category.names;
        color(if names.len() == 1 { &names[0] } else { "" }, self.theme)
    }
    fn dim(&self, target: Target) -> bool {
        self.hover.is_some_and(|h| !h.related(target))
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
            .when(self.hover.is_some(), |d| d.cursor_pointer())
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |bounds, _, window, _| {
                        for &band in graph.bands(shops) {
                            let opacity = if graph.dim(band.target) {
                                0.10
                            } else if graph.hover.is_some() {
                                0.68
                            } else if graph.theme.paper == 0xffffff {
                                0.34
                            } else {
                                0.49
                            };
                            band.paint(bounds, graph.accent(band.target), opacity, window);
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
                    this.show_spending(on_click.month, target.selection(&on_click.groups), cx);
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
            .w(px(if shops { 196. } else { 138. }))
            .h_full();
        for (n, &band) in self.bands(shops).iter().enumerate() {
            let target = band.target;
            let branch = &self.groups[target.0];
            let portion = target.1.map_or(&branch.category, |j| &branch.merchants[j]);
            let label = title(portion, target);
            let accent = self.accent(target);
            let dim = self.dim(target);
            let rail = div()
                .absolute()
                .left_0()
                .top(px(band.to))
                .h(px(band.width.max(1.)))
                .w(px(7.))
                .rounded(px(1.5))
                .bg(rgb(accent))
                .opacity(if dim { 0.32 } else { 1. });
            if !shops {
                let height = band.width.max(LABEL);
                column = column.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(band.middle() - height * 0.5))
                        .h(px(height))
                        .bg(rgb(accent).alpha(if dim { 0.02 } else { 0.09 })),
                );
            }
            column = column.child(rail);

            let graph = self.clone();
            let value = money(portion.cents);
            let share = percent(portion.cents as f32 / self.total as f32);
            let hint = if portion.names.len() == 1 {
                format!("{label}  ·  {value}  ·  {share}")
            } else {
                let mut names = portion.names.iter().take(5).cloned().collect::<Vec<_>>();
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
                .pl(px(if shops { 16. } else { 19. }))
                .pr_1()
                .gap_2()
                .cursor_pointer()
                .aria_label(format!("{label}, {value}, {share}"))
                .when(portion.names.len() > 1 || label.chars().count() > 17, |r| {
                    r.tooltip(move |_, cx| cx.new(|_| ChartHint(hint.clone(), t)).into())
                })
                .opacity(if dim { 0.56 } else { 1. })
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.hover_flow(Some(target), cx)
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_spending(graph.month, target.selection(&graph.groups), cx)
                }));
            if shops {
                item = item.child(if portion.names.len() == 1 {
                    dashboard
                        .icons
                        .marks
                        .tile_size(&label, &branch.category.names[0], t, 29.)
                } else {
                    let icon = |name: &str| dashboard.icons.marks.tile_size(name, "Other", t, 20.);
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
                                .bg(rgb(t.paper))
                                .child(icon(&portion.names[0])),
                        )
                });
            }
            let value = if !dim && self.hover.is_some() {
                format!("{value} · {share}")
            } else {
                value
            };
            column = column.child(
                item.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(if shops {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::SEMIBOLD
                                })
                                .text_size(px(14.))
                                .child(label),
                        )
                        .child(t.caption(value).truncate().text_size(px(13.)).mt(px(1.))),
                ),
            );
        }
        column
    }
}

impl Dashboard {
    fn hover_flow(&mut self, next: Option<Target>, cx: &mut Context<Self>) {
        if self.filters.spending.hover != next {
            self.filters.spending.hover = next;
            cx.notify();
        }
    }
    pub(super) fn spending_flow(
        &self,
        t: Theme,
        current: &Summary,
        month: NaiveDate,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let groups = current.flow(5, 9);
        let layout = Layout::new(&groups, current.spent);
        let top = layout.categories[0].from;
        let height = layout.height;
        let graph = Rc::new(Diagram {
            month,
            total: current.spent,
            groups,
            layout,
            hover: self.filters.spending.hover,
            theme: t,
        });
        div()
            .flex()
            .mt_5()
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
                div()
                    .mt(px(top))
                    .h(px(height - 2. * top))
                    .w(px(7.))
                    .rounded(px(2.))
                    .bg(rgb(t.ink)),
            )
            .child(graph.ribbons(false, cx))
            .child(graph.labels(false, self, cx))
            .child(graph.ribbons(true, cx))
            .child(graph.labels(true, self, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Band, Branch, Layout, Portion, Target, hit};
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
        assert!(layout.height <= 457.);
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
