//! New versions, over the owner's service (server/updates.py) and signed on the owner's PC (test/update.py).
//! Only that signature counts: whoever takes over the service can hold an update back, but not pass off a program of their own.
//! The new program gets its place only while no bot is on. Next to the program lie, for a moment: Orange.neu.teil (still loading), Orange.neu.exe (checked),
//! Orange.alt.exe (the one before, until the new one has drawn its window) and Orange.update.json (what is going on).
use crate::{
    app::{app, free_gb},
    login::{self, Failure},
    msg, safe,
    store::{data_dir, log, write, Msg},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{
    digest,
    signature::{UnparsedPublicKey, ED25519},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};

/// The owner's public keys, 64 hex digits each: the one for every day, and the spare one, whose secret half lies only in the owner's backup.
/// What the spare one signs may lock the other for good, should that be stolen.
const KEYS: &str = include_str!("../update.pub");
const FIRST_LINE: &str = "Orange-Update 1";
/// The version that is passed on. The owner's own is built by the owner.
const KIND: &str = "weitergabe";
const LARGEST: u64 = 200 << 20;
/// The first word on the command line of a program that was started by the one before; then the number of its process.
const AFTER: &str = "--nach-update";

// ---------------------------------------------------------------- what may come in
#[derive(Debug, Clone, PartialEq)]
struct Offer {
    version: String,
    size: u64,
    hash: Vec<u8>,
}

fn hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}
type Keys = [Vec<u8>; 2];
fn keys_in(s: &str) -> Option<Keys> {
    let k: Vec<Vec<u8>> = s.split_whitespace().take(2).map(hex).collect::<Option<_>>()?;
    k.try_into().ok().filter(|k: &Keys| k.iter().all(|k| k.len() == 32) && k[0] != k[1])
}
fn keys() -> Option<Keys> {
    let test = std::env::var("ORANGE_UPDATE_KEYS").ok().filter(|_| cfg!(debug_assertions));
    keys_in(test.as_deref().unwrap_or(KEYS))
}
/// Which everyday key was locked. It lies in the safe of Windows, so neither a new copy of the program nor another folder forgets it.
fn lock_entry() -> String {
    safe::name("Gesperrter Update-Schlüssel", &data_dir())
}
fn text_of(key: &[u8]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

/// Which version this is. A test may write another one behind the end of a debug program.
pub fn version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let test = || {
            let all = fs::read(std::env::current_exe().ok()?).ok()?;
            let end = String::from_utf8_lossy(&all[all.len().saturating_sub(40)..]).into_owned();
            Some(end.split_once("ORANGE-TEST ")?.1.trim().to_string())
        };
        cfg!(debug_assertions).then(test).flatten().unwrap_or_else(|| env!("CARGO_PKG_VERSION").into())
    })
}

/// The signature first; nothing of a text without one is looked at. `locked`: the everyday key counts no more. `lock` is called when it is locked right now.
fn read(text: &str, signature: &[u8], keys: &Keys, locked: bool, mine: &str, lock: &mut dyn FnMut()) -> Result<Offer, &'static str> {
    let by = |k: &[u8]| UnparsedPublicKey::new(&ED25519, k).verify(text.as_bytes(), signature).is_ok();
    let spare = by(&keys[1]);
    if !spare && !by(&keys[0]) {
        return Err("Unterschrift stimmt nicht");
    }
    if !spare && locked {
        return Err("Schluessel ist gesperrt");
    }
    let l: Vec<&str> = text.split('\n').collect();
    let [FIRST_LINE, version, size, hash, date, kind, locks, ""] = l[..] else { return Err("unbekannte Beschreibung") };
    let part = |line: &str, name: &str| line.strip_prefix(name).and_then(|r| r.strip_prefix(": ")).map(str::to_string);
    let locks = match part(locks, "Sperrt").ok_or("Sperrt fehlt")?.as_str() {
        "-" => vec![],
        l => l.split(',').map(|k| hex(k).filter(|k| k.len() == 32)).collect::<Option<Vec<_>>>().ok_or("Sperrt fehlt")?,
    };
    if !locks.is_empty() && !spare {
        return Err("darf nicht sperren");
    }
    // counts whatever else is in the text, even if there is nothing new to be had
    if !locked && locks.contains(&keys[0]) {
        lock();
    }
    if part(kind, "Art").ok_or("Art fehlt")? != KIND {
        return Err("andere Art");
    }
    part(date, "Datum").ok_or("Datum fehlt")?;
    let version = part(version, "Version").ok_or("Version fehlt")?;
    if !login::older(mine, &version) {
        return Err("nicht neuer");
    }
    let size = part(size, "Groesse").and_then(|s| s.parse().ok()).filter(|s| (1..=LARGEST).contains(s)).ok_or("Groesse fehlt")?;
    let hash = part(hash, "SHA-256").and_then(|s| hex(&s)).filter(|h| h.len() == 32).ok_or("SHA-256 fehlt")?;
    Ok(Offer { version, size, hash })
}

#[derive(Debug, PartialEq)]
enum Wrong {
    Net(String),
    Space,
    Folder(String), // Windows does not let us change something next to the program
    File(&'static str),
    Start(String), // that version did not run
    Said(Msg),     // the service has its own words
}
impl Wrong {
    fn of(e: io::Error) -> Wrong {
        if e.kind() == io::ErrorKind::StorageFull { Wrong::Space } else { Wrong::Folder(e.to_string()) }
    }
    fn msg(self) -> Msg {
        log("update", &format!("nicht gelungen: {self:?}"));
        match self {
            Wrong::Net(_) => msg!("login_offline"),
            Wrong::Space => msg!("su_space", n = 1),
            Wrong::Folder(_) => msg!("upd_folder"),
            Wrong::File(_) => msg!("upd_bad"),
            Wrong::Start(v) => msg!("upd_back", v = v),
            Wrong::Said(m) => m,
        }
    }
}

/// Copies exactly `size` bytes; fewer or more are no update.
fn copy(from: &mut dyn Read, to: &mut dyn Write, size: u64, seen: &dyn Fn(u64)) -> Result<(), Wrong> {
    let (mut b, mut n) = (vec![0u8; 64 << 10], 0);
    loop {
        let k = match from.read(&mut b) {
            Ok(0) if n == size => return Ok(()),
            Ok(0) => return Err(Wrong::Net(format!("nach {n} von {size} Bytes zu Ende"))),
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Wrong::Net(e.to_string())),
        };
        n += k as u64;
        if n > size {
            return Err(Wrong::File("zu gross"));
        }
        to.write_all(&b[..k]).map_err(Wrong::of)?;
        seen(n);
    }
}
/// The finished file as it lies on the disk.
fn check(p: &Path, o: &Offer) -> Result<(), Wrong> {
    let mut f = File::open(p).map_err(Wrong::of)?;
    if f.metadata().map_err(Wrong::of)?.len() != o.size {
        return Err(Wrong::File("andere Groesse"));
    }
    let (mut c, mut b) = (digest::Context::new(&digest::SHA256), vec![0u8; 64 << 10]);
    loop {
        match f.read(&mut b).map_err(Wrong::of)? {
            0 => break,
            n => c.update(&b[..n]),
        }
    }
    if c.finish().as_ref() == o.hash { Ok(()) } else { Err(Wrong::File("andere Pruefsumme")) }
}
/// Whatever goes wrong here, nothing of it stays behind.
fn take(from: &mut dyn Read, o: &Offer, p: &Place, seen: &dyn Fn(u64)) -> Result<(), Wrong> {
    let r = (|| {
        let mut f = File::create(&p.part).map_err(Wrong::of)?;
        copy(from, &mut f, o.size, seen)?;
        f.sync_all().map_err(Wrong::of)?;
        drop(f);
        check(&p.part, o)?;
        mv(&p.part, &p.new).map_err(Wrong::of)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&p.part);
    }
    r
}

// ---------------------------------------------------------------- next to the program
#[derive(Debug, Clone)]
struct Place {
    exe: PathBuf,
    part: PathBuf,
    new: PathBuf,
    old: PathBuf,
    bad: PathBuf,
    note: PathBuf,
}
impl Place {
    /// Also says whether the program was started as one of the leftovers.
    fn of(this: &Path) -> (Place, bool) {
        let stem = this.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let main = [".neu", ".alt", ".defekt"].iter().find_map(|e| stem.strip_suffix(e)).unwrap_or(&stem);
        let at = |end: &str| this.with_file_name(format!("{main}{end}"));
        (Place { exe: at(".exe"), part: at(".neu.teil"), new: at(".neu.exe"), old: at(".alt.exe"), bad: at(".defekt.exe"), note: at(".update.json") }, main != stem)
    }
    fn here() -> Option<(Place, bool)> {
        std::env::current_exe().ok().map(|e| Place::of(&e))
    }
    fn note(&self) -> Note {
        fs::read(&self.note).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn put(&self, n: &Note) -> io::Result<()> {
        write(&self.note, &serde_json::to_vec(n)?)
    }
    fn tidy(&self) {
        for f in [&self.note, &self.part, &self.new, &self.old, &self.bad] {
            let _ = fs::remove_file(f);
        }
    }
}
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    to: String,     // this version is being put in
    starts: u32,    // so often it has begun
    failed: String, // this one did not run and was taken back
}

/// A virus scanner may hold a new file for a moment.
fn mv(a: &Path, b: &Path) -> io::Result<()> {
    for _ in 0..20 {
        if fs::rename(a, b).is_ok() {
            return Ok(());
        }
        if !a.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    fs::rename(a, b)
}
/// `new` takes the place of the program, which steps aside to `away`; a running program can be renamed, but not replaced.
/// Between the two steps both lie there complete, and each of them puts things right when it is started (`first_look`).
fn swap(exe: &Path, new: &Path, away: &Path) -> io::Result<()> {
    if !new.exists() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let _ = fs::remove_file(away);
    mv(exe, away)?;
    mv(new, exe).inspect_err(|_| { let _ = mv(away, exe); })
}

#[derive(Debug, PartialEq)]
enum Next {
    Go,
    Restart, // another program now lies at the place of this one, or always has
}
/// What a program does first of all. `mine`: its version, `leftover`: it was not started from its place.
fn first_look(p: &Place, mine: &str, this: &Path, leftover: bool) -> Next {
    if leftover {
        // the power went off between the two steps of a swap: the one before is known to run
        let from = if p.old.exists() { p.old.as_path() } else { this };
        return if p.exe.exists() || mv(from, &p.exe).is_ok() { Next::Restart } else { Next::Go };
    }
    let n = p.note();
    if n.to.is_empty() || n.to != mine {
        // nothing going on, or it ended before the swap
        if n.failed.is_empty() { p.tidy() } else { [&p.part, &p.new, &p.old, &p.bad].iter().for_each(|f| { let _ = fs::remove_file(f); }) }
    } else if n.starts > 0 && p.old.exists() {
        // the last start did not get as far as its window
        if swap(&p.exe, &p.old, &p.bad).is_ok() {
            let _ = p.put(&Note { failed: n.to, ..Note::default() });
            return Next::Restart;
        }
    } else {
        let _ = p.put(&Note { starts: n.starts + 1, ..n });
    }
    Next::Go
}

/// Puts the checked file in and starts it. Ok: it runs, and waits for this program to end. Otherwise everything is as before.
fn put_in(p: &Place, o: &Offer, args: &[String], patience: Duration) -> Result<(), Wrong> {
    check(&p.new, o)?;
    p.put(&Note { to: o.version.clone(), ..Note::default() }).map_err(Wrong::of)?;
    if let Err(e) = swap(&p.exe, &p.new, &p.old) {
        let _ = fs::remove_file(&p.note);
        return Err(Wrong::of(e));
    }
    let mut child = Command::new(&p.exe).args(args).spawn();
    if child.as_mut().is_ok_and(|c| alive(c, p, patience)) {
        return Ok(());
    }
    if let Ok(c) = &mut child {
        let _ = c.kill();
        let _ = c.wait();
    }
    // should this fail too, the new one stays, and `first_look` gives it its one try
    swap(&p.exe, &p.old, &p.bad).map_err(Wrong::of)?;
    let _ = fs::remove_file(&p.note);
    let _ = fs::remove_file(&p.bad);
    Err(Wrong::Start(o.version.clone()))
}
/// The new program counts itself as its first act.
fn alive(c: &mut Child, p: &Place, patience: Duration) -> bool {
    let t = Instant::now();
    while t.elapsed() < patience {
        if p.note().starts > 0 {
            return true;
        }
        if !matches!(c.try_wait(), Ok(None)) {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Is another Orange running from this very place? As long as this one runs, the answer for others is yes.
fn alone(p: &Path) -> bool {
    use windows_sys::Win32::{Foundation::{GetLastError, ERROR_ALREADY_EXISTS}, System::Threading::CreateMutexW};
    let id = digest::digest(&digest::SHA256, p.to_string_lossy().to_lowercase().as_bytes());
    let name: Vec<u16> = format!("Orange-{}", STANDARD.encode(id).replace('/', "_")).encode_utf16().chain([0]).collect();
    // SAFETY: the name lives until the call returns; the handle is kept open on purpose until the program ends
    unsafe { !CreateMutexW(std::ptr::null(), 0, name.as_ptr()).is_null() && GetLastError() != ERROR_ALREADY_EXISTS }
}
fn wait_for(pid: u32) {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE}};
    // SAFETY: a handle that is null (the process has ended already) is not used
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 30_000);
            CloseHandle(h);
        }
    }
}

/// Before anything else in the program. False: it has started another one and ends.
pub fn begin() -> bool {
    let (Ok(this), Some((p, leftover))) = (std::env::current_exe(), Place::here()) else { return true };
    let mut args = std::env::args().skip(1).peekable();
    let before: Option<u32> = args.next_if(|a| a == AFTER).and_then(|_| args.next()?.parse().ok());
    let alone = alone(&p.exe);
    // a second click while Orange runs, or while an update is being put in, changes nothing
    if (alone || before.is_some()) && first_look(&p, version(), &this, leftover) == Next::Restart {
        log("update", "zurueck zur bisherigen Fassung");
        let _ = Command::new(&p.exe).args([AFTER.to_string(), std::process::id().to_string()]).args(args).spawn();
        return false;
    }
    if let Some(pid) = before {
        wait_for(pid);
    }
    true
}

/// The page is there: this version runs.
pub fn drawn() {
    let Some((p, _)) = Place::here() else { return };
    let n = p.note();
    let text = if !n.to.is_empty() && n.to == version() {
        log("update", &format!("jetzt {}", n.to));
        msg!("upd_done", v = n.to)
    } else if !n.failed.is_empty() {
        msg!("upd_back", v = n.failed)
    } else {
        return;
    };
    p.tidy();
    // the page has to listen first
    thread::spawn(move || { thread::sleep(Duration::from_secs(2)); let _ = app().h.emit("toast", &text); });
}

// ---------------------------------------------------------------- while the app runs
#[derive(Default)]
struct Job {
    offer: Option<Offer>,
    next: Option<(String, Instant)>, // the version that was asked about, and when to ask again
    at: &'static str, // "load", "wait", "swap"
    part: u64,        // percent
}
static JOB: Mutex<Job> = Mutex::new(Job { offer: None, next: None, at: "", part: 0 });
static SWAP: AtomicBool = AtomicBool::new(false);
fn job() -> MutexGuard<'static, Job> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}
fn at(what: &'static str, part: u64) {
    let new = { let mut j = job(); let new = (j.at, j.part) != (what, part); (j.at, j.part) = (what, part); new };
    if new {
        app().changed();
    }
}
/// No bot begins now.
pub fn swapping() -> bool {
    SWAP.load(SeqCst)
}
/// This version is too old to play: where the new one is.
pub fn too_old() -> Msg {
    if job().offer.is_some() { msg!("upd_old") } else { msg!("login_old") }
}
/// `version`: there is one to be had.
pub fn view() -> Value {
    let j = job();
    json!({"version": j.offer.as_ref().map(|o| &o.version), "at": j.at, "part": j.part})
}

/// Only the short description is fetched without being asked, never the program.
pub fn serve() {
    if !login::passed_on() || keys().is_none() {
        return;
    }
    thread::spawn(|| loop {
        thread::sleep(Duration::from_secs(3));
        let latest = login::latest().filter(|l| login::older(version(), l) && login::invited());
        let due = {
            let mut j = job();
            if latest.is_none() && j.at.is_empty() && j.offer.take().is_some() {
                app().changed();
            }
            latest.filter(|l| j.at.is_empty() && j.next.as_ref().is_none_or(|(v, t)| v != l || Instant::now() >= *t))
        };
        if let Some(l) = due {
            let new = ask().ok();
            let mut j = job();
            j.next = Some((l, Instant::now() + Duration::from_secs(if new.is_some() { 6 * 3600 } else { 900 })));
            if j.offer != new {
                j.offer = new;
                app().changed();
            }
        }
    });
}
fn ask() -> Result<Offer, Failure> {
    let v = login::ask_update()?;
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let Some(keys) = keys() else { return Err(Failure::Out) };
    let (entry, main) = (lock_entry(), text_of(&keys[0]));
    let locked = safe::get(&entry).is_some_and(|l| l == main);
    let mut lock = || log("update", if safe::put(&entry, &main) { "Hauptschluessel fuer immer gesperrt" } else { "Windows hat die Sperre nicht gespeichert" });
    let r = read(&text("description"), &STANDARD.decode(text("signature")).unwrap_or_default(), &keys, locked, version(), &mut lock);
    r.map_err(|why| {
        log("update", &format!("abgelehnt: {why}"));
        Failure::No("bad_update".into(), Value::Null)
    })
}

fn idle() -> bool {
    app().set.b("setup_done") && app().bots().iter().all(|b| { let s = b.st(); s.phase == "stopped" && !s.want })
}
fn go() -> Result<(), Wrong> {
    let (p, _) = Place::here().ok_or(Wrong::Folder("eigener Ort unbekannt".into()))?;
    let no = |e: Failure| match e {
        Failure::Down(why) => Wrong::Net(why),
        Failure::No(why, _) if why == "bad_update" => Wrong::File("Beschreibung"),
        e => Wrong::Said(e.msg()),
    };
    let o = ask().map_err(no)?;
    if free_gb(p.exe.parent().unwrap_or(Path::new("."))).is_some_and(|g| g < 1) {
        return Err(Wrong::Space);
    }
    log("update", &format!("{} wird geladen", o.version));
    let mut tries = 0;
    let mut from = loop {
        match login::load_update() {
            // others are loading right now
            Err(Failure::Slow(s)) if s <= 10 && tries < 30 => { tries += 1; thread::sleep(Duration::from_secs(s)) }
            r => break r.map_err(no)?,
        }
    };
    take(&mut from, &o, &p, &|n| at("load", n * 100 / o.size))?;
    drop(from);
    loop {
        SWAP.store(true, SeqCst);
        if idle() {
            thread::sleep(Duration::from_millis(500)); // a start that was let through just before shows itself
            if idle() {
                break;
            }
        }
        SWAP.store(false, SeqCst);
        at("wait", 100);
        thread::sleep(Duration::from_secs(1));
    }
    at("swap", 100);
    let hidden = app().h.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true));
    let args = [AFTER.to_string(), std::process::id().to_string()].into_iter().chain(hidden.then(|| "--minimized".to_string())).collect::<Vec<_>>();
    log("update", &format!("{} wird eingesetzt", o.version));
    put_in(&p, &o, &args, Duration::from_secs(30))?;
    app().h.exit(0);
    thread::sleep(Duration::from_secs(10)); // the new one is waiting
    std::process::exit(0)
}
#[tauri::command(async)]
pub fn update_go() {
    {
        let mut j = job();
        if !j.at.is_empty() || j.offer.is_none() {
            return;
        }
        (j.at, j.part) = ("load", 0);
    }
    app().changed();
    thread::spawn(|| {
        if let Err(e) = go() {
            SWAP.store(false, SeqCst);
            if let Some((p, _)) = Place::here() {
                let _ = fs::remove_file(&p.new);
            }
            at("", 0);
            let _ = app().h.emit("toast", e.msg());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn pair(n: u8) -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[n; 32]).unwrap()
    }
    fn text(version: &str, program: &[u8], kind: &str) -> String {
        let hash = text_of(digest::digest(&digest::SHA256, program).as_ref());
        format!("Orange-Update 1\nVersion: {version}\nGroesse: {}\nSHA-256: {hash}\nDatum: 2026-12-26\nArt: {kind}\nSperrt: -\n", program.len())
    }
    fn public(n: u8) -> Vec<u8> {
        pair(n).public_key().as_ref().to_vec()
    }
    /// 1 is the everyday key, 2 the spare one, everything else is somebody else's.
    fn signed(t: &str, by: u8, mine: &str) -> Result<Offer, &'static str> {
        read(t, pair(by).sign(t.as_bytes()).as_ref(), &[public(1), public(2)], false, mine, &mut || panic!("locked"))
    }
    fn offer(version: &str, program: &[u8]) -> Offer {
        signed(&text(version, program, KIND), 1, "1.0.0").unwrap()
    }
    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    /// A folder with a program that says "alt".
    fn dir(name: &str) -> (Dir, Place) {
        let d = std::env::temp_dir().join(format!("orange-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p = Place::of(&d.join("Orange.exe")).0;
        fs::write(&p.exe, "alt").unwrap();
        (Dir(d), p)
    }
    fn says(p: &Path) -> String {
        fs::read_to_string(p).unwrap_or_default()
    }
    fn left(p: &Place) -> Vec<String> {
        let mut l: Vec<String> = fs::read_dir(p.exe.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        l.sort();
        l
    }

    #[test]
    fn the_keys_that_are_built_in_are_two() {
        assert!(keys_in(KEYS).is_some_and(|k| k.iter().all(|k| k.iter().any(|b| *b != 0))));
        let (a, b) = ("ab".repeat(32), "cd".repeat(32));
        assert!(keys_in(&format!("{a}\r\n{b}\n{a}\n")).is_some()); // earlier ones may follow
        for odd in [String::new(), a.clone(), format!("{a} {a}"), format!("{a} x"), format!("{a} cd")] {
            assert!(keys_in(&odd).is_none(), "{odd}");
        }
        assert_eq!((hex("0aFF"), hex("0a1"), hex("0aff"), hex("ä")), (None, None, Some(vec![10, 255]), None));
    }

    #[test]
    fn only_the_owner_s_signature_counts() {
        let t = text("1.1.0", b"neu", KIND);
        let (s, keys) = (pair(1).sign(t.as_bytes()), [public(1), public(2)]);
        let go = |t: &str, s: &[u8], k: &Keys| read(t, s, k, false, "1.0.0", &mut || panic!("locked")).map(|o| o.version);
        let wrong = Err("Unterschrift stimmt nicht");
        assert_eq!((go(&t, s.as_ref(), &keys), signed(&t, 2, "1.0.0").is_ok()), (Ok("1.1.0".into()), true));
        assert_eq!(signed(&t, 3, "1.0.0"), wrong.clone().map(|_: String| unreachable!())); // somebody else's
        assert_eq!(go(&t.replace("1.1.0", "1.2.0"), s.as_ref(), &keys), wrong); // changed afterwards
        assert_eq!(go(&t, &s.as_ref()[1..], &keys), wrong);
        assert_eq!(go(&t, &[], &keys), wrong);
        assert_eq!(go(&t, s.as_ref(), &[vec![], vec![]]), wrong);
        assert_eq!(go(&t, s.as_ref(), &keys_in(KEYS).unwrap()), wrong);
    }

    #[test]
    fn a_signed_text_must_still_be_the_right_one() {
        for (version, mine) in [("1.1.0", "1.1.0"), ("1.1.0", "1.2.0"), ("1.9.0", "1.10.0"), ("x", "1.0.0")] {
            assert_eq!(signed(&text(version, b"neu", KIND), 1, mine), Err("nicht neuer"));
        }
        assert_eq!(signed(&text("1.1.0", b"neu", "besitzer"), 1, "1.0.0"), Err("andere Art"));
        let t = text("1.1.0", b"neu", KIND);
        for odd in [t.replace("Orange-Update 1", "Orange-Update 2"), format!("{t}Art: x\n"), t.trim_end().into(), t.replace("Groesse: 3", "Groesse: 0"), t.replace("Groesse: 3", "Groesse: 999999999999"), t.replace("SHA-256: ", "SHA-256: 0"), t.replace("Datum", "Tag"), t.replace("Sperrt: -", "Sperrt: "), t.replace("Sperrt: -", "Sperrt: ab"), t.replace("Sperrt: -\n", ""), String::new()] {
            assert!(signed(&odd, 2, "1.0.0").is_err(), "{odd}");
        }
    }

    #[test]
    fn the_spare_key_locks_the_other_for_good() {
        let keys = [public(1), public(2)];
        let go = |t: &str, by: u8, locked: bool, mine: &str| {
            let mut n = 0;
            let r = read(t, pair(by).sign(t.as_bytes()).as_ref(), &keys, locked, mine, &mut || n += 1).map(|o| o.version);
            (r, n)
        };
        let t = text("1.1.0", b"neu", KIND);
        let with = |who: &[u8]| t.replace("Sperrt: -", &format!("Sperrt: {},{}", text_of(&public(9)), text_of(who)));
        assert_eq!(go(&with(&public(1)), 2, false, "1.0.0"), (Ok("1.1.0".into()), 1));
        assert_eq!(go(&with(&public(1)), 2, false, "3.0.0"), (Err("nicht neuer"), 1)); // also with nothing new
        assert_eq!(go(&with(&public(1)), 2, true, "1.0.0"), (Ok("1.1.0".into()), 0)); // once is enough
        assert_eq!(go(&with(&public(8)), 2, false, "1.0.0"), (Ok("1.1.0".into()), 0)); // a key of earlier versions
        // whoever has stolen the everyday key cannot lock anything, and once locked is out
        for who in [1, 2] {
            assert_eq!(go(&with(&public(who)), 1, false, "1.0.0"), (Err("darf nicht sperren"), 0));
        }
        assert_eq!(go(&t, 1, true, "1.0.0"), (Err("Schluessel ist gesperrt"), 0));
        assert_eq!(go(&t, 2, true, "1.0.0"), (Ok("1.1.0".into()), 0));
        assert_eq!(go(&with(&public(1)), 3, false, "1.0.0"), (Err("Unterschrift stimmt nicht"), 0));
    }

    #[test]
    fn what_the_signing_tool_writes_is_understood() {
        // made with paket() in test/update.py, a key of thirty-two sevens and the program b"MZ neu"
        let (t, s) = (include_str!("../../../testdaten/update.txt").replace("\r\n", "\n"), include_str!("../../../testdaten/update.sig"));
        let o = read(&t, &STANDARD.decode(s.trim()).unwrap(), &[public(1), public(7)], false, "1.0.0", &mut || panic!("locked")).unwrap();
        assert_eq!(o, Offer { version: "1.1.0".into(), ..offer("1.1.0", b"MZ neu") });
    }

    #[test]
    fn a_broken_download_leaves_nothing() {
        let (_d, p) = dir("laden");
        let o = offer("1.1.0", b"neues Programm");
        let go = |from: &mut dyn Read| take(from, &o, &p, &|_| {});
        assert!(matches!(go(&mut &b"neues Pro"[..]), Err(Wrong::Net(_)))); // the net went away
        assert_eq!(go(&mut &b"neues Programm und mehr"[..]), Err(Wrong::File("zu gross")));
        assert_eq!(go(&mut &b"boese Programm"[..]), Err(Wrong::File("andere Pruefsumme")));
        struct Torn(bool);
        impl Read for Torn {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                if std::mem::replace(&mut self.0, true) { Err(io::ErrorKind::ConnectionReset.into()) } else { b[0] = b'n'; Ok(1) }
            }
        }
        assert!(matches!(go(&mut Torn(false)), Err(Wrong::Net(_))));
        assert_eq!((left(&p), says(&p.exe)), (vec!["Orange.exe".to_string()], "alt".to_string()));
        go(&mut &b"neues Programm"[..]).unwrap();
        assert_eq!((says(&p.new).as_str(), says(&p.exe).as_str(), p.part.exists()), ("neues Programm", "alt", false));
        fs::write(&p.new, "boese Programm").unwrap(); // changed while it was waiting for the bot
        assert_eq!(put_in(&p, &o, &[], Duration::ZERO), Err(Wrong::File("andere Pruefsumme")));
        assert_eq!((says(&p.exe).as_str(), p.note.exists()), ("alt", false));
    }

    #[test]
    fn a_full_disk_is_named() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::from_raw_os_error(112)) // ERROR_DISK_FULL
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let e = copy(&mut &b"neu"[..], &mut Full, 3, &|_| {}).unwrap_err();
        assert_eq!((&e, e_msg(Wrong::Space)), (&Wrong::Space, "su_space".into()));
        // a folder that cannot be written to
        let (_d, mut p) = dir("ordner");
        p.part = p.part.join("fehlt");
        assert!(matches!(take(&mut &b"neu"[..], &offer("1.1.0", b"neu"), &p, &|_| {}), Err(Wrong::Folder(_))));
    }
    fn e_msg(w: Wrong) -> String {
        match w { Wrong::Space => "su_space".into(), w => format!("{w:?}") }
    }

    /// Stopped after any step, the next start finds a program that runs, and the folder ends up clean.
    #[test]
    fn stopped_anywhere_a_program_is_left() {
        let note = |p: &Place, starts| p.put(&Note { to: "1.1.0".into(), starts, ..Note::default() }).unwrap();
        // 1. the note is written, nothing has moved
        let (_d, p) = dir("halt1");
        fs::write(&p.new, "neu").unwrap();
        note(&p, 0);
        assert_eq!((first_look(&p, "1.0.0", &p.exe, false), left(&p), says(&p.exe)), (Next::Go, vec!["Orange.exe".to_string()], "alt".into()));
        // 2. between the two steps nothing has the name Orange.exe: whichever of the two is clicked, the one before comes back
        for click in ["old", "new"] {
            let (_d, p) = dir("halt2");
            fs::write(&p.new, "neu").unwrap();
            note(&p, 0);
            fs::rename(&p.exe, &p.old).unwrap();
            let this = if click == "old" { &p.old } else { &p.new };
            assert!(Place::of(this).1 && Place::of(this).0.exe == p.exe);
            assert_eq!((first_look(&p, "?", this, true), says(&p.exe)), (Next::Restart, "alt".into()));
            assert_eq!((first_look(&p, "1.0.0", &p.exe, false), left(&p)), (Next::Go, vec!["Orange.exe".to_string()]));
        }
        // 3. swapped, but never started: the new one gets its first try
        let (_d, p) = dir("halt3");
        fs::write(&p.new, "neu").unwrap();
        note(&p, 0);
        swap(&p.exe, &p.new, &p.old).unwrap();
        assert_eq!((says(&p.exe).as_str(), says(&p.old).as_str()), ("neu", "alt"));
        assert_eq!((first_look(&p, "1.1.0", &p.exe, false), p.note().starts), (Next::Go, 1));
        // 4. it has not drawn its window: the next start goes back, and says so afterwards
        assert_eq!((first_look(&p, "1.1.0", &p.exe, false), says(&p.exe)), (Next::Restart, "alt".into()));
        assert_eq!(p.note(), Note { failed: "1.1.0".into(), ..Note::default() });
        assert_eq!(first_look(&p, "1.0.0", &p.exe, false), Next::Go);
        assert_eq!((left(&p), p.note().failed), (vec!["Orange.exe".to_string(), "Orange.update.json".into()], "1.1.0".into()));
        // without the one before there is nothing to go back to
        let (_d, p) = dir("halt4");
        note(&p, 1);
        assert_eq!((first_look(&p, "1.1.0", &p.exe, false), says(&p.exe)), (Next::Go, "alt".into()));
    }

    /// With a program of Windows as a stand-in: it runs, but it is not Orange.
    #[test]
    fn a_running_program_is_exchanged_and_comes_back() {
        let (_d, p) = dir("tausch");
        let real = crate::guard::system("PING.EXE");
        fs::copy(&real, &p.exe).unwrap();
        let mut runs = Command::new(&p.exe).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        thread::sleep(Duration::from_millis(300));
        let old = fs::read(&real).unwrap();
        assert!(fs::write(&p.exe, "x").is_err()); // that is why it steps aside
        // not a program at all, one that ends at once, one that never reports
        let long: Vec<String> = ["-n", "30", "127.0.0.1"].map(String::from).into();
        for (new, args) in [(b"kein Programm".to_vec(), vec![]), ([&old[..], b"."].concat(), vec![]), ([&old[..], b"."].concat(), long)] {
            fs::write(&p.new, &new).unwrap();
            assert_eq!(put_in(&p, &offer("1.1.0", &new), &args, Duration::from_secs(1)), Err(Wrong::Start("1.1.0".into())));
            assert_eq!((fs::read(&p.exe).unwrap() == old, left(&p)), (true, vec!["Orange.exe".to_string()]));
        }
        assert!(runs.try_wait().unwrap().is_none()); // it has gone on all the time
        // one that reports stays
        let new = [&old[..], b"!"].concat();
        fs::write(&p.new, &new).unwrap();
        let q = p.clone();
        let says = thread::spawn(move || { while !q.old.exists() { thread::sleep(Duration::from_millis(5)); } assert_eq!(first_look(&q, "1.1.0", &q.exe, false), Next::Go); });
        assert_eq!(put_in(&p, &offer("1.1.0", &new), &["-n".into(), "2".into(), "127.0.0.1".into()], Duration::from_secs(10)), Ok(()));
        says.join().unwrap();
        assert!(fs::read(&p.exe).unwrap() == new && fs::read(&p.old).unwrap() == old && p.note().starts == 1);
        let _ = runs.kill();
        let _ = runs.wait();
        thread::sleep(Duration::from_millis(1500));
    }

    #[test]
    fn only_one_at_a_place() {
        let (_d, p) = dir("allein");
        assert!(alone(&p.exe));
        assert!(!alone(&PathBuf::from(p.exe.to_string_lossy().to_uppercase())));
    }
}
