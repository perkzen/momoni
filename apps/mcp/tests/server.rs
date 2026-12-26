//! Runs the real server on made-up accounts, the way an agent would.
use chrono::{Days, Local, NaiveDate};
use momoni_core::{
    Activity, Balance,
    coins::{Amount, Coin, Move},
    investments::{ShareTrade, Trade},
};
use momoni_storage::Store;
use serde_json::{Value, json};
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

struct Data(PathBuf);
impl Drop for Data {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn day(ago: u64) -> NaiveDate {
    Local::now().date_naive() - Days::new(ago)
}

/// Noon, in milliseconds.
fn moment(ago: u64) -> i64 {
    row("", ago, "", 0).timestamp * 1000
}

fn row(id: &str, ago: u64, title: &str, cents: i64) -> Activity {
    Activity {
        id: format!("secret-reference-{id}"),
        timestamp: day(ago)
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp(),
        title: title.into(),
        kind: "Debit".into(),
        cents,
        settled: true,
        counterparty: Some("secret-hash-of-someone".into()),
        ..Default::default()
    }
}

fn seed(name: &str, allowed: bool) -> Data {
    let dir = std::env::temp_dir().join(format!("momoni-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut db = Store::open(&dir).unwrap();
    let mut account = |bank: &str, slot, cents, rows: &[Activity]| {
        let kind = "Booked".into();
        db.record(bank, slot, &Balance { cents, kind }).unwrap();
        db.replace_activity(bank, slot, rows, Default::default())
            .unwrap();
    };
    let mut pending = row("5", 0, "Hofer", -999);
    pending.settled = false;
    let own = Activity {
        counterparty: Some("secret-hash-otp".into()),
        ..row("4", 3, "Ana Novak", 5000)
    };
    let mut rows = vec![
        row("1", 2, "LIDL Ljubljana", -1234),
        row("2", 2, "Spotify", -1099),
        row("3", 33, "Spotify", -1099),
        own,
        pending,
    ];
    rows.extend((0..60).map(|i| row(&format!("bulk{i}"), 40, "Kavarna", -100)));
    account("revolut", 0, 100_010, &rows);
    account("otp", 0, 25_001, &[row("1", 50, "Plača d.o.o.", 200_000)]);
    account("otp", 1, 777_777, &[row("1", 5, "Hidden shop", -4321)]);
    db.select("revolut", &["Personal •••• 1111".into()])
        .unwrap();
    db.select(
        "otp",
        &["Current •••• 2222".into(), "Secret savings".into()],
    )
    .unwrap();
    db.set_identity("otp", 0, "secret-hash-otp").unwrap();
    db.set_hidden("otp", &[false, true]).unwrap();
    db.set_setting("assistants", allowed).unwrap();
    let decimal = |text| Amount::parse(text).unwrap();
    let coin = Coin {
        asset: "BTC".into(),
        amount: decimal("0.5"),
        price: Some(decimal("80000.123456789")),
    };
    let unpriced = Coin {
        asset: "ODD".into(),
        amount: decimal("0.000000000000000001"),
        price: None,
    };
    db.save_binance(&[unpriced, coin], "Locked Earn", 1_800_000_000)
        .unwrap();
    let bought = Move {
        id: "trade BTCEUR secret-order-1".into(),
        at: moment(9),
        got: Some(("BTC".into(), decimal("0.5"))),
        gave: Some(("EUR".into(), decimal("30000"))),
        fee: Some(("BNB".into(), decimal("0.01"))),
        eur: Some(decimal("30000")),
    };
    let deposit = Move {
        id: "deposit secret-order-2".into(),
        at: moment(4),
        got: Some(("ODD".into(), decimal("1"))),
        ..Move::default()
    };
    db.save_coin_history("test", &[bought, deposit], 1, false)
        .unwrap();
    Data(dir)
}

/// Send lines, close the input and return the replies once the server exits.
fn run(data: &Data, lines: &[Value]) -> Vec<Value> {
    let mut server = Command::new(env!("CARGO_BIN_EXE_momoni-mcp"))
        .env("MOMONI_DATA_DIR", &data.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    for line in lines {
        writeln!(input, "{line}").unwrap();
    }
    drop(input);
    let out = server.wait_with_output().unwrap();
    assert!(out.status.success());
    let mut replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("only protocol messages on stdout"))
        .collect();
    replies.sort_by_key(|r| r["id"].as_u64());
    replies
}

/// One tool call each, in the current protocol.
fn ask(data: &Data, calls: &[(&str, Value)]) -> Vec<Value> {
    let lines: Vec<_> = calls
        .iter()
        .enumerate()
        .map(|(i, (name, arguments))| {
            json!({"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": {
                "name": name, "arguments": arguments, "_meta": meta()}})
        })
        .collect();
    run(data, &lines)
        .into_iter()
        .map(|r| r["result"].clone())
        .collect()
}

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

#[test]
fn answers_old_and_new_clients_and_marks_what_can_change() {
    let data = seed("eras", true);
    let old = run(
        &data,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "test", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {"name": "accounts", "arguments": {}}}),
        ],
    );
    assert_eq!(old[0]["result"]["protocolVersion"], "2025-06-18");
    let new = run(
        &data,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": meta()}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {"_meta": meta()}}),
        ],
    );
    assert_eq!(new[0]["result"]["capabilities"], json!({"tools": {}}));
    for list in [&old[1], &new[1]] {
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 15);
        let with = |hint: &str, value: bool| {
            let mut names: Vec<_> = tools
                .iter()
                .filter(|t| t["annotations"][hint] == value)
                .map(|t| t["name"].as_str().unwrap())
                .collect();
            names.sort();
            names
        };
        let changing = [
            "delete_inr",
            "import_trade_republic",
            "remove_inr_entry",
            "update_inr",
        ];
        assert_eq!(with("readOnlyHint", false), changing);
        assert_eq!(with("readOnlyHint", true).len(), 11);
        assert_eq!(
            with("destructiveHint", true),
            ["delete_inr", "remove_inr_entry"]
        );
    }
    assert_eq!(old[2]["result"]["structuredContent"]["total"], "1250.11");
}

#[test]
fn an_old_export_does_not_make_old_spending_look_complete() {
    let data = seed("export", true);
    let balance = Balance {
        cents: 100,
        kind: "Calculated".into(),
    };
    Store::open(&data.0)
        .unwrap()
        .import(
            "trade-republic",
            "Cash",
            &[row("1", 400, "Ana", 100)],
            &[],
            &balance,
        )
        .unwrap();
    let calls = [("transactions", json!({})), ("spending", json!({}))];
    let replies = ask(&data, &calls);
    let from = |i: usize| &replies[i]["structuredContent"]["data_from"];
    assert_eq!(from(0), &json!(day(400)));
    assert_eq!(from(1), &json!(day(50)));
}

#[test]
fn reports_what_the_app_shows_and_keeps_the_rest_private() {
    let data = seed("answers", true);
    let file = data.0.join("balances.sqlite3");
    let before = std::fs::read(&file).unwrap();
    let month = json!({"from": day(35), "to": day(0)});
    let replies = ask(
        &data,
        &[
            ("accounts", json!({})),
            ("transactions", json!({"search": "lidl"})),
            ("transactions", json!({"category": "transfer"})),
            (
                "transactions",
                json!({"search": "KAVARNA", "bank": "revolut"}),
            ),
            ("transactions", json!({"search": "kavarna", "offset": 50})),
            ("transactions", json!({"direction": "in", "bank": "otp"})),
            ("spending", month),
            ("subscriptions", json!({})),
            ("cash_history", json!({"days": 4})),
            ("transactions", json!({"limit": 200})),
            ("inr", json!({})),
            ("net_worth", json!({})),
            ("shares", json!({})),
            ("share_trades", json!({})),
            ("crypto", json!({})),
            ("crypto_history", json!({})),
        ],
    );
    assert_eq!(std::fs::read(&file).unwrap(), before, "nothing was written");
    let text = Value::from(replies.clone()).to_string();
    for private in ["secret-", "Secret savings", "Hidden shop", "7777"] {
        assert!(!text.contains(private), "{private}");
    }
    let r: Vec<_> = replies.iter().map(|r| &r["structuredContent"]).collect();

    assert_eq!(r[0]["total"], "1250.11");
    assert_eq!(r[0]["accounts"].as_array().unwrap().len(), 2);
    assert_eq!(r[0]["accounts"][1]["bank"], "OTP banka");
    assert!(r[0]["accounts"][1]["updated_at"].is_string());

    assert_eq!(r[1]["transactions"][0]["name"], "Lidl");
    assert_eq!(r[1]["transactions"][0]["amount"], "-12.34");
    assert_eq!(r[1]["transactions"][0]["category"], "Groceries");
    assert_eq!(r[1]["data_from"], day(50).to_string());
    assert_eq!(r[2]["transactions"][0]["transfer"], "OTP banka → Revolut");

    assert_eq!(
        (&r[3]["matches"], &r[3]["net"]),
        (&json!(60), &json!("-60.00"))
    );
    assert_eq!(r[3]["transactions"].as_array().unwrap().len(), 50);
    assert_eq!(r[3]["next_offset"], 50);
    assert_eq!(r[4]["transactions"].as_array().unwrap().len(), 10);
    assert!(r[4]["next_offset"].is_null());
    assert_eq!(r[5]["matches"], 1);

    // The pending payment is spending already, the transfer never is.
    assert_eq!(r[6]["spent"], "44.31");
    assert_eq!(
        r[6]["categories"][0],
        json!({"name": "Groceries", "spent": "22.33"})
    );
    assert_eq!(r[7]["subscriptions"][0]["name"], "Spotify");
    assert_eq!(r[7]["subscriptions"][0]["price"], "10.99");
    assert_eq!(r[7]["subscriptions"][0]["per_year"], "131.88");

    let days = r[8]["days"].as_array().unwrap();
    assert_eq!(days.len(), 4);
    assert_eq!(days[3], json!({"date": day(0), "total": "1250.11"}));
    assert_eq!(days[0], json!({"date": day(3), "total": "1273.44"}));
}

#[test]
fn shows_every_investment() {
    let data = seed("investments", true);
    let trade = |n: i64, ago, units, price, unclear| ShareTrade {
        id: format!("secret-trade-{n}"),
        name: "World".into(),
        trade: Trade {
            id: 0,
            isin: "IE00B4L5Y983".into(),
            date: day(ago),
            units,
            price,
            fee: 100,
        },
        unclear,
    };
    let trades = [
        trade(1, 20, 10_000_000, 80_000_000, false),
        trade(2, 10, -4_500_000, 90_000_000, false),
        trade(3, 8, 0, 0, true),
    ];
    let balance = Balance {
        cents: 100,
        kind: "Calculated".into(),
    };
    let paid = [row("1", 30, "Ana", 100)];
    Store::open(&data.0)
        .unwrap()
        .import("trade-republic", "Cash", &paid, &trades, &balance)
        .unwrap();
    let replies = ask(
        &data,
        &[
            ("net_worth", json!({})),
            ("shares", json!({})),
            ("share_trades", json!({"search": "world", "limit": 2})),
            ("share_trades", json!({"offset": 2})),
            ("share_trades", json!({"from": day(15), "to": day(9)})),
            ("crypto", json!({})),
            ("crypto_history", json!({})),
            ("crypto_history", json!({"asset": "bnb"})),
            ("crypto_history", json!({"from": day(5), "limit": 1})),
            ("crypto_history", json!({"from": "soon"})),
            ("transactions", json!({"search": "ana", "bank": "trade"})),
        ],
    );
    assert!(!Value::from(replies.clone()).to_string().contains("secret-"));
    let r: Vec<_> = replies.iter().map(|r| &r["structuredContent"]).collect();

    // 1250.11 + 1.00 in cash, 5.5 × 90 in shares and half a bitcoin.
    assert_eq!(r[0]["total"], "41746.17");
    assert_eq!(
        r[0]["parts"],
        json!([
            {"name": "Total cash", "value": "1251.11"},
            {"name": "Trade Republic shares", "value": "495.00"},
            {"name": "Binance", "value": "40000.06"},
        ])
    );
    assert_eq!(r[0]["binance_left_out"], "Locked Earn");

    let held = &r[1]["holdings"][0];
    assert_eq!(
        (&held["units"], &held["name"]),
        (&json!("5.5"), &json!("World"))
    );
    assert_eq!(
        (&held["cost"], &held["gain"]),
        (&json!("440.55"), &json!("54.45"))
    );
    assert_eq!(held["price_from_trade"], true);
    assert_eq!(r[1]["unclear"], json!(["World"]));

    assert_eq!(
        (&r[2]["matches"], &r[2]["next_offset"]),
        (&json!(3), &json!(2))
    );
    let unknown = &r[2]["trades"][0];
    assert_eq!(unknown["direction"], "unknown");
    assert!(unknown["units"].is_null() && unknown["value"].is_null());
    let sold = &r[2]["trades"][1];
    assert_eq!(
        (&sold["direction"], &sold["units"]),
        (&json!("out"), &json!("4.5"))
    );
    assert_eq!(sold["value"], "405.00");
    assert_eq!(r[3]["trades"][0]["direction"], "in");
    assert!(r[3]["next_offset"].is_null());
    assert_eq!(r[4]["matches"], 1);

    assert_eq!(
        (&r[5]["connected"], &r[5]["value"]),
        (&json!(true), &json!("40000.06"))
    );
    assert_eq!(
        r[5]["coins"][0],
        json!({"asset": "BTC", "amount": "0.5", "price": "80000.123456789",
            "value": "40000.06", "cost": "30000.00", "gain": "10000.06"})
    );
    assert_eq!(
        r[5]["coins"][1],
        json!({"asset": "ODD", "amount": "0.000000000000000001", "price": null,
            "value": null, "cost": null, "gain": null})
    );
    assert_eq!(r[5]["known_gain"], "10000.06");

    assert_eq!(r[6]["matches"], 2);
    assert_eq!(r[6]["entries"][0]["kind"], "deposit");
    assert!(r[6]["entries"][0]["cost_eur"].is_null());
    assert_eq!(r[7]["matches"], 1);
    let trade = &r[7]["entries"][0];
    assert_eq!(
        (&trade["kind"], &trade["cost_eur"]),
        (&json!("trade"), &json!("30000"))
    );
    assert_eq!(trade["given"], json!({"asset": "EUR", "amount": "30000"}));
    assert_eq!(r[8]["matches"], 1);
    assert_eq!(replies[9]["isError"], true);
    assert_eq!(r[10]["transactions"][0]["kind"], "Debit");
}

#[test]
fn explains_mistakes_and_missing_access() {
    let data = seed("mistakes", true);
    let replies = ask(
        &data,
        &[
            ("transactions", json!({"category": "Food"})),
            ("transactions", json!({"from": "last week"})),
            ("transactions", json!({"bank": "N26"})),
            (
                "spending",
                json!({"from": "2026-12-05", "to": "2026-12-01"}),
            ),
        ],
    );
    for (reply, part) in replies.iter().zip([
        "Groceries, Dining",
        "YYYY-MM-DD",
        "Revolut, OTP banka",
        "after",
    ]) {
        assert_eq!(reply["isError"], true);
        let text = reply["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(part), "{text}");
    }

    let off = seed("off", false);
    let empty = Data(std::env::temp_dir().join(format!("momoni-mcp-none-{}", std::process::id())));
    for (data, part) in [(&off, "Turn it on in Momoni"), (&empty, "no saved data")] {
        for (tool, arguments) in [
            ("accounts", json!({})),
            ("transactions", json!({})),
            ("spending", json!({})),
            ("subscriptions", json!({})),
            ("cash_history", json!({})),
            ("inr", json!({})),
            ("net_worth", json!({})),
            ("shares", json!({})),
            ("share_trades", json!({})),
            ("crypto", json!({})),
            ("crypto_history", json!({})),
            ("update_inr", json!({"cash": "1"})),
            ("remove_inr_entry", json!({"id": "cash-1"})),
            ("delete_inr", json!({})),
            ("import_trade_republic", json!({"path": "/none.csv"})),
        ] {
            let reply = ask(data, &[(tool, arguments)]).remove(0);
            assert_eq!(reply["isError"], true, "{tool}");
            assert!(reply["content"][0]["text"].as_str().unwrap().contains(part));
            assert!(reply.get("structuredContent").is_none());
        }
    }
    assert!(!empty.0.exists());
}

#[test]
fn updates_the_inr_from_what_otp_shows() {
    let data = seed("inr", true);
    // One call at a time, as a conversation goes.
    let call = |tool: &str, arguments: Value| ask(&data, &[(tool, arguments)]).remove(0);
    let good = |tool: &str, arguments: Value| {
        let reply = call(tool, arguments);
        assert_ne!(reply["isError"], true, "{reply}");
        reply["structuredContent"].clone()
    };
    assert_eq!(good("inr", json!({}))["tracking"], false);
    let screenshot = json!({"cash": "50,00", "holdings": [{
        "isin": "IE00B4L5Y983", "name": "World", "units": "10",
        "average_price": "80", "price": "90.5"}]});
    let first = good("update_inr", screenshot.clone());
    assert_eq!(good("update_inr", screenshot), first, "nothing new");
    assert_eq!(first["value"], "955.00");
    assert_eq!(
        (&first["paid_in"], &first["gain"]),
        (&json!("850.00"), &json!("105.00"))
    );
    assert_eq!(first["holdings"][0]["cost"], "800.00");
    assert_eq!(first["entries"].as_array().unwrap().len(), 2);

    let accounts = good("accounts", json!({}));
    assert_eq!(accounts["total"], "1250.11", "it is not cash in a bank");

    for (arguments, part) in [
        (json!({}), "holdings"),
        (
            json!({"holdings": [{"isin": "IE00B4L5Y984", "units": "1"}]}),
            "ISIN",
        ),
        (
            json!({"holdings": [{"isin": "IE00B4L5Y983", "units": "11"}]}),
            "average",
        ),
        (
            json!({"cash": "1", "date": day(0) + Days::new(2)}),
            "up to today",
        ),
    ] {
        let reply = call("update_inr", arguments);
        assert_eq!(reply["isError"], true);
        let text = reply["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(part), "{text}");
    }
    assert_eq!(good("inr", json!({})), first, "mistakes change nothing");

    let trade = first["entries"].as_array().unwrap().iter();
    let trade = trade.clone().find(|e| e["kind"] == "Buy").unwrap();
    let id = json!({"id": trade["id"]});
    let removed = good("remove_inr_entry", id.clone());
    assert_eq!(&removed["removed"], trade);
    assert_eq!(removed["inr"]["holdings"], json!([]));
    assert_eq!(call("remove_inr_entry", id)["isError"], true);

    assert_eq!(good("delete_inr", json!({}))["deleted"], removed["inr"]);
    let left = good("inr", json!({}));
    assert_eq!(
        (&left["tracking"], &left["entries"]),
        (&json!(false), &json!([]))
    );
    assert_eq!(good("accounts", json!({})), accounts);
}

#[test]
fn imports_an_export_without_showing_what_is_in_it() {
    let data = seed("handed", true);
    let call = |tool: &str, arguments: Value| ask(&data, &[(tool, arguments)]).remove(0);
    let file = data.0.join("export.csv");
    let path = json!({"path": file});
    let import = || call("import_trade_republic", path.clone());
    let head = "datetime,date,account_type,category,type,asset_class,name,symbol,shares,price,\
        amount,fee,tax,currency,original_amount,original_currency,fx_rate,description,\
        transaction_id,counterparty_name,counterparty_iban,payment_reference,mcc_code";
    let paid_in = "2026-12-01T10:00:00Z,2026-12-01,DEFAULT,CASH,CUSTOMER_INBOUND,,,,,,500.00,,,\
        EUR,,,,,id-1,Secret Name,,,";
    let bought = "2026-12-02T10:00:00Z,2026-12-02,DEFAULT,TRADING,BUY,FUND,Secret Fund,\
        IE00B4L5Y983,2,50,-100.00,-1.00,,EUR,,,,,id-2,,,,";
    std::fs::write(&file, format!("{head}\n{paid_in}\n{bought}\n")).unwrap();
    let reply = import();
    assert_eq!(
        reply["structuredContent"],
        json!({"new_payments": 2, "new_trades": true, "first_import": true}),
        "{reply}"
    );
    assert!(!reply.to_string().contains("Secret"));
    let accounts = || call("accounts", json!({}))["structuredContent"].clone();
    let after = accounts();
    assert_eq!(after["total"], "1649.11", "399 more");
    assert_eq!(
        import()["structuredContent"],
        json!({"new_payments": 0, "new_trades": false, "first_import": false})
    );
    let shares = call("shares", json!({}))["structuredContent"].clone();
    assert_eq!(shares["holdings"][0]["symbol"], "IE00B4L5Y983");
    assert_eq!(shares["cost"], "101.00");

    std::fs::write(&file, "secret,words\n1,2\n").unwrap();
    for (reply, part) in [
        (import(), "not a Trade Republic"),
        (
            call("import_trade_republic", json!({"path": "export.csv"})),
            "full path",
        ),
        (
            call("import_trade_republic", json!({"path": "/no/such.csv"})),
            "Could not read",
        ),
    ] {
        assert_eq!(reply["isError"], true);
        let text = reply["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(part) && !text.contains("secret"), "{text}");
    }
    assert_eq!(
        accounts()["total"],
        after["total"],
        "mistakes change nothing"
    );
}
