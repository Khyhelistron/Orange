//! Settings that can be brought back: a copy every day, a file to take along, and undo.
use crate::{
    msg,
    store::{data_dir, lean, write, Msg, Settings},
};
use serde_json::{json, Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

// ---------------------------------------------------------------- a copy every day
fn copies(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.len() == 24 && n.starts_with("settings-") && n.ends_with(".json"))).collect();
    v.sort();
    v
}
/// The settings in a file. Without accounts Orange could not begin, so a list of them has to make sense too.
fn valid(p: &Path) -> Option<Map<String, Value>> {
    let t = fs::read_to_string(p).ok()?;
    let v = serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()?.as_object().cloned()?;
    let good = |l: &Vec<Value>| l.iter().all(|a| a["id"].as_str().is_some_and(crate::store::valid_account));
    v.get("instances").is_none_or(|i| i.as_array().is_some_and(good)).then_some(v)
}
/// Older copies still hold what now lies in the safe of Windows, and how the bot works.
pub fn scrub(settings: &Path) {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#""(token|api_key)"(\s*:\s*)"[^"]+("|$)"#).unwrap());
    let dir = settings.parent().map(|d| d.join("sicherung")).unwrap_or_default();
    for p in copies(&dir).into_iter().chain([settings.with_extension("defekt.json")]) {
        let Ok(b) = fs::read(&p) else { continue };
        let t = String::from_utf8_lossy(&b);
        let mut new = re.replace_all(&t, "\"$1\"$2\"\"").into_owned();
        if let Some(mut v) = serde_json::from_str::<Value>(new.trim_start_matches('\u{feff}')).ok().filter(Value::is_object) {
            if lean(&mut v) { new = serde_json::to_string_pretty(&v).unwrap_or(new); }
        }
        if new != t {
            let _ = write(&p, new.as_bytes());
        }
    }
}
/// The seven last days are kept.
pub fn daily(settings: &Path, day: &str) {
    let Some(dir) = settings.parent().map(|d| d.join("sicherung")) else { return };
    let to = dir.join(format!("settings-{day}.json"));
    if to.exists() || valid(settings).is_none() {
        return;
    }
    let _ = fs::create_dir_all(&dir);
    // in one go: half a copy on a full disk must not push out a good one
    if !fs::read(settings).and_then(|b| write(&to, &b)).is_ok() {
        return;
    }
    let all = copies(&dir);
    for old in &all[..all.len().saturating_sub(7)] {
        let _ = fs::remove_file(old);
    }
}
/// The settings file, or when it cannot be read the newest copy that can, with its day.
pub fn load(settings: &Path) -> (Option<Map<String, Value>>, Option<String>) {
    if let Some(v) = valid(settings) {
        return (Some(v), None);
    }
    if !settings.exists() {
        return (None, None);
    }
    let _ = fs::copy(settings, settings.with_extension("defekt.json"));
    let dir = settings.parent().map(|d| d.join("sicherung")).unwrap_or_default();
    match copies(&dir).iter().rev().find_map(|p| Some((valid(p)?, p.file_stem()?.to_str()?.trim_start_matches("settings-").to_string()))) {
        Some((v, day)) => (Some(v), Some(day)),
        None => (None, Some(String::new())),
    }
}

// ---------------------------------------------------------------- a file to take along
/// What goes into the file, and all that is ever taken out of one: nothing secret, no path, nobody's address, nothing about the bot.
const SHARED: [&str; 26] = [
    "lang", "theme", "skin", "skin_turn", "home_view", "home_chart", "intro", "season", "presets", "stop_at", "run_limit", "schedule", "breaks", "rules", "record", "power", "sound", "keep_awake",
    "desktop_notify", "close_to_tray", "remote_matches", "remote_incidents", "remote_exciting", "shots_min", "quiet", "hotkeys",
];
pub fn export(s: &Settings) -> Value {
    let all = s.all();
    let mut out: Map<String, Value> = SHARED.iter().filter_map(|k| Some((k.to_string(), all.get(k)?.clone()))).collect();
    out.insert("trophies".into(), json!({"min": all["trophies"]["min"]}));
    out.insert("recovery".into(), json!({"enabled": all["recovery"]["enabled"]}));
    let accounts: Vec<Value> = s.accounts().iter().map(|a| json!({"id": a["id"], "name": a["name"], "vm_index": a["vm_index"], "tag": a["tag"]})).collect();
    out.insert("instances".into(), json!(accounts));
    json!({"orange_settings": 1, "settings": out})
}
/// The settings of such a file, cut down to what may be in it.
pub fn import(p: &Path, s: &Settings) -> Result<Value, Msg> {
    let bad = || msg!("bk_bad");
    if fs::metadata(p).map_err(|_| bad())?.len() > 1_000_000 {
        return Err(bad());
    }
    let file = valid(p).filter(|f| f.get("orange_settings").is_some()).ok_or_else(bad)?;
    let from = file.get("settings").and_then(Value::as_object).ok_or_else(bad)?;
    let mut out: Map<String, Value> = SHARED.iter().filter_map(|k| Some((k.to_string(), from.get(*k)?.clone()))).collect();
    if from.get("trophies").is_some_and(|t| t["min"].is_i64()) {
        out.insert("trophies".into(), json!({"min": from["trophies"]["min"]}));
    }
    if from.get("recovery").is_some_and(|r| r["enabled"].is_boolean()) {
        out.insert("recovery".into(), json!({"enabled": from["recovery"]["enabled"]}));
    }
    sane(&mut out);
    // an account keeps the device it has here
    let mut seen = std::collections::HashSet::new();
    let accounts: Vec<Value> = from.get("instances").and_then(Value::as_array).into_iter().flatten().filter_map(|a| {
        let id = a["id"].as_str().filter(|i| crate::store::valid_account(i) && seen.insert(i.to_string()))?;
        let have = s.account(id);
        let tag = a["tag"].as_str().and_then(crate::trophies::norm_tag).unwrap_or_default();
        Some(json!({"id": id, "name": a["name"].as_str().unwrap_or("").chars().take(40).collect::<String>(), "vm_index": a["vm_index"].as_i64().unwrap_or(0).clamp(0, 31), "adb_serial": have["adb_serial"].as_str().unwrap_or(""), "tag": tag}))
    }).take(32).collect();
    if !accounts.is_empty() {
        out.insert("instances".into(), json!(accounts));
    }
    Ok(Value::Object(out))
}
/// A damaged file, or one that somebody has written: what the page could not have set stays out, else it could not even be drawn any more.
fn sane(o: &mut Map<String, Value>) {
    fn numbers(v: &mut Value) {
        match v {
            Value::Object(o) => o.values_mut().for_each(numbers),
            Value::Number(n) => {
                let x = n.as_f64().unwrap_or(0.0);
                if !(0.0..=1e6).contains(&x) { *v = json!(if x > 0.0 { 1_000_000 } else { 0 }) }
            }
            _ => {}
        }
    }
    let clock = |v: &Value| v.as_str().is_some_and(|t| t.len() == 5 && chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok());
    let one_of = |v: &Value, all: &[&str]| v.as_str().is_some_and(|v| all.contains(&v));
    o.retain(|k, v| match k.as_str() {
        "lang" => one_of(v, &crate::store::LANGS),
        "theme" => one_of(v, &["light", "dark", "system"]),
        "skin_turn" => one_of(v, &["off", "day", "start"]),
        "home_view" => one_of(v, &["", "wins", "trophies"]),
        "home_chart" => one_of(v, &["", "line", "soft", "steps", "bars", "beads", "hours", "clock", "ring", "none"]),
        "stop_at" => clock(v),
        _ => true,
    });
    o.values_mut().filter(|v| !v.is_array()).for_each(numbers);
    if let Some(l) = o.get_mut("presets").and_then(Value::as_array_mut) {
        l.retain(|p| p["id"].is_string() && p["name"].is_string() && p["set"].is_object());
        l.truncate(50);
    }
    if let Some(q) = o.get_mut("quiet").and_then(Value::as_object_mut) {
        q.retain(|k, v| k == "enabled" || clock(v));
    }
    if let Some(s) = o.get_mut("schedule").and_then(Value::as_object_mut) {
        if let Some(l) = s.get_mut("windows").and_then(Value::as_array_mut) {
            l.retain(|w| w.as_array().is_some_and(|w| w.len() == 2 && w[0] != w[1] && w.iter().all(clock)));
            l.truncate(6);
        }
        if s.get("windows").and_then(Value::as_array).is_none_or(Vec::is_empty) {
            s.remove("windows"); // the ones that are here stay
        }
    }
    if let Some(v) = o.get_mut("sound").and_then(|s| s.get_mut("volume")) {
        *v = json!(v.as_f64().unwrap_or(0.6).min(1.0));
    }
}
/// Where the file goes to or comes from; None when the user changed their mind. Tests name the file themselves.
pub fn ask(h: &tauri::AppHandle, save: bool) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    if let Some(p) = std::env::var_os("ORANGE_BACKUP_FILE").filter(|_| cfg!(debug_assertions)) {
        return Some(p.into());
    }
    let d = h.dialog().file().add_filter("Orange", &["json"]);
    if save { d.set_file_name(format!("Orange {}.json", crate::matches::today())).blocking_save_file() } else { d.blocking_pick_file() }?.into_path().ok()
}

// ---------------------------------------------------------------- undo
struct Step {
    old: Vec<(String, Value)>, // what was there, by dotted path
    new: Vec<(String, Value)>,
    at: f64,
}
static STEPS: Mutex<Vec<Step>> = Mutex::new(vec![]);

/// Every value that differs, by its dotted path. Lists count as one value.
fn differ(path: &str, a: &Value, b: &Value, out: &mut Vec<(String, Value, Value)>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in y {
                differ(&if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, x.get(k).unwrap_or(&Value::Null), v, out);
            }
        }
        _ if a != b => out.push((path.into(), a.clone(), b.clone())),
        _ => {}
    }
}
/// Runs `f`, which changes the settings for the user, and remembers how they were.
/// Several clicks on the same number within a moment are one step.
pub fn remember(s: &Settings, f: impl FnOnce()) {
    let before = s.all();
    f();
    let mut d = vec![];
    differ("", &before, &s.all(), &mut d);
    d.retain(|x| x.0 != "lang" || x.1 != ""); // the language Orange has found itself at the first start
    if d.is_empty() {
        return;
    }
    let (mut all, at) = (STEPS.lock().unwrap(), crate::store::now());
    let same = |l: &Step| at - l.at < 1.5 && d.iter().all(|x| x.2.is_number()) && l.new.len() == d.len() && l.new.iter().zip(&d).all(|(a, b)| a.0 == b.0);
    if let Some(l) = all.last_mut().filter(|l| same(l)) {
        (l.new, l.at) = (d.into_iter().map(|x| (x.0, x.2)).collect(), at);
        return;
    }
    all.push(Step { old: d.iter().map(|x| (x.0.clone(), x.1.clone())).collect(), new: d.into_iter().map(|x| (x.0, x.2)).collect(), at });
    let n = all.len();
    all.drain(..n.saturating_sub(20));
}
/// Takes back the last step and says what is there again.
pub fn undo(s: &Settings, tr: &dyn Fn(&Msg) -> String) -> Option<Msg> {
    let mut l = STEPS.lock().unwrap().pop()?;
    let text = describe(&l, tr);
    // an account the step did not touch may have got its tag since
    if let (Some(old), Some(new)) = (l.old.iter_mut().find(|x| x.0 == "instances"), l.new.iter().find(|x| x.0 == "instances")) {
        for a in old.1.as_array_mut().into_iter().flatten().filter(|a| new.1.as_array().is_some_and(|n| n.contains(a))) {
            let now = s.account(a["id"].as_str().unwrap_or(""));
            if !now.is_null() {
                *a = now;
            }
        }
    }
    s.put_back(&l.old);
    Some(text)
}
pub fn next(tr: &dyn Fn(&Msg) -> String) -> Option<Msg> {
    STEPS.lock().unwrap().last().map(|l| describe(l, tr))
}

/// The names the settings have on the page.
pub const NAMES: [(&str, &str); 45] = [
    ("lang", "language"), ("theme", "theme"), ("skin", "nav_skins"), ("skin_turn", "sk_turn"), ("home_view", "sk_p_home"), ("home_chart", "sk_chart"), ("intro", "intro"), ("season", "season"), ("presets", "bk_presets"),
    ("stop_at", "stop_at"), ("run_limit", "how_many"), ("schedule.enabled", "schedule"), ("schedule.windows", "g_times"), ("schedule.daily_limit", "bk_daily"),
    ("breaks.after_match_s", "break_after"), ("breaks.long_every", "long_every"), ("breaks.long_min", "long_min"),
    ("rules.loss_streak", "lim_streak"), ("rules.balance", "lim_balance"), ("rules.win_goal", "bk_wins"), ("rules.trophy_goal", "lim_trophies"), ("trophies.min", "lim_low"),
    ("record.enabled", "record"), ("record.keep", "keep"), ("record.keep_gb", "keep_gb"), ("record.keep_wins", "keep_wins"), ("recovery.enabled", "recovery"),
    ("power.enabled", "power"), ("power.min_battery", "battery"), ("power.max_temp", "heat"), ("sound.enabled", "sounds"), ("sound.volume", "volume"),
    ("keep_awake", "awake"), ("desktop_notify", "notify"), ("close_to_tray", "to_tray"), ("remote_matches", "tg_matches"), ("remote_incidents", "tg_trouble"), ("remote_exciting", "remote_exciting"),
    ("shots_min", "shots"), ("report.enabled", "report"), ("report.at", "report_at"), ("quiet", "quiet"), ("hotkeys", "hotkeys"), ("instances", "set_accounts"), ("trophies.email", "ac_mail"),
];
fn name(path: &str) -> Option<&'static str> {
    NAMES.iter().find(|n| path == n.0 || path.starts_with(&format!("{}.", n.0))).map(|n| n.1)
}
/// A value as one would say it; None for what does not fit into a sentence.
fn said(v: &Value, tr: &dyn Fn(&Msg) -> String) -> Option<String> {
    match v {
        Value::Bool(b) => Some(tr(&if *b { msg!("bk_on") } else { msg!("off") })),
        Value::Number(n) if n.as_i64() == Some(0) => Some(tr(&msg!("off"))),
        Value::Number(n) => n.as_i64().map(|n| n.to_string()),
        Value::String(t) if t.len() == 5 && t.as_bytes()[2] == b':' => Some(t.clone()),
        _ => None,
    }
}
fn describe(l: &Step, tr: &dyn Fn(&Msg) -> String) -> Msg {
    let had = |p: &str| l.old.iter().any(|(k, v)| k == p && v.as_str().is_some_and(|t| !t.is_empty())) && l.new.iter().any(|(k, v)| k == p && v == "");
    if had("trophies.api_key") {
        return msg!("undo_key");
    }
    for (p, n) in [("telegram", "Telegram"), ("discord", "Discord")] {
        if ["chat_id", "user_id", "token"].iter().any(|k| had(&format!("{p}.{k}"))) {
            return msg!("undo_link", n = n);
        }
    }
    if let ([(p, old)], [(_, new)]) = (&l.old[..], &l.new[..]) {
        if let (true, Some(a), Some(b)) = (p == "instances", old.as_array(), new.as_array()) {
            if let Some((i, gone)) = a.iter().enumerate().find(|(_, x)| !b.iter().any(|y| y["id"] == x["id"])) {
                return msg!("undo_account", n = gone["name"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| tr(&msg!("account_n", n = i + 1))));
            }
        }
        if let Some(n) = name(p) {
            let n = tr(&Msg { k: n.into(), a: Map::new() });
            return match said(old, tr) { Some(v) => msg!("undo_value", n = n, v = v), None => msg!("undo_one", n = n) };
        }
    }
    msg!("undo_many")
}
/// What a file would change here, one line each.
pub fn changes(s: &Settings, new: &Value, tr: &dyn Fn(&Msg) -> String) -> Vec<Msg> {
    let mut d = vec![];
    // values this file has and Orange does not know are skipped, as they are when it is used
    differ("", &s.all(), &s.merged(new), &mut d);
    let mut out: Vec<Msg> = vec![];
    for (p, a, b) in d {
        let Some(n) = name(&p).map(|k| tr(&Msg { k: k.into(), a: Map::new() })) else { continue };
        let m = match (said(&a, tr), said(&b, tr)) { (Some(a), Some(b)) => msg!("bk_value", n = n, a = a, b = b), _ => msg!("bk_one", n = n) };
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

pub fn file() -> PathBuf {
    data_dir().join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn de(m: &Msg) -> String {
        m.tr("de")
    }
    fn place(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orange-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_broken_file_is_replaced_by_the_newest_copy() {
        let d = place("kopie");
        let p = d.join("settings.json");
        let s = Settings::load(p.clone());
        for day in 10..20 {
            s.update(json!({"rules": {"win_goal": day}}));
            daily(&p, &format!("2026-12-{day}"));
        }
        assert_eq!(copies(&d.join("sicherung")).len(), 7);
        fs::write(d.join("sicherung/settings-2026-12-19.json"), "{\"rules\":").unwrap();
        fs::write(&p, "\0\0\0\0").unwrap();
        daily(&p, "2026-12-20"); // a broken file is never copied
        let s = Settings::load(p.clone());
        assert_eq!((s.i("rules.win_goal"), s.repaired.as_deref()), (18, Some("2026-12-18")));
        assert_eq!(Settings::load(p.clone()).repaired, None); // written anew at once
        assert_eq!(Settings::load(d.join("neu.json")).repaired, None); // no file is no broken file
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_file_to_take_along_holds_nothing_private_and_brings_nothing_dangerous() {
        let d = place("mit");
        let s = Settings::load(d.join("settings.json"));
        s.update(json!({"telegram": {"token": "GEHEIM1", "chat_id": "GEHEIM2"}, "discord": {"token": "GEHEIM3", "user_id": "GEHEIM4"}, "trophies": {"api_key": "GEHEIM5", "email": "GEHEIM6", "min": 4000}, "bot_dir": "C:/GEHEIM7", "python": "C:/GEHEIM8", "adb": "C:/GEHEIM9", "rules": {"win_goal": 7}}));
        s.patch_account("1", &json!({"adb_serial": "GEHEIM0", "name": "Haupt", "tag": "2PY0"}));
        let out = export(&s);
        assert!(!out.to_string().contains("GEHEIM") && !out.to_string().contains(".pt"), "{out}");
        let f = d.join("export.json");
        write(&f, out.to_string().as_bytes()).unwrap();
        let other = Settings::load(d.join("anderer.json"));
        let lines: Vec<String> = changes(&other, &import(&f, &other).unwrap(), &de).iter().map(de).collect();
        println!("{lines:?}");
        assert_eq!(lines.len(), 3);
        // somebody else's file
        write(&f, json!({"orange_settings": 1, "settings": {"python": "C:/boese.exe", "adb": "C:/boese.exe", "bot_dir": "x", "model": "x", "telegram": {"token": "x"}, "rules": {"win_goal": 9}, "instances": [{"id": "../../x"}, {"id": "2", "adb_serial": "boese:5555", "name": "B", "tag": "kaputt!"}]}}).to_string().as_bytes()).unwrap();
        let v = import(&f, &other).unwrap();
        other.update(v);
        assert_eq!((other.s("python"), other.s("adb"), other.s("telegram.token"), other.i("rules.win_goal")), (String::new(), String::new(), String::new(), 9));
        assert_eq!(other.accounts(), vec![json!({"id": "2", "name": "B", "vm_index": 0, "adb_serial": "", "tag": ""})]);
        // a damaged one: only what makes sense is taken, and an account is there once
        write(&f, json!({"orange_settings": 1, "settings": {"lang": "xx", "theme": "dark", "stop_at": "99:99", "run_limit": -3, "presets": [1, null, {"id": "a"}, {"id": "b", "name": "B", "set": {}}], "quiet": {"enabled": true, "from": "x"},
            "schedule": {"enabled": true, "windows": [["22:00"], 5, ["22:00", "02:00"]], "daily_limit": -5}, "sound": {"volume": 99}, "instances": [{"id": "1", "name": "A"}, {"id": "1", "name": "B"}]}}).to_string().as_bytes()).unwrap();
        let third = Settings::load(d.join("dritter.json"));
        third.update(import(&f, &third).unwrap());
        assert_eq!((third.s("lang"), third.s("theme"), third.s("stop_at"), third.i("run_limit"), third.i("schedule.daily_limit")), ("".into(), "dark".into(), "23:59".into(), 0, 0));
        assert_eq!((third.get("presets").as_array().unwrap().len(), third.get("schedule.windows"), third.s("quiet.from"), third.n("sound.volume"), third.accounts().len()), (1, json!([["22:00", "02:00"]]), "22:00".into(), 1.0, 1));
        fs::write(&f, "{}").unwrap();
        assert_eq!(import(&f, &other).unwrap_err().k, "bk_bad");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn everything_the_user_does_can_be_taken_back() {
        let d = place("zurueck");
        let s = Settings::load(d.join("settings.json"));
        s.update(json!({"schedule": {"daily_limit": 20}, "trophies": {"api_key": "K"}, "telegram": {"token": "T", "chat_id": "C"}}));
        let back = || undo(&s, &de).map(|m| m.tr("de"));
        STEPS.lock().unwrap().clear();
        for n in [25, 30, 35] {
            remember(&s, || s.update(json!({"schedule": {"daily_limit": n}})));
        }
        s.update(json!({"report": {"last": "2026-12-25"}})); // Orange's own notes stay
        assert_eq!(back().as_deref(), Some("Zurückgesetzt: Matches am Tag, 20"));
        assert_eq!((s.i("schedule.daily_limit"), s.s("report.last")), (20, "2026-12-25".into()));
        assert_eq!(back(), None);
        remember(&s, || s.update(json!({"trophies": {"api_key": ""}})));
        assert_eq!(STEPS.lock().unwrap().len(), 1);
        remember(&s, || s.update(json!({"telegram": {"chat_id": ""}})));
        assert_eq!(back().as_deref(), Some("Telegram ist wieder verbunden."));
        assert!(!format!("{:?}", next(&de)).contains("\"K\""));
        assert_eq!(back().as_deref(), Some("Der Zugang zu Supercell ist wieder da."));
        assert_eq!((s.s("trophies.api_key"), s.s("telegram.chat_id")), ("K".into(), "C".into()));
        let two = json!([{"id": "1", "name": ""}, {"id": "2", "name": ""}]);
        s.update(json!({ "instances": two }));
        remember(&s, || s.update(json!({"instances": [{"id": "1", "name": ""}]})));
        s.patch_account("1", &json!({"tag": "2PY0"})); // fetched in between
        assert_eq!(back().as_deref(), Some("Konto 2 ist wieder da."));
        assert_eq!((s.accounts().len(), s.account("1")["tag"].as_str()), (2, Some("2PY0")));
        remember(&s, || s.update(json!({"rules": {"win_goal": 3}, "theme": "dark"})));
        assert_eq!(back().as_deref(), Some("Die letzte Änderung ist zurückgenommen."));
        assert_eq!((s.i("rules.win_goal"), s.s("theme")), (0, "light".into()));
        for n in 0..30 {
            remember(&s, || s.update(json!({"theme": if n % 2 == 0 { "dark" } else { "light" }, "rules": {"win_goal": n + 1}})));
        }
        assert!(STEPS.lock().unwrap().len() <= 20);
        let _ = fs::remove_dir_all(d);
    }
}
