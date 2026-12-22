//! Read Trade Republic's emails from one Gmail label. The label is opened
//! read-only, so nothing in the mailbox can change, not even the unread mark.
mod imap;
use crate::Result;
use imap::Session;
use mail_parser::MessageParser;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};
use zeroize::{Zeroize, Zeroizing};

pub const LABEL: &str = "Momoni";
pub const REFUSED: &str = "Gmail refused the sign-in. Create a new app password.";
pub const NO_LABEL: &str = "Add a label named Momoni in Gmail.";
const OFFLINE: &str = "Gmail unavailable. Try again later.";
const HOST: &str = "imap.gmail.com";
const SENDER: &str = "traderepublic.com";
/// Statements are far smaller. Gmail itself allows 25 MB.
const LARGEST: usize = 30_000_000;

/// An app password opens the whole mailbox, so it only lives in Keychain.
#[derive(Clone, Serialize, Deserialize)]
pub struct Login {
    address: String,
    password: String,
    /// Opens locked statements.
    pub pdf_password: Option<String>,
}

impl Drop for Login {
    fn drop(&mut self) {
        self.password.zeroize();
        self.pdf_password.zeroize();
    }
}

impl Login {
    pub fn new(address: &str, password: &str) -> Result<Self> {
        let address = address.trim().to_owned();
        // Google shows app passwords as four groups of four letters.
        let password = password.split_whitespace().collect::<String>();
        let named = address
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
        if !named
            || !address
                .bytes()
                .all(|c| c.is_ascii_graphic() && !matches!(c, b'"' | b'\\'))
        {
            return Err("Enter your Gmail address.");
        }
        if password.len() != 16 || !password.bytes().all(|c| c.is_ascii_lowercase()) {
            return Err("Enter the 16-letter app password, not your Google password.");
        }
        Ok(Self {
            address,
            password,
            pdf_password: None,
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct Email {
    /// Names this email for as long as the label exists.
    pub id: (u32, u32),
    /// Google confirmed that Trade Republic sent it.
    pub genuine: bool,
    pub pdfs: Vec<Vec<u8>>,
}

/// Hand every email that `wanted` picks to `read`, oldest first.
pub fn visit(
    login: &Login,
    wanted: impl Fn((u32, u32)) -> bool,
    read: impl FnMut(Email),
) -> Result<()> {
    // Gmail has several addresses, and not every network reaches all of them.
    let stream = (HOST, 993)
        .to_socket_addrs()
        .map_err(|_| OFFLINE)?
        .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(10)).ok())
        .ok_or(OFFLINE)?;
    let limit = Some(Duration::from_secs(30));
    stream
        .set_read_timeout(limit)
        .and_then(|()| stream.set_write_timeout(limit))
        .map_err(|_| OFFLINE)?;
    let stream = native_tls::TlsConnector::new()
        .map_err(|_| OFFLINE)?
        .connect(HOST, stream)
        .map_err(|_| OFFLINE)?;
    open(stream, login, wanted, read)
}

fn open<T: Read + Write>(
    stream: T,
    login: &Login,
    wanted: impl Fn((u32, u32)) -> bool,
    read: impl FnMut(Email),
) -> Result<()> {
    let mut session = Session::start(stream)?;
    let (address, password) = (&login.address, &login.password);
    let sign_in = Zeroizing::new(format!("LOGIN \"{address}\" \"{password}\""));
    session.run(&sign_in)?.ok_or(REFUSED)?;
    let result = visit_label(&mut session, wanted, read);
    let _ = session.run("LOGOUT");
    result
}

fn visit_label<T: Read + Write>(
    session: &mut Session<T>,
    wanted: impl Fn((u32, u32)) -> bool,
    mut read: impl FnMut(Email),
) -> Result<()> {
    let label = session
        .run(&format!("EXAMINE \"{LABEL}\""))?
        .ok_or(NO_LABEL)?;
    let validity = label
        .iter()
        .find_map(|l| l.text.split_once("[UIDVALIDITY ")?.1.split(']').next())
        .and_then(|n| n.parse().ok())
        .ok_or(OFFLINE)?;
    let mut found = session
        .run(&format!("UID SEARCH FROM \"{SENDER}\" SMALLER {LARGEST}"))?
        .ok_or(OFFLINE)?
        .iter()
        .filter_map(|l| l.text.strip_prefix("* SEARCH"))
        .flat_map(str::split_whitespace)
        .map(|n| n.parse().map_err(|_| OFFLINE))
        .collect::<Result<Vec<u32>>>()?;
    found.sort_unstable();
    for uid in found.into_iter().filter(|&uid| wanted((validity, uid))) {
        let fetched = session
            .run(&format!("UID FETCH {uid} BODY.PEEK[]"))?
            .ok_or(OFFLINE)?;
        // It may have been deleted a moment ago.
        if let Some(body) = fetched.into_iter().find_map(|l| l.literal) {
            read(email((validity, uid), &body));
        }
    }
    Ok(())
}

fn email(id: (u32, u32), raw: &[u8]) -> Email {
    let Some(message) = MessageParser::default().parse(raw) else {
        return Email {
            id,
            genuine: false,
            pdfs: vec![],
        };
    };
    let pdfs = message
        .attachments()
        .map(|part| part.decoded().into_owned())
        // Some senders label a PDF as a plain download.
        .filter(|data| data.starts_with(b"%PDF-"))
        .collect();
    Email {
        id,
        genuine: genuine(raw),
        pdfs,
    }
}

/// Anyone can write any sender on an email. Google checks its signature and
/// puts the result above everything that came with the email, so only the first
/// result counts.
fn genuine(raw: &[u8]) -> bool {
    let text = String::from_utf8_lossy(raw);
    let mut headers: Vec<String> = vec![];
    for line in text.lines().take_while(|l| !l.is_empty()) {
        match headers.last_mut() {
            Some(last) if line.starts_with([' ', '\t']) => *last += line,
            _ => headers.push(line.to_owned()),
        }
    }
    let values = |name: &str| {
        headers
            .iter()
            .filter_map(|h| h.split_once(':'))
            .filter(|(n, _)| n.trim().eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim().to_lowercase())
            .collect::<Vec<_>>()
    };
    let ours = |host: &str| {
        host == SENDER
            || host
                .strip_suffix(SENDER)
                .is_some_and(|sub| sub.ends_with('.'))
    };
    let [from] = values("From").try_into().unwrap_or_default();
    let from: String = from;
    let address = from.rsplit('<').next().unwrap_or_default();
    let host = address.trim_end_matches('>').rsplit('@').next();
    if !host.is_some_and(|h| ours(h.trim())) {
        return false;
    }
    let results = values("Authentication-Results");
    let Some(results) = results.first().map(|r| unquoted(r)) else {
        return false;
    };
    let mut parts = results.split(';').map(str::trim);
    parts.next() == Some("mx.google.com")
        && parts.any(|part| {
            let mut words = part.split_whitespace();
            words.next() == Some("dkim=pass")
                && words.any(|w| {
                    w.strip_prefix("header.i=")
                        .and_then(|i| i.rsplit('@').next())
                        .or_else(|| w.strip_prefix("header.d="))
                        .is_some_and(ours)
                })
        })
}

/// Senders choose quoted text and comments, so they could fake a result there.
fn unquoted(value: &str) -> String {
    let (mut quoted, mut depth, mut escaped) = (false, 0, false);
    let mut out = String::new();
    for c in value.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' if depth == 0 => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted && depth > 0 => depth -= 1,
            _ if quoted || depth > 0 => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests;
