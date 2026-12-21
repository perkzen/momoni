use super::{INVALID, Result};
use chrono::DateTime;
use momoni_core::{Activity, Balance, parse_eur};
use serde_json::Value;

fn cents(value: &Value) -> Result<i64> {
    let s = value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string());
    if s.ends_with('.') || s.matches('.').count() > 1 {
        return Err(INVALID);
    }
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    parse_eur(s).ok_or(INVALID)
}

pub(super) fn cash(data: &Value) -> Result<Balance> {
    let mut euros = data
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .filter(|v| v["currencyId"] == "EUR");
    let row = euros.next().ok_or("Trade Republic returned no EUR cash.")?;
    if euros.next().is_some() {
        return Err("Multiple EUR cash balances returned.");
    }
    Ok(Balance {
        cents: cents(&row["amount"])?,
        kind: "Cash".into(),
    })
}

pub(super) fn parse(event: &Value) -> Result<Option<Activity>> {
    let ty = event["eventType"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let kind = match ty.as_str() {
        "CARD_SUCCESSFUL_TRANSACTION" | "CARD_TRANSACTION" => "Purchase",
        "CARD_REFUND" | "CARD_TR_REFUND" => "Refund",
        "BENEFITS_SAVEBACK_EXECUTION" | "SAVEBACK_AGGREGATE" => "Saveback",
        "INTEREST_PAYOUT" | "INTEREST_PAYOUT_CREATED" => "Interest",
        _ => return Ok(None),
    };
    let status = event["status"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(
        status.as_str(),
        "CANCELED" | "CANCELLED" | "FAILED" | "REJECTED" | "REVERSED"
    ) {
        return Ok(None);
    }
    let amount = &event["amount"];
    if amount["value"].is_null() {
        return Ok(None);
    }
    let currency = amount["currencyId"]
        .as_str()
        .or_else(|| amount["currency"].as_str())
        .ok_or(INVALID)?;
    if currency != "EUR" {
        return Ok(None);
    }
    let settled = matches!(
        status.as_str(),
        "EXECUTED" | "COMPLETED" | "SETTLED" | "BOOKED" | "SUCCESSFUL"
    ) || (status.is_empty() && ty == "CARD_SUCCESSFUL_TRANSACTION");
    let timestamp = DateTime::parse_from_rfc3339(event["timestamp"].as_str().ok_or(INVALID)?)
        .or_else(|_| {
            DateTime::parse_from_str(
                event["timestamp"].as_str().unwrap_or_default(),
                "%Y-%m-%dT%H:%M:%S%.f%z",
            )
        })
        .map_err(|_| INVALID)?
        .timestamp();
    let title = event["title"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(kind);
    let cents = cents(&amount["value"])?;
    if (kind == "Purchase" && cents > 0) || (kind == "Refund" && cents < 0) {
        return Err(INVALID);
    }
    Ok(Some(Activity {
        id: event["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(INVALID)?
            .into(),
        timestamp,
        title: title
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect(),
        kind: kind.into(),
        cents,
        settled,
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_settled_card_spend() {
        let mut row = json!({"id":"1","timestamp":"2026-01-02T00:00:00.001+0100","eventType":"CARD_TRANSACTION","amount":{"value":-4.01,"currencyId":"EUR"},"title":"Cafe","status":"PENDING"});
        assert_eq!(parse(&row).unwrap().unwrap().spending(), 0);
        row["status"] = json!("EXECUTED");
        assert_eq!(parse(&row).unwrap().unwrap().spending(), 401);
        row["eventType"] = json!("CARD_REFUND");
        row["amount"]["value"] = json!("4.0100");
        assert_eq!(parse(&row).unwrap().unwrap().spending(), -401);
        for ty in ["INTEREST_PAYOUT", "BENEFITS_SAVEBACK_EXECUTION"] {
            row["eventType"] = json!(ty);
            assert_eq!(parse(&row).unwrap().unwrap().spending(), 0);
        }
        for ty in [
            "CARD_FAILED_TRANSACTION",
            "OUTGOING_TRANSFER",
            "TRADE_INVOICE",
        ] {
            row["eventType"] = json!(ty);
            assert!(parse(&row).unwrap().is_none());
        }
    }
    #[test]
    fn exact_euro_cash() {
        assert_eq!(
            cash(&json!([{"amount":"5.1200","currencyId":"EUR"}]))
                .unwrap()
                .cents,
            512
        );
        assert!(cash(&json!([{"amount":"5.123","currencyId":"EUR"}])).is_err());
    }
}
