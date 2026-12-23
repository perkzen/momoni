//! Shares from the Trade Republic export, and the OTP INR: its value, what it
//! holds, and a form for names and prices.
mod binance;
mod ring;

use crate::{
    BANKS, Dashboard,
    form::{Field, Form},
    ui::{
        Page,
        components::{
            Glow, card, empty_card, feature_card, figure, heading, pill, row, section_card,
            setting, switch,
        },
        import::bank,
        insights::money,
        screens::{overview::updated_at, settings::note},
        theme::{Account, Theme},
    },
};
use chrono::{Datelike, Local, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::investments::{Holding, INR_NAME, Portfolio, micros, parse_isin, parse_micros};
pub(crate) use ring::Allocation;
use ring::Part;
use std::{cmp::Ordering, sync::Arc};

type Apply = Box<dyn Fn(&mut Dashboard, &[&str]) -> Result<(), &'static str>>;

/// Room for a value and a change of tens of thousands, so the bars beside them line up.
const WORTH: f32 = 150.;
/// Room for an arrow and three digits before the point.
const PERCENT: f32 = 60.;

const DATE: &str = "Write the date as YYYY-MM-DD.";

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn date(text: &str) -> Result<NaiveDate, &'static str> {
    text.parse().map_err(|_| DATE)
}

/// The year is left out while it is the current one.
fn day(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        "today".into()
    } else if date.year() == today.year() {
        date.format("%-d %b").to_string()
    } else {
        date.format("%-d %b %Y").to_string()
    }
}

/// EUR for one unit in whole cents, like every other amount.
fn price(value: i64) -> String {
    money((i128::from(value) + 5_000) / 10_000)
}

fn units(value: i64) -> String {
    let unit = if value == 1_000_000 { "unit" } else { "units" };
    format!("{} {unit}", micros(value))
}

fn signed(cents: i128) -> String {
    if cents > 0 {
        format!("+{}", money(cents))
    } else {
        money(cents)
    }
}

/// The change as a share of the money put in, when there is any, and which way
/// it goes. What rounds to nothing goes nowhere.
fn gain(cents: i128, base: i128) -> (Option<String>, Ordering) {
    let way = cents.cmp(&0);
    if base <= 0 {
        return (None, way);
    }
    let percent = format!("{:.1}%", (cents as f64 / base as f64 * 100.).abs());
    let way = if percent == "0.0%" {
        Ordering::Equal
    } else {
        way
    };
    (Some(percent), way)
}

/// Digits of one width, so amounts in a column line up.
fn even_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// A small triangle that points up or down.
fn arrow(up: bool, color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (tip, base) = if up {
                (b.top(), b.bottom())
            } else {
                (b.bottom(), b.top())
            };
            let mut path = PathBuilder::fill();
            path.move_to(point(b.center().x, tip));
            path.line_to(point(b.right(), base));
            path.line_to(point(b.left(), base));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_shrink_0()
    .w(px(7.))
    .h(px(5.5))
}

/// The change in euros, then how much that is. Only the last one has a colour.
/// In a list the percentage gets a `column`, so the euros line up as well.
fn gain_note(t: Theme, change: i128, base: i128, column: f32) -> Div {
    let (percent, way) = gain(change, base);
    let color = rgb(match way {
        Ordering::Greater => t.gain(),
        Ordering::Equal => t.muted,
        Ordering::Less => t.loss(),
    });
    let note = row().gap(px(8.)).font_features(even_digits());
    let amount = div().child(signed(change));
    let Some(percent) = percent else {
        return note.child(amount.text_color(color));
    };
    note.child(amount.text_color(rgb(t.muted))).child(
        row()
            .justify_end()
            .gap(px(4.))
            .min_w(px(column))
            .text_color(color)
            .font_weight(FontWeight::MEDIUM)
            .children((way != Ordering::Equal).then(|| arrow(way == Ordering::Greater, color)))
            .child(percent),
    )
}

/// A share of the whole. Something small is never shown as nothing.
pub(super) fn percent(share: f32) -> String {
    let value = share * 100.;
    if value > 0. && value < 0.1 {
        "<0.1%".into()
    } else {
        format!("{value:.1}%")
    }
}

/// What holdings are worth, and what they cost.
fn totals(holdings: &[Holding]) -> (i128, i128) {
    holdings
        .iter()
        .fold((0, 0), |(value, cost), h| (value + h.value, cost + h.cost))
}

/// A small figure under the total.
fn stat(t: Theme, name: &'static str, cents: i128) -> Div {
    div().child(t.caption(name).text_size(px(12.5))).child(
        div()
            .mt(px(2.))
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(money(cents)),
    )
}

/// How much of all investments these parts are, in the colours of their arcs.
fn share_bar(parts: &[Part], t: Theme) -> Div {
    let share = parts.iter().map(|p| p.share).sum();
    row()
        .flex_shrink_0()
        .w(px(176.))
        .gap(px(10.))
        .child(
            div()
                .flex_1()
                .h(px(4.))
                .rounded_full()
                .bg(rgb(t.ink).alpha(0.08))
                .flex()
                .gap(px(1.5))
                .children(parts.iter().filter(|p| p.share > 0.).map(|part| {
                    div()
                        .h_full()
                        .min_w(px(4.))
                        .w(relative(part.share))
                        .rounded_full()
                        .bg(rgb(part.color))
                })),
        )
        .child(
            t.caption(percent(share))
                .w(px(44.))
                .text_right()
                .text_size(px(12.5)),
        )
}

/// One holding, coin or the cash: what it is on the left, its value and gain on the right.
/// Nothing is written under the name if `below` is empty. `lit` is on while the ring points here.
fn line(
    (id, lit): (ElementId, bool),
    icon: Div,
    name: String,
    (below, change): (String, Option<Div>),
    bar: Option<Div>,
    amount: String,
    t: Theme,
) -> Stateful<Div> {
    row()
        .id(id)
        .h(px(60.))
        .px(px(12.))
        .gap_3()
        .rounded(px(11.))
        .glow_or(lit, rgb(t.ink).alpha(0.07), 11.)
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                .when(!below.is_empty(), |d| {
                    d.child(t.caption(below).truncate().text_size(px(12.5)).mt(px(1.)))
                }),
        )
        .children(bar)
        .child(
            div()
                .flex_shrink_0()
                .min_w(px(WORTH))
                .text_right()
                .font_features(even_digits())
                .child(div().font_weight(FontWeight::MEDIUM).child(amount))
                .children(change.map(|c| c.justify_end().text_size(px(12.5)).mt(px(1.)))),
        )
}

/// Make a line something to click.
fn pressable(line: Stateful<Div>, name: &str, t: Theme) -> Stateful<Div> {
    line.role(Role::Button)
        .aria_label(name.to_owned())
        .focusable()
        .tab_stop(true)
        .focus_visible(|r| r.bg(rgb(t.active)))
        .cursor_pointer()
        .active(|r| r.opacity(0.8))
}

impl Dashboard {
    /// Ask again with the reason until the answer is accepted or cancelled.
    fn investment_form(&self, mut form: Form, apply: Apply, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while form.ask() {
                let result = this.update(cx, |this, cx| {
                    if this.guard.locked() {
                        return Ok(());
                    }
                    let result = apply(this, &form.values());
                    this.investing = None;
                    this.check_prices(cx);
                    cx.notify();
                    result
                });
                match result {
                    Ok(Err(error)) => form.error = Some(error),
                    _ => return,
                }
            }
        })
        .detach();
    }

    /// `from` says what the price is now and where it comes from.
    fn edit_holding(&self, isin: &str, from: &str, cx: &mut Context<Self>) {
        let isin = isin.to_owned();
        let name = self.finance.investment_name(&isin);
        let form = Form {
            title: name.to_owned(),
            detail: format!(
                "{isin}. {from}Leave the price empty to keep the current one. A newer automatic price replaces it."
            ),
            action: "Save",
            fields: vec![
                Field::text("Name", "Name", if name == isin { "" } else { name }),
                Field::text("Price", "84,25", ""),
                Field::text("Price date", "YYYY-MM-DD", today().to_string()),
            ],
            error: None,
        };
        let apply = move |this: &mut Self, values: &[&str]| {
            let &[name, each, on] = values else {
                return Err("Fill in the name.");
            };
            let price = if each.is_empty() {
                None
            } else {
                let each = parse_micros(each).ok_or("Check the price, for example 84,25.")?;
                Some((each, date(on)?))
            };
            let name: String = name.chars().take(80).collect();
            this.finance.set_instrument(&isin, &name, price, today())
        };
        self.investment_form(form, Box::new(apply), cx);
    }

    pub(crate) fn check_prices(&mut self, cx: &mut Context<Self>) {
        let job = self.finance.scheduled_prices();
        self.run_prices(job, cx);
    }

    fn run_prices(
        &mut self,
        job: Option<momoni_services::investments::PriceJob>,
        cx: &mut Context<Self>,
    ) {
        let Some(job) = job else { return };
        let work = cx.background_spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                this.finance.finish_prices(done);
                cx.notify();
            });
        })
        .detach();
    }

    /// When the newest price of these holdings is from: the time today, else
    /// the day.
    fn updated(&self, holdings: &[Holding]) -> Option<String> {
        let priced = holdings.iter().filter(|h| h.price > 0);
        let newest = priced.max_by_key(|h| (h.priced, self.finance.quoted_at(h)))?;
        let at = self.finance.quoted_at(newest).and_then(updated_at);
        Some(match at {
            Some(at) if newest.priced == today() => at,
            _ => day(newest.priced, today()),
        })
    }

    fn price_state(&self, holdings: &[Holding]) -> String {
        self.updated(holdings)
            .map_or_else(|| "No prices yet".into(), |at| format!("Updated {at}"))
    }

    fn switch_prices(&mut self, on: bool, cx: &mut Context<Self>) {
        self.investing = self.finance.switch_prices(on).err();
        let time = if self.moves() { 0.16 } else { 0. };
        self.price_switch
            .set(self.finance.investments().prices, time);
        self.check_prices(cx);
        cx.notify();
    }

    fn agree_to_prices(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            (
                "Get prices from Lang & Schwarz?",
                "This is the exchange Trade Republic trades on. It is free and needs no key. While Momoni is open it asks every half hour and sends only the ISINs you hold, never units or amounts. The prices are for private use, and the service can change without notice.",
                "Turn on",
            ),
            PromptLevel::Info,
            |this, cx| this.switch_prices(true, cx),
            window,
            cx,
        );
    }

    /// Point at a row and its arc together.
    fn link_part(
        &self,
        line: Stateful<Div>,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        line.on_hover(cx.listener(move |this, over: &bool, _, cx| {
            // Leaving one row must not clear the one just entered.
            if *over {
                this.hover_investment(Some(index), cx);
            } else if this.allocation.hover == Some(index) {
                this.hover_investment(None, cx);
            }
        }))
    }

    pub(in crate::ui) fn investments(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let data = self.finance.investments();
        let shares = self.finance.shares();
        let exported = !shares.is_empty() || !self.finance.unclear_shares().is_empty();
        let portfolio = data.tracking.then(|| data.portfolio());
        let crypto = self.finance.binance().connected;
        let mut coins = self.coin_parts(t);
        let count = coins.len();
        let held = portfolio.as_ref().map_or(&[][..], |p| &p.holdings);
        // One part for every row below, in the same order.
        let part = |h: &Holding, account| Part {
            cash: false,
            name: self.finance.investment_name(&h.isin).to_owned(),
            value: h.value,
            color: t.account(account),
            share: 0.,
        };
        let mut parts: Vec<_> = shares
            .iter()
            .map(|h| part(h, Account::Shares))
            .chain(coins.drain(..))
            .chain(held.iter().map(|h| part(h, Account::Inr)))
            .chain(portfolio.iter().map(|p| Part {
                cash: true,
                name: "Euro".into(),
                value: p.cash,
                color: if t.light() { 0xc3c6cf } else { 0x565963 },
                share: 0.,
            }))
            .collect();
        ring::finish(&mut parts);
        let (own, rest) = parts.split_at(shares.len());
        let (coins, inr) = rest.split_at(count);
        let message = self.investing.or(data.message);
        div()
            .flex()
            .flex_col()
            .child(heading("Investments"))
            .when(!shares.is_empty() || data.tracking || crypto, |d| {
                d.child(self.investment_hero(&shares, portfolio.as_ref(), &parts, t, cx))
            })
            .children(message.map(|m| t.caption(m).px(px(18.)).mt_3()))
            .when(exported, |d| {
                d.child(
                    self.shares(&shares, own, data.tracking || crypto, t, cx)
                        .mt_4(),
                )
            })
            .when(crypto, |d| {
                let amounts = exported || data.tracking;
                d.child(self.coins(coins, shares.len(), amounts, t, cx).mt_4())
            })
            .map(|d| match &portfolio {
                Some(p) => d.child(
                    self.inr(p, inr, shares.len() + count, exported || crypto, t, cx)
                        .mt_4(),
                ),
                None => d.child(
                    self.start_tracking(t, cx)
                        .when(exported || crypto, |d| d.mt_4()),
                ),
            })
    }

    /// Everything together, and how it splits up.
    fn investment_hero(
        &self,
        shares: &[Holding],
        portfolio: Option<&Portfolio>,
        parts: &[Part],
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let (mut value, mut base) = totals(shares);
        if let Some(p) = portfolio {
            value += p.value;
            base += p.paid_in;
        }
        // Coins with an unknown cost are in the total and never in the gain.
        let binance = self.finance.binance();
        let coins = binance.known();
        let (coins_value, coins_cost) = coins.unwrap_or_default();
        base += coins_cost;
        let change = value + coins_value - base;
        let known = !shares.is_empty() || portfolio.is_some() || coins.is_some();
        value += binance.total().unwrap_or_default();
        let without = match coins {
            _ if !binance.connected || binance.all_known() => None,
            Some(_) => Some("without some coins"),
            None => Some("without Binance"),
        };
        feature_card(t).py(px(24.)).child(
            row()
                .justify_between()
                .gap_6()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(t.caption("Total investments"))
                        .child(figure(t, money(value), 50.).mt_1())
                        .when(known, |d| {
                            d.child(
                                row()
                                    .mt_2()
                                    .gap_2()
                                    .child(gain_note(t, change, base, 0.).text_size(px(14.)))
                                    .children(
                                        without.map(|note| t.caption(note).text_size(px(12.5))),
                                    ),
                            )
                        })
                        .children(
                            self.binance_note()
                                .map(|note| t.caption(note).text_size(px(12.5)).mt_2()),
                        )
                        .when(known, |d| {
                            d.child(
                                row()
                                    .mt(px(28.))
                                    .gap(px(36.))
                                    .child(stat(t, "Put in", base))
                                    .children(
                                        portfolio.map(|p| stat(t, "Uninvested cash", p.cash)),
                                    ),
                            )
                        }),
                )
                .child(self.ring(parts, t, cx)),
        )
    }

    /// One account with what it holds. The amounts are left out when the
    /// total above already says them.
    fn account_card(
        &self,
        tile: Div,
        name: &'static str,
        below: String,
        value: Option<String>,
        parts: &[Part],
        t: Theme,
    ) -> Div {
        // Binance has no parts until its first values arrive.
        let filled = !parts.is_empty();
        card(t).p(px(6.)).child(
            row()
                .px(px(12.))
                .pt(px(12.))
                .pb(px(12.))
                .gap_3()
                .child(tile)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(t.caption(below).text_size(px(12.5))),
                )
                .when_some(value, |d, value| {
                    d.children(filled.then(|| share_bar(parts, t))).child(
                        div()
                            .flex_shrink_0()
                            .min_w(px(WORTH))
                            .text_right()
                            .child(figure(t, value, 19.)),
                    )
                }),
        )
    }

    fn start_tracking(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let found = match self.finance.inr_payments() {
            0 => {
                "Momoni adds deposits from your connected OTP account. Your assistant adds the rest from a screenshot.".into()
            }
            1 => "Momoni found 1 payment to or from your INR and can add it for you.".into(),
            n => format!("Momoni found {n} payments to or from your INR and can add them for you."),
        };
        empty_card(t)
            .child(self.icons.connections(t))
            .child(
                div()
                    .mt_6()
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Track your OTP INR"),
            )
            .child(t.caption(found).text_center().mt_2().max_w(px(380.)))
            .children(
                self.investing
                    .map(|error| t.caption(error).text_center().mt_2()),
            )
            .child(
                t.button("start-investments", true)
                    .aria_label("Start tracking")
                    .mt_5()
                    .child("Start tracking")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.investing = this.finance.track_investments().err();
                        cx.notify();
                    })),
            )
    }

    /// The OTP INR. `first` is the index of its first part.
    fn inr(
        &self,
        p: &Portfolio,
        parts: &[Part],
        first: usize,
        amounts: bool,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let index = first + p.holdings.len();
        let cash = line(
            ("inr-cash".into(), self.allocation.hover == Some(index)),
            self.icons.marks.coin("EUR", t),
            "Euro".into(),
            (String::new(), None),
            Some(share_bar(&parts[p.holdings.len()..], t)),
            money(p.cash),
            t,
        );
        let cash = self.link_part(cash, index, cx);
        self.account_card(
            self.icons.marks.tile_size("OTP banka", "Bank", t, 38.),
            INR_NAME,
            self.price_state(&p.holdings),
            amounts.then(|| money(p.value)),
            parts,
            t,
        )
        .children(self.holding_lines("holding", &p.holdings, parts, first, t, cx))
        .child(cash)
        .when(p.holdings.is_empty() || p.cash < 0, |d| {
            let ask = if self.finance.assistants() {
                "Share a screenshot of your INR in OTP with your assistant and ask it to update Momoni."
            } else {
                "Turn on Assistant access in Settings, then share a screenshot of your INR in OTP with your assistant."
            };
            let why = if p.cash < 0 {
                "Purchases are higher than deposits. "
            } else {
                ""
            };
            d.child(
                t.caption(format!("{why}{ask}"))
                    .text_size(px(13.))
                    .px(px(12.))
                    .pt(px(6.))
                    .pb(px(12.)),
            )
        })
    }

    fn holding_lines(
        &self,
        id: &'static str,
        holdings: &[Holding],
        parts: &[Part],
        first: usize,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let rows = holdings.iter().enumerate().map(|(i, h)| {
            let below = if h.price > 0 {
                format!("{}  ·  {}", units(h.units), price(h.price))
            } else {
                format!("{}  ·  Click to type the price", units(h.units))
            };
            let change = (h.price > 0).then(|| gain_note(t, h.value - h.cost, h.cost, PERCENT));
            let isin = h.isin.clone();
            let from = (h.price > 0).then(|| {
                let source = if h.from_trade {
                    ", your last trade"
                } else {
                    ""
                };
                let on = day(h.priced, today());
                format!("The price now is {} from {on}{source}. ", price(h.price))
            });
            let from = from.unwrap_or_default();
            let name = self.finance.investment_name(&h.isin);
            let line = line(
                ((id, i).into(), self.allocation.hover == Some(first + i)),
                self.icons.marks.company(name, t, 38.),
                name.to_owned(),
                (below, change),
                Some(share_bar(&parts[i..=i], t)),
                money(h.value),
                t,
            )
            .map(|r| pressable(r, name, t))
            .on_click(cx.listener(move |this, _, _, cx| this.edit_holding(&isin, &from, cx)));
            self.link_part(line, first + i, cx)
        });
        rows.collect()
    }

    /// Shares from the export of the bank that has one.
    fn shares(
        &self,
        holdings: &[Holding],
        parts: &[Part],
        amounts: bool,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let unclear = self.finance.unclear_shares();
        let name = BANKS[bank()].name;
        self.account_card(
            self.icons.marks.tile_size(name, "Bank", t, 38.),
            name,
            self.price_state(holdings),
            amounts.then(|| money(totals(holdings).0)),
            parts,
            t,
        )
            .children(self.holding_lines("share", holdings, parts, 0, t, cx))
            .when(!unclear.is_empty(), |d| {
                d.child(
                    t.caption(format!(
                        "Check the number of shares in {name}: {}. The export has a change that Momoni cannot read.",
                        unclear.join(", ")
                    ))
                    .text_size(px(13.))
                    .px(px(12.))
                    .py(px(8.)),
                )
            })
    }

    /// Whether there is anything that needs a price.
    pub(super) fn can_price(&self) -> bool {
        let data = self.finance.investments();
        data.tracking || data.old_key || !self.finance.shares().is_empty()
    }

    pub(super) fn prices_state(&self) -> Result<String, String> {
        let data = self.finance.investments();
        if let Some(problem) = data.message {
            return Err(problem.into());
        }
        Ok(match self.priced_holdings(true) {
            _ if !data.prices => "Off".into(),
            _ if data.busy => "Updating…".into(),
            held => match self.updated(&held) {
                Some(at) => format!("Updated {at}"),
                None => "On".into(),
            },
        })
    }

    pub(super) fn investment_settings(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let data = self.finance.investments();
        let icon = |name| self.icons.marks.setting_icon(name);
        let prices = setting(
            icon("Prices"),
            "Automatic prices",
            if data.busy {
                "Updating…"
            } else {
                "From Lang & Schwarz, every half hour"
            },
            t,
        )
        .child(
            switch(
                t,
                "prices",
                "Automatic prices",
                data.prices,
                self.price_switch.value(),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                if this.finance.investments().prices {
                    this.switch_prices(false, cx);
                } else {
                    this.agree_to_prices(window, cx);
                }
            })),
        );
        let old_key = data.old_key.then(|| {
            section_card(t).mt_4().child(
                setting(
                    icon("Pin"),
                    "EODHD key",
                    "Still in Keychain. Momoni does not use it anymore",
                    t,
                )
                .child(
                    pill(t, "forget-price-key", "Remove key")
                        .child("Remove key")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.investing = this.finance.forget_price_key().err();
                            cx.notify();
                        })),
                ),
            )
        });
        let error = self.investing.or(data.message);
        div()
            .child(
                section_card(t)
                    .child(prices)
                    .children(self.priced(data.prices, t, cx)),
            )
            .children(old_key)
            .children(error.map(|error| note(error, t).text_color(rgb(t.warn()))))
            .child(note(
                "Momoni sends only the ISINs you hold, never units or amounts. Prices for crypto come from Binance.",
                t,
            ))
    }

    /// What has an ISIN, each once. With `found` only what the service priced.
    fn priced_holdings(&self, found: bool) -> Vec<Holding> {
        let mut held = self.finance.shares();
        held.extend(self.finance.investments().portfolio().holdings);
        // Crypto has a short code that the service does not know.
        held.retain(|h| parse_isin(&h.isin).is_some());
        held.sort_by(|a, b| a.isin.cmp(&b.isin));
        held.dedup_by(|a, b| a.isin == b.isin);
        // The last trade fills in where the service found nothing.
        held.retain(|h| !found || h.price > 0 && !h.from_trade);
        held
    }

    /// The holdings with a price, or the ones that could get it while it is off.
    fn priced(&self, on: bool, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        const SHOWN: usize = 7;
        let mut held = self.priced_holdings(false);
        let count = held.len();
        if count == 0 {
            return None;
        }
        let holdings = if count == 1 { "holding" } else { "holdings" };
        let text = if on {
            held = self.priced_holdings(true);
            match self.updated(&held) {
                Some(at) => format!(
                    "Prices for {} of {count} {holdings}  ·  Updated {at}",
                    held.len(),
                ),
                None => "No prices found yet".into(),
            }
        } else {
            format!("{count} {holdings} can get automatic prices")
        };
        let logos = held.iter().take(SHOWN).map(|h| {
            let name = self.finance.investment_name(&h.isin);
            self.icons.marks.company(name, t, 24.)
        });
        let shown = self.price_switch.value();
        Some(
            row()
                .min_h(px(46.))
                .pl(px(58.))
                .pr_3()
                .pb(px(8.))
                .gap_3()
                .when(!held.is_empty(), |d| {
                    d.child(row().gap(px(5.)).flex_shrink_0().children(logos))
                })
                .child(
                    t.caption(text)
                        .text_size(px(13.))
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .when(shown > 0., |d| {
                    d.child(
                        pill(t, "refresh-prices", "Refresh")
                            .opacity(shown)
                            .child("Refresh")
                            .on_click(cx.listener(|this, _, _, cx| {
                                // Nothing to do while the button fades out.
                                let job = this.finance.refresh_prices();
                                this.run_prices(job, cx);
                                cx.notify();
                            })),
                    )
                }),
        )
    }

    /// Each investment account with its value, for net worth.
    pub(super) fn investment_values(&self) -> Vec<(&'static str, Option<i128>, Account)> {
        let shares = self.finance.shares();
        let data = self.finance.investments();
        let mut values = vec![];
        if !shares.is_empty() {
            values.push((
                "Trade Republic shares",
                Some(totals(&shares).0),
                Account::Shares,
            ));
        }
        if data.tracking {
            values.push((INR_NAME, Some(data.portfolio().value), Account::Inr));
        }
        let binance = self.finance.binance();
        if binance.connected {
            values.push(("Binance", binance.total(), Account::Coins));
        }
        values
    }

    /// Lines on Overview, apart from the cash accounts.
    pub(super) fn investment_summary(&self, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let data = self.finance.investments();
        let shares = self.finance.shares();
        let bank_tile = |name| self.icons.marks.tile_size(name, "Bank", t, 38.);
        let mut lines = vec![];
        if !shares.is_empty() {
            let (value, cost) = totals(&shares);
            let name = BANKS[bank()].name;
            let below = (
                self.price_state(&shares),
                Some(gain_note(t, value - cost, cost, PERCENT)),
            );
            lines.push((bank_tile(name), name, below, money(value)));
        }
        let binance = self.finance.binance();
        if binance.connected {
            let total = binance.total();
            let value = total.map_or_else(|| "Unavailable".into(), money);
            // Like above, but only when every coin has a known cost.
            let known = binance.known().filter(|_| binance.all_known());
            let change = known.map(|(value, cost)| gain_note(t, value - cost, cost, PERCENT));
            let below = (self.binance_state(), change);
            lines.push((self.icons.marks.binance(38.), "Binance", below, value));
        }
        if data.tracking {
            let p = data.portfolio();
            let change = gain_note(t, p.gain(), p.paid_in, PERCENT);
            let below = (self.price_state(&p.holdings), Some(change));
            lines.push((bank_tile("OTP banka"), INR_NAME, below, money(p.value)));
        }
        if lines.is_empty() {
            return None;
        }
        let lines = lines
            .into_iter()
            .enumerate()
            .map(|(i, (tile, name, below, value))| {
                let id = (("open-investments", i).into(), false);
                pressable(line(id, tile, name.into(), below, None, value, t), name, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.go(Page::Investments);
                        cx.notify();
                    }),
                )
            });
        Some(card(t).mt_4().p(px(6.)).children(lines))
    }
}

#[cfg(test)]
mod tests {
    use super::{day, gain, percent, price, units};
    use std::cmp::Ordering;

    #[test]
    fn days_are_short() {
        let on = |text: &str| text.parse().unwrap();
        let days = ["2026-03-02", "2026-03-01", "2025-12-31"].map(|d| day(on(d), on("2026-03-02")));
        assert_eq!(days, ["today", "1 Mar", "31 Dec 2025"]);
    }

    #[test]
    fn amounts_are_readable() {
        assert_eq!(price(84_000_000), "€84.00");
        assert_eq!(price(84_500_000), "€84.50");
        assert_eq!(price(84_255_000), "€84.26");
        assert_eq!(
            (units(1_000_000), units(2_500_000)),
            ("1 unit".into(), "2.5 units".into())
        );
        assert_eq!(gain(550, 10_000), (Some("5.5%".into()), Ordering::Greater));
        assert_eq!(gain(-550, 10_000), (Some("5.5%".into()), Ordering::Less));
        assert_eq!(gain(-4, 10_000), (Some("0.0%".into()), Ordering::Equal));
        assert_eq!(gain(5, 0), (None, Ordering::Greater));
        assert_eq!(
            [0., 0.0004, 0.1234, 1.].map(percent),
            ["0.0%", "<0.1%", "12.3%", "100.0%"]
        );
    }
}
