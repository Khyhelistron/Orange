//! The way to the phone: what both messengers share. Pairing codes, commands and messages to the owner.
use crate::{
    app::App,
    bot::{self, Bot},
    discord, msg,
    store::{log, Msg},
    telegram,
};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::{Arc, OnceLock}, thread, time::{Duration, Instant}};
use tauri::{Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

pub const COMMANDS: [&str; 11] = ["status", "startbot", "stopbot", "stopnow", "pause", "resume", "stats", "trophies", "schedule", "screenshot", "report"];

#[derive(Default)]
pub struct Link {
    pub state: &'static str, // "" connecting online error
    pub name: String,
    pub id: String, // Discord: the application, for the link that invites the bot
    code: String,
    until: f64,
    knocks: HashMap<String, (u32, f64)>, // who tried to pair: how often and since when
    all: (u32, f64),
}

/// What came of an attempt to pair.
#[derive(Debug, PartialEq)]
pub enum Pair {
    Yes,
    Wrong,
    Enough, // too many attempts; said once, after that there is no answer
    Silent,
}
const VALID: f64 = 300.0;
/// Seconds that only go forward. With the clock of this computer, setting it back would keep a code alive or the owner out.
fn ticks() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() + 1.0
}
/// So many attempts each sender has in five minutes, and all of them together in ten seconds.
const TRIES: u32 = 5;
const TRIES_ALL: u32 = 20;
/// Without 0, O, 1 and I, which look alike.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Commands older than this many seconds are not carried out: they come from a time when the computer was off.
pub const FRESH: f64 = 60.0;
/// The clock of the server that answered. The one of this computer may be wrong.
pub fn server_time(date: Option<&str>) -> Option<f64> {
    chrono::DateTime::parse_from_rfc2822(date?).ok().map(|d| d.timestamp() as f64)
}

impl Link {
    pub fn view(&self) -> Value {
        json!({"state": self.state, "name": self.name, "url": self.url(), "code": self.code()})
    }
    fn code(&self) -> &str {
        if ticks() < self.until { &self.code } else { "" }
    }
    /// Where the phone pairs: Telegram brings the code along, Discord invites the bot first (it may write, attach pictures and use slash commands).
    pub fn url(&self) -> String {
        if !self.id.is_empty() {
            format!("https://discord.com/oauth2/authorize?scope=bot+applications.commands&permissions=34816&client_id={}", self.id)
        } else if self.code().is_empty() || self.name.is_empty() {
            String::new()
        } else {
            format!("https://t.me/{}?start={}", self.name, self.code())
        }
    }
    /// Eight letters and digits, good for five minutes and one use.
    pub fn new_code(&mut self) -> String {
        let mut b = [0u8; 8];
        self.code = getrandom::fill(&mut b).map(|_| b.iter().map(|b| LETTERS[*b as usize % 32] as char).collect()).unwrap_or_default();
        self.until = ticks() + VALID;
        self.code.clone()
    }
    /// True once when the code has run out, so that the window stops showing it.
    pub fn ran_out(&mut self) -> bool {
        let gone = !self.code.is_empty() && ticks() >= self.until;
        if gone {
            self.code.clear();
        }
        gone
    }
    /// A wrong guess leaves the code alone, otherwise strangers could keep the owner from pairing. Guessing is slowed down instead.
    pub fn pair(&mut self, who: &str, code: &str) -> Pair {
        self.pair_at(who, code, ticks())
    }
    fn pair_at(&mut self, who: &str, code: &str, t: f64) -> Pair {
        match self.knock_at(who, t) {
            Pair::Wrong if t < self.until && same(&self.code, &code.to_ascii_uppercase()) => {
                self.code.clear();
                self.knocks.remove(who);
                Pair::Yes
            }
            r => r,
        }
    }
    /// Counts somebody who is not paired: Wrong while there may be an answer.
    pub fn knock(&mut self, who: &str) -> Pair {
        self.knock_at(who, ticks())
    }
    fn knock_at(&mut self, who: &str, t: f64) -> Pair {
        if t - self.all.1 >= 10.0 {
            self.all = (0, t);
        }
        self.all.0 += 1;
        self.knocks.retain(|_, k| t - k.1 < VALID);
        if self.all.0 > TRIES_ALL || (self.knocks.len() >= 1000 && !self.knocks.contains_key(who)) {
            return Pair::Silent;
        }
        let k = self.knocks.entry(who.into()).or_insert((0, t));
        k.0 += 1;
        match k.0 {
            n if n <= TRIES => Pair::Wrong,
            n if n == TRIES + 1 => Pair::Enough,
            _ => Pair::Silent,
        }
    }
}
/// Takes equally long wherever the first difference is.
fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.len() == b.len() && std::hint::black_box(a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

/// Something the owner has to know although the window may not be open yet: Windows says it at once if it may, the window as soon as it is there.
pub fn tell(app: &Arc<App>, m: Msg) {
    log("app", &m.tr("de"));
    if app.set.b("desktop_notify") {
        let _ = app.h.notification().builder().title("Orange").body(app.tr(&m)).show();
    }
    let app = app.clone();
    thread::spawn(move || {
        for _ in 0..600 {
            thread::sleep(Duration::from_secs(2));
            if app.h.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) {
                let _ = app.h.emit("toast", &m);
                return;
            }
        }
    });
}

/// Message to the owner, on every messenger that is paired; matches only when wanted.
pub fn notify(app: &Arc<App>, text: String, png: Option<Vec<u8>>, is_match: bool) {
    if is_match && !app.set.b("remote_matches") {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        if app.set.b("telegram.enabled") {
            telegram::send(&app, &app.set.s("telegram.chat_id"), &text, png.as_deref());
        }
        if app.set.b("discord.enabled") {
            discord::send(&app, &text, png.as_deref());
        }
    });
}
pub fn paired(app: &App) -> bool {
    [("telegram", "chat_id"), ("discord", "user_id")].iter().any(|(k, id)| app.set.b(&format!("{k}.enabled")) && !app.set.s(&format!("{k}.{id}")).is_empty())
}

pub fn help(app: &App) -> String {
    COMMANDS.iter().map(|c| format!("/{c}  {}", app.tr(&msg!(format!("tg_{c}"))))).collect::<Vec<_>>().join("\n")
}

/// "Sieg 2:1, gegen Max, +30 Trophäen": as much of it as is known.
pub fn result_text(app: &App, m: &Value) -> String {
    let (o, e) = crate::matches::crowns(m);
    let mut t = app.tr(&if crate::matches::open(m) { msg!("res_open") } else { msg!(format!("res_{}", m["result"].as_str().unwrap_or("draw")), a = o, b = e) });
    if let Some(n) = m["opp"].as_str() {
        t += &format!(", {}", app.tr(&msg!("against", n = n)));
    }
    if let Some(n) = m["gain"].as_i64() {
        t += &format!(", {}", app.tr(&msg!("n_trophies", n = format!("{n:+}"))));
    }
    t
}

pub fn status_line(app: &App, b: &Bot) -> String {
    let s = b.status();
    let mut t = app.tr(&msg!(format!("ph_{}", s["phase"].as_str().unwrap_or("stopped"))));
    if s["session"]["matches"].as_i64() > Some(0) {
        t += &format!(", {}", app.tr(&msg!("score_line", w = s["session"]["wins"], l = s["session"]["losses"])));
    }
    if let Some(n) = s["player"]["trophies"].as_i64() {
        t += &format!(", {}", app.tr(&msg!("n_trophies", n = n)));
    }
    if let Ok(block) = serde_json::from_value::<serde_json::Map<String, Value>>(s["block"]["text"].clone()) {
        t += &format!(". {}", app.tr(&Msg { k: block["k"].as_str().unwrap_or("").into(), a: block["a"].as_object().cloned().unwrap_or_default() }));
    }
    t
}

pub fn handle(app: &Arc<App>, cmd: &str, arg: &str) -> (String, Option<Vec<u8>>) {
    if cmd == "schedule" {
        return (schedule(app, arg), None);
    }
    if cmd == "report" {
        return (app.report(), None);
    }
    if !COMMANDS.contains(&cmd) {
        return (help(app), None);
    }
    let all = app.bots();
    let many = all.len() > 1;
    let a = arg.to_lowercase();
    let picked: Vec<_> = all.iter().filter(|b| if a.is_empty() { cmd == "status" || b.id == all[0].id } else { a == "all" || a == b.id || a == b.name().to_lowercase() }).collect();
    let mut png = None;
    let mut out = Vec::new();
    for b in picked {
        let say = |r: bot::Res| app.tr(&r.unwrap_or_else(|e| e));
        let line = match cmd {
            "status" => status_line(app, b),
            "startbot" => say(b.start(false, false, app.set.i("run_limit"))),
            "stopbot" => say(b.stop(true, true)),
            "stopnow" => say(b.stop(false, true)),
            "pause" => { b.pause(None, "manual"); app.tr(&msg!("tg_pause")) }
            "resume" => { b.resume(None); app.tr(&msg!("resumed")) }
            "stats" => {
                let s = crate::matches::summarize(&b.today());
                app.tr(&msg!("today_line", w = s["wins"], l = s["losses"], d = s["draws"]))
            }
            "trophies" => match b.refresh_player() { Ok(p) => app.tr(&msg!("n_trophies", n = p["trophies"])), Err(e) => app.tr(&e) },
            _ => { png = b.picture(); if png.is_some() { status_line(app, b) } else { app.tr(&msg!("no_shot")) } }
        };
        out.push(if many { format!("{}: {line}", b.name()) } else { line });
    }
    if out.is_empty() { (app.tr(&msg!("no_account")), None) } else { (out.join("\n"), png) }
}

/// "on", "off" or "14:00-18:00,20:00-23:00"; without a value it only answers.
fn schedule(app: &App, arg: &str) -> String {
    match arg.to_lowercase().as_str() {
        "" => {}
        "on" | "an" => app.set.update(json!({"schedule": {"enabled": true}})),
        "off" | "aus" => app.set.update(json!({"schedule": {"enabled": false}})),
        a => match parse_windows(a) {
            Some(w) => app.set.update(json!({"schedule": {"enabled": true, "windows": w}})),
            None => return app.tr(&msg!("tg_schedule_help")),
        },
    }
    app.changed();
    if !app.set.b("schedule.enabled") {
        return app.tr(&msg!("schedule_off"));
    }
    let w = app.set.get("schedule.windows");
    w.as_array().into_iter().flatten().map(|w| format!("{} – {}", w[0].as_str().unwrap_or(""), w[1].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", ")
}

fn parse_windows(s: &str) -> Option<Value> {
    let t = |x: &str| chrono::NaiveTime::parse_from_str(x.trim(), "%H:%M").ok().map(|t| t.format("%H:%M").to_string());
    let v: Option<Vec<Value>> = s.replace('–', "-").split(',').map(|p| { let (a, b) = p.split_once('-')?; Some(json!([t(a)?, t(b)?])) }).collect();
    v.map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_works_once_and_survives_strangers() {
        let mut l = Link::default();
        assert_eq!(l.pair("ich", ""), Pair::Wrong);
        let c = l.new_code();
        assert!(c.len() == 8 && c.bytes().all(|b| LETTERS.contains(&b)) && c != Link::default().new_code());
        assert_eq!(l.pair("fremd", "x"), Pair::Wrong);
        assert_eq!(l.pair("ich", &c.to_lowercase()), Pair::Yes);
        assert_eq!(l.pair("ich", &c), Pair::Wrong);
    }

    #[test]
    fn guessing_is_slowed_down_for_each_and_for_all() {
        let (mut l, t) = (Link::default(), ticks());
        let c = l.new_code();
        for _ in 0..TRIES {
            assert_eq!(l.pair_at("fremd", "x", t), Pair::Wrong);
        }
        assert_eq!(l.pair_at("fremd", "x", t), Pair::Enough);
        assert_eq!(l.pair_at("fremd", &c, t), Pair::Silent); // the right one does not help any more
        assert_eq!(l.pair_at("ich", &c, t), Pair::Yes); // and the owner is not held up
        let c = l.new_code();
        let yes = (0..100).filter(|i| l.pair_at(&format!("nr{i}"), "x", t + 1.0) == Pair::Wrong).count();
        assert!(yes < TRIES_ALL as usize);
        assert_eq!(l.pair_at("ich", &c, t + 1.0), Pair::Silent);
        assert_eq!(l.pair_at("ich", &c, t + 12.0), Pair::Yes);
    }

    #[test]
    fn a_code_runs_out() {
        let mut l = Link::default();
        let c = l.new_code();
        assert!(!l.ran_out());
        assert_eq!(l.pair_at("ich", &c, ticks() + VALID + 1.0), Pair::Wrong);
        l.until = ticks() - 1.0;
        assert!(l.code().is_empty() && l.ran_out() && !l.ran_out());
    }

    /// Codes and brakes never look at the clock of this computer: turned back a day, it would keep the owner out for a day.
    #[test]
    fn the_clock_of_this_computer_does_not_matter() {
        let code = include_str!("remote.rs").split("mod tests").next().unwrap();
        assert!(!code.contains("now()") && !code.contains("SystemTime"));
        let (a, mut l) = (ticks(), Link::default());
        assert!(a >= 1.0 && ticks() >= a);
        l.new_code();
        assert!(l.until > a && l.until <= ticks() + VALID);
    }

    #[test]
    fn codes_are_compared_as_a_whole() {
        assert!(same("ABCD", "ABCD") && !same("ABCD", "ABCE") && !same("ABCD", "XBCD") && !same("ABCD", "ABC") && !same("", ""));
    }

    #[test]
    fn the_time_of_the_server() {
        assert_eq!(server_time(Some("Fri, 25 Dec 2026 12:00:00 GMT")), Some(1798200000.0));
        assert_eq!(server_time(Some("gestern")), None);
    }

    #[test]
    fn schedule_text() {
        assert_eq!(parse_windows("9:00-12:30, 20:00–23:00"), Some(json!([["09:00", "12:30"], ["20:00", "23:00"]])));
        assert_eq!(parse_windows("abends"), None);
    }
}
