use super::*;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
};

const PASSED: &str = "mx.google.com;\r\n       dkim=pass header.i=@traderepublic.com header.s=a header.b=x;\r\n       spf=pass smtp.mailfrom=x";

fn message(result: &str, from: &str) -> String {
    format!(
        "Received: by mx.google.com\r\nAuthentication-Results: {result}\r\nFrom: {from}\r\nSubject: Statement\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nHello\r\n--b\r\nContent-Type: application/octet-stream; name=a.pdf\r\nContent-Disposition: attachment; filename=a.pdf\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjcK\r\n--b--\r\n"
    )
}

#[test]
fn only_a_signed_trade_republic_email_counts() {
    let from = "Trade Republic <service@traderepublic.com>";
    let ok = |result: &str, from: &str| genuine(message(result, from).as_bytes());
    assert!(ok(PASSED, from));
    assert!(ok(
        "mx.google.com; dkim=pass header.i=@mail.traderepublic.com",
        "a@mail.traderepublic.com"
    ));
    for result in [
        "mx.google.com; dkim=fail header.i=@traderepublic.com",
        "mx.google.com; dkim=pass header.i=@example.com",
        "mx.google.com; dkim=pass header.i=@nottraderepublic.com",
        "mx.google.com; dkim=pass header.i=@traderepublic.com.example.com",
        "mx.google.com; spf=pass smtp.mailfrom=\"x; dkim=pass header.i=@traderepublic.com\"",
        "mx.google.com; spf=pass (x; dkim=pass header.i=@traderepublic.com) smtp.mailfrom=x",
        "example.com; dkim=pass header.i=@traderepublic.com",
        "",
    ] {
        assert!(!ok(result, from), "{result}");
    }
    for sender in [
        "service@example.com",
        "\"service@traderepublic.com\" <a@example.com>",
        "service@traderepublic.com.example.com",
    ] {
        assert!(!ok(PASSED, sender), "{sender}");
    }
    // A forged result sits below the one from Google.
    let forged = format!("mx.google.com; dkim=none\r\nAuthentication-Results: {PASSED}");
    assert!(!ok(&forged, from));
    let two = format!("{from}\r\nFrom: a@example.com");
    assert!(!ok(PASSED, &two));
}

#[test]
fn login_accepts_only_an_app_password() {
    let login = Login::new(" maja@example.com ", "abcd efgh ijkl mnop").unwrap();
    assert_eq!(
        (login.address.as_str(), login.password.as_str()),
        ("maja@example.com", "abcdefghijklmnop")
    );
    assert!(Login::new("maja", "abcd efgh ijkl mnop").is_err());
    assert!(Login::new("maja@example.com", "My real password 1").is_err());
    assert!(Login::new("a@b.c\r\nX", "abcd efgh ijkl mnop").is_err());
}

/// A small mailbox. Returns the commands it was sent.
fn serve(login_ok: bool, label: bool) -> (TcpStream, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let server = std::thread::spawn(move || {
        let (mut out, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(out.try_clone().unwrap()).lines();
        let mut commands = vec![];
        write!(out, "* OK Gimap ready\r\n").unwrap();
        while let Some(Ok(line)) = lines.next() {
            let (tag, command) = line.split_once(' ').unwrap();
            let reply = match command {
                c if c.starts_with("LOGIN") && !login_ok => {
                    format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n")
                }
                c if c.starts_with("EXAMINE") && !label => {
                    format!("{tag} NO [NONEXISTENT] Unknown Mailbox\r\n")
                }
                c if c.starts_with("EXAMINE") => format!(
                    "* 3 EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 7] UIDs valid.\r\n{tag} OK [READ-ONLY] Momoni selected.\r\n"
                ),
                c if c.starts_with("UID SEARCH") => {
                    format!("* SEARCH 12 3 9\r\n{tag} OK SEARCH completed\r\n")
                }
                c if c.starts_with("UID FETCH") => {
                    let uid = c.split(' ').nth(2).unwrap();
                    let body = message(PASSED, "service@traderepublic.com");
                    format!(
                        "* 1 FETCH (UID {uid} BODY[] {{{}}}\r\n{body})\r\n{tag} OK Success\r\n",
                        body.len()
                    )
                }
                _ => format!("{tag} OK done\r\n"),
            };
            out.write_all(reply.as_bytes()).unwrap();
            commands.push(command.to_owned());
        }
        commands
    });
    (client, server)
}

#[test]
fn reads_new_emails_and_changes_nothing() {
    let login = Login::new("maja@example.com", "abcdefghijklmnop").unwrap();
    let (stream, server) = serve(true, true);
    let mut emails = vec![];
    open(
        stream,
        &login,
        |id| id != (7, 9),
        |email| emails.push(email),
    )
    .unwrap();
    assert_eq!(
        emails.iter().map(|e| e.id).collect::<Vec<_>>(),
        [(7, 3), (7, 12)]
    );
    assert!(
        emails
            .iter()
            .all(|e| e.genuine && e.pdfs == [b"%PDF-1.7\n"])
    );
    let commands = server.join().unwrap();
    let allowed = ["LOGIN ", "EXAMINE ", "UID SEARCH ", "UID FETCH ", "LOGOUT"];
    assert!(
        commands
            .iter()
            .all(|c| allowed.iter().any(|a| c.starts_with(a))),
        "{commands:?}"
    );
    for fetch in commands.iter().filter(|c| c.starts_with("UID FETCH")) {
        assert!(fetch.ends_with("BODY.PEEK[]"), "{fetch}");
    }

    let (stream, _server) = serve(false, true);
    assert_eq!(open(stream, &login, |_| true, |_| panic!()), Err(REFUSED));
    let (stream, _server) = serve(true, false);
    assert_eq!(open(stream, &login, |_| true, |_| panic!()), Err(NO_LABEL));
}

#[test]
#[ignore = "opens a connection to Gmail without signing in"]
fn gmail_answers_over_tls() {
    let stream = TcpStream::connect((HOST, 993)).unwrap();
    let stream = native_tls::TlsConnector::new()
        .unwrap()
        .connect(HOST, stream)
        .unwrap();
    assert!(Session::start(stream).is_ok());
}
