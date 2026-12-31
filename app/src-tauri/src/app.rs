//! Holds everything together: accounts, schedule, messages, and the calls the window makes.
use crate::{
    backup,
    bot::{self, Bot, Event},
    events, guard, hotkeys, login, look, matches, msg,
    store::{data_dir, log, now, Msg, Settings, LANGS},
    setup::{self, Setup},
    discord, remote, sync, telegram, trophies, update,
};
use base64::Engine;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};
use tauri::{menu::MenuItem, AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

static APP: OnceLock<Arc<App>> = OnceLock::new();
pub fn app() -> &'static Arc<App> {
    APP.get().expect("app")
}

pub struct App {
    pub set: Arc<Settings>,
    pub tg: Mutex<remote::Link>,
    pub dc: Mutex<remote::Link>,
    pub h: AppHandle,
    bots: Mutex<Vec<Arc<Bot>>>,
    dirty: AtomicBool,
    said: Mutex<HashMap<String, f64>>, // restart notices sent, at most one per kind in 5 minutes
    tray: Mutex<Option<[MenuItem<Wry>; 3]>>,
    setup: Arc<Setup>,
    window: AtomicIsize,
    draws: AtomicBool,
    /// When somebody last had the window in front, and since when they were away before that.
    seen: Mutex<(f64, Option<f64>)>,
    looked: Mutex<HashMap<String, f64>>, // by account: the time away that was looked at
    plan: Mutex<Plan>,
    off_at: Mutex<Option<f64>>, // when this computer turns off
}

/// The look at everything before the schedule's next start.
#[derive(Default)]
struct Plan {
    start: String, // which one it was for, with its day
    checked: String,
    bad: Option<Msg>,
    auto: String, // the start for which it has been done by itself
}
const AWAY: f64 = 1800.0;

impl App {
    pub fn boot(h: &AppHandle) {
        login::init();
        let set = Arc::new(Settings::load(data_dir().join("settings.json")));
        let a = Arc::new(App {
            setup: Arc::new(Setup::new(set.clone(), || if let Some(a) = APP.get() { a.changed() })), set, tg: Mutex::default(), dc: Mutex::default(), h: h.clone(),
            bots: Mutex::default(), dirty: AtomicBool::new(true), said: Mutex::default(), tray: Mutex::default(),
            window: AtomicIsize::new(0), draws: AtomicBool::new(true), seen: Mutex::new((last_seen(), None)), looked: Mutex::default(), plan: Mutex::default(), off_at: Mutex::new(None),
        });
        if APP.set(a.clone()).is_err() {
            return;
        }
        log("app", &format!("Orange {}", env!("CARGO_PKG_VERSION")));
        a.sync_accounts();
        backup::daily(&backup::file(), &matches::today());
        hotkeys::serve(a.clone());
        let begin = login::check().is_ok();
        if begin {
            a.first_setup();
        }
        login::serve(begin);
        sync::serve();
        update::serve();
        let b = a.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(80)); // several changes in a row become one message
            if b.dirty.swap(false, SeqCst) {
                let _ = b.h.emit("state", b.state());
            }
        });
        let b = a.clone();
        thread::spawn(move || b.schedule());
        let b = a.clone();
        thread::spawn(move || telegram::serve(b));
        thread::spawn(move || discord::serve(a));
    }

    /// Nothing is installed for somebody who is not signed in yet.
    pub fn first_setup(&self) {
        if !self.set.b("setup_done") {
            // whoever has played before has everything already
            if self.bots()[0].played() { self.set.update(json!({"setup_done": true})) } else { self.setup.start(self.bots()[0].clone()) }
        }
    }

    /// Undo and a loaded file may have changed anything.
    pub fn settings_replaced(&self) {
        self.sync_accounts();
        self.label_tray();
        hotkeys::renew();
    }
    pub fn changed(&self) {
        self.dirty.store(true, SeqCst);
    }
    pub fn lang(&self) -> String {
        let l = self.set.s("lang");
        if LANGS.contains(&l.as_str()) { l } else { "de".into() }
    }
    pub fn tr(&self, m: &Msg) -> String {
        m.tr(&self.lang())
    }

    // ------------------------------------------------------------ accounts
    pub fn bots(&self) -> Vec<Arc<Bot>> {
        self.bots.lock().unwrap().clone()
    }
    /// The id comes from the page: only an account that is there counts, never just the first one.
    fn bot(&self, id: &str) -> R<Arc<Bot>> {
        self.bots.lock().unwrap().iter().find(|b| b.id == id).cloned().ok_or(msg!("no_account"))
    }
    fn sync_accounts(&self) {
        let ids: Vec<String> = self.set.accounts().iter().filter_map(|a| a["id"].as_str().map(str::to_string)).collect();
        let mut b = self.bots.lock().unwrap();
        for old in b.iter().filter(|b| !ids.contains(&b.id)) {
            old.close();
        }
        let mut next = Vec::new();
        for id in ids {
            let have = b.iter().find(|b| b.id == id).cloned();
            next.push(have.unwrap_or_else(|| Bot::new(&id, self.set.clone(), Arc::new(|b, e| if let Some(a) = APP.get() { a.event(b, e) }))));
        }
        *b = next;
        drop(b);
        self.changed();
    }
    /// Another phone or emulator was chosen: the bot forgets the one it was connected to. A running one keeps it until it stops.
    fn new_device(&self, id: &str) {
        self.bots.lock().unwrap().retain(|b| b.id != id || b.st().phase != "stopped");
        self.sync_accounts();
    }
    pub fn close(&self) {
        keep_place();
        self.bots().iter().for_each(|b| b.close());
    }

    // ------------------------------------------------------------ what happened
    fn event(self: &Arc<Self>, b: &Arc<Bot>, e: Event) {
        let pre = if self.bots.try_lock().map(|x| x.len() > 1).unwrap_or(false) { format!("{}: ", b.name()) } else { String::new() };
        match e {
            Event::Live(v) => {
                if self.visible() {
                    let _ = self.h.emit("live", v);
                }
                return;
            }
            Event::Changed => {}
            Event::Phase(p) => {
                let _ = self.h.emit("phase", json!({"iid": b.id, "phase": p}));
                self.label_tray();
            }
            Event::Match(mut m) => {
                m = matches::shown(&m);
                m["iid"] = json!(b.id);
                let _ = self.h.emit("match", m);
            }
            Event::Result(m) => {
                let text = pre + &remote::result_text(self, &m);
                self.toast_windows(&text);
                let special = || m["result"] == "win" && events::why(&m, &b.course(&m)).is_some();
                if !self.quiet() && (!self.set.b("remote_exciting") || special()) {
                    remote::notify(self, text, None, true);
                }
            }
            Event::Watch(text) => {
                if !self.quiet() {
                    self.notify_with_picture(b, pre + &self.tr(&text));
                }
                return;
            }
            Event::Planned(then) => self.after_all(b, then),
            Event::Stats => {
                let _ = self.h.emit("stats", json!({"iid": b.id}));
            }
            Event::Alert { text, shot, recover } => {
                let _ = self.h.emit("toast", json!({"k": text.k, "a": text.a, "iid": b.id}));
                let t = pre + &self.tr(&text);
                self.toast_windows(&t);
                if self.quiet() && !needs_help(&text) {
                    // it stands in "while you were away" in the morning
                } else if !recover || (self.set.b("remote_incidents") && self.first_in_a_while(&format!("{}{}", b.id, text.k))) {
                    if shot { self.notify_with_picture(b, t) } else { remote::notify(self, t, None, false) }
                }
            }
        }
        self.changed();
    }
    /// A picture can take seconds, never hold up the bot's output for it. Without the game in front there is none.
    fn notify_with_picture(self: &Arc<Self>, b: &Arc<Bot>, text: String) {
        let (a, b) = (self.clone(), b.clone());
        thread::spawn(move || {
            let png = b.picture();
            let text = if png.is_some() { text } else { format!("{text}\n{}", a.tr(&msg!("no_shot"))) };
            remote::notify(&a, text, png, false)
        });
    }
    /// At night nothing makes a sound; the phone only gets what needs help.
    fn quiet(&self) -> bool {
        self.set.b("quiet.enabled") && bot::in_window(bot::minute_now(), &json!([[self.set.get("quiet.from"), self.set.get("quiet.to")]])).is_some()
    }

    // ------------------------------------------------------------ the window
    pub fn set_window(&self, w: &tauri::WebviewWindow) {
        self.window.store(w.hwnd().map(|h| h.0 as isize).unwrap_or(0), SeqCst);
    }
    fn hwnd(&self) -> windows::Win32::Foundation::HWND {
        windows::Win32::Foundation::HWND(self.window.load(SeqCst) as _)
    }
    fn visible(&self) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        // SAFETY: only asks about our own window; one that is gone counts as hidden
        unsafe { IsWindowVisible(self.hwnd()).as_bool() && !IsIconic(self.hwnd()).as_bool() }
    }
    pub fn in_front(&self) -> bool {
        // SAFETY: plain call without arguments
        self.window.load(SeqCst) != 0 && unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } == self.hwnd()
    }
    /// WebView2 takes the page for visible even while the window is minimized or beside the clock, and draws on for nobody. So it is told.
    pub fn drawn(&self, on: bool) {
        if self.draws.swap(on, SeqCst) == on {
            return;
        }
        if let Some(w) = self.h.get_webview_window("main") {
            // SAFETY: runs on the thread the page belongs to, with its living controller
            let _ = w.with_webview(move |v| { let _ = unsafe { v.controller().SetIsVisible(on) }; });
        }
        if on {
            self.back();
        }
    }
    /// The window has changed its size, which is also how it is minimized and comes back.
    pub fn resized(&self) {
        use windows::Win32::UI::WindowsAndMessaging::IsIconic;
        // SAFETY: only asks about our own window
        if unsafe { IsIconic(self.hwnd()) }.as_bool() {
            self.drawn(false);
        } else if self.visible() {
            self.drawn(true);
        }
    }
    /// The window has come back: what a running match looks like now, without waiting for its next tick.
    pub fn back(&self) {
        for b in self.bots() {
            let v = b.status()["live"].take();
            if !v.is_null() {
                let _ = self.h.emit("live", v);
            }
        }
        self.changed();
    }
    /// Remembers when somebody was there.
    fn look_who_is_there(&self) {
        if !self.in_front() {
            return;
        }
        let mut s = self.seen.lock().unwrap();
        if now() - s.0 >= AWAY {
            s.1 = Some(s.0);
        }
        if now() - s.0 >= 60.0 || s.0 as i64 / 60 != now() as i64 / 60 {
            let _ = fs::write(data_dir().join("zuletzt.txt"), (now() as i64).to_string());
        }
        s.0 = now();
    }

    // ------------------------------------------------------------ after the last match
    fn after_all(self: &Arc<Self>, b: &Arc<Bot>, then: &str) {
        let (a, b) = (self.clone(), b.clone());
        match then {
            // its restart with nobody who wants it is only the first half: closing
            "mumu" => drop(thread::spawn(move || if b.emu.plays_in_mumu() { log(&b.id, "MuMu wird geschlossen"); b.emu.restart_instance(&|| false); })),
            "pc" => drop(thread::spawn(move || a.turn_off(&b))),
            _ => {}
        }
    }
    /// A minute to change one's mind. Whoever has just used mouse or keyboard is still there.
    fn turn_off(&self, b: &Arc<Bot>) {
        let busy = || self.bots().iter().any(|x| x.st().phase != "stopped");
        if idle() < 120.0 {
            return b.alert(msg!("stays_on"), false, false);
        }
        if busy() || std::mem::replace(&mut *self.off_at.lock().unwrap(), Some(now() + 60.0)).is_some() {
            return;
        }
        self.toast_windows(&self.tr(&msg!("pc_off", s = 60)));
        loop {
            self.changed();
            let Some(at) = *self.off_at.lock().unwrap() else { return }; // stay_on
            if idle() < 120.0 || busy() {
                *self.off_at.lock().unwrap() = None;
                return b.alert(msg!("stays_on"), false, false);
            }
            if now() >= at {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
        *self.off_at.lock().unwrap() = None;
        self.changed();
        log("app", "PC wird ausgeschaltet");
        // only a finished version may do that, a test never
        if !cfg!(debug_assertions) {
            let _ = std::process::Command::new(r"C:\Windows\System32\shutdown.exe").args(["/s", "/t", "5"]).spawn();
        }
    }

    // ------------------------------------------------------------ keys
    pub fn hotkey(&self, k: &str) {
        let on: Vec<_> = self.bots().into_iter().filter(|b| b.busy()).collect();
        let text = match k {
            "mini" => {
                let _ = self.h.emit("mini", ()); // the page draws the small view, so it has to begin there
                return;
            }
            _ if on.is_empty() => return,
            "pause" => {
                let go = on.iter().any(|b| b.paused_by_hand());
                on.iter().for_each(|b| if go { b.resume(None) } else { b.pause(None, "manual") });
                if go { msg!("resumed") } else { msg!("tg_pause") }
            }
            _ => {
                on.iter().for_each(|b| { let _ = b.stop(true, true); });
                msg!("stops_after")
            }
        };
        let _ = self.h.emit("toast", &text);
        self.toast_windows(&self.tr(&text));
    }

    // ------------------------------------------------------------ before the schedule's next start
    fn next_start(&self) -> Option<(String, String, u32)> {
        let (at, left) = bot::next_start(bot::minute_now(), &self.set.get("schedule.windows")).filter(|_| self.set.b("schedule.enabled"))?;
        let day = (matches::clock() + chrono::Duration::minutes(i64::from(left))).date_naive();
        Some((format!("{day} {at}"), at, left))
    }
    fn check_plan(&self, auto: bool) {
        let Some((start, at, _)) = self.next_start() else { return };
        let bad = self.bots().into_iter().find_map(|b| b.not_ready().map(|m| (Some(b), m))).or_else(|| cannot_play(self.set.b("record.enabled")).map(|m| (self.bots().first().cloned(), m)));
        {
            let mut p = self.plan.lock().unwrap();
            (p.start, p.checked, p.bad) = (start, chrono::Local::now().format("%H:%M").to_string(), bad.as_ref().map(|x| x.1.clone()));
        }
        self.changed();
        if let (true, Some((Some(b), m))) = (auto, bad) {
            b.alert(msg!("plan_bad", at = at, why = self.tr(&m)), false, false);
        }
    }

    fn first_in_a_while(&self, key: &str) -> bool {
        let mut s = self.said.lock().unwrap();
        let ok = s.get(key).is_none_or(|t| now() - t > 300.0);
        if ok {
            s.insert(key.into(), now());
        }
        ok
    }
    fn toast_windows(&self, text: &str) {
        if self.set.b("desktop_notify") && !self.in_front() && !self.quiet() {
            if cfg!(debug_assertions) {
                crate::store::log_to("entwicklung", "windows", text);
            }
            let _ = self.h.notification().builder().title("Orange").body(text).show();
        }
    }

    // ------------------------------------------------------------ tray
    pub fn set_tray(&self, items: [MenuItem<Wry>; 3]) {
        *self.tray.lock().unwrap() = Some(items);
        self.label_tray();
    }
    fn label_tray(&self) {
        // never wait for the lock here: whoever holds it may be the one who calls
        let Some(bots) = (0..5).find_map(|_| self.bots.try_lock().map(|b| b.clone()).map_err(|_| thread::sleep(Duration::from_millis(10))).ok()) else { return };
        let busy: Vec<_> = bots.iter().map(|b| b.st().phase).filter(|p| *p != "stopped").collect();
        let run = !busy.is_empty();
        // beside the clock the slice is orange while the bot plays and grey while it is off
        if let Some(t) = self.h.tray_by_id("tray") {
            let state = busy.first().map(|p| format!(": {}", self.tr(&msg!(&format!("ph_{p}"))))).unwrap_or_default();
            let _ = t.set_tooltip(Some(format!("Orange{state}")));
            let _ = t.set_icon(Some(if busy.is_empty() { tauri::include_image!("icons/schlaf.png") } else { tauri::include_image!("icons/wach.png") }));
        }
        if let Some([open, toggle, quit]) = self.tray.lock().unwrap().as_ref() {
            let _ = open.set_text(self.tr(&msg!("tray_open")));
            let _ = toggle.set_text(self.tr(&if run { msg!("stop_bot") } else { msg!("start_bot") }));
            let _ = quit.set_text(self.tr(&msg!("tray_quit")));
        }
    }
    pub fn toggle_all(&self) {
        let b = self.bots();
        if b.iter().any(|b| b.busy()) {
            b.iter().for_each(|b| { let _ = b.stop(true, true); });
        } else {
            // one after the other, Android needs the whole computer while it starts
            let n = self.set.i("run_limit");
            thread::spawn(move || b.iter().for_each(|b| { let _ = b.start(false, false, n); }));
        }
    }

    // ------------------------------------------------------------ schedule, daily report, pictures
    fn schedule(self: Arc<Self>) {
        let mut shots = now();
        let mut awake = false;
        let mut day = matches::today();
        loop {
            self.look_who_is_there();
            if day != matches::today() {
                day = matches::today();
                backup::daily(&backup::file(), &day);
                // what stood there as "today" is yesterday now
                self.bots().iter().for_each(|b| { let _ = self.h.emit("stats", json!({"iid": b.id})); });
            }
            if let Some((start, _, left)) = self.next_start().filter(|n| n.2 <= 10 && self.plan.lock().unwrap().auto != n.0) {
                self.plan.lock().unwrap().auto = start;
                if left > 0 && !self.bots().iter().any(|b| b.running()) {
                    let a = self.clone();
                    thread::spawn(move || a.check_plan(true));
                }
            }
            for b in self.bots() {
                self.schedule_bot(&b);
            }
            let run = self.bots().iter().any(|b| b.running());
            // also while it starts or waits for the phone to come back
            let want = self.set.b("keep_awake") && self.bots().iter().any(|b| b.busy());
            if want != awake {
                awake = want;
                keep_awake(awake); // holds for this thread, which never ends
            }
            let every = self.set.n("shots_min") * 60.0;
            if every > 0.0 && run && now() - shots >= every {
                shots = now();
                for b in self.bots().iter().filter(|b| b.running() && !self.quiet()) {
                    self.notify_with_picture(b, remote::status_line(&self, b));
                }
            }
            let (day, clock) = (matches::today(), matches::clock().format("%H:%M").to_string());
            if self.set.b("report.enabled") && remote::paired(&self) && self.set.s("report.last") != day && clock >= self.set.s("report.at") {
                self.set.update(json!({"report": {"last": day}}));
                remote::notify(&self, self.report(), None, false);
            }
            self.set.saved(); // tries again what a full disk did not take
            thread::sleep(Duration::from_secs(10));
        }
    }

    fn schedule_bot(&self, b: &Arc<Bot>) {
        if b.too_late() {
            return b.finish("fin_time", false);
        }
        let on = self.set.b("schedule.enabled");
        let window = bot::window_now(&self.set.get("schedule.windows"));
        b.day_is_over(false); // limits hold for the rest of the day
        let (start, stop) = {
            let mut s = b.st();
            match &window {
                None => {
                    s.manual_off_until.clear();
                    s.window.clear();
                    (false, on && s.by_schedule && s.want)
                }
                // a new window begins without the troubles of the one before
                Some(end) if on && s.window != *end => {
                    (s.window, s.tries) = (end.clone(), 0);
                    if s.phase == "stopped" && !s.want {
                        s.error = None;
                        if s.block.as_ref().is_some_and(|b| b.kind == "recovery") {
                            s.block = None;
                        }
                    }
                    (false, false) // the next look starts it
                }
                // a start by hand inside a window ends with the window too
                Some(_) if on && s.want => {
                    s.by_schedule = true;
                    (false, false)
                }
                Some(end) => (on && s.phase == "stopped" && !s.want && s.block.is_none() && s.manual_off_until != *end && (s.error.is_none() || (1..3).contains(&s.tries) && now() >= s.next_try), false),
            }
        };
        if stop {
            b.finish("fin_time", false);
        } else if start {
            if !b.day_is_over(true) {
                let b = b.clone();
                thread::spawn(move || {
                    let Err(m) = b.start(true, false, 0) else { b.st().tries = 0; return };
                    let first = {
                        let mut s = b.st();
                        s.tries += 1;
                        s.next_try = now() + if s.tries == 1 { 300.0 } else { 900.0 };
                        s.error.get_or_insert(m.clone());
                        s.tries == 1 && s.block.is_none() // a block has already been said
                    };
                    if first {
                        b.alert(m, false, false);
                    }
                });
            }
        }
    }

    pub fn report(&self) -> String {
        let many = self.bots().len() > 1;
        self.bots().iter().map(|b| {
            let s = matches::summarize(&b.today());
            let mut t = self.tr(&msg!("today_line", w = s["wins"], l = s["losses"], d = s["draws"]));
            if let Some(g) = b.trophies_today() {
                t += &format!("\n{}", self.tr(&msg!("n_trophies", n = format!("{g:+}"))));
            }
            if many { format!("{}: {t}", b.name()) } else { t }
        }).collect::<Vec<_>>().join("\n\n")
    }

    // ------------------------------------------------------------ state for the window
    fn state(&self) -> Value {
        let plan = self.next_start().map(|(start, at, _)| { let p = self.plan.lock().unwrap(); let done = p.start == start; json!({"next": at, "checked": done.then_some(&p.checked), "bad": p.bad.as_ref().filter(|_| done)}) });
        json!({
            "version": update::version(), "update": update::view(), "settings": self.set.public(), "bots": self.bots().iter().map(|b| b.status()).collect::<Vec<_>>(),
            "telegram": self.tg.lock().unwrap().view(), "discord": self.dc.lock().unwrap().view(), "autostart": self.h.autolaunch().is_enabled().unwrap_or(false),
            "setup": self.setup.view(), "login": login::view(), "sync": sync::shown(),
            "off_in": self.off_at.lock().unwrap().map(|t| (t - now()).max(0.0).ceil() as i64), "plan": plan, "undo": backup::next(&|m| self.tr(m)), "hotkeys_bad": hotkeys::bad()
        })
    }
}

/// When the window was last in front, from the time before this start.
fn last_seen() -> f64 {
    fs::read_to_string(data_dir().join("zuletzt.txt")).ok().and_then(|t| t.trim().parse().ok()).filter(|t| *t <= now()).unwrap_or_else(now)
}
/// Ends, limits and restarts can wait until the morning.
fn needs_help(m: &Msg) -> bool {
    !["fin_", "stop_", "why_", "stays_on"].iter().any(|p| m.k.starts_with(p))
}
/// Seconds since anybody touched mouse or keyboard.
fn idle() -> f64 {
    use windows::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}};
    if let Some(s) = std::env::var("ORANGE_IDLE").ok().filter(|_| cfg!(debug_assertions)) {
        return s.parse().unwrap_or(0.0);
    }
    let mut l = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: the struct lives until the call returns and says how large it is
    unsafe { if GetLastInputInfo(&mut l).as_bool() { f64::from(GetTickCount().wrapping_sub(l.dwTime)) / 1000.0 } else { 0.0 } }
}
/// No net or no space left.
fn cannot_play(recording: bool) -> Option<Msg> {
    use std::net::{TcpStream, ToSocketAddrs};
    let real = trophies::address("ORANGE_API_URL", "");
    // only whether somebody answers; nothing is sent
    let hosts = if real.is_empty() { vec!["proxy.royaleapi.dev:443".to_string(), "www.msftconnecttest.com:80".into()] } else { vec![real.trim_start_matches("http://").to_string()] };
    if !hosts.iter().any(|h| h.to_socket_addrs().is_ok_and(|mut a| a.any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(5)).is_ok()))) {
        return Some(msg!("plan_net"));
    }
    let need = if recording { 2 } else { 1 };
    (free_gb(&data_dir()).is_some_and(|g| g < need)).then(|| msg!("su_space", n = need))
}
pub fn free_gb(dir: &std::path::Path) -> Option<u64> {
    if let Some(t) = fs::read_to_string(dir.join("frei.txt")).ok().filter(|_| cfg!(debug_assertions)) {
        return t.trim().parse().ok(); // tests cannot fill a disk
    }
    let mut free = 0u64;
    // SAFETY: the text and the number live until the call returns
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&windows::core::HSTRING::from(dir), Some(&mut free), None, None) }.ok()?;
    Some(free / 1_000_000_000)
}
/// "24. Dezember" in the chosen language.
fn day_text(day: &str, lang: &str) -> String {
    use windows::{core::HSTRING, Win32::{Foundation::SYSTEMTIME, Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS}}};
    let n: Vec<u16> = day.split('-').filter_map(|p| p.parse().ok()).collect();
    let [y, m, d] = n[..] else { return day.into() };
    let (t, mut b) = (SYSTEMTIME { wYear: y, wMonth: m, wDay: d, ..Default::default() }, [0u16; 80]);
    let how = match lang { "de" => "d. MMMM", "zh" => "M月d日", "es" | "pt" => "d 'de' MMMM", _ => "d MMMM" };
    // SAFETY: all buffers live until the call returns
    let len = unsafe { GetDateFormatEx(&HSTRING::from(lang), ENUM_DATE_FORMATS_FLAGS(0), Some(&t), &HSTRING::from(how), Some(&mut b), None) };
    if len > 1 { String::from_utf16_lossy(&b[..len as usize - 1]) } else { day.into() }
}

fn keep_awake(on: bool) {
    use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    // SAFETY: plain call without pointers
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

// ---------------------------------------------------------------- calls from the window
type R<T> = Result<T, Msg>;

/// Buttons of the setup page.
#[tauri::command(async)]
pub fn setup_do(what: String) -> R<()> {
    let a = app();
    let b = a.bots()[0].clone();
    match what.as_str() {
        "retry" => a.setup.start(b),
        "google" => b.emu.open_google(),
        "supercell" => b.emu.open_game(),
        "show" => b.emu.show_window(),
        "done" => a.setup.confirm(),
        "later" => a.setup.later(),
        "trophies" => a.setup.sign_in(&a.h, b),
        "bios" if !setup::to_bios() => return Err(msg!("su_declined")),
        _ => {}
    }
    Ok(())
}

/// The phone's screen with the next step. `other`: the signed-in account is not the right one.
#[tauri::command(async)]
pub fn setup_look(other: bool) -> Value {
    let a = app();
    let v = a.setup.view();
    look::now(&a.bots()[0].emu, v["step"].as_u64().unwrap_or(0) as usize, other)
}
/// A click on the picture of the phone.
#[tauri::command(async)]
pub fn setup_tap(x: i64, y: i64) {
    app().bots()[0].emu.tap(x, y);
}

#[tauri::command(async)]
pub fn get_state() -> Value {
    app().state()
}

#[tauri::command(async)]
pub fn set_settings(patch: Value) -> R<()> {
    let a = app();
    let (relabel, keys) = (patch.get("lang").is_some(), patch.get("hotkeys").is_some());
    backup::remember(&a.set, || a.set.update_public(patch));
    if keys {
        hotkeys::renew();
    }
    if relabel {
        a.label_tray();
    }
    a.changed();
    sync::nudge();
    if a.set.saved() { Ok(()) } else { Err(msg!("set_unsaved")) }
}

#[tauri::command(async)]
pub fn bot_start(id: String, force: bool) -> R<Msg> {
    let a = app();
    a.bot(&id)?.start(false, force, a.set.i("run_limit"))
}
#[tauri::command(async)]
pub fn bot_stop(id: String, graceful: bool) -> R<Msg> {
    app().bot(&id)?.stop(graceful, true)
}
#[tauri::command(async)]
pub fn bot_pause(id: String, on: bool) -> R<()> {
    let b = app().bot(&id)?;
    if on { b.pause(None, "manual") } else { b.resume(None) }
    Ok(())
}
#[tauri::command(async)]
pub fn stats(id: String, day: Option<String>) -> R<Value> {
    Ok(app().bot(&id)?.stats(day.as_deref()))
}
#[tauri::command(async)]
pub fn match_detail(id: String, mid: String) -> R<Value> {
    Ok(app().bot(&id)?.detail_shown(&mid))
}
#[tauri::command(async)]
pub fn frame(id: String, name: String) -> Option<String> {
    let jpg = matches::frame(&app().bot(&id).ok()?.record_dirs(), &name)?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpg)))
}
#[tauri::command(async)]
pub fn devices(id: String) -> R<Vec<String>> {
    let b = app().bot(&id)?;
    b.emu.settle();
    Ok(b.emu.devices())
}

#[tauri::command(async)]
pub fn account_add() -> String {
    let a = app();
    let mut all = a.set.accounts();
    // a number that was used before has files, and the matches in them belong to somebody else
    let used = ["instances", "recordings", "behalten"].iter().flat_map(|d| fs::read_dir(data_dir().join(d)).into_iter().flatten().flatten()).filter_map(|e| e.file_name().to_str()?.parse::<i64>().ok()).max().unwrap_or(0);
    let top = |k: &str| all.iter().filter_map(|x| x[k].as_i64().or_else(|| x[k].as_str()?.parse().ok())).max().unwrap_or(0) + 1;
    let (id, vm) = (top("id").max(used + 1).to_string(), top("vm_index").min(31));
    all.push(json!({"id": id, "name": "", "vm_index": vm, "adb_serial": "", "tag": ""}));
    backup::remember(&a.set, || a.set.update(json!({ "instances": all })));
    a.sync_accounts();
    id
}
#[tauri::command(async)]
pub fn account_set(id: String, mut patch: Value) -> R<()> {
    let a = app();
    a.bot(&id)?;
    if let Some(t) = patch["tag"].as_str().map(str::to_string) {
        patch["tag"] = json!(if t.trim().is_empty() { String::new() } else { trophies::norm_tag(&t).ok_or(msg!("bad_tag"))? });
    }
    let old = a.set.account(&id);
    backup::remember(&a.set, || a.set.patch_account(&id, &patch));
    let new = a.set.account(&id);
    if ["adb_serial", "vm_index"].iter().any(|k| old[k] != new[k]) {
        a.new_device(&id);
    }
    a.changed();
    Ok(())
}
/// Takes the account off the list; its files stay in the data folder.
#[tauri::command(async)]
pub fn account_remove(id: String) -> R<bool> {
    let a = app();
    if a.bot(&id)?.st().phase != "stopped" {
        return Err(msg!("tag_playing")); // its match would be lost
    }
    let all: Vec<Value> = a.set.accounts().into_iter().filter(|x| x["id"] != id.as_str()).collect();
    if !all.is_empty() {
        backup::remember(&a.set, || a.set.update(json!({ "instances": all })));
        a.sync_accounts();
        return Ok(true);
    }
    Ok(false)
}
/// Copies the tag out of the game.
#[tauri::command(async)]
pub fn fetch_tag(id: String) -> R<()> {
    let a = app();
    let text = a.bot(&id)?.fetch_tag()?;
    let _ = a.h.emit("toast", &text);
    Ok(())
}
#[tauri::command(async)]
pub fn check_player(id: String) -> R<Value> {
    app().bot(&id)?.refresh_player()
}

/// A new code for pairing with "telegram" or "discord".
#[tauri::command(async)]
pub fn link_code(to: String) {
    let a = app();
    if to == "discord" { &a.dc } else { &a.tg }.lock().unwrap().new_code();
    a.changed();
}
#[tauri::command(async)]
pub fn link_forget(to: String) {
    let a = app();
    backup::remember(&a.set, || a.set.update(if to == "discord" { json!({"discord": {"user_id": "", "channel_id": ""}}) } else { json!({"telegram": {"chat_id": ""}}) }));
    a.changed();
}
/// A QR code as one path for an svg, one unit per square.
#[tauri::command]
pub fn qr(text: String) -> Option<Value> {
    let c = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M).ok()?;
    let (n, dark) = (c.width(), c.to_colors());
    let d: String = dark.iter().enumerate().filter(|x| *x.1 == qrcode::Color::Dark).map(|(i, _)| format!("M{} {}h1v1h-1z", i % n, i / n)).collect();
    Some(json!({"n": n, "d": d}))
}

/// The account for the trophies: address, link from the mail, another address.
#[tauri::command(async)]
pub fn key_mail(mail: String, agreed: bool) {
    let a = app();
    a.setup.mail(&a.h, a.bots()[0].clone(), mail, agreed);
}
#[tauri::command(async)]
pub fn key_link(link: String) {
    let a = app();
    a.setup.link(&a.h, a.bots()[0].clone(), link);
}
#[tauri::command(async)]
pub fn key_other() {
    app().setup.other_mail();
}

/// Opens one of these pages in the browser.
#[tauri::command(async)]
pub fn web(page: String) {
    let url = match page.as_str() {
        "terms" => "https://supercell.com/en/terms-of-service/",
        "privacy" => "https://supercell.com/en/privacy-policy/",
        "botfather" => "https://t.me/BotFather",
        "discord" => "https://discord.com/developers/applications",
        "telegram_pair" => &app().tg.lock().unwrap().url(),
        "discord_pair" => &app().dc.lock().unwrap().url(),
        _ => return,
    };
    let _ = std::process::Command::new(guard::system("rundll32.exe")).args(["url.dll,FileProtocolHandler", url]).spawn();
}
#[tauri::command(async)]
pub fn set_autostart(on: bool) {
    let a = app();
    let l = a.h.autolaunch();
    let _ = if on { l.enable() } else { l.disable() };
    a.changed();
}

/// Opens one of the app's own folders in Explorer; csv writes the match list first.
#[tauri::command(async)]
pub fn open(what: String, id: String) -> R<()> {
    let b = app().bot(&id)?;
    let p = match what.as_str() {
        "logs" => data_dir().join("logs"),
        "recordings" => b.record_dir(),
        "csv" => {
            let rows = b.rows();
            if rows.is_empty() {
                return Err(msg!("no_matches"));
            }
            let d = data_dir().join("export");
            let _ = fs::create_dir_all(&d);
            fs::write(d.join(format!("orange-{}-{}.csv", b.id, matches::today())), matches::csv(&rows, &app().lang())).map_err(|_| msg!("not_saved"))?;
            d
        }
        _ => return Ok(()),
    };
    let _ = fs::create_dir_all(&p);
    explorer(&format!("\"{}\"", p.display()));
    Ok(())
}
/// Tests that run side by side leave the desktop alone.
fn explorer(what: &str) {
    use std::os::windows::process::CommandExt;
    if !(cfg!(debug_assertions) && std::env::var_os("ORANGE_MANY").is_some()) {
        let _ = std::process::Command::new(guard::windows().join("explorer.exe")).raw_arg(what).spawn();
    }
}

/// Puts the right deck into the game.
#[tauri::command(async)]
pub fn deck_fix(id: String) -> R<()> {
    app().bot(&id)?.deck_fix()
}
#[tauri::command(async)]
pub fn stop_after(id: String, n: i64, then: String) -> R<Msg> {
    app().bot(&id)?.stop_after(n.clamp(-1, 1000), &then)
}
/// The computer stays on after all.
#[tauri::command(async)]
pub fn stay_on() {
    *app().off_at.lock().unwrap() = None;
    app().changed();
}
#[tauri::command(async)]
pub fn plan_check() {
    app().check_plan(false);
}
/// What has happened since the window was last in front; only after half an hour.
#[tauri::command(async)]
pub fn away(id: String) -> R<Option<Value>> {
    let a = app();
    let b = a.bot(&id)?;
    let since = { let s = a.seen.lock().unwrap(); if now() - s.0 >= AWAY { Some(s.0) } else { s.1 } };
    let new = since.filter(|t| a.looked.lock().unwrap().get(&id).is_none_or(|l| t > l));
    Ok(new.and_then(|t| b.away(t)))
}
#[tauri::command(async)]
pub fn away_seen(id: String) -> R<()> {
    let a = app();
    a.bot(&id)?;
    a.looked.lock().unwrap().insert(id, now());
    Ok(())
}
/// Takes back the last change of the settings and says what it was.
#[tauri::command(async)]
pub fn undo() -> Option<Msg> {
    let a = app();
    let text = backup::undo(&a.set, &|m| a.tr(m))?;
    a.settings_replaced();
    Some(text)
}
#[tauri::command(async)]
pub fn backup_save() -> R<bool> {
    let a = app();
    let Some(p) = backup::ask(&a.h, true) else { return Ok(false) };
    let text = serde_json::to_string_pretty(&backup::export(&a.set)).unwrap_or_default();
    fs::write(p, text).map(|_| true).map_err(|_| msg!("not_saved"))
}
/// What was read from the chosen file waits here, so the page never names a file.
static CHOSEN: Mutex<Option<Value>> = Mutex::new(None);
#[tauri::command(async)]
pub fn backup_look() -> R<Option<Value>> {
    let a = app();
    let Some(p) = backup::ask(&a.h, false) else { return Ok(None) };
    let new = backup::import(&p, &a.set)?;
    let lines = backup::changes(&a.set, &new, &|m| a.tr(m));
    *CHOSEN.lock().unwrap() = Some(new);
    Ok(Some(json!({ "lines": lines })))
}
#[tauri::command(async)]
pub fn backup_use() -> R<()> {
    let a = app();
    let new = CHOSEN.lock().unwrap().clone().ok_or(msg!("bk_bad"))?;
    let stays = |id: &str| new["instances"].as_array().is_none_or(|l| l.iter().any(|x| x["id"] == id));
    if a.bots().iter().any(|b| b.st().phase != "stopped" && !stays(&b.id)) {
        return Err(msg!("tag_playing")); // the file knows nothing of an account that plays right now
    }
    backup::remember(&a.set, || a.set.update(new));
    a.settings_replaced();
    Ok(())
}
/// Makes a film of a recorded match and shows it in its folder.
#[tauri::command(async)]
pub fn match_video(id: String, key: String) -> R<bool> {
    let p = app().bot(&id)?.video(&key)?;
    explorer(&format!("/select,\"{}\"", p.display()));
    Ok(true)
}

/// Windows can make all text larger; then the page needs a larger window to keep its layout. This is that factor.
static ZOOM: Mutex<f64> = Mutex::new(1.0);
const MINI: (f64, f64) = (400.0, 176.0);

/// Size and smallest size of the window (without the screen's scale) for that factor, but never larger than the free part of the screen.
fn window_size(zoom: f64, free: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let f = |w: f64, h: f64| ((w * zoom).min(free.0 * 0.96).round(), (h * zoom).min(free.1 * 0.96).round());
    (f(1200.0, 800.0), f(920.0, 640.0))
}
fn free_area(w: &tauri::WebviewWindow) -> Option<(tauri::PhysicalRect<i32, u32>, f64)> {
    w.current_monitor().ok()?.map(|m| (*m.work_area(), m.scale_factor()))
}
fn sizes(w: &tauri::WebviewWindow) -> ((f64, f64), (f64, f64)) {
    let free = free_area(w).map_or((1920.0, 1040.0), |(a, f)| (a.size.width as f64 / f, a.size.height as f64 / f));
    window_size(*ZOOM.lock().unwrap(), free)
}

/// The page is drawn: gives the window its size and says whether it stays in the tray (started with Windows).
#[tauri::command]
pub fn ready(w: tauri::WebviewWindow, ratio: f64) -> bool {
    use tauri::LogicalSize;
    update::drawn();
    *ZOOM.lock().unwrap() = (ratio / w.scale_factor().unwrap_or(1.0)).clamp(1.0, 2.25);
    if !w.is_visible().unwrap_or(false) {
        let (size, min) = sizes(&w);
        let _ = w.set_min_size(Some(LogicalSize::new(min.0, min.1)));
        let _ = w.set_size(LogicalSize::new(size.0, size.1));
        let _ = w.center();
    } else {
        mini(w, false); // the page was loaded again while the small view was open
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    if let Some(day) = app().set.repaired.as_ref().filter(|_| !SAID.swap(true, SeqCst)) {
        let a = app();
        let text = if day.is_empty() { msg!("bk_lost") } else { msg!("bk_repaired", day = day_text(day, &a.lang())) };
        log("app", &text.tr("de"));
        // the page has to listen first
        thread::spawn(move || { thread::sleep(Duration::from_secs(2)); let _ = a.h.emit("toast", &text); a.toast_windows(&a.tr(&text)); });
    }
    let hidden = std::env::args().any(|a| a == "--minimized");
    if hidden {
        app().drawn(false);
    }
    hidden
}

/// Where the small view was put, as long as it is open.
static SMALL: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// The window was moved; only the place of the small view is kept.
pub fn moved(p: &tauri::PhysicalPosition<i32>) {
    if let Ok(mut s) = SMALL.try_lock() {
        if s.is_some() && p.x > -30000 { // minimized windows lie at -32000
            *s = Some((p.x, p.y));
        }
    }
}
fn keep_place() {
    if let Some((x, y)) = SMALL.lock().unwrap().take() {
        app().set.update(json!({"mini_at": [x, y]}));
    }
}
/// The place from last time, if it still lies on a screen.
fn old_place(w: &tauri::WebviewWindow, size: (i32, i32)) -> Option<tauri::PhysicalPosition<i32>> {
    let at = app().set.get("mini_at");
    let (x, y) = (at[0].as_i64()? as i32, at[1].as_i64()? as i32);
    w.available_monitors().ok()?.iter().any(|m| { let a = m.work_area(); fits((x, y), size, (a.position.x, a.position.y, a.size.width as i32, a.size.height as i32)) }).then_some(tauri::PhysicalPosition::new(x, y))
}
fn fits(p: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32)) -> bool {
    p.0 >= area.0 && p.1 >= area.1 && p.0 + size.0 <= area.0 + area.2 && p.1 + size.1 <= area.1 + area.3
}

/// The small view: a little window that stays above the emulator. The big one comes back exactly as it was.
#[tauri::command]
pub fn mini(w: tauri::WebviewWindow, on: bool) {
    use tauri::{LogicalSize, PhysicalPosition, PhysicalSize};
    static BIG: Mutex<Option<(PhysicalPosition<i32>, PhysicalSize<u32>, bool)>> = Mutex::new(None);
    let mut big = BIG.lock().unwrap();
    if on {
        if big.is_some() {
            return;
        }
        let max = w.is_maximized().unwrap_or(false);
        if max {
            let _ = w.unmaximize();
        }
        let (Ok(p), Ok(s)) = (w.outer_position(), w.inner_size()) else { return };
        *big = Some((p, s, max));
        let z = *ZOOM.lock().unwrap();
        let _ = w.set_min_size(None::<LogicalSize<f64>>);
        let _ = w.set_size(LogicalSize::new(MINI.0 * z, MINI.1 * z));
        let _ = w.set_resizable(false);
        let _ = w.set_always_on_top(true);
        if let Some((a, f)) = free_area(&w) {
            let p = old_place(&w, ((MINI.0 * z * f) as i32, (MINI.1 * z * f) as i32)).unwrap_or(PhysicalPosition::new(a.position.x + a.size.width as i32 - ((MINI.0 * z + 24.0) * f) as i32, a.position.y + (24.0 * f) as i32));
            let _ = w.set_position(p);
            *SMALL.lock().unwrap() = Some((p.x, p.y));
        }
    } else if let Some((p, s, max)) = big.take() {
        keep_place();
        let min = sizes(&w).1;
        let _ = w.set_always_on_top(false);
        let _ = w.set_resizable(true);
        let _ = w.set_size(s);
        let _ = w.set_min_size(Some(LogicalSize::new(min.0, min.1)));
        let _ = w.set_position(p);
        if max {
            let _ = w.maximize();
        }
    }
}

pub fn show(h: &AppHandle) {
    if let Some(w) = h.get_webview_window("main") {
        if let Some(a) = APP.get() {
            a.drawn(true); // first the page, so that the window never shows an old one
        }
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_night_holds_back_what_can_wait() {
        for k in ["fin_time", "stop_streak", "why_unknown", "stays_on"] { assert!(!needs_help(&msg!(k)), "{k}"); }
        for k in ["gave_up", "no_emulator", "new_version", "plan_bad", "odd", "deck_other", "pause_hot"] { assert!(needs_help(&msg!(k)), "{k}"); }
    }
    #[test]
    fn small_helpers() {
        assert_eq!((day_text("2026-12-24", "de"), day_text("2026-12-24", "en"), day_text("2026-12-24", "zh")), ("24. Dezember".into(), "24 December".into(), "12月24日".into()));
        assert!(free_gb(&data_dir()).is_some_and(|g| g > 0) && idle() >= 0.0);
        let screen = (0, 0, 1920, 1040);
        assert!(fits((1500, 20), (400, 176), screen) && !fits((1600, 20), (400, 176), screen) && !fits((-10, 20), (400, 176), screen));
    }

    #[test]
    fn the_window_grows_with_the_text_but_fits_the_screen() {
        assert_eq!(window_size(1.0, (1920.0, 1040.0)), ((1200.0, 800.0), (920.0, 640.0)));
        assert_eq!(window_size(1.12, (2752.0, 1112.0)), ((1344.0, 896.0), (1030.0, 717.0)));
        assert_eq!(window_size(2.0, (1366.0, 728.0)), ((1311.0, 699.0), (1311.0, 699.0)));
    }
}
