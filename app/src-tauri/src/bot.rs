//! One Bot per account: starts vision/vision_runner.py, reads its output, applies pauses and limits, restarts it after trouble.
use crate::{
    battles, course, events,
    emulator::{run, Emulator, GAME, NO_WINDOW},
    matches, msg,
    store::{data_dir, log, now, Msg, Settings},
    trophies,
};
use chrono::{Local, TimeZone, Timelike};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

pub enum Event {
    /// Something the window shows has changed.
    Changed,
    /// One tick of a running match.
    Live(Value),
    /// A match has ended, as far as the bot knows how.
    Match(Value),
    /// The same with the real result where Supercell tells it, for messages.
    Result(Value),
    /// Results have been put right.
    Stats,
    Phase(&'static str),
    /// Needs attention; `shot`: send a picture of the game along. The bool says whether it is a restart notice.
    Alert { text: Msg, shot: bool, recover: bool },
    /// A running match has become exciting.
    Watch(Msg),
    /// The run has ended as planned; then: "" | mumu | pc.
    Planned(&'static str),
}
pub type Sink = Arc<dyn Fn(&Arc<Bot>, Event) + Send + Sync>;

#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    pub kind: &'static str, // version | rule | recovery
    pub text: Msg,
    pub day: String,
    pub version: String,
}

pub struct State {
    pub phase: &'static str, // stopped starting lobby searching match stopping paused recovering
    pub want: bool,
    pub by_schedule: bool,
    pub manual_off_until: String,
    pub block: Option<Block>,
    pub error: Option<Msg>,
    pause: &'static str, // "" manual break power
    pause_until: Option<f64>,
    started: Option<f64>,
    session: Vec<Value>,
    pub limit: i64,
    last_out: f64,
    recoveries: Vec<f64>,
    unknown: i64,
    live: Option<Value>,
    live_t: f64,
    pub player: Option<Value>,
    exit: &'static str,
    fin: Option<&'static str>, // why the run ends by itself, said when it has ended
    run: u64, // counts runner starts: output of a replaced runner is ignored
    pid: Option<u32>,
    last_err: &'static str,
    away: u32,
    screen_t: f64,
    idle_t: Option<f64>, // since when no match is running
    power_t: f64,
    after: Option<&'static str>, // the user has said when it is over, and what comes then
    planned: bool, // it ends because its time or its matches are over
    pub window: String, // the schedule's window that was looked at last, with its day
    pub tries: usize, // starts in it that have failed
    pub next_try: f64,
    deck_bad: bool,
    odd: Option<Msg>,
    odd_said: String, // the day
    tense: Option<f64>, // since when the match is exciting
    told: (bool, f64), // in this match, and when last
    pub tag_busy: bool, // the tag is being fetched from the game
    tag_tried: bool,
    waived: Vec<String>, // limits of today the user has started in spite of
}
/// When a file was written last and how long it is; the same means nothing new in it.
type Stamp = Option<(std::time::SystemTime, u64)>;

pub struct Bot {
    pub id: String,
    pub set: Arc<Settings>,
    pub emu: Emulator,
    pub dir: PathBuf,
    st: Mutex<State>,
    op: Mutex<()>, // one start / recovery at a time
    sink: Sink,
    read: Mutex<Option<([Stamp; 2], Arc<Vec<Value>>)>>, // the matches as they were read last: after some months that takes a moment
}

pub type Res = Result<Msg, Msg>;

/// Which account plays on which device. Two bots on one phone would tap into each other's match.
static ON: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
/// Takes the device for this account, or says who has it.
fn take(id: &str, serial: &str) -> Result<(), String> {
    let mut on = ON.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(other) = on.iter().find(|x| x.1 == serial && x.0 != id) {
        return Err(other.0.clone());
    }
    on.retain(|x| x.0 != id);
    on.push((id.into(), serial.into()));
    Ok(())
}
fn let_go(id: &str) {
    ON.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x.0 != id);
}

// ---------------------------------------------------------------- where the bot lives
fn is_bot(d: &Path) -> bool {
    d.join("vision/vision_runner.py").is_file()
}
/// The chosen folder, else one next to the program.
pub fn bot_dir(set: &Settings) -> Option<PathBuf> {
    let own = PathBuf::from(set.s("bot_dir"));
    if is_bot(&own) {
        return Some(own);
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).take(4).flat_map(|a| [a.join("bot"), a.join("Clashbot"), a.to_path_buf()]).find(|d| is_bot(d))
}
pub fn python(set: &Settings, dir: &Path) -> Option<PathBuf> {
    let own = PathBuf::from(set.s("python"));
    if own.is_file() {
        return Some(own);
    }
    // "python" comes with Orange, the others are from a bot folder of one's own
    ["python/python.exe", ".venv-vision/Scripts/python.exe", ".venv/Scripts/python.exe", "Clashbot-Engine/.venv/Scripts/python.exe"].iter().map(|v| dir.join(v)).find(|p| p.is_file())
}
// ---------------------------------------------------------------- schedule and limits (pure, tested below)
fn hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}
/// End of the window `minute` lies in. Windows may run past midnight.
pub fn in_window(minute: u32, windows: &Value) -> Option<String> {
    windows.as_array()?.iter().find_map(|w| {
        let (a, b) = (w[0].as_str()?, w[1].as_str()?);
        let (s, e) = (hhmm(a)?, hhmm(b)?);
        (if s < e { s <= minute && minute < e } else { minute >= s || minute < e }).then(|| b.to_string())
    })
}
/// The window it is now, told from the same one on another day by the day it ends on.
pub fn window_now(windows: &Value) -> Option<String> {
    let end = in_window(minute_now(), windows)?;
    let day = matches::clock().date_naive() + chrono::Days::new(u64::from(hhmm(&end)? <= minute_now()));
    Some(format!("{day} {end}"))
}
/// The next beginning of a window and the minutes until then.
pub fn next_start(minute: u32, windows: &Value) -> Option<(String, u32)> {
    windows.as_array()?.iter().filter_map(|w| { let a = w[0].as_str()?; hhmm(w[1].as_str()?)?; Some((a.to_string(), (hhmm(a)? + 1439 - minute) % 1440 + 1)) }).min_by_key(|x| x.1)
}
/// Has the time `end` come since the start? An end that is earlier than the start means the next morning.
pub fn end_reached(start: u32, seconds: f64, end: &str) -> bool {
    hhmm(end).is_some_and(|e| {
        let len = if e > start { e - start } else { e + 1440 - start };
        seconds >= f64::from(len) * 60.0
    })
}
pub fn minute_now() -> u32 {
    let n = matches::clock();
    n.hour() * 60 + n.minute()
}
/// Which limits the matches of today have reached.
fn rules_hit(set: &Settings, today: &[Value]) -> Vec<Msg> {
    let (streak, sum) = (matches::loss_streak(today), matches::summarize(today));
    let (balance, wins) = (sum["balance"].as_i64().unwrap_or(0), sum["wins"].as_i64().unwrap_or(0));
    let over = |k: &str, n: i64| set.i(k) > 0 && n >= set.i(k);
    [
        over("rules.loss_streak", streak).then(|| msg!("stop_streak", n = streak)),
        over("rules.balance", -balance).then(|| msg!("stop_balance", n = -balance)),
        over("rules.win_goal", wins).then(|| msg!("stop_wins", n = wins)),
        over("schedule.daily_limit", today.len() as i64).then(|| msg!("stop_daily", n = today.len())),
    ].into_iter().flatten().collect()
}
/// The one that ends the run now. `waived`: the ones the user has started in spite of; each counts again once it was no longer reached.
fn rule_now(hit: Vec<Msg>, waived: &mut Vec<String>) -> Option<Msg> {
    waived.retain(|w| !RULES.contains(&w.as_str()) || hit.iter().any(|m| m.k == *w));
    hit.into_iter().find(|m| !waived.contains(&m.k))
}
const RULES: [&str; 4] = ["stop_streak", "stop_balance", "stop_wins", "stop_daily"];

const DECK: [&str; 8] = ["Hog Rider", "Musketeer", "Ice Golem", "Ice Spirit", "Skeletons", "Cannon", "Fireball", "The Log"];
/// In quotes, for Android's shell takes ";" for the end of a command.
const DECK_LINK: &str = "'https://link.clashroyale.com/deck/de?deck=26000021;26000014;26000038;26000030;26000010;27000000;28000000;28000011'";

/// `v`: tick, what the towers have left (own left, king, right, then the opponent's) and the crowns.
fn tense(v: &Value) -> Option<Msg> {
    let (k, a, b) = (v["k"].as_f64()?, v["cr"][0].as_i64()?, v["cr"][1].as_i64()?);
    let weak = |i: [usize; 2]| i.iter().any(|i| v["tw"][*i].as_f64().is_some_and(|h| h > 0.0 && h <= 0.26));
    if k >= 3640.0 {
        Some(msg!("watch_over", a = a, b = b))
    } else {
        (k >= 2400.0 && a == b && weak([0, 2]) && weak([3, 5])).then(|| msg!("watch_close", a = a, b = b))
    }
}

/// What went wrong, in words that say nothing about the program inside. Only the last line of a Python traceback names an error like this.
fn error_kind(line: &str) -> Option<&'static str> {
    if line.contains("[Errno 28]") || line.contains("[WinError 112]") {
        return Some("Festplatte voll");
    }
    let name = line.split(':').next()?;
    if !name.ends_with("Error") || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_') {
        return None;
    }
    Some(match name.rsplit('.').next()? {
        "OutOfMemoryError" | "MemoryError" => "Speicher voll",
        "ModuleNotFoundError" | "ImportError" | "FileNotFoundError" => "Teile fehlen",
        "PermissionError" => "Zugriff verweigert",
        "ConnectionError" | "ConnectionResetError" | "BrokenPipeError" | "TimeoutError" => "Verbindung zu Android weg",
        _ => "Programmfehler",
    })
}
fn numbers(line: &str) -> Vec<i64> {
    line.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect()
}

impl Bot {
    pub fn new(id: &str, set: Arc<Settings>, sink: Sink) -> Arc<Bot> {
        let dir = data_dir().join("instances").join(id);
        let _ = fs::create_dir_all(&dir);
        for f in ["stop.flag", "pause.flag"] {
            let _ = fs::remove_file(dir.join(f));
        }
        let b = Arc::new(Bot {
            id: id.into(), emu: Emulator::new(set.clone(), id), set, dir, op: Mutex::new(()), sink, read: Mutex::default(),
            st: Mutex::new(State {
                phase: "stopped", want: false, by_schedule: false, manual_off_until: String::new(), block: None, error: None, pause: "", pause_until: None,
                started: None, session: vec![], limit: 0, last_out: now(), recoveries: vec![], unknown: 0, live: None, live_t: 0.0, player: None,
                exit: "", fin: None, run: 0, pid: None, last_err: "", away: 0, screen_t: 0.0, power_t: 0.0, idle_t: None,
                after: None, planned: false, window: String::new(), tries: 0, next_try: 0.0, deck_bad: false, odd: None, odd_said: String::new(), tense: None, told: (false, 0.0),
                tag_busy: false, tag_tried: false, waived: vec![],
            }),
        });
        b.take_old_log();
        let w = Arc::downgrade(&b);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(5));
            let Some(b) = w.upgrade() else { return };
            b.watch();
        });
        b
    }

    pub fn st(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn changed(self: &Arc<Self>) {
        self.emit(Event::Changed);
    }
    /// Start, recovery and fetching the tag wait for each other.
    pub fn one_at_a_time(&self) -> MutexGuard<'_, ()> {
        self.op.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn emit(self: &Arc<Self>, e: Event) {
        (self.sink)(self, e);
    }
    pub fn alert(self: &Arc<Self>, text: Msg, shot: bool, recover: bool) {
        // a start that failed has written it already
        if self.st().error.as_ref() != Some(&text) {
            log(&self.id, &text.tr("de"));
        }
        events::note(&self.dir, &text);
        self.emit(Event::Alert { text, shot, recover });
    }
    fn phase(self: &Arc<Self>, p: &'static str) {
        let changed = { let mut s = self.st(); let c = s.phase != p; s.phase = p; c };
        if changed {
            self.emit(Event::Phase(p));
        }
    }

    // ------------------------------------------------------------ files
    pub fn name(&self) -> String {
        self.name_of(&self.id)
    }
    /// Somebody else who plays on this account's device right now.
    pub fn neighbour(&self) -> Option<Msg> {
        let serial = self.emu.serial();
        let who = ON.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|x| x.1 == serial && x.0 != self.id).map(|x| x.0.clone())?;
        Some(msg!("same_phone", n = self.name_of(&who)))
    }
    fn name_of(&self, id: &str) -> String {
        self.set.account(id)["name"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| {
            // the same name as in the window
            let n = self.set.accounts().iter().position(|a| a["id"] == id).map_or(1, |i| i + 1);
            msg!("account_n", n = n).tr(&self.set.s("lang"))
        })
    }
    pub fn tag(&self) -> String {
        self.set.account(&self.id)["tag"].as_str().unwrap_or("").to_string()
    }
    fn first(&self) -> bool {
        self.set.accounts().first().is_some_and(|a| a["id"] == self.id.as_str())
    }
    pub fn match_log(&self) -> PathBuf {
        self.dir.join("matches.jsonl")
    }
    /// Before, the matches of the first account were in the bot's folder, which may be passed on. They come over once;
    /// out of a bot folder that is not part of Orange they are only copied.
    fn take_old_log(&self) {
        let Some(root) = bot_dir(&self.set).filter(|_| self.first()) else { return };
        let (old, new) = (root.join("vision/data/phone/matches.jsonl"), self.match_log());
        let Some(first) = fs::read_to_string(&old).ok().and_then(|t| t.lines().next().map(str::to_string)) else { return };
        if !fs::read_to_string(&new).is_ok_and(|t| t.lines().any(|l| l == first)) {
            if new.exists() {
                let _ = fs::rename(&new, new.with_extension("vorher.jsonl"));
            }
            // the copy keeps the time of the file, which old rows without a date need
            if fs::copy(&old, &new).is_err() {
                return;
            }
        }
        let same = || Some(fs::read(&new).ok()?.starts_with(&fs::read(&old).ok()?));
        if std::env::current_exe().is_ok_and(|e| e.parent().is_some_and(|d| old.starts_with(d))) && same() == Some(true) {
            let _ = fs::remove_file(old);
        }
    }
    pub fn record_dir(&self) -> PathBuf {
        data_dir().join("recordings").join(&self.id)
    }
    /// Where a recording may be: with the last ones, or with the wins that stay.
    pub fn record_dirs(&self) -> [PathBuf; 2] {
        [self.record_dir(), data_dir().join("behalten").join(&self.id)]
    }
    /// The runner's own folder for pictures and trace; nothing stays here.
    fn run_dir(&self) -> PathBuf {
        self.dir.join("lauf")
    }
    fn legacy_trace(&self) -> Option<PathBuf> {
        bot_dir(&self.set).filter(|_| self.first()).map(|d| d.join("vision/data/phone/debug/trace.jsonl"))
    }
    /// This account has matches behind it, so nothing needs setting up.
    pub fn played(&self) -> bool {
        !self.rows().is_empty()
    }
    pub fn rows(&self) -> Arc<Vec<Value>> {
        let stamp = |p: PathBuf| fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        let now = [stamp(self.match_log()), stamp(battles::file(&self.dir))];
        let mut r = self.read.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, rows)) = r.as_ref().filter(|(s, _)| *s == now) {
            return rows.clone();
        }
        let rows = Arc::new(matches::read(&self.match_log(), &battles::read(&self.dir)));
        *r = Some((now, rows.clone()));
        rows
    }
    pub fn today(&self) -> Vec<Value> {
        let d = matches::today();
        self.rows().iter().filter(|r| r["date"] == d.as_str()).cloned().collect()
    }
    pub fn trophy_log(&self) -> Vec<Value> {
        matches::read_lines(&self.dir.join("trophies.jsonl"))
    }
    pub fn stats(&self, day: Option<&str>) -> Value {
        let dirs = self.record_dirs();
        matches::stats(&self.rows(), &self.trophy_log(), day, |r| {
            dirs.iter().any(|d| course::pieces(r).iter().any(|p| matches::has_frames(&d.join(&p.0))))
        })
    }
    pub fn detail(&self, id: &str) -> Value {
        match self.rows().iter().rev().find(|r| r["match_id"] == id) {
            Some(r) => self.course(r),
            None => Value::Null,
        }
    }
    pub fn course(&self, r: &Value) -> Value {
        course::detail(r, &self.record_dirs(), &self.dir.join("verlauf.jsonl"), self.legacy_trace().as_deref())
    }
    /// The same for the page, which only draws the curve and the pictures.
    pub fn detail_shown(&self, id: &str) -> Value {
        let d = self.detail(id);
        if d.is_null() { d } else { json!({"row": matches::shown(&d["row"]), "points": d["points"], "falls": d["falls"], "frames": d["frames"]}) }
    }

    // ------------------------------------------------------------ start and stop
    pub fn running(&self) -> bool {
        self.st().pid.is_some()
    }
    /// Anything but stopped: also while it starts or gets over some trouble, when there is no process yet or any more.
    pub fn busy(&self) -> bool {
        self.st().phase != "stopped"
    }

    pub fn start(self: &Arc<Self>, by_schedule: bool, force: bool, limit: i64) -> Res {
        crate::login::check()?;
        if self.st().phase == "stopped" {
            self.day_is_over(!force);
        }
        let hit = rules_hit(&self.set, &self.today());
        {
            let mut s = self.st();
            if s.pid.is_some() || s.phase == "recovering" || s.phase == "starting" {
                return Ok(msg!("already_running"));
            }
            if let (Some(b), false) = (&s.block, force) {
                return Err(b.text.clone());
            }
            s.waived = hit.into_iter().map(|m| m.k).collect();
            let old = s.block.as_ref().filter(|b| b.kind == "rule").map(|b| b.text.k.clone());
            s.waived.extend(old);
            if let Some(b) = s.block.take().filter(|b| b.kind == "version") {
                let mut v = self.set.get("game_versions");
                v[&self.id] = json!(b.version);
                self.set.update(json!({ "game_versions": v }));
            }
            (s.want, s.by_schedule, s.limit, s.error, s.session, s.started, s.fin) = (true, by_schedule, limit, None, vec![], None, None);
            (s.after, s.planned, s.odd) = (None, false, None);
            s.recoveries.clear(); // the troubles before somebody looked after it
            if s.pause != "power" {
                (s.pause, s.pause_until) = ("", None); // of the run before
            }
            if !by_schedule {
                s.manual_off_until.clear();
            }
            s.phase = "starting"; // under the same lock as the check above, so two starts at once make one bot
        }
        self.emit(Event::Phase("starting"));
        let _g = self.one_at_a_time();
        self.spawn()
    }

    fn fail(self: &Arc<Self>, text: Msg) -> Res {
        log(&self.id, &text.tr("de"));
        self.halt(text)
    }

    /// Like fail, for texts that alert() has already logged.
    fn halt(self: &Arc<Self>, text: Msg) -> Res {
        {
            let mut s = self.st();
            (s.want, s.started, s.error, s.after) = (false, None, Some(text.clone()), None);
        }
        let_go(&self.id);
        self.phase("stopped");
        Err(text)
    }

    fn spawn(self: &Arc<Self>) -> Res {
        // stopped and started again while an earlier start or a recovery was still at it: that one has begun already, and there is never a second
        if self.running() {
            return Ok(msg!("started"));
        }
        self.phase("starting");
        if crate::app::free_gb(&data_dir()) == Some(0) {
            return self.fail(msg!("su_space", n = 1)); // the bot could not write down a single match
        }
        let Some(root) = bot_dir(&self.set) else { return self.fail(msg!("no_bot")) };
        let Some(py) = python(&self.set, &root) else { return self.fail(msg!("no_bot")) };
        if !self.emu.ensure_ready(&|| self.st().want) {
            if !self.st().want {
                self.phase("stopped");
                return Ok(msg!("stopped")); // stopped while Android was starting
            }
            return self.fail(msg!("no_emulator"));
        }
        if let Err(who) = take(&self.id, &self.emu.serial()) {
            return self.fail(msg!("same_phone", n = self.name_of(&who)));
        }
        let ver = self.emu.game_version();
        let known = self.set.get("game_versions")[&self.id].as_str().unwrap_or("").to_string();
        if !ver.is_empty() && !known.is_empty() && ver != known {
            let text = msg!("new_version");
            self.st().block = Some(Block { kind: "version", text: text.clone(), day: String::new(), version: ver });
            self.alert(text.clone(), true, false);
            return self.halt(text);
        }
        if !ver.is_empty() && known.is_empty() {
            let mut v = self.set.get("game_versions");
            v[&self.id] = json!(ver);
            self.set.update(json!({ "game_versions": v }));
        }
        // with a key only the tag is missing for the trophies; once, for the bot plays without them too
        if self.tag().is_empty() && !self.set.s("trophies.api_key").is_empty() && !std::mem::replace(&mut self.st().tag_tried, true) {
            let _ = self.copy_tag(&|| self.st().want);
        }
        let me = self.clone();
        thread::spawn(move || { let _ = me.refresh_player(); });
        if !self.st().want {
            let_go(&self.id);
            self.phase("stopped");
            return Ok(msg!("stopped")); // stopped while the emulator was starting
        }
        let (stop, pause) = (self.dir.join("stop.flag"), self.dir.join("pause.flag"));
        let _ = fs::remove_file(&stop);
        if !matches!(self.st().pause, "manual" | "power") {
            let _ = fs::remove_file(&pause);
        }
        let engine = root.join("Clashbot-Engine");
        let mut paths = vec![];
        paths.extend(self.emu.adb_dir());
        paths.extend(["ffmpeg", "tesseract"].map(|t| root.join("tools").join(t))); // they come with Orange
        paths.push(PathBuf::from(r"C:\Program Files\Tesseract-OCR"));
        paths.extend(std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"Microsoft\WinGet\Links")));
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
        let mut c = Command::new(&py);
        c.args(["-X", "utf8", "-u", "vision_runner.py", "--adb", "--serial", &self.emu.serial(), "--phone", "--live", "--auto", "--until", "24:00"]); // the runner only compares clock texts and would stop at once for an end after midnight; App::schedule_bot ends it in time
        if self.set.b("stream") {
            c.arg("--stream");
        }
        if self.set.b("lookahead") {
            c.arg("--lookahead");
        }
        // the runner still reads the old variable names
        c.current_dir(root.join("vision"))
            .env("PYTHONPATH", std::env::join_paths([root.clone(), engine.clone(), engine.join("royalesim-src/python")]).unwrap_or_default())
            .env_remove("PYTHONHOME") // another Python on this computer
            .env("PYTHONNOUSERSITE", "1") // only the packages that belong to the bot
            .env("PATH", std::env::join_paths(paths).unwrap_or_default())
            .envs([("PYTHONUNBUFFERED", "1"), ("PYTHONIOENCODING", "utf-8"), ("PYTHONUTF8", "1"), ("CLASHBOT_LIVE", "1")])
            .env("CLASHBOT_ROOT", &root).env("CLASHBOT_STOP_FILE", &stop).env("CLASHBOT_PAUSE_FILE", &pause).env("CLASHBOT_MATCH_LOG", self.match_log())
            .env("CLASHBOT_KEEP_GB", self.set.i("record.keep_gb").max(1).to_string());
        let ckpt = engine.join("checkpoints").join(self.set.s("model"));
        // Besitzerfassung: das offene Modell über seinen Pfad. Weitergegebene Fassung: die
        // entschlüsselten Bytes, gleich an den Bot durch eine Leitung, nie auf die Platte.
        let model_bytes = if crate::models::is_plain(&ckpt) {
            c.env("CLASHBOT_CKPT", &ckpt);
            None
        } else if crate::models::present(&ckpt) {
            match crate::models::checkpoint(&ckpt) {
                Ok(b) => {
                    c.env("CLASHBOT_CKPT_STDIN", "1");
                    Some(b)
                }
                Err(m) => return self.fail(m),
            }
        } else {
            None
        };
        // Weitergegebene Fassung: auch die Seh-Modelle (YOLO) pro Konto beim Dienst holen und für
        // die Laufzeit in einen Ordner legen, den wir nach dem Lauf wieder löschen.
        let vision_dir = if model_bytes.is_some() {
            match crate::models::vision_to_temp(&self.id) {
                Ok((dir, envs)) => {
                    for (var, p) in &envs { c.env(*var, p); }
                    Some(dir)
                }
                Err(m) => return self.fail(m),
            }
        } else {
            None
        };
        self.put_away(&self.rows()); // whatever a crash has left there
        let _ = fs::create_dir_all(self.run_dir());
        c.env("CLASHBOT_RECORD_DIR", self.run_dir());
        let device = self.set.s("device");
        if !device.is_empty() {
            c.env("CLASHBOT_DEVICE", device);
        }
        // stdout and stderr through one pipe, in order
        let (rx, tx) = match std::io::pipe() { Ok(p) => p, Err(_) => return self.fail(msg!("start_failed")) };
        let Ok(tx2) = tx.try_clone() else { return self.fail(msg!("start_failed")) };
        c.stdin(if model_bytes.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(tx).stderr(tx2).creation_flags(NO_WINDOW | 0x200);
        let child = c.spawn();
        drop(c); // closes our copy of the pipe, else the reader never ends
        let mut child = match child { Ok(c) => c, Err(e) => { if let Some(d) = &vision_dir { crate::models::vision_clear(d); } log(&self.id, &format!("Bot startet nicht: {:?}", e.kind())); return self.fail(msg!("start_failed")) } };
        // Das Modell durch die Leitung schicken; danach schließt sich der Eingang von selbst.
        if let (Some(mut bytes), Some(mut si)) = (model_bytes, child.stdin.take()) {
            thread::spawn(move || {
                use std::io::Write;
                let _ = si.write_all(&bytes);
                bytes.iter_mut().for_each(|b| *b = 0); // den Klartext aus dem Speicher wischen
            });
        }
        tie_to_app(&child);
        let run = {
            let mut s = self.st();
            s.run += 1;
            s.started.get_or_insert(now());
            (s.pid, s.last_out, s.unknown, s.exit, s.live) = (Some(child.id()), now(), 0, "", None);
            s.last_err = "";
            s.idle_t = Some(now()); // no match before one begins
            s.run
        };
        log(&self.id, "Bot gestartet");
        // stopped since the last look, while leftovers were cleared: there was no process yet that could have been ended
        if !self.st().want {
            kill_tree(child.id());
        }
        let me = self.clone();
        thread::spawn(move || {
            for line in BufReader::new(rx).split(b'\n').map_while(Result::ok) {
                if me.st().run != run {
                    continue; // keep reading so an old runner cannot block on a full pipe
                }
                let line = String::from_utf8_lossy(&line);
                me.line(line.trim_end());
            }
            let _ = child.wait();
            if let Some(d) = vision_dir { crate::models::vision_clear(&d); } // Seh-Modelle vom Datenträger wischen
            me.ended(run);
        });
        self.emit(Event::Changed);
        Ok(msg!("started"))
    }

    /// A start by hand ends at the chosen time; with a schedule and outside its windows at the end of the day.
    pub fn too_late(&self) -> bool {
        let end = if self.set.b("schedule.enabled") { "23:59".into() } else { self.set.s("stop_at") };
        let s = self.st();
        s.want && !(s.by_schedule && self.set.b("schedule.enabled")) && s.started.is_some_and(|t| Local.timestamp_opt(t as i64, 0).single().is_some_and(|d| end_reached(d.hour() * 60 + d.minute(), now() - t + f64::from(d.second()), &end)))
    }

    /// The run has reached its end by itself: play the match to its end, then say how it went.
    pub fn finish(self: &Arc<Self>, why: &'static str, stay_off: bool) {
        {
            let mut s = self.st();
            (s.fin, s.planned) = (Some(why), why != "fin_login");
            if s.phase == "paused" {
                s.exit = "stop"; // it waits in the lobby and is ended there: as good as an end by itself
            }
        }
        let _ = self.stop(true, stay_off);
        // while the phone was gone there was no process, so nobody else says it
        let (fin, then) = { let mut s = self.st(); if s.pid.is_some() || s.fin.is_none() { return } (farewell(&mut s), s.after.take().filter(|_| s.planned)) };
        self.goodbye(fin, then);
    }
    fn goodbye(self: &Arc<Self>, fin: Option<Msg>, then: Option<&'static str>) {
        if let Some(text) = fin {
            self.alert(text, false, false);
        }
        if let Some(then) = then {
            self.emit(Event::Planned(then));
        }
    }

    /// `n` matches more, 0: only the running one, less: no end at all after all. `then`: what comes afterwards, only this once.
    pub fn stop_after(self: &Arc<Self>, n: i64, then: &str) -> Res {
        let then = ["mumu", "pc"].into_iter().find(|t| *t == then).unwrap_or("");
        let on = {
            let mut s = self.st();
            if s.pid.is_none() || !s.exit.is_empty() || !(s.want || s.phase == "stopping") {
                return Err(msg!("stopped"));
            }
            s.after = (n >= 0).then_some(then);
            s.limit = if n > 0 { s.session.len() as i64 + n + i64::from(s.idle_t.is_none()) } else { 0 };
            (n != 0 && s.phase == "stopping").then(|| {
                (s.want, s.fin, s.planned) = (true, None, false);
                s.manual_off_until.clear();
                if s.idle_t.is_none() { "match" } else { "lobby" }
            })
        };
        if n == 0 {
            self.finish("fin_limit", true);
        } else if let Some(p) = on {
            let _ = fs::remove_file(self.dir.join("stop.flag"));
            self.phase(p);
        }
        self.emit(Event::Changed);
        Ok(msg!("stops_after"))
    }

    /// Asked to stop: after the running match, or at once.
    pub fn stop(self: &Arc<Self>, graceful: bool, manual: bool) -> Res {
        let kill = {
            let mut s = self.st();
            s.want = false;
            if manual && (!graceful || s.fin.is_none()) {
                (s.after, s.planned) = (None, false); // somebody is there and wants something else
            }
            if manual && self.set.b("schedule.enabled") {
                s.manual_off_until = window_now(&self.set.get("schedule.windows")).unwrap_or_default();
            }
            match s.pid {
                None => {
                    s.started = None;
                    None
                }
                // the runner looks at the file in the lobby: it finishes the match and closes the result first
                Some(_) if graceful && matches!(s.phase, "match" | "stopping" | "lobby" | "searching") => {
                    // from here on it has a while to notice; during a match, also when asked twice, it has all the time it needs
                    if matches!(s.phase, "lobby" | "searching") {
                        s.idle_t = Some(now());
                    }
                    let _ = fs::write(self.dir.join("stop.flag"), "stop");
                    drop(s);
                    self.phase("stopping");
                    return Ok(msg!("stops_after"));
                }
                Some(pid) => Some(pid),
            }
        };
        match kill {
            Some(pid) => kill_tree(pid), // the reader thread notices the end and sets the phase
            None => self.phase("stopped"),
        }
        self.resume(None);
        Ok(msg!("stopped"))
    }

    pub fn close(&self) {
        let pid = { let mut s = self.st(); s.want = false; s.run += 1; s.pid.take() };
        let_go(&self.id);
        if let Some(p) = pid {
            kill_tree(p);
        }
    }

    // ------------------------------------------------------------ pause: the runner waits in the lobby while the file exists
    pub fn pause(self: &Arc<Self>, seconds: Option<f64>, why: &'static str) {
        {
            let mut s = self.st();
            if matches!(s.pause, "manual" | "power") && why == "break" {
                return;
            }
            (s.pause, s.pause_until) = (why, seconds.map(|x| now() + x));
        }
        let _ = fs::write(self.dir.join("pause.flag"), why);
        self.emit(Event::Changed);
    }
    pub fn paused_by_hand(&self) -> bool {
        self.st().pause == "manual"
    }
    pub fn resume(self: &Arc<Self>, only: Option<&str>) {
        {
            let mut s = self.st();
            if s.pause.is_empty() || only.is_some_and(|o| o != s.pause) {
                return;
            }
            (s.pause, s.pause_until) = ("", None);
        }
        let _ = fs::remove_file(self.dir.join("pause.flag"));
        self.emit(Event::Changed);
    }

    // ------------------------------------------------------------ the runner's output
    fn line(self: &Arc<Self>, line: &str) {
        if line.is_empty() {
            return;
        }
        self.st().last_out = now();
        if let Some(j) = line.strip_prefix("LIVE ") {
            if let Ok(v) = serde_json::from_str::<Value>(j) {
                // only what the window shows: clock, elixir, towers, crowns
                let v = json!({"iid": self.id, "k": v["k"], "e": v["e"], "tw": v["tw"], "cr": v["cr"]});
                { let mut s = self.st(); (s.live, s.live_t) = (Some(v.clone()), now()); }
                if let Some(m) = self.exciting(&v) {
                    self.emit(Event::Watch(m));
                }
                self.emit(Event::Live(v));
            }
            return;
        }
        // what the bot itself prints is for us only; the user's log gets Orange's own words
        if cfg!(debug_assertions) && !line.starts_with("TIMING") && !line.starts_with("tick ") && !line.starts_with("TAPLAT") {
            crate::store::log_to("entwicklung", &self.id, line);
        }
        if let Some(kind) = error_kind(line) {
            self.st().last_err = kind;
        }
        let unless_stopping = |p| if self.dir.join("stop.flag").exists() { "stopping" } else { p };
        if line.starts_with("match started") {
            { let mut s = self.st(); (s.unknown, s.live, s.idle_t, s.tense, s.told.0) = (0, None, None, None, false); }
            log(&self.id, "Match beginnt");
            self.phase(unless_stopping("match"));
        } else if line.starts_with("match over") {
            self.st().idle_t = Some(now());
            log(&self.id, "Match zu Ende");
            let me = self.clone();
            thread::spawn(move || { thread::sleep(Duration::from_millis(600)); me.after_match(); });
            self.phase(unless_stopping("lobby"));
        } else if line.starts_with("lobby -> ") {
            self.st().unknown = 0;
            self.phase(unless_stopping("searching"));
        } else if line.starts_with("result -> OK") || line.starts_with("resumed") {
            self.phase(unless_stopping("lobby"));
        } else if line.starts_with("paused at the lobby") {
            self.phase("paused");
        } else if line.starts_with("unknown screen") {
            let n = numbers(line).first().copied();
            let hit = { let mut s = self.st(); s.unknown = n.unwrap_or(s.unknown + 1); s.unknown >= self.set.i("recovery.unknown_limit").max(1) && s.phase != "recovering" };
            if hit && self.set.b("recovery.enabled") {
                let me = self.clone();
                thread::spawn(move || me.recover(msg!("why_unknown"), 1));
            }
        } else if line.starts_with("deck check ") {
            self.deck(!line.starts_with("deck check ok"));
        } else if line.starts_with("too many unknown screens") {
            self.st().exit = "unknown";
        } else if line.starts_with("deadline reached") {
            self.st().exit = "deadline";
        } else if line.starts_with("stop requested") {
            self.st().exit = "stop";
        }
    }

    fn ended(self: &Arc<Self>, run: u64) {
        let (then, done, unknown, err, fin) = {
            let mut s = self.st();
            if s.run != run {
                return;
            }
            s.pid = None;
            let fin = farewell(&mut s);
            let done = matches!(s.exit, "stop" | "deadline") || !s.want;
            let mut then = None;
            if done {
                (s.want, s.started) = (false, None);
                then = s.after.take().filter(|_| s.planned && !s.exit.is_empty());
            }
            (then, done, s.exit == "unknown", std::mem::take(&mut s.last_err), fin)
        };
        let _ = fs::remove_file(self.dir.join("stop.flag"));
        log(&self.id, &format!("Bot beendet{}{err}", if err.is_empty() { "" } else { ", " }));
        if done {
            let_go(&self.id);
            self.phase("stopped");
            self.goodbye(fin, then);
        } else if unknown {
            self.recover(msg!("why_unknown"), 1);
        } else {
            self.recover(msg!("why_ended"), 0);
        }
    }

    /// The runner always writes pictures and a trace. What the page needs of the trace is kept, the rest only with recording switched on.
    fn put_away(&self, rows: &[Value]) {
        let (on, to) = (self.set.b("record.enabled"), self.record_dirs());
        for d in fs::read_dir(self.run_dir()).into_iter().flatten().flatten() {
            let id = d.file_name().to_string_lossy().into_owned();
            let counts = rows.iter().rev().take(50).any(|r| course::pieces(r).iter().any(|p| p.0 == id));
            if counts {
                course::keep(&self.dir.join("verlauf.jsonl"), &id, &d.path().join("trace.jsonl"));
            }
            for f in ["trace.jsonl", "summary.json"] {
                let _ = fs::remove_file(d.path().join(f)); // a recording is pictures and nothing else
            }
            if counts && on {
                move_dir(&d.path(), &to[0].join(id));
            } else {
                let _ = fs::remove_dir_all(d.path());
            }
        }
        if on {
            self.sort_recordings(rows);
        }
    }
    /// Wins move to where they stay, and back when Supercell says it was none; then the oldest recordings go.
    fn sort_recordings(&self, rows: &[Value]) {
        let [last, wins] = self.record_dirs();
        if self.set.b("record.keep_wins") {
            for r in rows {
                let (from, to) = if r["result"] == "win" { (&last, &wins) } else { (&wins, &last) };
                for (id, _) in course::pieces(r) {
                    if from.join(&id).is_dir() {
                        move_dir(&from.join(&id), &to.join(&id));
                    }
                }
            }
        }
        matches::prune(&last, self.set.i("record.keep").max(1) as usize, self.set.i("record.keep_gb").max(1) as u64);
        matches::prune(&wins, 50, u64::MAX);
    }
    /// The matches since the start; true when one has been added.
    fn count(&self, rows: &[Value]) -> bool {
        let mut s = self.st();
        let Some(start) = s.started else { return false };
        let session: Vec<Value> = rows.iter().filter(|r| matches::ended(r).is_some_and(|t| t >= start.floor())).cloned().collect();
        let new = session.last().map(matches::key) != s.session.last().map(matches::key);
        s.session = session;
        new
    }

    fn after_match(self: &Arc<Self>) {
        let rows = self.rows();
        self.put_away(&rows);
        let Some(m) = rows.last().cloned().filter(|_| self.count(&rows)) else { return }; // too short to count, or already counted
        let (played, limit) = { let s = self.st(); (s.session.len() as i64, s.limit) };
        self.emit(Event::Match(m.clone()));
        self.look_for_trouble(&rows);
        let me = self.clone();
        thread::spawn(move || me.ask_supercell(m));
        if limit > 0 && played >= limit {
            self.finish("fin_limit", true); // so many and no more, even while the schedule would go on
            return;
        }
        if let Some(text) = self.over() {
            return self.stop_for_today(text);
        }
        let (every, min, after) = (self.set.i("breaks.long_every"), self.set.n("breaks.long_min"), self.set.n("breaks.after_match_s"));
        if every > 0 && min > 0.0 && played % every == 0 {
            self.pause(Some(min * 60.0), "break");
        } else if after > 0.0 {
            self.pause(Some(after), "break");
        }
    }
    /// A picture for the phone: only while the game is in front, before and after it is taken. Another app is nobody's business.
    pub fn picture(&self) -> Option<Vec<u8>> {
        let game = || self.emu.focus().is_some_and(|f| f.contains(GAME));
        game().then(|| self.emu.screenshot()).flatten().filter(|_| game())
    }
    /// Something about the last matches is not as it should be; said once a day.
    fn look_for_trouble(self: &Arc<Self>, rows: &[Value]) {
        if self.st().session.len() < 3 {
            return; // what was yesterday may be over
        }
        let quiet: Vec<f64> = rows[rows.len().saturating_sub(5)..].iter().map(|r| self.course(r)["quiet"].as_f64().unwrap_or(0.0)).collect();
        let odd = events::odd(rows, &quiet);
        let new = {
            let mut s = self.st();
            s.odd = odd.clone();
            odd.filter(|_| std::mem::replace(&mut s.odd_said, matches::today()) != matches::today())
        };
        if let Some(m) = new {
            self.alert(m, false, false);
        }
    }
    /// Overtime, or level near the end with a tower on both sides that is nearly gone. For two seconds, for towers are misread at times.
    fn exciting(&self, v: &Value) -> Option<Msg> {
        if !self.set.b("remote_exciting") {
            return None;
        }
        let m = tense(v);
        let mut s = self.st();
        if m.is_none() {
            s.tense = None;
            return None;
        }
        let since = *s.tense.get_or_insert(now());
        if s.told.0 || now() - since < 2.0 || now() - s.told.1 < 1800.0 {
            return None;
        }
        s.told = (true, now());
        m
    }
    fn deck(self: &Arc<Self>, bad: bool) {
        let before = std::mem::replace(&mut self.st().deck_bad, bad);
        if bad && !before {
            self.alert(msg!("deck_other"), false, false);
        }
        self.emit(Event::Changed);
    }
    /// Opens the game's own link for this deck; the game asks before it takes it.
    pub fn deck_fix(self: &Arc<Self>) -> Result<(), Msg> {
        if { let s = self.st(); (s.phase != "stopped" && s.phase != "paused") || s.tag_busy } {
            return Err(msg!("tag_playing"));
        }
        let _g = self.one_at_a_time();
        if !self.emu.ensure_ready(&|| true) {
            return Err(msg!("no_emulator"));
        }
        if let Some(m) = self.neighbour() {
            return Err(m);
        }
        self.emu.show_window();
        self.emu.adb(&["shell", "am", "start", "-a", "android.intent.action.VIEW", "-p", GAME, "-d", DECK_LINK], 20).ok_or(msg!("no_emulator"))?;
        self.deck(false);
        Ok(())
    }

    /// What would keep the bot from starting, as far as one can tell without starting MuMu.
    pub fn not_ready(&self) -> Option<Msg> {
        if let Err(m) = crate::login::check() {
            return Some(m);
        }
        if bot_dir(&self.set).and_then(|d| python(&self.set, &d)).is_none() {
            return Some(msg!("no_bot"));
        }
        if let Some(b) = self.st().block.as_ref().filter(|b| b.kind == "version") {
            return Some(b.text.clone());
        }
        self.emu.detect();
        if self.emu.has_own_device() {
            if !self.emu.online() && !self.emu.connect() {
                return Some(msg!("no_emulator"));
            }
        } else if !self.emu.installed() {
            return Some(msg!("plan_mumu"));
        }
        let known = self.set.get("game_versions")[&self.id].as_str().unwrap_or("").to_string();
        let ver = if self.emu.online() { self.emu.game_version() } else { String::new() };
        (!ver.is_empty() && !known.is_empty() && ver != known).then(|| msg!("new_version"))
    }

    /// The limit that ends this run.
    fn over(&self) -> Option<Msg> {
        let hit = rules_hit(&self.set, &self.today());
        rule_now(hit, &mut self.st().waived)
    }
    /// Whether what has ended the day still holds: it is the same day, and nobody has changed the limit.
    fn still(&self, b: &Block) -> bool {
        b.day == matches::today() && match b.text.k.as_str() {
            "stop_low" => self.set.i("trophies.min") > 0 && b.text.a.get("n").and_then(Value::as_i64) <= Some(self.set.i("trophies.min")),
            "stop_trophies" => self.set.i("rules.trophy_goal") > 0 && b.text.a.get("n").and_then(Value::as_i64) >= Some(self.set.i("rules.trophy_goal")),
            k => rules_hit(&self.set, &self.today()).iter().any(|m| m.k == k),
        }
    }
    /// Lets go of a limit that no longer holds. Before the schedule starts: true when one of today's stands in its way, which the window then shows.
    pub fn day_is_over(self: &Arc<Self>, starts: bool) -> bool {
        let old = self.st().block.clone().filter(|b| b.kind == "rule");
        if old.is_some_and(|b| !self.still(&b)) {
            self.st().block = None;
            self.changed();
        }
        let Some(text) = rules_hit(&self.set, &self.today()).into_iter().next().filter(|_| starts) else { return false };
        {
            let mut s = self.st();
            if s.block.as_ref().is_some_and(|b| b.kind != "rule") {
                return true; // something else has to be looked after first
            }
            s.block = Some(rule_block(&text));
        }
        self.changed();
        true
    }

    fn stop_for_today(self: &Arc<Self>, text: Msg) {
        { let mut s = self.st(); (s.planned, s.block) = (true, Some(rule_block(&text))); }
        let _ = self.stop(true, false);
        self.alert(text, false, false);
    }

    // ------------------------------------------------------------ trophies (official API)
    pub fn refresh_player(self: &Arc<Self>) -> Result<Value, Msg> {
        let (tag, key) = (self.tag(), self.set.s("trophies.api_key"));
        let p = trophies::player(&tag, &key)?;
        trophies::note(&self.dir, &p);
        let shown = json!({"name": p["name"], "trophies": p["trophies"], "tag": p["tag"]});
        self.st().player = Some(shown.clone());
        match p["deck"].as_array().filter(|d| d.len() == 8).map(|d| d.iter().filter(|c| c.as_str().is_some_and(|c| DECK.contains(&c))).count()) {
            Some(n) => self.deck(n < 8),
            None => self.emit(Event::Changed),
        }
        Ok(shown)
    }
    /// Trophies won since the first measurement of today.
    pub fn trophies_today(&self) -> Option<i64> {
        let midnight = Local::now().date_naive().and_hms_opt(0, 0, 0)?.and_local_timezone(Local).earliest()?.timestamp();
        let t: Vec<i64> = self.trophy_log().iter().filter(|r| r["ts"].as_i64().unwrap_or(0) >= midnight).filter_map(|r| r["trophies"].as_i64()).collect();
        Some(t.last()? - t.first()?)
    }
    /// Supercell needs a moment until it knows about a match: then come trophies, opponent and the real result.
    fn ask_supercell(self: &Arc<Self>, mut m: Value) {
        let (tag, key) = (self.tag(), self.set.s("trophies.api_key"));
        for wait in if tag.is_empty() || key.is_empty() { &[][..] } else { &[25, 30, 60] } {
            thread::sleep(Duration::from_secs(*wait));
            self.trophy_check();
            if battles::fetch(&self.dir, &tag, &key).is_ok_and(|n| n > 0) {
                let rows = self.rows();
                self.count(&rows);
                if self.set.b("record.enabled") {
                    self.sort_recordings(&rows);
                }
                self.emit(Event::Stats);
                if let Some(text) = self.over().filter(|_| self.running() && self.st().want) {
                    self.stop_for_today(text);
                }
                if let Some(r) = rows.iter().rev().find(|r| matches::key(r) == matches::key(&m)).filter(|r| !r["opp"].is_null()).cloned() {
                    m = r;
                    break;
                }
            }
        }
        self.emit(Event::Result(m));
    }
    fn trophy_check(self: &Arc<Self>) {
        let Ok(p) = self.refresh_player() else { return };
        if !self.running() || !self.st().want {
            return;
        }
        let (now, low, goal) = (p["trophies"].as_i64().unwrap_or(0), self.set.i("trophies.min"), self.set.i("rules.trophy_goal"));
        let gain = self.trophies_today().unwrap_or(0);
        let waived = self.st().waived.clone();
        let holds = |k: &str| !waived.iter().any(|w| w == k);
        if low > 0 && now < low && holds("stop_low") {
            self.stop_for_today(msg!("stop_low", n = low));
        } else if goal > 0 && gain >= goal && holds("stop_trophies") {
            self.stop_for_today(msg!("stop_trophies", n = gain));
        }
    }

    // ------------------------------------------------------------ watching and restarting
    fn watch(self: &Arc<Self>) {
        let over = { let s = self.st(); s.pause_until.is_some_and(|t| now() >= t).then_some(s.pause) };
        if let Some(p) = over {
            self.resume(Some(p));
        }
        // without recording the pictures go at once, not only after the match
        if self.running() && !self.set.b("record.enabled") {
            for f in fs::read_dir(self.run_dir()).into_iter().flatten().flatten().flat_map(|d| fs::read_dir(d.path())).flatten().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "jpg")) {
                let _ = fs::remove_file(f.path());
            }
        }
        // asked to stop, no match running, and still not in the lobby after 3 minutes, or silent in the middle of a match: end it here
        let hang = self.set.n("recovery.hang_s").max(30.0);
        let stuck = { let s = self.st(); (s.phase == "stopping" && (s.idle_t.is_some_and(|t| now() - t > 180.0) || now() - s.last_out > hang)).then_some(s.pid).flatten() };
        if let Some(pid) = stuck {
            kill_tree(pid);
        }
        let (busy, silent, screen, power) = {
            let mut s = self.st();
            let busy = s.pid.is_some() && s.want;
            let (screen, power) = (busy && now() - s.screen_t > 60.0, busy && now() - s.power_t > 60.0);
            if screen { s.screen_t = now(); }
            if power { s.power_t = now(); }
            (busy, now() - s.last_out, screen, power)
        };
        if power && !self.emu.plays_in_mumu() {
            self.check_power();
        }
        if !busy || !self.set.b("recovery.enabled") || matches!(self.st().phase, "paused" | "recovering") {
            return;
        }
        let begins = self.st().phase == "starting"; // loading takes a while, but not for ever
        if screen && !begins {
            if !self.emu.screen_ok() {
                self.emu.force_screen();
            }
            // another app in front twice in a row: bring the game back
            let away = self.emu.focus().is_some_and(|f| !f.contains(GAME));
            let twice = { let mut s = self.st(); s.away = if away { s.away + 1 } else { 0 }; s.away >= 2 };
            if twice {
                self.st().away = 0;
                return self.recover(msg!("why_away"), 1);
            }
        }
        if silent > if begins { hang * 2.0 } else { hang } {
            self.recover(msg!("why_silent"), 0);
        }
    }

    fn check_power(self: &Arc<Self>) {
        let Some(p) = self.emu.power().filter(|_| self.set.b("power.enabled")) else { return };
        let (low, hot, why) = (self.set.i("power.min_battery"), self.set.n("power.max_temp"), self.st().pause);
        if !matches!(why, "power" | "manual") && ((p.level < low && !p.charging) || p.temp >= hot || p.thermal >= 3) {
            self.pause(None, "power");
            self.alert(if p.level < low && !p.charging { msg!("pause_battery", n = p.level) } else { msg!("pause_hot", n = p.temp.round() as i64) }, false, false);
        } else if why == "power" && (p.level >= low + 10 || p.charging) && p.temp <= hot - 4.0 && p.thermal < 2 {
            self.resume(Some("power"));
        }
    }

    /// level 0 restarts the bot, 1 the game, 2 the emulator; repeated trouble within 10 minutes climbs.
    fn recover(self: &Arc<Self>, why: Msg, level: usize) {
        let old = {
            let mut s = self.st();
            if s.phase == "recovering" || !s.want {
                return;
            }
            s.recoveries.retain(|t| now() - t < 3600.0);
            s.recoveries.push(now());
            s.run += 1; // whatever the old runner still says no longer counts
            s.phase = "recovering"; // set here, so two causes at once count as one
            s.pid.take()
        };
        if let Some(p) = old {
            kill_tree(p);
        }
        let (hour, recent) = { let s = self.st(); (s.recoveries.len() as i64, s.recoveries.iter().filter(|t| now() - **t < 600.0).count()) };
        if !self.set.b("recovery.enabled") || hour > self.set.i("recovery.max_per_hour") {
            let text = msg!("gave_up");
            self.st().block = Some(Block { kind: "recovery", text: text.clone(), day: String::new(), version: String::new() });
            self.alert(text.clone(), true, false);
            let _ = self.halt(text);
            return;
        }
        self.emit(Event::Phase("recovering"));
        let shot = why.k != "why_away";
        self.alert(why, shot, true);
        let mut turn = Some(self.one_at_a_time());
        let level = (level + recent.saturating_sub(2)).min(if self.emu.plays_in_mumu() { 2 } else { 1 });
        if level == 2 {
            self.emu.restart_instance(&|| self.st().want);
        }
        if level >= 1 && self.emu.ensure_ready(&|| self.st().want) {
            self.emu.restart_game();
            thread::sleep(Duration::from_secs(30));
        }
        // a loose cable, the Wi-Fi or a phone that restarts: it may be back in a moment, and nobody is there to press start
        let end = now() + 900.0;
        while self.st().want && !self.emu.ensure_ready(&|| self.st().want) && now() < end {
            drop(turn.take()); // the other accounts need not wait for this phone
            for _ in 0..15 {
                if self.st().want { thread::sleep(Duration::from_secs(1)); }
            }
            turn = Some(self.one_at_a_time());
        }
        if !self.st().want {
            let_go(&self.id);
            return self.phase("stopped");
        }
        if let Err(t) = self.spawn() {
            // the schedule tries it again later, as after a start that has failed
            { let mut s = self.st(); if s.by_schedule { (s.tries, s.next_try) = (1, now() + 900.0); } }
            self.alert(t, false, false);
        }
    }

    // ------------------------------------------------------------ for the window
    pub fn status(&self) -> Value {
        let s = self.st();
        json!({
            "id": self.id, "name": self.set.account(&self.id)["name"], "phase": s.phase, "running": s.pid.is_some(), "session": matches::summarize(&s.session), "limit": s.limit,
            "block": s.block.as_ref().map(|b| json!({"text": b.text})), "error": s.error,
            "pause": s.pause, "pause_left": s.pause_until.map(|t| (t - now()).max(0.0) as i64),
            "live": s.live.as_ref().filter(|_| now() - s.live_t < 8.0), "player": s.player,
            "tag_busy": s.tag_busy, "then": s.after.filter(|t| !t.is_empty()), "deck_bad": s.deck_bad.then_some(true), "odd": s.odd // the page asks for null
        })
    }
}

/// Why the run is over and how it went, said once.
fn farewell(s: &mut State) -> Option<Msg> {
    s.fin.take().map(|k| { let x = matches::summarize(&s.session); msg!(k, n = x["matches"], w = x["wins"], l = x["losses"]) })
}
fn rule_block(text: &Msg) -> Block {
    Block { kind: "rule", text: text.clone(), day: matches::today(), version: String::new() }
}

/// Should Orange itself crash or be killed, Windows ends the bot with it instead of letting it play on unattended.
fn tie_to_app(child: &std::process::Child) {
    use std::{mem, os::windows::io::AsRawHandle, ptr, sync::OnceLock};
    use windows_sys::Win32::System::JobObjects::*;
    static JOB: OnceLock<usize> = OnceLock::new();
    // SAFETY: the job handle is created once and never closed by us, the struct is plain data of the size we pass
    unsafe {
        let job = *JOB.get_or_init(|| {
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, ptr::from_ref(&info).cast(), mem::size_of_val(&info) as u32);
            job as usize
        });
        if AssignProcessToJobObject(job as _, child.as_raw_handle() as _) == 0 {
            log("app", "Bot nicht an die App gebunden");
        }
    }
}

/// The runner may still be writing its last line there, so it is tried a few times.
fn move_dir(from: &Path, to: &Path) {
    let _ = to.parent().map(fs::create_dir_all);
    for _ in 0..10 {
        if fs::rename(from, to).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// The runner starts ffmpeg and adb: end the whole tree.
fn kill_tree(pid: u32) {
    run(Path::new(r"C:\Windows\System32\taskkill.exe"), &["/T", "/F", "/PID", &pid.to_string()], 15);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_may_cross_midnight() {
        let w = json!([["14:00", "18:00"], ["22:30", "01:00"], ["kaputt", "x"]]);
        assert_eq!(in_window(14 * 60, &w).as_deref(), Some("18:00"));
        assert_eq!(in_window(18 * 60, &w), None);
        assert_eq!(in_window(23 * 60, &w).as_deref(), Some("01:00"));
        assert_eq!(in_window(30, &w).as_deref(), Some("01:00"));
        assert_eq!(in_window(61, &w), None);
    }

    #[test]
    fn the_next_start_is_found() {
        let w = json!([["14:00", "18:00"], ["22:30", "01:00"], ["kaputt", "x"]]);
        assert_eq!(next_start(13 * 60 + 50, &w), Some(("14:00".into(), 10)));
        assert_eq!(next_start(14 * 60, &w), Some(("22:30".into(), 510)));
        assert_eq!(next_start(23 * 60, &w), Some(("14:00".into(), 900)));
        assert_eq!(next_start(5, &json!([["00:05", "00:05"]])), Some(("00:05".into(), 1440)));
        assert_eq!(next_start(5, &json!([])), None);
        // a window that never ends is a new one every day
        let now = minute_now();
        let end = format!("{:02}:{:02}", now / 60, now % 60);
        assert_eq!(window_now(&json!([[end, end]])), Some(format!("{} {end}", Local::now().date_naive() + chrono::Days::new(1))));
    }

    /// A phone that is hot or nearly empty rests until it is better; the short break after a match must not end that.
    #[test]
    fn a_break_does_not_end_the_rest_of_a_hot_phone() {
        let p = std::env::temp_dir().join(format!("orange-rest-{}.json", std::process::id()));
        let id = format!("rest{}", std::process::id());
        let b = Bot::new(&id, Arc::new(Settings::load(p.clone())), Arc::new(|_, _| {}));
        b.pause(None, "power");
        b.pause(Some(5.0), "break");
        let is = { let s = b.st(); (s.pause, s.pause_until) };
        assert_eq!(is, ("power", None));
        b.pause(None, "manual"); // by hand still counts more
        assert!(b.paused_by_hand());
        let _ = (fs::remove_dir_all(&b.dir), fs::remove_file(p));
    }

    #[test]
    fn an_exciting_match_is_noticed() {
        let v = |k: i64, tw: [f64; 6], cr: [i64; 2]| tense(&json!({"k": k, "tw": tw, "cr": cr})).map(|m| m.k).unwrap_or_default();
        let full = [1.0; 6];
        assert_eq!(v(3640, full, [1, 1]), "watch_over");
        assert_eq!(v(3639, full, [1, 1]), "");
        assert_eq!(v(2400, [0.2, 1.0, 1.0, 0.9, 1.0, 0.26], [0, 0]), "watch_close");
        assert_eq!(v(2400, [0.2, 1.0, 1.0, 0.9, 1.0, 0.26], [1, 0]), "");
        assert_eq!(v(2400, [0.0, 1.0, 1.0, 0.9, 1.0, 0.26], [0, 0]), ""); // gone is not weak
        assert_eq!(v(2399, [0.2, 1.0, 1.0, 0.9, 1.0, 0.26], [0, 0]), "");
        assert_eq!(v(2400, [1.0, 0.1, 1.0, 1.0, 0.1, 1.0], [0, 0]), ""); // kings do not count
        assert_eq!(tense(&json!({"k": 4000, "tw": null, "cr": null})), None);
    }

    #[test]
    fn one_device_plays_for_one_account() {
        assert_eq!((take("a1", "GERAET-X"), take("a2", "GERAET-X"), take("a2", "GERAET-Y")), (Ok(()), Err("a1".into()), Ok(())));
        assert_eq!((take("a1", "GERAET-X"), take("a1", "GERAET-Y")), (Ok(()), Err("a2".into()))); // again after a restart; what it had it keeps
        let_go("a1");
        assert_eq!(take("a2", "GERAET-X"), Ok(()));
        let_go("a2");
    }

    #[test]
    fn an_end_after_midnight_means_tomorrow() {
        let h = 3600.0;
        assert!(!end_reached(20 * 60, 0.0, "01:00")); // started at 20:00, plays on until one
        assert!(!end_reached(20 * 60, 4.9 * h, "01:00"));
        assert!(end_reached(20 * 60, 5.0 * h, "01:00"));
        assert!(!end_reached(20 * 60, 3.9 * h, "23:59"));
        assert!(end_reached(20 * 60, 4.0 * h, "23:59"));
        assert!(!end_reached(20 * 60, 9.0 * h, "kaputt"));
    }

    #[test]
    fn limits_stop_at_the_right_match() {
        let p = std::env::temp_dir().join(format!("orange-rule-{}.json", std::process::id()));
        let s = Settings::load(p.clone());
        let r = |x: &str| json!({ "result": x });
        let rule_hit = |s: &Settings, rows: &[Value]| rules_hit(s, rows).into_iter().next();
        assert_eq!(rule_hit(&s, &[r("loss"), r("loss"), r("loss")]), None); // everything off by default
        s.update(json!({"rules": {"loss_streak": 3, "win_goal": 2}}));
        assert_eq!(rule_hit(&s, &[r("loss"), r("loss"), r("win"), r("loss")]), None);
        assert_eq!(rule_hit(&s, &[r("win"), r("loss"), r("loss"), r("loss")]).unwrap().k, "stop_streak");
        assert_eq!(rule_hit(&s, &[r("win"), r("win")]).unwrap().k, "stop_wins");
        s.update(json!({"rules": {"loss_streak": 0, "win_goal": 0}, "schedule": {"daily_limit": 2}}));
        assert_eq!(rule_hit(&s, &[r("win"), r("draw")]).unwrap().k, "stop_daily");
        // started in spite of it: this limit rests until it was no longer reached, the others hold
        s.update(json!({"rules": {"loss_streak": 2, "win_goal": 2}, "schedule": {"daily_limit": 0}}));
        let mut waived = vec!["stop_streak".to_string()];
        let mut day = vec![r("loss"), r("loss")];
        let mut next = |x: &str| { day.push(r(x)); rule_now(rules_hit(&s, &day), &mut waived).map(|m| m.k) };
        assert_eq!([next("loss"), next("win"), next("loss")], [None, None, None]);
        assert_eq!((next("loss").as_deref(), next("win").as_deref()), (Some("stop_streak"), Some("stop_wins")));
        let _ = fs::remove_file(p);
    }

    #[test]
    fn the_log_names_errors_in_plain_words() {
        for (line, kind) in [("torch.cuda.OutOfMemoryError: CUDA out of memory. Tried", "Speicher voll"), ("ModuleNotFoundError: No module named 'torch'", "Teile fehlen"), ("  File \"C:/x.py\", ValueError", ""), ("RuntimeError: hog26-specialist2.pt", "Programmfehler"), ("prune error OSError(13)", ""), ("OSError: [Errno 28] No space left on device: 'x'", "Festplatte voll")] {
            assert_eq!(error_kind(line).unwrap_or(""), kind, "{line}");
        }
    }
}
