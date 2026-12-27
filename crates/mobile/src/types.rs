//! What the screens show, already in words. `module.contract` of the app has the
//! same records, and only strings, numbers, booleans and lists cross over.

/// A picture on a tile: a logo, letters or a line drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icon {
    /// An asset of the app, or empty.
    pub image: String,
    pub ground: String,
    /// The size of the image on a tile of 40.
    pub width: f64,
    pub height: f64,
    /// An SVG path of 24 by 24, or empty.
    pub drawing: String,
    pub letters: String,
    pub tint: String,
}

/// An amount with its cents apart, so they can be quieter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figure {
    pub whole: String,
    pub cents: String,
}

/// One choice of a menu or a switch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick {
    pub value: String,
    pub label: String,
}

/// One choice of a menu, as on the Mac. A month has no picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub icon: Icon,
}

/// A part of a bar, and its line in the legend.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub key: String,
    pub name: String,
    pub value: String,
    pub percent: String,
    pub color: String,
    pub fraction: f64,
    /// A category's symbol, on the lines of the month.
    pub drawing: String,
}

/// An icon, two lines of words and two on the right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub key: String,
    pub icon: Icon,
    pub name: String,
    pub below: String,
    pub value: String,
    pub note: String,
    /// The color of `note`.
    pub tone: String,
}

/// A payment in a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub key: String,
    pub icon: Icon,
    /// Where the owner's own money came from, when `moved`.
    pub origin: Icon,
    pub moved: bool,
    /// The bank has not booked it.
    pub unbooked: bool,
    pub title: String,
    pub note: String,
    pub amount: String,
    pub tone: String,
    pub account: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub key: String,
    pub y: f64,
    pub label: String,
}

/// A day of the balance chart, for a finger that rests on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub key: String,
    pub x: f64,
    pub y: f64,
    pub date: String,
    pub amount: Figure,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub shown: bool,
    pub width: f64,
    pub height: f64,
    pub line: String,
    pub area: String,
    pub dot_x: f64,
    pub dot_y: f64,
    pub grid: String,
    pub ticks: Vec<Tick>,
    pub dates: Vec<Pick>,
    /// The first reading and the room between two, along the chart.
    pub first: f64,
    pub step: f64,
    pub readings: Vec<Reading>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    /// Empty when there is nothing to compare with.
    pub percent: String,
    /// Which way the triangle points: 1, -1, or 0 for none.
    pub way: f64,
    pub tone: String,
    pub against: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blank {
    /// Empty when the screen has something to show.
    pub title: String,
    pub detail: String,
    /// What the button says, or empty for none.
    pub button: String,
    /// The picture above the words. Without one it is a row between other cards.
    pub scene: String,
    /// The month, for the scene of a month.
    pub days: Days,
}

/// The days of a month as SVG paths, each brighter or fainter than the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Days {
    pub width: f64,
    pub height: f64,
    pub past: String,
    pub today: String,
    pub ahead: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub blank: Blank,
    pub net_shown: bool,
    pub net: Figure,
    pub net_note: String,
    pub assets: Vec<Part>,
    pub binance_note: String,
    pub cash_shown: bool,
    pub cash_name: String,
    pub cash: Figure,
    pub difference: String,
    pub since: String,
    pub period: String,
    pub periods: Vec<Pick>,
    pub chart: Chart,
    pub accounts: Vec<Line>,
    pub activity: bool,
    pub spent: Figure,
    pub spent_change: Change,
    pub categories: Vec<Part>,
    pub slices: Vec<Part>,
    pub nothing_spent: bool,
    /// This month in a row, for when nothing was spent.
    pub quiet: Days,
    pub investments: Vec<Line>,
    pub upcoming: Vec<Line>,
    pub recent: Vec<Row>,
    pub recent_note: String,
    pub recent_empty: Blank,
}

/// What the app is doing. The screens poll it, and read again when `revision`
/// changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub revision: f64,
    pub busy: bool,
    pub locked: bool,
    pub locking: bool,
    pub face: bool,
    pub digits: f64,
    /// Seconds until another PIN can be tried.
    pub wait: f64,
    pub epoch: f64,
    pub lock_error: String,
    pub appearance: String,
    /// The name of the pattern behind the pages.
    pub pattern: String,
    /// Whether cards let the pattern through.
    pub glass: bool,
    /// The bank's page, until it has been opened.
    pub open_url: String,
    pub error: String,
    pub linked: bool,
    pub can_refresh: bool,
    /// Which question this answers, so an old answer can be told from a new one.
    pub asked: f64,
}

/// The answer to something the owner did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transactions {
    pub blank: Blank,
    /// Empty when there is nothing to choose between.
    pub accounts: Vec<Choice>,
    pub account: String,
    /// "" for all time, "range" for own days, else the first day of a month.
    pub months: Vec<Choice>,
    pub month: String,
    pub categories: Vec<Choice>,
    pub category: String,
    /// The own days that are chosen, like "1 Dec – 12 Dec".
    pub range: String,
    pub days: Vec<Dated>,
    /// Payments that match but are not listed yet.
    pub more: f64,
    pub nothing: Blank,
    /// Something a bank wants the owner to do.
    pub notice: String,
    /// The part of Spending the list is narrowed to, in words.
    pub part: String,
}

/// A month to pick days from, and the months of its year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calendar {
    pub title: String,
    pub year: String,
    pub month: String,
    /// Where the arrows go, or empty.
    pub previous: String,
    pub next: String,
    pub previous_year: String,
    pub next_year: String,
    pub weeks: Vec<Week>,
    pub months: Vec<CalendarMonth>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    pub key: String,
    pub days: Vec<CalendarDay>,
}

/// Without a label it belongs to another month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalendarDay {
    pub key: String,
    pub label: String,
    pub name: String,
    pub able: bool,
    /// The first or the last day of what is picked.
    pub end: bool,
    /// The band behind the picked days reaches it from the day before, and goes
    /// on to the day after.
    pub before: bool,
    pub after: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalendarMonth {
    pub key: String,
    pub label: String,
    pub name: String,
    pub able: bool,
}

/// The payments of one day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dated {
    pub key: String,
    pub name: String,
    pub rows: Vec<Row>,
}

/// One payment, opened to change its category.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub key: String,
    pub icon: Icon,
    pub title: String,
    pub below: String,
    pub amount: String,
    /// The name the bank sent, when it says more.
    pub sent: String,
    pub pending: String,
    pub category: String,
    /// What it can be called instead. Empty when that cannot be chosen.
    pub categories: Vec<Line>,
}

/// A switch and what it is for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toggle {
    pub key: String,
    pub label: String,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bank {
    /// Its place among the banks, for what the owner does with it.
    pub index: f64,
    pub icon: Icon,
    pub name: String,
    pub detail: String,
    /// A problem in a word, and its color.
    pub status: String,
    pub tone: String,
    /// The ground of the word's chip.
    pub wash: String,
    /// "new", "import", "waiting", "choosing", "busy" or "linked".
    pub state: String,
    /// Read from an export, not asked over the network.
    pub imported: bool,
    /// The bank's sign-in page while its answer is awaited.
    pub url: String,
    /// What its menu offers once it is linked.
    pub options: Vec<Pick>,
    /// The accounts of a linked bank, shown or hidden.
    pub accounts: Vec<Toggle>,
    /// The accounts to pick from after signing in.
    pub choices: Vec<Pick>,
    /// What removing it takes away.
    pub removal: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub banks: Vec<Bank>,
    pub key: bool,
    /// The address to register at Enable Banking, and where to do it.
    pub callback: String,
    pub setup: String,
    pub binance: bool,
    /// The Mac's menu of a connected Binance.
    pub binance_options: Vec<Pick>,
    pub binance_busy: bool,
    pub binance_detail: String,
    pub binance_setup: String,
    /// How many pasted keys were answered, and why the last one was refused.
    pub binance_answers: f64,
    pub binance_error: String,
    /// A copy from the Mac is being fetched. Then as for Binance.
    pub copying: bool,
    pub copy_answers: f64,
    pub copy_error: String,
    /// There is something that a copy would replace.
    pub filled: bool,
    pub prices: bool,
    pub prices_detail: String,
    pub pin: bool,
    pub face: bool,
    pub version: String,
}

/// One holding, coin or the cash, with how much of all investments it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stake {
    pub key: String,
    pub icon: Icon,
    pub name: String,
    pub below: String,
    pub value: String,
    /// Empty without a price or a cost.
    pub gain: Gain,
    pub share: String,
    pub color: String,
    pub fraction: f64,
}

/// A change in euros, and how much that is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gain {
    /// The euros, quiet. Empty when `percent` already is the euros.
    pub amount: String,
    pub percent: String,
    /// Which way the triangle points: 1, -1, or 0 for none.
    pub way: f64,
    pub tone: String,
}

/// One investment account with what it holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InvestAccount {
    pub key: String,
    pub icon: Icon,
    pub name: String,
    pub below: String,
    /// Empty when the total above already says it, and there is no bar then.
    pub value: Figure,
    pub share: String,
    pub bar: Vec<Part>,
    /// How much of the track the bar leaves empty.
    pub rest: f64,
    pub lines: Vec<Stake>,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Investments {
    pub blank: Blank,
    pub total_shown: bool,
    pub total: Figure,
    /// Whether anything has a cost to compare with.
    pub known: bool,
    pub gain: Gain,
    pub without: String,
    pub binance_note: String,
    pub put_in: String,
    /// Uninvested cash, empty without any.
    pub cash: String,
    /// The arcs of each hue as SVG paths, on 194 by 194 points.
    pub ring_shares: String,
    pub ring_coins: String,
    pub ring_inr: String,
    pub ring_cash: String,
    pub count: String,
    pub noun: String,
    pub message: String,
    pub accounts: Vec<InvestAccount>,
}

/// The month in one card: what came in, what went out and what is left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MonthLead {
    pub net: Figure,
    /// Something is left, which the stripes mark.
    pub positive: bool,
    /// Shares of the longer bar, and what each one leaves empty.
    pub came: Vec<Part>,
    pub came_rest: f64,
    pub went: Vec<Part>,
    pub went_rest: f64,
    pub legend: Vec<Part>,
    pub rate: String,
    /// The two arcs of the savings dial, on 194 by 194 points.
    pub dial_lit: String,
    pub dial_rest: String,
}

/// The column of one day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub key: String,
    /// The number below it, on some days.
    pub label: String,
    /// What a screen reader says.
    pub told: String,
    /// The path into this day, or empty with nothing spent.
    pub open: String,
    pub height: f64,
    /// Categories from the top down, as shares of the column.
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Daily {
    /// The height of the plot.
    pub height: f64,
    /// The room each day has along the plot.
    pub slot: f64,
    pub ticks: Vec<Tick>,
    pub days: Vec<Day>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ribbon {
    pub key: String,
    pub path: String,
    pub color: String,
}

/// The solid end of a ribbon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rail {
    pub key: String,
    pub x: f64,
    pub y: f64,
    pub height: f64,
    pub color: String,
}

/// A category or a shop beside its ribbon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tag {
    pub key: String,
    pub top: f64,
    pub height: f64,
    pub name: String,
    pub below: String,
    /// "+2" for the others counted in.
    pub more: String,
    pub icon: Icon,
    pub second: Icon,
    /// Both icons, over each other.
    pub stacked: bool,
    pub open: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    pub shown: bool,
    pub width: f64,
    pub height: f64,
    pub label_left: f64,
    pub merchant_left: f64,
    pub ribbons: Vec<Ribbon>,
    pub rails: Vec<Rail>,
    pub categories: Vec<Tag>,
    pub merchants: Vec<Tag>,
}

/// A line of the breakdown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    pub key: String,
    pub name: String,
    pub icon: Icon,
    pub percent: String,
    pub value: String,
    pub color: String,
    pub fraction: f64,
    pub open: String,
}

/// Something that is charged again and again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Charge {
    pub key: String,
    pub icon: Icon,
    pub name: String,
    /// "from €9.99" after the price moved.
    pub change: String,
    pub way: f64,
    pub tone: String,
    pub below: String,
    pub when: String,
    pub when_note: String,
    pub value: String,
    pub per: String,
    /// The path to its payments, for Transactions.
    pub open: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Charges {
    pub key: String,
    pub title: String,
    pub summary: String,
    /// Empty for what was charged once.
    pub monthly: String,
    pub items: Vec<Charge>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spending {
    /// Shown when no account has payments.
    pub blank: Blank,
    pub notice: String,
    pub accounts: Vec<Choice>,
    pub account: String,
    pub months: Vec<Choice>,
    pub month: String,
    /// "Dec 2026", where the whole name has no room.
    pub month_short: String,
    pub previous: String,
    pub next: String,
    /// Shown when the month has no payments.
    pub empty: Blank,
    /// The part that is open, after stepping out of one with nothing left.
    pub path: String,
    pub crumbs: Vec<Pick>,
    pub back: String,
    pub lead_shown: bool,
    pub lead: MonthLead,
    pub total: Figure,
    pub change: Change,
    /// "Nothing spent in June".
    pub nothing: String,
    /// The month in a row, for the same.
    pub quiet: Days,
    /// "both", "daily", "flow" or "" for no chart.
    pub chart: String,
    pub daily: Daily,
    pub flow: Flow,
    pub categories: Vec<Share>,
    pub merchants: Vec<Share>,
    pub charges: Vec<Charges>,
    /// The payments of an open part.
    pub rows: Vec<Row>,
    pub count: String,
    pub more: f64,
}

/// A pattern to choose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swatch {
    pub name: String,
    /// Empty for the plain one, and until it is drawn.
    pub image: String,
}
