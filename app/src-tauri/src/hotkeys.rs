//! Keys that work while another program is in front. Windows sends them to the thread that has asked for them.
use crate::app::App;
use std::{
    sync::{atomic::{AtomicU32, Ordering::SeqCst}, Arc, Mutex},
    thread,
};
use windows::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT},
        WindowsAndMessaging::{GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY},
    },
};

const KEYS: [&str; 3] = ["pause", "stop", "mini"];
static THREAD: AtomicU32 = AtomicU32::new(0);
static BAD: Mutex<Vec<&'static str>> = Mutex::new(vec![]);

/// Keys that are taken by another program or cannot be used.
pub fn bad() -> Vec<&'static str> {
    BAD.lock().unwrap().clone()
}
/// The settings have changed.
pub fn renew() {
    // SAFETY: only posts a number to our own thread
    let _ = unsafe { PostThreadMessageW(THREAD.load(SeqCst), WM_APP, Default::default(), Default::default()) };
}

/// "Ctrl+Shift+F9". Never without a modifier, and never Ctrl with Alt: that is AltGr, which types characters.
fn parse(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut parts: Vec<&str> = s.split('+').map(str::trim).collect();
    let key = parts.pop()?.to_uppercase();
    let mut m = HOT_KEY_MODIFIERS(0);
    for p in parts {
        m |= match p.to_lowercase().as_str() { "ctrl" => MOD_CONTROL, "shift" => MOD_SHIFT, "alt" => MOD_ALT, _ => return None };
    }
    if m == HOT_KEY_MODIFIERS(0) || m == MOD_SHIFT || m.contains(MOD_CONTROL | MOD_ALT) {
        return None;
    }
    let code = match key.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => u32::from(*c),
        [b'F', ..] => 0x6F + key[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n))?,
        _ => return None,
    };
    Some((m | MOD_NOREPEAT, code))
}

pub fn serve(app: Arc<App>) {
    thread::spawn(move || {
        // SAFETY: plain calls of this thread; the message is only read after GetMessageW has filled it
        unsafe {
            THREAD.store(GetCurrentThreadId(), SeqCst);
            let mut m = MSG::default();
            loop {
                let mut bad = vec![];
                for (i, k) in KEYS.iter().enumerate() {
                    let _ = UnregisterHotKey(None, i as i32);
                    if app.set.b("hotkeys.enabled") && !parse(&app.set.s(&format!("hotkeys.{k}"))).is_some_and(|(m, c)| RegisterHotKey(None, i as i32, m, c).is_ok()) {
                        bad.push(*k);
                    }
                }
                *BAD.lock().unwrap() = bad;
                app.changed();
                loop {
                    if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                        return;
                    }
                    if m.message == WM_APP {
                        break;
                    }
                    if let Some(k) = KEYS.get(m.wParam.0).filter(|_| m.message == WM_HOTKEY) {
                        let (app, k) = (app.clone(), *k);
                        thread::spawn(move || app.hotkey(k));
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_understood() {
        assert_eq!(parse("Ctrl+Shift+F9"), Some((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 0x78)));
        assert_eq!(parse("alt + k"), Some((MOD_ALT | MOD_NOREPEAT, 0x4B)));
        for bad in ["", "F9", "Shift+A", "Ctrl+Alt+E", "Ctrl+", "Ctrl+F25", "Ctrl+Ä", "Strg+F9"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
