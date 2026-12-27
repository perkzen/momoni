//! Colors, icons and shapes, as the app's views take them.
use crate::overview::figure;
use crate::types::{Chart, Icon, Pick, Reading, Row, Tick};
use chrono::NaiveDate;
use momoni_services::{
    icons,
    view::{self, Shades, Transaction},
};
use std::fmt::Write;

pub fn color((dark, light): Shades) -> String {
    format!("light-dark(#{light:06x}, #{dark:06x})")
}

/// The same color, let through to what lies behind it.
pub fn wash(shades: Shades, alpha: u8) -> String {
    let (dark, light) = shades;
    format!("light-dark(#{light:06x}{alpha:02x}, #{dark:06x}{alpha:02x})")
}

/// The colors of words.
pub const INK: &str = "light-dark(#151517, #f7f8fa)";
pub const MUTED: &str = "light-dark(#60636d, #9da0a9)";

/// A bank's logo, always on white like the Mac's bank tiles.
pub fn bank(name: &str) -> Icon {
    let mut icon = payee(name, "Bank");
    if !icon.image.is_empty() {
        icon.ground = "#ffffff".into();
    }
    icon
}

pub fn symbol(name: &str) -> Icon {
    Icon {
        ground: "transparent".into(),
        drawing: icons::symbol(name).into(),
        ..Icon::default()
    }
}

pub fn logo(name: &str) -> Icon {
    let Some(shape) = icons::logo(name) else {
        return symbol("Bank");
    };
    let folder = match name {
        "otp" | "revolut" | "trade-republic" => "banks",
        "lang-schwarz" => "other",
        _ => "merchants",
    };
    let kind = if shape.vector { "svg" } else { "png" };
    Icon {
        image: format!("assets/{folder}/{name}.{kind}"),
        ground: shape
            .background
            .map_or_else(|| "transparent".into(), |bg| format!("#{bg:06x}")),
        width: shape.width.into(),
        height: shape.height.into(),
        ..Icon::default()
    }
}

pub fn icon(of: icons::Icon) -> Icon {
    match of {
        icons::Icon::Logo(name) => logo(name),
        icons::Icon::Initials(letters, category) => Icon {
            ground: "transparent".into(),
            letters,
            tint: wash(view::category_shades(category), 0x2e),
            ..Icon::default()
        },
        icons::Icon::Symbol(name) => symbol(name),
    }
}

pub fn payee(title: &str, category: &str) -> Icon {
    icon(icons::payee_icon(title, category))
}

pub fn coin(ticker: &str) -> Icon {
    match icons::coin(ticker) {
        Some((file, _)) => Icon {
            image: format!("assets/coins/{file}.svg"),
            ground: "transparent".into(),
            width: 40.,
            height: 40.,
            ..Icon::default()
        },
        None => match icons::initials(ticker) {
            Some(letters) => icon(icons::Icon::Initials(letters, "Other")),
            None => symbol("Wallet"),
        },
    }
}

/// A payment as a line of a list. `note` and `account` are what stand below it
/// and below its amount.
pub fn row(e: &Transaction, note: String, account: String) -> Row {
    let received = e.cents > 0 && e.category != "Transfer";
    let tone = if e.pending {
        MUTED.into()
    } else if received {
        color(view::GAIN)
    } else {
        INK.into()
    };
    let (icon, origin, moved) = match e.route {
        Some((from, to)) if from == to => (bank(to), Icon::default(), false),
        Some((from, to)) => (bank(to), bank(from), true),
        None => {
            let icon = icons::payment_icon(e).map_or_else(|| symbol("Other"), icon);
            (icon, Icon::default(), false)
        }
    };
    let (bank, slot, id) = &e.id;
    Row {
        key: format!("{bank}/{slot}/{id}"),
        icon,
        origin,
        moved,
        unbooked: e.pending,
        title: e.label.clone(),
        note,
        amount: view::signed(e.cents),
        tone,
        account,
        heading: String::new(),
    }
}

/// The balance at the end of each day, `span` days wide.
pub fn balance_chart(days: &[(NaiveDate, i64)], span: usize, width: f64, height: f64) -> Chart {
    if days.len() < 2 {
        return Chart::default();
    }
    let (floor, step, count) = view::balance_scale(days);
    let top = floor + step * count;
    // Room for the dot and the line at the edges.
    let edge = 4.;
    let y = |cents: i128| {
        let up = (cents - floor) as f64 / (top - floor) as f64;
        round(edge + (height - 2. * edge) * (1. - up))
    };
    let span = span.max(2);
    // Days that are not known yet stay empty on the left.
    let first = span.saturating_sub(days.len());
    let x = |i: usize| round((width - edge) * (first + i) as f64 / (span - 1) as f64);
    let mut line = String::new();
    for (i, (_, cents)) in days.iter().enumerate() {
        let command = if i == 0 { 'M' } else { 'L' };
        let _ = write!(line, "{command}{} {}", x(i), y((*cents).into()));
    }
    let last = days.len() - 1;
    let area = format!("{line}L{} {height}L{} {height}Z", x(last), x(0));
    let mut grid = String::new();
    let ticks = (0..=count)
        .map(|tick| {
            let cents = floor + step * tick;
            let _ = write!(grid, "M0 {}H{width}", y(cents));
            Tick {
                key: tick.to_string(),
                y: y(cents),
                label: view::tick_label(cents),
            }
        })
        .collect();
    let readings = days
        .iter()
        .enumerate()
        .map(|(i, (date, cents))| Reading {
            key: i.to_string(),
            x: x(i),
            y: y((*cents).into()),
            date: date.format("%-d %b %Y").to_string(),
            amount: figure(view::money((*cents).into())),
        })
        .collect();
    // Few enough to stand apart on a phone.
    let count = days.len().min(4);
    let format = if days.len() > 300 { "%b %Y" } else { "%-d %b" };
    let dates = (0..count)
        .map(|n| {
            let i = n * last / (count - 1).max(1);
            Pick {
                value: n.to_string(),
                label: days[i].0.format(format).to_string(),
            }
        })
        .collect();
    Chart {
        shown: true,
        width,
        height,
        dot_x: x(last),
        dot_y: y(days[last].1.into()),
        line,
        area,
        grid,
        ticks,
        dates,
        first: x(0),
        step: (width - edge) / (span - 1) as f64,
        readings,
    }
}

/// The ring of all investments: the Mac's sizes, without the lift on hover.
pub const RING: f64 = 194.;
const BAND: f64 = 17.;
const GAP: f64 = 4.;
const CORNER: f64 = 5.;

/// One arc of the ring for every share, as a band with rounded corners. Empty
/// where there is nothing to draw.
pub fn ring(shares: &[f32]) -> Vec<String> {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    let center = RING / 2.;
    let (outer, inner) = (center, center - BAND);
    let only = shares.iter().filter(|s| **s > 0.).count() == 1;
    let gap = GAP / (outer - BAND / 2.);
    let arcs = view::arcs(shares).into_iter();
    arcs.map(|(start, length)| {
        // One part is the whole ring. An arc would leave a notch where it meets itself.
        if only && length > 0. {
            let (top, low) = (center - inner, center + inner);
            return format!(
                "M{center} 0A{outer} {outer} 0 1 1 {center} {RING}A{outer} {outer} 0 1 1 {center} 0Z\
                 M{center} {top}A{inner} {inner} 0 1 0 {center} {low}A{inner} {inner} 0 1 0 {center} {top}Z"
            );
        }
        let from = f64::from(start) * TAU + gap / 2. - FRAC_PI_2;
        let to = f64::from(start + length) * TAU - gap / 2. - FRAC_PI_2;
        if to - from <= 0.004 {
            return String::new();
        }
        let at = |radius: f64, angle: f64| {
            let x = center + radius * angle.cos();
            let y = center + radius * angle.sin();
            format!("{x:.2} {y:.2}")
        };
        let corner = CORNER.min((to - from) * (inner + outer) / 4.);
        let (far, near) = (corner / outer, corner / inner);
        let long = |sweep: f64| u8::from(sweep > PI);
        format!(
            "M{}A{outer} {outer} 0 {} 1 {}Q{} {}L{}Q{} {}A{inner} {inner} 0 {} 0 {}Q{} {}L{}Q{} {}Z",
            at(outer, from + far),
            long(to - from - 2. * far),
            at(outer, to - far),
            at(outer, to),
            at(outer - corner, to),
            at(inner + corner, to),
            at(inner, to),
            at(inner, to - near),
            long(to - from - 2. * near),
            at(inner, from + near),
            at(inner, from),
            at(inner + corner, from),
            at(outer - corner, from),
            at(outer, from),
            at(outer, from + far),
        )
    })
    .collect()
}

pub fn round(n: f64) -> f64 {
    (n * 10.).round() / 10.
}
