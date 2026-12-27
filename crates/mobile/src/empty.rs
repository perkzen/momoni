//! The picture of a month in which nothing happened, in the Mac's shapes. A
//! month has another shape each time, so it is drawn here and not on the screen.
use crate::types::Days;
use chrono::{Datelike, NaiveDate};
use std::cmp::Ordering;

/// Rounded squares or bars: where each day is, and how large it is.
fn draw(month: NaiveDate, today: NaiveDate, day: impl Fn(u32) -> (u32, u32), size: Shape) -> Days {
    let first = month.with_day(1).expect("a first day");
    let count = u32::from(first.num_days_in_month());
    let (w, h, r) = size.day;
    let mut out = Days::default();
    for n in 0..count {
        let (column, line) = day(n);
        let x = f64::from(column) * (w + size.gap);
        let y = f64::from(line) * (h + size.gap);
        let path = match (first + chrono::Days::new(n.into())).cmp(&today) {
            Ordering::Less => &mut out.past,
            Ordering::Equal => &mut out.today,
            Ordering::Greater => &mut out.ahead,
        };
        path.push_str(&format!(
            "M{} {y}h{}a{r} {r} 0 0 1 {r} {r}v{}a{r} {r} 0 0 1 -{r} {r}h-{}a{r} {r} 0 0 1 -{r} -{r}v-{}a{r} {r} 0 0 1 {r} -{r}Z",
            x + r,
            w - 2. * r,
            h - 2. * r,
            w - 2. * r,
            h - 2. * r,
        ));
        out.width = out.width.max(x + w);
        out.height = out.height.max(y + h);
    }
    out
}

struct Shape {
    /// The width and height of a day, and how round it is.
    day: (f64, f64, f64),
    gap: f64,
}

/// The page of a calendar, with weeks from Monday.
pub fn calendar(month: NaiveDate, today: NaiveDate) -> Days {
    let first = month.with_day(1).expect("a first day");
    let before = first.weekday().num_days_from_monday();
    let size = Shape {
        day: (26., 26., 8.),
        gap: 8.,
    };
    let mut out = draw(month, today, |n| ((before + n) % 7, (before + n) / 7), size);
    // Also for a February that has no Sunday in its last week.
    out.width = 230.;
    out
}

/// The days in a row, for a card that already has a name and a total.
pub fn row(month: NaiveDate, today: NaiveDate) -> Days {
    let size = Shape {
        day: (5., 22., 2.5),
        gap: 4.,
    };
    draw(month, today, |n| (n, 0), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_shows_every_day_once() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
        // It starts on a Sunday, so it needs six weeks.
        let page = calendar(day(1), day(10));
        let count = |path: &str| path.matches('Z').count();
        assert_eq!(
            [&page.past, &page.today, &page.ahead].map(|p| count(p)),
            [9, 1, 20]
        );
        assert_eq!((page.width, page.height), (230., 6. * 26. + 5. * 8.));
        assert!(page.past.starts_with("M212 0h10"), "{}", page.past);

        let next = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let bars = row(day(1), next);
        assert_eq!(count(&bars.past), 30);
        assert!(bars.today.is_empty() && bars.ahead.is_empty());
        assert_eq!((bars.width, bars.height), (30. * 9. - 4., 22.));
    }
}
