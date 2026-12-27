//! Spending: one month, what it went to and what renews. The same figures as on
//! the Mac, with the charts laid out in points for a phone.
use crate::draw::{self, color, payee};
use crate::overview::{account_name, change, figure};
use crate::transactions::{account_choices, listed, no_accounts, notice};
use crate::{empty, types::*};
use chrono::{Datelike, Days, Months, NaiveDate};
use momoni_core::{
    euro,
    insights::{Branch, Entry, Kind, Portion, Recurring, Summary, pretty, ranked},
};
use momoni_services::{
    Finance,
    flow::{Band, HEADING, Layout, Target, title},
    view::{self, MonthPart, Period, Report, Selection, Shades, money},
};
use std::collections::BTreeSet;
use std::fmt::Write;

/// What the owner is looking at.
#[derive(Clone, Debug, Default)]
pub struct Look<'a> {
    /// "" for all of them, else "bank/slot".
    pub account: &'a str,
    /// The first day of a month, or "" for this one.
    pub month: &'a str,
    /// The part of the charts that is open, as a tap on it gave it. "" for all.
    pub path: &'a str,
}

/// Room inside a card for the two charts.
const PLOT: f64 = 208.;
/// The steps of a path, and the parts of one step. Shop names come from banks,
/// so nothing that can be typed tells them apart.
const LEVEL: char = '\u{1e}';
const FIELD: char = '\u{1f}';
const NAME: char = '\u{1d}';

fn encode(path: &[Selection]) -> String {
    let level = |s: &Selection| {
        format!(
            "{}{FIELD}{}{FIELD}{}",
            s.day.map(|d| d.to_string()).unwrap_or_default(),
            s.categories.join(&NAME.to_string()),
            s.merchants.join(&NAME.to_string()),
        )
    };
    path.iter()
        .map(level)
        .collect::<Vec<_>>()
        .join(&LEVEL.to_string())
}

fn names(text: &str) -> Vec<String> {
    let names = text.split(NAME).filter(|name| !name.is_empty());
    names.map(String::from).collect()
}

/// Anything else than a path or "c:" and a category is all spending.
pub fn decode(text: &str) -> Vec<Selection> {
    if !text.contains(FIELD) {
        let category = text.strip_prefix("c:").filter(|name| !name.is_empty());
        return category
            .map(|name| Selection {
                categories: vec![name.into()],
                ..Selection::default()
            })
            .into_iter()
            .collect();
    }
    let level = |level: &str| {
        let mut fields = level.split(FIELD);
        Some(Selection {
            day: fields.next()?.parse().ok(),
            categories: names(fields.next()?),
            merchants: names(fields.next()?),
        })
    };
    text.split(LEVEL).filter_map(level).collect()
}

/// The path one step further, or nothing when that is where it already is.
fn into(path: &[Selection], scope: Selection) -> String {
    if path.last() == Some(&scope) {
        return String::new();
    }
    let mut next = path.to_vec();
    next.push(scope);
    encode(&next)
}

fn account_id(text: &str) -> Option<(usize, usize)> {
    let (bank, slot) = text.split_once('/')?;
    Some((bank.parse().ok()?, slot.parse().ok()?))
}

fn month_part_shades(part: MonthPart) -> Shades {
    match part {
        MonthPart::Income | MonthPart::Kept => view::GOOD,
        MonthPart::People => view::category_shades("People"),
        MonthPart::Refunds => view::ACCENT,
        MonthPart::Spent => view::MUTED,
    }
}

fn lead(month: &Summary) -> MonthLead {
    let bar = |parts: Vec<(MonthPart, f32)>| {
        let rest = 1. - parts.iter().map(|(_, share)| share).sum::<f32>();
        let parts = parts.into_iter().map(|(part, share)| Part {
            key: part.name().into(),
            color: color(month_part_shades(part)),
            fraction: share.into(),
            ..Part::default()
        });
        (parts.collect::<Vec<_>>(), f64::from(rest.max(0.)))
    };
    let [came, went] = view::month_bars(month);
    let (came, came_rest) = bar(came);
    let (went, went_rest) = bar(went);
    let legend = [
        MonthPart::Income,
        MonthPart::People,
        MonthPart::Refunds,
        MonthPart::Spent,
    ]
    .into_iter()
    .filter(|part| matches!(part, MonthPart::Income | MonthPart::Spent) || part.cents(month) > 0)
    .map(|part| Part {
        key: part.name().into(),
        name: part.name().into(),
        value: money(part.cents(month)),
        color: color(month_part_shades(part)),
        ..Part::default()
    })
    .collect();
    let lit = view::dial_turn(view::dial_lit(month));
    let mut arcs = draw::ring(&[lit, 1. - lit]).into_iter();
    MonthLead {
        net: figure(money(month.net())),
        positive: month.net() > 0,
        came,
        came_rest,
        went,
        went_rest,
        legend,
        rate: view::savings_label(month),
        dial_lit: arcs.next().unwrap_or_default(),
        dial_rest: arcs.next().unwrap_or_default(),
    }
}

fn daily(
    month: &Summary,
    period: Period,
    scope: &Selection,
    path: &[Selection],
    width: f64,
) -> Daily {
    let (first, end) = (period.month.max(period.start), period.end());
    let peak = month.daily.values().map(|day| day.values().sum()).max();
    let (step, count) = view::scale_for(peak.unwrap_or(1));
    let ceiling = (step * count) as f64;
    let order = ranked(&month.categories);
    let ticks = (0..=count)
        .map(|tick| Tick {
            key: tick.to_string(),
            y: draw::round(PLOT * (1. - tick as f64 / count as f64)),
            label: view::tick_label(step * tick),
        })
        .collect();
    let days = (first.day()..=end.day())
        .filter_map(|number| {
            let date = first.with_day(number)?;
            let spent = month.daily.get(&number);
            let mut parts = spent.map_or_else(Vec::new, |s| view::day_parts(s, &order));
            let total: i128 = parts.iter().map(|(_, cents)| cents).sum();
            // The first part is at the bottom, and a column is drawn from the top.
            parts.reverse();
            let opened = Selection {
                day: Some(date),
                ..scope.clone()
            };
            Some(Day {
                key: number.to_string(),
                label: if view::label_day(number, first.day(), end.day()) {
                    number.to_string()
                } else {
                    String::new()
                },
                told: format!("{} {number}, {}", first.format("%b"), money(total)),
                open: if total > 0 {
                    into(path, opened)
                } else {
                    String::new()
                },
                height: draw::round((PLOT * total as f64 / ceiling).max(2.)),
                parts: parts
                    .into_iter()
                    .map(|(name, cents)| Part {
                        key: name.clone(),
                        color: color(view::category_shades(&name)),
                        fraction: cents as f64 / total as f64,
                        ..Part::default()
                    })
                    .collect(),
            })
        })
        .collect::<Vec<_>>();
    Daily {
        height: PLOT,
        // The axis and the gap beside it take 44 points.
        slot: (width - 44.) / days.len().max(1) as f64,
        ticks,
        days,
    }
}

/// How strong a ribbon is, in light and in dark. The Mac fades it from the
/// total to the shop, which a phone draws flat.
fn faded((dark, light): Shades, at_light: f32, at_dark: f32) -> String {
    let byte = |alpha: f32| (alpha.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "light-dark(#{light:06x}{:02x}, #{dark:06x}{:02x})",
        byte(at_light),
        byte(at_dark)
    )
}

/// Level for `lead`, then bending to the far side, as the Mac paints it.
fn ribbon(band: Band, left: f64, lead: f64, right: f64) -> String {
    let bend = left + lead;
    let mid = (bend + right) * 0.5;
    let (start, end, w) = (
        f64::from(band.from),
        f64::from(band.to),
        f64::from(band.width),
    );
    let mut path = String::new();
    let _ = write!(
        path,
        "M{left:.1} {start:.2}L{bend:.1} {start:.2}C{mid:.1} {start:.2} {mid:.1} {end:.2} {right:.1} {end:.2}\
         L{right:.1} {:.2}C{mid:.1} {:.2} {mid:.1} {:.2} {bend:.1} {:.2}L{left:.1} {:.2}Z",
        end + w,
        end + w,
        start + w,
        start + w,
        start + w,
    );
    path
}

struct Flows<'a> {
    groups: &'a [Branch],
    scope: &'a Selection,
    path: &'a [Selection],
}

impl Flows<'_> {
    fn shades(&self, target: Target) -> Shades {
        let names = &self.groups[target.0].category.names;
        view::category_shades(if names.len() == 1 { &names[0] } else { "" })
    }

    fn portion(&self, target: Target) -> &Portion {
        let branch = &self.groups[target.0];
        target.1.map_or(&branch.category, |j| &branch.parts[j])
    }

    fn open(&self, target: Target) -> String {
        into(self.path, target.selection(self.groups, self.scope))
    }

    /// The end of a ribbon in its own color.
    fn rail(&self, key: String, target: Target, x: f64, top: f32, height: f32) -> Rail {
        Rail {
            key,
            x,
            y: f64::from(top),
            height: f64::from(height.max(1.)),
            color: color(self.shades(target)),
        }
    }
}

/// The flow from the total to its categories and on to the shops, `width` wide.
/// Inside one category, its shops are the only stage.
fn flow(view: &Summary, scope: &Selection, path: &[Selection], width: f64) -> Flow {
    let single = scope.categories.len() == 1;
    let groups = if single {
        view.flow(1, 10)
    } else {
        view.flow(7, 9)
    };
    if groups.is_empty() || view.spent <= 0 {
        return Flow::default();
    }
    let layout = Layout::new(&groups, view.spent);
    let chart = Flows {
        groups: &groups,
        scope,
        path,
    };
    const RAIL: f64 = 4.;
    // Room for the tile and two short lines at the far end.
    let end = width - 118.;
    let middle = if single { 0. } else { 52. };
    let mut ribbons = vec![];
    let mut rails = vec![];
    let mut categories = vec![];
    let mut merchants = vec![];
    for &band in &layout.categories {
        let target = band.target;
        let key = format!("c{}", target.0);
        rails.push(chart.rail(format!("t{key}"), target, 0., band.from, band.width));
        if single {
            continue;
        }
        let bundled = groups[target.0].bundled();
        let fade = if bundled { 0.62 } else { 1. };
        let shades = chart.shades(target);
        ribbons.push(Ribbon {
            key: key.clone(),
            path: ribbon(band, RAIL, 0., middle),
            color: faded(shades, 0.35 * fade, 0.46 * fade),
        });
        rails.push(chart.rail(format!("m{key}"), target, middle, band.to, band.width));
        let portion = chart.portion(target);
        categories.push(Tag {
            key,
            top: f64::from(band.to - HEADING),
            height: f64::from(band.width + HEADING),
            name: title(portion, target, false),
            below: money(portion.cents),
            open: chart.open(target),
            ..Tag::default()
        });
    }
    for &band in &layout.merchants {
        let target = band.target;
        let j = target.1.unwrap_or_default();
        let key = format!("s{}-{j}", target.0);
        let bundled = groups[target.0].bundled();
        let fade = if bundled { 0.62 } else { 1. };
        let shades = chart.shades(target);
        let (left, lead) = if single {
            (RAIL, 0.)
        } else {
            (middle + RAIL, (end - middle) * 0.4)
        };
        let (light, dark) = if single { (0.5, 0.62) } else { (0.62, 0.78) };
        ribbons.push(Ribbon {
            key: key.clone(),
            path: ribbon(band, left, lead, end),
            color: faded(shades, light * fade, dark * fade),
        });
        rails.push(chart.rail(format!("e{key}"), target, end, band.to, band.width));
        let portion = chart.portion(target);
        let kind = &groups[target.0].category.names[0];
        let shop = |name: &str| payee(name, kind);
        let (icon, second) = match portion.names.as_slice() {
            [first, ..] if bundled => (draw::symbol(first), Icon::default()),
            [only] => (shop(only), Icon::default()),
            [first, second, ..] => (shop(first), shop(second)),
            [] => continue,
        };
        let others = portion.names.len() - 1;
        let height = band.width.max(42.);
        merchants.push(Tag {
            key,
            top: f64::from(band.middle() - height * 0.5),
            height: f64::from(height),
            name: pretty(&portion.names[0]).into_owned(),
            below: money(portion.cents),
            more: if others > 0 {
                format!("+{others}")
            } else {
                String::new()
            },
            stacked: !bundled && others > 0,
            icon,
            second,
            open: chart.open(target),
        });
    }
    Flow {
        shown: true,
        width,
        height: f64::from(layout.height),
        label_left: middle + 10.,
        merchant_left: end + 8.,
        ribbons,
        rails,
        categories,
        merchants,
    }
}

fn share(name: &str, cents: i128, whole: i128, kind: &str, icon: Icon, open: String) -> Share {
    let fraction = cents as f32 / whole.max(1) as f32;
    Share {
        key: name.into(),
        name: pretty(name).into_owned(),
        icon,
        percent: view::whole_percent(fraction),
        value: money(cents),
        color: color(view::category_shades(kind)),
        fraction: fraction.into(),
        open,
    }
}

fn charge(finance: &Finance, item: &Recurring, today: NaiveDate, key: String) -> Charge {
    let once = item.kind == Kind::Once;
    let account = account_name(finance, item.bank, &item.account);
    let cadence = view::cadence(item.every_months);
    let way = item
        .previous
        .map_or(0, |before| (item.cents - before).signum());
    let (when, when_note) = if once {
        (item.last, "Charged".into())
    } else {
        (item.next, view::due(item.next, today))
    };
    Charge {
        key,
        icon: payee(&item.name, &item.category),
        name: view::plan(item),
        change: item
            .previous
            .map_or(String::new(), |before| format!("from {}", euro(before))),
        way: way as f64,
        tone: color(if way > 0 { view::LOSS } else { view::GAIN }),
        below: if once {
            account
        } else {
            format!("{cadence}  ·  {account}")
        },
        when: when.format("%-d %b").to_string(),
        when_note,
        value: euro(item.cents),
        per: match item.every_months {
            _ if once => String::new(),
            1 => "per month".into(),
            n => format!("per {n} months"),
        },
        open: encode(&[Selection {
            categories: vec![item.category.clone()],
            merchants: vec![item.name.clone()],
            day: None,
        }]),
    }
}

fn charges(finance: &Finance, repeats: &[Recurring], today: NaiveDate) -> Vec<Charges> {
    [
        (Kind::Subscription, "Subscriptions"),
        (Kind::Bill, "Regular bills"),
        (Kind::Once, "Charged once so far"),
    ]
    .into_iter()
    .filter_map(|(kind, title)| {
        let group: Vec<_> = repeats.iter().filter(|r| r.kind == kind).collect();
        if group.is_empty() {
            return None;
        }
        let yearly: i128 = group.iter().map(|r| r.yearly()).sum();
        let once = kind == Kind::Once;
        Some(Charges {
            key: title.into(),
            title: title.into(),
            summary: if once {
                "Counted as a subscription if it renews".into()
            } else {
                format!("{} a year", money(yearly))
            },
            monthly: if once {
                String::new()
            } else {
                money((yearly + 6) / 12)
            },
            items: group
                .iter()
                .enumerate()
                .map(|(i, item)| charge(finance, item, today, format!("{title}{i}")))
                .collect(),
        })
    })
    .collect()
}

impl Spending {
    /// `width` is the room inside a card, and `shown` how many payments of an
    /// opened part are listed.
    pub fn new(
        finance: &Finance,
        today: NaiveDate,
        look: &Look<'_>,
        width: f64,
        shown: usize,
    ) -> Self {
        let banks = listed(finance);
        if banks.is_empty() {
            return Self {
                blank: no_accounts(
                    finance,
                    "spending",
                    "See where your money goes",
                    "Copy from your Mac to see your month by category and shop.",
                ),
                ..Self::default()
            };
        }
        let account = account_id(look.account).filter(|id| banks.contains(id));
        let entries = finance.entries();
        let current = today.with_day(1).expect("a first day");
        // Every month with a payment, and always this one.
        let mut months = BTreeSet::from([current]);
        let mut first = today;
        for e in entries.iter().filter(|e| e.date <= today) {
            first = first.min(e.date);
            months.extend(e.date.with_day(1));
        }
        let month = look.month.parse().ok().filter(|m| months.contains(m));
        let month: NaiveDate = month.unwrap_or(current);
        let period = Period {
            month,
            first,
            start: finance.complete_from(account, today).unwrap_or(first),
            today,
        };
        let rows: Vec<Entry<'_>> = entries
            .into_iter()
            .filter(|e| e.date >= period.first && e.date <= today)
            .filter(|e| account.is_none_or(|id| id == (e.bank, e.slot)))
            .collect();
        let mut path = decode(look.path);
        let mut scope = path.last().cloned().unwrap_or_default();
        let mut report = Report::new(scope.clone(), period, &rows);
        // A change of month or account can leave nothing at this level.
        while report.view.spent == 0 && !path.is_empty() {
            path.pop();
            scope = path.last().cloned().unwrap_or_default();
            report = Report::new(scope.clone(), period, &rows);
        }

        let name = month.format("%B").to_string();
        let step = |found: Option<&NaiveDate>| found.map(ToString::to_string).unwrap_or_default();
        let mut page = Self {
            notice: notice(finance),
            accounts: account_choices(finance, &banks),
            account: account.map_or(String::new(), |(bank, slot)| format!("{bank}/{slot}")),
            months: months
                .iter()
                .rev()
                .map(|m| Choice {
                    value: m.to_string(),
                    label: m.format("%B %Y").to_string(),
                    ..Choice::default()
                })
                .collect(),
            month: month.to_string(),
            month_short: month.format("%b %Y").to_string(),
            previous: step(months.range(..month).next_back()),
            next: step(
                months
                    .range(month + Days::new(1)..month + Months::new(600))
                    .next(),
            ),
            path: encode(&path),
            ..Self::default()
        };
        if !report.any {
            page.empty = Blank {
                title: format!("No payments in {name}"),
                detail: "Choose another month or account at the top.".into(),
                scene: "month".into(),
                days: empty::calendar(month, today),
                ..Blank::default()
            };
            return page;
        }

        let scoped = !path.is_empty();
        let spent = report.current.spent;
        if !scoped {
            page.lead_shown = true;
            page.lead = lead(&report.current);
        } else {
            let root = Selection::default();
            let mut names = vec!["All spending".to_string()];
            for (i, level) in path.iter().enumerate() {
                let parent = if i == 0 { &root } else { &path[i - 1] };
                names.push(level.step(parent));
            }
            page.crumbs = names
                .into_iter()
                .enumerate()
                .map(|(i, label)| Pick {
                    value: encode(&path[..i]),
                    label,
                })
                .collect();
            page.back = encode(&path[..path.len() - 1]);
        }
        let (delta, against) = report.comparison();
        page.total = figure(money(report.view.spent));
        page.change = change(delta, against);
        if spent == 0 {
            page.nothing = format!("Nothing spent in {name}");
            page.quiet = empty::row(month, today);
            return page;
        }
        let forced = report.chart();
        // One day of one shop has no chart at all.
        if forced != Some(true) || scope.day.is_none() {
            page.chart = match forced {
                None => "both",
                Some(true) => "daily",
                Some(false) => "flow",
            }
            .into();
        }
        if forced != Some(false) && !page.chart.is_empty() {
            page.daily = daily(&report.view, period, &scope, &path, width);
        }
        if forced != Some(true) {
            page.flow = flow(&report.view, &scope, &path, width);
        }
        if scoped {
            page.count = report.purchases.len().to_string();
            page.more = report.purchases.len().saturating_sub(shown) as f64;
            let listed = report.purchases.iter().take(shown);
            page.rows = listed
                .map(|item| {
                    let account = account_name(finance, item.id.0, &item.account);
                    let note = format!("{}  ·  {}", item.date.format("%a, %-d %b"), item.category);
                    let mut row = draw::row(item, note, account);
                    row.icon = payee(&item.name, &item.category);
                    row.amount = money(-i128::from(item.cents));
                    row
                })
                .collect();
            return page;
        }
        let current = &report.current;
        page.categories = ranked(&current.categories)
            .into_iter()
            .map(|(name, cents)| {
                let opened = Selection {
                    categories: vec![name.into()],
                    ..Selection::default()
                };
                share(
                    name,
                    cents,
                    spent,
                    name,
                    draw::symbol(name),
                    into(&[], opened),
                )
            })
            .collect();
        page.merchants = ranked(&current.merchants)
            .into_iter()
            .map(|(name, cents)| {
                let kind = report.kinds.get(name).map_or("Other", String::as_str);
                let opened = Selection {
                    merchants: vec![name.into()],
                    ..Selection::default()
                };
                share(
                    name,
                    cents,
                    spent,
                    kind,
                    payee(name, kind),
                    into(&[], opened),
                )
            })
            .collect();
        page.charges = charges(finance, &report.repeats, today);
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_keeps_any_name_and_refuses_other_text() {
        let path = vec![
            Selection {
                categories: vec!["Groceries".into()],
                ..Selection::default()
            },
            Selection {
                day: "2026-02-03".parse().ok(),
                categories: vec!["Groceries".into()],
                merchants: vec!["A|B, C: D".into(), "E".into()],
            },
        ];
        assert_eq!(decode(&encode(&path)), path);
        assert_eq!(decode("c:Groceries"), path[..1]);
        for text in ["", "c:", "Groceries"] {
            assert!(decode(text).is_empty(), "{text}");
        }
        assert!(into(&path, path[1].clone()).is_empty());
    }
}
