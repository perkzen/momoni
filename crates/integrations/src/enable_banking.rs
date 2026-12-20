use crate::{Authorization, CashAccount, Choice, Result};
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use momoni_core::Balance;
use reqwest::{Url, blocking::Client};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use uuid::Uuid;

const CALLBACK: &str = "https://127.0.0.1:28787/otp";

struct Api {
    client: Client,
    kid: String,
    key: EncodingKey,
}
struct Pending {
    api: Api,
    state: String,
}
struct Account {
    api: std::sync::Arc<Api>,
    uid: Uuid,
}
impl Api {
    fn request(&self, path: &str, body: Option<Value>) -> Result<Value> {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.kid.clone());
        let now = Utc::now().timestamp();
        let claims = json!({
            "iss": "enablebanking.com",
            "aud": "api.enablebanking.com",
            "iat": now,
            "exp": now + 300
        });
        let token = encode(&header, &claims, &self.key)
            .map_err(|_| "Could not sign request. Check the key.")?;
        let url = format!("https://api.enablebanking.com/{path}");
        let req = match body {
            Some(payload) => self.client.post(url).json(&payload),
            None => self.client.get(url),
        };
        let res = req
            .bearer_auth(token)
            .send()
            .map_err(|_| "Enable Banking could not be reached.")?;
        match res.status().as_u16() {
            200..=299 => res.json().map_err(|_| "Invalid provider response."),
            401 => Err("Check your app key and system time."),
            403 => Err("Access denied. Check activation and consent."),
            429 => Err("Request limit reached. Try later."),
            _ => Err("Request failed. Check your application settings."),
        }
    }
}

pub fn start(
    path: &Path,
    provider: &crate::Integration,
) -> Result<(Box<dyn Authorization>, String)> {
    let kid = path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or("Select the original UUID-named PEM file.")?;
    let pem = std::fs::read(path).map_err(|_| "Cannot read the selected key.")?;
    let api = Api {
        kid: kid.to_string(),
        key: EncodingKey::from_rsa_pem(&pem)
            .map_err(|_| "Select the Enable Banking RSA private key.")?,
        client: Client::builder()
            .timeout(Duration::from_secs(25))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Could not start HTTPS client.")?,
    };
    let app = api.request("application", None)?;
    if app["environment"] != "PRODUCTION" || app["active"] != true {
        return Err("Link your account in Enable Banking, then connect again.");
    }
    if !app["redirect_urls"]
        .as_array()
        .is_some_and(|urls| urls.iter().any(|url| url == CALLBACK))
    {
        return Err("Register the Momoni redirect URL first.");
    }
    let banks = api.request(&format!("aspsps?country={}", provider.country), None)?;
    let bank = banks["aspsps"]
        .as_array()
        .and_then(|list| {
            list.iter().find(|b| {
                b["country"] == provider.country
                    && b["name"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(provider.name))
            })
        })
        .ok_or("Personal banking unavailable for this provider in Slovenia.")?;
    let state = Uuid::new_v4().to_string();
    let auth = api.request(
        "auth",
        Some(consent(&state, provider.country, &bank["name"])),
    )?;
    let url = Url::parse(auth["url"].as_str().unwrap_or_default())
        .map_err(|_| "Missing bank redirect.")?;
    if url.scheme() != "https" {
        return Err("Unsecured bank redirect rejected.");
    }
    Ok((Box::new(Pending { api, state }), url.to_string()))
}

fn consent(state: &str, country: &str, name: &Value) -> Value {
    let until = Utc::now() + chrono::Duration::hours(1);
    json!({
        "access": {
            "balances": true,
            "transactions": false,
            "valid_until": until.to_rfc3339_opts(chrono::SecondsFormat::Secs,true)
        },
        "aspsp": {"country": country, "name": name},
        "psu_type": "personal",
        "state": state,
        "redirect_url": CALLBACK
    })
}

pub fn callback(raw: &str, state: &str) -> Result<String> {
    let bad = "This return link does not match the current request.";
    let mut url = Url::parse(raw.trim()).map_err(|_| bad)?;
    let query = url.query().ok_or(bad)?.to_owned();
    url.set_query(None);
    if url.as_str() != CALLBACK {
        return Err(bad);
    }
    let mut code = None;
    let mut matched = false;
    let mut denied = false;
    for (key, value) in reqwest::Url::parse(&format!("{CALLBACK}?{query}"))
        .map_err(|_| bad)?
        .query_pairs()
    {
        match key.as_ref() {
            "state" if !matched && value == state => matched = true,
            "code" if code.is_none() && !value.is_empty() => code = Some(value.into_owned()),
            "error" if !denied => denied = true,
            "error" | "code" | "state" => return Err(bad),
            _ => (),
        }
    }
    if !matched {
        return Err(bad);
    }
    if denied {
        return Err("Authorization was not completed. Cancel and try again.");
    }
    code.ok_or(bad)
}
impl Authorization for Pending {
    fn code(&self, raw: &str) -> Result<String> {
        callback(raw, &self.state)
    }
    fn exchange(self: Box<Self>, code: String) -> Result<Vec<Choice>> {
        let session = self.api.request("sessions", Some(json!({"code":code})))?;
        let api = std::sync::Arc::new(self.api);
        Ok(eur_accounts(&session)?
            .into_iter()
            .map(|(uid, label)| Choice {
                label,
                account: Box::new(Account {
                    api: api.clone(),
                    uid,
                }),
            })
            .collect())
    }
}

fn eur_accounts(session: &Value) -> Result<Vec<(Uuid, String)>> {
    let rows = session["accounts"]
        .as_array()
        .ok_or("Missing account list.")?;
    let mut accounts = Vec::new();
    for row in rows {
        if row["currency"] != "EUR" {
            continue;
        }
        let Ok(uid) = Uuid::parse_str(row["uid"].as_str().unwrap_or_default()) else {
            continue;
        };
        if accounts.iter().any(|(id, _)| *id == uid) {
            continue;
        }
        let kind = match row["cash_account_type"].as_str() {
            Some("CACC") => "Current",
            Some("SVGS") => "Savings",
            _ => "Account",
        };
        let suffix = row["account_id"]["iban"]
            .as_str()
            .filter(|s| s.len() > 4 && s.is_ascii())
            .map(|s| format!("•••• {}", &s[s.len() - 4..]))
            .unwrap_or_else(|| format!("#{}", accounts.len() + 1));
        accounts.push((uid, format!("{kind} · EUR · {suffix}")));
    }
    if accounts.is_empty() {
        return Err("No accessible EUR account was shared. Check your bank permissions.");
    }
    // Masked IBAN suffixes can collide. Keep the labels distinct in the picker and overview.
    let mut labels = std::collections::HashMap::new();
    for (_, label) in &mut accounts {
        let count = labels.entry(label.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            label.push_str(&format!(" (#{count})"));
        }
    }
    Ok(accounts)
}
impl CashAccount for Account {
    fn read(&self) -> Result<Balance> {
        balance(
            &self
                .api
                .request(&format!("accounts/{}/balances", self.uid), None)?,
        )
    }
}
fn balance(response: &Value) -> Result<Balance> {
    let rows = response["balances"].as_array().ok_or("Missing balances.")?;
    for (code, kind) in [
        ("ITBD", "Booked"),
        ("CLBD", "Closing booked"),
        ("ITAV", "Available"),
        ("CLAV", "Closing available"),
    ] {
        let mut matches = rows
            .iter()
            .filter(|r| r["balance_type"] == code && r["balance_amount"]["currency"] == "EUR");
        if let Some(row) = matches.next() {
            if matches.next().is_some() {
                return Err("Multiple matching balances.");
            }
            let cents = row["balance_amount"]["amount"]
                .as_str()
                .and_then(momoni_core::parse_eur)
                .ok_or("Invalid EUR amount.")?;
            return Ok(Balance {
                cents,
                kind: kind.into(),
            });
        }
    }
    Err("No supported EUR balance returned.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_only() {
        for bank in crate::BANKS {
            let body = consent("test", bank.country, &json!(bank.name));
            assert_eq!(body["aspsp"]["name"], bank.name);
            assert_eq!(body["psu_type"], "personal");
            assert_eq!(body["redirect_url"], CALLBACK);
            assert_eq!(body["access"]["transactions"], false);
            assert_eq!(body["access"]["balances"], true);
            assert_eq!(body["aspsp"]["country"], "SI");
        }
    }
    #[test]
    fn validate_return() {
        let good = format!("{CALLBACK}?state=test&code=ok");
        assert_eq!(callback(&good, "test").unwrap(), "ok");
        for bad in [
            good.replace("test", "other"),
            good.replace("127.0.0.1", "example.org"),
            format!("{good}&code=x"),
            format!("{good}&error=denied"),
        ] {
            assert!(callback(&bad, "test").is_err());
        }
    }
    #[test]
    fn only_accessible_eur_accounts_are_offered() {
        let uid = Uuid::new_v4().to_string();
        let other = Uuid::new_v4().to_string();
        let mut data = json!({"accounts":[{"uid":other,"currency":"USD"},{"currency":"EUR"},{"uid":uid,"currency":"EUR","account_id":{"iban":"TEST98765432"}},{"uid":uid,"currency":"EUR"}]});
        assert_eq!(
            eur_accounts(&data).unwrap(),
            vec![(
                Uuid::parse_str(&uid).unwrap(),
                "Account · EUR · •••• 5432".into()
            )]
        );
        data["accounts"][0]["currency"] = json!("EUR");
        assert_eq!(eur_accounts(&data).unwrap().len(), 2);
        assert!(eur_accounts(&json!({"accounts":[]})).is_err());
    }
    #[test]
    fn prefer_booked() {
        let row = |kind: &str, currency: &str, amount: &str| json!({"balance_type":kind,"balance_amount":{"amount":amount,"currency":currency}});
        let data = json!({"balances":[row("ITBD","USD","90"),row("ITAV","EUR","11"),row("ITBD","EUR","-12.31")]});
        assert_eq!(balance(&data).unwrap().cents, -1231);
        assert!(balance(&json!({"balances":[row("ITBD","USD","90")]})).is_err());
    }
}
