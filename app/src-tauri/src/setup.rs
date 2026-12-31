//! First start: Orange installs everything by itself. It calls the user only for what needs a person: Google, Supercell and the BIOS.
use crate::{
    bot::{self, Bot},
    emulator::{run, Emulator},
    guard, installer, msg,
    store::{data_dir, log, now, Msg, Settings},
    trophies::{self, agent},
};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    },
    thread::{self, sleep},
    time::Duration,
};

mod account;

/// MuMu's own address for its Windows installer; it always leads to the newest one.
const MUMU: &str = "https://api.mumuplayer.com/api/dl/win?channel=gw-win-download";
/// Seconds without progress until the user is asked to look at the installer's window.
const STUCK: f64 = 180.0;
const SPACE_GB: u64 = 12; // MuMu, Android and the game

#[derive(Default)]
struct State {
    on: bool,
    step: usize, // 0 bot, 1 emulator, 2 Google, 3 Clash Royale, 4 Supercell
    text: Option<Msg>,
    frac: Option<f64>,
    left: Option<u64>,
    need: &'static str, // what only the user can do: google, supercell, trophies, bios, yes (Windows asks), or retry
    guide: Value,
    acct: account::Account,
}

pub struct Setup {
    st: Mutex<State>,
    busy: AtomicBool,
    said_done: AtomicBool,
    set: Arc<Settings>,
    changed: fn(),
}

type Step = Result<(), Msg>;

impl Setup {
    pub fn new(set: Arc<Settings>, changed: fn()) -> Self {
        Setup { st: Mutex::default(), busy: AtomicBool::new(false), said_done: AtomicBool::new(false), set, changed }
    }
    pub fn view(&self) -> Value {
        let s = self.st.lock().unwrap();
        json!({"on": s.on, "step": s.step, "text": s.text, "frac": s.frac, "left": s.left, "need": s.need, "guide": s.guide, "account": self.account(&s)})
    }
    fn with(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.st.lock().unwrap());
        (self.changed)();
    }
    fn at(&self, step: usize, text: Msg) {
        self.with(|s| (s.step, s.text, s.frac, s.left, s.need) = (step, Some(text), None, None, ""));
    }
    fn need(&self, what: &'static str, text: Msg) {
        self.with(|s| (s.need, s.text, s.frac, s.left) = (what, Some(text), None, None));
    }

    /// Goes through all steps; whatever is there already is skipped. Called again after trouble, it picks up where it stopped.
    pub fn start(self: &Arc<Self>, b: Arc<Bot>) {
        if self.busy.swap(true, SeqCst) {
            return;
        }
        self.with(|s| (s.on, s.need) = (true, ""));
        let me = self.clone();
        thread::spawn(move || {
            match me.go(&b) {
                Ok(()) => {
                    me.set.update(json!({"setup_done": true}));
                    me.with(|s| s.on = false);
                    log("setup", "fertig");
                }
                Err(m) => {
                    log("setup", &m.tr("de"));
                    if me.st.lock().unwrap().need != "bios" {
                        me.need("retry", m);
                    }
                }
            }
            me.busy.store(false, SeqCst);
        });
    }
    /// The user says that the Supercell account is signed in.
    pub fn confirm(&self) {
        self.said_done.store(true, SeqCst);
    }

    fn go(&self, b: &Arc<Bot>) -> Step {
        let emu = &b.emu;
        self.at(0, msg!("su_bot"));
        let dir = bot::bot_dir(&self.set).ok_or(msg!("su_broken"))?;
        let py = bot::python(&self.set, &dir).ok_or(msg!("su_broken"))?;
        // the first load is slow, later ones are quick: better here than at the first match
        if !run(&py, &["-I", "-c", "import torch, cv2, ultralytics, numpy, orjson, royalesim"], 300).is_some_and(|r| r.0) {
            return Err(msg!("su_broken"));
        }

        self.at(1, msg!("su_check"));
        let own = emu.has_own_device();
        if !own {
            if !emu.settle() {
                if let Some(guide) = virtualization_off() {
                    self.with(|s| s.guide = guide);
                    self.need("bios", msg!("su_bios"));
                    return Err(msg!("su_bios"));
                }
                if free_gb().is_some_and(|g| g < SPACE_GB) {
                    return Err(msg!("su_space", n = SPACE_GB));
                }
                let file = self.fetch()?;
                let done = self.install(emu, &file);
                let _ = fs::remove_file(file);
                done?;
            }
            self.at(1, msg!("su_android"));
            emu.configure();
        }
        if !emu.ensure_ready(&|| true) {
            return Err(msg!("su_no_android"));
        }

        self.at(2, msg!("su_google"));
        if !emu.has_game() && !emu.has_google() {
            self.need("google", msg!("su_google"));
            emu.open_google();
            wait(|| emu.has_google() || emu.has_game(), 3, 60 * 60)?;
        }

        self.at(3, msg!("su_game"));
        if !emu.has_game() {
            emu.open_store();
            let mut last = now();
            wait(
                || {
                    match emu.store_step() {
                        Some(f) => self.with(|s| s.frac = Some(f)),
                        None if now() - last > 60.0 => { last = now(); emu.open_store() } // the shop was closed or asked something in between
                        None => {}
                    }
                    emu.has_game()
                },
                3,
                60 * 60,
            )?;
        }

        self.at(4, msg!("su_supercell"));
        self.said_done.store(false, SeqCst);
        emu.open_game();
        self.need("supercell", msg!("su_supercell"));
        self.until_said();

        // everything works without the trophies, so they may wait
        if self.set.s("trophies.api_key").is_empty() {
            self.need("trophies", msg!("su_tr_why"));
            if b.tag().is_empty() {
                let _ = b.copy_tag(&|| true);
            }
            self.until_said();
        }
        Ok(())
    }
    fn until_said(&self) {
        while !self.said_done.swap(false, SeqCst) {
            sleep(Duration::from_millis(300));
        }
    }
    /// Closes the page; at the next start the setup goes on.
    pub fn later(&self) {
        self.with(|s| s.on = false);
    }

    /// Loads MuMu's installer and goes on where a broken download stopped.
    fn fetch(&self) -> Result<PathBuf, Msg> {
        self.at(1, msg!("su_load"));
        let dir = data_dir().join("downloads");
        fs::create_dir_all(&dir).map_err(|_| msg!("su_space", n = SPACE_GB))?;
        let (file, url) = (dir.join("MuMu-Installer.exe"), trophies::address("ORANGE_MUMU_URL", MUMU));
        let mut why = msg!("su_no_net");
        for _ in 0..4 {
            match self.load(&url, &file) {
                Ok(()) if signed_by_netease(&file) => return Ok(file),
                Ok(()) => { let _ = fs::remove_file(&file); why = msg!("su_bad_file") }
                Err(()) => sleep(Duration::from_secs(4)),
            }
        }
        Err(why)
    }
    fn load(&self, url: &str, file: &Path) -> Result<(), ()> {
        let part = file.with_extension("part");
        let mut r = agent(60 * 60).get(url).header("User-Agent", "Mozilla/5.0").call().map_err(|_| ())?;
        if r.status().as_u16() != 200 {
            return Err(());
        }
        let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(0);
        let (mut from, mut out, mut buf) = (r.body_mut().as_reader(), fs::File::create(&part).map_err(|_| ())?, vec![0u8; 1 << 18]);
        let (mut done, begin, mut told) = (0u64, now(), 0.0);
        loop {
            let n = from.read(&mut buf).map_err(|_| ())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|_| ())?;
            done += n as u64;
            if total > 0 && now() - told > 0.25 {
                told = now();
                let left = (total - done.min(total)) as f64 / (done as f64 / (told - begin).max(0.1));
                self.with(|s| (s.frac, s.left) = (Some(done as f64 / total as f64), Some(left as u64)));
            }
        }
        drop(out);
        if total > 0 && done != total {
            return Err(());
        }
        fs::rename(part, file).map_err(|_| ())
    }

    /// Starts the installer as administrator (Windows asks once) through a second Orange, which may then press its buttons.
    fn install(&self, emu: &Emulator, file: &Path) -> Step {
        self.at(1, msg!("su_install"));
        self.need("yes", msg!("su_install"));
        let me = std::env::current_exe().map_err(|_| msg!("su_broken"))?;
        // checked once more and kept as it is until the second Orange has its own copy
        let held = guard::hold(file).ok().filter(|_| signed_by_netease(file)).ok_or(msg!("su_bad_file"))?;
        let mut mark = [0u8; 16];
        getrandom::fill(&mut mark).map_err(|_| msg!("su_broken"))?;
        let mark: String = mark.iter().map(|b| format!("{b:02x}")).collect();
        let place = installer::place(&mark).ok_or(msg!("su_broken"))?;
        // a path in Windows never holds a quotation mark
        let second = guard::start(&me, &format!("{INSTALL_ARG} \"{}\" {mark}", file.display()), !testing(), false).ok_or(msg!("su_declined"))?;
        self.at(1, msg!("su_install"));
        let (note, mut there, mut last, mut moved, mut refused) = (installer::progress(&place), None, -1.0, now(), false);
        let r = wait(
            || {
                refused = second.end().is_some_and(|c| c != 0);
                if refused {
                    return true;
                }
                if let Some(p) = fs::read_to_string(&note).ok().and_then(|p| p.parse::<f64>().ok()) {
                    if p != last {
                        (last, moved) = (p, now());
                        self.with(|s| (s.frac, s.need) = (Some(p / 100.0), ""));
                    }
                }
                if now() - moved > STUCK {
                    self.with(|s| s.need = "help"); // a page of the installer that Orange cannot press on by itself
                }
                // its files are there before it has finished; a window that stays open is not waited for forever
                emu.settle() && (!installer::runs() || now() - *there.get_or_insert_with(now) > 240.0)
            },
            2,
            60 * 60,
        );
        drop(held);
        if refused { Err(msg!("su_bad_file")) } else { r }
    }
}

/// A question in a window of its own, for a program whose maker is not known.
pub fn ask(m: &Msg) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let a = crate::app::app();
    let q = a.h.dialog().message(a.tr(m)).title("Orange").kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom(a.tr(&msg!("tool_use")), a.tr(&msg!("cancel"))));
    // in front of the window when that is open, otherwise the question could lie behind it
    match a.h.get_webview_window("main").filter(|w| w.is_visible().unwrap_or(false)) {
        Some(w) => q.parent(&w).blocking_show(),
        None => q.blocking_show(),
    }
}

/// Checks every few seconds until it is true. An hour without an answer counts as given up.
fn wait(mut ready: impl FnMut() -> bool, every: u64, most: u64) -> Step {
    let end = now() + most as f64;
    while !ready() {
        if now() > end {
            return Err(msg!("su_waited"));
        }
        sleep(Duration::from_secs(every));
    }
    Ok(())
}
/// Fixed scripts only: nothing from outside is ever put into one.
fn powershell(script: &'static str, secs: u64) -> Option<Value> {
    let (_, out) = run(&guard::powershell(), &["-NoProfile", "-NonInteractive", "-Command", &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8;{script}")], secs)?;
    serde_json::from_str(String::from_utf8_lossy(&out).trim()).ok()
}
fn free_gb() -> Option<u64> {
    powershell("(Get-PSDrive $env:SystemDrive[0]).Free / 1GB | ForEach-Object { [int]$_ }", 20)?.as_u64()
}
/// The tests use a small stand-in for MuMu and its installer; a released Orange never does.
pub fn testing() -> bool {
    cfg!(debug_assertions) && std::env::var_os("ORANGE_MUMU_ROOT").is_some()
}
/// Only a file that NetEase signed is ever started.
pub fn signed_by_netease(file: &Path) -> bool {
    testing() || guard::signed_by(file, &["netease"])
}

// ---------------------------------------------------------------- BIOS
/// Name, key into the BIOS, key for its full menu, way to the switch (Intel, AMD) and the maker's own guide, by maker of the board or laptop.
const MAKERS: [(&str, &str, &str, &str, &str, &str, &str); 12] = [
    ("asus", "ASUS", "Entf / F2", "F7", "Advanced, CPU Configuration, Intel (VMX) Virtualization Technology", "Advanced, CPU Configuration, SVM Mode", "https://www.asus.com/support/faq/1045141/"),
    ("micro-star", "MSI", "Entf", "F7", "OC, CPU Features, Intel Virtualization Tech", "OC, CPU Features, SVM Mode", "https://us.msi.com/faq/3288"),
    ("gigabyte", "Gigabyte", "Entf", "F2", "Tweaker, Advanced CPU Settings, Intel Virtualization Technology", "Tweaker, Advanced CPU Settings, SVM Mode", ""),
    ("asrock", "ASRock", "F2 / Entf", "F6", "Advanced, CPU Configuration, Intel Virtualization Technology", "Advanced, CPU Configuration, SVM Mode", ""),
    ("lenovo", "Lenovo", "F1 / F2", "", "Security, Virtualization, Intel Virtualization Technology", "Configuration, AMD SVM Technology", ""),
    ("hp", "HP", "F10", "", "Advanced, System Options, Virtualization Technology (VTx)", "Advanced, System Options, Virtualization Technology", ""),
    ("hewlett", "HP", "F10", "", "Advanced, System Options, Virtualization Technology (VTx)", "Advanced, System Options, Virtualization Technology", ""),
    ("dell", "Dell", "F2", "", "Virtualization Support, Virtualization", "Virtualization Support, Virtualization", ""),
    ("acer", "Acer", "F2", "", "Advanced, Intel Virtualization Technology", "Advanced, AMD-V", ""),
    ("medion", "Medion", "F2 / Entf", "", "Advanced, CPU Configuration, Intel Virtualization Technology", "Advanced, CPU Configuration, SVM Mode", ""),
    ("microsoft", "Surface", "", "", "Devices, Virtualization", "Devices, Virtualization", ""),
    ("", "", "Entf / F2", "", "Advanced, CPU Configuration, Intel Virtualization Technology", "Advanced, CPU Configuration, SVM Mode", ""),
];
/// Microsoft's guide leads to those of all makers.
const MS_GUIDE: &str = "https://support.microsoft.com/windows/enable-virtualization-on-windows-c5578302-6e43-4b4b-a449-8ced115f58e1";
fn guide(board: &str, model: &str, cpu: &str) -> Value {
    let b = board.to_lowercase();
    let m = MAKERS.iter().find(|m| b.split(|c: char| !c.is_alphanumeric() && c != '-').any(|w| w.starts_with(m.0) && (m.0 != "hp" || w == "hp")) || m.0.is_empty()).unwrap();
    let way: Vec<&str> = if cpu.to_lowercase().contains("amd") { m.5 } else { m.4 }.split(", ").collect();
    // boards whose maker filled in nothing say so in words like these
    let model = if ["o.e.m", "default string", "system product", "not applicable"].iter().any(|x| model.to_lowercase().contains(x)) { "" } else { model.trim() };
    let name = if model.to_lowercase().starts_with(&m.1.to_lowercase()) { model.to_string() } else { format!("{} {model}", m.1).trim().to_string() };
    json!({"key": m.2, "menu": m.3, "way": way[..way.len() - 1], "switch": way[way.len() - 1], "name": name, "help": if m.6.is_empty() { MS_GUIDE } else { m.6 }})
}
/// The guide for this computer when virtualization is off; None when it is on or cannot be read. A laptop goes by its model, other computers by their board.
fn virtualization_off() -> Option<Value> {
    let v = powershell("$p=Get-CimInstance Win32_Processor|Select-Object -First 1;$c=Get-CimInstance Win32_ComputerSystem;$b=Get-CimInstance Win32_BaseBoard;@{on=[bool]($p.VirtualizationFirmwareEnabled -or $c.HypervisorPresent);cpu=\"$($p.Name)\";board=\"$($b.Manufacturer) $($c.Manufacturer)\";model=\"$(if($c.PCSystemType -eq 2){$c.Model}else{$b.Product})\"}|ConvertTo-Json -Compress", 40)?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    (v["on"] == false).then(|| guide(&s("board"), &s("model"), &s("cpu")))
}
/// Restarts straight into the BIOS; Orange opens again by itself afterwards. False when the user said no to Windows.
pub fn to_bios() -> bool {
    use winreg::{enums::*, RegKey};
    let once = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\RunOnce").map(|k| k.0);
    if let (Ok(k), Ok(me)) = (&once, std::env::current_exe()) {
        let _ = k.set_value("Orange", &format!("\"{}\"", me.display()));
    }
    // /fw only exists on computers with UEFI; older ones get a plain restart
    let uefi = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"System\CurrentControlSet\Control").and_then(|k| k.get_value::<u32, _>("PEFirmwareType")).is_ok_and(|t| t == 2);
    let ok = guard::start(&guard::system("shutdown.exe"), if uefi { "/r /fw /t 6" } else { "/r /t 6" }, true, true).is_some();
    if !ok {
        if let Ok(k) = once {
            let _ = k.delete_value("Orange");
        }
    }
    ok
}

// ---------------------------------------------------------------- second Orange, as administrator
pub const INSTALL_ARG: &str = "--install-emulator";
/// True when this process was only started to run the installer.
pub fn install_mode() -> bool {
    let mut a = std::env::args().skip(1);
    if a.next().as_deref() != Some(INSTALL_ARG) {
        return false;
    }
    let (file, mark) = (PathBuf::from(a.next().unwrap_or_default()), a.next().unwrap_or_default());
    std::process::exit(installer::work(&file, &mark) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_fits_the_computer() {
        let g = guide("ASUSTeK COMPUTER INC. ASUS", "ROG STRIX B650E-F GAMING WIFI", "AMD Ryzen 7 7800X3D");
        assert_eq!((g["menu"].as_str(), g["switch"].as_str(), g["name"].as_str()), (Some("F7"), Some("SVM Mode"), Some("ASUS ROG STRIX B650E-F GAMING WIFI")));
        assert_eq!(guide("Micro-Star International Co., Ltd. MSI", "MS-7D25", "Intel(R) Core(TM) i7")["way"], json!(["OC", "CPU Features"]));
        let g = guide("HP HP", "HP EliteBook 840", "Intel");
        assert_eq!((g["key"].as_str(), g["name"].as_str(), g["help"].as_str()), (Some("F10"), Some("HP EliteBook 840"), Some(MS_GUIDE)));
        let g = guide("Unbekannt", "To be filled by O.E.M.", "Intel");
        assert_eq!((g["key"].as_str(), g["name"].as_str()), (Some("Entf / F2"), Some("")));
    }
}
