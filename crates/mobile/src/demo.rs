//! Made-up accounts for trials in the simulator. Never in a build for a phone.
use chrono::{Datelike, Days, Months, NaiveDate, Utc};
use momoni_core::{
    Activity, Balance,
    coins::{Amount, Coin},
    investments::{Cash, CashKind, Instrument, MICROS, ShareTrade, Trade},
};
use momoni_services::{Finance, import::Export};
use momoni_storage::{Check, Span, Store};
use std::path::Path;

struct Payments(Vec<Activity>);

impl Payments {
    fn add(&mut self, date: NaiveDate, title: &str, cents: i64) {
        let at = date.and_hms_opt(11, 0, 0).expect("a time").and_utc();
        self.0.push(Activity {
            mcc: None,
            counterparty: None,
            counterparty_bank: None,
            id: format!("demo:{}:{title}:{}", self.0.len(), at.timestamp()),
            timestamp: at.timestamp(),
            title: title.into(),
            kind: String::new(),
            cents,
            settled: true,
        });
    }
}

/// Fill an empty folder. Does nothing when it already has accounts.
pub fn seed(dir: &Path, today: NaiveDate) -> Result<(), Box<dyn std::error::Error>> {
    let mut store = Store::open(dir)?;
    if !store.selections("revolut")?.is_empty() {
        return Ok(());
    }
    let ago = |days: u64| today - Days::new(days);
    let mut revolut = Payments(vec![]);
    let mut otp = Payments(vec![]);
    for month in 0..5 {
        let first = today.with_day(1).expect("a first day") - Months::new(month);
        for (day, title, cents) in [
            (1, "Studio Lipa d.o.o. salary", 312_500),
            (2, "Netflix.com", -1_399),
            (3, "Spotify", -1_199),
            (4, "Telemach", -3_490),
            (6, "Elektro Ljubljana", -6_120),
            (9, "Claude.ai subscription", -2_200),
            (12, "Apple.com/bill", -999),
            (15, "Clever Fit", -2_990),
        ] {
            let date = first.with_day(day).expect("a day in every month");
            if date <= today {
                let account = if cents > 0 || day == 6 {
                    &mut otp
                } else {
                    &mut revolut
                };
                account.add(date, title, cents);
            }
        }
    }
    let shops: [(&str, i64); 14] = [
        ("SPAR Ljubljana", 2_418),
        ("Lidl", 3_761),
        ("Mercator", 1_892),
        ("Petrol", 5_840),
        ("McDonald's", 1_150),
        ("Hofer", 4_407),
        ("DM drogerie", 1_675),
        ("Wolt", 2_290),
        ("SPAR Ljubljana", 986),
        ("Zara", 6_995),
        ("Arriva", 520),
        ("Cafe Cacao", 780),
        ("IKEA", 8_930),
        ("MOL", 4_975),
    ];
    for day in 0..120 {
        let (title, cents) = shops[(day * 5 + day / 9) as usize % shops.len()];
        let change = (day as i64 * 37) % 411;
        revolut.add(ago(day), title, -(cents * 2 / 3 + change));
        if day % 3 == 0 {
            let (title, cents) = shops[(day / 3) as usize % shops.len()];
            otp.add(ago(day), title, -(cents / 2 + change));
        }
    }
    revolut.add(ago(3), "Ana Novak", -4_000);
    revolut.add(ago(11), "Booking.com", -18_600);
    revolut.add(ago(17), "Ryanair", -7_998);
    for month in 0..4 {
        let day = ago(20 + month * 30);
        otp.add(day, "REVOLUT**1234", -90_000);
        revolut.add(day, "Top-Up by *1234", 90_000);
    }

    let mut savings = Payments(vec![]);
    for month in 0..5 {
        savings.add(ago(7 + month * 30), "Interest", 667);
    }

    let now = Utc::now().timestamp();
    for (bank, labels, rows, balances) in [
        (
            "revolut",
            vec!["Current · EUR · •••• 0937"],
            vec![revolut],
            vec![264_315],
        ),
        (
            "otp",
            vec!["Current · EUR · •••• 4411", "Savings · EUR · •••• 8802"],
            vec![otp, savings],
            vec![471_962, 800_000],
        ),
    ] {
        let labels: Vec<String> = labels.into_iter().map(String::from).collect();
        store.select(bank, &labels)?;
        for (slot, (rows, cents)) in rows.into_iter().zip(balances).enumerate() {
            let slot = slot as u32;
            store.replace_activity(bank, slot, &rows.0, Span::default())?;
            store.record(
                bank,
                slot,
                &Balance {
                    cents,
                    kind: "Booked".into(),
                },
            )?;
        }
        store.set_check(
            bank,
            Check {
                at: now,
                limited: false,
                transactions: true,
            },
        )?;
    }

    let micros = |units: i64| units * MICROS;
    let price = |cents: i64| cents * (MICROS / 100);
    let mut broker = Payments(vec![]);
    broker.add(ago(200), "Transfer from savings", 620_000);
    let mut trades = vec![];
    for (days, isin, name, units, cents) in [
        (180, "IE00BK5BQT80", "Vanguard FTSE All-World", 28, 10_850),
        (120, "US67066G1040", "NVIDIA", 9, 11_240),
        (60, "US0378331005", "Apple", 4, 19_830),
    ] {
        let paid = units * cents + 100;
        broker.add(ago(days), name, -paid);
        // As the export marks it, so the list shows the company.
        broker.0.last_mut().expect("just added").kind = "Trade".into();
        trades.push(ShareTrade {
            id: format!("demo-{isin}"),
            name: name.into(),
            trade: Trade {
                id: 0,
                isin: isin.into(),
                date: ago(days),
                units: micros(units),
                price: price(cents),
                fee: 100,
            },
            unclear: false,
        });
    }
    let mut finance = Finance::open(dir)?;
    finance.import(Export {
        payments: broker.0,
        trades,
    })?;
    drop(finance);

    let set = |isin: &str, name: &str, cents: i64| {
        store.set_instrument(
            isin,
            &Instrument {
                name: name.into(),
                price: Some((price(cents), ago(1))),
            },
        )
    };
    set("IE00BK5BQT80", "Vanguard FTSE All-World", 12_980)?;
    set("US67066G1040", "NVIDIA", 14_710)?;
    set("US0378331005", "Apple", 22_105)?;
    set("SI0031102120", "Krka", 17_800)?;
    store.set_setting("investments", true)?;
    store.add_investment_cash(&Cash {
        id: 0,
        date: ago(150),
        kind: CashKind::Deposit,
        cents: 380_000,
        detected: false,
    })?;
    store.add_trade(&Trade {
        id: 0,
        isin: "SI0031102120".into(),
        date: ago(140),
        units: micros(20),
        price: price(15_100),
        fee: 250,
    })?;

    let coin = |asset: &str, amount: &str, price: &str| Coin {
        asset: asset.into(),
        amount: Amount::parse(amount).expect("an amount"),
        price: Amount::parse(price),
    };
    store.connect_binance()?;
    store.save_binance(
        &[
            coin("BTC", "0.031", "58000"),
            coin("ETH", "0.34", "2450"),
            coin("SOL", "2.5", "121.4"),
            coin("EUR", "35.20", "1"),
        ],
        "",
        now,
    )?;
    Ok(())
}
