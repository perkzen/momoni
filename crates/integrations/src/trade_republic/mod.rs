//! Experimental personal account connector. Protocol reference: pytr (see LICENSE-pytr).
mod activity;
mod socket;
use super::{CONSENT_EXPIRED, CashAccount, Choice, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use cookie_store::{CookieStore, serde::json as cookies};
use momoni_core::{Activity, Balance};
use reqwest::{
    Url,
    blocking::Client,
    header::{COOKIE, SET_COOKIE},
    redirect::Policy,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const ROOT: &str = "https://api.traderepublic.com";
const INVALID: &str = "Unexpected Trade Republic response. No activity was replaced.";
const NETWORK: &str = "Trade Republic unavailable. Try again later.";
const REFUSED: &str = "Trade Republic declined the connection. Check the app before retrying.";
const PREFIX: &[u8] = b"tr-web-v1\0";

pub struct Login {
    phone: Zeroizing<String>,
    pin: Zeroizing<String>,
}
impl Login {
    pub fn new(phone: String, pin: String) -> Result<Self> {
        let login = Self {
            phone: Zeroizing::new(phone),
            pin: Zeroizing::new(pin),
        };
        let digits = login.phone.strip_prefix('+').unwrap_or("");
        if !(7..=15).contains(&digits.len())
            || !digits.bytes().all(|c| c.is_ascii_digit())
            || login.pin.len() != 4
            || !login.pin.bytes().all(|c| c.is_ascii_digit())
        {
            return Err("Enter a phone number with country code and a four-digit PIN.");
        }
        Ok(login)
    }
    pub fn authorize(self) -> Result<Choice> {
        let mut account = Account::new(CookieStore::default(), uuid::Uuid::new_v4())?;
        let body = Zeroizing::new(
            serde_json::to_vec(
                &serde_json::json!({"phoneNumber":self.phone.as_str(),"pin":self.pin.as_str()}),
            )
            .map_err(|_| INVALID)?,
        );
        drop(self);
        let login = account
            .request("/api/v2/auth/web/login", Some(&body))?
            .json::<Value>()
            .map_err(|_| INVALID)?;
        drop(body);
        let id = login["processId"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .ok_or(REFUSED)?;
        let path = format!("/api/v2/auth/web/login/processes/{id}");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            let response = account
                .request(&path, None)?
                .json::<Value>()
                .map_err(|_| INVALID)?;
            match response["status"].as_str() {
                Some("CONFIRMED" | "COMPLETED") => {
                    return Ok(Choice {
                        label: "Personal".into(),
                        account: Box::new(account),
                    });
                }
                Some("PENDING") if response["requiredAction"] == "AUTHENTICATOR_VERIFICATION" => {
                    return Err("Only mobile push approval is supported.");
                }
                Some("PENDING") => std::thread::sleep(Duration::from_secs(2)),
                _ => return Err(REFUSED),
            }
        }
        Err("Trade Republic approval timed out.")
    }
}

struct Account {
    client: Client,
    jar: CookieStore,
    device: uuid::Uuid,
    activity: Vec<Activity>,
}

pub(super) fn restore(bytes: &[u8]) -> Result<Box<dyn CashAccount>> {
    let Some(data) = bytes.strip_prefix(PREFIX) else {
        return super::enable_banking::restore(bytes);
    };
    let (device, data) = data.split_at_checked(16).ok_or(INVALID)?;
    Ok(Box::new(Account::new(
        cookies::load(data).map_err(|_| INVALID)?,
        uuid::Uuid::from_slice(device).map_err(|_| INVALID)?,
    )?))
}

impl Account {
    fn new(jar: CookieStore, device: uuid::Uuid) -> Result<Self> {
        let client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(15))
            .user_agent("Momoni/0.1")
            .build()
            .map_err(|_| NETWORK)?;
        Ok(Self {
            client,
            jar,
            device,
            activity: vec![],
        })
    }
    fn cookie(&self, url: &Url) -> String {
        self.jar
            .get_request_values(url)
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ")
    }
    fn request(&mut self, path: &str, body: Option<&[u8]>) -> Result<reqwest::blocking::Response> {
        let url = Url::parse(&format!("{ROOT}{path}")).map_err(|_| INVALID)?;
        let device = json!({"stableDeviceId":self.device,"browser":"Momoni","browserVersion":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS,"timezoneOffset":-chrono::Local::now().offset().local_minus_utc()/60,"preferredLanguages":["en"]});
        let mut req = match body {
            Some(bytes) => self
                .client
                .post(url.clone())
                .header("Content-Type", "application/json")
                .body(bytes.to_vec()),
            None => self.client.get(url.clone()),
        }
        .header("X-TR-Device-Info", STANDARD.encode(device.to_string()))
        .header("X-TR-App-Version", "2.2631.13")
        .header("X-Tr-Platform", "web-pro")
        .header("Accept-Language", "en");
        let cookie = self.cookie(&url);
        if !cookie.is_empty() {
            req = req.header(COOKIE, cookie)
        }
        let response = req.send().map_err(|_| NETWORK)?;
        match response.status().as_u16() {
            200..=299 => (),
            401 if path.ends_with("/session") => return Err(CONSENT_EXPIRED),
            429 => return Err("Trade Republic rate limit reached. Try later."),
            _ => return Err(REFUSED),
        }
        for h in response.headers().get_all(SET_COOKIE) {
            match self.jar.parse(h.to_str().map_err(|_| INVALID)?, &url) {
                Ok(_) | Err(cookie_store::CookieError::Expired) => (),
                Err(_) => return Err(INVALID),
            }
        }
        Ok(response)
    }
}
impl CashAccount for Account {
    fn read(&mut self, _: bool) -> Result<Balance> {
        self.request("/api/v1/auth/web/session", None)?;
        let cookie = self.cookie(&Url::parse(ROOT).map_err(|_| INVALID)?);
        if cookie.is_empty() {
            return Err(CONSENT_EXPIRED);
        }
        let (balance, rows) = socket::snapshot(&cookie)?;
        self.activity = rows;
        Ok(balance)
    }
    fn activity(&self) -> Option<&[Activity]> {
        Some(&self.activity)
    }
    fn credentials(&self) -> Result<Vec<u8>> {
        let mut data = PREFIX.to_vec();
        data.extend_from_slice(self.device.as_bytes());
        cookies::save_incl_expired_and_nonpersistent(&self.jar, &mut data).map_err(|_| INVALID)?;
        Ok(data)
    }
}

#[test]
fn session_roundtrip() {
    let mut account = Account::new(CookieStore::default(), uuid::Uuid::new_v4()).unwrap();
    account
        .jar
        .parse(
            "test=fixture; Secure; HttpOnly; Path=/",
            &Url::parse(ROOT).unwrap(),
        )
        .unwrap();
    let data = account.credentials().unwrap();
    assert_eq!(restore(&data).unwrap().credentials().unwrap(), data);
    assert!(restore(PREFIX).is_err());
    assert!(Login::new("invalid".into(), "1234".into()).is_err());
}
