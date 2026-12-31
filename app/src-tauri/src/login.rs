//! Signing in at the owner's service (server/README.md, design/konten.md): with an account, an invitation or the code of the day.
//! Where to find it is built into the versions that are passed on (build.rs); in the owner's own version nobody has to sign in ("required": false).
//! Only a debug version reads it from a file anmeldung.json next to the program or in the data folder, for the tests.
//! The session lies in the safe of Windows, never in a file, a backup or the log. Passwords are only passed on and then wiped.
use crate::{
    app::app,
    discord_login, msg, safe,
    store::{data_dir, log, now, Msg},
    update,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rustls::{
    pki_types::{pem::PemObject, CertificateDer, ServerName},
    RootCertStore,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    thread,
    time::{Duration, Instant},
};
use ureq::{
    http::Uri,
    tls::{Certificate, RootCerts, TlsConfig},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

const FILE: &str = "anmeldung.json";
/// Empty in the owner's version.
const BUILT_IN: &str = include_str!(concat!(env!("OUT_DIR"), "/login.json"));
/// So long the service lets an invitation run without asking. Less than that is the invitation's own end.
const GRACE: i64 = 3 * 86400;
const RENEW: i64 = 6 * 3600;
/// After a no it is asked again now and then: the owner may have extended the invitation.
const ASK_AGAIN: u64 = 15 * 60;
/// The most an answer may hold: 20 documents of 2 MB each.
const LARGEST: u64 = 48 << 20;
/// What the service may say that is worth a sentence of its own.
const SAID: &[&str] = &[
    "bad_code", "expired", "revoked", "too_many_devices", "daily_off", "bad_session", "bad_login", "totp_needed", "bad_totp", "use_account", "invite_used", "name_taken", "bad_name", "weak_password", "bad_ticket", "discord_off",
    "discord_failed", "need_password", "need_confirm",
];

// ---------------------------------------------------------------- the service
struct Server {
    agent: ureq::Agent,
    url: String,
    required: bool,
    id: String, // the end of its certificate: a session is only ever shown to the service it came from
}

/// Connects to the address in the file, while the certificate is checked for the name in it.
#[derive(Debug)]
struct At(Uri, DefaultResolver);
impl Resolver for At {
    fn resolve(&self, _: &Uri, c: &ureq::config::Config, t: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        self.1.resolve(&self.0, c, t)
    }
}

/// What can go wrong when the service is asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// The service says no: its word for it ("conflict", "bad_code") and all of that answer.
    No(String, Value),
    /// Asked too often: wait for so many seconds.
    Slow(u64),
    /// No net, no service or an answer that makes no sense; the text is for the log.
    Down(String),
    /// Nobody is signed in with an account here.
    Out,
}
impl Failure {
    pub fn msg(&self) -> Msg {
        match self {
            Failure::No(why, _) if SAID.contains(&why.as_str()) => msg!(format!("login_{why}")),
            Failure::Slow(s) => msg!("login_slow", s = s),
            Failure::Out => msg!("login_needed"),
            Failure::No(why, _) | Failure::Down(why) => {
                log("login", &format!("Dienst nicht erreichbar: {why}"));
                if why == CLOCK { msg!("login_clock") } else { msg!("login_offline") }
            }
        }
    }
}
type Reply = Result<Value, Failure>;

/// What `Failure::Down` holds when the certificate is good, but not on the day this PC believes it is.
const CLOCK: &str = "Uhr des PCs geht falsch";
/// Only the kind of failure, for the log.
fn kind(e: &ureq::Error) -> &'static str {
    use ureq::Error::*;
    let t = e.to_string();
    match e {
        _ if ["certificate not valid yet", "certificate expired", "certificate: NotValidYet", "certificate: Expired"].iter().any(|x| t.contains(x)) => CLOCK,
        _ if t.contains("certificate") => "Zertifikat",
        Timeout(_) => "Zeitgrenze",
        HostNotFound => "Name nicht gefunden",
        Io(_) | ConnectionFailed => "keine Verbindung",
        _ => "Fehler in der Verbindung",
    }
}

/// Overwrites every text in it before the memory is given back.
pub(crate) fn wipe(v: Value) {
    match v {
        Value::String(s) => wipe_bytes(s.into_bytes()),
        Value::Array(a) => a.into_iter().for_each(wipe),
        Value::Object(o) => o.into_iter().for_each(|(_, v)| wipe(v)),
        _ => {}
    }
}
fn wipe_bytes(mut b: Vec<u8>) {
    b.iter_mut().for_each(|x| *x = 0);
    std::hint::black_box(&b); // or the compiler leaves it out, as nobody reads it again
}

impl Server {
    fn read(text: &str) -> Result<Server, &'static str> {
        let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "kein JSON")?;
        let s = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let (host, name, cert) = (s("host").ok_or("host fehlt")?, s("name").ok_or("name fehlt")?, s("cert").ok_or("cert fehlt")?);
        let port = v["port"].as_u64().filter(|p| (1..=65535).contains(p)).ok_or("port fehlt")?;
        let required = v.get("required").map_or(Some(true), Value::as_bool).ok_or("required ist weder true noch false")?;
        let at: Uri = format!("https://{host}:{port}/").parse().map_err(|_| "host ist keine Adresse")?;
        if at.host() != Some(host) {
            return Err("host ist keine Adresse");
        }
        if !matches!(ServerName::try_from(name), Ok(ServerName::DnsName(_))) {
            return Err("name ist kein Servername");
        }
        let certs = CertificateDer::pem_slice_iter(cert.as_bytes()).collect::<Result<Vec<_>, _>>().map_err(|_| "cert ist kein Zertifikat")?;
        let [der] = &certs[..] else { return Err("cert ist nicht genau ein Zertifikat") };
        RootCertStore::empty().add(der.clone()).map_err(|_| "cert ist kein Zertifikat")?;
        let tls = TlsConfig::builder().root_certs(RootCerts::Specific(Arc::new(vec![Certificate::from_der(der).to_owned()]))).build();
        let config = ureq::Agent::config_builder().tls_config(tls).https_only(true).proxy(None).max_redirects(0).http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(6))).timeout_global(Some(Duration::from_secs(15))).build();
        Ok(Server {
            agent: ureq::Agent::with_parts(config, DefaultConnector::default(), At(at, DefaultResolver::default())),
            url: format!("https://{name}:{port}/"),
            required,
            id: STANDARD.encode(&der[der.len() - 24..]),
        })
    }

    /// One question; `path` with its version. The session goes into the header where the body may be large.
    fn ask(&self, path: &str, body: Value, bearer: Option<&str>) -> Reply {
        let text = serde_json::to_vec(&body).unwrap_or_default();
        wipe(body);
        let secs = if path.starts_with("v2/sync/") || path.starts_with("v2/share/") { 60 } else { 15 };
        let mut q = self.agent.post(format!("{}{path}", self.url)).header("content-type", "application/json");
        if let Some(b) = bearer {
            q = q.header("authorization", format!("Bearer {b}"));
        }
        let sent = q.config().timeout_global(Some(Duration::from_secs(secs))).build().send(&text[..]);
        wipe_bytes(text);
        let mut r = sent.map_err(|e| Failure::Down(kind(&e).into()))?;
        let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(60u64);
        let v: Value = r.body_mut().with_config().limit(LARGEST).read_json().unwrap_or(Value::Null);
        match r.status().as_u16() {
            200 if v.is_object() => Ok(v),
            429 => Err(Failure::Slow(wait.clamp(1, 3600))),
            400..=499 if v["error"].is_string() => Err(Failure::No(v["error"].as_str().unwrap_or("").into(), v)),
            s => Err(Failure::Down(format!("Antwort {s}"))),
        }
    }
}

struct Grant {
    kind: String,
    until: i64,
    time: i64,
}
impl Grant {
    fn of(v: &Value) -> Option<Grant> {
        Some(Grant { kind: v["kind"].as_str()?.into(), until: v["valid_until"].as_i64()?, time: v["server_time"].as_i64()? })
    }
}

// ---------------------------------------------------------------- what is known
/// What lies in the safe.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    device: String, // made up once, stays when signed out: signing in again does not take another place
    session: String,
    server: String,
    kind: String,
    until: i64, // in the time of the service, like `seen`
    end: bool,  // `until` is the real end, not just how long it goes without asking
    no: String, // the service has said no: expired, revoked, daily_off
    name: String,    // of the account
    minimum: String, // older versions than this one no longer play
    seen: i64,  // the time when this was stored ...
    wall: i64,  // ... and what the clock of this PC said then
}

struct State {
    saved: Saved,
    time: (i64, Instant), // the time of the service at that moment; goes on by itself, whatever happens to the clock of this PC
    busy: bool,
    wait: Option<Instant>,
    next: Instant,
    stored: Instant,
    fails: u32,
    offline: bool,
    clock: bool, // that is because the clock of this PC is wrong
    turn: u64, // counts codes and sign-outs: an answer about the session before is ignored
    info: Info,
    ask_info: Option<Instant>, // None: nobody wants to know
}

/// What the service says about itself.
#[derive(Default, Debug, PartialEq)]
struct Info {
    old_service: bool, // it does not know accounts yet
    discord: String,   // Orange's number there, empty: not set up
    latest: String,
}
/// Is version `a` older than `b`? What is no version is never newer.
pub(crate) fn older(a: &str, b: &str) -> bool {
    let n = |s: &str| -> Option<Vec<u32>> { let v: Vec<u32> = s.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?; (v.len() == 3).then_some(v) };
    matches!((n(a), n(b)), (Some(a), Some(b)) if a < b)
}
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn after(secs: u64) -> Instant {
    Instant::now() + Duration::from_secs(secs)
}

impl State {
    fn new(saved: Saved, wall: i64) -> State {
        // a clock that was turned back gives no time away
        let time = saved.seen + (wall - saved.wall).max(0);
        let mut s = State { saved, time: (time, Instant::now()), busy: false, wait: None, next: Instant::now(), stored: Instant::now(), fails: 0, offline: false, clock: false, turn: 0, info: Info::default(), ask_info: None };
        s.busy = !s.saved.session.is_empty() && !s.ok(); // one look before the page asks for a code
        s
    }
    fn time(&self) -> i64 {
        self.time.0 + self.time.1.elapsed().as_secs() as i64
    }
    fn ok(&self) -> bool {
        !self.saved.session.is_empty() && self.saved.no.is_empty() && self.time() < self.saved.until
    }
    fn account(&self) -> bool {
        self.ok() && self.saved.kind == "account"
    }
    fn old(&self) -> bool {
        older(VERSION, &self.saved.minimum)
    }
    fn wait(&self) -> u64 {
        self.wait.map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64)
    }
    fn granted(&mut self, g: Grant) {
        let left = g.until - g.time;
        (self.saved.end, self.saved.kind, self.saved.until) = (g.kind == "daily" || left < GRACE, g.kind, g.until);
        self.saved.no.clear();
        self.time = (g.time, Instant::now());
        (self.wait, self.fails, self.offline, self.clock) = (None, 0, false, false);
        // once more just before the end: an extended invitation then goes on without a gap
        self.next = after(RENEW.min(if left > 120 { left - 60 } else { left + 2 }).max(2) as u64);
    }
    /// The answer to "is this still good?". True when something has to be stored.
    fn renewed(&mut self, r: Reply) -> bool {
        self.busy = false;
        match r {
            Ok(v) if Grant::of(&v).is_some() => {
                self.granted(Grant::of(&v).unwrap());
                return true;
            }
            Err(Failure::No(why, _)) if ["expired", "revoked", "daily_off"].contains(&why.as_str()) => {
                (self.saved.no, self.offline, self.fails, self.next) = (why, false, 0, after(ASK_AGAIN));
                return true;
            }
            Err(Failure::No(why, _)) if why == "bad_session" => {
                (self.saved.session, self.saved.no, self.offline) = (String::new(), why, false);
                return true;
            }
            Err(Failure::Slow(s)) => self.next = after(s),
            r => {
                let clock = matches!(&r, Err(Failure::Down(why)) if why == CLOCK);
                if !self.offline {
                    log("login", &format!("Dienst nicht erreichbar: {}", match r { Err(Failure::No(why, _) | Failure::Down(why)) => why, _ => "unklare Antwort".into() }));
                }
                self.offline = true;
                self.clock = clock;
                // shut out, somebody may be sitting in front of the page
                self.next = after(if self.ok() { 30 << self.fails.min(5) } else { 15 });
                self.fails += 1;
            }
        }
        false
    }
    /// Why nobody is signed in any more.
    fn say(&self) -> Option<Msg> {
        let s = &self.saved;
        let ended = |why: &str| Some(msg!(format!("login_{}{why}", if s.kind == "account" && ["expired", "revoked"].contains(&why) { "ac_" } else { "" })));
        if self.ok() || self.busy {
            None
        } else if !s.no.is_empty() {
            ended(&s.no)
        } else if self.clock {
            Some(msg!("login_clock"))
        } else if s.session.is_empty() {
            None
        } else {
            ended(if s.end { "expired" } else { "offline" })
        }
    }
    fn view(&self, required: bool) -> Value {
        let (s, i, ok) = (&self.saved, &self.info, self.ok());
        json!({
            "on": true, "required": required, "ok": ok, "kind": s.kind, "name": s.name, "valid_until": (ok && s.end).then_some(s.until), "offline_until": (ok && self.offline).then_some(s.until),
            "busy": self.busy, "wait": self.wait(), "say": self.say(), "accounts": !i.old_service, "discord": !i.discord.is_empty(), "latest": older(VERSION, &i.latest).then_some(&i.latest), "old": self.old()
        })
    }
    /// The answer to signing in. Comes back without the session; next to it stands one to give back: the one before, or this one if somebody has signed out meanwhile.
    fn entered(&mut self, turn: u64, server: &str, r: Reply) -> (Reply, String) {
        let now = self.turn == turn;
        self.busy &= !now;
        let mut v = match r {
            Ok(v) => v,
            Err(e) => {
                if let Failure::Slow(n) = e {
                    self.wait = Some(after(n));
                }
                return (Err(e), String::new());
            }
        };
        let session = if let Value::String(s) = v["session"].take() { s } else { String::new() };
        if !now {
            return (Err(Failure::Out), session);
        }
        match Grant::of(&v) {
            Some(g) if !session.is_empty() => {
                let old = std::mem::replace(&mut self.saved.session, session);
                (self.saved.server, self.saved.name) = (server.into(), v["username"].as_str().unwrap_or("").into());
                self.granted(g);
                self.ask_info.get_or_insert_with(Instant::now);
                (Ok(v), if old == self.saved.session { String::new() } else { old })
            }
            _ if v["ticket"].is_string() => (Ok(v), String::new()),
            _ => (Err(Failure::Down("Antwort ohne Sitzung".into())), String::new()),
        }
    }
    fn told(&mut self, r: Reply) {
        let (text, version) = (|v: &Value| v.as_str().unwrap_or("").to_string(), |v: &Value| v.as_str().filter(|s| older("0.0.0", s)).unwrap_or("").to_string());
        self.clock = matches!(&r, Err(Failure::Down(why)) if why == CLOCK);
        self.ask_info = Some(after(match r {
            Ok(v) => {
                // it becomes a part of an address
                let discord = Some(text(&v["discord"])).filter(|d| d.bytes().all(|b| b.is_ascii_digit())).unwrap_or_default();
                self.info = Info { old_service: false, discord, latest: version(&v["latest"]) };
                let minimum = version(&v["minimum"]);
                if minimum != self.saved.minimum {
                    self.saved.minimum = minimum;
                    self.store();
                }
                RENEW as u64
            }
            Err(Failure::No(..)) => {
                self.info.old_service = true;
                RENEW as u64
            }
            Err(Failure::Slow(s)) => s,
            Err(_) => if self.clock { 15 } else { 60 },
        }));
    }
    fn store(&mut self) {
        (self.saved.seen, self.saved.wall, self.stored) = (self.time(), now() as i64, Instant::now());
        if !safe::put(&entry(), &serde_json::to_string(&self.saved).unwrap_or_default()) {
            log("login", "Windows hat die Anmeldung nicht gespeichert");
        }
    }
}

fn entry() -> String {
    safe::name("Anmeldung", &data_dir())
}

struct Login {
    server: Result<Server, ()>, // Err: what says where it is cannot be used
    st: Mutex<State>,
}
impl Login {
    fn st(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// A built-in service that cannot be used lets nobody in.
    fn required(&self) -> bool {
        self.server.as_ref().map_or(true, |s| s.required)
    }
}

/// None: nobody has to sign in.
static LOGIN: OnceLock<Option<Login>> = OnceLock::new();
fn login() -> Option<&'static Login> {
    LOGIN.get()?.as_ref()
}

/// What is built in always wins: no file can switch it off or lead somewhere else.
fn find(built_in: &str, dirs: &[PathBuf]) -> Option<Result<Server, &'static str>> {
    if !built_in.is_empty() {
        return Some(Server::read(built_in));
    }
    dirs.iter().find_map(|d| match fs::read(d.join(FILE)) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => Some(Err("nicht lesbar")),
        Ok(b) => Some(String::from_utf8(b).map_err(|_| "kein UTF-8").and_then(|t| Server::read(&t))),
    })
}

/// Before anything else starts.
pub fn init() {
    LOGIN.get_or_init(|| {
        let exe = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
        let dirs: Vec<PathBuf> = if cfg!(debug_assertions) { exe.into_iter().chain([data_dir()]).collect() } else { vec![] };
        let server = find(BUILT_IN, &dirs)?.map_err(|why| log("login", &format!("FEHLER: {FILE} ist unbrauchbar ({why}), niemand kann sich anmelden")));
        let mut saved: Saved = safe::get(&entry()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if server.as_ref().map_or(true, |s| s.id != saved.server) {
            saved = Saved { device: saved.device, ..Saved::default() };
        }
        let mut st = State::new(saved, now() as i64);
        // the owner's version stays quiet until somebody wants to sign in
        st.ask_info = server.as_ref().is_ok_and(|s| s.required || !st.saved.session.is_empty()).then(Instant::now);
        log("login", if server.is_err() { "Anmeldung defekt" } else if st.ok() { "angemeldet" } else { "nicht angemeldet" });
        Some(Login { server, st: Mutex::new(st) })
    });
}

/// May the bot play? Every start asks here.
pub fn check() -> Result<(), Msg> {
    if update::swapping() {
        return Err(msg!("upd_new"));
    }
    let Some(l) = login().filter(|l| l.required()) else { return Ok(()) };
    let s = l.st();
    if !s.ok() { Err(msg!("login_needed")) } else if s.old() { Err(update::too_old()) } else { Ok(()) }
}

pub fn view() -> Value {
    match login() {
        None => json!({"on": false, "ok": true}),
        Some(l) => {
            let mut v = l.st().view(l.required());
            if l.server.is_err() {
                (v["busy"], v["say"]) = (json!(false), json!(msg!("login_broken")));
            }
            v
        }
    }
}

/// Keeps the session fresh and ends the bot when it is over. `begun`: the first setup has started already.
pub fn serve(mut begun: bool) {
    let Some(l @ Login { server: Ok(server), .. }) = login() else { return };
    let lock = || l.st();
    thread::spawn(move || {
        let mut was = lock().ok();
        loop {
            let due = { let s = lock(); (!s.saved.session.is_empty() && Instant::now() >= s.next).then(|| (s.turn, s.saved.session.clone())) };
            if let Some((turn, session)) = due {
                let r = server.ask("v1/renew", json!({ "session": session }), None);
                let mut s = lock();
                if s.turn == turn {
                    let (said, away) = (s.saved.no.clone(), s.offline);
                    if s.renewed(r) {
                        s.store();
                    }
                    if !s.saved.no.is_empty() && s.saved.no != said {
                        log("login", &format!("abgelehnt: {}", s.saved.no));
                    } else if away && !s.offline {
                        log("login", "Dienst wieder erreichbar");
                    }
                    drop(s);
                    app().changed();
                }
            }
            let due = { let s = lock(); s.ask_info.is_some_and(|t| Instant::now() >= t) };
            if due {
                let r = server.ask("v2/info", json!({ "version": VERSION }), None);
                lock().told(r);
                app().changed();
            }
            let ok = {
                let mut s = lock();
                let ok = s.ok();
                // the time that has passed is kept too: quitting and turning the clock back does not bring it back
                if (ok && s.stored.elapsed().as_secs() >= 60) || (was && !ok) {
                    s.store();
                }
                ok
            };
            if ok != was {
                was = ok;
                log("login", if ok { "angemeldet" } else { "nicht mehr angemeldet" });
                app().changed();
            }
            if ok && !std::mem::replace(&mut begun, true) {
                app().first_setup();
            }
            if !ok && server.required {
                for b in app().bots() {
                    let want = b.st().want;
                    if want {
                        b.finish("fin_login", false); // a running match is played to its end
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

// ---------------------------------------------------------------- for the other modules (design/konten-app.md)
/// Asks something about the account that is signed in here, `path` without "v2/". Waits for the net.
pub fn ask(path: &str, body: Value) -> Result<Value, Failure> {
    send(path, body, false)
}
/// The same for up to 3 MB: sync/put and share/put.
pub fn ask_big(path: &str, body: Value) -> Result<Value, Failure> {
    send(path, body, true)
}
fn send(path: &str, mut body: Value, big: bool) -> Result<Value, Failure> {
    let Some(l @ Login { server: Ok(server), .. }) = login() else { return Err(Failure::Out) };
    // a report may also come from somebody who has an invitation and no account
    let session = { let s = l.st(); if s.account() || (path == "report" && s.ok() && s.saved.kind == "invite") { s.saved.session.clone() } else { return Err(Failure::Out) } };
    if !big {
        body["session"] = json!(session);
    }
    let r = server.ask(&format!("v2/{path}"), body, big.then_some(&session));
    if matches!(&r, Err(Failure::No(why, _)) if ["bad_session", "expired", "revoked"].contains(&why.as_str())) {
        l.st().next = Instant::now(); // `serve` asks what is wrong and draws the consequences
    }
    r
}
pub fn signed_in_account() -> bool {
    login().is_some_and(|l| l.st().account())
}
/// Another name is another account.
pub fn account_name() -> Option<String> {
    let s = login()?.st();
    s.account().then(|| s.saved.name.clone())
}

// ---------------------------------------------------------------- new versions (update.rs)
/// A version for others: the service is built in and nobody gets in without it.
pub(crate) fn passed_on() -> bool {
    login().is_some_and(|l| l.server.is_ok() && l.required())
}
pub(crate) fn latest() -> Option<String> {
    Some(login()?.st().info.latest.clone()).filter(|l| !l.is_empty())
}
/// With an account or an invitation; the code of the day is for guests.
pub(crate) fn invited() -> bool {
    login().is_some_and(|l| { let s = l.st(); s.ok() && s.saved.kind != "daily" })
}
fn invitation() -> Result<(&'static Server, String), Failure> {
    let Some(l @ Login { server: Ok(server), .. }) = login() else { return Err(Failure::Out) };
    if invited() { Ok((server, l.st().saved.session.clone())) } else { Err(Failure::Out) }
}
pub(crate) fn ask_update() -> Result<Value, Failure> {
    let (server, session) = invitation()?;
    server.ask("v2/update", json!({ "session": session }), None)
}

/// The most a model may weigh when it comes from the service.
const MODEL_MAX: u64 = 512 << 20;
/// Something large, as bytes, for the signed-in account (models.rs). The session goes in the header.
pub fn fetch(path: &str, mut body: Value) -> Result<Vec<u8>, Failure> {
    let Some(l @ Login { server: Ok(server), .. }) = login() else { return Err(Failure::Out) };
    let session = { let s = l.st(); if s.account() { s.saved.session.clone() } else { return Err(Failure::Out) } };
    body["session"] = json!(session); // gewöhnliche v2-Anfragen tragen die Sitzung im Körper
    let text = serde_json::to_vec(&body).unwrap_or_default();
    wipe(body);
    let q = server.agent.post(format!("{}v2/{path}", server.url)).header("content-type", "application/json");
    let sent = q.config().timeout_global(Some(Duration::from_secs(5 * 60))).build().send(&text[..]);
    wipe_bytes(text);
    let mut r = sent.map_err(|e| Failure::Down(kind(&e).into()))?;
    match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(MODEL_MAX).read_to_vec().map_err(|e| Failure::Down(e.to_string())),
        429 => Err(Failure::Slow(r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(60))),
        s => {
            let v: Value = r.body_mut().with_config().limit(4096).read_json().unwrap_or(Value::Null);
            let why = v["error"].as_str().unwrap_or("");
            if ["bad_session", "expired", "revoked"].contains(&why) {
                l.st().next = Instant::now(); // `serve` asks what is wrong and draws the consequences
            }
            Err(if why.is_empty() { Failure::Down(format!("Antwort {s}")) } else { Failure::No(why.into(), Value::Null) })
        }
    }
}
/// The program itself, bit by bit. Whether it is the right one is not said here.
pub(crate) fn load_update() -> Result<impl std::io::Read, Failure> {
    let (server, session) = invitation()?;
    let q = server.agent.post(format!("{}v2/update/file", server.url)).header("content-type", "application/json").header("authorization", format!("Bearer {session}"));
    let mut r = q.config().timeout_global(Some(Duration::from_secs(15 * 60))).build().send(&b"{}"[..]).map_err(|e| Failure::Down(e.to_string()))?;
    match r.status().as_u16() {
        200 => Ok(r.into_body().into_reader()),
        429 => Err(Failure::Slow(r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(60))),
        _ => {
            let v: Value = r.body_mut().with_config().limit(4096).read_json().unwrap_or(Value::Null);
            Err(v["error"].as_str().map_or(Failure::Down("Antwort ohne Datei".into()), |w| Failure::No(w.into(), Value::Null)))
        }
    }
}

// ---------------------------------------------------------------- signing in
/// After Discord: stands for the Discord account until the invitation or the second factor is there. Never leaves this side.
static TICKET: Mutex<String> = Mutex::new(String::new());
fn ticket() -> MutexGuard<'static, String> {
    TICKET.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every way in: asks the service and keeps the session it gives. The answer comes back without it.
fn enter(path: &str, mut body: Value) -> Result<Value, Failure> {
    let Some(l @ Login { server: Ok(server), .. }) = login() else { return Err(Failure::Out) };
    let turn = {
        let mut s = l.st();
        if s.busy || s.wait() > 0 {
            wipe(body);
            return Err(Failure::Slow(s.wait().max(1)));
        }
        if s.saved.device.is_empty() {
            s.saved.device = format!("PC-{:016X}", getrandom::u64().unwrap_or(now().to_bits()));
        }
        s.busy = true;
        s.turn += 1;
        body["device"] = json!(s.saved.device);
        s.turn
    };
    app().changed();
    let r = server.ask(path, body, None);
    let mut s = l.st();
    let before = s.saved.session.clone();
    let (r, back) = s.entered(turn, &server.id, r);
    if s.saved.session != before {
        s.store();
    }
    drop(s);
    app().changed();
    if !back.is_empty() {
        leave(server, back);
    }
    r
}

/// The code from Discord's page, for signing in. What is missing afterwards, for the page: "invite" or "totp".
fn enter_discord(body: Value) -> Result<Value, Failure> {
    let (v, need) = match enter("v2/discord/login", body) {
        Ok(v) if v["ticket"].is_string() => (v, "invite"),
        Err(Failure::No(why, v)) if why == "totp_needed" && v["ticket"].is_string() => (v, "totp"),
        r => return r,
    };
    *ticket() = v["ticket"].as_str().unwrap_or("").into();
    Ok(json!({"need": need, "name": v["name"]}))
}
/// Orange's number at Discord, as long as that way in is open.
pub(crate) fn discord_id() -> Option<String> {
    Some(login()?.st().info.discord.clone()).filter(|d| !d.is_empty())
}

// ---------------------------------------------------------------- calls from the window
/// The page for signing in has been opened: what does the service offer?
#[tauri::command(async)]
pub fn login_look() {
    if let Some(l) = login() {
        l.st().ask_info.get_or_insert_with(Instant::now);
    }
}

/// "redeem", "login", "register", "recover" or "totp" (the second factor after Discord). The answer holds the recovery code, if there is a new one.
#[tauri::command(async)]
pub fn login_enter(what: String, mut args: Value) -> Result<Value, Msg> {
    for k in ["code", "recovery"] {
        if let Some(s) = args[k].as_str() {
            args[k] = json!(s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect::<String>());
        }
    }
    let r = match what.as_str() {
        "redeem" if args["code"].as_str().is_none_or(|c| c.len() < 12) => return Err(msg!("login_bad_code")),
        "redeem" => enter("v1/redeem", args),
        "login" | "recover" => enter(&format!("v2/{what}"), args),
        "register" => {
            if args["password"].is_null() {
                args["ticket"] = json!(*ticket());
            }
            // whoever is in with an invitation already does not type it again
            if args["code"].is_null() {
                args["session"] = json!(login().map(|l| l.st().saved.session.clone()));
            }
            enter("v2/register", args)
        }
        "totp" => enter("v2/discord/login", json!({"ticket": *ticket(), "totp": args["totp"]})),
        _ => return Err(msg!("login_offline")),
    };
    match r {
        Ok(v) => {
            ticket().clear();
            Ok(json!({"recovery": v["recovery"]}))
        }
        Err(e) => {
            // a wrong second factor may come with a new ticket
            if let Failure::No(_, v) = &e {
                if let Some(t) = v["ticket"].as_str().filter(|_| what == "totp") {
                    *ticket() = t.into();
                }
            }
            let ended = matches!(&e, Failure::No(why, _) if what == "login" && ["expired", "revoked", "too_many_devices"].contains(&why.as_str()));
            let m = e.msg();
            Err(if ended { Msg { k: m.k.replacen("login_", "login_ac_", 1), a: m.a } } else { m })
        }
    }
}

/// Signs in with Discord: opens it in the browser and waits for the answer. `{"stopped": true}`: it was called off.
#[tauri::command]
pub async fn login_discord() -> Result<Value, Msg> {
    in_background(|| {
        let Some(proof) = discord_login::run()? else { return Ok(json!({"stopped": true})) };
        let v = enter_discord(proof).map_err(|e| e.msg())?;
        Ok(json!({"need": v["need"], "name": v["name"]}))
    }).await
}
/// Something about the account that goes through Discord: linking it, or, for an account without a password, the proof that its owner is sitting here.
#[tauri::command]
pub async fn account_discord(what: String, mut args: Value) -> Result<Value, Msg> {
    in_background(move || {
        if !["discord/link", "password", "delete", "totp/start", "totp/off", "recovery"].contains(&what.as_str()) {
            wipe(args);
            return Err(msg!("login_offline"));
        }
        let proof = match discord_login::run() {
            Ok(Some(p)) if what == "discord/link" => Ok(p),
            // good for one thing, and only for a few minutes
            Ok(Some(p)) => ask("discord/confirm", p).map(|v| json!({"ticket": v["ticket"]})).map_err(|e| if matches!(&e, Failure::No(why, _) if why == "bad_login") { msg!("login_discord_failed") } else { e.msg() }),
            r => {
                wipe(args);
                return r.map(|_| json!({"stopped": true}));
            }
        };
        match proof {
            Ok(Value::Object(p)) => {
                p.into_iter().for_each(|(k, v)| args[k.as_str()] = v);
                account(&what, args)
            }
            r => {
                wipe(args);
                r
            }
        }
    }).await
}
async fn in_background(f: impl FnOnce() -> Result<Value, Msg> + Send + 'static) -> Result<Value, Msg> {
    tauri::async_runtime::spawn_blocking(f).await.unwrap_or_else(|_| Err(msg!("login_discord_failed")))
}
#[tauri::command]
pub fn login_discord_stop() {
    discord_login::stop();
}

/// Everything the page about the account can do.
#[tauri::command(async)]
pub fn account_do(what: String, args: Value) -> Result<Value, Msg> {
    if !["account", "password", "devices/remove", "discord/unlink", "totp/start", "totp/on", "totp/off", "recovery", "delete"].contains(&what.as_str()) {
        return Err(msg!("login_offline"));
    }
    account(&what, args)
}
fn account(what: &str, args: Value) -> Result<Value, Msg> {
    let r = ask(what, args);
    if what == "delete" && r.is_ok() {
        sign_out();
    }
    // here "bad_login" can only be about the password
    r.map_err(|e| if matches!(&e, Failure::No(why, _) if why == "bad_login") { msg!("login_bad_password") } else { e.msg() })
}

#[tauri::command(async)]
pub fn login_out() {
    let old = sign_out();
    if let (Some(Login { server: Ok(server), .. }), false) = (login(), old.is_empty()) {
        leave(server, old);
    }
}
/// Forgets the session on this PC and returns it.
fn sign_out() -> String {
    let Some(l) = login() else { return String::new() };
    let mut s = l.st();
    s.turn += 1;
    let old = std::mem::take(&mut s.saved.session);
    s.saved = Saved { device: s.saved.device.clone(), minimum: s.saved.minimum.clone(), ..Saved::default() };
    (s.busy, s.offline) = (false, false);
    s.store();
    drop(s);
    app().changed();
    old
}

/// Gives the place of a session back. Should that fail, this PC takes the same place again next time.
fn leave(server: &'static Server, session: String) {
    thread::spawn(move || {
        for rest in [0, 10, 60] {
            thread::sleep(Duration::from_secs(rest));
            if matches!(server.ask("v1/logout", json!({ "session": session }), None), Ok(_) | Err(Failure::No(..))) {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000;
    fn yes(kind: &str, until: i64, time: i64) -> Reply {
        Ok(json!({"kind": kind, "valid_until": until, "server_time": time}))
    }
    fn signed_in(kind: &str, left: i64) -> State {
        let mut s = State::new(Saved { session: "x".into(), ..Saved::default() }, T);
        assert!(s.renewed(yes(kind, T + left, T)));
        s
    }
    fn next(s: &State) -> i64 {
        s.next.saturating_duration_since(Instant::now()).as_secs_f64().round() as i64
    }

    #[test]
    fn no_file_no_sign_in_and_a_broken_one_is_said() {
        let d = std::env::temp_dir().join(format!("orange-login-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        assert!(find("", &[d.clone(), d.join("fehlt")]).is_none());
        fs::write(d.join(FILE), "{").unwrap();
        assert_eq!(find("", &[d.join("fehlt"), d.clone()]).unwrap().err(), Some("kein JSON"));
        // what is built in counts alone: neither deleting a file nor another one helps
        for dirs in [vec![], vec![d.clone()]] {
            assert_eq!(find("{}", &dirs).unwrap().err(), Some("host fehlt"));
        }
        let _ = fs::remove_dir_all(d);
        // nothing has been read here, so nothing is asked for
        assert_eq!((check(), view()["on"].as_bool()), (Ok(()), Some(false)));
    }

    #[test]
    fn the_file_must_be_complete() {
        let why = |v: Value| Server::read(&v.to_string()).err().unwrap();
        assert_eq!(Server::read("x").err(), Some("kein JSON"));
        assert_eq!(why(json!({"port": 8443, "name": "a", "cert": "c"})), "host fehlt");
        assert_eq!(why(json!({"host": "127.0.0.1", "port": 0, "name": "a", "cert": "c"})), "port fehlt");
        assert_eq!(why(json!({"host": "a/b", "port": 1, "name": "a", "cert": "c"})), "host ist keine Adresse");
        for r in [json!("false"), json!(0), json!(null)] {
            assert_eq!(why(json!({"host": "127.0.0.1", "port": 1, "name": "a", "cert": "c", "required": r})), "required ist weder true noch false");
        }
        assert_eq!(why(json!({"host": "127.0.0.1", "port": 1, "name": "a", "cert": "c", "required": false})), "cert ist nicht genau ein Zertifikat");
        assert_eq!(why(json!({"host": "127.0.0.1", "port": 1, "name": "a b", "cert": "c"})), "name ist kein Servername");
        assert_eq!(why(json!({"host": "127.0.0.1", "port": 1, "name": "a", "cert": "c"})), "cert ist nicht genau ein Zertifikat");
        assert_eq!(why(json!({"host": "127.0.0.1", "port": 1, "name": "a", "cert": "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n"})), "cert ist kein Zertifikat");
    }

    #[test]
    fn an_invitation_runs_three_days_without_the_service() {
        let mut s = signed_in("invite", GRACE);
        assert!(s.ok() && !s.saved.end && next(&s) == RENEW);
        assert!(s.view(true)["valid_until"].is_null() && s.view(true)["offline_until"].is_null());
        for want in [30, 60, 120, 240, 480, 960, 960] {
            assert!(!s.renewed(Err(Failure::Down("Test".into()))));
            assert_eq!((s.ok(), next(&s)), (true, want));
        }
        assert_eq!(s.view(true)["offline_until"], T + GRACE);
        s.time.0 += GRACE - 1;
        assert!(s.ok());
        s.time.0 += 1;
        assert_eq!((s.ok(), s.say().unwrap().k), (false, "login_offline".into()));
        s.renewed(Err(Failure::Down("Test".into())));
        assert_eq!(next(&s), 15);
        s.renewed(yes("invite", T + 2 * GRACE, T + GRACE)); // the net is back: no new code needed
        assert!(s.ok() && s.say().is_none());
    }

    #[test]
    fn only_a_clear_no_ends_it() {
        for r in [Err(Failure::Down("Test".into())), Err(Failure::Slow(40)), Err(Failure::No("quatsch".into(), Value::Null)), Err(Failure::No("bad_code".into(), Value::Null))] {
            let mut s = signed_in("invite", GRACE);
            assert!(!s.renewed(r) && s.ok());
        }
        for why in ["expired", "revoked", "daily_off"] {
            let mut s = signed_in("invite", GRACE);
            assert!(s.renewed(Err(Failure::No(why.into(), Value::Null))) && !s.ok());
            assert_eq!((s.say().unwrap().k, s.saved.session.as_str()), (format!("login_{why}"), "x"));
            // still a no after a restart, also without the net
            let mut again = State::new(s.saved.clone(), T);
            assert!(again.busy);
            again.renewed(Err(Failure::Down("Test".into())));
            assert_eq!((again.ok(), again.say().unwrap().k), (false, format!("login_{why}")));
            assert!(s.renewed(yes("invite", T + GRACE, T)) && s.ok()); // the owner has changed his mind
        }
        let mut s = signed_in("invite", GRACE);
        assert!(s.renewed(Err(Failure::No("bad_session".into(), Value::Null))));
        assert_eq!((s.ok(), s.saved.session.as_str(), s.say().unwrap().k.as_str()), (false, "", "login_bad_session"));
    }

    #[test]
    fn the_real_end_is_shown_and_asked_about_just_before() {
        let s = signed_in("daily", 3600);
        assert_eq!((s.view(true)["valid_until"].as_i64(), next(&s)), (Some(T + 3600), 3540));
        assert_eq!(next(&signed_in("invite", 50)), 52);
        let mut s = signed_in("invite", 7200);
        s.time.0 += 7200;
        assert_eq!((s.ok(), s.say().unwrap().k), (false, "login_expired".into()));
    }

    #[test]
    fn a_clock_turned_back_gives_no_time_away() {
        let saved = Saved { session: "x".into(), until: T + 100, seen: T, wall: 5000, ..Saved::default() };
        let at = |wall| State::new(saved.clone(), wall);
        assert!(at(5099).ok() && !at(5100).ok()); // the clock of this PC may be wrong, only what has passed counts
        assert_eq!(at(1000).time(), T);
        assert!(at(5100).busy && !at(5099).busy);
    }

    #[test]
    fn a_wait_ends_by_itself() {
        let mut s = State::new(Saved::default(), T);
        s.wait = Some(after(30));
        assert_eq!((s.wait(), s.view(true)["wait"].as_u64()), (30, Some(30)));
        s.wait = Some(Instant::now());
        assert_eq!(s.wait(), 0);
    }

    #[test]
    fn an_account_is_spoken_of_as_one() {
        let mut s = signed_in("account", GRACE);
        assert!(s.account() && !signed_in("invite", GRACE).account() && !signed_in("daily", 3600).account());
        s.renewed(Err(Failure::No("revoked".into(), Value::Null)));
        assert_eq!((s.account(), s.say().unwrap().k), (false, "login_ac_revoked".into()));
    }

    #[test]
    fn signing_out_while_signing_in_wins() {
        let answer = || Ok(json!({"session": "neu", "kind": "account", "username": "max", "valid_until": T + GRACE, "server_time": T}));
        let mut s = signed_in("invite", GRACE);
        (s.turn, s.busy) = (7, true);
        let (r, back) = s.entered(7, "S", answer());
        assert_eq!((r.unwrap()["session"].is_null(), back.as_str(), s.saved.session.as_str(), s.saved.name.as_str(), s.busy), (true, "x", "neu", "max", false));
        // signed out, and somebody signs in again already: the late answer changes nothing and its session is given back
        let mut s = State::new(Saved::default(), T);
        (s.turn, s.busy) = (9, true);
        assert_eq!(s.entered(7, "S", answer()), (Err(Failure::Out), "neu".into()));
        assert!(s.busy && !s.ok() && s.saved == Saved::default());
        // no session, but a ticket or nothing at all
        assert!(s.entered(9, "S", Ok(json!({"ticket": "t"}))).0.is_ok() && !s.busy);
        assert!(matches!(s.entered(9, "S", Ok(json!({}))), (Err(Failure::Down(_)), b) if b.is_empty()));
        assert_eq!((s.entered(9, "S", Err(Failure::Slow(30))).0, s.wait()), (Err(Failure::Slow(30)), 30));
    }

    #[test]
    fn a_wrong_clock_is_said() {
        use rustls::{CertificateError::*, Error::InvalidCertificate};
        let of = |e| kind(&ureq::Error::Io(std::io::Error::new(ErrorKind::InvalidData, InvalidCertificate(e))));
        let at = rustls::pki_types::UnixTime::since_unix_epoch;
        let (then, later) = (at(Duration::from_secs(1)), at(Duration::from_secs(2)));
        for e in [NotValidYet, Expired, NotValidYetContext { time: then, not_before: later }, ExpiredContext { time: later, not_after: then }] {
            assert_eq!(of(e.clone()), CLOCK, "{e:?}");
        }
        assert_eq!((of(UnknownIssuer), kind(&ureq::Error::HostNotFound)), ("Zertifikat", "Name nicht gefunden"));
        assert_eq!(Failure::Down(CLOCK.into()).msg().k, "login_clock");
        let clock = || Err(Failure::Down(CLOCK.into()));
        let mut s = State::new(Saved::default(), T);
        s.told(clock());
        assert_eq!(s.say().unwrap().k, "login_clock");
        s.told(Err(Failure::Down("keine Verbindung".into())));
        assert!(s.say().is_none());
        let mut s = signed_in("account", GRACE);
        s.renewed(clock());
        assert!(s.ok() && s.say().is_none()); // it goes on as long as without the net
        s.time.0 += GRACE;
        assert_eq!(s.say().unwrap().k, "login_clock");
        s.renewed(yes("account", T + 2 * GRACE, T + GRACE));
        assert!(s.ok() && !s.clock);
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(older("1.0.0", "1.0.1") && older("1.9.0", "1.10.0") && older("1.9.9", "2.0.0"));
        assert!(!older("1.0.0", "1.0.0") && !older("2.0.0", "1.9.9"));
        for odd in ["", "x", "2", "2.0", "9.9.9-beta", "9.9.9.9"] {
            assert!(!older("1.0.0", odd), "{odd}");
        }
    }

    #[test]
    fn what_the_service_says_about_itself() {
        let mut s = State::new(Saved::default(), T);
        s.saved.minimum = "9.0.0".into();
        assert!(s.old());
        s.told(Err(Failure::Down("Test".into()))); // no net does not make it younger
        assert!(s.old() && !s.info.old_service);
        s.told(Err(Failure::No("not_found".into(), Value::Null)));
        assert_eq!((s.view(true)["accounts"].as_bool(), s.view(true)["discord"].as_bool()), (Some(false), Some(false)));
    }

    #[test]
    fn words_become_sentences() {
        let table: Value = serde_json::from_str(include_str!("../../src/strings.json")).unwrap();
        for w in SAID.iter().map(|w| format!("login_{w}")).chain(["login_ac_expired", "login_ac_revoked", "login_ac_too_many_devices", "login_bad_password"].map(String::from)) {
            assert!(table[&w].is_array(), "{w}");
        }
        assert_eq!(Failure::No("bad_totp".into(), Value::Null).msg().k, "login_bad_totp");
        assert_eq!(Failure::No("../x".into(), Value::Null).msg().k, "login_offline");
        assert_eq!((ask("sync/list", json!({})), signed_in_account(), account_name()), (Err(Failure::Out), false, None));
    }

    #[test]
    fn what_is_stored_comes_back() {
        let s = Saved { device: "PC-Ä".into(), session: "a".repeat(43), server: "b".repeat(32), kind: "invite".into(), until: T, end: true, no: "daily_off".into(), name: "n".repeat(20), minimum: "10.10.10".into(), seen: T, wall: T };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.len() < 2000); // Windows takes 2560 bytes
        assert_eq!(serde_json::from_str::<Saved>(&text).unwrap(), s);
        assert_eq!(serde_json::from_str::<Saved>("{}").unwrap(), Saved::default()); // from an older version
    }
}
