//! The player's tag, copied out of the game: opens the profile, taps the tag there and reads what the game has put on the clipboard.
//! MuMu shares that with Windows; where it does not, Android is asked. Text recognition alone only counts when it says the same twice.
use crate::{
    bot::{Bot, Res},
    emulator::GAME,
    look::{self, Bit},
    msg,
    store::{log, now, Msg},
    trophies::{self, norm_tag},
};
use serde_json::json;
use std::{sync::Arc, thread::sleep, time::Duration};

const NAME: (i64, i64) = (180, 490); // the own name in the lobby
const CROSS: (i64, i64) = (993, 450); // closes the profile
/// The button some versions of the game show after a tap on the tag, in the app's languages.
const COPY: &[&str] = &["Kopieren", "Copy", "Copier", "Copiar", "Copia", "Копировать", "Скопировать", "复制"];

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
}
/// Text recognition takes 0 for O, 8 for B, 2 for Z or 6 for G: up to two other characters are still the same tag.
fn near(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.chars().zip(b.chars()).filter(|(x, y)| x != y).count() <= 2
}
/// The tag in a copied text, if it is the one that was `seen`; the clipboard may hold something old.
fn fits(text: &str, seen: &str) -> Option<String> {
    text.split_whitespace().filter_map(norm_tag).find(|t| near(t, seen))
}
/// A button to copy that was not there before; the profile has other things to copy, a deck for example.
fn copy_button<'a>(bits: &'a [Bit], before: &[Bit]) -> Option<&'a Bit> {
    bits.iter().find(|b| COPY.iter().any(|w| look::plain(b.text.trim()) == look::plain(w)) && !before.iter().any(|o| o.text == b.text && (o.at[1] - b.at[1]).abs() < 40))
}

/// `service call` for the text on Android's clipboard. The number of getPrimaryClip has moved twice, and since Android 9 the one below it
/// clears the clipboard, so versions that are not known here are not asked.
fn clip_call(sdk: u32) -> Option<Vec<&'static str>> {
    let (number, rest): (_, &[&str]) = match sdk {
        21..=27 => ("2", &[]),
        28 => ("3", &[]),
        29..=30 => ("3", &["i32", "0"]),
        31..=32 => ("4", &["i32", "0"]),
        33 => ("4", &["i32", "-1", "i32", "0"]), // no attribution tag, user 0
        34 => ("4", &["i32", "-1", "i32", "0", "i32", "0"]),
        _ => return None,
    };
    Some([&["shell", "service", "call", "clipboard", number, "s16", "com.android.shell"], rest].concat())
}
/// Every text in the answer. It is printed as words of four bytes, the last byte first; a text is its length, its letters and a zero,
/// in UTF-16 or, since Android 11, in UTF-8.
fn texts(answer: &str) -> Vec<String> {
    let words = answer.lines().flat_map(|l| l.split('\'').next().unwrap_or("").split([' ', '(', ')']));
    let b: Vec<u8> = words.filter(|w| w.len() == 8).filter_map(|w| u32::from_str_radix(w, 16).ok()).flat_map(u32::to_le_bytes).collect();
    let mut out = vec![];
    for i in (0..b.len().saturating_sub(4)).step_by(4) {
        let n = u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let rest = &b[i + 4..];
        if n == 0 || n > rest.len() {
            continue;
        }
        if rest.get(n) == Some(&0) {
            out.extend(String::from_utf8(rest[..n].to_vec()));
        }
        if rest.get(2 * n..2 * n + 2) == Some(&[0, 0]) {
            out.extend(String::from_utf16(&rest[..2 * n].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()));
        }
    }
    out.retain(|t| !t.chars().any(char::is_control));
    out
}

impl Bot {
    /// The button: only while the bot does not play, for both would tap at once.
    pub fn fetch_tag(self: &Arc<Self>) -> Res {
        if { let s = self.st(); (s.phase != "stopped" && s.phase != "paused") || s.tag_busy } {
            return Err(msg!("tag_playing"));
        }
        let _g = self.one_at_a_time();
        self.copy_tag(&|| true)
    }

    /// Up to 90 seconds when the game has to open first. `go` turns false when the user stops.
    pub fn copy_tag(self: &Arc<Self>, go: &dyn Fn() -> bool) -> Res {
        let busy = |on| { self.st().tag_busy = on; self.changed() };
        busy(true);
        let got = self.tag_from_game(go);
        busy(false);
        match got {
            Ok(tag) => {
                self.set.patch_account(&self.id, &json!({ "tag": tag }));
                log(&self.id, "Spieler-Tag übernommen");
                let _ = self.refresh_player();
                self.changed();
                Ok(msg!("tag_ok"))
            }
            Err(m) => {
                log(&self.id, &m.tr("de"));
                Err(m)
            }
        }
    }

    fn tag_from_game(&self, go: &dyn Fn() -> bool) -> Result<String, Msg> {
        if !self.emu.ensure_ready(go) {
            return Err(msg!("no_emulator"));
        }
        if let Some(m) = self.neighbour() {
            return Err(m);
        }
        if !self.lobby(go) {
            return Err(msg!("tag_lobby"));
        }
        self.emu.tap(NAME.0, NAME.1);
        let got = self.tag_from_profile();
        self.emu.tap(CROSS.0, CROSS.1);
        let tag = got?;
        match trophies::player(&tag, &self.set.s("trophies.api_key")) {
            Err(m) if m.k == "bad_tag" => Err(msg!("tag_none")),
            _ => Ok(tag), // no key or no connection says nothing about the tag
        }
    }

    /// Opens the game if need be and waits until its lobby is there.
    fn lobby(&self, go: &dyn Fn() -> bool) -> bool {
        if !self.emu.focus().is_some_and(|f| f.contains(GAME)) {
            self.emu.open_game();
        }
        let end = now() + 90.0;
        while go() && now() < end {
            if self.emu.screenshot().and_then(|p| look::read(&p).ok()).is_some_and(|(bits, size)| look::game(&bits, size, false).done) {
                return true;
            }
            ms(1500);
        }
        false
    }

    fn tag_from_profile(&self) -> Result<String, Msg> {
        // in double size every second time: small letters read better that way, large ones do not
        let look = |double: bool| Some(look::read_at(&self.emu.screenshot()?, if double { 2 } else { 1 }).ok()?.0);
        let mut found = None;
        for i in 0..6 {
            ms(1200); // the profile opens with a movement
            found = look(i % 2 == 1).and_then(|bits| Some((look::tag_in(&bits)?, bits)));
            if found.is_some() {
                break;
            }
        }
        let Some(((seen, at), before)) = found else { return Err(msg!("tag_none")) };
        let (clip, old) = (windows_clip::count(), windows_clip::text());
        self.emu.tap(at.0, at.1);
        ms(700);
        if let Some(b) = look(false).as_deref().and_then(|bits| copy_button(bits, &before)) {
            self.emu.tap((b.at[0] + b.at[2]) / 2, (b.at[1] + b.at[3]) / 2);
        }
        // Windows gets it from MuMu after a moment
        for _ in 0..8 {
            ms(250);
            if windows_clip::count() != clip {
                if let Some(tag) = windows_clip::text().and_then(|t| fits(&t, &seen)) {
                    if let Some(old) = old {
                        windows_clip::put(&old); // what the user had copied
                    }
                    return Ok(tag);
                }
            }
        }
        if let Some(tag) = self.android_clip().iter().find_map(|t| fits(t, &seen)) {
            return Ok(tag);
        }
        log(&self.id, "Nichts kopiert, zweimal gelesen");
        let again = look(true).and_then(|bits| look::tag_in(&bits));
        if again.is_some_and(|a| a.0 == seen) { Ok(seen) } else { Err(msg!("tag_none")) }
    }

    fn android_clip(&self) -> Vec<String> {
        let sdk = self.emu.adb(&["shell", "getprop", "ro.build.version.sdk"], 8).and_then(|o| o.trim().parse().ok()).unwrap_or(0);
        clip_call(sdk).and_then(|c| self.emu.adb(&c, 8)).map(|o| texts(&o)).unwrap_or_default()
    }
}

/// The text on Windows' clipboard.
mod windows_clip {
    use windows::{
        core::w,
        Win32::{
            Foundation::{GlobalFree, HANDLE, HGLOBAL},
            System::{
                DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, SetClipboardData},
                Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            },
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
        },
    };
    const TEXT: u32 = 13; // CF_UNICODETEXT

    /// Grows with every change.
    pub fn count() -> u32 {
        // SAFETY: no arguments
        unsafe { GetClipboardSequenceNumber() }
    }
    /// Another program may have it open for a moment.
    fn opened<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
        // SAFETY: the clipboard and the invisible window that owns it are closed again below, on the same thread
        unsafe {
            let w = CreateWindowExW(Default::default(), w!("STATIC"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).ok()?;
            let open = (0..10).any(|_| OpenClipboard(Some(w)).is_ok() || { super::ms(30); false });
            let out = if open { f() } else { None };
            if open {
                let _ = CloseClipboard();
            }
            let _ = DestroyWindow(w);
            out
        }
    }
    pub fn text() -> Option<String> {
        // SAFETY: the memory belongs to the clipboard, is locked while it is read and never read beyond its size
        opened(|| unsafe {
            let h = HGLOBAL(GetClipboardData(TEXT).ok()?.0);
            let p = GlobalLock(h).cast::<u16>();
            if p.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
            let t = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or(&[]));
            let _ = GlobalUnlock(h);
            Some(t)
        })
    }
    pub fn put(t: &str) {
        let u: Vec<u16> = t.encode_utf16().chain([0]).collect();
        // SAFETY: the memory is as large as what is copied there; Windows owns it once SetClipboardData has worked
        opened(|| unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2).ok()?;
            let p = GlobalLock(h).cast::<u16>();
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                let _ = GlobalUnlock(h);
                if EmptyClipboard().is_ok() && SetClipboardData(TEXT, Some(HANDLE(h.0))).is_ok() {
                    return Some(());
                }
            }
            let _ = GlobalFree(Some(h));
            None
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::bit;

    /// What `service call` prints for a parcel with these texts.
    fn parcel(parts: &[(&str, bool)]) -> String {
        let mut b: Vec<u8> = [0, 1, 1].iter().flat_map(|x: &u32| x.to_le_bytes()).collect();
        for (t, wide) in parts {
            let raw: Vec<u8> = if *wide { t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() } else { t.bytes().chain([0]).collect() };
            b.extend((if *wide { t.encode_utf16().count() } else { t.len() } as u32).to_le_bytes());
            b.extend(&raw);
            b.resize(b.len().next_multiple_of(4), 0);
        }
        let mut s = String::from("Result: Parcel(\n");
        for (i, line) in b.chunks(16).enumerate() {
            let words: Vec<String> = line.chunks(4).map(|w| format!("{:08x}", u32::from_le_bytes(w.try_into().unwrap()))).collect();
            let seen: String = line.iter().map(|c| if c.is_ascii_graphic() { *c as char } else { '.' }).collect();
            s += &format!("  0x{:08x}: {:<35} '{seen}'\n", i * 16, words.join(" "));
        }
        s + ")"
    }

    #[test]
    fn androids_clipboard_is_read_in_both_spellings() {
        let label = ("text/plain", false);
        for wide in [true, false] {
            let a = parcel(&[label, ("#2PY0LQGJ", wide)]);
            assert!(a.contains("0x00000010: "), "{a}");
            assert!(texts(&a).contains(&"#2PY0LQGJ".to_string()), "{a}\n{:?}", texts(&a));
        }
        assert!(texts(&parcel(&[("schöner Text 😀", true)])).contains(&"schöner Text 😀".to_string()));
        assert_eq!(texts("Result: Parcel(00000000 00000000   '........')"), Vec::<String>::new());
        assert_eq!(texts("service: Service clipboard does not exist"), Vec::<String>::new());
        assert_eq!(texts("Result: Parcel(fffffffc 7fffffff 00000001 ffffffff 'deadbeef')"), Vec::<String>::new());
    }

    /// clearPrimaryClip is 2 on Android 9 to 11 and 3 from Android 12 on.
    #[test]
    fn the_clipboard_is_never_cleared() {
        for sdk in 0..60 {
            let Some(c) = clip_call(sdk) else { assert!(!(21..=34).contains(&sdk)); continue };
            let n: u32 = c[4].parse().unwrap();
            assert!(match sdk { 0..=27 => n == 2, 28..=30 => n == 3, _ => n == 4 }, "{sdk}");
        }
    }

    #[test]
    fn a_copied_tag_has_to_be_the_one_on_the_screen() {
        assert_eq!(fits("#2PY0LQGJ", "2PY8LQGJ").as_deref(), Some("2PY0LQGJ"));
        assert_eq!(fits(" #2PYOLQGJ\n", "2PY0LQGJ").as_deref(), Some("2PY0LQGJ")); // the letter O is always a zero
        assert_eq!(fits("#9QR8UVCC", "2PY0LQGJ"), None); // copied long ago
        assert_eq!(fits("#2PY0LQG", "2PY0LQGJ"), None);
        assert_eq!(fits("https://example.org/2PY0LQGJ", "2PY0LQGJ"), None);
        assert_eq!(fits("", "2PY0LQGJ"), None);
    }

    #[test]
    fn only_a_new_copy_button_counts() {
        let deck = bit("Kopieren", [600, 1900, 800, 1950]);
        let new = bit("KopiereN", [100, 1080, 300, 1130]);
        assert_eq!(copy_button(&[deck.clone(), new.clone()], &[deck.clone()]), Some(&new));
        assert_eq!(copy_button(&[deck.clone(), bit("Deck kopieren", [1, 2, 3, 4])], &[deck]), None);
    }

    /// On a window station of its own, so that nobody's real clipboard is touched.
    #[test]
    fn the_users_text_comes_back_to_the_clipboard() {
        use windows::Win32::System::StationsAndDesktops::{CloseWindowStation, CreateDesktopW, CreateWindowStationW, GetProcessWindowStation, GetUserObjectInformationW, SetProcessWindowStation, SetThreadDesktop, UOI_NAME};
        std::thread::spawn(|| unsafe {
            let own = GetProcessWindowStation().unwrap();
            let test = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
            SetProcessWindowStation(test).unwrap();
            let desk = CreateDesktopW(windows::core::w!("orange"), None, None, Default::default(), 0x1FF, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            // the real clipboard belongs to WinSta0: nothing is written before it is sure that this is another one
            let mut name = [0u16; 64];
            GetUserObjectInformationW(windows::Win32::Foundation::HANDLE(GetProcessWindowStation().unwrap().0), UOI_NAME, Some(name.as_mut_ptr().cast()), 128, None).unwrap();
            let name = String::from_utf16_lossy(&name);
            println!("Station {}", name.trim_end_matches('\0'));
            assert!(!name.starts_with("WinSta0"));
            let before = windows_clip::count();
            windows_clip::put("Einkaufsliste: Öl, 😀");
            let first = (windows_clip::text(), windows_clip::count());
            windows_clip::put("#2PY0LQGJ");
            let second = windows_clip::text();
            SetProcessWindowStation(own).unwrap();
            let _ = CloseWindowStation(test);
            assert_eq!(first.0.as_deref(), Some("Einkaufsliste: Öl, 😀"));
            assert!(first.1 != before);
            assert_eq!(second.as_deref(), Some("#2PY0LQGJ"));
        })
        .join()
        .unwrap();
    }
}
