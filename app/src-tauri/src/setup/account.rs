//! The trophies: an account on Supercell's developer page and a key from it. The user gives an e-mail address and the link from the
//! mail; Orange fills in the official page with them, in a window that stays hidden. Whenever the page wants anything else,
//! the window appears and the user goes on there.
use super::*;
use tauri::WebviewWindow;

const WINDOW: &str = "supercell";
/// Puts values into the fields of the page as typing does, ticks its box (the user agreed in Orange) and sends the form.
/// The first thing it does is to look where it is: the page may have changed since Orange asked.
const FILL: &str = "((home, v) => { if (location.origin !== home) return false; let f; for (const [id, x] of Object.entries(v)) { const e = document.getElementById(id); f = e.form; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, x); e.dispatchEvent(new Event('input', { bubbles: true })); } const c = f.querySelector('input[type=checkbox]'); if (c && !c.checked) c.click(); setTimeout(() => f.requestSubmit(), 300); return true; })";
/// Where the page is and what it complains about.
const LOOK: &str = "({ home: location.origin, at: location.hash, no: [...document.querySelectorAll('form .alert-danger, form .help-block')].map((e) => e.textContent.trim()).filter(Boolean).join(' ') })";

#[derive(Default)]
pub(super) struct Account {
    busy: bool,
    say: Option<Msg>, // what went wrong or what to do in the window
}
/// How a form of the page ended.
enum Sent {
    Yes,
    No(String), // the page's own words
    Lost,       // it looks different from what Orange knows
}

fn eval(w: &WebviewWindow, js: String) -> Option<Value> {
    let (tx, rx) = std::sync::mpsc::channel();
    w.eval_with_callback(js, move |v| { let _ = tx.send(v); }).ok()?;
    serde_json::from_str(&rx.recv_timeout(Duration::from_secs(5)).ok()?).ok()
}
/// Nothing is typed into any other page than Supercell's: scheme, host and port as WebView2 names them, not the page.
fn at_home(w: &WebviewWindow, home: &Url) -> bool {
    w.url().is_ok_and(|u| guard::same_site(&u, home))
}
/// Fills in the form of the page `at` and waits until the page has gone on to `to`.
fn submit(w: &WebviewWindow, at: &str, to: &str, fields: Value) -> Sent {
    let Ok(home) = Url::parse(&trophies::portal()) else { return Sent::Lost };
    let origin = home.origin().ascii_serialization();
    let ids: Vec<&String> = fields.as_object().unwrap().keys().collect();
    let ready = format!("location.hash.startsWith('#{at}') && {}.every((id) => document.getElementById(id)?.form)", json!(ids));
    let until = |secs: f64, f: &mut dyn FnMut() -> bool| {
        let end = now() + secs;
        while now() < end {
            if f() { return true }
            sleep(Duration::from_millis(400));
        }
        false
    };
    if !until(30.0, &mut || at_home(w, &home) && eval(w, ready.clone()) == Some(json!(true))) {
        return Sent::Lost;
    }
    let mut end = Sent::Lost;
    if !at_home(w, &home) || eval(w, format!("{FILL}({}, {fields})", json!(origin))) == Some(json!(false)) {
        return Sent::Lost;
    }
    until(30.0, &mut || {
        let Some(l) = eval(w, LOOK.into()).filter(|l| l["home"] == origin.as_str()) else { return false };
        let (h, no) = (l["at"].as_str().unwrap_or("").trim_start_matches('#'), l["no"].as_str().unwrap_or(""));
        if h == to { end = Sent::Yes } else if !no.is_empty() { end = Sent::No(no.chars().take(160).collect()) }
        !matches!(end, Sent::Lost)
    });
    end
}

/// The secret part of the link in the mail; it also works when only that part was copied.
fn secret(link: &str) -> Option<String> {
    let l = link.trim();
    let s = l.split_once("verify/").map_or(l, |x| x.1).split(|c: char| c.is_whitespace() || "?&#<>\"".contains(c)).next()?;
    (s.len() >= 16 && s.chars().all(|c| c.is_ascii_alphanumeric() || "._~%-".contains(c))).then(|| s.to_string())
}
fn is_mail(m: &str) -> bool {
    m.len() < 200 && !m.contains(char::is_whitespace) && m.split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.contains('@') && b.split('.').count() > 1 && b.split('.').all(|p| !p.is_empty()))
}
/// 24 characters from the system's random source, with a small and a capital letter and a digit.
fn new_password() -> Option<String> {
    let set = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-!";
    loop {
        let mut b = [0u8; 24];
        getrandom::fill(&mut b).ok()?;
        let p: String = b.iter().map(|b| set[*b as usize % set.len()] as char).collect();
        if p.contains(|c: char| c.is_ascii_uppercase()) && p.contains(|c: char| c.is_ascii_lowercase()) && p.contains(|c: char| c.is_ascii_digit()) {
            return Some(p);
        }
    }
}

/// The password Orange made up lies in the safe of Windows (Credential Manager), where the user can look it up; never in a file of Orange.
mod safe {
    use std::{ptr::null_mut, slice::from_raw_parts};
    use windows_sys::Win32::Security::Credentials::*;
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    fn name(mail: &str) -> Vec<u16> {
        wide(&format!("Orange{}: developer.clashroyale.com, {}", if cfg!(debug_assertions) { " (Test)" } else { "" }, mail.to_lowercase()))
    }
    pub fn put(mail: &str, password: &str) -> bool {
        let (mut n, mut u, p) = (name(mail), wide(mail), wide(password));
        // SAFETY: all pointers belong to buffers that live until the call returns; the size is that of the password without its closing zero
        unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            (c.Type, c.TargetName, c.UserName, c.Persist) = (CRED_TYPE_GENERIC, n.as_mut_ptr(), u.as_mut_ptr(), CRED_PERSIST_LOCAL_MACHINE);
            (c.CredentialBlob, c.CredentialBlobSize) = (p.as_ptr() as *mut u8, (p.len() as u32 - 1) * 2);
            CredWriteW(&c, 0) != 0
        }
    }
    pub fn get(mail: &str) -> Option<String> {
        let mut c: *mut CREDENTIALW = null_mut();
        // SAFETY: Windows fills `c` on success; it is read before it is freed
        unsafe {
            if CredReadW(name(mail).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 {
                return None;
            }
            let p = String::from_utf16(&from_raw_parts((*c).CredentialBlob, (*c).CredentialBlobSize as usize).chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).ok();
            CredFree(c as *const _);
            p.filter(|p| !p.is_empty())
        }
    }
    pub fn forget(mail: &str) {
        // SAFETY: plain call with a zero-terminated name
        unsafe { CredDeleteW(name(mail).as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

impl Setup {
    pub(super) fn account(&self, s: &State) -> Value {
        json!({"busy": s.acct.busy, "say": s.acct.say, "mailed": self.set.b("trophies.mailed")})
    }
    fn acct(&self, busy: bool, say: Option<Msg>) {
        self.with(|s| s.acct = Account { busy, say });
    }

    /// Supercell's page in a window that forgets everything when it closes, so the session does not stay on this computer.
    fn page(h: &AppHandle, at: &str, visible: bool) -> Option<WebviewWindow> {
        if let Some(w) = h.get_webview_window(WINDOW) {
            let _ = w.destroy();
            sleep(Duration::from_millis(500));
        }
        let mut url = Url::parse(&trophies::portal()).ok()?;
        let home = url.clone();
        url.set_fragment(Some(at));
        WebviewWindowBuilder::new(h, WINDOW, WebviewUrl::External(url)).title("Supercell").inner_size(1040.0, 800.0).center().visible(visible).incognito(true).data_directory(data_dir().join("webview-supercell"))
            .on_navigation(move |u| guard::same_site(u, &home)).on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny).build().ok()
    }
    /// Runs one of the ways below, one at a time.
    fn work(self: &Arc<Self>, h: &AppHandle, b: Arc<Bot>, f: impl FnOnce(&Self, &AppHandle, &Bot) -> Step + Send + 'static) {
        if self.st.lock().unwrap().acct.busy {
            if let Some(w) = h.get_webview_window(WINDOW) {
                let _ = w.set_focus();
            }
            return;
        }
        self.acct(true, None);
        let (me, h) = (self.clone(), h.clone());
        thread::spawn(move || {
            let r = f(&me, &h, &b);
            if let Some(w) = h.get_webview_window(WINDOW) {
                let _ = w.destroy();
            }
            me.acct(false, r.err());
        });
    }

    /// Step 1: the user's address. Supercell sends a mail to it.
    pub fn mail(self: &Arc<Self>, h: &AppHandle, b: Arc<Bot>, mail: String, agreed: bool) {
        let mail = mail.trim().to_string();
        if !is_mail(&mail) || !agreed {
            return self.acct(false, Some(msg!(if agreed { "ac_bad_mail" } else { "ac_agree_first" })));
        }
        self.work(h, b, move |me, h, b| {
            // an account that Orange made before: it signs in by itself
            if let Some(p) = safe::get(&mail) {
                let w = Self::page(h, "/login", false).ok_or(msg!("no_net"))?;
                match submit(&w, "/login", "/", json!({"email": mail, "password": p})) {
                    Sent::Yes => return me.key(h, &w, b),
                    Sent::No(_) => safe::forget(&mail),
                    Sent::Lost => return me.by_hand(h, &w, b),
                }
            }
            let w = Self::page(h, "/register", false).ok_or(msg!("no_net"))?;
            match submit(&w, "/register", "/register/verification-sent", json!({"name": "Orange", "email": mail})) {
                Sent::Yes => {
                    me.set.update(json!({"trophies": {"email": mail, "mailed": true}}));
                    log("setup", "Supercell schickt die Mail");
                    Ok(())
                }
                Sent::No(n) => Err(msg!("ac_says", n = n)),
                Sent::Lost => {
                    me.set.update(json!({"trophies": {"email": mail, "mailed": true}})); // the user sends the form, the link comes back to Orange
                    me.by_hand(h, &w, b)
                }
            }
        });
    }
    /// Step 2: the link from that mail. Orange makes up a password, signs in and gets the key.
    pub fn link(self: &Arc<Self>, h: &AppHandle, b: Arc<Bot>, link: String) {
        let Some(s) = secret(&link) else { return self.acct(false, Some(msg!("ac_bad_link"))) };
        self.work(h, b, move |me, h, b| {
            let mail = me.set.s("trophies.email");
            let p = new_password().filter(|p| safe::put(&mail, p)).ok_or(msg!("not_saved"))?;
            let at = format!("/verify/{s}");
            let w = Self::page(h, &at, false).ok_or(msg!("no_net"))?;
            match submit(&w, &at, "/login", json!({"password": p, "password2": p})) {
                Sent::Yes => {}
                Sent::No(n) => { safe::forget(&mail); return Err(msg!("ac_says", n = n)) }
                Sent::Lost => return me.by_hand(h, &w, b),
            }
            match submit(&w, "/login", "/", json!({"email": mail, "password": p})) {
                Sent::Yes => me.key(h, &w, b),
                _ => me.by_hand(h, &w, b),
            }
        });
    }
    /// Another address.
    pub fn other_mail(&self) {
        self.set.update(json!({"trophies": {"email": "", "mailed": false}}));
        self.acct(false, None);
    }
    /// For those who have an account already: they sign in on the page themselves.
    pub fn sign_in(self: &Arc<Self>, h: &AppHandle, b: Arc<Bot>) {
        self.work(h, b, |me, h, b| {
            let w = Self::page(h, "/login", true).ok_or(msg!("no_net"))?;
            me.acct(true, Some(msg!("su_tr_wait")));
            me.key(h, &w, b)
        });
    }

    fn by_hand(&self, h: &AppHandle, w: &WebviewWindow, b: &Bot) -> Step {
        let _ = (w.show(), w.set_focus());
        self.acct(true, Some(msg!("ac_by_hand")));
        self.key(h, w, b)
    }
    /// Waits until somebody is signed in on the page, then lets it make the key.
    fn key(&self, h: &AppHandle, w: &WebviewWindow, b: &Bot) -> Step {
        let (url, begin) = (Url::parse(&trophies::portal()).map_err(|_| msg!("no_net"))?, now());
        let key = loop {
            if h.get_webview_window(WINDOW).is_none() {
                return Ok(()); // closed by the user
            }
            let c: Vec<String> = w.cookies_for_url(url.clone()).unwrap_or_default().iter().map(|c| format!("{}={}", c.name(), c.value())).collect();
            if let Some(k) = (!c.is_empty()).then(|| trophies::make_key(&c.join("; "))).flatten() {
                break k;
            }
            if now() - begin > 30.0 && w.is_visible().is_ok_and(|v| !v) {
                return self.by_hand(h, w, b);
            }
            sleep(Duration::from_secs(2));
        };
        self.set.update(json!({"trophies": {"api_key": key, "mailed": false}}));
        log("setup", "Schlüssel für die Trophäen angelegt");
        let p = trophies::player(self.set.account(&b.id)["tag"].as_str().unwrap_or(""), &key);
        if let Ok(p) = &p {
            trophies::note(&b.dir, p);
        }
        if self.st.lock().unwrap().need == "trophies" {
            // with a wrong tag the page stays open until the tag is right or the user goes on
            return p.map(|_| self.confirm());
        }
        let _ = h.emit("toast", &match p { Ok(p) => msg!("n_trophies", n = format!("{}: {}", p["name"].as_str().unwrap_or(""), p["trophies"])), Err(m) => m });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_from_the_mail() {
        let t = "eyJhbGciOiJIUzI1NiJ9.abc_1-2.xyz".replace('_', "-");
        for l in [format!("https://developer.clashroyale.com/#/verify/{t}"), format!("  {t}\n"), format!("<https://developer.clashroyale.com/#/verify/{t}>")] {
            assert_eq!(secret(&l).as_deref(), Some(t.as_str()), "{l}");
        }
        for l in ["", "https://example.com/", "123456", "https://developer.clashroyale.com/#/verify/kurz", "https://developer.clashroyale.com/#/verify/aaaaaaaaaaaaaaaaaaaa');alert(1"] {
            assert_eq!(secret(l), None, "{l}");
        }
    }
    #[test]
    fn addresses() {
        assert!(is_mail("a.b+c@mail.example.org") && !is_mail("a@b") && !is_mail("a b@c.de") && !is_mail("@c.de") && !is_mail("a@b..de"));
    }
    #[test]
    fn the_safe_keeps_and_forgets() {
        let (m, p) = ("orange-test@example.org", new_password().unwrap());
        assert!(p.len() == 24 && p != new_password().unwrap());
        assert!(safe::put(m, &p));
        assert_eq!(safe::get(m).as_deref(), Some(p.as_str()));
        safe::forget(m);
        assert_eq!(safe::get(m), None);
    }
}
