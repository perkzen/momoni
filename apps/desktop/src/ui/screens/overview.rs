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
                        } else if account.cached || account.error.is_some() {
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
        page.child(row().mt_5().child(manage.child("Manage accounts")))
    }
}
