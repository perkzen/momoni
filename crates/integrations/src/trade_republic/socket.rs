//! The cash balance, which only the web app's live connection has.
use super::{BLOCKED, INVALID, OFFLINE, Result};
use momoni_core::{Balance, parse_eur};
use serde_json::{Value, json};
use std::{
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};
use tungstenite::{
    HandshakeError, Message, WebSocket, client::IntoClientRequest, client_tls,
    stream::MaybeTlsStream,
};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;
const CASH: &str = "Trade Republic did not share the balance. Try again later.";
const TIMEOUT: Duration = Duration::from_secs(12);

fn send(ws: &mut Socket, text: String) -> Result<()> {
    ws.send(Message::Text(text.into())).map_err(|_| OFFLINE)
}

fn receive(ws: &mut Socket) -> Result<String> {
    for _ in 0..8 {
        match ws.read().map_err(|_| OFFLINE)? {
            Message::Text(text) => return Ok(text.to_string()),
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => return Err(INVALID),
        }
    }
    Err(OFFLINE)
}

/// The first full answer to one question. Others can arrive in between.
fn ask(ws: &mut Socket, question: Value) -> Result<Value> {
    send(ws, format!("sub 1 {question}"))?;
    for _ in 0..16 {
        let text = receive(ws)?;
        let Some(answer) = text.strip_prefix("1 ") else {
            continue;
        };
        let data = answer.strip_prefix('A').ok_or(CASH)?;
        send(ws, "unsub 1".into())?;
        return serde_json::from_str(data).map_err(|_| INVALID);
    }
    Err(OFFLINE)
}

pub(super) fn cash(root: &str, cookie: &str) -> Result<Balance> {
    let mut request = root
        .replacen("http", "ws", 1)
        .into_client_request()
        .map_err(|_| INVALID)?;
    let secure = request.uri().scheme_str() == Some("wss");
    let host = request.uri().host().ok_or(INVALID)?.to_owned();
    let port = request.uri().port_u16();
    let port = port.unwrap_or(if secure { 443 } else { 80 });
    request
        .headers_mut()
        .insert("Cookie", cookie.parse().map_err(|_| INVALID)?);
    let stream = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| OFFLINE)?
        .take(4)
        .find_map(|address| TcpStream::connect_timeout(&address, TIMEOUT).ok())
        .ok_or(OFFLINE)?;
    stream
        .set_read_timeout(Some(TIMEOUT))
        .map_err(|_| OFFLINE)?;
    stream
        .set_write_timeout(Some(TIMEOUT))
        .map_err(|_| OFFLINE)?;
    let (mut ws, _) = client_tls(request, stream).map_err(|e| match e {
        HandshakeError::Failure(tungstenite::Error::Http(_)) => BLOCKED,
        _ => OFFLINE,
    })?;
    let hello = json!({
        "locale": "en",
        "platformId": "webtrading",
        "platformVersion": concat!("Momoni ", env!("CARGO_PKG_VERSION")),
        "clientId": "app.traderepublic.com",
        "clientVersion": "5582",
    });
    send(&mut ws, format!("connect 31 {hello}"))?;
    if receive(&mut ws)? != "connected" {
        return Err(CASH);
    }
    let answer = ask(&mut ws, json!({"type": "cash"}))?;
    let _ = ws.close(None);
    balance(&answer)
}

fn balance(answer: &Value) -> Result<Balance> {
    let mut euros = answer
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .filter(|v| v["currencyId"] == "EUR");
    let (Some(row), None) = (euros.next(), euros.next()) else {
        return Err("Momoni needs exactly one EUR cash account.");
    };
    let amount = &row["amount"];
    let text = amount
        .as_str()
        .map_or_else(|| amount.to_string(), str::to_owned);
    let text = match text.split_once('.') {
        Some((_, part)) if !part.is_empty() => text.trim_end_matches('0').trim_end_matches('.'),
        _ => &text,
    };
    Ok(Balance {
        cents: parse_eur(text).ok_or(INVALID)?,
        kind: "Cash".into(),
    })
}

#[test]
fn exact_euro_cash() {
    let read = |amount: Value| balance(&json!([{"amount": amount, "currencyId": "EUR"}]));
    assert_eq!(read(json!("5.1200")).unwrap().cents, 512);
    assert_eq!(read(json!(1200.5)).unwrap().cents, 120_050);
    assert_eq!(read(json!(100)).unwrap().cents, 10_000);
    assert!(read(json!("5.123")).is_err());
    assert!(read(Value::Null).is_err());
    assert!(balance(&json!([])).is_err());
}
