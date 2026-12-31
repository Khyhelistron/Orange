//! "Report a problem": only on a click, and only what stands here. The page can show the very text that is sent.
//! Nothing is taken out of the log. The other way round: a line only gets in when it is one of Orange's own sentences (LINES and
//! strings.json), and what stands in its gaps only when it is a number or a word from this file. The rest becomes "…".
use crate::{
    app::app,
    login::{self, Failure},
    matches::read_lines,
    msg,
    store::{data_dir, sentences, Msg},
};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    fs,
    sync::{Mutex, OnceLock},
};

const GAP: &str = "…";
const LAST: usize = 200;
const ERRORS: usize = 10;
const NOTE: usize = 1000;
/// The service takes 100 KB with everything around it.
const LOG_BYTES: usize = 60_000;

/// What Orange writes into its log beside the texts of strings.json. A test looks whether all of them are here.
const LINES: &[&str] = &[
    "Orange {v}", "MuMu wird geschlossen", "PC wird ausgeschaltet", "Bot startet nicht: {e}", "Bot gestartet", "Match beginnt", "Match zu Ende", "Bot beendet", "Bot beendet, {e}",
    "Bot nicht an die App gebunden", "gekoppelt", "Befehl {cmd}", "Android startet", "Dienst nicht erreichbar: {e}", "Dienst wieder erreichbar", "Windows hat die Anmeldung nicht gespeichert",
    "FEHLER: {x} ist unbrauchbar ({e}), niemand kann sich anmelden", "Anmeldung defekt", "angemeldet", "nicht angemeldet", "nicht mehr angemeldet", "abgelehnt: {e}", "fertig", "Supercell schickt die Mail",
    "Schlüssel für die Trophäen angelegt", "Windows hat einen Zugang nicht gespeichert, er bleibt in den Einstellungen", "Einstellungen nicht gespeichert: {e}", "Stand nicht gespeichert", "Skin {x} vom Dienst ist unbrauchbar und bleibt dort",
    "Skin {x} nicht angenommen: {e}", "{doc} ist zu groß", "{doc} nicht angenommen: {e}", "eingeschaltet", "ausgeschaltet", "wieder abgeglichen", "später noch einmal: {e}", "Spieler-Tag übernommen", "Nichts kopiert, zweimal gelesen",
    "{v} wird geladen", "{v} wird eingesetzt", "jetzt {v}", "zurueck zur bisherigen Fassung", "nicht gelungen: {wrong}", "Hauptschluessel fuer immer gesperrt", "Windows hat die Sperre nicht gespeichert",
    "beim Dienst gelöscht", "ausgeschaltet, wird beim Dienst gelöscht", "auf einem anderen PC gelöscht, hier ausgeschaltet",
    "Modell {name} nicht bekommen: {e}",
];
/// Who writes it; an account is called by its place in the list.
const SOURCES: &[&str] = &["app", "login", "sync", "telegram", "discord", "setup", "emulator", "update", "modell"];
/// What may stand in a gap that tells the reason.
const REASONS: &str = "Festplatte voll|Speicher voll|Teile fehlen|Zugriff verweigert|Verbindung zu Android weg|Programmfehler|Uhr des PCs geht falsch|keine Verbindung|Liste fehlt\
|kein JSON|kein UTF-8|nicht lesbar|(?:host|port|name|cert) (?:fehlt|ist [A-Za-z ]{5,30})|Antwort ohne (?:Sitzung|Inhalt|Fassung)|unklare Antwort|Antwort [1-5][0-9]{2}\
|os error [0-9]{1,5}|timeout|host not found|connection (?:refused|reset|closed)|invalid peer certificate|UnknownIssuer|Expired|NotValidYet|tls\
|NotFound|PermissionDenied|AlreadyExists|InvalidData|InvalidInput|TimedOut|StorageFull|OutOfMemory|FileTooLarge|ExecutableFileBusy\
|bad_request|bad_code|bad_session|expired|revoked|too_many_devices|daily_off|bad_login|use_account|need_password|not_found|conflict|too_large|quota|slow_down|server_error";

fn re(at: &'static OnceLock<Regex>, text: &str) -> &'static Regex {
    at.get_or_init(|| Regex::new(text).unwrap())
}
macro_rules! re {
    ($t:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        re(&R, $t)
    }};
}

// ---------------------------------------------------------------- the log: only sentences that are known
struct Sentence {
    known: &'static str, // its longest piece of text, a quick look before the slow one
    text: String,
    names: bool,
    form: OnceLock<Regex>,
}
fn gaps() -> &'static Regex {
    re!(r"\{(\w+)(?::([^|}]*)\|([^}]*))?\}")
}
fn known() -> &'static [Sentence] {
    static S: OnceLock<Vec<Sentence>> = OnceLock::new();
    S.get_or_init(|| {
        let own = LINES.iter().map(|l| ("", *l));
        let mut all: Vec<Sentence> = own.chain(sentences()).flat_map(|(k, t)| t.lines().map(move |l| (k, l))).filter_map(|(k, t)| {
            let known = gaps().split(t).max_by_key(|p| p.len())?;
            // "{a}: {b}" would fit anything, an empty line nothing
            (known.chars().filter(|c| c.is_alphabetic()).count() >= if t.contains('{') { 3 } else { 1 }).then(|| Sentence { known, text: t.into(), names: k == "same_phone", form: OnceLock::new() })
        }).collect();
        // the one that says the most comes first
        all.sort_by_cached_key(|s| (std::cmp::Reverse(gaps().replace_all(&s.text, "").len()), s.text.clone()));
        all
    })
}
impl Sentence {
    fn form(&self) -> &Regex {
        self.form.get_or_init(|| {
            let (mut out, mut at) = (String::from("^"), 0);
            for g in gaps().captures_iter(&self.text) {
                let all = g.get(0).unwrap();
                out += &regex::escape(&self.text[at..all.start()]);
                out += &match (g.get(2), g.get(3)) {
                    (Some(a), Some(b)) => format!("(?:{}|{})", regex::escape(a.as_str()), regex::escape(b.as_str())),
                    _ => "(.*?)".into(),
                };
                at = all.end();
            }
            Regex::new(&(out + &regex::escape(&self.text[at..]) + "$")).unwrap()
        })
    }
    fn read(&self, line: &str) -> Option<String> {
        if !line.contains(self.known) {
            return None;
        }
        let c = self.form().captures(line)?;
        let (mut out, mut at) = (String::new(), 0);
        for (g, name) in c.iter().skip(1).flatten().zip(gaps().captures_iter(&self.text).filter(|g| g.get(2).is_none())) {
            out += &line[at..g.start()];
            out += &self.gap(&name[1], g.as_str());
            at = g.end();
        }
        Some(out + &line[at..])
    }
    /// A number, a reason from above, one of our own words; nothing else.
    fn gap(&self, name: &str, v: &str) -> String {
        let v = v.trim_start_matches(", ").trim();
        let whole = |r: &Regex| r.find(v).is_some_and(|m| m.len() == v.len());
        if v.is_empty() {
            return String::new();
        }
        let ok = match name {
            _ if self.names => whole(re!("^Konto [0-9]{1,2}$")),
            "cmd" => crate::remote::COMMANDS.contains(&v),
            "x" => false,
            "doc" if v == "settings" || v == "plans" => true,
            "doc" => return ["skin", "matches"].into_iter().find(|p| v.strip_prefix(p).is_some_and(|r| r.starts_with(':'))).map_or(GAP.into(), |p| format!("{p}:{GAP}")),
            "e" => {
                let all: Vec<&str> = re!(&format!(r"(?-u:\b)(?:{REASONS})(?-u:\b)")).find_iter(v).map(|m| m.as_str()).collect();
                return if all.is_empty() { GAP.into() } else { all.join(", ") };
            }
            "wrong" => return ["Net", "Space", "Folder", "File", "Start", "Said"].into_iter().find(|w| v.strip_prefix(w).is_some_and(|r| r.is_empty() || r.starts_with('('))).map_or(GAP.into(), |w| match self.gap("e", v) { e if e == GAP => w.into(), e => format!("{w}, {e}") }),
            "why" => return sentence(v).unwrap_or_else(|| GAP.into()),
            // four of them would be an address in the net
            _ => whole(re!(r"^[+-]?[0-9]{1,6}(?:[.,:][0-9]{1,4}){0,2}$")),
        };
        if ok { v.into() } else { GAP.into() }
    }
}
/// One of our own sentences with nothing private in it; None when it is none of ours.
fn sentence(line: &str) -> Option<String> {
    let line = line.trim_end();
    known().iter().find_map(|s| s.read(line))
}

/// A line of the log, or None.
fn log_line(line: &str, ids: &[String]) -> Option<String> {
    let c = re!(r"^([0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}) (\S+) +(.*)$").captures(line)?;
    let who = match SOURCES.iter().find(|s| **s == &c[2]) {
        Some(s) => s.to_string(),
        None => account(ids, &c[2]),
    };
    Some(format!("{} {who}: {}", &c[1], sentence(&c[3])?))
}
fn account(ids: &[String], id: &str) -> String {
    ids.iter().position(|i| i == id).map_or("Konto".into(), |i| format!("Konto {}", i + 1))
}
/// The end of the log; what is not known is only counted.
fn log_lines(text: &str, ids: &[String]) -> Vec<String> {
    let (mut out, mut left, mut size): (Vec<String>, usize, usize) = (vec![], 0, 0);
    for l in text.lines().rev().filter(|l| !l.trim().is_empty()).take(5000) {
        match log_line(l, ids) {
            None => left += 1,
            Some(l) => {
                size += l.len() + 1;
                if out.len() >= LAST || size > LOG_BYTES {
                    break;
                }
                if left > 0 {
                    out.push(format!("({left} ausgelassen)"));
                }
                (left, out) = (0, { out.push(l); out });
            }
        }
    }
    out.truncate(LAST);
    out.reverse();
    out
}

// ---------------------------------------------------------------- what somebody writes: everything that looks private goes
/// Names that are known here: of the user, the PC, the accounts, the phones, and every secret.
fn private() -> Vec<String> {
    let mut all: Vec<String> = ["USERNAME", "COMPUTERNAME", "USERDOMAIN"].iter().filter_map(|k| std::env::var(k).ok()).collect();
    all.extend(std::env::var("USERPROFILE").ok().and_then(|p| Some(p.rsplit(['\\', '/']).next()?.to_string())));
    all.extend(all.clone().iter().flat_map(|n| n.split([' ', '.']).filter(|p| p.chars().count() >= 3)).map(String::from).collect::<Vec<_>>());
    all.extend(login::account_name());
    let set = app().set.all();
    for p in ["/telegram/token", "/telegram/chat_id", "/discord/token", "/discord/user_id", "/discord/channel_id", "/trophies/api_key", "/trophies/email"] {
        all.extend(set.pointer(p).and_then(Value::as_str).map(String::from));
    }
    for a in set["instances"].as_array().into_iter().flatten() {
        all.extend(["name", "tag", "adb_serial"].iter().filter_map(|k| a[*k].as_str().map(|s| s.trim_start_matches('#').to_string())));
    }
    for b in app().bots() {
        let s = b.st();
        all.extend(s.player.as_ref().into_iter().flat_map(|p| ["name", "tag"].map(|k| p[k].as_str().unwrap_or("").trim_start_matches('#').to_string())));
    }
    all
}
fn clean(text: &str, private: &[String]) -> String {
    let mut t: String = text.chars().filter(|c| *c == '\n' || !(c.is_control() || matches!(*c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))).take(NOTE).collect();
    let mut names: Vec<&str> = private.iter().map(|n| n.trim()).filter(|n| n.len() >= 2 && n.chars().any(char::is_alphabetic) || n.len() >= 5).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names.dedup();
    for n in names {
        t = without(&t, n);
    }
    for r in [
        re!(r"(?i)[a-z][a-z0-9+.-]*://\S+"),
        re!(r"\S*@\S+"),
        // folders may have spaces in their names, what stands at the end goes up to the next space
        re!(r#"(?i)(?:\b[a-z]:[\\/]|\\\\|%\w+%[\\/]?)(?:[^\\/\s":*?<>|%]+(?: [^\\/\s":*?<>|%]+){0,4}[\\/])*[^\s"]*"#),
        re!(r"(?:^|\b)/(?:home|Users|root)/\S*"),
        re!(r"\b[0-9]{1,3}(?:\.[0-9]{1,3}){3}(?::[0-9]+)?\b"),
        re!(r"(?i)[0-9a-f:]*::[0-9a-f:.]*|\b[0-9a-f]{1,4}(?:[:-][0-9a-f]{1,4}){3,7}\b"), // the number of a network card too
        re!(r"(?i)#[0-9a-z]{3,}"),
        re!(r"(?:\+|\b00?)[1-9][0-9 /()-]{6,}[0-9]"),
        re!(r"[0-9]{6,}"),
    ] {
        t = r.replace_all(&t, GAP).into_owned();
    }
    // a code in groups, but not four short words in a row
    t = re!(r"(?i)\b[0-9a-z]{4}(?:(?:-[0-9a-z]{4})+|(?: [0-9a-z]{4}){2,})\b").replace_all(&t, |c: &regex::Captures| {
        let (all, groups, digit) = (&c[0], c[0].len() / 5 + 1, c[0].chars().any(|c| c.is_ascii_digit()));
        let code = !all.chars().any(char::is_lowercase) || if all.contains('-') { digit || groups >= 3 } else { digit && groups >= 4 };
        if code { GAP.into() } else { all.to_string() }
    }).into_owned();
    // keys, sessions and the numbers of phones
    t = re!(r"[0-9A-Za-z][0-9A-Za-z_+/=.-]{8,}").replace_all(&t, |c: &regex::Captures| {
        let n = |f: fn(&char) -> bool| c[0].chars().filter(f).count();
        let (digits, small, big) = (n(char::is_ascii_digit), n(char::is_ascii_lowercase), n(char::is_ascii_uppercase));
        if (digits >= 2 && small + big >= 2) || (small == 0 && big >= 12) || c[0].len() >= 40 { GAP.into() } else { c[0].to_string() }
    }).into_owned();
    t = re!(r"(?i)\b(passwor[dt]|kennwort|mot de passe|contraseña|senha|пароль|密码|pin|token|code|key|schlüssel)(\s*[:=]\s*)\S+").replace_all(&t, format!("$1$2{GAP}")).into_owned();
    t.trim().to_string()
}
/// `name` wherever it stands, whatever its case. Short ones only as a word of their own, or half of the text would go.
fn without(text: &str, name: &str) -> String {
    let long = name.chars().count() >= 5 || !name.is_ascii();
    let r = Regex::new(&format!("(?i){}", regex::escape(name))).unwrap();
    let (mut out, mut at) = (String::new(), 0);
    for m in r.find_iter(text) {
        let after = &text[m.end()..];
        let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        let word = edge(text[..m.start()].chars().next_back()) && (edge(after.chars().next()) || after.strip_prefix('s').is_some_and(|a| edge(a.chars().next())));
        if long || word {
            out += &text[at..m.start()];
            out += GAP;
            at = m.end();
        }
    }
    out + &text[at..]
}

// ---------------------------------------------------------------- the PC
fn windows() -> String {
    use winreg::{enums::*, RegKey};
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else { return "Windows".into() };
    let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
    windows_name(&s("CurrentBuild"), k.get_value::<u32, _>("UBR").unwrap_or(0), &s("DisplayVersion"))
}
fn windows_name(build: &str, part: u32, version: &str) -> String {
    let Ok(b) = build.parse::<u32>() else { return "Windows".into() };
    let v = if re!("^[0-9]{2}H[12]$").is_match(version) { format!(" {version}") } else { String::new() };
    format!("Windows {}{v} ({b}.{part})", if b >= 22000 { 11 } else { 10 })
}
fn cards() -> Vec<String> {
    use winreg::{enums::*, RegKey};
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}") else { return vec![] };
    let mut all: Vec<String> = (0..8).filter_map(|i| card(&k.open_subkey(format!("{i:04}")).ok()?.get_value::<String, _>("DriverDesc").ok()?)).collect();
    all.dedup();
    all
}
/// Only what the big makers call their cards; a driver could be named anything.
fn card(name: &str) -> Option<String> {
    let n = name.replace("(R)", "").replace("(TM)", "").replace(['®', '™'], "");
    re!(r"^(?:NVIDIA|AMD|ATI|Radeon|Intel|Microsoft|Qualcomm|Parallels|VMware|VirtualBox)(?: [A-Za-z0-9.+/-]{1,14}){0,7}$").is_match(n.trim()).then(|| n.split_whitespace().collect::<Vec<_>>().join(" "))
}

// ---------------------------------------------------------------- the text
fn known_or(m: Option<String>) -> String {
    m.unwrap_or_else(|| GAP.into())
}
fn said(v: &Value) -> Option<String> {
    let m = Msg { k: v["k"].as_str()?.into(), a: v["a"].as_object().cloned().unwrap_or_default() };
    let t = m.tr("de");
    Some(known_or(sentence(t.lines().next()?)))
}
fn bot_line(who: &str, s: &Value) -> String {
    let mut t = format!("{who}: {}", known_or(sentence(&msg!(format!("ph_{}", s["phase"].as_str().unwrap_or(""))).tr("de"))));
    for (name, v) in [("Fehler", &s["error"]), ("Sperre", &s["block"]["text"]), ("Auffällig", &s["odd"])] {
        if let Some(x) = said(v) {
            t += &format!("; {name}: {x}");
        }
    }
    t
}
/// Not the ends that were planned.
fn is_error(k: &str) -> bool {
    !["fin_", "stop_", "stays_on"].iter().any(|p| k.starts_with(p))
}
fn when(ts: f64) -> String {
    chrono::DateTime::from_timestamp(ts as i64, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()
}

/// Everything but the user's own words.
fn facts() -> String {
    let (a, bots) = (app(), app().bots());
    let ids: Vec<String> = a.set.accounts().iter().filter_map(|a| a["id"].as_str().map(String::from)).collect();
    let mut errors: Vec<(f64, String)> = bots.iter().flat_map(|b| {
        let who = account(&ids, &b.id);
        read_lines(&b.dir.join("ereignisse.jsonl")).into_iter().rev().filter(|e| e["k"].as_str().is_some_and(is_error)).take(ERRORS).filter_map(move |e| Some((e["ts"].as_f64()?, format!("{who}: {}", said(&e)?)))).collect::<Vec<_>>()
    }).collect();
    errors.sort_by(|a, b| a.0.total_cmp(&b.0));
    let errors: Vec<String> = errors[errors.len().saturating_sub(ERRORS)..].iter().map(|(t, e)| format!("{} {e}", when(*t))).collect();
    let read = |f: &str| fs::read(data_dir().join("logs").join(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut log = log_lines(&read("orange.log"), &ids);
    if log.len() < LAST / 2 {
        log = log_lines(&(read("orange.1.log") + &read("orange.log")), &ids);
    }
    let part = |name: &str, lines: Vec<String>| if lines.is_empty() { String::new() } else { format!("\n\n{name}\n{}", lines.join("\n")) };
    let lang = a.lang();
    let pc: Vec<String> = [format!("Orange {}", env!("CARGO_PKG_VERSION")), windows()].into_iter().chain(cards()).chain([format!("Sprache {}", crate::store::LANGS.iter().find(|l| **l == lang).unwrap_or(&"?"))]).collect();
    pc.join("\n")
        + &part("Bot", bots.iter().map(|b| bot_line(&account(&ids, &b.id), &b.status())).collect())
        + &part("Letzte Fehler", errors)
        + &part("Protokoll", log)
}

/// What the page has shown is what is sent: the facts stay the same until the report is away or the page asks for new ones.
static FACTS: Mutex<Option<String>> = Mutex::new(None);
fn text(note: &str, fresh: bool) -> String {
    let note = clean(note, &private());
    let mut f = FACTS.lock().unwrap_or_else(|e| e.into_inner());
    if fresh {
        *f = None;
    }
    let facts = f.get_or_insert_with(facts);
    if note.is_empty() { facts.clone() } else { format!("{note}\n\n{facts}") }
}

#[tauri::command(async)]
pub fn report_look(note: String, fresh: bool) -> String {
    text(&note, fresh)
}
#[tauri::command(async)]
pub fn report_send(note: String, fresh: bool) -> Result<(), Msg> {
    let sent = login::ask("report", json!({ "text": text(&note, fresh) }));
    match sent {
        Ok(_) => {
            *FACTS.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Ok(())
        }
        Err(Failure::No(why, _)) if why == "quota" => Err(msg!("bug_enough")),
        Err(e) => Err(e.msg()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[&str] = &[
        "Max Müller", "KönigMax", "#2PYQ0JL8", "2PYQ0JL8", "ACDE-FGHJ-3467-KMNP", "ACDEFGHJ3467KMNP", "C:\\Users\\Max Müller\\AppData\\Roaming\\Orange", "\\\\server\\frei\\x", "192.168.0.17", "127.0.0.1:16384", "fe80::1c2:3ff:fe04:506",
        "max.mueller@example.com", "R58M123ABCD", "7123456789:AAHk3jd9sKQpLw82nmXzR", "https://t.me/abc?start=xyz", "2_6hog_expert/hog26-specialist2.pt", "--stream", "wJ8xV0aYq3nR7tB1kL5mP9sD2fG4hZ6c", "passwort: Nudelsuppe 7", "\u{1b}[31m", "<script>",
    ];
    fn ids() -> Vec<String> {
        vec!["1".into(), "b7".into()]
    }
    fn line(t: &str) -> Option<String> {
        log_line(&format!("2026-12-25 23:10:50 {t}"), &ids())
    }
    fn words(t: &str) -> Vec<String> {
        t.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().any(char::is_alphabetic)).map(String::from).collect()
    }

    #[test]
    fn our_own_lines_get_in() {
        for (is, want) in [
            ("app      Orange 1.0.0", "app: Orange 1.0.0"),
            ("1        Bot gestartet", "Konto 1: Bot gestartet"),
            ("b7       Bot beendet, Programmfehler", "Konto 2: Bot beendet, Programmfehler"),
            ("weg      Bot beendet", "Konto: Bot beendet"),
            ("1        Bot startet nicht: PermissionDenied", "Konto 1: Bot startet nicht: PermissionDenied"),
            ("telegram Befehl status", "telegram: Befehl status"),
            ("login    Dienst nicht erreichbar: io: Es konnte keine Verbindung hergestellt werden, da der Zielcomputer sie verweigerte. (os error 10061)", "login: Dienst nicht erreichbar: keine Verbindung, os error 10061"),
            ("login    Dienst nicht erreichbar: Antwort 502", "login: Dienst nicht erreichbar: Antwort 502"),
            ("sync     matches:2026-12:2PYQ0JL8 nicht angenommen: too_large", "sync: matches:… nicht angenommen: too_large"),
            ("update   nicht gelungen: Net(\"io: weg (os error 10061)\")", "update: nicht gelungen: Net, os error 10061"),
            ("update   nicht gelungen: Folder(\"C:\\\\Users\\\\Max\")", "update: nicht gelungen: Folder"),
            ("sync     settings ist zu groß", "sync: settings ist zu groß"),
            ("1        Es fehlt Speicherplatz: 3 GB müssen frei sein.", "Konto 1: Es fehlt Speicherplatz: 3 GB müssen frei sein."),
            ("1        Matches gespielt: 3", "?"),
            ("1        5 Matches gespielt: 3 Siege, 2 Niederlagen", "Konto 1: 5 Matches gespielt: 3 Siege, 2 Niederlagen"),
            ("1        Spielzeit vorbei: 3 Siege, 1 Niederlage", "Konto 1: Spielzeit vorbei: 3 Siege, 1 Niederlage"),
            ("1        Auf diesem Gerät spielt schon Konto 2.", "Konto 1: Auf diesem Gerät spielt schon Konto 2."),
        ] {
            assert_eq!(line(is).map(|l| l.split_once(' ').unwrap().1.split_once(' ').unwrap().1.to_string()).unwrap_or("?".into()), want);
        }
    }

    #[test]
    fn nothing_else_does() {
        for t in ["1        args ['--adb', '--serial', 'TESTGERAET', '--stream']", "1        lobby -> battle", "1        deck check ok: 8/8 deck cards recognised []", "app      irgendwas", "app      ", "1 "] {
            assert_eq!(line(t), None, "{t}");
        }
        for t in ["Orange 1.0.0", "app Orange 1.0.0", "2026-12-25 app Orange 1.0.0", "２０２６-12-25 23:10:50 app      Orange 1.0.0", ""] {
            assert_eq!(log_line(t, &ids()), None, "{t}");
        }
        assert_eq!(line("Max Bot gestartet").unwrap(), "2026-12-25 23:10:50 Konto: Bot gestartet"); // the account's folder is not named
    }

    /// Whatever stands in the gap of any sentence: it does not come through.
    #[test]
    fn no_gap_lets_a_secret_through() {
        let mut n = 0;
        for (_, t) in LINES.iter().map(|l| ("", *l)).chain(sentences()).filter(|(_, t)| t.contains('{')) {
            for s in SECRET.iter().chain(&["Sieg", "Bot"]) {
                for t in t.lines() {
                    let full = gaps().replace_all(t, regex::NoExpand(s)).into_owned();
                    let Some(out) = sentence(&full) else { continue };
                    n += 1;
                    if ["Sieg", "Bot"].contains(s) {
                        continue;
                    }
                    let left = gaps().replace_all(t, "").into_owned();
                    for w in words(s).iter().filter(|w| w.len() > 2 && !words(&left).contains(w)) {
                        assert!(!words(&out).contains(w), "{t}: {out}");
                    }
                    assert!(!out.contains(s), "{t}: {out}");
                }
            }
        }
        assert!(n > 1000, "{n}");
        // a name may look like a word of ours or a number
        for name in ["Sieg", "2024", "Konto", "Orange 1.0.0"] {
            assert_eq!(sentence(&format!("Auf diesem Gerät spielt schon {name}.")).unwrap(), "Auf diesem Gerät spielt schon ….");
        }
    }

    /// Every word of the result stands in the program itself. With the logs of the tests, as they are.
    #[test]
    fn real_logs_come_out_clean() {
        let mut all: std::collections::HashSet<String> = LINES.iter().copied().chain(sentences().map(|s| s.1)).chain([REASONS, "Konto ausgelassen Net Space Folder File Start Said", "skin matches settings plans"]).chain(SOURCES.iter().copied()).chain(crate::remote::COMMANDS).flat_map(words).collect();
        all.insert("ausgelassen".into());
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test");
        let dirs = fs::read_dir(&root).into_iter().flatten().flatten().map(|d| d.path());
        let logs = dirs.flat_map(|d| [d.join("logs"), d.join("daten/logs")]).flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()));
        let (mut lines, mut got) = (0, 0);
        for f in logs.filter(|f| f.extension().is_some_and(|x| x == "log")) {
            let text = String::from_utf8_lossy(&fs::read(&f).unwrap()).into_owned();
            let tail: Vec<&str> = text.lines().collect();
            for part in tail.chunks(150) {
                let out = log_lines(&part.join("\n"), &ids());
                (lines, got) = (lines + part.len(), got + out.iter().filter(|l| !l.starts_with('(')).count());
                for l in &out {
                    for w in words(l) {
                        assert!(all.contains(&w), "{}: {w} in {l}", f.display());
                    }
                    assert!(!l.contains(['\\', '/', '@', '#']) && !l.contains("--"), "{l}");
                }
            }
        }
        println!("{got} von {lines} Zeilen");
        assert!(lines == 0 || got * 10 > lines);
    }

    #[test]
    fn the_log_ends_with_the_last_lines() {
        let mut t = String::new();
        for i in 0..400 {
            t += &format!("2026-12-25 23:10:{:02} app      Orange 1.0.{i}\n", i % 60);
        }
        t += "2026-12-25 23:11:00 app      geheim\n    Traceback\n2026-12-25 23:11:01 1        Bot beendet\n";
        let l = log_lines(&t, &ids());
        assert_eq!(l.len(), LAST);
        assert_eq!(l[LAST - 3..], ["2026-12-25 23:10:39 app: Orange 1.0.399", "(2 ausgelassen)", "2026-12-25 23:11:01 Konto 1: Bot beendet"]);
        assert!(log_lines("quatsch\n", &ids()).is_empty());
        let long = "2026-12-25 23:10:50 app      Windows hat einen Zugang nicht gespeichert, er bleibt in den Einstellungen\n".repeat(200);
        assert!(log_lines(&long, &ids()).join("\n").len() <= LOG_BYTES);
    }

    /// Whoever writes something new into the log has to say here what of it may be sent.
    #[test]
    fn every_line_we_log_is_known() {
        let call = Regex::new(r#"\blog\(\s*(?:"\w+"|&\w+(?:\.\w+)*),\s*(?:if [^"]*)?&?(?:format!\()?"([^"]*)"(?:[^;]*? else (?:if [^"]*)?\{ "([^"]*)" \})?(?:[^;]*? else \{ "([^"]*)" \})?"#).unwrap();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let hole = Regex::new(r"\{[^}]*\}").unwrap();
        let (mut n, mut bad) = (0, vec![]);
        for f in fs::read_dir(&src).unwrap().chain(fs::read_dir(src.join("setup")).unwrap()).flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs") && !p.ends_with("report.rs") && !p.ends_with("discord_login.rs")) {
            let code = fs::read_to_string(&f).unwrap();
            for c in call.captures_iter(code.split("mod tests {").next().unwrap()) {
                for t in c.iter().skip(1).flatten() {
                    n += 1;
                    let words = t.as_str().chars().any(char::is_alphabetic);
                    if words && sentence(&hole.replace_all(t.as_str(), ", 7")).is_none() {
                        bad.push(t.as_str().to_string());
                    }
                }
            }
        }
        assert!(n > 25, "{n}");
        assert!(bad.is_empty(), "not in report.rs, LINES: {bad:?}");
    }

    #[test]
    fn what_somebody_writes_keeps_its_sense() {
        let me: Vec<String> = ["Max Müller", "Max", "Müller", "DESKTOP-7", "KönigMax", "2PYQ0JL8", "小明", "Jo", "R58M123ABCD"].map(String::from).into();
        for same in [
            "Der Bot bleibt um 12:30 Uhr nach 3 Matches stehen, seit Version 1.0.0.", "Am 2026-12-25 23:10 ging nichts, wenn dann auch noch MuMu 12 zu ist.", "Maximal 5 Matches, und/oder Joker: 100 % kaputt!", "Zeile 1\nZeile 2",
            "Бот не запускается", "机器人停止了", "Auto-Stop geht nicht, Match 1234 war 5:3", "Hinweis a: Orange und/oder MuMu",
        ] {
            assert_eq!(clean(same, &me), same);
        }
        for (is, want) in [
            ("Ich bin Max, max@example.com", "Ich bin …, …"),
            ("Max Müllers PC DESKTOP-7", "…s PC …"),
            ("königmax und 小明的 und Jo", "… und …的 und …"),
            ("Tag #2pyq0jl8 oder #ABC123", "Tag #… oder …"),
            (r"in C:\Users\Eva Maria\Orange\settings.json steht", "in … steht"),
            (r"in D:/a b/c und \\nas\x y\z.txt oder %APPDATA%\Orange", "in … und … oder …"),
            ("ACDE-FGHJ-3467-KMNP, ACDE FGHJ KMNP QRTU, acde fgh3 kmnp qrtu, ACDEFGHJKMNPQRTU", "…, …, …, …"),
            ("192.168.0.17:80 fe80::1c2:3ff aa:bb:cc:dd:ee:ff", "… … …"),
            ("Handy R58M123ABCD, +43 664 1234567, 0664 1234567", "Handy …, …, …"),
            ("Code 123456, Passwort: Nudelsuppe", "Code …, Passwort: …"),
            ("7123456789:AAHk3jd9sKQpLw82nmXzR eyJ0eXAiOiJKV1QiLCJhbGciOiJ", "… …"),
            ("siehe https://t.me/abc?start=x und discord.gg", "siehe … und discord.gg"),
            ("\u{1b}[31mrot\u{202e}\u{0}\r\nx", "[31mrot\nx"),
        ] {
            let got = clean(is, &me);
            assert_eq!(got.replace("……", "…").replace("…:…", "…"), want);
        }
        assert_eq!(clean(&"ä ".repeat(2000), &[]).chars().count(), NOTE - 1);
        assert_eq!(clean(" \n ", &me), "");
    }

    #[test]
    fn secrets_in_a_note_go() {
        let me: Vec<String> = ["Max Müller", "KönigMax", "R58M123ABCD"].map(String::from).into();
        for s in SECRET.iter().filter(|s| !["--stream", "<script>", "\u{1b}[31m", "2PYQ0JL8", "2_6hog_expert/hog26-specialist2.pt", "passwort: Nudelsuppe 7"].contains(s)) {
            for t in [s.to_string(), format!("Hallo {s}, geht nicht"), format!("({s})"), format!("x\n{s}\ny")] {
                let out = clean(&t, &me);
                assert!(!out.contains(s) && words(s).iter().filter(|w| w.len() > 3).all(|w| !out.contains(w.as_str())), "{t} -> {out}");
            }
        }
    }

    #[test]
    fn the_pc_is_named_and_nothing_more() {
        assert_eq!(windows_name("26100", 1234, "24H2"), "Windows 11 24H2 (26100.1234)");
        assert_eq!(windows_name("19045", 1, "Max"), "Windows 10 (19045.1)");
        assert_eq!(windows_name("Max", 1, "24H2"), "Windows");
        assert_eq!(card("NVIDIA GeForce RTX 3070").as_deref(), Some("NVIDIA GeForce RTX 3070"));
        assert_eq!(card("Intel(R) UHD Graphics 770").as_deref(), Some("Intel UHD Graphics 770"));
        assert_eq!(card("AMD Radeon(TM) RX 7900 XTX").as_deref(), Some("AMD Radeon RX 7900 XTX"));
        for x in ["Max' Karte", "NVIDIA C:\\Users\\Max", "NVIDIA max@example.com", ""] {
            assert_eq!(card(x), None);
        }
        assert!(windows().starts_with("Windows 1") && cards().iter().all(|c| !c.is_empty()));
    }

    #[test]
    fn the_state_of_the_bot_is_told_in_our_words() {
        let s = json!({"phase": "stopped", "error": {"k": "same_phone", "a": {"n": "Max"}}, "block": null, "odd": {"k": "odd", "a": {}}, "player": {"name": "Max"}, "name": "Max"});
        let t = bot_line("Konto 1", &s);
        assert!(t.starts_with("Konto 1: ") && t.contains("Fehler: Auf diesem Gerät spielt schon …") && !t.contains("Max") && !t.contains("Sperre"), "{t}");
        assert_eq!(said(&json!({"k": "Max", "a": {}})), Some(GAP.into())); // a word that is no text of ours
        assert_eq!(bot_line("Konto 1", &json!({"phase": "Max"})), "Konto 1: …");
        assert!(is_error("why_ended") && !is_error("fin_time") && !is_error("stop_daily"));
    }
}
