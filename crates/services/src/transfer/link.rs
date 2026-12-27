//! Carries a copy over the local network, once. The code that the iPhone scans
//! holds a secret that is made for this one copy. It proves to the Mac that the
//! iPhone saw the code, and it encrypts the copy.
use super::Copy;
use crate::Result;
use ring::{
    aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce},
    hkdf, hmac,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

const NAME: &str = "MOMONI1";
/// How long the Mac waits for the iPhone.
pub const OPEN: Duration = Duration::from_secs(300);
/// How long the iPhone looks for the Mac. iOS refuses the first tries while it
/// asks the owner whether Momoni may use the local network.
const LOOK: Duration = Duration::from_secs(45);
const TURN: Duration = Duration::from_millis(100);
const ASK: &[u8] = b"momoni: send the copy";
const GOT: &[u8] = b"momoni: got it";
/// Larger than any database of Momoni.
const MOST: u64 = 1 << 30;

type Secret = [u8; 32];
type Tag = [u8; 32];

/// The two keys that come from the secret. Each has one purpose.
struct Keys {
    ask: hmac::Key,
    copy: LessSafeKey,
}

impl Keys {
    fn new(secret: &Secret) -> Self {
        let from = hkdf::Salt::new(hkdf::HKDF_SHA256, NAME.as_bytes()).extract(secret);
        let fits = "the length fits";
        Self {
            ask: from
                .expand(&[b"ask"], hmac::HMAC_SHA256)
                .expect(fits)
                .into(),
            copy: LessSafeKey::new(
                from.expand(&[b"copy"], &CHACHA20_POLY1305)
                    .expect(fits)
                    .into(),
            ),
        }
    }
    fn tag(&self, words: &[u8]) -> Tag {
        let tag = hmac::sign(&self.ask, words);
        tag.as_ref().try_into().expect("SHA-256 has 32 bytes")
    }
    fn is(&self, words: &[u8], tag: &Tag) -> bool {
        hmac::verify(&self.ask, words, tag).is_ok()
    }
    /// The nonce is fixed, because a secret encrypts one copy only.
    fn once() -> Nonce {
        Nonce::assume_unique_for_key([0; 12])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Progress {
    Waiting,
    /// The iPhone has the whole copy.
    Sent,
    /// Nobody asked in time.
    Ended,
}

/// The Mac's side: waits for the iPhone until it is dropped.
pub struct Offer {
    code: String,
    progress: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
}

impl Offer {
    pub fn new(copy: Copy) -> Result<Self> {
        let hosts = hosts();
        if hosts.is_empty() {
            return Err("Connect this Mac to the same Wi-Fi as your iPhone, then try again.");
        }
        Self::at(copy, Ipv4Addr::UNSPECIFIED, &hosts, OPEN)
    }

    /// `on` limits who can connect, and `hosts` is what the code says.
    pub fn at(copy: Copy, on: Ipv4Addr, hosts: &[Ipv4Addr], open: Duration) -> Result<Self> {
        let failed = "Could not get ready for the iPhone. Try again.";
        let mut secret = Secret::default();
        SystemRandom::new().fill(&mut secret).map_err(|_| failed)?;
        let keys = Keys::new(&secret);
        let mut sealed = copy.0;
        keys.copy
            .seal_in_place_append_tag(Keys::once(), Aad::from(NAME), &mut sealed)
            .map_err(|_| failed)?;
        let listener = TcpListener::bind((on, 0)).map_err(|_| failed)?;
        listener.set_nonblocking(true).map_err(|_| failed)?;
        let port = listener.local_addr().map_err(|_| failed)?.port();
        let offer = Self {
            code: code(&secret, port, hosts),
            progress: Arc::new(AtomicU8::new(Progress::Waiting as u8)),
            stop: Arc::default(),
        };
        let (progress, stop) = (offer.progress.clone(), offer.stop.clone());
        std::thread::spawn(move || {
            let end = Instant::now() + open;
            while Instant::now() < end && !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((socket, _)) => {
                        // If not, it was someone else, or an iPhone that will
                        // try again.
                        if give(socket, &keys, &sealed).unwrap_or(false) {
                            progress.store(Progress::Sent as u8, Ordering::Relaxed);
                            return;
                        }
                    }
                    Err(_) => std::thread::sleep(TURN),
                }
            }
            progress.store(Progress::Ended as u8, Ordering::Relaxed);
        });
        Ok(offer)
    }

    /// What the iPhone scans.
    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn progress(&self) -> Progress {
        match self.progress.load(Ordering::Relaxed) {
            0 => Progress::Waiting,
            1 => Progress::Sent,
            _ => Progress::Ended,
        }
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Sends the copy to whoever knows the secret. True once it arrived.
fn give(mut socket: TcpStream, keys: &Keys, sealed: &[u8]) -> io::Result<bool> {
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    socket.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut tag = Tag::default();
    socket.read_exact(&mut tag)?;
    if !keys.is(ASK, &tag) {
        return Ok(false);
    }
    socket.write_all(&(sealed.len() as u64).to_be_bytes())?;
    socket.write_all(sealed)?;
    socket.set_read_timeout(Some(Duration::from_secs(20)))?;
    socket.read_exact(&mut tag)?;
    Ok(keys.is(GOT, &tag))
}

/// The iPhone's side. Run it on a worker thread. It gives up when `stop` is set.
pub fn fetch(code: &str, stop: &AtomicBool) -> Result<Copy> {
    fetch_for(code, stop, LOOK)
}

pub(super) fn fetch_for(code: &str, stop: &AtomicBool, look: Duration) -> Result<Copy> {
    let (secret, places) = read(code)?;
    let keys = Keys::new(&secret);
    let end = Instant::now() + look;
    let mut refusals = 0;
    loop {
        let mut refused = false;
        for place in &places {
            if stop.load(Ordering::Relaxed) {
                return Err("Cancelled.");
            }
            match TcpStream::connect_timeout(place, Duration::from_secs(2)) {
                Ok(socket) => {
                    if let Ok(sealed) = take(socket, &keys) {
                        return sealed;
                    }
                }
                Err(e) => refused |= e.kind() == io::ErrorKind::ConnectionRefused,
            }
        }
        // The Mac is there, but no longer waits.
        refusals = if refused { refusals + 1 } else { 0 };
        if refusals == 5 {
            return Err("This code has ended. Show a new one on your Mac.");
        }
        if Instant::now() >= end {
            return Err(
                "Could not reach your Mac. Use the same Wi-Fi on both. On this iPhone, also allow Momoni under Settings → Privacy & Security → Local Network.",
            );
        }
        std::thread::sleep(5 * TURN);
    }
}

/// An interrupted connection is an outer error, and worth another try.
fn take(mut socket: TcpStream, keys: &Keys) -> io::Result<Result<Copy>> {
    socket.set_read_timeout(Some(Duration::from_secs(20)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    socket.write_all(&keys.tag(ASK))?;
    let mut length = [0; 8];
    socket.read_exact(&mut length)?;
    let length = u64::from_be_bytes(length);
    let mut sealed = vec![];
    if length > MOST || (&mut socket).take(length).read_to_end(&mut sealed)? as u64 != length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let opened = keys
        .copy
        .open_in_place(Keys::once(), Aad::from(NAME), &mut sealed)
        .map(|copy| copy.len());
    let Ok(length) = opened else {
        return Ok(Err(super::DAMAGED));
    };
    sealed.truncate(length);
    socket.write_all(&keys.tag(GOT))?;
    Ok(Ok(Copy(sealed)))
}

/// Capitals, digits and these signs make the smallest QR code.
fn code(secret: &Secret, port: u16, hosts: &[Ipv4Addr]) -> String {
    let secret: String = secret.iter().map(|b| format!("{b:02X}")).collect();
    let hosts: Vec<_> = hosts.iter().map(Ipv4Addr::to_string).collect();
    format!("{NAME}:{secret}:{port}:{}", hosts.join("+"))
}

fn read(code: &str) -> Result<(Secret, Vec<SocketAddr>)> {
    let parts: Vec<_> = code.trim().split(':').collect();
    let found = || {
        let &[NAME, secret, port, hosts] = parts.as_slice() else {
            return None;
        };
        let mut bytes = Secret::default();
        if secret.len() != 64 || !secret.is_ascii() {
            return None;
        }
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&secret[2 * i..2 * i + 2], 16).ok()?;
        }
        let port = port.parse().ok()?;
        let hosts = hosts
            .split('+')
            .map(|host| Some(SocketAddr::new(IpAddr::V4(host.parse().ok()?), port)));
        Some((bytes, hosts.collect::<Option<Vec<_>>>()?))
    };
    match found() {
        Some(found) => Ok(found),
        None if parts[0].starts_with("MOMONI") && parts[0] != NAME => Err(super::NEWER),
        None => Err("This is not a code from Momoni on your Mac."),
    }
}

/// The Mac's addresses that an iPhone in the same network can reach. Networks
/// of virtual machines and VPNs only count when there is nothing else.
fn hosts() -> Vec<Ipv4Addr> {
    let found = if_addrs::get_if_addrs().unwrap_or_default();
    let named = |own: bool| {
        let usable = found.iter().filter(|i| i.name.starts_with("en") == own);
        usable
            .filter_map(|i| match i.ip() {
                IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_link_local() => Some(ip),
                _ => None,
            })
            .take(4)
            .collect::<Vec<_>>()
    };
    let own = named(true);
    if own.is_empty() { named(false) } else { own }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;
    const LONG: Duration = Duration::from_secs(20);

    fn offer(words: &[u8], open: Duration) -> Offer {
        Offer::at(Copy(words.to_vec()), HOME, &[HOME], open).unwrap()
    }
    fn fetch(code: &str) -> Result<Vec<u8>> {
        fetch_for(code, &AtomicBool::new(false), LONG).map(|copy| copy.0)
    }
    fn settled(offer: &Offer) -> Progress {
        let end = Instant::now() + LONG;
        while offer.progress() == Progress::Waiting && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        offer.progress()
    }

    #[test]
    fn the_copy_arrives_once_and_encrypted() {
        let words = vec![7; 300_000];
        let offer = offer(&words, LONG);
        assert_eq!(offer.progress(), Progress::Waiting);
        assert_eq!(fetch(offer.code()).unwrap(), words);
        assert_eq!(settled(&offer), Progress::Sent);
        assert_eq!(
            fetch(offer.code()).unwrap_err(),
            "This code has ended. Show a new one on your Mac."
        );
    }

    #[test]
    fn only_the_code_opens_it() {
        let words = b"the private key";
        let offer = offer(words, LONG);
        let (_, places) = read(offer.code()).unwrap();
        let other = Keys::new(&[1; 32]);
        // Nothing is sent to a stranger, and the offer stays open.
        let mut socket = TcpStream::connect(places[0]).unwrap();
        socket.write_all(&other.tag(ASK)).unwrap();
        let mut answer = vec![];
        let _ = socket.read_to_end(&mut answer);
        assert!(answer.is_empty());

        // What goes over the network does not show the words.
        let (secret, _) = read(offer.code()).unwrap();
        let mut socket = TcpStream::connect(places[0]).unwrap();
        socket.write_all(&Keys::new(&secret).tag(ASK)).unwrap();
        let mut length = [0; 8];
        socket.read_exact(&mut length).unwrap();
        let mut sealed = vec![0; u64::from_be_bytes(length) as usize];
        socket.read_exact(&mut sealed).unwrap();
        assert!(!sealed.windows(words.len()).any(|part| part == words));
        drop(socket);

        // An iPhone that lost the connection can still get it.
        assert_eq!(fetch(offer.code()).unwrap(), words);
        assert_eq!(settled(&offer), Progress::Sent);
    }

    #[test]
    fn a_changed_copy_is_refused() {
        let listener = TcpListener::bind((HOME, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let secret = [3; 32];
        let mac = std::thread::spawn(move || {
            let keys = Keys::new(&secret);
            let mut sealed = b"copy".to_vec();
            keys.copy
                .seal_in_place_append_tag(Keys::once(), Aad::from(NAME), &mut sealed)
                .unwrap();
            sealed[0] ^= 1;
            give(listener.accept().unwrap().0, &keys, &sealed).unwrap_or(false)
        });
        let error = fetch(&code(&secret, port, &[HOME])).unwrap_err();
        assert_eq!(error, super::super::DAMAGED);
        assert!(!mac.join().unwrap(), "the Mac must not think it arrived");
    }

    #[test]
    fn the_offer_ends_by_itself_and_when_dropped() {
        let short = offer(b"copy", Duration::from_millis(1));
        assert_eq!(settled(&short), Progress::Ended);
        let dropped = offer(b"copy", LONG);
        let code = dropped.code().to_owned();
        drop(dropped);
        assert!(fetch(&code).unwrap_err().contains("ended"));
    }

    #[test]
    fn the_iphone_can_stop_looking() {
        let stop = AtomicBool::new(true);
        let code = code(&[0; 32], 9, &[HOME]);
        assert_eq!(fetch_for(&code, &stop, LONG).err(), Some("Cancelled."));
    }

    #[test]
    fn codes_are_read_back_and_others_refused() {
        let hosts = [Ipv4Addr::new(192, 168, 1, 20), Ipv4Addr::new(10, 0, 0, 7)];
        let good = code(&[0xAB; 32], 50123, &hosts);
        let (secret, places) = read(&format!(" {good}\n")).unwrap();
        assert_eq!(secret, [0xAB; 32]);
        assert_eq!(
            places,
            hosts.map(|ip| SocketAddr::new(IpAddr::V4(ip), 50123))
        );
        for bad in [
            "",
            "https://example.org",
            "MOMONI1:",
            &good.replace("AB", "ZZ"),
            &good.replace("AB", "é"),
            &good.replace("50123", "99999"),
            &good.replace("10.0.0.7", "example.org"),
            &format!("{good}:more"),
        ] {
            let error = read(bad).unwrap_err();
            assert_eq!(
                error, "This is not a code from Momoni on your Mac.",
                "{bad}"
            );
        }
        let newer = good.replace(NAME, "MOMONI2");
        assert_eq!(read(&newer).unwrap_err(), super::super::NEWER);
    }
}
