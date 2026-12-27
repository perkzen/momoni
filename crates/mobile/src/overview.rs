//! Overview: the same cards as on the Mac, in one column.
use crate::draw::{self, balance_chart, bank, color, payee};
use crate::{empty, types::*};
use chrono::{Days, NaiveDate};
use momoni_core::{euro, insights::pretty, investments::INR_NAME};
use momoni_services::{
    BANKS, Finance, icons,
    view::{self, ChartPeriod, Glance, Transaction, money},
};

const RECENT: usize = 6;
/// How many days of payments the cards below the chart look at.
const LONG: u64 = 90;
/// A line needs a couple of weeks before it says anything.
const MINIMUM: usize = 14;
/// The categories of this month that get their own line.
const CATEGORIES: usize = 5;
/// Room for the amounts beside the chart.
pub const AXIS: f64 = 52.;
const CHART: f64 = 170.;

pub fn figure(text: String) -> Figure {
    match text.rsplit_once('.') {
        Some((whole, cents)) => Figure {
            whole: whole.into(),
            cents: format!(".{cents}"),
        },
        None => Figure {
            whole: text,
            cents: String::new(),
        },
    }
}

pub fn account_name(finance: &Finance, bank: usize, label: &str) -> String {
    let accounts = &finance.connections()[bank].accounts;
    let several = accounts.iter().filter(|a| !a.hidden).count() > 1;
    view::account_name(BANKS[bank].name, label, several)
}

/// The bank whose payments come from an export.
pub fn import_bank() -> usize {
    BANKS
        .iter()
        .position(|bank| bank.provider.is_none())
        .expect("a bank that is imported")
}

/// How spending moved. Less is green.
pub fn change(delta: Option<i64>, against: String) -> Change {
    let way = delta.map_or(0, |d| d.signum());
    Change {
        percent: delta.map_or(String::new(), |d| format!("{}%", d.unsigned_abs())),
        way: way as f64,
        tone: match way {
            1 => color(view::LOSS),
            -1 => color(view::GAIN),
            _ => draw::MUTED.into(),
        },
        against,
    }
}

impl Overview {
    pub fn new(finance: &Finance, today: NaiveDate, period: &str, width: f64) -> Self {
        let accounts: Vec<_> = finance
            .connections()
            .iter()
            .flat_map(|c| &c.accounts)
            .collect();
        let mut page = Self {
            investments: investment_lines(finance, today),
            ..Self::default()
        };
        if accounts.iter().all(|a| a.hidden) {
            page.net_worth(finance, false);
            // With investments below, the page is not empty.
            let scene = if page.investments.is_empty() {
                "accounts"
            } else {
                ""
            };
            page.blank = if accounts.is_empty() {
                Blank {
                    title: "All your money in one place".into(),
                    detail: "Copy everything from your Mac. Momoni can only read, never pay."
                        .into(),
                    button: "Copy from your Mac".into(),
                    scene: scene.into(),
                    ..Blank::default()
                }
            } else {
                Blank {
                    title: "All accounts are hidden".into(),
                    detail: "Show them on your Mac, then copy again.".into(),
                    button: "Copy again".into(),
                    scene: scene.into(),
                    ..Blank::default()
                }
            };
            return page;
        }
        page.net_worth(finance, true);
        page.balance(finance, today, period, width);
        page.bank_accounts(finance);

        let mut stale = false;
        for (bank, link) in BANKS.iter().zip(finance.connections()) {
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                if link.transactions_enabled || !account.activity.is_empty() {
                    page.activity = true;
                    stale |= bank.provider.is_some()
                        && (account.cached || link.message.is_some() || account.error.is_some());
                }
            }
        }
        if !page.activity {
            return page;
        }
        let mut rows = finance.entries();
        let start = today - Days::new(LONG - 1);
        rows.retain(|e| e.date >= start && e.date <= today);
        let glance = Glance::new(&rows, today);
        page.this_month(&glance, today);
        page.upcoming = glance
            .upcoming
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, item)| Line {
                key: i.to_string(),
                icon: payee(&item.name, &item.category),
                name: view::plan(item),
                below: view::due(item.next, today),
                value: euro(item.cents),
                note: item.next.format("%-d %b").to_string(),
                tone: draw::MUTED.into(),
            })
            .collect();
        page.recent = rows
            .iter()
            .take(RECENT)
            .map(|entry| {
                let e = Transaction::from(entry);
                let note = format!("{}  ·  {}", view::day_name(e.date, today), e.kind());
                let account = account_name(finance, e.id.0, &e.account);
                draw::row(&e, note, account)
            })
            .collect();
        if stale {
            page.recent_note = "Last saved activity".into();
        }
        if page.recent.is_empty() {
            let (title, detail) = if stale {
                (
                    "Transaction history unavailable",
                    "Check the connection in Settings.",
                )
            } else {
                (
                    "No payments yet",
                    "They show up here once your bank has some.",
                )
            };
            page.recent_empty = Blank {
                title: title.into(),
                detail: detail.into(),
                ..Blank::default()
            };
        }
        page
    }

    /// Cash and all investments in one total. Nothing without investments, when
    /// total cash already says everything.
    fn net_worth(&mut self, finance: &Finance, cash: bool) {
        let mut assets = investment_values(finance);
        if assets.is_empty() {
            return;
        }
        // Cash has the color of its line in the chart below.
        if cash {
            let value = finance.total_cents().map(i128::from);
            assets.insert(0, ("Cash", value, view::ACCENT));
        }
        let values: Vec<_> = assets.iter().map(|a| a.1).collect();
        let total = view::net_worth(&values);
        let shares = view::split(&values);
        self.net_shown = true;
        self.net = figure(total.map_or_else(|| "Unavailable".into(), money));
        if total.is_none() {
            self.net_note = "Waiting for a balance from every account".into();
        }
        self.assets = assets
            .into_iter()
            .enumerate()
            .map(|(i, (name, value, shade))| {
                let share = shares.as_ref().map(|shares| shares[i]);
                Part {
                    key: name.into(),
                    name: name.into(),
                    value: value.map_or_else(|| "Unavailable".into(), money),
                    percent: share.map_or(String::new(), view::percent),
                    color: color(shade),
                    fraction: share.map_or(0., f64::from),
                    drawing: String::new(),
                }
            })
            .collect();
        self.binance_note = view::binance_note(finance.binance()).unwrap_or_default();
    }

    /// Total cash and its line. Under net worth there is no card without a
    /// line, because the amount is already above.
    fn balance(&mut self, finance: &Finance, today: NaiveDate, period: &str, width: f64) {
        let history = finance
            .cash_history(today)
            .filter(|days| days.len() >= MINIMUM)
            .unwrap_or_default();
        let offered = ChartPeriod::offered(history.len());
        let period = offered
            .iter()
            .copied()
            .find(|p| p.names().0 == period)
            .unwrap_or_default();
        let (days, span) = period.cut(&history);
        let total = finance.total_cents();
        if self.net_shown && days.is_empty() {
            return;
        }
        self.cash_shown = true;
        self.cash_name = "Total cash".into();
        self.cash = figure(total.map_or_else(|| "Unavailable".into(), euro));
        match (days.first(), total) {
            (Some((first, before)), Some(now)) => {
                // Moving savings elsewhere is not a loss, so this stays neutral.
                self.difference = view::signed(now.saturating_sub(*before));
                self.since = format!("since {}", view::short(*first, today));
            }
            (_, None) => self.since = "Waiting for a balance from every account".into(),
            _ => {}
        }
        if days.is_empty() {
            return;
        }
        self.period = period.names().0.into();
        self.periods = offered
            .iter()
            .map(|p| Pick {
                value: p.names().0.into(),
                label: p.names().0.into(),
            })
            .collect();
        self.chart = balance_chart(days, span, width - AXIS, CHART);
    }

    fn bank_accounts(&mut self, finance: &Finance) {
        for (i, connection) in finance.connections().iter().enumerate() {
            for (slot, account) in connection.accounts.iter().enumerate() {
                if account.hidden {
                    continue;
                }
                let stale =
                    account.cached || account.error.is_some() || connection.message.is_some();
                let (value, note) = match &account.balance {
                    Some(balance) => (
                        euro(balance.cents),
                        if connection.busy {
                            "Updating…".into()
                        } else {
                            match account.updated_at.and_then(view::fresh_at) {
                                Some(at) if stale => format!("Not updated since {at}"),
                                Some(at) => format!("Updated {at}"),
                                None => String::new(),
                            }
                        },
                    ),
                    None => ("—".to_string(), "Balance unavailable".into()),
                };
                self.accounts.push(Line {
                    key: format!("{i}/{slot}"),
                    icon: bank(BANKS[i].name),
                    name: BANKS[i].name.into(),
                    below: view::account_kind(&account.label),
                    value,
                    note,
                    tone: draw::MUTED.into(),
                });
            }
        }
    }

    fn this_month(&mut self, data: &Glance, today: NaiveDate) {
        let top = &data.categories[..data.categories.len().min(CATEGORIES)];
        let rest = data.spent - top.iter().map(|(_, cents)| cents).sum::<i128>();
        let share = |cents: i128| cents as f32 / data.spent.max(1) as f32;
        let part = |name: &str, cents: i128, color: String| Part {
            key: name.into(),
            name: pretty(name).into_owned(),
            value: money(cents),
            percent: view::whole_percent(share(cents)),
            color,
            fraction: share(cents).into(),
            drawing: icons::symbol(name).into(),
        };
        self.spent = figure(money(data.spent));
        self.spent_change = change(data.change, data.period.clone());
        self.nothing_spent = data.spent == 0;
        if self.nothing_spent {
            self.quiet = empty::row(today, today);
        }
        self.categories = top
            .iter()
            .map(|(name, cents)| part(name, *cents, color(view::category_shades(name))))
            .collect();
        self.slices = self.categories.clone();
        if rest > 0 {
            let quiet = "light-dark(#d6d6d8, #37373a)".into();
            self.slices.push(part("Everything else", rest, quiet));
        }
    }
}

type Asset = (&'static str, Option<i128>, view::Shades);

/// Each investment account with its value, for net worth.
pub fn investment_values(finance: &Finance) -> Vec<Asset> {
    let shares = finance.shares();
    let data = finance.investments();
    let mut values = vec![];
    if !shares.is_empty() {
        values.push((
            "Trade Republic shares",
            Some(view::totals(&shares).0),
            view::SHARES,
        ));
    }
    if data.tracking {
        values.push((INR_NAME, Some(data.portfolio().value), view::INR_HUE));
    }
    let binance = finance.binance();
    if binance.connected {
        values.push(("Binance", binance.total(), view::COINS));
    }
    values
}

pub fn binance_icon() -> Icon {
    Icon {
        image: "assets/coins/binance.svg".into(),
        ground: "transparent".into(),
        width: 40.,
        height: 40.,
        ..Icon::default()
    }
}

/// What a change is, in words and in its color.
pub fn gain_note(change: i128, base: i128) -> (String, String) {
    let (percent, way) = view::gain(change, base);
    let tone = match change.signum() {
        1 => color(view::GAIN),
        -1 => color(view::LOSS),
        _ => draw::MUTED.into(),
    };
    let amount = view::signed_total(change);
    let text = match percent {
        Some(percent) => {
            let arrow = match way {
                std::cmp::Ordering::Greater => "▲ ",
                std::cmp::Ordering::Less => "▼ ",
                std::cmp::Ordering::Equal => "",
            };
            format!("{amount}  {arrow}{percent}")
        }
        None => amount,
    };
    (text, tone)
}

/// Lines on Overview, apart from the cash accounts.
fn investment_lines(finance: &Finance, today: NaiveDate) -> Vec<Line> {
    let data = finance.investments();
    let shares = finance.shares();
    let mut lines = vec![];
    let mut line =
        |icon: Icon, name: &str, below: String, value: String, note: (String, String)| {
            lines.push(Line {
                key: name.into(),
                icon,
                name: name.into(),
                below,
                value,
                note: note.0,
                tone: note.1,
            });
        };
    if !shares.is_empty() {
        let (value, cost) = view::totals(&shares);
        let name = BANKS[import_bank()].name;
        line(
            bank(name),
            name,
            crate::investments::price_state(finance, &shares, today),
            money(value),
            gain_note(value - cost, cost),
        );
    }
    let binance = finance.binance();
    if binance.connected {
        let value = binance.total().map_or_else(|| "Unavailable".into(), money);
        // Like above, but only when every coin has a known cost.
        let known = binance.known().filter(|_| binance.all_known());
        line(
            binance_icon(),
            "Binance",
            crate::investments::binance_state(finance),
            value,
            known.map_or_else(Default::default, |(value, cost)| {
                gain_note(value - cost, cost)
            }),
        );
    }
    if data.tracking {
        let p = data.portfolio();
        line(
            bank("OTP banka"),
            INR_NAME,
            crate::investments::price_state(finance, &p.holdings, today),
            money(p.value),
            gain_note(p.gain(), p.paid_in),
        );
    }
    lines
}
