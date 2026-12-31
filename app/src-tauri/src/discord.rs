//! Discord: slash commands from the paired user and messages to that user, never to a channel that others read. A web socket brings
//! the commands, answers go out as plain requests.
use crate::{
    app::App,
    msg,
    remote::{handle, help, server_time, tell, Pair, COMMANDS, FRESH},
    store::{log, now},
    trophies::{address, agent},
};
use rustls::{crypto::ring, pki_types::ServerName, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde_json::{json, Value};
use std::{
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use tungstenite::{client::client, http::Uri, Error, Message, WebSocket};

trait Line: Read + Write + Send {}
impl<T: Read + Write + Send> Line for T {}
type Socket = WebSocket<Box<dyn Line>>;

/// How far the clock of this computer is behind that of Discord.
static BEHIND: Mutex<f64> = Mutex::new(0.0);

/// One request; None without a connection. The answer is Null when there is none to read.
fn ask(method: &str, path: &str, token: &str, kind: &str, body: &[u8]) -> Option<(u16, Value)> {
    let mut r = tungstenite::http::Request::builder().method(method).uri(format!("{}/api/v10{path}", address("ORANGE_DISCORD_API", "https://discord.com")))
        .header("User-Agent", concat!("DiscordBot (https://localhost, ", env!("CARGO_PKG_VERSION"), ")"));
    if !token.is_empty() {
        r = r.header("Authorization", format!("Bot {token}"));
    }
    if !body.is_empty() {
        r = r.header("Content-Type", kind);
    }
    let mut a = agent(30).run(r.body(body).ok()?).ok()?;
    if let Some(t) = server_time(a.headers().get("date").and_then(|d| d.to_str().ok())) {
        *BEHIND.lock().unwrap() = t - now();
    }
    Some((a.status().as_u16(), a.body_mut().read_json().unwrap_or(Value::Null)))
}
fn call(method: &str, path: &str, token: &str, body: Value) -> Option<(u16, Value)> {
    ask(method, path, token, "application/json", if body.is_null() { vec![] } else { body.to_string().into_bytes() }.as_slice())
}
/// Text, and a picture when there is one.
fn post(method: &str, path: &str, token: &str, text: &str, png: Option<&[u8]>) -> Option<(u16, Value)> {
    let said = json!({"content": text.chars().take(1990).collect::<String>(), "allowed_mentions": {"parse": []}});
    let Some(png) = png else { return call(method, path, token, said) };
    let b = "orange7d1f0c52a9e84b36";
    let mut body = format!("--{b}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{said}\r\n--{b}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"orange.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend(png);
    body.extend(format!("\r\n--{b}--\r\n").bytes());
    ask(method, path, token, &format!("multipart/form-data; boundary={b}"), &body)
}

/// The number of the private chat with this user. Discord makes it or names the one that is there.
fn private(token: &str, user: &str) -> Option<String> {
    static LAST: Mutex<Option<(String, String, String)>> = Mutex::new(None);
    if let Some((_, _, c)) = LAST.lock().unwrap().as_ref().filter(|l| l.0 == token && l.1 == user) {
        return Some(c.clone());
    }
    let (code, v) = call("POST", "/users/@me/channels", token, json!({"recipient_id": user}))?;
    let c = v["id"].as_str().filter(|_| code < 300 && v["type"] == 1)?.to_string(); // 1: between two
    *LAST.lock().unwrap() = Some((token.into(), user.into(), c.clone()));
    Some(c)
}
/// False when Discord refuses, because the user does not take private messages.
fn send_private(token: &str, user: &str, text: &str, png: Option<&[u8]>) -> bool {
    let Some(c) = private(token, user) else { return true };
    post("POST", &format!("/channels/{c}/messages"), token, text, png).is_none_or(|(code, _)| code != 403)
}
pub fn send(app: &Arc<App>, text: &str, png: Option<&[u8]>) {
    static SAID: Mutex<String> = Mutex::new(String::new());
    let (token, user) = (app.set.s("discord.token"), app.set.s("discord.user_id"));
    if token.is_empty() || user.is_empty() {
        return;
    }
    let ok = send_private(&token, &user, text, png);
    let before = std::mem::replace(&mut *SAID.lock().unwrap(), if ok { String::new() } else { user.clone() });
    if !ok && before != user {
        tell(app, msg!("dc_no_dm"));
    }
}
/// When a command was given: Discord puts the time into its number. None when it is not one of these numbers.
fn given(id: &str) -> Option<f64> {
    Some(((id.parse::<u64>().ok()? >> 22) + 1_420_070_400_000) as f64 / 1000.0)
}
fn fresh(id: &str, at: f64) -> bool {
    given(id).is_some_and(|t| at - t <= FRESH)
}

fn state(app: &App, s: &'static str) {
    if std::mem::replace(&mut app.dc.lock().unwrap().state, s) != s {
        app.changed();
    }
}
fn token(app: &App) -> String {
    if app.set.b("discord.enabled") { app.set.s("discord.token") } else { String::new() }
}

/// Runs for the whole life of the app and follows the settings.
pub fn serve(app: Arc<App>) {
    let (mut wrong, mut rest) = (String::new(), 5);
    if !app.set.s("discord.channel_id").is_empty() {
        app.set.update(json!({"discord": {"channel_id": ""}})); // reports went to that channel before
    }
    loop {
        let t = token(&app);
        if t.is_empty() || t == wrong {
            state(&app, if t.is_empty() { "" } else { "error" });
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        state(&app, "connecting");
        let since = now();
        if session(&app, &t).is_none() {
            wrong = t; // Discord does not know it: wait for another one
            continue;
        }
        if token(&app) == t {
            state(&app, "connecting");
            rest = if now() - since > 120.0 { 5 } else { (rest * 2).min(120) }; // Discord allows a limited number of sign-ins a day
            thread::sleep(Duration::from_secs(rest));
        }
    }
}

fn open(url: &str) -> Option<Socket> {
    let uri: Uri = format!("{url}/?v=10&encoding=json").parse().ok()?;
    let (host, tls) = (uri.host()?.to_string(), uri.scheme_str() == Some("wss"));
    let tcp = TcpStream::connect((host.as_str(), uri.port_u16().unwrap_or(if tls { 443 } else { 80 }))).ok()?;
    let _ = (tcp.set_read_timeout(Some(Duration::from_secs(10))), tcp.set_write_timeout(Some(Duration::from_secs(10))));
    let quick = tcp.try_clone().ok()?;
    let line: Box<dyn Line> = if tls {
        let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        #[allow(deprecated)] // the library ureq brings along; the other one needs a C compiler and more space
        let c = ClientConfig::builder_with_provider(Arc::new(ring::default_provider())).with_safe_default_protocol_versions().ok()?.with_root_certificates(roots).with_no_client_auth();
        Box::new(StreamOwned::new(ClientConnection::new(Arc::new(c), ServerName::try_from(host).ok()?).ok()?, tcp))
    } else {
        Box::new(tcp)
    };
    let ws = client(uri, line).ok()?.0;
    let _ = quick.set_read_timeout(Some(Duration::from_millis(500))); // from now on the loop looks at the clock in between
    Some(ws)
}

/// One connection from sign-in to its end. None: the token is wrong.
fn session(app: &Arc<App>, t: &str) -> Option<()> {
    let Some((code, gate)) = call("GET", "/gateway/bot", t, Value::Null) else { return Some(()) };
    if code == 401 {
        return None;
    }
    let Some(mut ws) = gate["url"].as_str().and_then(open) else { return Some(()) };
    let say = |ws: &mut Socket, v: Value| ws.send(Message::text(v.to_string())).is_ok();
    let (mut every, mut next, mut heard, mut last) = (0.0, f64::MAX, true, Value::Null);
    loop {
        if token(app) != t {
            let _ = ws.close(None);
            return Some(());
        }
        let out = app.dc.lock().unwrap().ran_out();
        if out {
            app.changed();
        }
        if now() >= next {
            // no answer to the last sign of life: the connection is dead
            if !heard || !say(&mut ws, json!({"op": 1, "d": last})) {
                return Some(());
            }
            (heard, next) = (false, now() + every);
        }
        let m = match ws.read() {
            Ok(Message::Text(m)) => m,
            Ok(Message::Close(c)) => return if c.is_some_and(|c| u16::from(c.code) == 4004) { None } else { Some(()) },
            Ok(_) => continue,
            Err(Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(_) => return Some(()),
        };
        let Ok(v) = serde_json::from_str::<Value>(&m) else { continue };
        if !v["s"].is_null() {
            last = v["s"].clone();
        }
        match v["op"].as_u64() {
            Some(10) => {
                every = v["d"]["heartbeat_interval"].as_f64().unwrap_or(41250.0) / 1000.0;
                next = now() + every * 0.5;
                // no intents: slash commands come without any, and Orange reads nothing else
                if !say(&mut ws, json!({"op": 2, "d": {"token": t, "intents": 0, "properties": {"os": "windows", "browser": "orange", "device": "orange"}}})) {
                    return Some(());
                }
            }
            Some(11) => heard = true,
            Some(1) => next = 0.0,
            Some(7 | 9) => return Some(()),
            Some(0) if v["t"] == "READY" => {
                let id = v["d"]["application"]["id"].as_str().unwrap_or("").to_string();
                {
                    let mut l = app.dc.lock().unwrap();
                    (l.name, l.id) = (v["d"]["user"]["username"].as_str().unwrap_or("").into(), id.clone());
                }
                call("PUT", &format!("/applications/{id}/commands"), t, commands(app));
                state(app, "online");
            }
            Some(0) if v["t"] == "INTERACTION_CREATE" && v["d"]["type"] == 2 => {
                let app = app.clone();
                thread::spawn(move || command(&app, &v["d"])); // a picture takes seconds, the connection has to go on
            }
            _ => {}
        }
    }
}

/// The commands with their descriptions in the language of the app.
fn commands(app: &App) -> Value {
    let one = |name: &str, about: &str, option: &str, hint: &str, must: bool| json!({"name": name, "description": app.tr(&msg!(about)), "options": [{"type": 3, "name": option, "description": app.tr(&msg!(hint)), "required": must}]});
    let mut all: Vec<Value> = COMMANDS.iter().map(|c| {
        let about = format!("tg_{c}");
        match *c {
            "schedule" => one(c, &about, "times", "dc_times", false),
            "report" => json!({"name": c, "description": app.tr(&msg!(about))}),
            _ => one(c, &about, "account", "dc_account", false),
        }
    }).collect();
    all.push(one("pair", "pair", "code", "dc_code", true));
    json!(all)
}

fn command(app: &Arc<App>, d: &Value) {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let (id, key, name, arg) = (s(&d["id"]), s(&d["token"]), s(&d["data"]["name"]), s(&d["data"]["options"][0]["value"]));
    let user = d["member"]["user"]["id"].as_str().or(d["user"]["id"].as_str()).unwrap_or("").to_string();
    let answer = |v: Value| call("POST", &format!("/interactions/{id}/{key}/callback"), "", v);
    let quiet = |text: String| answer(json!({"type": 4, "data": {"content": text, "flags": 64}})); // only the one who asked sees it
    if user.is_empty() {
        return;
    }
    // the connection may have slept with the computer
    if !fresh(&id, now() + *BEHIND.lock().unwrap()) {
        quiet(app.tr(&msg!("tg_old")));
        return;
    }
    if name == "pair" {
        let r = app.dc.lock().unwrap().pair(&user, arg.trim());
        match r {
            Pair::Yes => {
                app.set.update(json!({"discord": {"user_id": user, "channel_id": ""}}));
                log("discord", "gekoppelt");
                app.changed();
                quiet(format!("{}\n\n{}", app.tr(&msg!("tg_paired")), help(app)));
                send(app, &app.tr(&msg!("dc_here")), None);
            }
            Pair::Wrong => drop(quiet(app.tr(&msg!("tg_bad_code")))),
            Pair::Enough => drop(quiet(app.tr(&msg!("tg_enough")))),
            Pair::Silent => {}
        }
        return;
    }
    if user != app.set.s("discord.user_id") {
        quiet(app.tr(&msg!("tg_not_paired")));
        return;
    }
    log("discord", &format!("Befehl {name}"));
    // "thinking": Discord waits only three seconds for the first answer. 64: only the one who asked sees it, now and in the end
    answer(json!({"type": 5, "data": {"flags": 64}}));
    let (reply, png) = handle(app, &name, arg.trim());
    post("PATCH", &format!("/webhooks/{}/{key}/messages/@original", s(&d["application_id"])), "", &reply, png.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_knows_when_it_was_given() {
        assert_eq!(given("175928847299117063").map(|t| t as i64), Some(1462015105)); // the example from Discord's own guide
        let id = |t: f64| (((t * 1000.0) as u64 - 1_420_070_400_000) << 22).to_string();
        let t = 1_798_200_000.0;
        assert!(fresh(&id(t), t) && fresh(&id(t), t + FRESH) && !fresh(&id(t), t + FRESH + 1.0) && !fresh("2", t) && !fresh("x", t) && !fresh("", t));
    }

    /// Needs the internet: Discord greets everybody who connects. `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn discord_greets() {
        let mut ws = open("wss://gateway.discord.gg").expect("connection");
        let end = now() + 10.0;
        let hello = loop {
            match ws.read() {
                Ok(Message::Text(m)) => break serde_json::from_str::<Value>(&m).unwrap(),
                _ => assert!(now() < end),
            }
        };
        assert!(hello["op"] == 10 && hello["d"]["heartbeat_interval"].as_f64() > Some(1000.0));
        assert_eq!(call("GET", "/gateway/bot", "falsch", Value::Null).unwrap().0, 401);
    }
}
