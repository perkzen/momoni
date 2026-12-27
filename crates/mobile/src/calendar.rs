//! The Mac's small calendar, to pick the first and the last day of something.
use crate::types::{Calendar, CalendarDay, CalendarMonth, Week};
use chrono::{Datelike, Days, Months, NaiveDate};

fn first_of(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.day0().into())
}

impl Calendar {
    /// `known` are the first and the last day that can be picked, and `picked`
    /// the days that show as such. `month` is any day of the month on show.
    pub fn new(
        known: (NaiveDate, NaiveDate),
        picked: Option<(NaiveDate, NaiveDate)>,
        month: Option<NaiveDate>,
    ) -> Self {
        let (first, today) = known;
        let last = picked.map_or(today, |(_, to)| to);
        let month = first_of(month.unwrap_or(last).clamp(first, today));
        let shows = |at: NaiveDate| {
            let able = at >= first_of(first) && at <= today;
            if able { at.to_string() } else { String::new() }
        };
        let january = month - Months::new(month.month0());
        let top = month - Days::new(month.weekday().num_days_from_monday().into());
        let cell = |day: NaiveDate| {
            if first_of(day) != month {
                return CalendarDay {
                    key: day.to_string(),
                    ..CalendarDay::default()
                };
            }
            let band = picked.filter(|(from, to)| (*from..=*to).contains(&day));
            CalendarDay {
                key: day.to_string(),
                label: day.day().to_string(),
                name: day.format("%-d %B %Y").to_string(),
                able: (first..=today).contains(&day),
                end: picked.is_some_and(|(from, to)| day == from || day == to),
                before: band.is_some_and(|(from, _)| day != from),
                after: band.is_some_and(|(_, to)| day != to),
            }
        };
        Self {
            title: month.format("%B %Y").to_string(),
            year: month.format("%Y").to_string(),
            month: month.to_string(),
            previous: shows(month - Months::new(1)),
            next: shows(month + Months::new(1)),
            // December of the year before, and January of the next one. A month
            // before the first payment moves up to it.
            previous_year: if january > first {
                (january - Months::new(1)).to_string()
            } else {
                String::new()
            },
            next_year: shows(january + Months::new(12)),
            // Always six weeks, so the panel keeps its height.
            weeks: (0..6)
                .map(|week| Week {
                    key: week.to_string(),
                    days: (0..7)
                        .map(|day| cell(top + Days::new(week * 7 + day)))
                        .collect(),
                })
                .collect(),
            months: (0..12)
                .map(|n| {
                    let at = january + Months::new(n);
                    CalendarMonth {
                        key: at.to_string(),
                        label: at.format("%b").to_string(),
                        name: at.format("%B %Y").to_string(),
                        able: !shows(at).is_empty(),
                    }
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn a_month_shows_what_can_be_picked_and_what_is() {
        let known = (day("2025-11-20"), day("2026-12-27"));
        let picked = Some((day("2026-12-04"), day("2026-12-06")));
        let page = Calendar::new(known, picked, None);
        assert_eq!(page.title, "December 2026");
        assert_eq!(
            (page.previous.as_str(), page.next.as_str()),
            ("2026-11-01", "")
        );
        assert_eq!(
            (page.previous_year.as_str(), page.next_year.as_str()),
            ("2025-12-01", "")
        );
        assert_eq!(page.weeks.len(), 6);
        assert!(page.weeks.iter().all(|week| week.days.len() == 7));
        let days: Vec<_> = page.weeks.iter().flat_map(|week| &week.days).collect();
        let shown: Vec<_> = days.iter().filter(|d| !d.label.is_empty()).collect();
        // It starts on a Tuesday.
        assert!(days[0].label.is_empty() && days[1].label == "1");
        assert_eq!(shown.len(), 31);
        assert_eq!(shown.iter().filter(|d| d.able).count(), 27);
        let band: Vec<_> = shown[2..7]
            .iter()
            .map(|d| (d.before, d.end, d.after))
            .collect();
        let none = (false, false, false);
        let (from, to) = ((false, true, true), (true, true, false));
        assert_eq!(band, [none, from, (true, false, true), to, none]);

        // Back to where the payments start, and no further.
        let page = Calendar::new(known, None, Some(day("2020-01-01")));
        assert_eq!(page.title, "November 2025");
        assert!(page.previous.is_empty() && page.previous_year.is_empty());
        assert_eq!(page.next_year, "2026-01-01");
        let able: Vec<_> = page.months.iter().filter(|m| m.able).collect();
        assert_eq!(able.len(), 2);
    }

    #[test]
    fn one_day_is_a_range_without_a_band() {
        let one = day("2026-12-04");
        let page = Calendar::new((one, day("2026-12-27")), Some((one, one)), None);
        let days = page.weeks.iter().flat_map(|week| &week.days);
        let end: Vec<_> = days.filter(|d| d.end).collect();
        assert_eq!(end.len(), 1);
        assert!(!end[0].before && !end[0].after);
    }
}
