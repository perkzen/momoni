use super::{INVALID, NETWORK, REFUSED, Result, activity};
use momoni_core::{Activity, Balance};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};
use tungstenite::{
    Message, WebSocket, client::IntoClientRequest, client_tls, stream::MaybeTlsStream,
};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;
fn send(ws: &mut Socket, s: String) -> Result<()> {
    ws.send(Message::Text(s.into())).map_err(|_| NETWORK)
}
fn receive(ws: &mut Socket) -> Result<String> {
    for _ in 0..8 {
        match ws.read().map_err(|_| NETWORK)? {
            Message::Text(t) => return Ok(t.to_string()),
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => return Err(INVALID),
        }
    }
    Err(NETWORK)
}

fn first(ws: &mut Socket, id: u32, payload: Value) -> Result<Value> {
    send(ws, format!("sub {id} {payload}"))?;
    for _ in 0..16 {
        let text = receive(ws)?;
        let Some((number, msg)) = text.split_once(' ') else {
            return Err(INVALID);
        };
        if number != id.to_string() {
            continue;
        }
        let data = msg.strip_prefix('A').ok_or(REFUSED)?;
        send(ws, format!("unsub {id}"))?;
        return serde_json::from_str(data).map_err(|_| INVALID);
    }
    Err(NETWORK)
}

pub(super) fn snapshot(cookie: &str) -> Result<(Balance, Vec<Activity>)> {
    let mut request = "wss://api.traderepublic.com/"
        .into_client_request()
        .map_err(|_| INVALID)?;
    request
        .headers_mut()
        .insert("Cookie", cookie.parse().map_err(|_| INVALID)?);
    let timeout = Duration::from_secs(12);
    let stream = ("api.traderepublic.com", 443)
        .to_socket_addrs()
        .map_err(|_| NETWORK)?
        .take(4)
        .find_map(|addr| TcpStream::connect_timeout(&addr, timeout).ok())
        .ok_or(NETWORK)?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|_| NETWORK)?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|_| NETWORK)?;
    let (mut ws, _) = client_tls(request, stream).map_err(|_| NETWORK)?;
    let info = json!({"locale":"en","platformId":"webtrading","platformVersion":"Momoni 0.1","clientId":"app.traderepublic.com","clientVersion":"5582"});
    send(&mut ws, format!("connect 31 {info}"))?;
    if receive(&mut ws)? != "connected" {
        return Err(REFUSED);
    }
    let balance = activity::cash(&first(&mut ws, 1, json!({"type":"cash"}))?)?;
    let rows = recent(|id, after| {
        first(
            &mut ws,
            id,
            json!({"type":"timelineTransactions","after":after}),
        )
    })?;
    let _ = ws.close(None);
    Ok((balance, rows))
}

fn recent(mut fetch: impl FnMut(u32, Option<&str>) -> Result<Value>) -> Result<Vec<Activity>> {
    let mut seen = HashSet::new();
    let mut rows = vec![];
    let mut cursor = None::<String>;
    // Bound network work per refresh. The UI explicitly labels this a recent snapshot.
    for id in 2..=6 {
        let page = fetch(id, cursor.as_deref())?;
        for event in page["items"].as_array().ok_or(INVALID)? {
            if let Some(row) = activity::parse(event)?
                && seen.insert(row.id.clone())
            {
                rows.push(row)
            }
        }
        let Some(next) = page["cursors"]["after"].as_str().filter(|v| !v.is_empty()) else {
            break;
        };
        if Some(next) == cursor.as_deref() {
            return Err(INVALID);
        }
        cursor = Some(next.into());
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.timestamp));
    Ok(rows)
}

#[test]
fn pagination_deduplicates() {
    let item = json!({"eventType":"CARD_SUCCESSFUL_TRANSACTION","id":"a","timestamp":"2026-07-01T00:00:00Z","amount":{"value":-1.20,"currencyId":"EUR"}});
    let rows = recent(|id, cursor| {
        assert_eq!(cursor, (id == 3).then_some("next"));
        Ok(json!({"items":[item],"cursors":{"after":(id==2).then_some("next")}}))
    })
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].spending(), 120);
    assert!(recent(|_, _| Ok(json!({"error":"bad"}))).is_err());
}
