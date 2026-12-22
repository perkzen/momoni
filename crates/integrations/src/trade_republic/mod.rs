//! Unofficial sign-in to the owner's own Trade Republic account. It only reads.
//! Protocol reference: pytr (see LICENSE-pytr).
mod export;
mod socket;
use super::{CashAccount, Choice, LIMITED, Result, SIGNED_OUT};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use chrono::{Days, Local, Utc};
use momoni_core::{Activity, Balance};
use reqwest::{
    blocking::{Client, Response},
    header::{COOKIE, SET_COOKIE},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub const OFFLINE: &str = "Trade Republic could not be reached.";
/// It answered before, so this counts as a check. `OFFLINE` does not.
pub const CUT_OFF: &str = "Trade Republic stopped answering. Try again later.";
const ROOT: &str = "https://api.traderepublic.com";
const INVALID: &str = "Trade Republic answered in a new way. Nothing was changed.";
const REFUSED: &str = "Trade Republic refused to share this. Try again later.";
const BLOCKED: &str = "Trade Republic blocks Momoni right now. Trying again will not help.";
const DECLINED: &str = "The sign-in was declined. Check the Trade Republic app.";
const PREFIX: &[u8] = b"tr-web-v2\0";
const SESSION: &str = "/api/v1/auth/web/session";
const LOGIN: &str = "/api/v2/auth/web/login";
const EXPORT: &str = "/api/v1/portfolio-analytics/transactions/export";
/// Trade Republic refuses builds of its web app that are too old.
const APP_VERSION: &str = "2.2643.35";
const HISTORY: u64 = 90;
const LARGEST: u64 = 32 << 20;

pub struct Login {
    phone: String,
    secret: Zeroizing<String>,
}

impl Login {
    /// The secret is the PIN, or the password on accounts that have one.
    pub fn new(phone: &str, secret: String) -> Result<Self> {
        let secret = Zeroizing::new(secret);
        let phone = phone.trim();
        let phone = phone
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '/' | '(' | ')'))
            .collect::<String>();
        let digits = phone.strip_prefix('+').or_else(|| phone.strip_prefix("00"));
        let digits = digits.unwrap_or_default();
        if !(7..=15).contains(&digits.len()) || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return Err("Enter your phone number with the country code, such as +386.");
        }
        if !(4..=128).contains(&secret.len()) {
            return Err("Enter your Trade Republic PIN or password.");
        }
        Ok(Self {
            phone: format!("+{digits}"),
            secret,
        })
    }

    pub fn authorize(self) -> Result<Choice> {
        self.authorize_at(ROOT, Duration::from_secs(2))
    }

    /// Never tries twice. Trade Republic locks an account after a few failures.
    fn authorize_at(self, root: &str, pause: Duration) -> Result<Choice> {
        let mut account = Account::new(root, Saved::new(self.phone.clone()))?;
        let body = Zeroizing::new(
            serde_json::to_vec(&json!({"phoneNumber": self.phone, "pin": self.secret.as_str()}))
                .map_err(|_| INVALID)?,
        );
        let login = account.json(LOGIN, Some(&body))?;
        drop((self, body));
        let id = login["processId"]
            .as_str()
            .filter(|s| plain(s))
            .ok_or(INVALID)?;
        let path = format!("{LOGIN}/processes/{id}");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            let process = account.json(&path, None)?;
            match process["status"].as_str() {
                Some("CONFIRMED" | "COMPLETED") => {
                    return Ok(Choice {
                        label: "Personal".into(),
                        account: Box::new(account),
                    });
                }
                Some("PENDING") if process["requiredAction"] == "AUTHENTICATOR_VERIFICATION" => {
                    return Err("Momoni does not support authenticator codes yet.");
                }
                Some("PENDING") => std::thread::sleep(pause),
                _ => return Err(DECLINED),
            }
        }
        Err("The sign-in was not approved in time.")
    }
}

/// Ids go into paths, so they must not contain anything else.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

/// What Keychain holds. The PIN is never part of it.
#[derive(Clone, Deserialize, Serialize)]
struct Saved {
    phone: String,
    device: uuid::Uuid,
    /// All of them belong to one host, which is the only one they are sent to.
    cookies: BTreeMap<String, String>,
}

impl Saved {
    fn new(phone: String) -> Self {
        Self {
            phone,
            device: uuid::Uuid::new_v4(),
            cookies: BTreeMap::new(),
        }
    }

    fn load(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes.strip_prefix(PREFIX)?).ok()
    }

    /// The readable part of a token. Only used for hints, never for trust.
    fn claims(&self, cookie: &str) -> Option<Value> {
        let part = self.cookies.get(cookie)?.split('.').nth(1)?;
        let data = URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok()?;
        serde_json::from_slice(&data).ok()
    }

    fn header(&self) -> String {
        let pairs = self.cookies.iter().map(|(k, v)| format!("{k}={v}"));
        pairs.collect::<Vec<_>>().join("; ")
    }

    fn keep(&mut self, header: &str) {
        let mut parts = header.split(';').map(str::trim);
        let Some((name, value)) = parts.next().and_then(|p| p.split_once('=')) else {
            return;
        };
        let gone = value.is_empty() || parts.any(|p| p.eq_ignore_ascii_case("max-age=0"));
        if gone {
            self.cookies.remove(name);
        } else {
            self.cookies.insert(name.into(), value.into());
        }
    }
}

/// The number of the last sign-in, so that only the PIN has to be typed again.
pub fn phone(credentials: &[u8]) -> Option<String> {
    Some(Saved::load(credentials)?.phone)
}

struct Account {
    root: String,
    client: Client,
    saved: Saved,
    identity: Option<String>,
    activity: Option<Vec<Activity>>,
    activity_error: Option<&'static str>,
}

pub(super) fn restore(bytes: &[u8]) -> Result<Box<dyn CashAccount>> {
    if !bytes.starts_with(PREFIX) {
        return super::enable_banking::restore(bytes);
    }
    let saved = Saved::load(bytes).ok_or(SIGNED_OUT)?;
    let account = Account::new(ROOT, saved)?;
    if account.expired() {
        return Err(SIGNED_OUT);
    }
    Ok(Box::new(account))
}

impl Account {
    fn new(root: &str, saved: Saved) -> Result<Self> {
        let client = Client::builder()
            .https_only(root == ROOT)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("Momoni/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| OFFLINE)?;
        let mut account = Self {
            root: root.into(),
            client,
            saved,
            identity: None,
            activity: None,
            activity_error: None,
        };
        account.identify();
        Ok(account)
    }

    /// Notices when somebody signs in to another account.
    fn identify(&mut self) {
        let claims = self.saved.claims("tr_claims");
        let id = claims.as_ref().and_then(|c| c["sub"].as_str());
        if let Some(id) = id {
            let hash = Sha256::digest(format!("trade-republic:{id}"));
            self.identity = Some(format!("{hash:x}"));
        }
    }

    fn request(&mut self, path: &str, body: Option<&[u8]>) -> Result<Response> {
        let device = json!({
            "stableDeviceId": self.saved.device,
            "browser": "Momoni",
            "browserVersion": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "timezoneOffset": -Local::now().offset().local_minus_utc() / 60,
            "preferredLanguages": ["en"],
        });
        let url = format!("{}{path}", self.root);
        let mut request = match body {
            Some(body) => self
                .client
                .post(url)
                .header("Content-Type", "application/json")
                .body(body.to_vec()),
            None => self.client.get(url),
        }
        .header("X-TR-Device-Info", STANDARD.encode(device.to_string()))
        .header("X-TR-App-Version", APP_VERSION)
        .header("X-Tr-Platform", "web-pro")
        .header("Accept-Language", "en");
        if !self.saved.cookies.is_empty() {
            request = request.header(COOKIE, self.saved.header());
        }
        let response = request.send().map_err(|_| OFFLINE)?;
        let login = path.starts_with(LOGIN);
        match response.status().as_u16() {
            200..=299 => (),
            429 if login => {
                return Err("Trade Republic accepts no more sign-ins for now. Try again later.");
            }
            429 => return Err(LIMITED),
            400 | 401 | 422 if path == LOGIN => {
                return Err("Trade Republic did not accept the number, PIN or password.");
            }
            400..=402 | 404 | 409 | 410 | 422 if login => return Err(DECLINED),
            401 => return Err(SIGNED_OUT),
            403 | 405 => return Err(BLOCKED),
            426 => return Err("Trade Republic needs a newer version of Momoni."),
            500..=599 => return Err(CUT_OFF),
            _ => return Err(REFUSED),
        }
        for header in response.headers().get_all(SET_COOKIE) {
            self.saved.keep(header.to_str().map_err(|_| INVALID)?);
        }
        self.identify();
        Ok(response)
    }

    fn json(&mut self, path: &str, body: Option<&[u8]>) -> Result<Value> {
        self.request(path, body)?.json().map_err(|_| INVALID)
    }

    fn payments(&mut self) -> Result<Vec<Activity>> {
        let today = Local::now().date_naive();
        let range = json!({"from": today - Days::new(HISTORY - 1), "to": today});
        let mut job = self.json(
            &format!("{EXPORT}/request"),
            Some(range.to_string().as_bytes()),
        )?;
        let id = job["jobId"].as_str().filter(|s| plain(s)).ok_or(INVALID)?;
        let id = id.to_owned();
        let start = Instant::now();
        while job["status"] == "PENDING" {
            if start.elapsed() > Duration::from_secs(60) {
                return Err("Trade Republic is still preparing your payments. Try again later.");
            }
            let wait = job["estimatedSecondsRemaining"].as_u64().unwrap_or(1);
            std::thread::sleep(Duration::from_secs(wait.clamp(1, 10)));
            job = self.json(&format!("{EXPORT}/status?jobId={id}"), None)?;
        }
        if job["status"] != "COMPLETED" {
            return Err(INVALID);
        }
        let mut file = vec![];
        self.request(&format!("{EXPORT}/download?jobId={id}"), None)?
            .take(LARGEST + 1)
            .read_to_end(&mut file)
            .map_err(|_| OFFLINE)?;
        if file.len() as u64 > LARGEST {
            return Err(INVALID);
        }
        export::read(&file)
    }
}

impl CashAccount for Account {
    fn read(&mut self, _: bool) -> Result<Balance> {
        if self.expired() {
            return Err(SIGNED_OUT);
        }
        (self.activity, self.activity_error) = (None, None);
        // Renews the short part of the session.
        self.request(SESSION, None)?;
        let late = |e| if e == OFFLINE { CUT_OFF } else { e };
        let payments = self.payments().map_err(late);
        if let Err(error @ (SIGNED_OUT | CUT_OFF)) = payments {
            return Err(error);
        }
        let balance = socket::cash(&self.root, &self.saved.header()).map_err(late)?;
        // The balance is still good when only the payments cannot be read.
        self.activity_error = payments.as_ref().err().copied();
        self.activity = payments.ok();
        Ok(balance)
    }
    fn identity_hash(&self) -> Option<&str> {
        self.identity.as_deref()
    }
    fn transaction_access(&self) -> bool {
        true
    }
    fn activity(&self) -> Option<&[Activity]> {
        self.activity.as_deref()
    }
    fn activity_error(&self) -> Option<&'static str> {
        self.activity_error
    }
    fn renews_itself(&self) -> bool {
        true
    }
    fn credentials(&self) -> Result<Vec<u8>> {
        let mut data = PREFIX.to_vec();
        serde_json::to_writer(&mut data, &self.saved).map_err(|_| INVALID)?;
        Ok(data)
    }
    /// Trade Republic ends a session about a day after the sign-in.
    fn expired(&self) -> bool {
        let claims = self.saved.claims("tr_refresh");
        let until = claims.and_then(|c| c["exp"].as_i64());
        until.is_some_and(|at| at <= Utc::now().timestamp())
    }
}

#[cfg(test)]
mod tests;
