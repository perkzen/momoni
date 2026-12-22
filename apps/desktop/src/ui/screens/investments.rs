//! Shares from the Trade Republic export, and the OTP INR: its value, what it
//! holds and how it got there.
use crate::{
    BANKS, Dashboard,
    form::{Field, Form},
    ui::{
        Page,
        components::{
            card, empty_card, feature_card, figure, heading, link, pill, row, rule, section,
            section_card, setting,
        },
        import::bank,
        insights::money,
        theme::Theme,
    },
};
use chrono::{Local, NaiveDate};
use gpui::{prelude::*, *};
use momoni_core::investments::{
    CashKind, Holding, INR_NAME, Portfolio, Trade, micros, parse_amount, parse_isin, parse_micros,
};
use momoni_services::PRICES_URL;

type Apply = Box<dyn Fn(&mut Dashboard, &[&str]) -> Result<(), &'static str>>;

const DATE: &str = "Write the date as YYYY-MM-DD.";

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn date(text: &str) -> Result<NaiveDate, &'static str> {
    text.parse().map_err(|_| DATE)
}

fn day(date: NaiveDate) -> String {
    date.format("%-d %b %Y").to_string()
}

/// At least two decimals, and more only when the price has them.
fn price(value: i64) -> String {
    let text = micros(value);
    let decimals = text.split_once('.').map_or(0, |(_, d)| d.len());
    match decimals {
        0 => format!("€{text}.00"),
        1 => format!("€{text}0"),
        _ => format!("€{text}"),
    }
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

/// The change with its share of the money put in, when there is any.
fn gain(cents: i128, base: i128) -> String {
    if base <= 0 {
        return signed(cents);
    }
    let percent = cents as f64 / base as f64 * 100.;
    let percent = format!("{percent:+.1}%").replace('-', "−");
    format!("{}  ·  {percent}", signed(cents))
}

fn tint(t: Theme, cents: i128) -> Rgba {
    match (cents > 0, t.light()) {
        (true, true) => rgb(0x19744e),
        (true, false) => rgb(0x79c6a1),
        _ => rgb(t.muted),
    }
}

fn trade(values: &[&str]) -> Result<(Trade, String), &'static str> {
    let &[kind, isin, name, on, count, each, fee] = values else {
        return Err("Fill in the trade.");
    };
    let isin = parse_isin(isin).ok_or("Check the ISIN. It has 12 letters and digits.")?;
    let count = parse_micros(count).ok_or("Check the units, for example 5 or 0,25.")?;
    let price = parse_micros(each).ok_or("Check the price for one unit, for example 84,25.")?;
    let fee = if fee.is_empty() {
        0
    } else {
        parse_amount(fee).ok_or("Check the fees, for example 1,20.")?
    };
    let trade = Trade {
        id: 0,
        isin,
        date: date(on)?,
        units: if kind == "Sell" { -count } else { count },
        price,
        fee,
    };
    Ok((trade, name.chars().take(80).collect()))
}

/// What holdings are worth, and what they cost.
fn totals(holdings: &[Holding]) -> (i128, i128) {
    holdings
        .iter()
        .fold((0, 0), |(value, cost), h| (value + h.value, cost + h.cost))
}

fn value_card(
    name: String,
    value: i128,
    change: i128,
    base: i128,
    base_name: &str,
    t: Theme,
) -> Div {
    feature_card(t).child(t.caption(name)).child(
        row()
            .flex_wrap()
            .gap_x_3()
            .child(figure(t, money(value), 40.))
            .child(
                div()
                    .px_2()
                    .py(px(3.))
                    .rounded_full()
                    .bg(rgb(t.ink).alpha(0.07))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tint(t, change))
                    .child(gain(change, base)),
            )
            .child(t.caption(format!("{} {base_name}", money(base)))),
    )
}

fn holdings_card(t: Theme) -> Div {
    card(t).p(px(6.)).pb(px(8.)).child(
        div()
            .px(px(12.))
            .pt(px(10.))
            .pb(px(6.))
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("Holdings"),
    )
}

/// A row that opens a form.
fn line(
    id: ElementId,
    icon: Div,
    name: String,
    below: String,
    amount: String,
    note: Div,
    t: Theme,
) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .focusable()
        .tab_stop(true)
        .focus_visible(|r| r.bg(rgb(t.active)))
        .h(px(60.))
        .px(px(12.))
        .gap_3()
        .rounded(px(11.))
        .cursor_pointer()
        .hover(|r| r.bg(rgb(t.ink).alpha(0.07)))
        .active(|r| r.opacity(0.8))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                .child(t.caption(below).truncate().text_size(px(12.5)).mt(px(1.))),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_right()
                .child(div().font_weight(FontWeight::MEDIUM).child(amount))
                .child(note.text_size(px(12.5)).mt(px(1.))),
        )
}

enum Item {
    Trade(i64),
    Cash(i64),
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

    fn add_trade(&self, cx: &mut Context<Self>) {
        let form = Form {
            title: "Add a trade".into(),
            detail: "Copy it from the trade confirmation (obračun). Prices and fees are in EUR."
                .into(),
            action: "Add",
            fields: vec![
                Field::choice("Type", vec!["Buy", "Sell"]),
                Field::text("ISIN", "IE00B4L5Y983", ""),
                Field::text("Name", "Optional", ""),
                Field::text("Date", "YYYY-MM-DD", today().to_string()),
                Field::text("Units", "5", ""),
                Field::text("Price per unit", "84,25", ""),
                Field::text("Fees", "0", ""),
            ],
            error: None,
        };
        let apply = |this: &mut Self, values: &[&str]| {
            let (trade, name) = trade(values)?;
            this.finance.add_trade(trade, &name, today())
        };
        self.investment_form(form, Box::new(apply), cx);
    }

    fn add_investment_cash(&self, cx: &mut Context<Self>) {
        let form = Form {
            title: "Add cash".into(),
            detail: "Deposits from your connected OTP account are added for you. Add older deposits, withdrawals, dividends and separate fees here."
                .into(),
            action: "Add",
            fields: vec![
                Field::choice("Type", CashKind::TYPED.map(CashKind::name).to_vec()),
                Field::text("Amount", "100,00", ""),
                Field::text("Date", "YYYY-MM-DD", today().to_string()),
            ],
            error: None,
        };
        let apply = |this: &mut Self, values: &[&str]| {
            let &[kind, amount, on] = values else {
                return Err("Fill in the amount.");
            };
            let kind = CashKind::parse(kind).ok_or("Choose a type.")?;
            let cents = parse_amount(amount).ok_or("Check the amount, for example 100,00.")?;
            this.finance.add_cash(kind, cents, date(on)?, today())
        };
        self.investment_form(form, Box::new(apply), cx);
    }

    fn correct_investment_cash(&self, cx: &mut Context<Self>) {
        let form = Form {
            title: "Correct the cash".into(),
            detail: "Enter the cash OTP shows for your INR. Momoni saves the difference as a correction in the history."
                .into(),
            action: "Save",
            fields: vec![Field::text("Cash in OTP", "0,00", "")],
            error: None,
        };
        let apply = |this: &mut Self, values: &[&str]| {
            let shown = values.first().and_then(|v| parse_amount(v));
            let shown = shown.ok_or("Check the amount, for example 12,40.")?;
            this.finance.correct_cash(shown, today())
        };
        self.investment_form(form, Box::new(apply), cx);
    }

    fn edit_holding(&self, isin: &str, cx: &mut Context<Self>) {
        let isin = isin.to_owned();
        let name = self.finance.investment_name(&isin);
        let form = Form {
            title: name.to_owned(),
            detail: format!(
                "{isin}. Leave the price empty to keep the current one. A newer closing price replaces it."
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

    /// Ask first, then run `action` unless Momoni was locked in the meantime.
    fn confirm_investment(
        &self,
        (title, detail, action): (&str, &str, &'static str),
        level: PromptLevel,
        run: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(level, title, Some(detail), &["Cancel", action], cx);
        cx.spawn(async move |this, cx| {
            if let Ok(1) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    if !this.guard.locked() {
                        run(this, cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn check_prices(&mut self, cx: &mut Context<Self>) {
        let job = self.finance.scheduled_prices(today());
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
                this.finance.finish_prices(done, today());
                cx.notify();
            });
        })
        .detach();
    }

    fn connect_prices(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_investment(
            (
                "Get daily prices from EODHD?",
                "Copy your EODHD API key first. While Momoni is open it sends your key and the ISINs you hold to EODHD, normally once a day. It never sends units or amounts. The key is saved in Keychain.",
                "Paste key",
            ),
            PromptLevel::Info,
            |this, cx| {
                let text = cx.read_from_clipboard().and_then(|item| item.text());
                let job = this.finance.connect_prices(&text.unwrap_or_default());
                if job.is_some() {
                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                }
                this.run_prices(job, cx);
            },
            window,
            cx,
        );
    }

    pub(in crate::ui) fn investments(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let data = self.finance.investments();
        let shares = self.finance.shares();
        // Without shares the INR is the whole page.
        let alone = shares.is_empty() && self.finance.unclear_shares().is_empty();
        let actions = data.tracking.then(|| {
            row()
                .gap_2()
                .child(
                    pill(t, "add-cash", "Add cash")
                        .child("Add cash")
                        .on_click(cx.listener(|this, _, _, cx| this.add_investment_cash(cx))),
                )
                .child(
                    pill(t, "add-trade", "Add trade")
                        .child("Add trade")
                        .on_click(cx.listener(|this, _, _, cx| this.add_trade(cx))),
                )
        });
        let page = div().flex().flex_col();
        let page = if alone {
            page.child(heading("Investments").children(actions))
        } else {
            page.child(heading("Investments"))
                .child(self.shares(&shares, t, cx))
                .when(data.tracking, |d| {
                    d.child(
                        row()
                            .mt(px(34.))
                            .mb_4()
                            .justify_between()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                div()
                                    .text_size(px(21.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(INR_NAME),
                            )
                            .children(actions),
                    )
                })
        };
        if !data.tracking {
            return page
                .children(data.message.map(|m| t.caption(m).px(px(18.)).mt_3()))
                .child(self.start_tracking(t, cx).when(!alone, |d| d.mt(px(26.))));
        }
        let portfolio = data.portfolio();
        page.child(self.investment_value(&portfolio, t))
            .children(
                self.investing
                    .or(data.message)
                    .map(|error| t.caption(error).px(px(18.)).mt_3()),
            )
            .child(self.holdings(&portfolio, t, cx).mt_4())
            .child(self.investment_history(t, cx))
    }

    fn start_tracking(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let found = match self.finance.inr_payments() {
            0 => {
                "Momoni adds deposits from your connected OTP account. You add what you buy.".into()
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
                t.button(true)
                    .id("start-investments")
                    .role(Role::Button)
                    .aria_label("Start tracking")
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(|r| r.underline())
                    .active(|r| r.opacity(0.74))
                    .mt_5()
                    .child("Start tracking")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.investing = this.finance.track_investments().err();
                        cx.notify();
                    })),
            )
    }

    fn investment_value(&self, p: &Portfolio, t: Theme) -> Div {
        let name = format!("{INR_NAME} value");
        value_card(name, p.value, p.gain(), p.paid_in, "paid in", t)
            .when(p.cash < 0, |d| {
                d.child(
                    t.caption("Purchases are higher than deposits. Add older deposits, or correct the cash below.")
                        .text_size(px(13.))
                        .mt_2(),
                )
            })
    }

    fn holdings(&self, p: &Portfolio, t: Theme, cx: &mut Context<Self>) -> Div {
        holdings_card(t)
            .children(self.holding_lines("holding", &p.holdings, t, cx))
            .child(
                line(
                    "inr-cash".into(),
                    self.icons.marks.category_icon("Cash", 38.),
                    "Uninvested cash".into(),
                    "Worked out from the history below".into(),
                    money(p.cash),
                    t.caption("Adjust"),
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.correct_investment_cash(cx))),
            )
    }

    fn holding_lines(
        &self,
        id: &'static str,
        holdings: &[Holding],
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let rows = holdings.iter().enumerate().map(|(i, h)| {
            let source = if h.from_trade {
                "your last trade, "
            } else {
                ""
            };
            let below = if h.price > 0 {
                format!(
                    "{}  ·  {}, {source}{}",
                    units(h.units),
                    price(h.price),
                    day(h.priced)
                )
            } else {
                format!("{}  ·  Click to type the price", units(h.units))
            };
            let change = h.value - h.cost;
            let note = t.caption(gain(change, h.cost)).text_color(tint(t, change));
            let isin = h.isin.clone();
            let name = self.finance.investment_name(&h.isin);
            line(
                (id, i).into(),
                self.icons.marks.company(name, t, 38.),
                name.to_owned(),
                below,
                money(h.value),
                note,
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.edit_holding(&isin, cx)))
        });
        rows.collect()
    }

    /// Shares from the export of the bank that has one.
    fn shares(&self, holdings: &[Holding], t: Theme, cx: &mut Context<Self>) -> Div {
        let (value, cost) = totals(holdings);
        let unclear = self.finance.unclear_shares();
        div()
            .child(value_card(
                format!("{} shares", BANKS[bank()].name),
                value,
                value - cost,
                cost,
                "invested",
                t,
            ))
            .child(
                holdings_card(t)
                    .mt_4()
                    .children(self.holding_lines("share", holdings, t, cx))
                    .when(!unclear.is_empty(), |d| {
                        d.child(
                            t.caption(format!(
                                "Check the number of shares in {}: {}. The export has a change that Momoni cannot read.",
                                BANKS[bank()].name,
                                unclear.join(", ")
                            ))
                            .text_size(px(13.))
                            .px(px(12.))
                            .py(px(8.)),
                        )
                    }),
            )
    }

    fn investment_history(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let data = self.finance.investments();
        let mut rows: Vec<(NaiveDate, Item, String, String, i128)> = data
            .trades
            .iter()
            .map(|trade| {
                let kind = if trade.units < 0 { "Sold" } else { "Bought" };
                let count = trade.units.abs();
                (
                    trade.date,
                    Item::Trade(trade.id),
                    format!("{kind} {}", self.finance.investment_name(&trade.isin)),
                    format!("{} at {}", units(count), price(trade.price)),
                    -trade.amount() - i128::from(trade.fee),
                )
            })
            .chain(data.cash.iter().map(|c| {
                let source = if c.detected {
                    "From OTP banka"
                } else {
                    "Added by you"
                };
                (
                    c.date,
                    Item::Cash(c.id),
                    c.kind.name().to_owned(),
                    source.to_owned(),
                    i128::from(c.cents),
                )
            }))
            .collect();
        if rows.is_empty() {
            return div();
        }
        rows.sort_by_key(|(date, ..)| std::cmp::Reverse(*date));
        let list = rows.into_iter().enumerate().map(|(i, row_data)| {
            let (date, item, name, detail, cents) = row_data;
            row()
                .h(px(56.))
                .px(px(12.))
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name.clone()))
                        .child(
                            t.caption(format!("{}  ·  {detail}", day(date)))
                                .truncate()
                                .text_size(px(12.5))
                                .mt(px(1.)),
                        ),
                )
                .child(div().flex_shrink_0().child(signed(cents)))
                .child(
                    row()
                        .id(("remove-investment", i))
                        .role(Role::Button)
                        .aria_label(format!("Remove {name}, {}", day(date)))
                        .focusable()
                        .tab_stop(true)
                        .focus_visible(|r| r.bg(rgb(t.active)))
                        .size(px(28.))
                        .justify_center()
                        .rounded_full()
                        .text_color(rgb(t.muted))
                        .text_size(px(18.))
                        .cursor_pointer()
                        .hover(|r| r.bg(rgb(t.active)))
                        .child("×")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let (trade, id) = match item {
                                Item::Trade(id) => (true, id),
                                Item::Cash(id) => (false, id),
                            };
                            this.confirm_investment(
                                (
                                    "Remove this entry?",
                                    "It no longer counts toward your INR. To change an entry, remove it and add it again.",
                                    "Remove",
                                ),
                                PromptLevel::Warning,
                                move |this, _| {
                                    let result = if trade {
                                        this.finance.remove_trade(id)
                                    } else {
                                        this.finance.remove_cash(id)
                                    };
                                    this.investing = result.err();
                                },
                                window,
                                cx,
                            );
                        })),
                )
        });
        div()
            .mt(px(26.))
            .child(section("History", t).child(card(t).p(px(6.)).children(list)))
    }

    /// For Settings, once there is something to price or delete.
    pub(super) fn investment_settings(&self, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let data = self.finance.investments();
        if !data.tracking && !data.prices && self.finance.shares().is_empty() {
            return None;
        }
        let icon = |name| {
            row()
                .size(px(42.))
                .justify_center()
                .flex_shrink_0()
                .child(self.icons.marks.symbol(name, 20.))
        };
        let prices = if data.prices {
            setting(
                icon("Daily"),
                "Daily prices",
                if data.busy {
                    "Updating…"
                } else {
                    "Closing prices in EUR from EODHD"
                },
                t,
            )
            .child(
                pill(t, "forget-prices", "Remove key")
                    .child("Remove key")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.investing = this.finance.forget_price_key().err();
                        cx.notify();
                    })),
            )
            .child(
                pill(t, "refresh-prices", "Refresh")
                    .child("Refresh")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let job = this.finance.refresh_prices();
                        this.run_prices(job, cx);
                        cx.notify();
                    })),
            )
        } else {
            setting(
                icon("Daily"),
                "Daily prices",
                "Off. Add your own EODHD key, or type prices in Investments.",
                t,
            )
            .child(
                pill(t, "get-price-key", "Get a key ↗")
                    .child("Get a key ↗")
                    .on_click(|_, _, cx| cx.open_url(PRICES_URL)),
            )
            .child(
                pill(t, "paste-price-key", "Paste key")
                    .child("Paste key")
                    .on_click(cx.listener(|this, _, window, cx| this.connect_prices(window, cx))),
            )
        };
        let delete = setting(
            icon("Other"),
            "Investment data",
            "Trades, deposits and prices, saved on this Mac",
            t,
        )
        .child(
            link(t, "delete-investments", "Delete all").on_click(cx.listener(
                |this, _, window, cx| {
                    this.confirm_investment(
                        (
                            "Delete all investment data?",
                            "This removes every trade and deposit you added, all prices and your EODHD key from this Mac. Your bank connections and imported shares stay.",
                            "Delete all",
                        ),
                        PromptLevel::Warning,
                        |this, _| this.investing = this.finance.delete_investments().err(),
                        window,
                        cx,
                    );
                },
            )),
        );
        let list = section("Investments", t).child(
            section_card(t)
                .child(prices)
                .when_some(self.investing.or(data.message), |d, message| {
                    d.child(t.caption(message).text_size(px(13.)).px(px(70.)).pb_3())
                })
                .when(data.tracking, |d| d.child(rule(t)).child(delete)),
        );
        Some(list)
    }

    /// Lines on Overview, apart from the cash accounts.
    pub(super) fn investment_summary(&self, t: Theme, cx: &mut Context<Self>) -> Option<Div> {
        let data = self.finance.investments();
        let shares = self.finance.shares();
        let mut lines = vec![];
        if !shares.is_empty() {
            let (value, cost) = totals(&shares);
            let name = BANKS[bank()].name;
            lines.push((
                name,
                name,
                "Shares, not part of total cash",
                value,
                value - cost,
                cost,
            ));
        }
        if data.tracking {
            let p = data.portfolio();
            let below = "Investments, not part of total cash";
            lines.push(("OTP banka", INR_NAME, below, p.value, p.gain(), p.paid_in));
        }
        if lines.is_empty() {
            return None;
        }
        let lines =
            lines
                .into_iter()
                .enumerate()
                .map(|(i, (bank, name, below, value, change, base))| {
                    line(
                        ("open-investments", i).into(),
                        self.icons.marks.tile_size(bank, "Bank", t, 38.),
                        name.into(),
                        below.into(),
                        money(value),
                        t.caption(gain(change, base)).text_color(tint(t, change)),
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go(Page::Investments);
                        cx.notify();
                    }))
                });
        Some(card(t).mt_4().p(px(6.)).children(lines))
    }
}

#[cfg(test)]
mod tests {
    use super::{gain, price, trade, units};

    #[test]
    fn reads_a_trade_as_typed() {
        let typed = [
            "Buy",
            " ie00b4l5y983",
            "World",
            "2026-03-02",
            "2,5",
            "84,255",
            "",
        ];
        let (buy, name) = trade(&typed).unwrap();
        assert_eq!((buy.units, buy.price, buy.fee), (2_500_000, 84_255_000, 0));
        assert_eq!(
            (buy.isin.as_str(), name.as_str()),
            ("IE00B4L5Y983", "World")
        );
        let mut sale = typed;
        (sale[0], sale[6]) = ("Sell", "1,2");
        let sale = trade(&sale).unwrap().0;
        assert_eq!((sale.units, sale.fee), (-2_500_000, 120));
        for (field, wrong) in [
            (1, "IE00B4L5Y984"),
            (3, "2.3.2026"),
            (4, "0"),
            (5, ""),
            (6, "-1"),
        ] {
            let mut bad = typed;
            bad[field] = wrong;
            assert!(trade(&bad).is_err(), "{wrong}");
        }
    }

    #[test]
    fn amounts_are_readable() {
        assert_eq!(price(84_000_000), "€84.00");
        assert_eq!(price(84_500_000), "€84.50");
        assert_eq!(price(84_255_000), "€84.255");
        assert_eq!(
            (units(1_000_000), units(2_500_000)),
            ("1 unit".into(), "2.5 units".into())
        );
        assert_eq!(gain(550, 10_000), "+€5.50  ·  +5.5%");
        assert_eq!(gain(-550, 10_000), "−€5.50  ·  −5.5%");
        assert_eq!(gain(5, 0), "+€0.05");
    }
}
