//! Single-use HTTPS receiver for the registered loopback redirect.
use crate::{Dashboard, ui};
use gpui::{AppContext, Context};
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const HOST: &str = "127.0.0.1:28787";
type Stream = StreamOwned<ServerConnection, TcpStream>;

fn tls(dir: &Path) -> io::Result<Arc<ServerConfig>> {
    let cert = CertificateDer::from(fs::read(dir.join("server.der"))?);
    let key = PrivatePkcs8KeyDer::from(fs::read(dir.join("key.der"))?);
    #[allow(
        deprecated,
        reason = "Use the ring provider available for this loopback TLS build"
    )]
    let config =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(vec![cert], key.into())
            .map_err(io::Error::other)?;
    Ok(Arc::new(config))
}

fn request(input: impl Read) -> Option<String> {
    let mut lines = BufReader::new(input.take(16384)).lines();
    let line = lines.next()?.ok()?;
    let path = line.strip_prefix("GET ")?.strip_suffix(" HTTP/1.1")?;
    if !path.starts_with("/otp?") || path.contains(['#', ' ']) {
        return None;
    }
    let mut host = false;
    for line in lines {
        let line = line.ok()?;
        if line.is_empty() {
            return host.then(|| format!("https://{HOST}{path}"));
        }
        let (key, value) = line.split_once(':')?;
        if key.eq_ignore_ascii_case("host") {
            if host || value.trim() != HOST {
                return None;
            }
            host = true;
        }
    }
    None
}

fn receive(socket: TcpStream, config: Arc<ServerConfig>) -> Option<(String, Stream)> {
    socket.set_nonblocking(false).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    socket
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    let mut stream = StreamOwned::new(ServerConnection::new(config).ok()?, socket);
    let url = request(&mut stream)?;
    Some((url, stream))
}

fn respond(mut stream: Stream, accepted: bool) {
    let (status, message) = if accepted {
        (
            "200 OK",
            "Return to Momoni to finish connecting. You can close this tab.",
        )
    } else {
        (
            "400 Bad Request",
            "This link is invalid or expired. Return to Momoni.",
        )
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><meta name=color-scheme content='dark light'><title>Momoni</title><script>history.replaceState(null,'','/otp')</script><style>body{{font:16px system-ui;text-align:center;margin:25vh auto}}h1{{letter-spacing:-.05em}}</style><h1>Momoni</h1>{message}"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

impl Dashboard {
    pub fn listen(&mut self, index: usize, cx: &mut Context<Self>) -> io::Result<()> {
        let dir = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .ok_or(io::ErrorKind::NotFound)?
            .join(".config/momoni/loopback");
        let listener = TcpListener::bind(HOST)?;
        let config = tls(&dir)?;
        listener.set_nonblocking(true)?;
        let receiver = cx.spawn(async move |this, cx| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(300) {
                let socket = match listener.accept() {
                    Ok((socket, _)) => socket,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                        continue;
                    }
                    Err(_) => break,
                };
                let config = config.clone();
                let Some((url, stream)) = cx
                    .background_spawn(async move { receive(socket, config) })
                    .await
                else {
                    continue;
                };
                let accepted = this
                    .update(cx, |this, cx| {
                        if !this.finance.connections()[index].pending() {
                            return false;
                        }
                        let Some(job) = this.finance.prepare(index, Some(&url)) else {
                            return false;
                        };
                        cx.activate(true);
                        this.go(ui::Page::Settings);
                        this.run_job(index, job, cx);
                        true
                    })
                    .unwrap_or(false);
                cx.background_spawn(async move { respond(stream, accepted) })
                    .detach();
                if accepted {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.setup.set_receiver(None);
                cx.notify();
            });
        });
        self.setup.set_receiver(Some(receiver));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_exact_loopback_requests() {
        let ok = "GET /otp?state=example&code=sample HTTP/1.1\r\nHost: 127.0.0.1:28787\r\n\r\n";
        assert_eq!(
            request(ok.as_bytes()).as_deref(),
            Some("https://127.0.0.1:28787/otp?state=example&code=sample")
        );
        for bad in [
            ok.replace("GET", "POST"),
            ok.replace("/otp", "/other"),
            ok.replace("127.0.0.1", "example.org"),
            ok.replace("Host:", "Host: fake\r\nHost:"),
        ] {
            assert!(request(bad.as_bytes()).is_none());
        }
    }

    #[test]
    #[ignore = "requires scripts/setup-callback.sh and the macOS trust store"]
    fn trusted_loopback() {
        let config =
            tls(&Path::new(&std::env::var("HOME").unwrap()).join(".config/momoni/loopback"))
                .unwrap();
        let server = TcpListener::bind(HOST).unwrap();
        let client = std::thread::spawn(|| {
            std::process::Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--ca-native",
                    "--noproxy",
                    "*",
                    "-fsS",
                    "--max-time",
                    "5",
                    "https://127.0.0.1:28787/otp?state=demo&code=test",
                ])
                .output()
                .unwrap()
        });
        let Some((url, stream)) = receive(server.accept().unwrap().0, config) else {
            panic!(
                "{}",
                String::from_utf8_lossy(&client.join().unwrap().stderr)
            )
        };
        assert_eq!(url, "https://127.0.0.1:28787/otp?state=demo&code=test");
        respond(stream, true);
        let result = client.join().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let body = String::from_utf8(result.stdout).unwrap();
        assert!(body.contains("Return to Momoni") && !body.contains("code=test"));
    }
}
