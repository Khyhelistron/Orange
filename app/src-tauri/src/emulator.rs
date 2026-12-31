//! MuMu Player and adb: find it, start it, connect, keep the screen the size the bot was calibrated on.
use crate::{
    guard, msg,
    store::{data_dir, log, now, write, Msg, Settings},
};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
    thread::sleep,
    time::{Duration, Instant},
};

pub const GAME: &str = "com.supercell.clashroyale";
pub const NO_WINDOW: u32 = 0x0800_0000;
const SCREEN: &str = "1080x2340"; // the bot's taps and image crops assume this size
const DPI: &str = "440";

/// Run a program without a console window; None when it cannot start or takes too long.
pub fn run(exe: &Path, args: &[&str], secs: u64) -> Option<(bool, Vec<u8>)> {
    let mut c = Command::new(exe).args(args).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = c.stdout.take()?;
    let (to, from) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut b = [0u8; 1 << 16];
        while let Ok(n @ 1..) = out.read(&mut b) {
            if to.send(b[..n].to_vec()).is_err() {
                return;
            }
        }
    });
    // the pipe ends with the program, unless one it has started lives on and holds it: then what came within two seconds counts
    let all = || { let (mut v, last) = (Vec::new(), Instant::now() + Duration::from_secs(2)); while let Ok(b) = from.recv_timeout(last.saturating_duration_since(Instant::now())) { v.extend(b); } v };
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        match c.try_wait() {
            Ok(Some(st)) => return Some((st.success(), all())),
            Ok(None) if Instant::now() < end => sleep(Duration::from_millis(15)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return None;
            }
        }
    }
}

/// A chosen device that is not an emulator on this computer.
fn is_phone(serial: &str) -> bool {
    !serial.is_empty() && !["127.0.0.1:", "localhost:", "emulator-"].iter().any(|p| serial.starts_with(p))
}

#[derive(Default, Clone)]
struct Tools {
    root: Option<PathBuf>,
    manager: Option<PathBuf>,
    adb: Option<PathBuf>,
    serial: String,
    odd_mumu: Option<PathBuf>, // there, but nobody vouches for it
    odd_adb: Option<PathBuf>,
}

/// How the user is asked; Orange sets it when the window is there.
pub static ASK: OnceLock<fn(&Msg) -> bool> = OnceLock::new();

/// Programs without a known maker that the user allowed, each with the fingerprint of the file: a changed one is asked about again.
struct Allowed(PathBuf);
impl Allowed {
    fn all(&self) -> Value {
        fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or(json!({}))
    }
    fn has(&self, p: &Path) -> bool {
        self.all()[p.to_string_lossy().as_ref()].as_str().is_some_and(|f| guard::print(p).as_deref() == Some(f))
    }
    fn add(&self, p: &Path) {
        let mut a = self.all();
        a[p.to_string_lossy().as_ref()] = json!(guard::print(p));
        let _ = write(&self.0, a.to_string().as_bytes());
    }
}

pub struct Emulator {
    set: Arc<Settings>,
    id: String,
    t: Mutex<Tools>,
    allowed: OnceLock<PathBuf>,
}
/// By account: the device it is connected to. Without one that was chosen, two accounts would otherwise tap on the same phone.
static HELD: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
fn hold(id: &str, serial: &str) {
    let mut h = HELD.lock().unwrap();
    h.retain(|x| x.0 != id);
    if !serial.is_empty() {
        h.push((id.into(), serial.into()));
    }
}
impl Drop for Emulator {
    fn drop(&mut self) {
        // the one that follows it for the same account may already hold another
        let serial = self.serial();
        HELD.lock().unwrap().retain(|x| x.0 != self.id || x.1 != serial);
    }
}
/// Where Google's own installer puts adb.
fn usual_adb() -> Vec<PathBuf> {
    let v = [("LOCALAPPDATA", r"Android\Sdk"), ("ProgramFiles", r"Android\android-sdk"), ("ProgramFiles(x86)", r"Android\android-sdk")];
    v.iter().filter_map(|(k, d)| Some(PathBuf::from(std::env::var_os(k)?).join(d).join(r"platform-tools\adb.exe"))).filter(|p| p.is_file()).collect()
}
fn adb_in_path() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join("adb.exe")).find(|p| p.is_absolute() && p.is_file())
}

fn first_of(root: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|n| root.join(n)).find(|p| p.exists())
}

fn uninstall_entries() -> Vec<PathBuf> {
    use winreg::{enums::*, RegKey};
    let mut v = Vec::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for base in [r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"] {
            let Ok(k) = RegKey::predef(hive).open_subkey(base) else { continue };
            for sub in k.enum_keys().flatten().filter_map(|n| k.open_subkey(n).ok()) {
                if !sub.get_value::<String, _>("DisplayName").unwrap_or_default().to_lowercase().contains("mumu") {
                    continue;
                }
                for f in ["InstallLocation", "UninstallString", "DisplayIcon"] {
                    let p = PathBuf::from(sub.get_value::<String, _>(f).unwrap_or_default().trim_matches('"'));
                    v.push(if p.is_dir() { p } else { p.parent().map(Path::to_path_buf).unwrap_or_default() });
                }
            }
        }
    }
    v
}

impl Emulator {
    pub fn new(set: Arc<Settings>, id: &str) -> Self {
        let e = Emulator { set, id: id.into(), t: Mutex::default(), allowed: OnceLock::new() };
        e.detect();
        e
    }

    fn allowed(&self) -> Allowed {
        Allowed(self.allowed.get_or_init(|| data_dir().join("programme.json")).clone())
    }
    /// Finds MuMu and adb. Never waits for the user: what nobody vouches for is only noted, see `settle`.
    pub fn detect(&self) -> bool {
        let mut roots = vec![PathBuf::from(self.set.s("emulator_dir"))];
        roots.extend(uninstall_entries());
        for pf in ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(PathBuf::from) {
            roots.extend(fs::read_dir(pf.join("Netease")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains("MuMu")));
        }
        // tests bring a stand-in, so that they never touch the real one
        if let Some(r) = std::env::var_os("ORANGE_MUMU_ROOT").filter(|_| cfg!(debug_assertions)) {
            roots = vec![PathBuf::from(r)];
        }
        let own_adb = Some(PathBuf::from(self.set.s("adb"))).filter(|p| p.is_file());
        let found: Vec<(PathBuf, PathBuf)> = roots.iter().filter(|r| !r.as_os_str().is_empty()).flat_map(|r| [Some(r.as_path()), r.parent()]).flatten()
            .filter_map(|r| Some((r.to_path_buf(), first_of(r, &[r"nx_main\MuMuManager.exe", r"shell\MuMuManager.exe", r"nx_main\mumu-cli.exe"])?))).collect();
        let mumu = found.iter().find(|(_, m)| self.vouched(m)).cloned();
        // adb only from places that are known; one that merely stands in the PATH is used when the user says so
        let mut places: Vec<PathBuf> = mumu.iter().filter_map(|(r, _)| first_of(r, &[r"nx_main\adb.exe", r"shell\adb.exe", r"vmonitor\bin\adb_server.exe"])).collect();
        places.extend(usual_adb());
        let adb = own_adb.or_else(|| places.iter().find(|p| self.vouched(p)).cloned());
        let other = if adb.is_none() { places.into_iter().next().or_else(adb_in_path) } else { None };
        let (adb, odd_adb) = match other {
            Some(p) if self.allowed().has(&p) => (Some(p), None),
            p => (adb, p),
        };
        let mut t = self.t.lock().unwrap();
        (t.adb, t.odd_adb) = (adb, odd_adb);
        t.odd_mumu = if mumu.is_some() { None } else { found.into_iter().next().map(|f| f.1) };
        (t.root, t.manager) = mumu.unzip();
        t.manager.is_some()
    }
    /// MuMu comes from NetEase and adb from Google; MuMu brings an adb of its own. The folder says nothing: MuMu lets every user write to its own.
    fn vouched(&self, p: &Path) -> bool {
        // the stand-ins of the tests are not signed; ORANGE_STRICT treats them like anything else
        let stand_in = crate::setup::testing() && !(cfg!(debug_assertions) && std::env::var_os("ORANGE_STRICT").is_some());
        stand_in || guard::signed_by(p, &["netease", "google"]) || self.allowed().has(p)
    }
    /// Like `detect`, but asks the user about a program that nobody vouches for. Waits for the answer, so never on the thread of the window.
    pub fn settle(&self) -> bool {
        match ASK.get() {
            Some(ask) => self.settle_with(ask),
            None => self.detect(),
        }
    }
    fn settle_with(&self, ask: &dyn Fn(&Msg) -> bool) -> bool {
        // a no holds until Orange is started again; and there is only one question at a time
        static NO: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
        let mut no = NO.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let ok = self.detect();
            let t = self.t.lock().unwrap().clone();
            // whoever plays on a phone does not need MuMu
            let next = t.odd_mumu.filter(|_| !self.has_own_device()).into_iter().chain(t.odd_adb).find(|p| !no.contains(p));
            let Some(p) = next else { return ok };
            if !self.allow(&p, ask) {
                no.push(p);
            }
        }
    }
    fn allow(&self, p: &Path, ask: &dyn Fn(&Msg) -> bool) -> bool {
        let yes = ask(&msg!("tool_ask", path = p.to_string_lossy()));
        if yes {
            self.allowed().add(p);
        }
        yes && self.allowed().has(p)
    }

    pub fn installed(&self) -> bool {
        self.t.lock().unwrap().manager.is_some()
    }
    pub fn serial(&self) -> String {
        self.t.lock().unwrap().serial.clone()
    }
    pub fn adb_dir(&self) -> Option<PathBuf> {
        self.t.lock().unwrap().adb.as_ref()?.parent().map(Path::to_path_buf)
    }
    fn acc(&self, k: &str) -> Value {
        self.set.account(&self.id)[k].clone()
    }
    fn vm(&self) -> String {
        self.acc("vm_index").as_i64().unwrap_or(0).to_string()
    }

    // ------------------------------------------------------------ MuMu
    fn mgr(&self, args: &[&str]) -> Option<String> {
        let m = self.t.lock().unwrap().manager.clone()?;
        run(&m, args, 60).filter(|(ok, _)| *ok).map(|(_, o)| String::from_utf8_lossy(&o).into_owned())
    }

    fn info(&self) -> Value {
        let vm = self.vm();
        let out = self.mgr(&["info", "-v", &vm]).unwrap_or_default();
        let v: Value = out.find('{').zip(out.rfind('}')).and_then(|(a, b)| serde_json::from_str(out.get(a..=b)?).ok()).unwrap_or(Value::Null);
        v.get(&vm).cloned().unwrap_or(v)
    }

    /// `go` turns false when the user stops while Android is still starting.
    fn launch(&self, go: &dyn Fn() -> bool) -> bool {
        let i = self.info();
        if !(i["is_android_started"] == true && i["player_state"] == "start_finished") {
            if !go() {
                return false;
            }
            log("emulator", "Android startet");
            self.mgr(&["control", "-v", &self.vm(), "launch"]);
        }
        let end = now() + 240.0;
        while go() && now() < end {
            if self.info()["is_android_started"] == true {
                return true;
            }
            sleep(Duration::from_secs(3));
        }
        false
    }

    /// MuMu is only started and restarted when the bot really plays in it, not when a phone is chosen.
    pub fn plays_in_mumu(&self) -> bool {
        self.installed() && !is_phone(self.acc("adb_serial").as_str().unwrap_or(""))
    }

    pub fn restart_instance(&self, go: &dyn Fn() -> bool) -> bool {
        self.mgr(&["control", "-v", &self.vm(), "shutdown"]);
        sleep(Duration::from_secs(8));
        self.t.lock().unwrap().serial.clear();
        self.launch(go) && self.connect()
    }

    // ------------------------------------------------------------ adb
    fn adb_raw(&self, serial: &str, args: &[&str], secs: u64) -> Option<(bool, Vec<u8>)> {
        let exe = self.t.lock().unwrap().adb.clone()?;
        let mut a = if serial.is_empty() { vec![] } else { vec!["-s", serial] };
        a.extend(args);
        run(&exe, &a, secs)
    }
    pub fn adb(&self, args: &[&str], secs: u64) -> Option<String> {
        let s = self.serial();
        self.adb_raw(&s, args, secs).filter(|(ok, _)| *ok).map(|(_, o)| String::from_utf8_lossy(&o).into_owned())
    }

    fn alive(&self, serial: &str) -> bool {
        if serial.contains(':') {
            self.adb_raw("", &["connect", serial], 10);
        }
        self.answers(serial)
    }
    fn answers(&self, serial: &str) -> bool {
        !serial.is_empty() && self.adb_raw(serial, &["get-state"], 8).is_some_and(|(ok, o)| ok && String::from_utf8_lossy(&o).contains("device"))
    }
    pub fn online(&self) -> bool {
        self.answers(&self.serial())
    }

    pub fn devices(&self) -> Vec<String> {
        let out = self.adb_raw("", &["devices"], 8).map(|(_, o)| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default();
        out.lines().skip(1).filter(|l| l.trim_end().ends_with("device")).filter_map(|l| l.split_whitespace().next().map(str::to_string)).collect()
    }

    pub fn connect(&self) -> bool {
        let fixed = self.acc("adb_serial").as_str().unwrap_or("").to_string();
        let guess = if !fixed.is_empty() {
            fixed.clone()
        } else if self.installed() {
            let i = self.info();
            match i["adb_port"].as_i64() {
                Some(p) => format!("{}:{p}", i["adb_host_ip"].as_str().unwrap_or("127.0.0.1")),
                None => format!("127.0.0.1:{}", 16384 + 32 * self.vm().parse::<i64>().unwrap_or(0)),
            }
        } else {
            String::new()
        };
        let mut found = self.alive(&guess).then_some(guess);
        if found.is_none() && fixed.is_empty() {
            // a phone or another emulator adb already knows, unless a different account owns it
            let mut taken: Vec<String> = self.set.accounts().iter().filter(|a| a["id"] != self.id.as_str()).filter_map(|a| a["adb_serial"].as_str().map(str::to_string)).collect();
            taken.extend(HELD.lock().unwrap().iter().filter(|h| h.0 != self.id).map(|h| h.1.clone()));
            found = self.devices().into_iter().find(|d| !taken.contains(d));
        }
        let ok = found.is_some();
        hold(&self.id, found.as_deref().unwrap_or(""));
        self.t.lock().unwrap().serial = found.unwrap_or_default();
        ok
    }

    /// The address it is connected to, else the chosen one: after a failed try and after a start of Orange there is no other.
    fn wifi(&self) -> String {
        Some(self.serial()).filter(|s| !s.is_empty()).unwrap_or_else(|| self.acc("adb_serial").as_str().unwrap_or("").into())
    }
    /// Phone over Wi-Fi: same address again, or its new port at the same IP.
    pub fn reconnect(&self) -> bool {
        let old = self.wifi();
        let Some((ip, _)) = old.rsplit_once(':') else { return false };
        let found = |s: &str| { hold(&self.id, s); self.t.lock().unwrap().serial = s.to_string(); true };
        if self.alive(&old) {
            return found(&old);
        }
        let out = self.adb_raw("", &["mdns", "services"], 8).map(|(_, o)| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default();
        for m in Regex::new(r"(\d+\.\d+\.\d+\.\d+):\d+").unwrap().captures_iter(&out) {
            if &m[1] == ip && m[0] != old && self.alive(&m[0]) {
                if self.acc("adb_serial") == old.as_str() {
                    self.set.patch_account(&self.id, &json!({"adb_serial": &m[0]}));
                }
                return found(&m[0]);
            }
        }
        false
    }

    /// Start the emulator if there is one, connect, set the screen size.
    pub fn ensure_ready(&self, go: &dyn Fn() -> bool) -> bool {
        self.settle();
        if self.online() {
            self.force_screen();
            return true;
        }
        // MuMu may be there as well; what counts is whether the bot plays in it
        if self.wifi().contains(':') && !self.plays_in_mumu() {
            let ok = self.reconnect() || go() && self.reconnect();
            if ok {
                self.force_screen();
            }
            return ok;
        }
        let mut ok = false;
        if self.plays_in_mumu() {
            ok = !self.acc("adb_serial").as_str().unwrap_or("").is_empty() && self.connect();
            if !ok && !self.launch(go) {
                return false;
            }
        }
        // on a busy computer the first answer can take longer than we wait for it
        for _ in 0..4 {
            ok = ok || go() && self.connect();
        }
        if ok {
            self.force_screen();
        }
        ok
    }

    pub fn screen_ok(&self) -> bool {
        self.adb(&["shell", "wm", "size"], 8).is_none_or(|o| o.rsplit("Override size:").next().unwrap_or("").contains(SCREEN))
    }
    pub fn force_screen(&self) {
        if !self.screen_ok() {
            self.adb(&["shell", "wm", "size", SCREEN], 20);
            self.adb(&["shell", "wm", "density", DPI], 20);
        }
        self.adb(&["shell", "settings", "put", "system", "accelerometer_rotation", "0"], 20);
        self.adb(&["shell", "settings", "put", "system", "user_rotation", "0"], 20);
    }

    pub fn game_version(&self) -> String {
        let out = self.adb(&["shell", "dumpsys", "package", GAME], 20).unwrap_or_default();
        out.split("versionName=").nth(1).and_then(|s| s.split_whitespace().next()).unwrap_or("").to_string()
    }
    pub fn restart_game(&self) {
        self.adb(&["shell", "am", "force-stop", GAME], 20);
        sleep(Duration::from_secs(2));
        self.adb(&["shell", "monkey", "-p", GAME, "-c", "android.intent.category.LAUNCHER", "1"], 20);
    }
    /// App in front; None when it cannot be read.
    pub fn focus(&self) -> Option<String> {
        let out = self.adb(&["shell", "dumpsys", "window", "displays"], 8)?;
        Regex::new(r"mCurrentFocus=Window\{\S+ \S+ ([^}\s]+)\}").unwrap().captures(&out).map(|c| c[1].to_string())
    }
    pub fn screenshot(&self) -> Option<Vec<u8>> {
        if self.serial().is_empty() && !self.connect() {
            return None;
        }
        let s = self.serial();
        self.adb_raw(&s, &["exec-out", "screencap", "-p"], 20).filter(|(ok, o)| *ok && o.starts_with(b"\x89PNG")).map(|(_, o)| o)
    }

    // ------------------------------------------------------------ first start
    /// A phone, or another emulator, was chosen for this account: then MuMu is not needed.
    pub fn has_own_device(&self) -> bool {
        !self.acc("adb_serial").as_str().unwrap_or("").is_empty()
    }
    /// Phone-shaped screen. MuMu takes these settings only while Android is off; a running one is resized over adb instead.
    pub fn configure(&self) {
        let vm = self.vm();
        if self.info()["is_android_started"] == true {
            return;
        }
        let (w, h) = SCREEN.split_once('x').unwrap();
        for (k, v) in [("resolution_mode", "custom"), ("resolution_width.custom", w), ("resolution_height.custom", h), ("resolution_dpi.custom", DPI)] {
            self.mgr(&["setting", "-v", &vm, "-k", k, "-val", v]);
        }
    }
    pub fn show_window(&self) {
        self.mgr(&["control", "-v", &self.vm(), "show_window"]);
    }
    pub fn has_google(&self) -> bool {
        self.adb(&["shell", "dumpsys", "account"], 10).is_some_and(|o| o.contains("type=com.google}"))
    }
    pub fn open_google(&self) {
        self.show_window();
        self.adb(&["shell", "am", "start", "-a", "android.settings.ADD_ACCOUNT_SETTINGS", "--esa", "account_types", "com.google"], 20);
    }
    pub fn has_game(&self) -> bool {
        self.adb(&["shell", "pm", "list", "packages", GAME], 15).is_some_and(|o| o.lines().any(|l| l.trim() == format!("package:{GAME}")))
    }
    pub fn open_store(&self) {
        self.adb(&["shell", "am", "start", "-a", "android.intent.action.VIEW", "-d", &format!("market://details?id={GAME}")], 20);
    }
    pub fn open_game(&self) {
        self.show_window();
        self.adb(&["shell", "monkey", "-p", GAME, "-c", "android.intent.category.LAUNCHER", "1"], 20);
    }
    /// The elements on the screen as Android describes them.
    pub fn page(&self) -> Option<String> {
        self.adb(&["exec-out", "uiautomator", "dump", "/dev/tty"], 20)
    }
    pub fn tap(&self, x: i64, y: i64) {
        self.adb(&["shell", "input", "tap", &x.to_string(), &y.to_string()], 10);
    }
    /// On the game's page in the Play Store: presses "Install" or reads how far the download is. None on any other page.
    pub fn store_step(&self) -> Option<f64> {
        if !self.focus()?.starts_with("com.android.vending") {
            return None;
        }
        let page = self.page()?;
        let (button, frac) = read_store(&page)?;
        if let Some((x, y)) = button {
            self.tap(x, y);
        }
        Some(frac)
    }

    /// Battery and heat of a real phone.
    pub fn power(&self) -> Option<Power> {
        let out = self.adb(&["shell", "dumpsys", "battery"], 8)?;
        let get = |k: &str| out.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix(':').map(|v| v.trim().to_string()));
        let th = self.adb(&["shell", "dumpsys", "thermalservice"], 8).unwrap_or_default();
        Some(Power {
            level: get("level")?.parse().ok()?,
            temp: get("temperature").and_then(|t| t.parse::<f64>().ok()).map(|t| t / 10.0).unwrap_or(0.0),
            charging: ["AC powered", "USB powered", "Wireless powered"].iter().any(|k| get(k).as_deref() == Some("true")),
            thermal: th.split("Thermal Status:").nth(1).and_then(|s| s.split_whitespace().next()?.parse().ok()).unwrap_or(0),
        })
    }

    pub fn status(&self) -> Value {
        let t = self.t.lock().unwrap().clone();
        json!({"mumu": t.root.is_some(), "adb": t.adb.is_some(), "serial": t.serial})
    }
}

pub struct Power {
    pub level: i64,
    pub temp: f64,
    pub charging: bool,
    pub thermal: i64,
}

/// Middle of the install button and the share already loaded, from the screen's description. None when it is not the game's page.
fn read_store(page: &str) -> Option<(Option<(i64, i64)>, f64)> {
    const INSTALL: [&str; 8] = ["Installieren", "Install", "Installer", "Instalar", "Installa", "Установить", "安装", "Instalează"];
    if !page.contains("Clash Royale") {
        return None;
    }
    let node = Regex::new(r#"<node [^>]*?text="([^"]*)"[^>]*?content-desc="([^"]*)"[^>]*?bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]""#).unwrap();
    let button = node.captures_iter(page).find(|c| INSTALL.contains(&c[1].trim()) || INSTALL.contains(&c[2].trim())).map(|c| {
        let n = |i: usize| c[i].parse::<i64>().unwrap_or(0);
        ((n(3) + n(5)) / 2, (n(4) + n(6)) / 2)
    });
    let frac = Regex::new(r"(\d{1,3})\s?%").unwrap().captures(page).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(0.0);
    Some((button, (frac / 100.0).min(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shop_page_is_read() {
        let n = |t: &str, d: &str| format!(r#"<node index="0" text="{t}" class="a" content-desc="{d}" clickable="true" bounds="[100,600][980,700]" />"#);
        assert_eq!(read_store(&(n("Clash Royale", "") + &n("", "Installieren"))), Some((Some((540, 650)), 0.0)));
        assert_eq!(read_store(&(n("Clash Royale", "") + &n("43 % von 512 MB", ""))), Some((None, 0.43)));
        assert_eq!(read_store(&(n("Anmelden", "") + &n("Install", ""))), None);
    }

    #[test]
    fn phones_and_emulators_are_told_apart() {
        for phone in ["TESTGERAET", "R58N12ABCDE", "192.168.178.20:5555", "adb-R58N._adb-tls-connect._tcp"] {
            assert!(is_phone(phone), "{phone}");
        }
        for local in ["", "127.0.0.1:16384", "localhost:5555", "emulator-5554"] {
            assert!(!is_phone(local), "{local}");
        }
    }

    /// A program that nobody signed is used only after a yes, and only as long as it stays the same file.
    #[test]
    fn unknown_programs_need_a_yes() {
        let d = std::env::temp_dir().join(format!("orange-tools-{}", std::process::id()));
        let exe = d.join(r"nx_main\MuMuManager.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "eins").unwrap();
        let new = || {
            let set = Arc::new(Settings::load(d.join("gibt-es-nicht.json")));
            set.update(json!({"adb": exe.to_string_lossy()})); // no question about adb here
            Emulator { set, id: "1".into(), t: Mutex::default(), allowed: OnceLock::from(d.join("programme.json")) }
        };
        let (e, asked) = (new(), std::cell::RefCell::new(vec![]));
        let asks = |yes: bool| { let asked = &asked; move |m: &Msg| { asked.borrow_mut().push(m.a["path"].as_str().unwrap().to_string()); yes } };
        let check = |e: &Emulator| (e.vouched(&exe), asked.borrow().len());
        assert_eq!(check(&e), (false, 0));
        *e.t.lock().unwrap() = Tools::default();
        assert!(e.allow(&exe, &asks(true)) && check(&e) == (true, 1) && asked.borrow()[0].ends_with("MuMuManager.exe"));
        assert_eq!(check(&new()), (true, 1)); // also after a restart
        fs::write(&exe, "zwei").unwrap();
        assert_eq!(check(&e), (false, 1));
        assert!(!e.allow(&exe, &asks(false)) && check(&e) == (false, 2));
        fs::remove_dir_all(d).unwrap();
    }

    /// MuMu's manager and adb start programs that go on running and may hold on to the pipe: the answer comes all the same.
    #[test]
    fn a_program_left_running_holds_nobody_up() {
        let t = Instant::now();
        let (ok, out) = run(Path::new(r"C:\Windows\System32\cmd.exe"), &["/c", "echo da& start /b ping -n 12 127.0.0.1"], 10).unwrap();
        assert!(ok && String::from_utf8_lossy(&out).starts_with("da"));
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    }

    /// Only reads: a normal installation of MuMu and Android's tools has to pass without a question. `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn installed_programs_are_known() {
        let mut all = usual_adb();
        all.extend(uninstall_entries().iter().flat_map(|r| [r"nx_main\MuMuManager.exe", r"nx_main\adb.exe", r"nx_main\mumu-cli.exe"].map(|n| r.join(n))).filter(|p| p.is_file()));
        assert!(!all.is_empty());
        for p in all {
            let t = Instant::now();
            assert!(guard::signed_by(&p, &["netease", "google"]), "{}", p.display());
            println!("{} {:?} {:?}", p.display(), guard::signer(&p), t.elapsed() / 2);
        }
    }

    /// With a phone chosen, MuMu stays closed however late the phone answers.
    #[test]
    fn a_silent_phone_never_starts_mumu() {
        let set = Arc::new(Settings::load(std::env::temp_dir().join("orange-gibt-es-nicht.json")));
        set.patch_account("1", &json!({"adb_serial": "GIBTESNICHT"}));
        let e = Emulator::new(set, "1");
        *e.t.lock().unwrap() = Tools { manager: Some("C:/gibt/es/nicht.exe".into()), ..Default::default() };
        assert!(e.installed() && !e.plays_in_mumu());
    }
}
