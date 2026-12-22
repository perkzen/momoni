use super::*;
use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
};
use tungstenite::Message;

fn token(claims: Value) -> String {
    format!("e30.{}.x", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

/// Answers like Trade Republic, for one signed-in person.
struct Server {
    root: String,
    log: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start(override_: Option<(&'static str, u16)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        let log = Arc::new(Mutex::new(vec![]));
        let seen = log.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                answer(stream.unwrap(), &seen, override_);
            }
        });
        Self { root, log }
    }
    fn login(&self) -> Result<Choice> {
        let login = Login::new("+386 40 123 456", "1234".into()).unwrap();
        login.authorize_at(&self.root, Duration::ZERO)
    }
    fn count(&self, path: &str) -> usize {
        let log = self.log.lock().unwrap();
        log.iter().filter(|l| l.contains(path)).count()
    }
}

fn answer(mut stream: TcpStream, log: &Mutex<Vec<String>>, override_: Option<(&str, u16)>) {
    let mut head = [0; 8192];
    let size = stream.peek(&mut head).unwrap();
    let head = String::from_utf8_lossy(&head[..size]).to_string();
    let line = head.lines().next().unwrap_or_default().to_owned();
    let signed_in = head.contains("tr_session=s2");
    if head.to_lowercase().contains("upgrade: websocket") {
        log.lock().unwrap().push("socket".into());
        assert!(signed_in, "the live connection needs the session");
        let mut ws = tungstenite::accept(stream).unwrap();
        assert!(ws.read().unwrap().to_string().starts_with("connect 31 {"));
        ws.send(Message::text("connected")).unwrap();
        assert_eq!(ws.read().unwrap().to_string(), r#"sub 1 {"type":"cash"}"#);
        ws.send(Message::text("9 C")).unwrap();
        let cash = r#"1 A[{"accountNumber":"1","currencyId":"EUR","amount":1234.5}]"#;
        ws.send(Message::text(cash)).unwrap();
        let _ = ws.read();
        return;
    }
    let mut body = vec![];
    let length = head
        .lines()
        .find_map(|l| {
            l.to_lowercase()
                .strip_prefix("content-length: ")?
                .parse()
                .ok()
        })
        .unwrap_or(0usize);
    while !body.windows(4).any(|w| w == b"\r\n\r\n")
        || body.len() - body.windows(4).position(|w| w == b"\r\n\r\n").unwrap() - 4 < length
    {
        let mut part = [0; 4096];
        let n = stream.read(&mut part).unwrap();
        if n == 0 {
            return;
        }
        body.extend(&part[..n]);
    }
    let text = String::from_utf8_lossy(&body).to_string();
    let polls = log
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("/processes/"))
        .count();
    log.lock().unwrap().push(text.clone());
    let later = Utc::now().timestamp() + 86_400;
    let (mut code, mut cookies, reply) = match line.split(' ').nth(1).unwrap_or_default() {
        LOGIN => (200, vec![], r#"{"processId":"p-1"}"#.to_owned()),
        "/api/v2/auth/web/login/processes/p-1" if polls == 0 => {
            (200, vec![], r#"{"status":"PENDING"}"#.into())
        }
        "/api/v2/auth/web/login/processes/p-1" => (
            200,
            vec![
                format!(
                    "tr_refresh={}; Path={SESSION}; HttpOnly",
                    token(json!({"exp": later}))
                ),
                format!(
                    "tr_claims={}; Path=/api",
                    token(json!({"sub": "customer-1"}))
                ),
                "tr_session=s1; Path=/api".into(),
                "old=; Max-Age=0".into(),
            ],
            r#"{"status":"CONFIRMED"}"#.into(),
        ),
        SESSION if text.contains("tr_refresh=e30.") => {
            (200, vec!["tr_session=s2; Path=/api".into()], "{}".into())
        }
        path if path.starts_with(EXPORT) && signed_in => match &path[EXPORT.len()..] {
            "/request" => (202, vec![], r#"{"jobId":"j-1","status":"PENDING"}"#.into()),
            "/status?jobId=j-1" => (
                200,
                vec![],
                r#"{"jobId":"j-1","status":"COMPLETED"}"#.into(),
            ),
            "/download?jobId=j-1" => (
                200,
                vec![],
                export::tests::file(&[[
                    "CASH",
                    "CARD_TRANSACTION",
                    "SPAR",
                    "",
                    "-4.200000",
                    "",
                    "",
                    "",
                    "",
                    "5411",
                ]]),
            ),
            _ => (404, vec![], String::new()),
        },
        _ => (401, vec![], String::new()),
    };
    if let Some((_, other)) = override_.filter(|(path, _)| line.contains(path)) {
        (code, cookies) = (other, vec![]);
    }
    let cookies = cookies.iter().map(|c| format!("Set-Cookie: {c}\r\n"));
    let cookies = cookies.collect::<String>();
    let size = reply.len();
    let _ = write!(
        stream,
        "HTTP/1.1 {code} X\r\n{cookies}Content-Length: {size}\r\nConnection: close\r\n\r\n{reply}"
    );
}

#[test]
fn sign_in_then_read_payments_and_cash() {
    let server = Server::start(None);
    let mut choice = server.login().unwrap();
    assert_eq!(server.count("/processes/"), 2, "waits for the approval");
    let account = &mut choice.account;
    assert_eq!(account.read(true).unwrap().cents, 123_450);
    let rows = account.activity().unwrap();
    assert_eq!(
        (rows.len(), rows[0].cents, rows[0].mcc),
        (1, -420, Some(5411))
    );
    assert!(account.transaction_access() && account.identity_hash().is_some());

    // The saved session carries on, knows the number and never holds the PIN.
    let data = account.credentials().unwrap();
    assert!(!String::from_utf8_lossy(&data).contains("1234\""));
    assert_eq!(phone(&data).as_deref(), Some("+38640123456"));
    assert_eq!(restore(&data).unwrap().credentials().unwrap(), data);
    let mut again = Account::new(&server.root, Saved::load(&data).unwrap()).unwrap();
    assert_eq!(again.read(false).unwrap().cents, 123_450);
    assert_eq!(
        server.count(&format!("POST {LOGIN} ")),
        1,
        "no second sign-in"
    );

    // It says who it is, and only ever asks for these things.
    let log = server.log.lock().unwrap();
    for text in log.iter().filter(|l| *l != "socket") {
        assert!(text.to_lowercase().contains("user-agent: momoni/"));
        let path = text.split(' ').nth(1).unwrap();
        assert!(
            [LOGIN, SESSION, EXPORT].iter().any(|p| path.starts_with(p)),
            "{path}"
        );
    }
}

#[test]
fn refusals_are_explained_and_not_repeated() {
    let refused = |code| {
        let server = Server::start(Some((LOGIN, code)));
        let error = server.login().err().unwrap();
        assert_eq!(server.log.lock().unwrap().len(), 1, "one try only");
        error
    };
    assert!(refused(401).contains("PIN"));
    assert!(refused(429).contains("sign-ins"));
    assert!(refused(426).contains("newer version"));
    assert!(refused(400).contains("PIN"));
    assert_eq!(refused(403), BLOCKED);
    assert_eq!(refused(405), BLOCKED);
    assert_eq!(refused(503), CUT_OFF);

    for (path, code, wanted) in [
        (SESSION, 401, SIGNED_OUT),
        (EXPORT, 401, SIGNED_OUT),
        (SESSION, 503, CUT_OFF),
        (EXPORT, 500, CUT_OFF),
    ] {
        let server = Server::start(Some((path, code)));
        let mut choice = server.login().unwrap();
        assert_eq!(choice.account.read(true).err(), Some(wanted));
        assert!(choice.account.activity().is_none(), "nothing to save");
    }
    for code in [401, 404, 409, 410] {
        let server = Server::start(Some(("/processes/", code)));
        assert_eq!(server.login().err(), Some(DECLINED), "{code}");
        assert_eq!(server.log.lock().unwrap().len(), 2, "one try only");
    }
    // Only the payments fail, so the balance still arrives.
    for (code, wanted) in [(429, LIMITED), (404, REFUSED), (403, BLOCKED)] {
        let server = Server::start(Some((EXPORT, code)));
        let account = &mut server.login().unwrap().account;
        assert_eq!(account.read(true).unwrap().cents, 123_450);
        assert!(account.activity().is_none());
        assert_eq!(account.activity_error(), Some(wanted));
    }
}

#[test]
fn an_ended_session_sends_nothing() {
    let server = Server::start(None);
    let mut saved = Saved::new("+38640123456".into());
    let past = Utc::now().timestamp() - 1;
    saved.keep(&format!("tr_refresh={}", token(json!({"exp": past}))));
    let mut account = Account::new(&server.root, saved).unwrap();
    assert_eq!(account.read(true).err(), Some(SIGNED_OUT));
    assert!(server.log.lock().unwrap().is_empty());
    let data = account.credentials().unwrap();
    assert_eq!(restore(&data).err(), Some(SIGNED_OUT));
    assert_eq!(phone(&data).as_deref(), Some("+38640123456"));
    assert_eq!(restore(PREFIX).err(), Some(SIGNED_OUT));
}

#[test]
fn numbers_and_pins() {
    let number = |s: &str| Login::new(s, "1234".into()).map(|l| l.phone);
    assert_eq!(number(" +386 (40) 123-456 ").unwrap(), "+38640123456");
    assert_eq!(number("0038640123456").unwrap(), "+38640123456");
    assert!(number("040123456").is_err() && number("+386abc12345").is_err());
    assert!(Login::new("+38640123456", "12".into()).is_err());
    assert!(Login::new("+38640123456", "a long password".into()).is_ok());
}
