use crate::ui::{
    components::{heading, row, section},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use chrono::{DateTime, Local};
use gpui::{prelude::*, *};
use momoni_core::euro;

fn updated_at(timestamp: i64) -> Option<String> {
    let time = DateTime::from_timestamp(timestamp, 0)?.with_timezone(&Local);
    let now = Local::now();
    let format = if time.date_naive() == now.date_naive() {
        "Updated %H:%M"
    } else {
        "Updated %d %b %Y, %H:%M"
    };
    Some(time.format(format).to_string())
}

impl Dashboard {
    pub(in crate::ui) fn overview(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let mut page = div().child(heading("Overview"));
        let manage = t
            .button(true)
            .id("manage")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.navigate(false);
                cx.notify()
            }));
        if self
            .finance
            .connections()
            .iter()
            .all(|c| c.accounts.is_empty())
        {
            return page.child(
                div()
                    .mt(px(90.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(self.icons.connections(t))
                    .child(
                        div()
                            .mt_6()
                            .text_size(px(23.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No accounts connected"),
                    )
                    .child(
                        t.caption("Your balances will appear here once you connect a bank.")
                            .mt_2()
                            .mb_5(),
                    )
                    .child(manage.child("Go to integrations")),
            );
        }
        if self
            .finance
            .connections()
            .iter()
            .flat_map(|c| &c.accounts)
            .all(|a| a.hidden)
        {
            return page.child(
                div()
                    .mt_9()
                    .child(t.caption("All accounts are hidden."))
                    .child(manage.mt_4().child("Manage accounts")),
            );
        }
        let total = self.finance.total_cents();
        page = page
            .child(t.caption("Total cash").mt_9())
            .child(
                div()
                    .text_size(px(44.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb_8()
                    .child(total.map(euro).unwrap_or_else(|| "Unavailable".into())),
            )
            .child(section("Accounts", t));
        for (i, link) in self.finance.connections().iter().enumerate() {
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                let (amount, status) = match &account.balance {
                    Some(balance) => (
                        euro(balance.cents),
                        if link.busy {
                            "Updating…"
                        } else if account.cached
                            || account.error.is_some()
                            || link.message.is_some()
                        {
                            "Last known balance"
                        } else {
                            balance.kind.as_str()
                        },
                    ),
                    None => ("—".to_string(), "Balance unavailable"),
                };
                page =
                    page.child(
                        row()
                            .gap_4()
                            .h(px(84.))
                            .child(self.icons.tile(i))
                            .child(
                                div()
                                    .flex_1()
                                    .child(BANKS[i].name)
                                    .child(t.caption(format!("{} · {status}", account.label))),
                            )
                            .child(
                                div().flex().flex_col().items_end().child(amount).when_some(
                                    account.updated_at.and_then(updated_at),
                                    |d, stamp| d.child(t.caption(stamp).text_size(px(12.))),
                                ),
                            ),
                    )
            }
        }
        page = page.child(row().mt_5().child(manage.child("Manage accounts")));
        let history = self.finance.entries();
        let mut enabled = false;
        let mut stale = false;
        for (i, link) in self.finance.connections().iter().enumerate() {
            if !matches!(BANKS[i].id, "otp" | "revolut") {
                continue;
            }
            for account in link.accounts.iter().filter(|a| !a.hidden) {
                enabled |= link.transactions_enabled || !account.activity.is_empty();
                stale |= (account.cached || link.message.is_some() || account.error.is_some())
                    && (link.transactions_enabled || !account.activity.is_empty());
            }
        }
        if enabled {
            let limit = self.activity_limit.max(10);
            page = page.child(
                row()
                    .mt_9()
                    .justify_between()
                    .child(section("Transactions", t))
                    .child(t.caption(if stale {
                        "Last saved activity"
                    } else {
                        "Booked · Last 90 days"
                    })),
            );
            if history.is_empty() {
                page = page.child(
                    t.caption(if stale {
                        "Transaction history unavailable"
                    } else {
                        "No booked EUR transactions"
                    })
                    .mt_4(),
                );
            }
            for entry in history.iter().take(limit) {
                let (i, item) = (entry.bank, entry.row);
                let date = DateTime::from_timestamp(item.timestamp, 0)
                    .map(|d| d.format("%d %b").to_string())
                    .unwrap_or_default();
                let amount = if item.cents > 0 {
                    format!("+{}", euro(item.cents))
                } else {
                    euro(item.cents)
                };
                page =
                    page.child(
                        row()
                            .h(px(64.))
                            .gap_4()
                            .border_b_1()
                            .border_color(rgb(t.rule))
                            .child(self.icons.marks.tile(&item.title, entry.category, t))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .child(div().truncate().child(
                                        momoni_core::merchant::display(&item.title).to_owned(),
                                    ))
                                    .child(
                                        t.caption(format!(
                                            "{date} · {} · {}",
                                            BANKS[i].name, entry.label
                                        ))
                                        .text_size(px(12.)),
                                    ),
                            )
                            .child(amount),
                    );
            }
            if history.len() > 10 {
                let more = history.len() > limit;
                page = page.child(
                    t.button(false)
                        .id("transactions-more")
                        .mt_4()
                        .child(if more { "Show more" } else { "Show less" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.activity_limit = if more { limit + 30 } else { 10 };
                            cx.notify()
                        })),
                );
            }
        }
        for account in self
            .finance
            .connections()
            .iter()
            .zip(BANKS)
            .filter(|(_, b)| b.id == "trade-republic")
            .flat_map(|(l, _)| &l.accounts)
            .filter(|a| !a.hidden && !a.activity.is_empty())
        {
            let spent = account.activity.iter().map(|a| a.spending()).sum::<i128>();
            page = page.child(
                row()
                    .mt_9()
                    .justify_between()
                    .child(section("Trade Republic · Recent activity", t))
                    .child(t.caption(format!(
                            "Net card spend  {}",
                            i64::try_from(spent)
                                .map(euro)
                                .unwrap_or_else(|_| "—".into())
                        ))),
            );
            for item in &account.activity {
                let date = DateTime::from_timestamp(item.timestamp, 0)
                    .map(|d| d.with_timezone(&Local).format("%d %b %Y").to_string())
                    .unwrap_or_default();
                let state = if item.settled { "" } else { " · Unconfirmed" };
                page = page.child(
                    row()
                        .h(px(60.))
                        .gap_4()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(item.title.clone()))
                                .child(t.caption(format!("{} · {date}{state}", item.kind))),
                        )
                        .child(euro(item.cents)),
                );
            }
        }
        page
    }
}
