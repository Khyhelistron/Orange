//! Telegram: commands from the paired chat and messages to it.
use crate::{
    app::App,
    msg,
    remote::{handle, help, server_time, tell, Pair, COMMANDS, FRESH},
    store::{log, now},
    trophies::{address, agent},
};
use serde_json::{json, Value};
use std::{
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

fn url(token: &str, method: &str) -> String {
    format!("{}/bot{token}/{method}", address("ORANGE_TELEGRAM_API", "https://api.telegram.org"))
}

fn call(token: &str, method: &str, body: Value, secs: u64) -> Result<Value, String> {
    call_at(token, method, body, secs).map(|r| r.0)
}
/// The answer, and what time it was at Telegram.
fn call_at(token: &str, method: &str, body: Value, secs: u64) -> Result<(Value, Option<f64>), String> {
    let mut r = agent(secs).post(url(token, method)).send_json(&body).map_err(|_| String::new())?; // never the error text: it holds the token
    let at = server_time(r.headers().get("date").and_then(|d| d.to_str().ok()));
    let v: Value = r.body_mut().read_json().map_err(|_| String::new())?;
    if v["ok"] == true { Ok((v["result"].clone(), at)) } else { Err(v["description"].as_str().unwrap_or("").to_string()) }
}

/// The number of a person; those of groups and channels are negative.
fn is_person(chat: &str) -> bool {
    chat.parse::<i64>().is_ok_and(|n| n > 0)
}
/// Who wrote this, when it is a chat between the bot and one person. In a group everybody could give orders and read along.
fn person(m: &Value) -> Option<String> {
    let id = m["from"]["id"].as_i64().filter(|n| *n > 0)?;
    (m["chat"]["type"] == "private" && m["chat"]["id"] == id && m["from"]["is_bot"] != true).then(|| id.to_string())
}
/// `at`: the time at Telegram, which also dates the messages.
fn fresh(m: &Value, at: f64) -> bool {
    m["date"].as_f64().is_some_and(|d| at - d <= FRESH)
}
/// Groups could be paired before; that ends here, and the owner is told.
fn leave_group(app: &Arc<App>) {
    let chat = app.set.s("telegram.chat_id");
    if !chat.is_empty() && !is_person(&chat) {
        app.set.update(json!({"telegram": {"chat_id": ""}}));
        app.changed();
        tell(app, msg!("tg_group"));
    }
}

pub fn send(app: &App, chat: &str, text: &str, png: Option<&[u8]>) {
    let token = app.set.s("telegram.token");
    if token.is_empty() || !is_person(chat) {
        return;
    }
    let Some(png) = png else {
        let _ = call(&token, "sendMessage", json!({"chat_id": chat, "text": text.chars().take(4000).collect::<String>()}), 15);
        return;
    };
    let b = "orange7d1f0c52a9e84b36";
    let mut body = Vec::new();
    for (k, v) in [("chat_id", chat.to_string()), ("caption", text.chars().take(1000).collect())] {
        body.extend(format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes());
    }
    body.extend(format!("--{b}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"orange.png\"\r\nContent-Type: image/png\r\n\r\n").bytes());
    body.extend(png);
    body.extend(format!("\r\n--{b}--\r\n").bytes());
    let _ = agent(30).post(url(&token, "sendPhoto")).header("Content-Type", format!("multipart/form-data; boundary={b}")).send(&body[..]);
}

/// Runs for the whole life of the app and follows the settings.
pub fn serve(app: Arc<App>) {
    let mut token = String::new();
    let mut offset = 0;
    let state = |s: &'static str| {
        if std::mem::replace(&mut app.tg.lock().unwrap().state, s) != s {
            app.changed();
        }
    };
    loop {
        leave_group(&app);
        let out = app.tg.lock().unwrap().ran_out();
        if out {
            app.changed();
        }
        let t = if app.set.b("telegram.enabled") { app.set.s("telegram.token") } else { String::new() };
        if t.is_empty() {
            token.clear();
            state("");
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        if t != token {
            state("connecting");
            match call(&t, "getMe", json!({}), 15) {
                Ok(me) => {
                    app.tg.lock().unwrap().name = me["username"].as_str().unwrap_or("").into();
                    let cmds: Vec<Value> = COMMANDS.iter().map(|c| json!({"command": c, "description": app.tr(&msg!(format!("tg_{c}")))})).collect();
                    let _ = call(&t, "setMyCommands", json!({ "commands": cmds }), 15);
                    (token, offset) = (t, 0);
                    state("online");
                }
                Err(_) => {
                    state("error");
                    thread::sleep(Duration::from_secs(5));
                }
            }
            continue;
        }
        match call_at(&token, "getUpdates", json!({"offset": offset, "timeout": 10, "allowed_updates": ["message"]}), 20) {
            Ok((list, at)) => {
                state("online");
                let (at, got, mut late) = (at.unwrap_or_else(now), Instant::now(), None);
                for u in list.as_array().into_iter().flatten() {
                    offset = u["update_id"].as_i64().unwrap_or(offset) + 1;
                    let m = &u["message"];
                    let (Some(who), Some(text)) = (person(m), m["text"].as_str()) else { continue };
                    // the ones before may have taken their time
                    if fresh(m, at + got.elapsed().as_secs_f64()) {
                        // a start takes minutes when Android has to start first; "stop" must not wait for it. The quick ones stay in order
                        let (a, w, t, (done, wait)) = (app.clone(), who, text.to_string(), mpsc::channel::<()>());
                        thread::spawn(move || { message(&a, &w, &t); drop(done); });
                        let _ = wait.recv_timeout(Duration::from_secs(3));
                    } else if who == app.set.s("telegram.chat_id") {
                        late = Some(who);
                    }
                }
                if let Some(who) = late {
                    send(&app, &who, &app.tr(&msg!("tg_old")), None);
                }
            }
            Err(e) => {
                let gone = e.contains("Unauthorized") || e.contains("Conflict");
                state(if gone { "error" } else { "connecting" });
                thread::sleep(Duration::from_secs(if gone { 30 } else { 5 }));
            }
        }
    }
}

fn message(app: &Arc<App>, chat: &str, text: &str) {
    let (cmd, arg) = text.trim().split_once(char::is_whitespace).unwrap_or((text.trim(), ""));
    let cmd = cmd.trim_start_matches('/').split('@').next().unwrap_or("").to_lowercase();
    if cmd == "pair" || (cmd == "start" && !arg.is_empty()) {
        let r = app.tg.lock().unwrap().pair(chat, arg.trim());
        if r == Pair::Yes {
            app.set.update(json!({"telegram": {"chat_id": chat}}));
            log("telegram", "gekoppelt");
        }
        let reply = match r {
            Pair::Yes => format!("{}\n\n{}", app.tr(&msg!("tg_paired")), help(app)),
            Pair::Wrong => app.tr(&msg!("tg_bad_code")),
            Pair::Enough => app.tr(&msg!("tg_enough")),
            Pair::Silent => return,
        };
        app.changed();
        return send(app, chat, &reply, None);
    }
    if chat != app.set.s("telegram.chat_id") {
        // strangers hear something when they open the chat, but not for ever
        if cmd == "start" && app.tg.lock().unwrap().knock(chat) == Pair::Wrong {
            send(app, chat, &app.tr(&msg!("tg_not_paired")), None);
        }
        return;
    }
    log("telegram", &format!("Befehl {cmd}"));
    let (reply, png) = handle(app, &cmd, arg.trim());
    send(app, chat, &reply, png.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(chat: i64, kind: &str, from: i64) -> Value {
        json!({"chat": {"id": chat, "type": kind}, "from": {"id": from, "is_bot": false}, "date": 1000, "text": "/startbot"})
    }

    #[test]
    fn only_a_private_chat_counts() {
        assert_eq!(person(&said(777, "private", 777)).as_deref(), Some("777"));
        for m in [said(-100123, "group", 777), said(-100123, "supergroup", 777), said(-5, "channel", 777), said(777, "private", 778), said(777, "group", 777), json!({"chat": {"id": 777}, "text": "x"})] {
            assert_eq!(person(&m), None, "{m}");
        }
        let mut bot = said(777, "private", 777);
        bot["from"]["is_bot"] = json!(true);
        assert_eq!(person(&bot), None);
        assert!(is_person("777") && !is_person("-100123") && !is_person("@kanal") && !is_person(""));
    }

    #[test]
    fn old_commands_expire() {
        let m = said(777, "private", 777);
        assert!(fresh(&m, 1000.0) && fresh(&m, 1000.0 + FRESH) && !fresh(&m, 1001.0 + FRESH) && !fresh(&m, 90_000.0));
        assert!(!fresh(&json!({"text": "/startbot"}), 1000.0));
    }
}
