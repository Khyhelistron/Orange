//! Settings, data folder, log file and translated texts.
//! Settings keep the key names of the old Clashbot app, so an existing settings.json carries over.
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex, OnceLock,
    },
};

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        // for the tests; a finished program keeps to its own places, whatever the environment says
        if let Some(d) = env::var_os("ORANGE_DATA_DIR").filter(|_| cfg!(debug_assertions)) {
            let d = PathBuf::from(d);
            let _ = fs::create_dir_all(&d);
            return d;
        }
        // a folder "daten" next to the program keeps everything there
        if let Some(d) = env::current_exe().ok().and_then(|e| Some(e.parent()?.join("daten"))).filter(|d| d.is_dir()) {
            return d;
        }
        let base = env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("Orange");
        let first = !dir.join("settings.json").exists();
        let _ = fs::create_dir_all(&dir);
        if first {
            carry_over(&base.join("Clashbot"), &dir);
        }
        dir
    })
    .clone()
}

/// Replaces a file in one go, so that it is never half written.
pub fn write(p: &Path, text: &[u8]) -> std::io::Result<()> {
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, p)
}

/// First start: copy settings and per-account logs of the old app. The old folder stays as it is.
fn carry_over(old: &Path, new: &Path) {
    let _ = fs::copy(old.join("settings.json"), new.join("settings.json"));
    let Ok(rd) = fs::read_dir(old.join("instances")) else { return };
    for acc in rd.flatten().filter(|e| e.path().is_dir()) {
        let to = new.join("instances").join(acc.file_name());
        let _ = fs::create_dir_all(&to);
        for f in ["trophies.jsonl", "battles.jsonl", "matches.jsonl"] {
            let _ = fs::copy(acc.path().join(f), to.join(f));
        }
    }
}

/// Settings from before this number are changed once when they are loaded: 1 switches recording off, it takes too much space.
const SCHEMA: i64 = 1;

/// How and with what the bot plays, and paths. The page never sees these.
const INTERNAL: [&str; 11] = ["schema", "model", "device", "lookahead", "stream", "python", "bot_dir", "adb", "emulator_dir", "game_versions", "mini_at"];

/// All the page may change by itself. Who is paired, the accounts and everything internal have their own ways.
const PUBLIC: [&str; 35] = [
    "lang", "theme", "skin", "skin_turn", "home_view", "home_chart", "intro", "season", "presets", "stop_at", "run_limit", "schedule", "breaks", "rules", "record", "recovery.enabled", "power", "sound",
    "keep_awake", "desktop_notify", "close_to_tray", "remote_matches", "remote_incidents", "remote_exciting", "shots_min", "quiet", "hotkeys", "report.enabled", "report.at",
    "trophies.api_key", "trophies.min", "telegram.enabled", "telegram.token", "discord.enabled", "discord.token",
];

/// Written down only where somebody has changed them, for they say how the bot works.
const TUNING: [&str; 7] = ["model", "lookahead", "stream", "device", "recovery.unknown_limit", "recovery.hang_s", "recovery.max_per_hour"];
/// Takes them out where they are as they come; true when there was something to take out.
pub fn lean(d: &mut Value) -> bool {
    let normal = defaults();
    TUNING.iter().filter(|path| {
        let (group, k) = path.rsplit_once('.').unwrap_or(("", path));
        let as_it_comes = path.split('.').try_fold(&normal, |v, k| v.get(k));
        let o = if group.is_empty() { Some(&mut *d) } else { d.get_mut(group) }.and_then(Value::as_object_mut);
        o.is_some_and(|o| o.get(k) == as_it_comes && o.shift_remove(k).is_some())
    }).count() > 0
}

/// These lie in the safe of Windows, not in the file.
const SECRETS: [&str; 3] = ["telegram.token", "discord.token", "trophies.api_key"];
#[cfg(not(test))]
use crate::safe;
/// The tests leave Windows' safe alone; one place in it that never works is there for trying that out.
#[cfg(test)]
mod safe {
    use std::{collections::HashMap, sync::Mutex};
    static ALL: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub use crate::safe::name;
    pub fn put(name: &str, text: &str) -> bool {
        !name.contains("voll") && { ALL.lock().unwrap().get_or_insert_default().insert(name.into(), text.into()); true }
    }
    pub fn get(name: &str) -> Option<String> {
        ALL.lock().unwrap().get_or_insert_default().get(name).cloned()
    }
    pub fn forget(name: &str) {
        ALL.lock().unwrap().get_or_insert_default().remove(name);
    }
}

fn at<'a>(d: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    path.split('.').try_fold(d, |d, k| d.get_mut(k))
}

fn defaults() -> Value {
    json!({
        "schema": SCHEMA, "lang": "", "theme": "light", "skin": "orange", "skin_turn": "off", "presets": [], "home_view": "", "home_chart": "", "intro": true,
        "bot_dir": "", "python": "", "model": "2_6hog_expert/hog26-specialist2.pt", "device": "", "stream": true, "lookahead": false,
        "emulator_dir": "", "adb": "", "instances": [], "game_versions": {}, "mini_at": [],
        "stop_at": "23:59", "run_limit": 0,
        "schedule": {"enabled": false, "windows": [["14:00", "18:00"]], "daily_limit": 0},
        "breaks": {"after_match_s": 0, "long_every": 0, "long_min": 15},
        "rules": {"loss_streak": 0, "balance": 0, "win_goal": 0, "trophy_goal": 0},
        "record": {"enabled": false, "keep": 30, "keep_gb": 5, "keep_wins": true},
        "recovery": {"enabled": true, "unknown_limit": 15, "hang_s": 180, "max_per_hour": 6},
        "power": {"enabled": true, "min_battery": 20, "max_temp": 42},
        "trophies": {"api_key": "", "min": 0, "email": "", "mailed": false},
        "sound": {"enabled": true, "volume": 0.6},
        "setup_done": false,
        "keep_awake": true, "desktop_notify": true, "close_to_tray": true, "season": true,
        "telegram": {"enabled": false, "token": "", "chat_id": ""}, "discord": {"enabled": false, "token": "", "user_id": "", "channel_id": ""},
        "remote_matches": true, "remote_incidents": true, "remote_exciting": false, "shots_min": 0,
        "quiet": {"enabled": false, "from": "22:00", "to": "07:00"},
        "hotkeys": {"enabled": false, "pause": "Ctrl+Shift+F9", "stop": "Ctrl+Shift+F10", "mini": "Ctrl+Shift+F11"},
        "report": {"enabled": true, "at": "22:00", "last": ""}
    })
}

fn same_type(a: &Value, b: &Value) -> bool {
    matches!((a, b), (Value::Bool(_), Value::Bool(_)) | (Value::Number(_), Value::Number(_)) | (Value::String(_), Value::String(_)) | (Value::Array(_), Value::Array(_)) | (Value::Object(_), Value::Object(_)))
}

/// Known keys only, and only values of the type the key already has.
fn merge(dst: &mut Map<String, Value>, src: &Map<String, Value>) {
    for (k, v) in src {
        let Some(cur) = dst.get_mut(k) else { continue };
        match (cur, v) {
            (Value::Object(d), Value::Object(s)) if !d.is_empty() && k != "game_versions" => merge(d, s),
            (cur, v) if same_type(cur, v) => *cur = v.clone(),
            _ => {}
        }
    }
}

/// No number here has a use below zero or beyond a million.
fn bound(v: &mut Value) {
    match v {
        Value::Object(o) => o.values_mut().for_each(bound),
        Value::Number(n) if n.as_f64().is_none_or(|n| !(0.0..=1e6).contains(&n)) => *v = json!(if n.as_f64() > Some(0.0) { 1_000_000 } else { 0 }),
        _ => {}
    }
}

pub struct Settings {
    path: PathBuf,
    data: Mutex<Value>, // with the secrets
    kept: Mutex<[String; 3]>, // what the safe holds of them
    /// The file could not be read: the day of the copy that took its place, "" when there was none.
    pub repaired: Option<String>,
    unsaved: AtomicBool, // the disk was full or the file locked: what counts stands only in memory
}

/// The number of an account is the name of its folder too.
pub fn valid_account(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Settings {
    pub fn load(path: PathBuf) -> Self {
        let mut data = defaults();
        let (old, repaired) = crate::backup::load(&path);
        let talks = old.clone().is_some_and(|o| lean(&mut Value::Object(o)));
        if let Some(old) = old {
            merge(data.as_object_mut().unwrap(), &old);
            if old.get("schema").and_then(Value::as_i64).unwrap_or(0) < 1 {
                data["record"]["enabled"] = json!(false);
            }
            data["schema"] = json!(SCHEMA);
        }
        if data["instances"].as_array().is_none_or(|a| a.is_empty()) {
            data["instances"] = json!([{"id": "1", "name": "", "vm_index": 0, "adb_serial": "", "tag": ""}]);
        }
        // a secret that is still in the file moves out of it with the next line that is written
        let kept = SECRETS.map(|k| safe::get(&safe::name(k, &path)).unwrap_or_default());
        let mut moves = false;
        for (k, have) in SECRETS.iter().zip(&kept) {
            let v = at(&mut data, k).unwrap();
            if v == "" { *v = json!(have) } else { moves = true }
        }
        let s = Settings { path, data: Mutex::new(data), kept: Mutex::new(kept), repaired, unsaved: AtomicBool::new(false) };
        if moves || talks || s.repaired.is_some() {
            s.update(json!({}));
        }
        if *s.kept.lock().unwrap() == SECRETS.map(|k| s.s(k)) {
            crate::backup::scrub(&s.path);
        }
        s
    }

    /// Everything, secrets too: never for the page.
    pub fn all(&self) -> Value {
        self.data.lock().unwrap().clone()
    }
    /// Dotted path, e.g. "rules.win_goal"; Null when missing.
    pub fn get(&self, key: &str) -> Value {
        let d = self.data.lock().unwrap();
        key.split('.').try_fold(&*d, |v, k| v.get(k)).cloned().unwrap_or(Value::Null)
    }
    pub fn b(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or(false)
    }
    pub fn n(&self, key: &str) -> f64 {
        self.get(key).as_f64().unwrap_or(0.0)
    }
    pub fn i(&self, key: &str) -> i64 {
        self.n(key) as i64
    }
    pub fn s(&self, key: &str) -> String {
        self.get(key).as_str().unwrap_or("").to_string()
    }

    /// All settings as they would be with this change.
    pub fn merged(&self, patch: &Value) -> Value {
        let mut d = self.data.lock().unwrap().clone();
        if let (Some(dst), Some(src)) = (d.as_object_mut(), patch.as_object()) {
            merge(dst, src);
        }
        d
    }
    pub fn update(&self, patch: Value) {
        let mut d = self.data.lock().unwrap();
        if let (Some(dst), Some(src)) = (d.as_object_mut(), patch.as_object()) {
            merge(dst, src);
        }
        self.save(&d);
    }
    /// Values as they were before, by dotted path.
    pub fn put_back(&self, old: &[(String, Value)]) {
        let mut d = self.data.lock().unwrap();
        for (path, v) in old {
            if let Some(x) = at(&mut d, path) {
                *x = v.clone();
            }
        }
        self.save(&d);
    }
    /// Secrets go into the safe first. Only what can be read there again stays out of the file.
    fn save(&self, d: &Value) {
        let (mut d, mut kept) = (d.clone(), self.kept.lock().unwrap());
        for (k, have) in SECRETS.iter().zip(kept.iter_mut()) {
            let (v, name) = (at(&mut d, k).unwrap(), safe::name(k, &self.path));
            let new = v.as_str().unwrap_or("").to_string();
            if new != *have {
                if new.is_empty() { safe::forget(&name) } else { safe::put(&name, &new); }
                if safe::get(&name).unwrap_or_default() != new {
                    log("app", "Windows hat einen Zugang nicht gespeichert, er bleibt in den Einstellungen");
                    continue;
                }
                *have = new;
            }
            *v = json!("");
        }
        lean(&mut d);
        let ok = write(&self.path, serde_json::to_string_pretty(&d).unwrap_or_default().as_bytes()).inspect_err(|e| {
            if !self.unsaved.load(SeqCst) { log("app", &format!("Einstellungen nicht gespeichert: {:?}", e.kind())); }
        });
        self.unsaved.store(ok.is_err(), SeqCst);
    }
    /// Tries again what could not be saved; says whether all of it is on the disk now.
    pub fn saved(&self) -> bool {
        if self.unsaved.load(SeqCst) {
            self.save(&self.data.lock().unwrap());
        }
        !self.unsaved.load(SeqCst)
    }

    /// A change that comes from the page.
    pub fn update_public(&self, patch: Value) {
        let open = |k: &str| PUBLIC.contains(&k);
        let some = |(k, v): (&String, &Value)| {
            let part = || v.as_object().map(|o| Value::Object(o.iter().filter(|x| open(&format!("{k}.{}", x.0))).map(|x| (x.0.clone(), x.1.clone())).collect()));
            Some((k.clone(), if open(k) { v.clone() } else { part()? }))
        };
        let mut patch = Value::Object(patch.as_object().into_iter().flatten().filter_map(some).collect());
        bound(&mut patch);
        self.update(patch);
    }

    /// For the window: secrets are masked, it only learns whether one is stored.
    pub fn public(&self) -> Value {
        let mut d = self.data.lock().unwrap().clone();
        for k in INTERNAL {
            d.as_object_mut().map(|o| o.shift_remove(k));
        }
        d["recovery"] = json!({"enabled": d["recovery"]["enabled"]});
        for (group, key) in [("telegram", "token"), ("discord", "token"), ("trophies", "api_key")] {
            if let Some(o) = d[group].as_object_mut() {
                let secret = o.remove(key).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
                o.insert(format!("{key}_set"), json!(!secret.is_empty()));
            }
        }
        d
    }

    pub fn accounts(&self) -> Vec<Value> {
        self.get("instances").as_array().cloned().unwrap_or_default()
    }
    pub fn account(&self, id: &str) -> Value {
        self.accounts().into_iter().find(|a| a["id"] == id).unwrap_or(Value::Null)
    }
    pub fn patch_account(&self, id: &str, patch: &Value) {
        let mut all = self.accounts();
        if let (Some(a), Some(p)) = (all.iter_mut().find(|a| a["id"] == id).and_then(Value::as_object_mut), patch.as_object()) {
            for (k, v) in p {
                if ["name", "vm_index", "adb_serial", "tag"].contains(&k.as_str()) {
                    a.insert(k.clone(), v.clone());
                }
            }
        }
        self.update(json!({ "instances": all }));
    }
}

// ---------------------------------------------------------------- log file (2 MB, one older copy)
pub fn log(source: &str, text: &str) {
    log_to("orange", source, text);
}
pub fn log_to(file: &str, source: &str, text: &str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock();
    let dir = data_dir().join("logs");
    let _ = fs::create_dir_all(&dir);
    let p = dir.join(format!("{file}.log"));
    if fs::metadata(&p).map(|m| m.len() > 2_000_000).unwrap_or(false) {
        let _ = fs::rename(&p, dir.join(format!("{file}.1.log")));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&p) {
        let t = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        for line in text.lines() {
            let _ = writeln!(f, "{t} {source:<8} {line}");
        }
    }
}

// ---------------------------------------------------------------- texts: one table for window, tray and Telegram
pub const LANGS: [&str; 8] = ["de", "en", "fr", "es", "it", "pt", "ru", "zh"];

fn table() -> &'static HashMap<String, Vec<String>> {
    static T: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../../src/strings.json")).expect("strings.json"))
}

/// Every text in German, the language of the log, with its key.
pub fn sentences() -> impl Iterator<Item = (&'static str, &'static str)> {
    table().iter().map(|(k, t)| (k.as_str(), t[0].as_str()))
}

/// A text by key with its values; translated only where it is shown.
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct Msg {
    pub k: String,
    pub a: Map<String, Value>,
}

impl Msg {
    pub fn tr(&self, lang: &str) -> String {
        let i = LANGS.iter().position(|l| *l == lang).unwrap_or(1);
        let Some(row) = table().get(&self.k) else { return self.k.clone() };
        let s = row.get(i).or_else(|| row.get(1)).cloned().unwrap_or_default();
        // {n} is a value, {n:win|wins} the word that fits it
        static RE: OnceLock<regex::Regex> = OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(r"\{(\w+)(?::([^|}]*)\|([^}]*))?\}").unwrap()).replace_all(&s, |c: &regex::Captures| {
            let v = self.a.get(&c[1]).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
            let one = v == "1" || (v == "0" && ["fr", "pt"].contains(&lang));
            match (c.get(2), c.get(3)) {
                (Some(a), Some(b)) => (if one { a } else { b }).as_str().to_string(),
                _ => v,
            }
        }).into_owned()
    }
}

/// msg!("key") or msg!("key", n = 3, name = x)
#[macro_export]
macro_rules! msg {
    ($k:expr $(, $n:ident = $v:expr)*) => {{
        #[allow(unused_mut)]
        let mut a = serde_json::Map::new();
        $( a.insert(stringify!($n).to_string(), serde_json::json!($v)); )*
        $crate::store::Msg { k: $k.to_string(), a }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_disk_did_not_take_is_kept_and_saved_later() {
        let dir = std::env::temp_dir().join(format!("orange-voll-{}", std::process::id()));
        fs::create_dir_all(dir.join("settings.tmp")).unwrap(); // stands where the new file is written first
        let p = dir.join("settings.json");
        let s = Settings::load(p.clone());
        s.update(json!({"lang": "fr"}));
        assert!(!s.saved() && s.s("lang") == "fr");
        fs::remove_dir(dir.join("settings.tmp")).unwrap();
        assert!(s.saved() && Settings::load(p).s("lang") == "fr");
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn every_text_has_all_languages_and_the_same_values() {
        let re = regex::Regex::new(r"\{(\w+)\}").unwrap();
        for (k, row) in table() {
            assert_eq!(row.len(), LANGS.len(), "{k}");
            let vars = |s: &str| { let mut v: Vec<_> = re.captures_iter(s).map(|c| c[1].to_string()).collect(); v.sort(); v };
            for (i, s) in row.iter().enumerate() {
                assert!(!s.is_empty(), "{k} {}", LANGS[i]);
                assert_eq!(vars(s), vars(&row[0]), "{k} {}", LANGS[i]);
            }
        }
    }

    /// The table is shared with the page: a text only Rust uses must not get lost there.
    #[test]
    fn every_text_used_here_is_there() {
        let re = regex::Regex::new(r#"msg!\(\s*"([a-z0-9_]+)"((?:, \w+ = )?)"#).unwrap();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing: Vec<String> = vec![];
        for f in fs::read_dir(&src).unwrap().chain(fs::read_dir(src.join("setup")).unwrap()).flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs")) {
            let code = fs::read_to_string(f).unwrap();
            for c in re.captures_iter(&code).filter(|c| &c[1] != "key") {
                // and one with a gap is only used with something to put there
                if table().get(&c[1]).is_none_or(|t| t[0].contains('{') && c[2].is_empty()) {
                    missing.push(c[1].to_string());
                }
            }
        }
        missing.extend(crate::remote::COMMANDS.iter().map(|c| format!("tg_{c}")));
        missing.extend(["stopped", "starting", "lobby", "searching", "match", "stopping", "paused", "recovering"].map(|p| format!("ph_{p}")));
        missing.extend(["res_win", "res_loss", "res_draw", "fin_time", "fin_limit", "csv_head"].map(String::from));
        missing.extend(crate::backup::NAMES.iter().map(|n| n.1.to_string()));
        missing.retain(|k| !table().contains_key(k));
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// The tests run beside each other because each has its own folder; that the finished program does not listen is watched in guard.rs.
    #[test]
    fn a_debug_version_takes_the_folder_of_the_test() {
        if let Some(d) = env::var_os("ORANGE_DATA_DIR") {
            assert_eq!(data_dir(), PathBuf::from(d));
        }
    }

    #[test]
    fn one_win_two_losses() {
        let m = msg!("score_line", w = 1, l = 2);
        assert_eq!(m.tr("de"), "1 Sieg, 2 Niederlagen");
        assert_eq!(m.tr("en"), "1 win, 2 losses");
        assert_eq!(m.tr("ru"), "Побед: 1, поражений: 2");
    }

    #[test]
    fn what_the_page_sends_is_kept() {
        let p = env::temp_dir().join(format!("orange-page-{}.json", std::process::id()));
        let s = Settings::load(p.clone());
        s.update(json!({"presets": [{"id": "a", "name": "Nacht", "set": {"rules": {"win_goal": 3}}}, {"id": "b", "name": "Tag", "set": {}}]}));
        let two = json!([{"id": "b", "name": "Tag", "set": {"home_chart": "ring"}}]);
        s.update(json!({"home_view": "trophies", "home_chart": "beads", "presets": two, "hotkeys": {"enabled": true, "stop": "Ctrl+Shift+S"}, "quiet": {"enabled": true}, "intro": false, "remote_exciting": true, "record": {"keep_wins": false}}));
        let again = Settings::load(p.clone());
        assert_eq!((again.s("home_view"), again.s("home_chart"), again.get("presets")), ("trophies".into(), "beads".into(), two)); // the list as a whole
        assert_eq!(again.get("hotkeys"), json!({"enabled": true, "pause": "Ctrl+Shift+F9", "stop": "Ctrl+Shift+S", "mini": "Ctrl+Shift+F11"}));
        assert_eq!((again.b("quiet.enabled"), again.s("quiet.from"), again.b("intro"), again.b("remote_exciting"), again.b("record.keep_wins")), (true, "22:00".into(), false, true, false));
        again.update(json!({"presets": []}));
        assert_eq!(Settings::load(p.clone()).get("presets"), json!([]));
        let _ = fs::remove_file(p);
    }

    #[test]
    fn secrets_move_out_of_the_files() {
        let secret = json!({"telegram": {"enabled": true, "token": "GEHEIM1"}, "discord": {"token": "GEHEIM2", "user_id": "7"}, "trophies": {"api_key": "GEHEIM3"}, "schema": 1}).to_string();
        for (n, works) in [("umzug", true), ("voll", false)] {
            let d = env::temp_dir().join(format!("orange-{n}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(d.join("sicherung")).unwrap();
            let (p, old, broken) = (d.join("settings.json"), d.join("sicherung/settings-2026-12-24.json"), d.join("settings.defekt.json"));
            fs::write(&p, &secret).unwrap();
            fs::write(&old, &secret).unwrap();
            fs::write(&broken, &secret[..secret.len() - 20]).unwrap();
            let text = || [&p, &old, &broken].map(|f| fs::read_to_string(f).unwrap()).concat();
            for _ in 0..2 {
                let s = Settings::load(p.clone());
                assert_eq!((s.s("telegram.token"), s.s("discord.token"), s.s("trophies.api_key")), ("GEHEIM1".into(), "GEHEIM2".into(), "GEHEIM3".into()), "{n}");
                assert_eq!((text().contains("GEHEIM"), s.public()["telegram"]["token_set"].as_bool(), s.s("discord.user_id")), (!works, Some(true), "7".into()), "{n}");
            }
            let s = Settings::load(p.clone());
            s.update(json!({"trophies": {"api_key": ""}, "telegram": {"token": "GEHEIM4"}}));
            assert_eq!(fs::read_to_string(&p).unwrap().contains("GEHEIM4"), !works);
            let s = Settings::load(p.clone());
            assert_eq!((s.s("telegram.token"), s.s("trophies.api_key"), s.public()["trophies"]["api_key_set"].as_bool()), ("GEHEIM4".into(), String::new(), Some(false)));
            let _ = fs::remove_dir_all(d);
        }
    }

    #[test]
    fn accounts_that_make_no_sense_do_not_stop_the_start() {
        for bad in [r#"[{}]"#, r#"[{"id": ""}]"#, r#"[{"id": "../x"}]"#, r#"[1]"#, r#"{"id": "1"}"#, r#"[{"id": 1}]"#] {
            let p = env::temp_dir().join(format!("orange-konto-{}.json", std::process::id()));
            fs::write(&p, format!(r#"{{"instances": {bad}}}"#)).unwrap();
            let s = Settings::load(p.clone());
            assert_eq!((s.accounts().len(), s.accounts()[0]["id"].as_str(), s.repaired.as_deref()), (1, Some("1"), Some("")), "{bad}");
            let _ = (fs::remove_file(p.with_extension("defekt.json")), fs::remove_file(p));
        }
    }

    #[test]
    fn settings_keep_types_hide_secrets_and_survive_a_restart() {
        let p = env::temp_dir().join(format!("orange-set-{}.json", std::process::id()));
        fs::write(&p, r##"{"accent":"#c8f135","rules":{"win_goal":5},"record":{"enabled":true},"stream":"yes","instances":[]}"##).unwrap();
        let s = Settings::load(p.clone());
        assert_eq!(s.i("rules.win_goal"), 5);
        assert!(s.b("stream"));                                  // wrong type in the file is ignored
        assert!(s.get("accent").is_null());                      // unknown key too
        assert!(!s.b("record.enabled"));                         // switched off once, see SCHEMA
        assert_eq!(s.accounts().len(), 1);
        s.update(json!({"telegram": {"token": "123:abc"}, "rules": {"loss_streak": 3}, "record": {"enabled": true}}));
        let pubd = s.public();
        assert_eq!(pubd["telegram"]["token_set"], true);
        assert!(!pubd.to_string().contains("123:abc"));
        s.update_public(json!({"model": "x.pt", "python": "C:/x.exe", "adb": "C:/x.exe", "bot_dir": "C:/x", "instances": [], "device": "cpu", "lookahead": true, "volume": 1, "intro": false}));
        assert_eq!((s.s("python"), s.s("adb"), s.s("device"), s.accounts().len(), s.b("lookahead"), s.b("intro")), (String::new(), String::new(), String::new(), 1, false, false));
        s.update_public(json!({"telegram": {"chat_id": "7", "token": "9:z"}, "discord": {"user_id": "7", "channel_id": "7", "enabled": true}, "trophies": {"email": "x", "mailed": true, "min": -4}, "report": {"last": "x"}, "setup_done": true, "recovery": {"max_per_hour": 99}, "rules": {"win_goal": 1e300}, "schedule": "x"}));
        assert_eq!((s.s("telegram.chat_id"), s.s("discord.user_id"), s.s("discord.channel_id"), s.s("trophies.email"), s.s("report.last")), Default::default());
        assert_eq!((s.b("setup_done"), s.b("trophies.mailed"), s.i("recovery.max_per_hour"), s.i("trophies.min"), s.i("rules.win_goal")), (false, false, 6, 0, 1_000_000));
        assert_eq!((s.s("telegram.token"), s.b("discord.enabled")), ("9:z".into(), true));
        s.update(json!({"rules": {"win_goal": 5}}));
        s.update_public(json!([1]));
        assert!(INTERNAL.iter().all(|k| pubd.get(k).is_none()) && s.s("model").ends_with(".pt"));
        let again = Settings::load(p.clone());
        assert_eq!((again.i("rules.win_goal"), again.i("rules.loss_streak"), again.b("record.enabled")), (5, 3, true)); // and not a second time
        let _ = fs::remove_file(p);
    }

    #[test]
    fn how_the_bot_works_is_not_written_down() {
        let d = std::env::temp_dir().join(format!("orange-leise-{}", std::process::id()));
        fs::create_dir_all(d.join("sicherung")).unwrap();
        let (p, copy) = (d.join("settings.json"), d.join("sicherung/settings-2026-12-20.json"));
        let mut old = defaults();
        old["recovery"]["hang_s"] = json!(240);
        for f in [&p, &copy] { fs::write(f, old.to_string()).unwrap(); }
        let s = Settings::load(p.clone());
        for f in [&p, &copy] {
            let t = fs::read_to_string(f).unwrap();
            assert!(["hog26", "lookahead", "stream", "device", "unknown_limit", "max_per_hour"].iter().all(|w| !t.contains(w)), "{t}");
            assert!(t.contains("240"), "what somebody has changed stays");
        }
        assert_eq!((s.i("recovery.hang_s"), s.i("recovery.max_per_hour"), s.b("stream")), (240, 6, true));
        assert_eq!(s.public()["recovery"], json!({"enabled": true}));
        assert_eq!(crate::backup::export(&s)["settings"]["recovery"], json!({"enabled": true}));
        s.update(json!({"model": "x.pt"}));
        assert!(fs::read_to_string(&p).unwrap().contains("x.pt"));
        let _ = fs::remove_dir_all(d);
    }
}
