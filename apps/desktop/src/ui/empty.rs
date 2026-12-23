//! What a page shows while it has nothing yet: a quiet picture of what it will
//! be, and the one thing to do next.
use super::{
    Motion,
    components::{card, feature_card, mark, row},
    screens::arc,
    theme::{Account, Theme},
};
use crate::Dashboard;
use chrono::{Datelike, Days, Local, NaiveDate};
use gpui::{prelude::*, *};
use std::{cmp::Ordering, f32::consts::PI};

const HEIGHT: f32 = 200.;
const TILE: f32 = 52.;

/// The picture above the words. Colour only comes from logos, and from what has
/// the same colour on the real page.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scene {
    /// Banks that flow into Momoni.
    Accounts,
    Payments,
    Spending,
    Investments,
    /// A month in which nothing happened, by its first day.
    Month(NaiveDate),
    Search,
}

/// Something in the picture sets off a little after what is before it. All are
/// there after `TIME`.
pub(super) const TIME: f32 = 0.29;
const STEP: f32 = 0.03;

fn there(motion: &Motion, step: usize) -> f32 {
    1. - motion.late(STEP * step as f32)
}

/// A band that bends from one height to another. `from` and `to` are its upper
/// edges, measured from the top.
fn ribbon(b: Bounds<Pixels>, x: (f32, f32), y: (f32, f32), width: (f32, f32)) -> Option<Path> {
    let at = |x: f32, y: f32| b.origin + point(px(x), px(y));
    let mid = (x.0 + x.1) / 2.;
    let mut path = PathBuilder::fill();
    path.move_to(at(x.0, y.0));
    path.cubic_bezier_to(at(x.1, y.1), at(mid, y.0), at(mid, y.1));
    path.line_to(at(x.1, y.1 + width.1));
    path.cubic_bezier_to(
        at(x.0, y.0 + width.0),
        at(mid, y.1 + width.1),
        at(mid, y.0 + width.0),
    );
    path.close();
    path.build().ok()
}

fn across(from: Rgba, to: Rgba) -> Background {
    linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.))
}

/// Paints below everything else in the picture.
fn drawing(paint: impl FnOnce(Bounds<Pixels>, &mut Window) + 'static) -> impl IntoElement {
    canvas(|_, _, _| (), move |b, _, window, _| paint(b, window))
        .absolute()
        .inset_0()
        .size_full()
}

/// A line of text that is not there yet.
fn blank(t: Theme, width: f32, height: f32, strength: f32) -> Div {
    div()
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .bg(rgb(t.ink).alpha(strength))
}

fn frame(width: f32) -> Div {
    div()
        .relative()
        .flex_shrink_0()
        .w(px(width))
        .max_w_full()
        .h(px(HEIGHT))
}

/// Something that lies above the card, like a payment or the icon of the app.
fn lifted(t: Theme, d: Div) -> Div {
    let (top, bottom, edge) = if t.light() {
        (0xffffff, 0xf7f8fa, 0.07)
    } else {
        (0x3d3f46, 0x2b2c32, 0.1)
    };
    d.bg(linear_gradient(
        180.,
        linear_color_stop(rgb(top), 0.),
        linear_color_stop(rgb(bottom), 1.),
    ))
    .border_1()
    .border_color(rgb(t.ink).alpha(edge))
    .shadow(vec![BoxShadow {
        color: hsla(0., 0., 0., if t.light() { 0.09 } else { 0.32 }),
        offset: point(px(0.), px(10.)),
        blur_radius: px(24.),
        spread_radius: px(-6.),
        inset: false,
    }])
}

impl Dashboard {
    pub(super) fn scene(&self, scene: Scene, t: Theme) -> Div {
        match scene {
            Scene::Accounts => self.accounts_scene(t),
            Scene::Payments => self.payments_scene(t),
            Scene::Spending => self.spending_scene(t),
            Scene::Investments => self.investments_scene(t),
            Scene::Month(month) => month_scene(month, t, &self.scene),
            Scene::Search => self.search_scene(t),
        }
    }

    fn accounts_scene(&self, t: Theme) -> Div {
        const WIDTH: f32 = 560.;
        const ICON: f32 = 92.;
        const BAND: f32 = 13.;
        /// How far the middle of a bank is from the middle of the picture.
        const AWAY: (f32, f32) = (214., 58.);
        let middle = (WIDTH / 2., HEIGHT / 2.);
        let shown = there(&self.scene, 1);
        let ink = rgb(t.ink);
        let strong = if t.light() { 0.3 } else { 0.5 };
        let bands = drawing(move |b, window| {
            // Rounds that spread from the icon and fade.
            for (i, alpha) in [0.075, 0.045, 0.02].into_iter().enumerate() {
                let edge = ICON + 34. * (i + 1) as f32 * shown;
                let origin = b.origin + point(px(middle.0 - edge / 2.), px(middle.1 - edge / 2.));
                window.paint_quad(quad(
                    Bounds::new(origin, size(px(edge), px(edge))),
                    px(edge * 0.29),
                    ink.alpha(alpha * 0.45),
                    px(1.),
                    ink.alpha(alpha * shown),
                    BorderStyle::default(),
                ));
            }
            for (side, up) in [(-1., true), (-1., false), (1., true), (1., false)] {
                let bank = middle.0 + side * (AWAY.0 - TILE / 2. + 4.);
                let icon = middle.0 + side * (ICON / 2. - 4.);
                // It grows from the bank to the icon.
                let end = bank + (icon - bank) * shown;
                let from = middle.1 + if up { -AWAY.1 } else { AWAY.1 } - BAND / 2.;
                let to = middle.1 + if up { -BAND - 1.5 } else { 1.5 };
                let to = from + (to - from) * shown;
                let (weak, full) = (ink.alpha(0.05), ink.alpha(strong));
                let (x, y, fill) = if side < 0. {
                    ((bank, end), (from, to), across(weak, full))
                } else {
                    ((end, bank), (to, from), across(full, weak))
                };
                if let Some(path) = ribbon(b, x, y, (BAND, BAND)) {
                    window.paint_path(path, fill);
                }
            }
        });
        let bank = |i: usize, tile: Div| {
            let side = if i < 2 { -1. } else { 1. };
            let up = if i.is_multiple_of(2) { -1. } else { 1. };
            let there = there(&self.scene, i);
            div()
                .absolute()
                .left(px(
                    middle.0 + side * (AWAY.0 + 10. * (1. - there)) - TILE / 2.
                ))
                .top(px(middle.1 + up * AWAY.1 - TILE / 2.))
                .opacity(there)
                .child(tile)
        };
        let icon = row()
            .size(px(ICON))
            .justify_center()
            .rounded(px(ICON * 0.27))
            .bg(linear_gradient(
                165.,
                linear_color_stop(rgb(0x34363c), 0.),
                linear_color_stop(rgb(0x0c0d0f), 0.8),
            ))
            .border_1()
            .border_color(rgba(0xffffff2b))
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., if t.light() { 0.25 } else { 0.5 }),
                offset: point(px(0.), px(14.)),
                blur_radius: px(30.),
                spread_radius: px(-8.),
                inset: false,
            }])
            .child(mark(1.55));
        frame(WIDTH)
            .child(bands)
            .child(bank(0, self.icons.tile_size(0, TILE)))
            .child(bank(1, self.icons.tile_size(1, TILE)))
            .child(bank(2, self.icons.tile_size(2, TILE)))
            .child(bank(3, self.icons.marks.binance(TILE)))
            .child(
                div()
                    .absolute()
                    .left(px(middle.0 - ICON / 2.))
                    .top(px(middle.1 - ICON / 2.))
                    .child(icon),
            )
    }

    /// A payment without words, between others that lie further back.
    fn payments_scene(&self, t: Theme) -> Div {
        const WIDTH: f32 = 470.;
        let rows = [
            ("Spotify", "Subscriptions", -34., (92., 58.), 0.5),
            ("IKEA", "Shopping", 34., (124., 76.), 1.),
            ("Lidl", "Groceries", -10., (78., 64.), 0.5),
        ];
        frame(WIDTH).children(rows.into_iter().enumerate().map(|(i, row)| {
            let (name, category, side, words, strength) = row;
            let there = there(&self.scene, i);
            let logo = self.icons.marks.tile_size(name, category, t, 40.);
            payment(t, logo, words)
                .absolute()
                .w(px(396.))
                .left(px((WIDTH - 396.) / 2. + side))
                .top(px(2. + 66. * i as f32 + 12. * (1. - there)))
                .opacity(there)
                .child(veil(t, 1. - strength))
        }))
    }

    /// The month runs into categories, like on the real page.
    fn spending_scene(&self, t: Theme) -> Div {
        const WIDTH: f32 = 600.;
        const ICON: f32 = 34.;
        let parts = [
            ("Bills", 38.),
            ("Shopping", 26.),
            ("Groceries", 21.),
            ("Travel", 15.),
            ("Dining", 10.),
        ];
        let total: f32 = parts.iter().map(|(_, width)| width).sum();
        // One line per icon, which its band ends in the middle of.
        let line = (HEIGHT - ICON) / (parts.len() - 1) as f32;
        let mut start = (HEIGHT - total) / 2.;
        let mut middle = ICON / 2.;
        let bands = parts.map(|(name, width)| {
            let band = (name, width, start, middle - width / 2.);
            start += width;
            middle += line;
            band
        });
        let motion = self.scene;
        let flow = drawing(move |b, window| {
            for (i, (name, width, from, to)) in bands.into_iter().enumerate() {
                let shown = there(&motion, i);
                let end = (WIDTH - ICON - 14.) * shown;
                let color = rgb(t.category(name));
                let path = ribbon(
                    b,
                    (0., end),
                    (from, from + (to - from) * shown),
                    (width, width),
                );
                if let Some(path) = path {
                    window.paint_path(path, across(color.alpha(0.), color.alpha(0.92)));
                }
            }
        });
        frame(WIDTH)
            .child(flow)
            .children(
                bands
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, width, _, to))| {
                        let there = there(&self.scene, i + 1);
                        div()
                            .absolute()
                            .right_0()
                            .top(px(to + (width - ICON) / 2.))
                            .opacity(there)
                            .child(self.icons.marks.badge(name, t, ICON))
                    }),
            )
    }

    /// The upper half of the ring, with a figure inside.
    fn investments_scene(&self, t: Theme) -> Div {
        const OUTER: f32 = 188.;
        const BAND: f32 = 27.;
        let parts = [
            (Account::Shares, 0.47),
            (Account::Coins, 0.22),
            (Account::Inr, 0.31),
        ];
        let shown = there(&self.scene, 0);
        let ring = drawing(move |b, window| {
            let center = b.origin + point(px(OUTER + 6.), px(HEIGHT - 4.));
            let gap = 5. / (OUTER - BAND / 2.);
            let mut start = 0.;
            for (account, share) in parts {
                let from = PI + start * PI * shown + gap / 2.;
                start += share;
                let to = PI + start * PI * shown - gap / 2.;
                if to - from > 0.01
                    && let Ok(path) = arc(center, OUTER - BAND, OUTER, from, to).build()
                {
                    let color = rgb(t.account(account));
                    window.paint_path(
                        path,
                        linear_gradient(
                            180.,
                            linear_color_stop(color, 0.),
                            linear_color_stop(color.alpha(0.5), 1.),
                        ),
                    );
                }
            }
        });
        let words = there(&self.scene, 3);
        frame(2. * OUTER + 12.).child(ring).child(
            div()
                .absolute()
                .bottom(px(14.))
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .opacity(words)
                .child(blank(t, 60., 9., 0.12))
                .child(blank(t, 158., 26., 0.24))
                .child(blank(t, 84., 9., 0.12)),
        )
    }

    fn search_scene(&self, t: Theme) -> Div {
        const LENS: f32 = 84.;
        let there = there(&self.scene, 1);
        let blank_logo = || blank(t, 40., 40., 0.09).rounded(px(12.));
        let rows = [(-26., (92., 58.)), (26., (124., 76.))];
        frame(430.)
            .h(px(150.))
            .children(rows.into_iter().enumerate().map(|(i, (side, words))| {
                payment(t, blank_logo(), words)
                    .absolute()
                    .w(px(370.))
                    .left(px(30. + side))
                    .top(px(8. + 70. * i as f32))
                    .child(veil(t, 0.55))
            }))
            .child(
                lifted(t, row())
                    .absolute()
                    .left(px((430. - LENS) / 2.))
                    .top(px((150. - LENS) / 2. + 8. * (1. - there)))
                    .size(px(LENS))
                    .justify_center()
                    .rounded_full()
                    .child(self.icons.marks.symbol("Search", 34.)),
            )
    }

    /// The picture, what the page is for, and what comes below as children.
    pub(super) fn empty_page(
        &self,
        scene: Scene,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        t: Theme,
    ) -> Div {
        card(t)
            .flex()
            .flex_col()
            .items_center()
            .px_5()
            .pt(px(46.))
            .pb(px(48.))
            .child(self.scene(scene, t))
            .child(words(title, detail, t).mt(px(30.)))
    }

    /// For a page with other things on it: one row instead of a picture.
    pub(super) fn empty_row(
        &self,
        icon: Div,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        t: Theme,
    ) -> Div {
        feature_card(t).child(empty_line(icon, title, detail, t))
    }
}

/// An icon with a name and what to expect.
pub(super) fn empty_line(
    icon: Div,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    t: Theme,
) -> Div {
    row().gap_3().flex_wrap().child(icon).child(
        div()
            .flex_1()
            .min_w(px(180.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
            .child(t.caption(detail).mt(px(2.)).text_size(px(13.))),
    )
}

/// Pushes something back into its card. Unlike opacity it keeps logos clean,
/// where the colour of their tile would shine through.
fn veil(t: Theme, strength: f32) -> Div {
    div()
        .absolute()
        .inset(px(-1.))
        .rounded(px(18.))
        .bg(rgb(t.rail).alpha(strength))
}

/// A card with a logo, and lines where its words will be.
fn payment(t: Theme, logo: Div, words: (f32, f32)) -> Div {
    lifted(t, row())
        .h(px(62.))
        .px(px(12.))
        .gap(px(13.))
        .rounded(px(18.))
        .child(logo)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(blank(t, words.0, 9., 0.26))
                .child(blank(t, words.1, 7., 0.12)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(8.))
                .child(blank(t, 52., 9., 0.26))
                .child(blank(t, 34., 7., 0.12)),
        )
}

/// How visible a day is: today stands out, and days to come are fainter.
fn day_strength(day: NaiveDate, today: NaiveDate) -> f32 {
    match day.cmp(&today) {
        Ordering::Less => 0.17,
        Ordering::Equal => 0.85,
        Ordering::Greater => 0.06,
    }
}

/// The page of a calendar for a month, which starts on Monday.
fn month_scene(month: NaiveDate, t: Theme, motion: &Motion) -> Div {
    const DAY: f32 = 26.;
    const GAP: f32 = 8.;
    let before = month.weekday().num_days_from_monday() as usize;
    let days = month.num_days_in_month() as usize;
    let today = Local::now().date_naive();
    let edge = 7. * DAY + 6. * GAP;
    div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .gap(px(GAP))
        .w(px(edge))
        .children((0..before + days).map(|i| {
            let cell = div().size(px(DAY)).flex_shrink_0();
            let Some(n) = i.checked_sub(before) else {
                return cell;
            };
            let day = month + Days::new(n as u64);
            // Weeks appear one after the other.
            cell.rounded(px(8.))
                .bg(rgb(t.ink).alpha(day_strength(day, today) * 0.85))
                .opacity(there(motion, i / 7))
        }))
}

/// The days of a month in a row, for a card that already has a name and a total.
pub(super) fn quiet(
    month: NaiveDate,
    t: Theme,
    motion: &Motion,
    text: impl Into<SharedString>,
) -> Div {
    let today = Local::now().date_naive();
    let shown = there(motion, 1);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .overflow_hidden()
        .child(
            row()
                .gap(px(4.))
                .children((0..month.num_days_in_month()).map(|n| {
                    let strength = day_strength(month + Days::new(n.into()), today);
                    div()
                        .w(px(5.))
                        .h(px(8. + 14. * shown))
                        .rounded_full()
                        .bg(rgb(t.ink).alpha(strength))
                })),
        )
        .child(t.caption(text).text_center())
}

pub(super) fn words(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    t: Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .child(
            div()
                .text_size(px(25.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(
            t.caption(detail)
                .mt(px(6.))
                .max_w(px(460.))
                .text_size(px(15.)),
        )
}
