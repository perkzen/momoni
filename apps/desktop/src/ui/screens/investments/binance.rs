//! Coins at Binance, with their gain where the purchases are known.
use super::{Part, gain_note, line, share_bar};
use crate::{
    Dashboard,
    ui::{
        insights::money,
        theme::{Account, Theme},
    },
};
use gpui::{prelude::*, *};
use momoni_services::view::{binance_missing, coin_amount, coin_price};

impl Dashboard {
    /// One part for every coin, in the order of the rows.
    pub(super) fn coin_parts(&self, t: Theme) -> Vec<Part> {
        let coins = self.finance.binance().coins().into_iter();
        coins
            .map(|coin| Part {
                cash: false,
                name: momoni_services::icons::coin_name(&coin.asset).to_owned(),
                value: coin.value().unwrap_or_default(),
                color: t.account(Account::Coins),
                share: 0.,
            })
            .collect()
    }

    /// `first` is the index of the first coin among all parts.
    pub(super) fn coins(
        &self,
        parts: &[Part],
        first: usize,
        amounts: bool,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let data = self.finance.binance();
        let total = data.total();
        let value = total.map_or_else(|| "Unavailable".into(), money);
        let lines = data.coins().into_iter().enumerate().map(|(i, coin)| {
            // The value already says how many euros there are.
            let below = if coin.asset == "EUR" {
                String::new()
            } else {
                let each = coin.price.map(|each| format!("  ·  {}", coin_price(each)));
                let each = each.unwrap_or_default();
                format!("{} {}{each}", coin_amount(coin.amount), coin.asset)
            };
            let value = coin.value().unwrap_or_default();
            let cost = data.paid(&coin.asset);
            let change = cost.map(|cost| gain_note(t, value - cost, cost));
            let line = line(
                (("coin", i).into(), self.allocation.hover == Some(first + i)),
                self.icons.marks.coin(&coin.asset, t),
                momoni_services::icons::coin_name(&coin.asset).to_owned(),
                (below, change),
                Some(share_bar(&parts[i..=i], t)),
                money(value),
                t,
            );
            self.link_part(line, first + i, cx)
        });
        let lines: Vec<_> = lines.collect();
        let empty = total.is_some() && lines.is_empty();
        self.account_card(
            self.icons.marks.binance(38.),
            "Binance",
            self.binance_state(),
            amounts.then_some(value),
            parts,
            t,
        )
        .children(lines)
        .children(
            empty
                .then(|| "No coins with a value in spot or Earn.".to_owned())
                .or_else(|| binance_missing(data.left_out()))
                .map(|note| t.caption(note).text_size(px(13.)).px(px(12.)).py(px(8.))),
        )
    }
}
