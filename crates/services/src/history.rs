//! Joins what a bank shares now with the payments saved earlier. Banks share
//! about 90 days, so older payments are only on this Mac.
use chrono::{DateTime, Days, NaiveDate};
use momoni_core::{Activity, insights::booking_date};
use momoni_storage::Span;
use std::collections::{HashMap, HashSet};

/// A refresh asks for this many days before today.
pub(crate) const WINDOW: u64 = 89;

fn day(at: i64) -> Option<NaiveDate> {
    Some(DateTime::from_timestamp(at, 0)?.date_naive())
}

fn first(rows: &[Activity]) -> Option<NaiveDate> {
    rows.iter()
        .filter(|row| row.settled)
        .filter_map(booking_date)
        .min()
}

/// Bookings change in their first weeks only. In this time the bank is right.
const OPEN: u64 = 30;
/// A bank can choose payments by the day of purchase, which is some days before
/// the booking. So its first days may lack payments that Momoni has.
const EDGE: u64 = 10;

/// What the bank shares replaces what is saved, except for older booked
/// payments that it left out. Those stay. Pending ones never do, since they get
/// booked or disappear.
pub(crate) fn merge(saved: &[Activity], shared: &[Activity], today: NaiveDate) -> Vec<Activity> {
    let edge = first(shared)
        .map(|oldest| (oldest + Days::new(EDGE)).min(today - Days::new(OPEN)))
        .unwrap_or(NaiveDate::MAX);
    let mut old: Vec<_> = saved
        .iter()
        .filter(|row| row.settled && booking_date(row).is_some_and(|date| date < edge))
        .collect();
    // The same payment has the same reference, also when the bank moved it to
    // another day. Much later it is another payment, since some banks use a
    // reference again. Otherwise count equal amounts on the same day, because
    // references can change when access is renewed.
    let mut left: Vec<_> = shared.iter().filter(|row| row.settled).collect();
    let same: HashMap<_, _> = left
        .iter()
        .filter(|row| row.id.starts_with("ref:"))
        .map(|row| ((row.id.as_str(), row.cents), row.timestamp))
        .collect();
    let mut found = HashSet::new();
    old.retain(|row| {
        let known = same
            .get(&(row.id.as_str(), row.cents))
            .is_some_and(|at| at.abs_diff(row.timestamp) <= OPEN * 86_400);
        if known {
            found.insert(row.id.as_str());
        }
        !known
    });
    left.retain(|row| !found.contains(row.id.as_str()));
    let mut equal: HashMap<(i64, i64), usize> = HashMap::new();
    for row in left {
        *equal.entry((row.timestamp, row.cents)).or_default() += 1;
    }
    old.retain(|row| match equal.get_mut(&(row.timestamp, row.cents)) {
        Some(count) if *count > 0 => {
            *count -= 1;
            false
        }
        _ => true,
    });
    let mut rows = shared.to_vec();
    let mut ids: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    for row in old {
        let mut row = row.clone();
        // Some banks use a reference again, and a payment without one only has
        // a number from the answer it came in.
        if !ids.insert(row.id.clone()) {
            let name = format!("old:{}:{}", row.timestamp, row.id);
            row.id = (0..)
                .map(|n| format!("{name}:{n}"))
                .find(|id| !ids.contains(id))
                .expect("a free id");
            ids.insert(row.id.clone());
        }
        rows.push(row);
    }
    rows.sort_by(|a, b| (b.timestamp, a.settled, &a.id).cmp(&(a.timestamp, b.settled, &b.id)));
    rows
}

/// What is known without a hole after `shared` was read at `now`. `read` is the
/// time before that.
pub(crate) fn span(
    before: Span,
    read: Option<i64>,
    saved: &[Activity],
    shared: &[Activity],
    now: i64,
) -> Span {
    let through = Some(now);
    let oldest = first(shared);
    let asked = day(now).map(|today| today - Days::new(WINDOW));
    let start = oldest.into_iter().chain(asked).min();
    let kept = first(saved).is_some_and(|date| Some(date) < start);
    let joined = read.and_then(day) >= start;
    let at = |date: NaiveDate| date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp();
    let from = match (kept, joined, before.from) {
        (false, ..) => None,
        (true, true, None) => None,
        (true, true, Some(from)) => Some(start.map_or(from, |s| from.min(at(s)))),
        (true, false, _) => oldest.or(start).map(at),
    };
    Span { from, through }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(date: &str) -> i64 {
        let date: NaiveDate = date.parse().unwrap();
        date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp()
    }
    fn row(id: &str, date: &str, cents: i64) -> Activity {
        Activity {
            id: id.into(),
            timestamp: at(date),
            title: "Shop".into(),
            cents,
            settled: !id.starts_with("pending:"),
            ..Default::default()
        }
    }
    fn seen(rows: &[Activity]) -> Vec<(NaiveDate, i64)> {
        rows.iter()
            .map(|r| (booking_date(r).unwrap(), r.cents))
            .collect()
    }
    fn join(saved: &[Activity], shared: &[Activity]) -> Vec<Activity> {
        merge(saved, shared, "2026-04-01".parse().unwrap())
    }
    fn unique(rows: &[Activity]) {
        let ids: HashSet<_> = rows.iter().map(|r| &r.id).collect();
        assert_eq!(ids.len(), rows.len(), "{rows:?}");
    }

    #[test]
    fn payments_stay_when_the_bank_stops_sharing_them() {
        // Two equal purchases on one day are two payments.
        let all = [
            row("row:0", "2026-01-01", -5),
            row("row:1", "2026-01-02", -7),
            row("row:2", "2026-01-02", -7),
            row("ref:a", "2026-01-03", -9),
            row("row:3", "2026-01-04", 20),
        ];
        let mut saved = all.to_vec();
        for skip in [1, 1, 3, 4, 4] {
            let mut shared = all[skip..].to_vec();
            // The numbers start again in every answer.
            for (n, r) in shared.iter_mut().enumerate() {
                if r.id.starts_with("row:") {
                    r.id = format!("row:{n}");
                }
            }
            saved = join(&saved, &shared);
            unique(&saved);
            let mut expected = seen(&all);
            expected.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
            assert_eq!(seen(&saved), expected, "without the first {skip}");
        }
        assert_eq!(join(&saved, &[]).len(), 5, "an empty answer");
        assert_eq!(join(&[], &all).len(), 5, "a first answer");
    }

    #[test]
    fn the_bank_decides_about_the_days_it_shares() {
        let saved = [
            row("ref:old", "2026-01-01", -1),
            row("ref:gone", "2026-03-20", -2),
            row("pending:ref:b", "2026-02-03", -3),
            row("pending:old", "2026-01-01", -4),
        ];
        let shared = [
            row("ref:first", "2026-02-01", -6),
            row("ref:b", "2026-02-04", -3),
        ];
        let rows = join(&saved, &shared);
        let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["ref:b", "ref:first", "ref:old"]);
    }

    #[test]
    fn a_late_booking_survives_a_bank_that_goes_by_the_purchase() {
        // Bought before the first day the bank shares, but booked after it.
        let late = row("ref:late", "2026-01-13", -4);
        let shared = [
            row("ref:a", "2026-01-12", -1),
            row("ref:b", "2026-01-13", -4),
        ];
        let saved = [late.clone(), shared[1].clone(), shared[0].clone()];
        let rows = join(&saved, &shared);
        assert_eq!(rows.len(), 3);
        assert!(rows.contains(&late));
        // With new references for the same payments, none is counted twice.
        let mut renamed = shared.to_vec();
        renamed.iter_mut().for_each(|r| r.id.push('x'));
        assert_eq!(join(&saved, &renamed).len(), 3);
    }

    #[test]
    fn a_reference_is_one_payment_unless_the_bank_uses_it_again() {
        let shared = [row("ref:1", "2026-02-01", -5)];
        // Booked a day earlier until the bank moved it.
        let rows = join(&[row("ref:1", "2026-01-31", -5)], &shared);
        assert_eq!(rows, shared);
        for cents in [-80, -5] {
            let mut rows = vec![row("ref:1", "2025-01-31", cents)];
            for _ in 0..3 {
                rows = join(&rows, &shared);
                assert_eq!(rows.len(), 2);
                unique(&rows);
            }
        }
    }

    #[test]
    fn half_a_day_never_replaces_a_whole_one() {
        let saved = [
            row("row:0", "2026-01-01", -1),
            row("row:1", "2026-01-01", -2),
            row("row:2", "2026-01-02", -3),
        ];
        let shared = [
            row("row:0", "2026-01-01", -2),
            row("row:1", "2026-01-02", -3),
        ];
        let rows = join(&saved, &shared);
        unique(&rows);
        assert_eq!(rows.iter().map(|r| r.cents).sum::<i64>(), -6);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn days_that_were_never_read_leave_a_hole() {
        let saved = [row("a", "2026-01-01", 1), row("b", "2026-02-01", 1)];
        let shared = [row("c", "2026-08-01", 1)];
        let read = |last: &str, before, now: &str| {
            span(before, Some(at(last)), &saved, &shared, at(now)).from
        };
        let none = Span::default();
        assert_eq!(read("2026-07-01", none, "2026-08-10"), None);
        let hole = read("2026-02-01", none, "2026-08-10");
        assert_eq!(hole, Some(at("2026-08-01")));
        // It stays until the bank shares the days before it.
        let known = Span {
            from: hole,
            through: None,
        };
        assert_eq!(
            read("2026-08-09", known, "2026-08-10"),
            Some(at("2026-05-13"))
        );
        let all = [row("z", "2025-12-01", 1)];
        let whole = span(
            known,
            Some(at("2026-08-09")),
            &saved,
            &all,
            at("2026-08-10"),
        );
        assert_eq!(whole.from, None);
        assert_eq!(whole.through, Some(at("2026-08-10")));
    }
}
