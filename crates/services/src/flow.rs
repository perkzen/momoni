//! Where the ribbons of the spending flow run. Both apps draw them. The sizes
//! here are vertical, so they hold at any width.
use crate::view::Selection;
use momoni_core::insights::{Branch, Portion, pretty};

/// Room between two categories.
const GAP: f32 = 12.;
/// The height every label needs.
const LABEL: f32 = 44.;
/// Room above a category's ribbon for its name.
pub const HEADING: f32 = 22.;
/// Surface showing between ribbons where they leave the total.
const SEAM: f32 = 2.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target(pub usize, pub Option<usize>);
impl Target {
    pub fn selection(self, branches: &[Branch], scope: &Selection) -> Selection {
        let branch = &branches[self.0];
        let part = self.1.map(|j| branch.parts[j].names.clone());
        let (categories, merchants) = match part {
            Some(categories) if branch.bundled() => (categories, None),
            merchants => (branch.category.names.clone(), merchants),
        };
        Selection {
            day: scope.day,
            categories,
            merchants: merchants.unwrap_or_else(|| scope.merchants.clone()),
        }
    }

    pub fn related(self, other: Self) -> bool {
        self.0 == other.0 && (self.1.is_none() || other.1.is_none() || self.1 == other.1)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub target: Target,
    pub from: f32,
    pub to: f32,
    pub width: f32,
}

pub struct Layout {
    pub height: f32,
    pub categories: Vec<Band>,
    pub merchants: Vec<Band>,
}

impl Layout {
    pub fn new(groups: &[Branch], total: i128) -> Self {
        // The entire chart shares one pixels-per-cent scale. Reserve room around
        // narrow ribbons for labels, never inflate small payments to fit text.
        let width =
            |portion: &Portion, ink: f32| ink * (portion.cents as f64 / total as f64) as f32;
        let space = |shop: &Portion, ink| (width(shop, ink) + HEADING).max(LABEL);
        let group_height =
            |g: &Branch, ink| g.parts.iter().map(|m| space(m, ink)).sum::<f32>() + GAP;
        let height = |ink| groups.iter().map(|g| group_height(g, ink)).sum::<f32>();
        // Keep a single purchase compact. The labels set the smallest possible
        // height, so leave room on top of it for the ribbons themselves.
        let count = groups.iter().map(|g| g.parts.len()).sum::<usize>();
        let limit = height(0.) + 116.;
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
        let shops_height = height(ink);
        let height = shops_height.max((count as f32 * 90.).clamp(124., 270.));
        let extra = (height - shops_height) / groups.len() as f32;
        let mut root = (height - ink - SEAM * (groups.len() - 1) as f32) * 0.5;
        let mut cursor = extra * 0.5 + GAP * 0.5;
        let mut categories = vec![];
        let mut merchants = vec![];
        for (i, g) in groups.iter().enumerate() {
            let size = width(&g.category, ink);
            // Level with its merchants, so a category with one merchant runs
            // straight and the others fan out evenly.
            let center = cursor + (group_height(g, ink) - GAP) * 0.5;
            let category = Band {
                target: Target(i, None),
                from: root,
                to: center - size * 0.5,
                width: size,
            };
            categories.push(category);
            let mut source = category.to;
            for (j, m) in g.parts.iter().enumerate() {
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
            root += size + SEAM;
        }
        Self {
            height,
            categories,
            merchants,
        }
    }

    /// Show the chart from a camera, keeping the ribbons exact for hit testing.
    pub fn project(&mut self, (scale, offset): (f32, f32)) {
        for band in self.categories.iter_mut().chain(&mut self.merchants) {
            band.from = band.from * scale + offset;
            band.to = band.to * scale + offset;
            band.width *= scale;
        }
    }
}

impl Band {
    pub fn middle(self) -> f32 {
        self.to + self.width * 0.5
    }
}

/// What the end of a ribbon is called.
pub fn title(portion: &Portion, target: Target, bundled: bool) -> String {
    match portion.names.as_slice() {
        [one] => pretty(one).into_owned(),
        many if bundled || target.1.is_none() => format!("{} categories", many.len()),
        many if target.1 == Some(0) => format!("{} merchants", many.len()),
        many => format!("{} more", many.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(shops: &[i128]) -> Branch {
        let portion = |cents| Portion {
            names: vec!["Example".into()],
            cents,
        };
        Branch {
            category: portion(shops.iter().sum()),
            parts: shops.iter().copied().map(portion).collect(),
        }
    }

    #[test]
    fn a_part_of_a_bundle_opens_as_a_category() {
        let portion = |names: &[&str]| Portion {
            names: names.iter().map(|name| name.to_string()).collect(),
            cents: 1,
        };
        let branches = [
            Branch {
                category: portion(&["Taxes"]),
                parts: vec![portion(&["FURS"])],
            },
            Branch {
                category: portion(&["Fuel", "Dining", "Health"]),
                parts: vec![portion(&["Fuel"]), portion(&["Dining", "Health"])],
            },
        ];
        let open = |target: Target| {
            let scope = target.selection(&branches, &Selection::default());
            (scope.categories.join(" "), scope.merchants.join(" "))
        };
        let of = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(open(Target(0, Some(0))), of("Taxes", "FURS"));
        assert_eq!(open(Target(1, Some(0))), of("Fuel", ""));
        assert_eq!(open(Target(1, Some(1))), of("Dining Health", ""));
        assert_eq!(open(Target(1, None)), of("Fuel Dining Health", ""));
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
        let count = groups.iter().map(|g| g.parts.len()).sum::<usize>();
        let floor = count as f32 * LABEL + groups.len() as f32 * GAP;
        assert!(layout.height <= floor + 117.);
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
}
