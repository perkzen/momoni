//! Coins at Binance. Values only: Momoni does not know what they cost.
use super::{Part, line, share_bar};
use crate::{
    Dashboard,
    ui::{insights::money, theme::Theme},
};
use gpui::{prelude::*, *};
use momoni_core::coins::{Amount, Coin};

/// EUR for one coin: cents from one euro up, else the first four digits.
fn price(price: Amount) -> String {
    let one = Coin {
        asset: String::new(),
        amount: Amount::ONE,
        price: Some(price),
    };
    if price >= Amount::ONE {
        return money(one.value().unwrap_or_default());
    }
    let text = price.to_string();
    let digits = text.split_once('.').map_or("", |(_, digits)| digits);
    let zeros = digits.bytes().take_while(|c| *c == b'0').count();
    let shown = digits.get(..zeros + 4).unwrap_or(digits);
    format!("€0.{:0<2}", shown.trim_end_matches('0'))
}

/// Every decimal of an amount, with commas between thousands.
fn amount(amount: Amount) -> String {
    let text = amount.to_string();
    let whole = text
        .split_once('.')
        .map_or(text.len(), |(whole, _)| whole.len());
    let mut shown = String::new();
    for (i, c) in text.char_indices() {
        if i > 0 && i < whole && (whole - i).is_multiple_of(3) {
            shown.push(',');
        }
        shown.push(c);
    }
    shown
}

/// Why the total is not everything, if it is not.
fn missing(unpriced: usize, left_out: &str) -> Option<String> {
    let coins = match unpriced {
        0 => None,
        1 => Some("1 coin has no price, so the total leaves it out.".to_owned()),
        n => Some(format!(
            "{n} coins have no price, so the total leaves them out."
        )),
    };
    let earn = (!left_out.is_empty())
        .then(|| format!("Binance did not share {left_out}, so the total can be too low."));
    let notes: Vec<_> = coins.into_iter().chain(earn).collect();
    (!notes.is_empty()).then(|| notes.join(" "))
}

impl Dashboard {
    /// One part for every coin, in the order of the rows.
    pub(super) fn coin_parts(&self) -> Vec<Part> {
        let coins = self.finance.binance().coins().into_iter();
        coins
            .map(|coin| Part {
                isin: Some(coin.asset.clone()),
                name: self.icons.marks.coin_name(&coin.asset).to_owned(),
                value: coin.value().unwrap_or_default(),
                color: 0,
                share: 0.,
            })
            .collect()
    }

    /// What the totals with Binance leave out.
    pub(in crate::ui::screens) fn binance_note(&self) -> Option<String> {
        let data = self.finance.binance();
        if !data.connected {
            return None;
        }
        match data.total() {
            Some(total) => {
                missing(total.unpriced, data.left_out()).map(|note| format!("Binance: {note}"))
            }
            None => Some("Binance has not sent any values yet.".into()),
        }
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
        let value = total.map_or_else(|| "Unavailable".into(), |total| money(total.value));
        let lines = data.coins().into_iter().enumerate().map(|(i, coin)| {
            let worth = match (coin.value(), coin.price) {
                (Some(value), Some(each)) => {
                    (money(value), t.caption(format!("{} each", price(each))))
                }
                _ => ("No price".into(), t.caption("Not in the total")),
            };
            let bar = coin.price.is_some().then(|| share_bar(&parts[i..=i], t));
            let line = line(
                ("coin", i).into(),
                self.icons.marks.coin(&coin.asset, t, 38.),
                self.icons.marks.coin_name(&coin.asset).to_owned(),
                format!("{} {}", amount(coin.amount), coin.asset),
                bar,
                (worth.0, Some(worth.1)),
                t,
            );
            self.link_part(line, first + i, t, cx)
        });
        let lines: Vec<_> = lines.collect();
        let empty = total.is_some() && lines.is_empty();
        self.account_card(
            self.icons.marks.binance(38.),
            "Binance",
            self.binance_state(),
            amounts.then(|| (value, t.caption("Value only"))),
            parts,
            t,
        )
        .children(lines)
        .children(
            empty
                .then(|| "No coins in spot or Earn.".to_owned())
                .or_else(|| missing(total?.unpriced, data.left_out()))
                .map(|note| t.caption(note).text_size(px(13.)).px(px(12.)).py(px(8.))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Amount, amount, missing, price};

    #[test]
    fn small_prices_keep_their_digits() {
        let shown = |text| price(Amount::parse(text).unwrap());
        assert_eq!(shown("80000.126"), "€80,000.13");
        assert_eq!(shown("1"), "€1.00");
        assert_eq!(shown("0.5"), "€0.50");
        assert_eq!(shown("0.123456"), "€0.1234");
        assert_eq!(shown("0.00000385"), "€0.00000385");
        assert_eq!(shown("0.000000341880341880"), "€0.0000003418");
    }

    #[test]
    fn amounts_keep_every_decimal() {
        let shown = |text| amount(Amount::parse(text).unwrap());
        assert_eq!(shown("0.112233445566778899"), "0.112233445566778899");
        assert_eq!(shown("999.0001"), "999.0001");
        assert_eq!(shown("1210.5"), "1,210.5");
        assert_eq!(shown("15000000.12"), "15,000,000.12");
    }

    #[test]
    fn says_what_the_total_misses() {
        assert_eq!(missing(0, ""), None);
        assert!(missing(1, "").unwrap().contains("leaves it out"));
        let both = missing(2, "Locked Earn").unwrap();
        assert!(both.contains("2 coins") && both.contains("Locked Earn"));
    }
}
