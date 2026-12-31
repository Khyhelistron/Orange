//! "Sign in with Discord" (design/konten.md): opens Discord's page in the browser and takes the answer at an address that only exists on this PC, and only as long as that takes.
//! What comes back is worth nothing without the number kept here (PKCE); the service exchanges it, this program never sees a key of Discord.
use crate::{
    app::{app, show},
    guard, login, msg,
    store::{log, Msg},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering::SeqCst},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// These are entered at Discord; the second and third are for when something else sits on the first.
const PORTS: [u16; 3] = [47821, 47822, 47823];
const PATIENCE: Duration = Duration::from_secs(300);
const PAGE: &str = "https://discord.com/oauth2/authorize";

/// Counts the attempts: a new one, or the button "cancel", ends the one before.
static TURN: AtomicU64 = AtomicU64::new(0);
pub fn stop() {
    TURN.fetch_add(1, SeqCst);
}

fn random() -> Result<String, Msg> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| msg!("login_discord_failed"))?;
    Ok(URL_SAFE_NO_PAD.encode(b))
}
/// What Discord gets to see of the secret number: its SHA-256, computed by the library that encrypts the connections.
fn challenge(verifier: &str) -> String {
    let suite = rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256;
    let hash = suite.tls13().expect("TLS 1.3").common.hash_provider.hash(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hash.as_ref())
}

#[derive(Debug, PartialEq)]
enum Answer {
    Code(String),
    Refused,
    /// Not Discord, or not the answer to this question.
    Other(u16),
}

/// Reads the head of a request. Nobody else gets anywhere: neither another name for this PC nor an answer without the right `state`.
fn read(head: &str, port: u16, state: &str) -> Answer {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let host = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("host")).map_or("", |(_, v)| v.trim());
    let Some(query) = target.strip_prefix("/discord?") else { return Answer::Other(404) };
    if method != "GET" || host != format!("127.0.0.1:{port}") {
        return Answer::Other(400);
    }
    let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| v);
    if get("state") != Some(state) {
        return Answer::Other(400);
    }
    match get("code") {
        Some(c) if !c.is_empty() && c.len() <= 200 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) => Answer::Code(c.into()),
        _ => Answer::Refused,
    }
}

fn page(text: &str) -> String {
    let body = format!(
        "<!doctype html><meta charset=utf-8><meta name=color-scheme content=\"light dark\"><title>Orange</title><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font:600 26px/1.4 'Segoe UI',system-ui,sans-serif;text-align:center}}p{{max-width:22em;padding:0 1.5em}}</style><p>{text}</p>"
    );
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}", body.len())
}

fn serve(mut c: TcpStream, port: u16, state: &str, text: &str, tell: mpsc::Sender<Answer>) {
    let _ = c.set_nonblocking(false);
    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = c.set_write_timeout(Some(Duration::from_secs(5)));
    let (mut head, mut part) = (vec![], [0u8; 2048]);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match c.read(&mut part) {
            Ok(n) if n > 0 && head.len() < 16384 => head.extend_from_slice(&part[..n]),
            _ => return, // browsers open connections ahead and never use them
        }
    }
    let a = read(&String::from_utf8_lossy(&head), port, state);
    let _ = c.write_all(match a { Answer::Other(s) => format!("HTTP/1.1 {s} \r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), _ => page(text) }.as_bytes());
    if !matches!(a, Answer::Other(_)) {
        let _ = tell.send(a);
    }
}

/// Waits until the browser comes back. None: it took too long or was called off.
fn wait(l: &TcpListener, port: u16, state: &str, text: &str, patience: Duration, on: impl Fn() -> bool) -> Option<Answer> {
    let (tell, told) = mpsc::channel();
    let end = Instant::now() + patience;
    let _ = l.set_nonblocking(true);
    while on() && Instant::now() < end {
        if let Ok((c, from)) = l.accept() {
            if from.ip().is_loopback() {
                // nobody waits for these: a connection the browser never uses ends by itself
                let (state, text, tell) = (state.to_string(), text.to_string(), tell.clone());
                thread::spawn(move || serve(c, port, &state, &text, tell));
            }
            continue;
        }
        if let Ok(a) = told.recv_timeout(Duration::from_millis(100)) {
            return Some(a);
        }
    }
    None
}

/// What proves the Discord account to the service: Discord's code, the secret number and the address it came to. None: called off, here or there.
pub fn run() -> Result<Option<Value>, Msg> {
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    let on = || TURN.load(SeqCst) == turn;
    let id = login::discord_id().ok_or_else(|| msg!("login_discord_off"))?;
    // the attempt before may need a moment to let go of its address
    let (l, port) = PORTS.iter().find_map(|p| Some((TcpListener::bind((Ipv4Addr::LOCALHOST, *p)).ok()?, *p))).ok_or_else(|| msg!("login_discord_failed"))?;
    let (state, verifier, redirect) = (random()?, random()?, format!("http://127.0.0.1:{port}/discord"));
    let query = format!("?client_id={id}&response_type=code&scope=identify&redirect_uri=http%3A%2F%2F127.0.0.1%3A{port}%2Fdiscord&state={state}&code_challenge={}&code_challenge_method=S256", challenge(&verifier));
    open(&query);
    let a = wait(&l, port, &state, &app().tr(&msg!("login_discord_close")), PATIENCE, on);
    drop(l);
    match a {
        Some(Answer::Code(c)) => {
            show(&app().h);
            Ok(Some(json!({"code": c, "verifier": verifier, "redirect": redirect})))
        }
        None if on() => Err(msg!("login_discord_late")),
        _ => Ok(None),
    }
}

fn open(query: &str) {
    // tests never open a browser: their stand-in is asked directly and sends the answer here itself
    if let Some(at) = std::env::var("ORANGE_DISCORD_LOGIN").ok().filter(|_| cfg!(debug_assertions)) {
        let url = format!("{at}{}", if at.contains('?') { query.replacen('?', "&", 1) } else { query.into() });
        thread::spawn(move || if let Err(e) = ureq::get(&url).call() { log("login", &format!("Attrappe: {e}")) });
        return;
    }
    let _ = std::process::Command::new(guard::system("rundll32.exe")).args(["url.dll,FileProtocolHandler", &format!("{PAGE}{query}")]).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(target: &str, host: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nAccept: */*\r\nHost: {host}\r\n\r\n")
    }

    #[test]
    fn the_challenge_is_the_one_from_the_standard() {
        // RFC 7636, appendix B
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let (a, b) = (random().unwrap(), random().unwrap());
        assert!(a.len() == 43 && a != b);
    }

    #[test]
    fn only_the_answer_to_this_question_counts() {
        let at = |target: &str| read(&head(target, "127.0.0.1:47821"), 47821, "S1");
        assert_eq!(at("/discord?code=ab.C-_1&state=S1"), Answer::Code("ab.C-_1".into()));
        assert_eq!(at("/discord?error=access_denied&state=S1"), Answer::Refused);
        assert_eq!(at("/discord?code=a%22b&state=S1"), Answer::Refused);
        for bad in ["/discord?code=abc&state=S2", "/discord?code=abc", "/discord?code=abc&state="] {
            assert_eq!(at(bad), Answer::Other(400), "{bad}");
        }
        for bad in ["/favicon.ico", "/", "/discord", "/discordx?code=a&state=S1"] {
            assert_eq!(at(bad), Answer::Other(404), "{bad}");
        }
        for host in ["localhost:47821", "evil.example:47821", "127.0.0.1:47822", ""] {
            assert_eq!(read(&head("/discord?code=abc&state=S1", host), 47821, "S1"), Answer::Other(400), "{host}");
        }
        assert_eq!(read(&head("/discord?code=abc&state=S1", "127.0.0.1:47821").replace("GET", "POST"), 47821, "S1"), Answer::Other(400));
        assert_eq!(read("", 47821, "S1"), Answer::Other(404));
    }

    #[test]
    fn it_answers_the_browser_and_can_be_called_off() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let ask = move |target: &str| {
            let mut c = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            c.write_all(head(target, &format!("127.0.0.1:{port}")).as_bytes()).unwrap();
            let mut t = String::new();
            let _ = c.read_to_string(&mut t);
            t
        };
        let browser = thread::spawn(move || {
            let unused = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap(); // opened ahead, says nothing
            ([ask("/discord?code=x&state=falsch"), ask("/favicon.ico"), ask("/discord?code=x&state=S1")], unused)
        });
        let begun = Instant::now();
        assert_eq!(wait(&l, port, "S1", "Fertig.", Duration::from_secs(20), || true), Some(Answer::Code("x".into())));
        assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed()); // the unused one is still open
        let ([wrong, icon, right], _unused) = browser.join().unwrap();
        assert!(wrong.starts_with("HTTP/1.1 400") && icon.starts_with("HTTP/1.1 404"));
        assert!(right.starts_with("HTTP/1.1 200") && right.contains("<p>Fertig.</p>") && !right.contains("S1"));
        assert_eq!(wait(&l, port, "S1", "", Duration::from_millis(250), || true), None);
        assert_eq!(wait(&l, port, "S1", "", Duration::from_secs(20), || false), None);
    }
}
