//! Keeps the PCs of one account alike: settings, presets, own skins and the matches (design/konten.md, "Sync"). Off until the user switches it on.
//! Only what is named here ever leaves this PC: FIELDS of the settings, the presets, the files of own skins, and of a match what `pack` takes.
//! Matches only come together when they are of the same game account; the service sees a mark made from the tag, never the tag (`Owner`).
//! Deleting it all at the service begins with the settings, so whoever finds those deleted, or begun anew, stops and keeps what it has (`since`).
//! Nothing here is ever lost: a file is only replaced by one that is complete and sound, the bot's own lines stay as they are, and what cannot be decided stays twice.
use crate::{
    app::app,
    login::{self, Failure},
    skins,
    store::{data_dir, log, now, Settings, LANGS},
    trophies,
};
use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::Emitter;

/// The settings that go along, one by one. A new setting stays on its PC until it is put here or into STAYS; a test asks for that.
const FIELDS: [&str; 44] = [
    "lang", "theme", "skin", "skin_turn", "home_view", "home_chart", "intro", "season", "stop_at", "run_limit", "schedule.windows", "schedule.daily_limit",
    "breaks.after_match_s", "breaks.long_every", "breaks.long_min", "rules.loss_streak", "rules.balance", "rules.win_goal", "rules.trophy_goal",
    "record.enabled", "record.keep", "record.keep_gb", "record.keep_wins", "recovery.enabled", "power.enabled", "power.min_battery", "power.max_temp", "trophies.min",
    "sound.enabled", "sound.volume", "keep_awake", "desktop_notify", "close_to_tray", "remote_matches", "remote_incidents", "remote_exciting", "shots_min",
    "quiet.enabled", "quiet.from", "quiet.to", "hotkeys.enabled", "hotkeys.pause", "hotkeys.stop", "hotkeys.mini",
];
/// What the service takes in one piece.
pub const MAX: usize = 2_000_000;
const TRIES: usize = 6;
/// When something was set before anybody wrote down when: more than never touched (0), less than any time.
const OLD: i64 = 1;

/// Tells contents apart (FNV-1a), nothing more.
pub fn hash(text: &str) -> String {
    format!("{:016x}", text.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)))
}
fn millis() -> i64 {
    (now() * 1000.0) as i64
}
/// Replaces a file by a complete one that has reached the disk.
fn replace(p: &Path, text: &[u8], time: Option<SystemTime>) -> std::io::Result<()> {
    let tmp = p.with_extension("neu");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(text)?;
    if let Some(t) = time {
        f.set_modified(t)?;
    }
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, p)
}
fn stamp(p: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

// ---------------------------------------------------------------- settings and presets: of every value the one changed last
/// A value and when it was changed; null: the preset is gone.
type Fields = BTreeMap<String, (Value, i64)>;
type Values = BTreeMap<String, Value>;

fn settings_now(s: &Settings) -> Values {
    // a skin that changes by itself on every PC is nobody's choice
    let turns = s.s("skin_turn") != "off";
    FIELDS.iter().filter(|k| **k != "skin" || !turns).map(|k| (k.to_string(), s.get(k))).collect()
}
fn plans_now(s: &Settings) -> Values {
    s.get("presets").as_array().into_iter().flatten().filter_map(|p| Some((p["id"].as_str().filter(|i| plain(i))?.to_string(), p.clone()))).collect()
}
fn plain(t: &str) -> bool {
    !t.is_empty() && t.len() <= 24 && t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}
fn clock(v: &Value) -> bool {
    v.as_str().is_some_and(|t| t.len() == 5 && chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok())
}
/// Would the pages have set this value too? Numbers are kept within bounds by the settings themselves.
fn good(k: &str, v: &Value, normal: &Value) -> bool {
    let word = |max: usize| v.as_str().is_some_and(|t| t.len() <= max && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'+'));
    std::mem::discriminant(v) == std::mem::discriminant(normal) && match k {
        "lang" => v.as_str().is_some_and(|l| LANGS.contains(&l)),
        "schedule.windows" => v.as_array().is_some_and(|w| w.len() <= 6 && w.iter().all(|w| w.as_array().is_some_and(|w| w.len() == 2 && w.iter().all(clock)))),
        _ if clock(normal) => clock(v),
        _ => !v.is_string() || word(24),
    }
}
fn good_plan(id: &str, v: &Value) -> bool {
    v.is_null() || (plain(id) && v["id"] == id && v["name"].as_str().is_some_and(|n| n.chars().count() <= 40) && v["set"].is_object() && v.to_string().len() <= 4000)
}

/// Notes what has changed since the last look. `normal`: how the settings come (presets have none).
/// `boot`: the first look since the start. What has gone back to how it comes while Orange was closed was lost with the file, nobody has chosen that.
fn track(f: &mut Fields, vals: &Values, normal: Option<&Values>, fresh: bool, boot: bool, t: i64) -> bool {
    let mut any = false;
    for (k, v) in vals {
        let untouched = normal.is_some_and(|n| n.get(k) == Some(v));
        let at = match f.get(k) {
            Some((old, _)) if old == v => continue,
            Some(_) if boot && untouched => 0,
            Some((old, _)) if k == "lang" && old == "" => OLD, // the language Orange has found itself
            Some((_, at)) => t.max(at + 1), // later than what it replaces, whatever the clocks say
            None if untouched => 0,
            None if fresh || normal.is_some() => OLD,
            None => t,
        };
        f.insert(k.clone(), (v.clone(), at));
        any = true;
    }
    if normal.is_none() {
        let gone: Vec<(String, i64)> = f.iter().filter(|(k, v)| !v.0.is_null() && !vals.contains_key(*k)).map(|(k, v)| (k.clone(), v.1)).collect();
        for (k, at) in gone {
            if boot { f.remove(&k); } else { f.insert(k, (Value::Null, t.max(at + 1))); }
            any = true;
        }
    }
    any
}
/// What nobody has touched is not told to anybody, so it never wins over a choice.
fn told(f: &Fields) -> Fields {
    f.iter().filter(|x| x.1 .1 > 0).map(|(k, v)| (k.clone(), v.clone())).collect()
}
/// Both sides together. Two changes of the same moment: the one that was there first stays.
fn merge(mine: &Fields, theirs: &Fields) -> Fields {
    let mut out = theirs.clone();
    for (k, m) in told(mine) {
        if out.get(&k).is_none_or(|t| m.1 > t.1) {
            out.insert(k, m);
        }
    }
    out
}
/// Made up whenever it all begins at the service.
fn since(d: &Value) -> Option<&str> {
    d["since"].as_str().filter(|s| (1..=40).contains(&s.len()))
}
fn read_fields(v: &Value) -> Fields {
    v["fields"].as_object().into_iter().flatten().filter(|(k, _)| k.len() <= 64).filter_map(|(k, v)| {
        let [x, at] = v.as_array()?.as_slice() else { return None };
        Some((k.clone(), (x.clone(), at.as_i64().filter(|t| (0..1 << 52).contains(t))?)))
    }).take(1000).collect()
}

// ---------------------------------------------------------------- matches: all there are
/// What goes along of a match, the rest says how the bot plays.
fn pack(r: &Value) -> Value {
    let mut o = json!({"n": r["ticks"], "c": [r["crowns_own"], r["crowns_enemy"]], "h": TOWERS.map(|t| r["tower_hp"][t].clone())});
    for (to, from) in [("i", "match_id"), ("s", "result_source"), ("g", "guessed")] {
        if !r[from].is_null() {
            o[to] = r[from].clone();
        }
    }
    o
}
const TOWERS: [&str; 6] = ["own_left", "own_right", "own_king", "enemy_left", "enemy_right", "enemy_king"];
fn number(v: &Value, max: f64) -> Option<Value> {
    v.as_f64().filter(|n| (0.0..=max).contains(n)).map(|_| v.clone())
}
/// A match from another PC as a line of the log; None when it makes no sense.
fn unpack(key: &str, v: &Value) -> Option<Value> {
    let (date, t) = key.split_once(' ').filter(|_| key_of(key))?;
    let mut r = json!({"t": t, "ticks": number(&v["n"], 1e5)?, "crowns_own": number(&v["c"][0], 3.0)?, "crowns_enemy": number(&v["c"][1], 3.0)?, "tower_hp": {}, "date": date});
    for (i, k) in TOWERS.iter().enumerate() {
        if let Some(h) = number(&v["h"][i], 1e5) {
            r["tower_hp"][k] = h;
        }
    }
    if let Some(id) = v["i"].as_str().filter(|i| crate::matches::valid_id(i)) {
        r["match_id"] = json!(id);
    }
    if let Some(s) = v["s"].as_str().filter(|s| s.len() <= 24 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        r["result_source"] = json!(s);
    }
    if v["g"] == true {
        r["guessed"] = json!(true);
    }
    Some(r)
}
fn key_of(k: &str) -> bool {
    k.len() == 19 && chrono::NaiveDateTime::parse_from_str(k, "%Y-%m-%d %H:%M:%S").is_ok()
}
/// Supercell's word for a match: the crowns and the trophies. Who the opponent was stays on the PC that played.
fn pack_battle(b: &Value) -> Value {
    json!({"c": b["crowns"], "d": b["change"]})
}
fn unpack_battle(time: &str, v: &Value) -> Option<Value> {
    if time.len() > 24 || !time.is_ascii() || chrono::NaiveDateTime::parse_from_str(time, "%Y%m%dT%H%M%S%.fZ").is_err() {
        return None;
    }
    Some(json!({"time": time, "crowns": [number(&v["c"][0], 3.0)?, number(&v["c"][1], 3.0)?], "change": v["d"].as_i64().filter(|d| d.abs() <= 1000)}))
}

struct Line<'a> {
    key: Option<String>, // date and time
    dated: bool,         // the bot itself wrote the date down
    row: Value,
    raw: &'a [u8],
}
/// The lines of the bot's log as they are, with the day of old ones worked out the way `matches::read` does it.
fn lines(raw: &[u8], time: SystemTime) -> Vec<Line<'_>> {
    let mut all: Vec<Line> = raw.split(|b| *b == b'\n').filter(|l| !l.trim_ascii().is_empty()).map(|raw| Line { key: None, dated: false, row: serde_json::from_slice(raw).ok().filter(Value::is_object).unwrap_or(Value::Null), raw }).collect();
    let mut day = DateTime::<Local>::from(time).date_naive();
    let mut prev: Option<String> = None;
    for l in all.iter_mut().rev().filter(|l| !l.row.is_null()) {
        let t = l.row["t"].as_str().unwrap_or("").to_string();
        if let Some(d) = l.row["date"].as_str().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
            (day, l.dated) = (d, true);
        } else {
            if prev.as_ref().is_some_and(|p| t > *p) {
                day = day.pred_opt().unwrap_or(day);
            }
            l.row["guessed"] = json!(true);
        }
        l.key = Some(format!("{} {t}", day.format("%Y-%m-%d"))).filter(|k| key_of(k));
        prev = Some(t);
    }
    all
}
/// The log with the matches of other PCs in their places. The days of old lines hang on the lines behind them, so nothing goes in there. None: nothing to add.
fn weave(raw: &[u8], time: SystemTime, add: &BTreeMap<String, Value>) -> Option<Vec<u8>> {
    let own = lines(raw, time);
    let have: BTreeSet<&String> = own.iter().filter_map(|l| l.key.as_ref()).collect();
    let floor = own.iter().rposition(|l| !l.row.is_null() && !l.dated).map_or(0, |i| i + 1);
    let first = own[floor..].iter().find_map(|l| l.key.as_ref()).filter(|_| floor > 0);
    if floor > 0 && first.is_none() {
        return None;
    }
    let mut new = add.iter().filter(|(k, _)| !have.contains(k) && first.is_none_or(|f| *k > f)).peekable();
    new.peek()?;
    let mut out: Vec<u8> = Vec::with_capacity(raw.len() + add.len() * 200);
    for (i, l) in own.iter().enumerate() {
        while let Some((_, r)) = new.next_if(|(k, _)| i >= floor && l.key.as_ref().is_some_and(|x| *k < x)) {
            out.extend(format!("{r}\n").bytes());
        }
        out.extend(l.raw);
        out.push(b'\n');
    }
    new.for_each(|(_, r)| out.extend(format!("{r}\n").bytes()));
    Some(out)
}

/// The matches of one month: from both sides, by time.
#[derive(Default, Clone, PartialEq)]
struct Month {
    rows: Values,
    battles: Values,
}
impl Month {
    fn read(v: &Value) -> Month {
        let part = |k: &str| v[k].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())).collect();
        Month { rows: part("rows"), battles: part("battles") }
    }
    fn json(&self) -> Value {
        json!({"orange": 1, "rows": self.rows, "battles": self.battles})
    }
    fn hash(&self) -> String {
        hash(&self.rows.keys().chain(self.battles.keys()).map(|k| format!("{k}\n")).collect::<String>())
    }
    /// What the other has and this one lacks.
    fn lacks(&self, o: &Month) -> Month {
        let less = |a: &Values, b: &Values| b.iter().filter(|(k, _)| !a.contains_key(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        Month { rows: less(&self.rows, &o.rows), battles: less(&self.battles, &o.battles) }
    }
    fn add(&mut self, o: Month) {
        self.rows.extend(o.rows);
        self.battles.extend(o.battles);
    }
    fn empty(&self) -> bool {
        self.rows.is_empty() && self.battles.is_empty()
    }
}

/// Whose matches they are: a mark of the game account, or one made up on this PC as long as its tag is not known.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Owner {
    mark: String,
    moves: BTreeMap<String, String>, // made-up marks whose matches at the service go over to a real one
    others: BTreeMap<String, BTreeSet<String>>, // matches in the log here from when another game account played under this number
}
fn mark_of(tag: &str) -> String {
    let suite = rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256;
    let h = suite.tls13().expect("TLS 1.3").common.hash_provider.hash(format!("orange:spielkonto:1:{tag}").as_bytes());
    format!("t{}", h.as_ref()[..12].iter().map(|b| format!("{b:02x}")).collect::<String>())
}
fn random() -> Option<String> {
    Some(format!("{:016x}{:08x}", getrandom::u64().ok()?, getrandom::u32().ok()?))
}
fn made_up(mark: &str) -> bool {
    mark.starts_with('z')
}

// ---------------------------------------------------------------- the service
#[derive(Clone, Default, Debug)]
struct Info {
    v: i64,
    deleted: bool,
}
trait Cloud {
    fn list(&self) -> Result<BTreeMap<String, Info>, Failure>;
    /// None: it is deleted or not there.
    fn get(&self, name: &str) -> Result<(i64, Option<Value>), Failure>;
    fn put(&self, name: &str, base: i64, data: &Value) -> Result<i64, Failure>;
}
struct Service(String); // for whom: a session of somebody else is never used
impl Service {
    fn check(&self) -> Result<(), Failure> {
        if { let v = view(); v.wiping || v.wish.map_or(v.on, |w| w.0) } && login::account_name().as_deref() == Some(&self.0) { Ok(()) } else { Err(Failure::Out) }
    }
}
impl Cloud for Service {
    fn list(&self) -> Result<BTreeMap<String, Info>, Failure> {
        self.check()?;
        let r = login::ask("sync/list", json!({}))?;
        let docs = r["docs"].as_object().ok_or_else(|| Failure::Down("Liste fehlt".into()))?;
        Ok(docs.iter().filter_map(|(k, d)| Some((k.clone(), Info { v: d["v"].as_i64()?, deleted: d["deleted"] == true || d["deleted"].as_i64() == Some(1) }))).collect())
    }
    fn get(&self, name: &str) -> Result<(i64, Option<Value>), Failure> {
        self.check()?;
        let mut r = login::ask("sync/get", json!({ "names": [name] }))?;
        if !r["docs"].is_object() {
            return Err(Failure::Down("Antwort ohne Inhalt".into()));
        }
        let mut d = r["docs"][name].take();
        Ok((d["v"].as_i64().unwrap_or(0), Some(d["data"].take()).filter(|d| !d.is_null())))
    }
    fn put(&self, name: &str, base: i64, data: &Value) -> Result<i64, Failure> {
        self.check()?;
        login::ask_big("sync/put", json!({"name": name, "base": base, "data": data}))?["v"].as_i64().ok_or_else(|| Failure::Down("Antwort ohne Fassung".into()))
    }
}
/// Somebody else was quicker: the version that is there now.
fn conflict(f: &Failure) -> Option<i64> {
    match f { Failure::No(why, v) if why == "conflict" => v["v"].as_i64(), _ => None }
}
/// Everything has been deleted at the service since this PC was there last.
fn wiped() -> Failure {
    Failure::No("wiped".into(), Value::Null)
}
/// A no to this one piece, not to the account.
fn only_this(why: &str) -> bool {
    ["quota", "too_large", "bad_request"].contains(&why)
}

// ---------------------------------------------------------------- this PC
/// What this PC and the service last agreed on: the version there and what it held here ("": nothing).
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    v: i64,
    h: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    account: String,
    on: bool,
    last: i64, // seconds
    begun: bool,
    fields: Fields,
    plans: Fields,
    docs: BTreeMap<String, Doc>,
    since: String, // which beginning at the service this PC belongs to
    asked: bool,   // the user has just switched it on here: a deleted service is begun anew
    gone: bool,    // switched off because it was all deleted from another PC
    wipe: BTreeSet<String>, // accounts whose documents are still to be deleted
    owners: BTreeMap<String, Owner>,
    pc: String,
}
/// What has changed here and has to be shown.
#[derive(Default)]
struct News {
    settings: bool,
    skins: bool,
    matches: BTreeSet<String>,
}
struct Pc {
    dir: PathBuf,
    set: Arc<Settings>,
    normal: Values,
    book: Book,
    boot: bool,
    news: News,
    big: BTreeSet<String>,
    sent: bool, // something has gone out in this round
    hashes: HashMap<PathBuf, ((SystemTime, u64), String)>,
    /// Runs it while the bot of this account stands still; false when it does not.
    still: fn(&str, &mut dyn FnMut()) -> bool,
    open: fn(&str) -> bool,
}

impl Pc {
    fn new(dir: PathBuf, set: Arc<Settings>, still: fn(&str, &mut dyn FnMut()) -> bool, open: fn(&str) -> bool) -> Pc {
        let mut book: Book = fs::read(dir.join("abgleich.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if set.repaired.is_some() {
            // the settings come from an older copy: nothing in them is a change, and what the service has is newer
            (book.fields, book.plans, book.begun) = Default::default();
        }
        let normal = settings_now(&Settings::load(dir.join("ohne").join("settings.json")));
        Pc { dir, set, normal, book, boot: true, news: News::default(), big: BTreeSet::new(), sent: false, hashes: HashMap::new(), still, open }
    }
    fn save(&self) {
        if replace(&self.dir.join("abgleich.json"), &serde_json::to_vec(&self.book).unwrap_or_default(), None).is_err() {
            log("sync", "Stand nicht gespeichert");
        }
    }
    fn turn(&mut self, on: bool, name: &str) {
        if on && self.book.account != name {
            let old = std::mem::take(&mut self.book);
            self.book = Book { account: name.into(), owners: old.owners, pc: old.pc, wipe: old.wipe, ..Book::default() };
        }
        self.book.on = on;
        if on {
            (self.book.asked, self.book.gone) = (true, false);
            self.book.wipe.remove(name);
            let (from, to) = (self.dir.join("settings.json"), self.dir.join("settings.vor-abgleich.json"));
            if !to.exists() {
                let _ = fs::copy(from, to); // so that the first time can be taken back by hand
            }
        }
        self.save();
    }
    fn track(&mut self) -> bool {
        let (t, fresh, boot) = (millis(), !self.book.begun, std::mem::take(&mut self.boot));
        let a = track(&mut self.book.fields, &settings_now(&self.set), Some(&self.normal), fresh, boot, t);
        let b = track(&mut self.book.plans, &plans_now(&self.set), None, fresh, boot, t);
        self.book.begun = true;
        if a || b || fresh {
            self.save();
        }
        a || b
    }
    fn agreed(&mut self, name: &str, v: i64, h: String) {
        let d = Doc { v, h };
        if self.book.docs.get(name) != Some(&d) {
            self.book.docs.insert(name.into(), d);
            self.save();
        }
    }
    /// Begin as if never been there; nothing here changes.
    fn forget(&mut self) {
        self.book.docs.clear();
        self.book.since.clear();
        self.book.last = 0;
        self.save();
    }
    /// The data folder of another PC was copied: what has no tag is not the same account any more.
    fn at(&mut self, pc: &str) {
        if self.book.pc != pc {
            if !self.book.pc.is_empty() {
                for o in self.book.owners.values_mut() {
                    o.moves.clear();
                    if made_up(&o.mark) { o.mark.clear(); }
                }
            }
            self.book.pc = pc.into();
            self.save();
        }
    }
    /// Notes whose matches are in which log, also while nothing is synchronized: afterwards nobody could tell.
    fn owners(&mut self) {
        for a in self.set.accounts() {
            let Some(id) = a["id"].as_str() else { continue };
            let mut o = self.book.owners.get(id).cloned().unwrap_or_default();
            let mark = match trophies::norm_tag(a["tag"].as_str().unwrap_or("")) {
                Some(t) => mark_of(&t),
                None if made_up(&o.mark) => continue,
                None => match random() { Some(r) => format!("z{r}"), None => continue },
            };
            if mark == o.mark {
                continue;
            }
            if made_up(&o.mark) {
                o.moves.insert(o.mark.clone(), mark.clone()); // the same one, its tag is known by now
            } else if !o.mark.is_empty() {
                // another one plays here from now on
                let dir = self.dir.join("instances").join(id);
                if ["matches.jsonl", "battles.jsonl"].iter().any(|f| dir.join(f).exists() && fs::read(dir.join(f)).is_err()) {
                    continue; // look again in a moment
                }
                let all = self.months(id).into_values().flat_map(|m| m.rows.into_keys().chain(m.battles.into_keys())).collect::<Vec<_>>();
                o.others.entry(o.mark.clone()).or_default().extend(all);
            }
            o.others.remove(&mark);
            o.mark = mark;
            let end = format!("@{id}");
            self.book.docs.retain(|k, _| !k.ends_with(&end));
            self.book.owners.insert(id.into(), o);
            self.save();
        }
    }
    /// Files that take part, to see from afar whether one has changed.
    fn outside(&self) -> Vec<(PathBuf, Option<(SystemTime, u64)>)> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.dir.join("skins")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json" || e == "weg")).collect();
        v.extend(self.set.accounts().iter().filter_map(|a| a["id"].as_str().map(|i| self.dir.join("instances").join(i))).flat_map(|d| [d.join("matches.jsonl"), d.join("battles.jsonl")]));
        v.sort();
        v.into_iter().map(|p| { let s = stamp(&p); (p, s) }).collect()
    }

    fn round(&mut self, c: &dyn Cloud) -> Result<(), Failure> {
        if !self.book.on {
            return Ok(());
        }
        self.big.clear();
        self.sent = false;
        self.track();
        self.owners();
        match self.all(c) {
            Err(e) if e == wiped() => self.stop(c),
            r => r,
        }
    }
    fn all(&mut self, c: &dyn Cloud) -> Result<(), Failure> {
        let list = c.list()?;
        if !self.book.since.is_empty() {
            let ours = match list.get("settings") {
                None => false,
                Some(i) => !i.deleted && (self.book.docs.get("settings").is_some_and(|d| d.v == i.v) || self.ours(c)?),
            };
            if !ours && !self.book.asked {
                return Err(wiped());
            }
            if !ours {
                self.forget();
            }
        }
        // first, for they tell the others that there is something here
        self.fields(c, &list, false)?;
        self.book.asked = false;
        self.skins(c, &list)?;
        self.fields(c, &list, true)?;
        self.matches(c, &list)?;
        // somebody may have deleted it all while this was on its way
        if self.sent && !self.ours(c)? {
            return Err(wiped());
        }
        self.book.last = now() as i64;
        self.save();
        Ok(())
    }
    fn put(&mut self, c: &dyn Cloud, name: &str, base: i64, data: &Value) -> Result<i64, Failure> {
        self.sent = true;
        c.put(name, base, data)
    }
    /// Is it still what this PC takes part in? Asked before anything deleted there is believed or sent again.
    fn ours(&self, c: &dyn Cloud) -> Result<bool, Failure> {
        Ok(c.get("settings")?.1.is_some_and(|d| since(&d).is_none_or(|s| s == self.book.since)))
    }
    /// All of it was deleted from another PC: nothing here changes, nothing goes up again, and the switch is off.
    fn stop(&mut self, c: &dyn Cloud) -> Result<(), Failure> {
        let list = c.list()?;
        if list.get("settings").is_none_or(|i| i.deleted) {
            // what this PC sent at that very moment goes, too
            for (k, d) in &self.book.docs {
                let name = k.split('@').next().unwrap_or(k);
                if list.get(name).is_some_and(|i| !i.deleted && i.v == d.v) {
                    match c.put(name, d.v, &Value::Null) { Err(e) if conflict(&e).is_none() => return Err(e), _ => {} }
                }
            }
        }
        log("sync", "auf einem anderen PC gelöscht, hier ausgeschaltet");
        (self.book.on, self.book.gone) = (false, true);
        self.forget();
        Ok(())
    }
    /// Deletes everything of this account at the service. The settings go first: whoever sees another document gone can find out why.
    fn wipe(&mut self, c: &dyn Cloud, name: &str) -> Result<(), Failure> {
        for _ in 0..TRIES {
            let list = c.list()?;
            if list.values().all(|i| i.deleted) {
                self.book.wipe.remove(name);
                if self.book.account == name {
                    self.forget();
                }
                self.save();
                log("sync", "beim Dienst gelöscht");
                return Ok(());
            }
            let s = list.get("settings").cloned().unwrap_or_default();
            if !s.deleted {
                let r = if s.v > 0 { Ok(s.v) } else { c.put("settings", 0, &json!({"orange": 1, "fields": {}})) };
                match r.and_then(|v| c.put("settings", v, &Value::Null)) {
                    Err(e) if conflict(&e).is_some() => continue,
                    r => r?,
                };
            }
            for (k, i) in list.iter().filter(|(k, i)| *k != "settings" && !i.deleted) {
                match c.put(k, i.v, &Value::Null) { Err(e) if conflict(&e).is_none() => return Err(e), _ => {} }
            }
        }
        Err(Failure::Down("wird noch beschrieben".into()))
    }

    // ------------------------------------------------------------ settings and presets
    fn fields(&mut self, c: &dyn Cloud, list: &BTreeMap<String, Info>, plans: bool) -> Result<(), Failure> {
        let name = if plans { "plans" } else { "settings" };
        let mut there = list.get(name).cloned().unwrap_or_default();
        for _ in 0..TRIES {
            self.track();
            let mine = if plans { &self.book.plans } else { &self.book.fields };
            let h = hash(&json!(told(mine)).to_string());
            if self.book.docs.get(name).cloned().unwrap_or_default() == (Doc { v: there.v, h: h.clone() }) {
                return Ok(());
            }
            let (v, d) = if there.v == 0 { (0, None) } else { c.get(name)? };
            let old = d.as_ref().and_then(since).map(str::to_string);
            let known = self.book.since.clone();
            if !known.is_empty() && if plans { v > 0 && d.is_none() && !self.ours(c)? } else { (v > 0 && d.is_none()) || old.as_ref().is_some_and(|o| *o != known) } {
                return Err(wiped());
            }
            let begun = if plans { None } else { Some(old.clone().or(Some(known).filter(|k| !k.is_empty())).or_else(random).ok_or_else(|| Failure::Down("kein Zufall".into()))?) };
            let theirs = read_fields(&d.unwrap_or_default());
            self.track(); // the net may have taken long
            let mine = if plans { &self.book.plans } else { &self.book.fields };
            let out = merge(mine, &theirs);
            self.take(&out, plans);
            let v = if out == theirs && (plans || old.is_some()) { v } else {
                let mut data = json!({"orange": 1, "fields": out});
                if let Some(b) = &begun { data["since"] = json!(b); }
                match self.put(c, name, v, &data) {
                    Ok(v) => v,
                    Err(e) => match conflict(&e) { Some(v) => { there = Info { v, deleted: false }; continue } None => return Err(e) },
                }
            };
            let mine = if plans { &self.book.plans } else { &self.book.fields };
            let h = hash(&json!(told(mine)).to_string());
            if let Some(b) = begun { self.book.since = b; }
            self.agreed(name, v, h);
            return Ok(());
        }
        Ok(())
    }
    /// Brings over what others have changed since.
    fn take(&mut self, out: &Fields, plans: bool) {
        let here = if plans { &self.book.plans } else { &self.book.fields };
        let vals = if plans { plans_now(&self.set) } else { settings_now(&self.set) };
        let new: Vec<(String, Value, i64)> = out.iter().filter(|(k, v)| here.get(*k) != Some(v))
            .filter(|(k, v)| if plans { good_plan(k, &v.0) } else { vals.contains_key(*k) && self.normal.get(*k).is_some_and(|n| good(k, &v.0, n)) })
            .map(|(k, v)| (k.clone(), v.0.clone(), v.1)).collect();
        if new.is_empty() {
            return;
        }
        if plans {
            let mut all: Vec<Value> = self.set.get("presets").as_array().cloned().unwrap_or_default();
            for (k, v, _) in &new {
                let at = all.iter().position(|p| p["id"] == k.as_str());
                match (at, v.is_null()) {
                    (Some(i), true) => { all.remove(i); }
                    (Some(i), false) => all[i] = v.clone(),
                    (None, false) => all.push(v.clone()),
                    (None, true) => {}
                }
            }
            if json!(all) != self.set.get("presets") {
                self.set.update(json!({ "presets": all }));
                self.news.settings = true;
            }
        } else {
            let mut patch = json!({});
            for (k, v, _) in new.iter().filter(|x| vals.get(&x.0) != Some(&x.1)) {
                match k.split_once('.') {
                    Some((group, k)) => patch[group][k] = v.clone(),
                    None => patch[k.as_str()] = v.clone(),
                }
                self.news.settings = true;
            }
            self.set.update_public(patch);
        }
        for (k, v, at) in new {
            // as it is kept here, not as it came: a value put right on the way is no change of the user
            let v = if plans { v } else { self.set.get(&k) };
            if plans { &mut self.book.plans } else { &mut self.book.fields }.insert(k, (v, at));
        }
        self.save();
    }

    // ------------------------------------------------------------ skins
    fn skins(&mut self, c: &dyn Cloud, list: &BTreeMap<String, Info>) -> Result<(), Failure> {
        let dir = self.dir.join("skins");
        let mut ids: BTreeSet<String> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json" || e == "weg")).filter_map(|p| Some(p.file_stem()?.to_str()?.to_string())).collect();
        ids.extend(list.keys().chain(self.book.docs.keys()).filter_map(|k| k.strip_prefix("skin:")).map(str::to_string));
        while let Some(id) = ids.pop_first() {
            if skins::sane(&id) && !(self.open)(&id) {
                if let Some(copy) = self.skin(c, &id, list.get(&format!("skin:{id}")).cloned().unwrap_or_default())? {
                    ids.insert(copy);
                }
            }
        }
        Ok(())
    }
    /// The skin of this PC; its hash only when it is still the file of last time.
    fn have(&mut self, p: &Path) -> Option<(String, usize)> {
        let s = stamp(p)?;
        if let Some((_, h)) = self.hashes.get(p).filter(|x| x.0 == s) {
            return Some((h.clone(), s.1 as usize));
        }
        let h = hash(&self.skin_file(p)?.to_string());
        self.hashes.insert(p.into(), (s, h.clone()));
        Some((h, s.1 as usize))
    }
    fn skin_file(&self, p: &Path) -> Option<Value> {
        serde_json::from_slice(&fs::read(p).ok()?).ok()
    }
    /// One skin; answers with the name of the copy when there are two of it now.
    fn skin(&mut self, c: &dyn Cloud, id: &str, mut there: Info) -> Result<Option<String>, Failure> {
        let (name, p) = (format!("skin:{id}"), self.dir.join("skins").join(format!("{id}.json")));
        let gone = p.with_extension("weg"); // the user has deleted it here (skins.rs)
        let mut copy = None;
        for _ in 0..TRIES {
            let (d, have) = (self.book.docs.get(&name).cloned().unwrap_or_default(), self.have(&p));
            if have.as_ref().is_some_and(|h| h.1 > MAX) {
                self.big.insert(id.into());
                return Ok(None);
            }
            let mine = have.map(|h| h.0);
            let deleted = mine.is_none() && gone.exists();
            let changed = match &mine { Some(h) => *h != d.h, None => deleted && !d.h.is_empty() };
            let lost = mine.is_none() && !deleted && !d.h.is_empty();
            let mut send = changed && there.v == d.v;
            if !send && there.v == d.v && !lost {
                let _ = fs::remove_file(&gone);
                return Ok(copy);
            }
            let mut base = there.v;
            if !send {
                let (v, theirs) = if there.v == 0 { (0, None) } else { c.get(&name)? };
                // an older version than the one known: the service has lost something, this PC has not
                let changed = changed || (mine.is_some() && v < d.v);
                if v > 0 && theirs.is_none() && !self.ours(c)? {
                    return Err(wiped());
                }
                // read again: it may have been stored in between
                if self.have(&p).map(|h| h.0) != mine {
                    continue;
                }
                match theirs {
                    None if changed && mine.is_some() => (send, base) = (true, v),
                    None => {
                        if fs::remove_file(&p).is_ok() {
                            self.news.skins = true;
                        }
                        let _ = fs::remove_file(&gone);
                        self.agreed(&name, v, String::new());
                        return Ok(copy);
                    }
                    Some(t) => {
                        if !skins::harmless(&t) || t["skin"]["id"] != id {
                            log("sync", &format!("Skin {id} vom Dienst ist unbrauchbar und bleibt dort"));
                            self.agreed(&name, v, mine.unwrap_or_default());
                            return Ok(copy);
                        }
                        let text = t.to_string();
                        if mine.as_deref() != Some(&hash(&text)) {
                            if let Some(h) = mine.filter(|_| changed) {
                                copy = self.double(&p, &h);
                                if copy.is_none() {
                                    return Ok(None); // nothing is written over what has no copy
                                }
                            }
                            let _ = fs::create_dir_all(self.dir.join("skins"));
                            if replace(&p, text.as_bytes(), None).is_err() {
                                return Ok(copy);
                            }
                            self.news.skins = true;
                        }
                        let _ = fs::remove_file(&gone);
                        self.agreed(&name, v, hash(&text));
                        return Ok(copy);
                    }
                }
            }
            if send {
                let data = if mine.is_some() { self.skin_file(&p).unwrap_or_default() } else { Value::Null };
                let h = if data.is_null() { String::new() } else { hash(&data.to_string()) };
                if mine.is_some() && !skins::harmless(&data) {
                    return Ok(copy);
                }
                match self.put(c, &name, base, &data) {
                    Ok(v) => {
                        let _ = fs::remove_file(&gone);
                        self.agreed(&name, v, h);
                        return Ok(copy);
                    }
                    Err(Failure::No(why, _)) if only_this(&why) => {
                        log("sync", &format!("Skin {id} nicht angenommen: {why}"));
                        self.big.insert(id.into());
                        return Ok(copy);
                    }
                    Err(e) => match conflict(&e) { Some(v) => there = Info { v, deleted: false }, None => return Err(e) },
                }
            }
        }
        Ok(copy)
    }
    /// Keeps the skin of this PC under another name. That name follows from what is in it, so trying again makes no third one.
    fn double(&self, p: &Path, h: &str) -> Option<String> {
        let (id, mut s) = (format!("k{h}"), self.skin_file(p)?);
        let to = p.with_file_name(format!("{id}.json"));
        if to.exists() {
            return Some(id);
        }
        let name: String = s["skin"]["name"].as_str().unwrap_or("Skin").chars().take(26).collect();
        (s["skin"]["id"], s["skin"]["name"]) = (json!(id), json!(format!("{name} 2")));
        replace(&to, s.to_string().as_bytes(), None).ok().map(|_| id)
    }

    // ------------------------------------------------------------ matches
    /// By month, without those of another game account.
    fn months(&self, account: &str) -> BTreeMap<String, Month> {
        let (dir, mut out) = (self.dir.join("instances").join(account), BTreeMap::<String, Month>::new());
        let others = self.book.owners.get(account).map(|o| &o.others).filter(|o| !o.is_empty());
        let foreign = |k: &str| others.is_some_and(|o| o.values().any(|s| s.contains(k)));
        let p = dir.join("matches.jsonl");
        if let (Some((time, _)), Ok(raw)) = (stamp(&p), fs::read(&p)) {
            for l in lines(&raw, time) {
                // the day of an old line is worked out and may move: nobody knows any more whose it is
                let Some(k) = l.key.filter(|k| !foreign(k) && (l.dated || others.is_none())) else { continue };
                out.entry(k[..7].into()).or_default().rows.insert(k, pack(&l.row));
            }
        }
        for b in crate::battles::read(&dir) {
            let Some(t) = b["time"].as_str().filter(|t| unpack_battle(t, &pack_battle(&b)).is_some()) else { continue };
            if foreign(t) { continue }
            out.entry(format!("{}-{}", &t[..4], &t[4..6])).or_default().battles.insert(t.into(), pack_battle(&b));
        }
        out
    }
    fn matches(&mut self, c: &dyn Cloud, list: &BTreeMap<String, Info>) -> Result<(), Failure> {
        // before that, a match would look as if everything had been set up here already
        if !self.set.b("setup_done") {
            return Ok(());
        }
        let mut list = list.clone();
        for account in self.set.accounts().iter().filter_map(|a| a["id"].as_str().map(str::to_string)) {
            let Some(mark) = self.book.owners.get(&account).map(|o| o.mark.clone()).filter(|m| !m.is_empty()) else { continue };
            self.moving(c, &account, &mut list)?;
            let mine = self.months(&account);
            let name = |m: &str| format!("matches:{m}:{mark}");
            let here = |m: &str| format!("matches:{m}:{mark}@{account}"); // two phones may play the same account
            let mut all: BTreeSet<String> = mine.keys().cloned().collect();
            all.extend(list.keys().filter_map(|k| k.strip_prefix("matches:")?.strip_suffix(&format!(":{mark}"))).filter(|m| m.len() == 7 && key_of(&format!("{m}-01 00:00:00"))).map(str::to_string));
            let (mut new, mut agreed) = (Month::default(), vec![]);
            let mut failed = None;
            for m in all {
                let have = mine.get(&m).cloned().unwrap_or_default();
                let mut v = list.get(&name(&m)).map_or(0, |i| i.v);
                if self.book.docs.get(&here(&m)) == Some(&Doc { v, h: have.hash() }) {
                    continue;
                }
                match self.month(c, &name(&m), &mut v, &have) {
                    Ok(Some((lacks, _))) => { new.add(lacks); agreed.push((m, v)); }
                    Ok(None) => {}
                    Err(e) => { failed = Some(e); break }
                }
            }
            let written = new.empty() || self.write(&account, &new);
            let mine = if new.empty() { mine } else { self.months(&account) };
            for (m, v) in agreed {
                // while the bot plays its log is left alone; "?": look again next time
                self.agreed(&here(&m), v, if written { mine.get(&m).cloned().unwrap_or_default().hash() } else { "?".into() });
            }
            if let Some(e) = failed {
                return Err(e);
            }
        }
        Ok(())
    }
    /// The tag is known by now: what lies at the service under the made-up mark goes over, and only then is it deleted there.
    fn moving(&mut self, c: &dyn Cloud, account: &str, list: &mut BTreeMap<String, Info>) -> Result<(), Failure> {
        for (from, to) in self.book.owners.get(account).map(|o| o.moves.clone()).unwrap_or_default() {
            let old: Vec<String> = list.iter().filter(|(k, i)| !i.deleted && k.starts_with("matches:") && k.ends_with(&format!(":{from}"))).map(|x| x.0.clone()).collect();
            let mut left = false;
            for k in old {
                let (v, Some(d)) = c.get(&k)? else { continue };
                let new = k.replace(&from, &to);
                let mut at = list.get(&new).map_or(0, |i| i.v);
                let Some((_, true)) = self.month(c, &new, &mut at, &Month::read(&d))? else { left = true; continue };
                list.insert(new, Info { v: at, deleted: false });
                match self.put(c, &k, v, &Value::Null) { Ok(_) => { list.remove(&k); } Err(e) if conflict(&e).is_some() => left = true, Err(e) => return Err(e) }
            }
            if !left {
                if let Some(o) = self.book.owners.get_mut(account) { o.moves.remove(&from); }
                self.save();
            }
        }
        Ok(())
    }
    /// Puts together one month there; answers with what is missing here and whether all of it is there now.
    fn month(&mut self, c: &dyn Cloud, name: &str, v: &mut i64, have: &Month) -> Result<Option<(Month, bool)>, Failure> {
        for _ in 0..TRIES {
            let (base, theirs) = if *v == 0 { (0, None) } else { c.get(name)? };
            if base > 0 && theirs.is_none() && !self.ours(c)? {
                return Err(wiped());
            }
            let theirs = Month::read(&theirs.unwrap_or_default());
            *v = base;
            let mut stored = true;
            let more = theirs.lacks(have);
            if !more.empty() {
                let mut both = theirs.clone();
                both.add(more);
                let data = both.json();
                if data.to_string().len() > MAX {
                    log("sync", &format!("{name} ist zu groß"));
                    stored = false;
                } else {
                    match self.put(c, name, base, &data) {
                        Ok(new) => *v = new,
                        Err(Failure::No(why, _)) if only_this(&why) => {
                            log("sync", &format!("{name} nicht angenommen: {why}"));
                            return Ok(None);
                        }
                        Err(e) => match conflict(&e) { Some(new) => { *v = new; continue } None => return Err(e) },
                    }
                }
            }
            return Ok(Some((have.lacks(&theirs), stored)));
        }
        Ok(None)
    }
    /// Adds matches of other PCs to the log here. False: not now.
    fn write(&mut self, account: &str, new: &Month) -> bool {
        let dir = self.dir.join("instances").join(account);
        let rows: BTreeMap<String, Value> = new.rows.iter().filter_map(|(k, v)| Some((k.clone(), unpack(k, v)?))).collect();
        let battles: Vec<Value> = new.battles.iter().filter_map(|(k, v)| unpack_battle(k, v)).collect();
        let (mut done, mut any) = (false, false);
        let mut put = || {
            let _ = fs::create_dir_all(&dir);
            let p = dir.join("matches.jsonl");
            let (at, raw) = (stamp(&p), fs::read(&p));
            // there, but cannot be read: never write a new one in its place
            if at.is_some() != raw.is_ok() {
                return;
            }
            let time = at.map_or_else(SystemTime::now, |a| a.0);
            if let Some(text) = weave(&raw.unwrap_or_default(), time, &rows) {
                if stamp(&p) != at || replace(&p, &text, at.map(|a| a.0)).is_err() {
                    return;
                }
                any = true;
            }
            let p = dir.join("battles.jsonl");
            let mut all = crate::battles::read(&dir);
            let have: BTreeSet<String> = all.iter().filter_map(|b| b["time"].as_str().map(str::to_string)).collect();
            let n = all.len();
            all.extend(battles.iter().filter(|b| !have.contains(b["time"].as_str().unwrap_or(""))).cloned());
            if all.len() > n && (n > 0 || !p.exists() || stamp(&p).is_some_and(|s| s.1 == 0)) {
                all.sort_by(|a, b| a["time"].as_str().cmp(&b["time"].as_str()));
                let text = crate::battles::text(&all);
                if replace(&p, text.as_bytes(), None).is_err() {
                    return;
                }
                any = true;
            }
            done = true;
        };
        let ran = (self.still)(account, &mut put);
        if any {
            self.news.matches.insert(account.into());
        }
        ran && done
    }
}

// ---------------------------------------------------------------- when
#[derive(Clone, Default)]
struct View {
    on: bool,
    keeps: bool, // something has been synchronized here before: what is deleted has to be remembered
    last: i64,
    busy: bool,
    big: usize,
    wish: Option<(bool, bool)>, // on, and with off: delete it at the service as well
    wiping: bool,
    gone: bool,
    open: Option<String>, // the skin that is being built
}
static VIEW: Mutex<Option<View>> = Mutex::new(None);
static WORKER: OnceLock<thread::Thread> = OnceLock::new();
fn lock() -> MutexGuard<'static, Option<View>> {
    VIEW.lock().unwrap_or_else(|e| e.into_inner())
}
fn view() -> View {
    lock().clone().unwrap_or_default()
}
fn edit(f: impl FnOnce(&mut View)) {
    f(lock().get_or_insert_default());
}
/// For the page.
pub fn shown() -> Value {
    let v = view();
    json!({"on": v.wish.map_or(v.on, |w| w.0), "wiping": v.wish.map_or(v.wiping, |w| w.1), "gone": v.gone, "last": (v.last > 0).then_some(v.last), "busy": v.busy, "big": v.big})
}
/// Something may have changed: look now instead of in a moment.
pub fn nudge() {
    if let Some(t) = WORKER.get() {
        t.unpark();
    }
}
/// Is there something that a deleted skin has to be taken out of?
pub fn keeps() -> bool {
    view().keeps
}
pub fn open(id: Option<String>) {
    edit(|v| v.open = id);
    nudge();
}
#[tauri::command(async)]
pub fn sync_set(on: bool, wipe: Option<bool>) {
    edit(|v| v.wish = Some((on, !on && wipe == Some(true))));
    nudge();
    app().changed();
}

const EVERY: Duration = Duration::from_secs(600);

fn still(account: &str, f: &mut dyn FnMut()) -> bool {
    let Some(b) = app().bots().into_iter().find(|b| b.id == account) else { return false };
    let stands = || b.st().phase == "stopped" && !b.running();
    if !stands() {
        return false;
    }
    let _wait = b.one_at_a_time(); // no start meanwhile
    if !stands() {
        return false;
    }
    f();
    true
}

/// One thread for all of it, behind everything else on this PC.
pub fn serve() {
    let t = thread::spawn(|| {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: only concerns this thread
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        let a = app();
        let mut pc = Pc::new(data_dir(), a.set.clone(), still, |id| view().open.as_deref() == Some(id));
        edit(|v| v.keeps = !pc.book.docs.is_empty());
        let pc_id: Option<String> = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Cryptography").and_then(|k| k.get_value("MachineGuid")).ok();
        if let Some(id) = pc_id {
            pc.at(&hash(&id));
        }
        let (mut seen, mut first, mut latest) = (pc.outside(), None::<Instant>, Instant::now());
        let (mut next, mut hold, mut fails, mut match_since) = (Instant::now(), Instant::now(), 0u32, None::<Instant>);
        let (mut front, mut asked) = (false, None::<Instant>);
        loop {
            thread::park_timeout(Duration::from_secs(2));
            pc.owners();
            let Some(name) = login::account_name() else {
                pc.boot = true;
                if lock().as_ref().is_some_and(|v| v.on || v.wiping || v.wish.is_some()) {
                    edit(|v| (v.on, v.wiping, v.wish) = (false, false, None));
                    a.changed();
                }
                continue;
            };
            let wish = lock().as_mut().and_then(|v| v.wish.take());
            if let Some((on, wipe)) = wish {
                log("sync", if on { "eingeschaltet" } else if wipe { "ausgeschaltet, wird beim Dienst gelöscht" } else { "ausgeschaltet" });
                pc.turn(on, &name);
                if wipe {
                    pc.book.wipe.insert(name.clone());
                    pc.save();
                }
                (next, hold, fails) = (Instant::now(), Instant::now(), 0);
            }
            let on = pc.book.on && pc.book.account == name;
            let wiping = pc.book.wipe.contains(&name);
            let gone = pc.book.gone && pc.book.account == name;
            if wish.is_some() || { let v = view(); (v.on, v.wiping, v.gone) != (on, wiping, gone) } {
                edit(|v| (v.on, v.wiping, v.gone, v.last, v.keeps) = (on, wiping, gone, pc.book.last, on || v.keeps));
                a.changed();
            }
            let set = pc.track();
            if !on && !wiping {
                continue;
            }
            let files = pc.outside();
            if set || files != seen {
                (seen, latest) = (files, Instant::now());
                first.get_or_insert(latest);
            }
            let now = Instant::now();
            // whoever comes to this PC wants to see what was changed on the other one, not ten minutes later
            let here = a.in_front();
            if here && !front && asked.is_none_or(|t| t.elapsed().as_secs() >= 30) {
                next = now;
            }
            front = here;
            let settled = first.is_some_and(|f| latest.elapsed().as_secs() >= 8 || f.elapsed().as_secs() >= 60);
            if now < hold || !(now >= next || settled || wiping) {
                continue;
            }
            // never beside a match, unless one never ends
            if !wiping && a.bots().iter().any(|b| b.st().phase == "match") {
                if match_since.get_or_insert(now).elapsed().as_secs() < 900 {
                    continue;
                }
            }
            (first, match_since, asked) = (None, None, Some(now));
            edit(|v| v.busy = true);
            a.changed();
            let r = if wiping { pc.wipe(&Service(name.clone()), &name) } else { pc.round(&Service(name.clone())) };
            let news = std::mem::take(&mut pc.news);
            if news.settings {
                a.settings_replaced();
            }
            if news.skins {
                let _ = a.h.emit("skins", ());
            }
            for iid in &news.matches {
                let _ = a.h.emit("stats", json!({ "iid": iid }));
            }
            let mut wait = |s: u64| { hold = Instant::now() + Duration::from_secs(s); next = hold; };
            match r {
                Ok(()) => {
                    if fails > 0 {
                        log("sync", "wieder abgeglichen");
                    }
                    fails = 0;
                    next = Instant::now() + EVERY;
                }
                Err(Failure::Slow(s)) => wait(s.clamp(5, 600)),
                Err(e) => {
                    if fails == 0 && e != Failure::Out {
                        log("sync", &format!("später noch einmal: {}", match &e { Failure::No(w, _) => w.clone(), Failure::Down(w) => w.clone(), _ => String::new() }));
                    }
                    wait((30u64 << fails.min(5)).min(600));
                    fails += 1;
                }
            }
            edit(|v| (v.busy, v.last, v.big, v.on, v.wiping, v.gone) = (false, pc.book.last, pc.big.len(), pc.book.on && pc.book.account == name, pc.book.wipe.contains(&name), pc.book.gone && pc.book.account == name));
            a.changed();
        }
    });
    let _ = WORKER.set(t.thread().clone());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Every setting there is and is not in FIELDS, with the reason why it stays. The presets have a document of their own.
    const STAYS: [(&str, &str); 31] = [
        ("schema", "intern"), ("bot_dir", "Pfad"), ("python", "Pfad"), ("model", "intern"), ("device", "intern"), ("stream", "intern"), ("lookahead", "intern"), ("emulator_dir", "Pfad"), ("adb", "Pfad"),
        ("instances", "Handys und Spielerkürzel"), ("game_versions", "gehört zu den Handys"), ("mini_at", "Fensterlage"), ("presets", "eigenes Dokument"),
        ("schedule.enabled", "sonst startet der Bot auf einem PC, an dem ihn niemand gestartet hat"),
        ("recovery.unknown_limit", "intern"), ("recovery.hang_s", "intern"), ("recovery.max_per_hour", "intern"),
        ("trophies.api_key", "Schlüssel"), ("trophies.email", "Adresse"), ("trophies.mailed", "Einrichtung"), ("setup_done", "Einrichtung"),
        ("telegram.enabled", "gehört zum Schlüssel"), ("telegram.token", "Schlüssel"), ("telegram.chat_id", "Handy"),
        ("discord.enabled", "gehört zum Schlüssel"), ("discord.token", "Schlüssel"), ("discord.user_id", "Handy"), ("discord.channel_id", "Handy"),
        ("report.enabled", "sonst kommt der Bericht doppelt"), ("report.last", "intern"), ("report.at", "zu report.enabled"),
    ];
    fn leaves(path: &str, v: &Value, out: &mut BTreeSet<String>) {
        match v.as_object().filter(|o| !o.is_empty()) {
            Some(o) => o.iter().for_each(|(k, v)| leaves(&if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, v, out)),
            None => { out.insert(path.into()); }
        }
    }

    #[derive(Default)]
    struct Fake {
        docs: RefCell<BTreeMap<String, (i64, Option<Value>)>>,
        calls: Cell<usize>,
        breaks: Cell<Option<(usize, bool)>>, // at this call the net is gone, before or after the service has heard it
        between: RefCell<Option<Box<dyn Fn(&Fake, &str)>>>, // somebody else, just before a put
        wiped: Cell<Option<(usize, usize)>>, // another PC deletes everything: the settings at this call, the rest at that one
    }
    impl Fake {
        fn call<T>(&self, f: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
            let n = self.calls.replace(self.calls.get() + 1);
            if let Some((first, rest)) = self.wiped.get() {
                let live = self.live();
                if n == first && live.iter().any(|k| k == "settings") { self.set("settings", None); }
                if n == rest { live.iter().filter(|k| *k != "settings").for_each(|k| { self.set(k, None); }); }
            }
            match self.breaks.get() {
                Some((at, heard)) if n >= at => { if heard && n == at { let _ = f(); } Err(Failure::Down("Test".into())) }
                _ => f(),
            }
        }
        fn set(&self, name: &str, data: Option<Value>) -> i64 {
            let mut d = self.docs.borrow_mut();
            let v = d.values().map(|x| x.0).max().unwrap_or(0) + 1; // one count for all, as the service does it
            d.insert(name.into(), (v, data));
            v
        }
        fn live(&self) -> Vec<String> {
            self.docs.borrow().iter().filter(|d| d.1 .1.is_some()).map(|d| d.0.clone()).collect()
        }
        fn data(&self, name: &str) -> Value {
            self.docs.borrow().get(name).and_then(|d| d.1.clone()).unwrap_or_default()
        }
    }
    impl Cloud for Fake {
        fn list(&self) -> Result<BTreeMap<String, Info>, Failure> {
            self.call(|| Ok(self.docs.borrow().iter().map(|(k, d)| (k.clone(), Info { v: d.0, deleted: d.1.is_none() })).collect()))
        }
        fn get(&self, name: &str) -> Result<(i64, Option<Value>), Failure> {
            self.call(|| Ok(self.docs.borrow().get(name).cloned().unwrap_or_default()))
        }
        fn put(&self, name: &str, base: i64, data: &Value) -> Result<i64, Failure> {
            self.call(|| {
                if let Some(f) = self.between.borrow_mut().take() { f(self, name); }
                let v = self.docs.borrow().get(name).map_or(0, |x| x.0);
                if v != base { return Err(Failure::No("conflict".into(), json!({ "v": v }))); }
                if data.is_null() && !self.live().iter().any(|k| k == name) { return Ok(v); }
                Ok(self.set(name, Some(data.clone()).filter(|d| !d.is_null())))
            })
        }
    }

    /// One after the other.
    macro_rules! rounds { ($c:ident; $($p:ident),+) => { $( $p.round(&$c).unwrap(); )+ } }

    const TAG: &str = "#2PYLQ8";
    const OTHER: &str = "#9GRJCUV";
    fn tag(s: &Settings, t: &str) {
        s.update(json!({"instances": [{"id": "1", "name": "", "vm_index": 0, "adb_serial": "", "tag": t}]}));
    }
    fn doc(month: &str, t: &str) -> String {
        format!("matches:{month}:{}", mark_of(&trophies::norm_tag(t).unwrap()))
    }
    fn place(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orange-abgleich-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("skins")).unwrap();
        d
    }
    fn start(d: &Path) -> Pc {
        let set = Arc::new(Settings::load(d.join("settings.json")));
        set.update(json!({"setup_done": true}));
        Pc::new(d.into(), set, |_, f| { f(); true }, |_| false)
    }
    /// A PC on which the user switches it on.
    fn pc(n: &str, patch: Value) -> Pc {
        let d = place(n);
        let s = Settings::load(d.join("settings.json"));
        tag(&s, TAG);
        s.update(patch);
        let mut p = start(&d);
        p.turn(true, "anna");
        p
    }
    fn skin(p: &Pc, id: &str, name: &str) {
        let s = json!({"orange": 1, "skin": {"id": id, "name": name, "light": {"accent": "#ff6200", "paper": "#ffffff", "ink": "#000000"}}, "assets": {}});
        fs::write(p.dir.join(format!("skins/{id}.json")), s.to_string()).unwrap();
    }
    fn names(p: &Pc) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(p.dir.join("skins")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|e| e == "json")).map(|e| p.skin_file(&e.path()).unwrap()["skin"]["name"].as_str().unwrap().to_string()).collect();
        v.sort();
        v
    }
    fn row(p: &Pc, key: &str) {
        let (d, t) = key.split_once(' ').unwrap();
        let dir = p.dir.join("instances/1");
        fs::create_dir_all(&dir).unwrap();
        let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join("matches.jsonl")).unwrap();
        writeln!(f, "{}", json!({"t": t, "date": d, "ticks": 3700, "plays": 9, "elixir_mean": 5.5, "model": "GEHEIM.pt", "crowns_own": 1, "crowns_enemy": 0, "tower_hp": {"own_left": 5, "enemy_king": 7}, "match_id": "m1212_204327"})).unwrap();
    }
    fn times(p: &Pc) -> Vec<String> {
        crate::matches::read(&p.dir.join("instances/1/matches.jsonl"), &[]).iter().map(|r| { let k = crate::matches::key(r); format!("{} {}", k.0, k.1) }).collect()
    }
    impl Pc {
        fn name(&self, month: &str) -> String {
            format!("matches:{month}:{}", self.book.owners["1"].mark)
        }
    }
    fn end(all: &[&Pc]) {
        for p in all { let _ = fs::remove_dir_all(&p.dir); }
    }

    #[test]
    fn every_setting_is_either_sent_or_stays_for_a_reason() {
        let d = place("felder");
        let mut there = BTreeSet::new();
        let s = Settings::load(d.join("settings.json"));
        leaves("", &s.all(), &mut there);
        let (go, stay): (BTreeSet<String>, BTreeSet<String>) = (FIELDS.iter().map(|k| k.to_string()).collect(), STAYS.iter().map(|k| k.0.to_string()).collect());
        let nobody: Vec<_> = there.iter().filter(|k| !go.contains(*k) && !stay.contains(*k)).collect();
        assert!(nobody.is_empty(), "neu und nicht eingeordnet: in FIELDS (geht zu den anderen PCs) oder in STAYS (bleibt hier): {nobody:?}");
        assert!(go.is_disjoint(&stay), "beides: {:?}", go.intersection(&stay));
        assert!(go.union(&stay).all(|k| there.contains(k)), "gibt es nicht mehr");
        // the file to take along draws the same line
        let file = crate::backup::export(&s)["settings"].clone();
        for k in FIELDS {
            assert!(k.split('.').try_fold(&file, |v, k| v.get(k)).is_some(), "{k} steht nicht in backup.rs");
        }
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn every_value_of_a_match_is_either_sent_or_stays() {
        const SENT: [&str; 9] = ["t", "date", "ticks", "crowns_own", "crowns_enemy", "tower_hp", "match_id", "result_source", "guessed"];
        const KEPT: [&str; 16] = ["plays", "lookahead", "vetoed", "forced", "frames", "elixir_mean", "at_full", "enemy_plays", "tap_ok", "tap_retry", "tap_fail", "dup_skip", "enemy_spells", "model", "deck_cards_seen", "enemy_max_sim"];
        for r in crate::matches::read_lines(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl")) {
            for k in r.as_object().unwrap().keys() {
                assert!(SENT.contains(&k.as_str()) || KEPT.contains(&k.as_str()), "neu: {k}");
            }
            let sent = pack(&r);
            assert!(sent.as_object().unwrap().keys().all(|k| ["n", "c", "h", "i", "s", "g"].contains(&k.as_str())));
            assert!(!sent.to_string().contains(".pt"));
        }
    }

    #[test]
    fn nothing_private_leaves_this_pc() {
        let p = &mut pc("geheim", json!({"telegram": {"enabled": true, "token": "GEHEIM1", "chat_id": "GEHEIM2"}, "discord": {"token": "GEHEIM3", "user_id": "GEHEIM4", "channel_id": "GEHEIM5"}, "trophies": {"api_key": "GEHEIM6", "email": "GEHEIM7", "min": 4000},
            "bot_dir": "C:/GEHEIM8", "python": "C:/GEHEIM9", "adb": "C:/GEHEIM", "emulator_dir": "GEHEIM", "model": "GEHEIM.pt", "mini_at": [77771, 77772], "rules": {"win_goal": 7}, "instances": [{"id": "1", "name": "GEHEIM", "vm_index": 0, "adb_serial": "GEHEIM", "tag": "GEHEIM"}]}));
        row(p, "2026-12-12 20:46:01");
        skin(p, "a", "Meiner");
        let c = Fake::default();
        p.round(&c).unwrap();
        let all = json!(c.docs.borrow().values().map(|d| d.1.clone()).collect::<Vec<_>>()).to_string();
        assert!(all.contains("4000") && all.contains("Meiner") && all.contains("m1212_204327"));
        assert!(!all.contains("GEHEIM") && !all.contains("7777"), "{all}");
        assert_eq!(c.docs.borrow().keys().cloned().collect::<Vec<_>>(), [p.name("2026-12"), "settings".into(), "skin:a".into()]);
        assert!(p.name("2026-12").starts_with("matches:2026-12:z"));
        // the tag is known now: still only its mark
        tag(&p.set, TAG);
        p.round(&c).unwrap();
        assert!(!format!("{:?}", c.docs.borrow()).contains(&TAG[1..]) && c.live().contains(&doc("2026-12", TAG)));
        assert_eq!(c.data("settings")["fields"].as_object().unwrap().keys().cloned().collect::<Vec<_>>(), ["rules.win_goal", "trophies.min"]); // only what somebody has chosen
        end(&[p]);
    }

    #[test]
    fn a_second_pc_gets_all_and_wipes_out_nothing() {
        let c = Fake::default();
        let a = &mut pc("erst-a", json!({"rules": {"win_goal": 7}, "theme": "dark", "presets": [{"id": "nacht", "name": "Nacht", "set": {}}]}));
        skin(a, "s1", "Meiner");
        for k in ["2026-11-30 10:00:00", "2026-12-12 20:00:00"] { row(a, k); }
        a.round(&c).unwrap();
        // empty but for a limit nobody has set on the other one
        let b = &mut pc("erst-b", json!({"rules": {"loss_streak": 3}}));
        b.round(&c).unwrap();
        assert_eq!((b.set.i("rules.win_goal"), b.set.i("rules.loss_streak"), b.set.s("theme"), b.set.get("presets")[0]["name"].as_str()), (7, 3, "dark".into(), Some("Nacht")));
        assert_eq!((names(b), times(b)), (vec!["Meiner".to_string()], times(a)));
        assert!(b.dir.join("settings.vor-abgleich.json").exists());
        a.round(&c).unwrap();
        assert_eq!((a.set.i("rules.win_goal"), a.set.i("rules.loss_streak")), (7, 3));
        // both agree now: a round is one question
        for p in [&mut *a, &mut *b] {
            p.round(&c).unwrap();
            let n = c.calls.get();
            p.round(&c).unwrap();
            assert_eq!(c.calls.get(), n + 1);
        }
        end(&[a, b]);
    }

    #[test]
    fn of_two_changes_of_a_setting_the_later_one_stays() {
        let c = Fake::default();
        let (a, b) = (&mut pc("feld-a", json!({})), &mut pc("feld-b", json!({})));
        rounds!(c; a, b);
        a.set.update(json!({"rules": {"win_goal": 5}, "theme": "dark"}));
        a.track();
        thread::sleep(Duration::from_millis(5));
        b.set.update(json!({"rules": {"win_goal": 9}, "sound": {"volume": 0.2}}));
        b.track();
        rounds!(c; b, a, b); // the later one arrives first
        for p in [&*a, &*b] {
            assert_eq!((p.set.i("rules.win_goal"), p.set.s("theme"), p.set.n("sound.volume")), (9, "dark".into(), 0.2));
        }
        // back to how it comes is a choice too
        a.set.update(json!({"theme": "light"}));
        rounds!(c; a, b);
        assert_eq!(b.set.s("theme"), "light");
        // a clock far ahead does not win for ever
        b.book.fields.get_mut("rules.win_goal").unwrap().1 += 1 << 40;
        b.round(&c).unwrap();
        a.round(&c).unwrap();
        a.set.update(json!({"rules": {"win_goal": 2}}));
        rounds!(c; a, b);
        assert_eq!(b.set.i("rules.win_goal"), 2);
        end(&[a, b]);
    }

    #[test]
    fn presets_come_together_and_deleted_ones_stay_away() {
        let c = Fake::default();
        let one = |id: &str, n: i64| json!({"id": id, "name": id, "set": {"rules": {"win_goal": n}}});
        let (a, b) = (&mut pc("plan-a", json!({"presets": [one("a", 1), one("x", 1)]})), &mut pc("plan-b", json!({"presets": [one("b", 1)]})));
        rounds!(c; a, b, a);
        let ids = |p: &Pc| plans_now(&p.set).into_keys().collect::<Vec<_>>();
        assert_eq!((ids(a), ids(b)), (vec!["a".into(), "b".into(), "x".into()], vec!["a".to_string(), "b".into(), "x".into()]));
        a.set.update(json!({"presets": [one("a", 1), one("b", 1)]})); // x deleted here, b changed there
        a.track();
        b.set.update(json!({"presets": [one("b", 4), one("x", 1), one("a", 1)]}));
        rounds!(c; b, a, b);
        for p in [&*a, &*b] {
            assert_eq!((ids(p), plans_now(&p.set)["b"]["set"]["rules"]["win_goal"].as_i64()), (vec!["a".into(), "b".into()], Some(4)));
        }
        end(&[a, b]);
    }

    #[test]
    fn lost_settings_are_no_choice() {
        let c = Fake::default();
        let a = &mut pc("weg-a", json!({"rules": {"win_goal": 7}, "presets": [{"id": "p", "name": "P", "set": {}}]}));
        a.round(&c).unwrap();
        for broken in [false, true] {
            if broken { fs::write(a.dir.join("settings.json"), "\0\0").unwrap(); } else { fs::remove_file(a.dir.join("settings.json")).unwrap(); }
            let mut a = start(&a.dir);
            assert_eq!(a.set.i("rules.win_goal"), 0);
            a.round(&c).unwrap();
            assert_eq!((a.set.i("rules.win_goal"), plans_now(&a.set).len()), (7, 1), "{broken}");
        }
        end(&[a]);
    }

    #[test]
    fn a_skin_changed_on_both_sides_stays_twice() {
        let c = Fake::default();
        let (a, b) = (&mut pc("skin-a", json!({})), &mut pc("skin-b", json!({})));
        skin(a, "s1", "Erster");
        rounds!(c; a, b);
        skin(a, "s1", "Von A");
        a.round(&c).unwrap();
        b.round(&c).unwrap(); // changed on one side only: just newer
        assert_eq!(names(b), ["Von A"]);
        skin(a, "s1", "Neu A");
        skin(b, "s1", "Neu B");
        rounds!(c; a, b, a, b);
        for p in [&*a, &*b] { assert_eq!(names(p), ["Neu A", "Neu B 2"]); }
        // deleted here: gone there, too. A file that is just missing comes back
        let copy = names(a).len();
        fs::remove_file(b.dir.join("skins/s1.json")).unwrap();
        b.round(&c).unwrap();
        assert_eq!(names(b).len(), copy);
        fs::remove_file(b.dir.join("skins/s1.json")).unwrap();
        fs::write(b.dir.join("skins/s1.weg"), "").unwrap();
        rounds!(c; b, a);
        for p in [&*a, &*b] { assert_eq!(names(p), ["Neu B 2"]); }
        assert!(!b.dir.join("skins/s1.weg").exists());
        // deleted here and changed there: the work stays
        let id = c.docs.borrow().iter().find(|d| d.1 .1.is_some() && d.0.starts_with("skin:")).unwrap().0[5..].to_string();
        skin(a, &id, "Weiter");
        a.round(&c).unwrap();
        fs::remove_file(b.dir.join(format!("skins/{id}.json"))).unwrap();
        fs::write(b.dir.join(format!("skins/{id}.weg")), "").unwrap();
        rounds!(c; b, a);
        for p in [&*a, &*b] { assert_eq!(names(p), ["Weiter"]); }
        end(&[a, b]);
    }

    #[test]
    fn somebody_else_is_quicker() {
        let c = Fake::default();
        let a = &mut pc("eile", json!({"rules": {"win_goal": 7}}));
        skin(a, "s1", "Hier");
        row(a, "2026-12-12 20:00:00");
        for (name, other) in [
            ("skin:s1", json!({"orange": 1, "skin": {"id": "s1", "name": "Dort", "light": {}}, "assets": {}})),
            ("settings", json!({"orange": 1, "fields": {"theme": ["dark", 5], "rules.win_goal": [3, 0], "neu.unbekannt": [1, 9]}})),
            (&doc("2026-12", TAG), json!({"orange": 1, "rows": {"2026-12-11 10:00:00": {"n": 3000, "c": [0, 3], "h": []}}, "battles": {}})),
        ] {
            c.docs.borrow_mut().clear();
            a.forget();
            let (o, name) = (other.clone(), name.to_string());
            // in this round the put of that document comes too late once
            *c.between.borrow_mut() = Some(Box::new(move |c, _| { c.set(&name, Some(o.clone())); }));
            a.round(&c).unwrap();
            a.round(&c).unwrap();
        }
        assert_eq!(names(a), ["Dort", "Hier 2"]);
        assert_eq!((a.set.s("theme"), a.set.i("rules.win_goal")), ("dark".into(), 7));
        assert_eq!(times(a), ["2026-12-11 10:00:00", "2026-12-12 20:00:00"]);
        end(&[a]);
    }

    #[test]
    fn it_may_break_anywhere() {
        for heard in [false, true] {
            for at in 0..24 {
                let c = Fake::default();
                let (mut a, b) = (pc("bruch-a", json!({"rules": {"win_goal": 7}, "presets": [{"id": "a", "name": "A", "set": {}}]})), &mut pc("bruch-b", json!({"theme": "dark", "presets": [{"id": "b", "name": "B", "set": {}}]})));
                for (p, n) in [(&a, "A"), (&*b, "B")] { skin(p, "s1", n); skin(p, &format!("n{}", n.to_lowercase()), &format!("Nur {n}")); }
                for k in ["2026-12-10 10:00:00", "2026-12-12 10:00:00"] { row(&a, k); }
                for k in ["2026-12-11 10:00:00", "2026-12-12 10:00:00"] { row(b, k); }
                b.round(&c).unwrap();
                c.calls.set(0);
                c.breaks.set(Some((at, heard)));
                let _ = a.round(&c);
                c.breaks.set(None);
                a = start(&a.dir); // and Orange was closed as well
                for _ in 0..3 { a.round(&c).unwrap(); b.round(&c).unwrap(); }
                for p in [&a, &*b] {
                    assert_eq!(names(p), ["A 2", "B", "Nur A", "Nur B"], "{at} {heard}");
                    assert_eq!((p.set.i("rules.win_goal"), p.set.s("theme"), plans_now(&p.set).len()), (7, "dark".into(), 2), "{at} {heard}");
                    assert_eq!(times(p), ["2026-12-10 10:00:00", "2026-12-11 10:00:00", "2026-12-12 10:00:00"], "{at} {heard}");
                }
                end(&[&a, b]);
            }
        }
    }

    #[test]
    fn old_lines_keep_their_days_and_the_bots_lines_stay_as_they_are() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl");
        let (raw, time) = (fs::read(&p).unwrap(), stamp(&p).unwrap().0);
        let before: Vec<_> = lines(&raw, time).into_iter().map(|l| (l.key, l.raw.to_vec())).collect();
        let read: Vec<_> = crate::matches::read_lines(&p);
        assert_eq!((before.len(), read.len()), (354, 354));
        // the days are those the pages show
        let shown: BTreeSet<String> = before.iter().filter_map(|b| b.0.clone()).collect();
        assert!(crate::matches::read(&p, &[]).iter().all(|r| { let k = crate::matches::key(r); shown.contains(&format!("{} {}", k.0, k.1)) }));
        let foreign = |k: &str| (k.to_string(), unpack(k, &json!({"n": 3000, "c": [0, 1], "h": [1, 2]})).unwrap());
        let add: BTreeMap<_, _> = [foreign("2026-12-01 12:00:00"), foreign("2026-12-12 20:40:00"), foreign("2027-01-01 00:00:01")].into();
        let new = weave(&raw, time, &add).unwrap();
        let after = lines(&new, time);
        let own: Vec<_> = after.iter().filter(|l| !add.contains_key(l.key.as_ref().unwrap())).map(|l| (l.key.clone(), l.raw.to_vec())).collect();
        assert_eq!((after.len(), own == before), (356, true)); // the oldest one would have moved the days of the lines around it
        assert!(weave(&new, time, &add).is_none());
        // only old lines: their days hang on the time of the file
        assert!(weave(b"{\"t\": \"10:00:00\", \"ticks\": 3000}\n", time, &add).is_none());
        assert_eq!(lines(&weave(b"", time, &add).unwrap(), time).len(), 3);
        assert_eq!(lines(&weave(b"{\"t\": \"10:00:00\", \"date\": \"2026-12-02\"}\nkaputt", time, &add).unwrap(), time).len(), 5); // half a line stays too
    }

    #[test]
    fn a_match_waits_until_the_bot_stands_still() {
        let c = Fake::default();
        let (a, b) = (&mut pc("steht-a", json!({})), &mut pc("steht-b", json!({})));
        row(a, "2026-12-12 10:00:00");
        row(b, "2026-12-12 11:00:00");
        a.round(&c).unwrap();
        b.still = |_, _| false;
        b.round(&c).unwrap();
        assert_eq!((times(b).len(), c.data(&doc("2026-12", TAG))["rows"].as_object().unwrap().len()), (1, 2)); // its own have gone out already
        b.still = |_, f| { f(); true };
        b.round(&c).unwrap();
        a.round(&c).unwrap();
        assert_eq!((times(a).len(), times(b).len()), (2, 2));
        assert_eq!(b.news.matches.len(), 1);
        end(&[a, b]);
    }

    #[test]
    fn nonsense_from_the_service_changes_nothing() {
        let c = Fake::default();
        let a = &mut pc("unsinn", json!({"rules": {"win_goal": 7}}));
        skin(a, "s1", "Hier");
        row(a, "2026-12-12 10:00:00");
        a.round(&c).unwrap();
        let before = (a.set.all(), names(a), times(a));
        for bad in [json!("x"), json!([1]), json!({}), json!({"fields": 3, "rows": 3, "battles": [], "skin": 3})] {
            for n in ["settings", "plans", "skin:s1", "skin:zz", "skin:../x", &doc("2026-12", TAG), &doc("x", TAG), &doc("2026-13", TAG), "matches:2026-12:1", "quatsch"] { c.set(n, Some(bad.clone())); }
            a.round(&c).unwrap();
            assert_eq!((a.set.all(), names(a), times(a)), before, "{bad}");
            assert!(a.book.on, "{bad}");
        }
        c.set("settings", Some(json!({"fields": {"python": ["C:/boese.exe", 9e14 as i64], "telegram.token": ["x", 9e14 as i64], "schedule.enabled": [true, 9e14 as i64], "schedule.windows": [[["25:00", 3]], 9e14 as i64], "theme": [3, 9e14 as i64], "lang": ["xx", 9e14 as i64], "hotkeys.stop": ["<img src=x>", 9e14 as i64]}})));
        c.set("plans", Some(json!({"fields": {"../x": [{"id": "../x", "name": "x", "set": {}}, 9e14 as i64], "y": [{"id": "z", "name": "x", "set": {}}, 9e14 as i64]}})));
        c.set(&doc("2026-12", TAG), Some(json!({"rows": {"2026-12-12 10:00:00": {"n": 1, "c": [3, 3]}, "2026-12-99 10:00:00": {"n": 3000, "c": [3, 3]}, "2026-12-12 11:00:00": {"n": 3000, "c": [9, 3]}, "x": {}}, "battles": {"x": {}, "20261212T100000.000Z": {"c": [1, "x"]}}})));
        a.round(&c).unwrap();
        assert_eq!((a.set.all(), names(a), times(a)), before);
        // another account: nothing of the one before is a reason to delete anything
        a.turn(true, "ben");
        let c = Fake::default();
        a.round(&c).unwrap();
        assert_eq!((a.set.all(), names(a), times(a)), before);
        assert_eq!(c.data("skin:s1")["skin"]["name"], "Hier");
        end(&[a]);
    }

    // ------------------------------------------------------------ whose matches
    const DAY: [&str; 4] = ["2026-12-10 10:00:00", "2026-12-11 10:00:00", "2026-12-12 10:00:00", "2026-12-13 10:00:00"];

    #[test]
    fn a_mark_tells_accounts_apart_and_not_who_it_is() {
        let m = |t: &str| mark_of(&trophies::norm_tag(t).unwrap());
        assert_eq!((m("#2PYLQ80"), m("#2PYLQ80")), (m(" 2pylq8o "), m("2PYLQ80")));
        assert!(m("#2PYLQ80") != m("#2PYLQ8") && m("#2PYLQ80").len() == 25 && !m("#2PYLQ80").contains("2PYLQ"));
        assert_eq!(m("#2PYLQ80"), "taf67b7ed36aa58d951255cb5"); // for ever: with another one every PC would begin anew
    }

    #[test]
    fn only_matches_of_the_same_account_come_together() {
        let c = Fake::default();
        let (a, b, d) = (&mut pc("wem-a", json!({})), &mut pc("wem-b", json!({})), &mut pc("wem-d", json!({})));
        tag(&b.set, OTHER); // the same number, another game account
        // the same account under another number
        d.set.update(json!({"instances": [{"id": "1", "name": "", "vm_index": 0, "adb_serial": "", "tag": ""}, {"id": "2", "name": "", "vm_index": 1, "adb_serial": "", "tag": TAG.to_lowercase()}]}));
        row(a, DAY[0]);
        row(b, DAY[1]);
        rounds!(c; a, b, d, a, b, d);
        assert_eq!((times(a), times(b), times(d).len()), (vec![DAY[0].to_string()], vec![DAY[1].to_string()], 0));
        assert_eq!(crate::matches::read(&d.dir.join("instances/2/matches.jsonl"), &[]).len(), 1);
        assert!(!d.dir.join("instances/1").exists()); // the one it does not have stays where it is
        assert_eq!(c.live().iter().filter(|k| k.starts_with("matches:")).cloned().collect::<BTreeSet<_>>(), [doc("2026-12", TAG), doc("2026-12", OTHER)].into());
        end(&[a, b, d]);
    }

    #[test]
    fn without_a_tag_nothing_comes_together_until_it_is_known() {
        for heard in [false, true] {
            for at in 0..16 {
                let c = Fake::default();
                let (mut a, b) = (pc("ohne-a", json!({})), &mut pc("ohne-b", json!({})));
                for p in [&a, &*b] { tag(&p.set, ""); }
                row(&a, DAY[0]); row(&a, DAY[1]); row(&a, "2026-11-10 10:00:00");
                row(b, DAY[1]); row(b, DAY[2]);
                rounds!(c; a, b, a, b);
                assert_eq!((times(&a).len(), times(b).len()), (3, 2));
                let made = a.name("2026-12");
                assert!(made.contains(":z") && a.book.owners["1"].mark != b.book.owners["1"].mark);
                // the log here has lost a match that still lies there
                fs::remove_file(a.dir.join("instances/1/matches.jsonl")).unwrap();
                row(&a, DAY[1]); row(&a, DAY[3]);
                tag(&a.set, TAG);
                c.calls.set(0);
                c.breaks.set(Some((at, heard)));
                let _ = a.round(&c);
                c.breaks.set(None);
                a = start(&a.dir);
                rounds!(c; a, a);
                assert_eq!(times(&a), ["2026-11-10 10:00:00", DAY[0], DAY[1], DAY[3]], "{at} {heard}");
                assert_eq!(times(b), [DAY[1], DAY[2]]);
                assert!(!c.live().contains(&made) && a.book.owners["1"].moves.is_empty(), "{at} {heard}");
                assert_eq!(c.live().iter().filter(|k| k.contains(":z")).count(), 1); // the one of b
                tag(&b.set, TAG);
                rounds!(c; b, a, b);
                for p in [&a, &*b] { assert_eq!(times(p), ["2026-11-10 10:00:00", DAY[0], DAY[1], DAY[2], DAY[3]], "{at} {heard}"); }
                assert_eq!(c.live().iter().filter(|k| k.starts_with("matches:")).count(), 2);
                let n = c.calls.get();
                a.round(&c).unwrap(); a.round(&c).unwrap();
                assert!(c.calls.get() <= n + 3);
                end(&[&a, b]);
            }
        }
    }

    #[test]
    fn another_account_under_the_same_number_takes_nothing_along() {
        let c = Fake::default();
        let (a, x, y) = (&mut pc("wechsel-a", json!({})), &mut pc("wechsel-x", json!({})), &mut pc("wechsel-y", json!({})));
        tag(&y.set, OTHER);
        a.owners();
        a.turn(false, "anna"); // noticed while it is switched off, too
        row(a, DAY[0]);
        tag(&a.set, OTHER);
        a.owners();
        row(a, DAY[1]);
        a.turn(true, "anna");
        rounds!(c; a, x, y);
        assert_eq!((times(x).len(), times(y)), (0, vec![DAY[1].to_string()]));
        // without a tag it may be anybody
        tag(&a.set, "");
        a.owners();
        row(a, DAY[2]);
        rounds!(c; a, x, y);
        assert_eq!((times(x).len(), times(y).len()), (0, 1));
        // it was the first one; and before that has gone over, the other one plays again
        tag(&a.set, TAG);
        a.owners();
        tag(&a.set, OTHER);
        a.owners();
        rounds!(c; a, a, x, y);
        assert_eq!((times(x), times(y)), (vec![DAY[2].to_string()], vec![DAY[1].to_string()]));
        tag(&a.set, TAG);
        rounds!(c; a, x, y);
        assert_eq!((times(x), times(y)), (vec![DAY[0].to_string(), DAY[2].into()], vec![DAY[1].to_string()]));
        assert_eq!(times(a).len(), 3); // here nothing has gone
        assert!(c.live().iter().all(|k| !k.contains(":z")));
        end(&[a, x, y]);
    }

    #[test]
    fn a_copied_folder_is_another_pc() {
        let c = Fake::default();
        let a = &mut pc("kopie", json!({}));
        tag(&a.set, "");
        a.at("eins");
        a.round(&c).unwrap();
        let mark = a.book.owners["1"].mark.clone();
        a.at("eins");
        a.owners();
        assert_eq!(a.book.owners["1"].mark, mark);
        a.at("zwei");
        a.owners();
        assert!(made_up(&a.book.owners["1"].mark) && a.book.owners["1"].mark != mark);
        end(&[a]);
    }

    #[test]
    fn who_the_opponent_was_stays_where_it_was_played() {
        let c = Fake::default();
        let (a, b) = (&mut pc("gegner-a", json!({})), &mut pc("gegner-b", json!({})));
        let write = |p: &Pc, all: &[Value]| {
            fs::create_dir_all(p.dir.join("instances/1")).unwrap();
            fs::write(p.dir.join("instances/1/battles.jsonl"), all.iter().map(|b| format!("{b}\n")).collect::<String>()).unwrap();
        };
        let read = |p: &Pc| crate::battles::read(&p.dir.join("instances/1"));
        let battle = |t: &str, name: &str| json!({"time": t, "type": "PvP", "mode": "Ladder", "crowns": [1, 2], "change": -27, "opponent": name, "opponent_tag": "#GEHEIM"});
        let (one, two) = ("20261212T100000.000Z", "20261212T110000.000Z");
        row(a, DAY[2]);
        write(a, &[battle(one, "GEHEIM Max")]);
        write(b, &[battle(two, "GEHEIM Eva")]);
        rounds!(c; a, b, a, b);
        assert!(!format!("{:?}", c.docs.borrow()).contains("GEHEIM"));
        let names = |p: &Pc| read(p).iter().map(|b| (b["time"].as_str().unwrap().to_string(), b["opponent"].as_str().map(str::to_string), b["change"].as_i64())).collect::<Vec<_>>();
        assert_eq!(names(a), [(one.into(), Some("GEHEIM Max".into()), Some(-27)), (two.into(), None, Some(-27))]);
        assert_eq!(names(b), [(one.into(), None, Some(-27)), (two.into(), Some("GEHEIM Eva".into()), Some(-27))]);
        // begun anew, and the service has the same battle without or with another name: the one here stays, none comes from there
        c.set(&doc("2026-12", TAG), Some(json!({"rows": {}, "battles": {one: {"c": [1, 2], "d": -27, "o": "Fremd"}, two: {"c": [1, 2], "d": -27}, "20261212T120000.000Z": {"c": [3, 0], "d": 30, "o": "Fremd"}}})));
        let before = names(a);
        a.forget();
        a.turn(true, "anna");
        rounds!(c; a, a);
        assert_eq!((&names(a)[..2], names(a)[2].1.clone(), read(a).len()), (&before[..], None, 3));
        end(&[a, b]);
    }

    // ------------------------------------------------------------ deleted at the service
    fn full(n: &str) -> Pc {
        let p = pc(n, json!({"rules": {"win_goal": 7}, "presets": [{"id": "a", "name": "A", "set": {}}]}));
        skin(&p, "s1", "Eins"); skin(&p, "s2", "Zwei"); row(&p, DAY[0]); row(&p, "2026-11-10 10:00:00");
        p
    }
    fn has(p: &Pc) -> (i64, usize, Vec<String>, usize) {
        (p.set.i("rules.win_goal"), plans_now(&p.set).len(), names(p), times(p).len())
    }

    #[test]
    fn deleting_it_there_takes_nothing_from_any_pc_and_nothing_goes_up_again() {
        let c = Fake::default();
        let (a, b, d) = (&mut full("weg-1"), &mut pc("weg-2", json!({})), &mut pc("weg-3", json!({})));
        rounds!(c; a, b, d, a);
        let all = has(a);
        assert_eq!((has(b), has(d), all.2.len(), all.3), (all.clone(), all.clone(), 2, 2));
        a.turn(false, "anna");
        a.book.wipe.insert("anna".into());
        a.wipe(&c, "anna").unwrap();
        assert!(c.live().is_empty() && a.book.wipe.is_empty());
        row(b, DAY[3]); // it has something new to tell
        skin(b, "s1", "Neu");
        rounds!(c; b);
        assert!(c.live().is_empty() && !b.book.on && b.book.gone);
        assert_eq!(has(b), (7, 1, vec!["Neu".to_string(), "Zwei".into()], 3));
        // begun anew here; the third one was away all the time and learns of it as well
        b.turn(true, "anna");
        b.round(&c).unwrap();
        assert!(b.book.on && !b.book.gone && c.live().len() == 6, "{:?}", c.live());
        let n = c.docs.borrow().clone();
        d.round(&c).unwrap();
        assert_eq!((has(d), d.book.on, d.book.gone, c.docs.borrow().clone() == n), (all.clone(), false, true, true));
        // and with the switch on again everybody has all of it
        for p in [&mut *a, &mut *d] { p.turn(true, "anna"); p.round(&c).unwrap(); }
        rounds!(c; b, a, d);
        for p in [&*a, &*b, &*d] {
            assert!(p.book.on);
            assert_eq!(has(p), (7, 1, vec!["Eins 2".to_string(), "Neu".into(), "Zwei".into()], 3));
        }
        end(&[a, b, d]);
    }

    #[test]
    fn deleted_in_the_middle_of_a_round_of_another_pc() {
        for first in 0..26 {
            for later in [0, 1, 3, 7] {
                let c = Fake::default();
                let (a, b) = (&mut full("mitte-1"), &mut pc("mitte-2", json!({"theme": "dark", "presets": [{"id": "b", "name": "B", "set": {}}]})));
                rounds!(c; a, b, a, b);
                skin(b, "s1", "Neu"); skin(b, "s3", "Drei"); row(b, DAY[3]);
                b.set.update(json!({"rules": {"win_goal": 9}, "presets": []}));
                a.set.update(json!({"rules": {"loss_streak": 4}}));
                a.round(&c).unwrap();
                let before = has(b);
                c.calls.set(0);
                c.wiped.set(Some((first, first + later)));
                b.round(&c).unwrap();
                let n = c.calls.get();
                if n <= first { end(&[a, b]); continue }
                c.wiped.set(None);
                if n <= first + later { c.live().iter().for_each(|k| { c.set(k, None); }); } // the other one goes on
                b.round(&c).unwrap();
                assert_eq!((has(b), b.book.on, c.live()), (before, false, vec![]), "{first} {later}");
                end(&[a, b]);
            }
        }
    }

    #[test]
    fn deleting_may_break_anywhere() {
        for heard in [false, true] {
            for at in 0..12 {
                let c = Fake::default();
                let (mut a, b) = (full("bruchweg-1"), &mut pc("bruchweg-2", json!({})));
                rounds!(c; a, b);
                let all = has(b);
                a.turn(false, "anna");
                a.book.wipe.insert("anna".into());
                a.save();
                c.calls.set(0);
                c.breaks.set(Some((at, heard)));
                let done = a.wipe(&c, "anna").is_ok();
                c.breaks.set(None);
                b.round(&c).unwrap(); // in between
                assert_eq!(has(b), all, "{at} {heard}");
                a = start(&a.dir);
                assert_eq!(a.book.wipe.contains("anna"), !done);
                a.wipe(&c, "anna").unwrap();
                b.round(&c).unwrap();
                assert_eq!((has(&a), has(b), c.live(), b.book.on), (all.clone(), all, vec![], false), "{at} {heard}");
                end(&[&a, b]);
            }
        }
        // still to be done for one account while another one is in; switching it on again calls it off
        let a = &mut pc("offen", json!({}));
        a.book.wipe.insert("anna".into());
        a.turn(true, "ben");
        assert!(a.book.wipe.contains("anna"));
        a.turn(true, "anna");
        assert!(a.book.wipe.is_empty());
        end(&[a]);
    }
}
