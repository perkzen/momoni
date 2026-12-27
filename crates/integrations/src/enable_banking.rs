mod transactions;
use crate::{Authorization, CashAccount, Choice, Result};
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use momoni_core::Balance;
use reqwest::{Url, blocking::Client};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub(crate) use transactions::{iban_bank, iban_hash};
use uuid::Uuid;

const CALLBACK: &str = "https://127.0.0.1:28787/otp";
#[cfg(not(target_os = "ios"))]
const AGENT: &str = concat!("Momoni/", env!("CARGO_PKG_VERSION"), " (Macintosh)");
#[cfg(target_os = "ios")]
const AGENT: &str = concat!("Momoni/", env!("CARGO_PKG_VERSION"), " (iPhone)");

struct Api {
    client: Client,
    kid: String,
    key: EncodingKey,
}
struct Pending {
    api: Api,
    state: String,
    path: PathBuf,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Waiting {
    path: PathBuf,
    state: String,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Account {
    path: PathBuf,
    session_id: Uuid,
    valid_until: i64,
    uid: Uuid,
    #[serde(default)]
    identity: Option<String>,
    #[serde(default)]
    transactions: bool,
    #[serde(skip)]
    history: Option<Result<Vec<momoni_core::Activity>>>,
    /// When the owner approved the access, until the full history is read.
    #[serde(skip)]
    approved: Option<Instant>,
}

/// Banks share the full history only for a while after an approval, some for
/// five minutes and most for about an hour.
const FULL: Duration = Duration::from_secs(3600);
impl Api {
    fn request(&self, path: &str, body: Option<Value>) -> Result<Value> {
        self.send(path, body).map_err(Failure::message)
    }

    /// Banks limit requests that nobody asked for. This header tells them that
    /// the owner did. A bank that wants more details than Momoni has gets the
    /// request without it.
    fn read(&self, path: &str, present: bool) -> Result<Value> {
        with_presence(present, |present| {
            let request = self.client.get(url(path));
            self.answer(if present {
                request.header("Psu-User-Agent", AGENT)
            } else {
                request
            })
        })
    }

    fn send(&self, path: &str, body: Option<Value>) -> std::result::Result<Value, Failure> {
        self.answer(match body {
            Some(payload) => self.client.post(url(path)).json(&payload),
            None => self.client.get(url(path)),
        })
    }

    fn answer(
        &self,
        request: reqwest::blocking::RequestBuilder,
    ) -> std::result::Result<Value, Failure> {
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
            .map_err(|_| Failure::Other("Could not sign request. Check the key."))?;
        let res = request
            .bearer_auth(token)
            .send()
            .map_err(|_| Failure::Other(crate::OFFLINE))?;
        let status = res.status().as_u16();
        if res.status().is_success() {
            return res
                .json()
                .map_err(|_| Failure::Other("Invalid provider response."));
        }
        let body = res.json::<Value>().unwrap_or_default();
        Err(failure(status, body["error"].as_str()))
    }
}

#[derive(Debug, PartialEq)]
enum Failure {
    /// The bank may want more proof that the owner is there.
    Presence,
    Other(&'static str),
}

impl Failure {
    fn message(self) -> &'static str {
        match self {
            Self::Presence => request_error(422, None),
            Self::Other(message) => message,
        }
    }
}

fn failure(status: u16, code: Option<&str>) -> Failure {
    match request_error(status, code) {
        crate::CONSENT_EXPIRED | crate::CONSENT_ENDED => {
            Failure::Other(request_error(status, code))
        }
        _ if status == 422 || code == Some("PSU_HEADER_NOT_PROVIDED") => Failure::Presence,
        message => Failure::Other(message),
    }
}

fn url(path: &str) -> String {
    format!("https://api.enablebanking.com/{path}")
}

fn with_presence(
    present: bool,
    ask: impl Fn(bool) -> std::result::Result<Value, Failure>,
) -> Result<Value> {
    match ask(present) {
        Err(Failure::Presence) if present => ask(false),
        result => result,
    }
    .map_err(Failure::message)
}

fn request_error(status: u16, code: Option<&str>) -> &'static str {
    match code {
        Some("EXPIRED_SESSION") => crate::CONSENT_EXPIRED,
        Some("CLOSED_SESSION" | "REVOKED_SESSION" | "SESSION_DOES_NOT_EXIST") => {
            crate::CONSENT_ENDED
        }
        _ => match status {
            401 => "Check your app key and system time.",
            403 => "Access denied. Check activation and consent.",
            429 => crate::LIMITED,
            _ => "Request failed. Check your application settings.",
        },
    }
}

/// The id of the application, which names its key file.
fn key_id(path: &Path) -> Result<String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| Uuid::parse_str(s).ok())
        .map(|id| id.to_string())
        .ok_or("Select the original UUID-named PEM file.")
}

fn signing_key(pem: &[u8]) -> Result<EncodingKey> {
    EncodingKey::from_rsa_pem(pem).map_err(|_| "Select the Enable Banking RSA private key.")
}

/// The id of the application that a key file belongs to, if it is a usable key.
pub fn check_key(name: &str, pem: &[u8]) -> Result<String> {
    let id = key_id(Path::new(name))?;
    signing_key(pem)?;
    Ok(id)
}

#[cfg(not(target_os = "ios"))]
fn read_key(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|_| "Cannot read the selected key.")
}

/// An iPhone keeps the key in its Keychain, under the name of the file.
#[cfg(target_os = "ios")]
fn read_key(path: &Path) -> Result<Vec<u8>> {
    momoni_storage::keychain::load_key(&key_id(path)?)
}

fn client(path: &Path) -> Result<Api> {
    let api = Api {
        kid: key_id(path)?,
        key: signing_key(&read_key(path)?)?,
        client: Client::builder()
            .timeout(Duration::from_secs(25))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Could not start HTTPS client.")?,
    };
    Ok(api)
}

/// A sign-in that was waiting for the bank when the app was closed.
pub fn resume(bytes: &[u8]) -> Result<Box<dyn Authorization>> {
    let waiting: Waiting = serde_json::from_slice(bytes).map_err(|_| "Invalid saved sign-in.")?;
    Ok(Box::new(Pending {
        api: client(&waiting.path)?,
        state: waiting.state,
        path: waiting.path,
    }))
}

pub fn restore(bytes: &[u8]) -> Result<Box<dyn CashAccount>> {
    let account: Account = serde_json::from_slice(bytes).map_err(|_| "Invalid saved session.")?;
    Ok(Box::new(account))
}

/// The iPhone finds the key by the name of the file, so the folder it is in on
/// this Mac stays here.
pub fn pack(bytes: &[u8]) -> Result<(PathBuf, Vec<u8>)> {
    let mut account: Account =
        serde_json::from_slice(bytes).map_err(|_| "Invalid saved session.")?;
    let name = format!("{}.pem", key_id(&account.path)?);
    let place = std::mem::replace(&mut account.path, name.into());
    Ok((place, account.credentials()?))
}

pub fn start(
    path: &Path,
    provider: &crate::Integration,
) -> Result<(Box<dyn Authorization>, String)> {
    let api = client(path)?;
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
    let auth = api.request("auth", Some(consent(&state, provider.country, bank)?))?;
    let url = Url::parse(auth["url"].as_str().unwrap_or_default())
        .map_err(|_| "Missing bank redirect.")?;
    if url.scheme() != "https" {
        return Err("Unsecured bank redirect rejected.");
    }
    Ok((
        Box::new(Pending {
            api,
            state,
            path: path.to_owned(),
        }),
        url.to_string(),
    ))
}

fn consent(state: &str, country: &str, bank: &Value) -> Result<Value> {
    let until = bank["maximum_consent_validity"]
        .as_i64()
        .filter(|v| *v > 0)
        .and_then(chrono::Duration::try_seconds)
        .and_then(|duration| Utc::now().checked_add_signed(duration))
        .ok_or("Bank did not provide a valid consent period.")?;
    Ok(json!({
        "access": {
            "balances": true,
            "transactions": true,
            "valid_until": until.to_rfc3339_opts(chrono::SecondsFormat::Secs,true)
        },
        "aspsp": {"country": country, "name": bank["name"]},
        "psu_type": "personal",
        "state": state,
        "redirect_url": CALLBACK
    }))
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
    fn saved(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(&Waiting {
            path: self.path.clone(),
            state: self.state.clone(),
        })
        .ok()
    }
    fn code(&self, raw: &str) -> Result<String> {
        callback(raw, &self.state)
    }
    fn exchange(self: Box<Self>, code: String) -> Result<Vec<Choice>> {
        let session = self.api.request("sessions", Some(json!({"code":code})))?;
        let session_id = Uuid::parse_str(session["session_id"].as_str().unwrap_or_default())
            .map_err(|_| "Missing bank session ID.")?;
        let valid_until = chrono::DateTime::parse_from_rfc3339(
            session["access"]["valid_until"]
                .as_str()
                .unwrap_or_default(),
        )
        .map_err(|_| "Missing consent expiry.")?
        .timestamp();
        if session["access"]["transactions"] == false {
            return Err(
                "Transaction access was declined. Approve transaction history at your bank.",
            );
        }
        Ok(eur_accounts(&session)?
            .into_iter()
            .map(|(uid, label)| Choice {
                label,
                account: Box::new(Account {
                    path: self.path.clone(),
                    session_id,
                    valid_until,
                    uid,
                    identity: session["accounts"]
                        .as_array()
                        .and_then(|rows| rows.iter().find(|r| r["uid"] == uid.to_string()))
                        .and_then(|r| iban_hash(&r["account_id"]["iban"])),
                    transactions: true,
                    history: None,
                    approved: Some(Instant::now()),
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
    fn credentials(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|_| "Cannot encode session.")
    }
    fn expired(&self) -> bool {
        Utc::now().timestamp() >= self.valid_until
    }
    fn identity_hash(&self) -> Option<&str> {
        self.identity.as_deref()
    }
    fn transaction_access(&self) -> bool {
        self.transactions
    }
    fn activity(&self) -> Option<&[momoni_core::Activity]> {
        self.history.as_ref()?.as_deref().ok()
    }
    fn activity_error(&self) -> Option<&'static str> {
        self.history.as_ref()?.as_ref().err().copied()
    }
    fn read(&mut self, present: bool) -> Result<Balance> {
        self.history = None;
        if self.expired() {
            return Err(crate::CONSENT_EXPIRED);
        }
        let api = client(&self.path)?;
        let current = balance(&api.read(&format!("accounts/{}/balances", self.uid), present)?)?;
        if self.transactions {
            let fetch = |all| {
                let today = Utc::now().date_naive();
                transactions::fetch(self.uid, today, all, |path| api.read(path, present))
            };
            let full = self.approved.is_some_and(|at| at.elapsed() < FULL);
            self.history = Some(if full {
                everything(fetch, &mut self.approved)
            } else {
                fetch(false)
            });
        }
        Ok(current)
    }
}
/// The full history, or the usual part of it when the bank does not give more.
/// While `approved` is set, the next refresh tries again.
fn everything<T>(fetch: impl Fn(bool) -> Result<T>, approved: &mut Option<Instant>) -> Result<T> {
    match fetch(true) {
        Ok(rows) => {
            *approved = None;
            Ok(rows)
        }
        // Asking for less would only use up another request.
        Err(
            error @ (crate::LIMITED
            | crate::OFFLINE
            | crate::CONSENT_EXPIRED
            | crate::CONSENT_ENDED),
        ) => Err(error),
        Err(_) => fetch(false),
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
    fn session_errors_are_distinct_from_failed_requests() {
        assert_eq!(
            request_error(400, Some("EXPIRED_SESSION")),
            crate::CONSENT_EXPIRED
        );
        assert_eq!(
            request_error(403, Some("REVOKED_SESSION")),
            crate::CONSENT_ENDED
        );
        for status in [401, 403, 429, 500] {
            assert!(!matches!(
                request_error(status, None),
                crate::CONSENT_EXPIRED | crate::CONSENT_ENDED
            ));
        }
    }
    #[test]
    fn a_bank_that_wants_more_details_is_asked_without_them() {
        let asked = std::cell::RefCell::new(vec![]);
        let strict = |present: bool| {
            asked.borrow_mut().push(present);
            if present {
                Err(failure(422, None))
            } else {
                Ok(json!(1))
            }
        };
        assert_eq!(with_presence(true, strict), Ok(json!(1)));
        assert_eq!(with_presence(false, strict), Ok(json!(1)));
        assert_eq!(asked.take(), [true, false, false]);
        let limited = |present: bool| {
            asked.borrow_mut().push(present);
            Err(failure(429, Some("ASPSP_RATE_LIMIT_EXCEEDED")))
        };
        assert_eq!(with_presence(true, limited), Err(crate::LIMITED));
        assert_eq!(asked.take(), [true], "a limit is never asked twice");
        assert_eq!(
            failure(400, Some("PSU_HEADER_NOT_PROVIDED")),
            Failure::Presence
        );
        assert_eq!(
            failure(422, Some("EXPIRED_SESSION")),
            Failure::Other(crate::CONSENT_EXPIRED)
        );
    }
    #[test]
    fn read_only() {
        for bank in crate::BANKS.iter().filter(|b| b.provider.is_some()) {
            let before = Utc::now().timestamp();
            let body = consent(
                "test",
                bank.country,
                &json!({"name":bank.name,"maximum_consent_validity":15552000}),
            )
            .unwrap();
            let end = chrono::DateTime::parse_from_rfc3339(
                body["access"]["valid_until"].as_str().unwrap(),
            )
            .unwrap()
            .timestamp();
            assert!((before + 15552000..=Utc::now().timestamp() + 15552000).contains(&end));
            assert_eq!(body["aspsp"]["name"], bank.name);
            assert_eq!(body["psu_type"], "personal");
            assert_eq!(body["redirect_url"], CALLBACK);
            assert_eq!(body["access"]["transactions"], true);
            assert_eq!(body["access"]["balances"], true);
            assert_eq!(body["aspsp"]["country"], "SI");
        }
    }
    #[test]
    fn legacy_sessions_stay_balance_only_and_history_stays_out_of_keychain() {
        let old = json!({"path":"test.pem","session_id":Uuid::new_v4(),"valid_until":123,"uid":Uuid::new_v4()});
        let mut account: Account = serde_json::from_value(old).unwrap();
        assert!(!account.transaction_access());
        account.transactions = true;
        account.history = Some(Ok(vec![]));
        let data = account.credentials().unwrap();
        assert!(
            !serde_json::from_slice::<Value>(&data)
                .unwrap()
                .as_object()
                .unwrap()
                .contains_key("history")
        );
        let restored = restore(&data).unwrap();
        assert!(restored.transaction_access());
        assert_eq!(restored.activity(), None);
    }
    #[test]
    fn a_packed_account_does_not_tell_where_the_key_was() {
        let id = Uuid::new_v4();
        let place = format!("/Users/someone/Keys/{id}.pem");
        let account = Account {
            path: place.clone().into(),
            session_id: Uuid::new_v4(),
            uid: Uuid::new_v4(),
            identity: None,
            valid_until: 42,
            transactions: true,
            history: None,
            approved: None,
        };
        let (found, packed) = pack(&account.credentials().unwrap()).unwrap();
        assert_eq!(found, Path::new(&place));
        let packed: Account = serde_json::from_slice(&packed).unwrap();
        assert_eq!(packed.path, Path::new(&format!("{id}.pem")));
        assert_eq!(key_id(&packed.path).unwrap(), id.to_string());
        assert_eq!(
            (packed.session_id, packed.uid, packed.valid_until),
            (account.session_id, account.uid, 42)
        );
    }
    #[test]
    fn expired_credentials_do_not_send_requests() {
        let account = Account {
            path: "missing.pem".into(),
            session_id: Uuid::new_v4(),
            uid: Uuid::new_v4(),
            identity: None,
            valid_until: 0,
            transactions: false,
            history: None,
            approved: None,
        };
        let mut saved = restore(&account.credentials().unwrap()).unwrap();
        assert!(saved.expired());
        assert!(saved.read(true).unwrap_err().contains("expired"));
    }
    #[test]
    fn the_full_history_is_asked_until_it_arrives() {
        let ask = |full: Result<i32>| {
            let asked = std::cell::RefCell::new(vec![]);
            let mut approved = Some(Instant::now());
            let fetch = |all: bool| {
                asked.borrow_mut().push(all);
                if all { full } else { Ok(90) }
            };
            let found = everything(fetch, &mut approved);
            (found, asked.take(), approved.is_some())
        };
        assert_eq!(ask(Ok(900)), (Ok(900), vec![true], false));
        assert_eq!(ask(Err("Odd.")), (Ok(90), vec![true, false], true));
        let limited = Err(crate::LIMITED);
        assert_eq!(ask(limited), (limited, vec![true], true));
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
