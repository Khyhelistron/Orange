//! Second Orange, started as administrator: runs MuMu's own installer and presses its buttons.
//! That installer has no silent mode and draws its window itself, so the window is read like a person would read it.
use crate::{
    guard,
    look::{self, plain, Bit},
    setup::{signed_by_netease, testing},
    store::now,
};
use std::{
    collections::HashMap,
    fs,
    io::{copy, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::Duration,
};
use windows::{
    core::{BOOL, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::{
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::{mouse_event, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP},
            WindowsAndMessaging::*,
        },
    },
};

/// What MuMu's installer says when it is ready, in its 13 languages (from its own language files, version of December 2026).
const DONE: &[&str] = &[
    "Launch MuMu", "MuMu starten", "Lancer MuMu", "Iniciar NetEase MuMu", "Запустить NetEase MuMu", "启动网易MuMu", "啟動網易 MuMu", "Luncurkan NetEase MuMu", "NetEase MuMuを開始",
    "NetEase MuMu 시작", "เปิด NetEase MuMu", "Khởi chạy NetEase MuMu", "Installation completed!", "Installation abgeschlossen!", "Installation terminée !", "¡Instalación completada!", "Instalação concluída!", "Установка завершена!",
    "安装完成！", "安裝完成！", "Pemasangan selesai!", "インストール完了！", "설치 완료!", "การติดตั้งเสร็จสมบูรณ์!", "Cài đặt hoàn tất!", "Installation completed", "Installation abgeschlossen",
    "Installation terminée", "Instalación completada", "Instalação concluída", "Установка завершена", "安装完成", "安裝完成", "Pemasangan selesai", "インストール完了", "설치 완료",
    "การติดตั้งเสร็จสมบูรณ์", "Cài đặt hoàn tất",
];
/// Its buttons that lead on, the most important first: install, accept, next, continue, try again. "Custom installation" is not among them.
const PRESS: &[&str] = &[
    "Install now", "Jetzt installieren", "Installer maintenant", "Instalar ahora", "Instalar agora", "Установить сейчас", "立即安装", "立即安裝", "Pasang sekarang",
    "今すぐインストール", "즉시 설치", "ติดตั้งเลย", "Cài đặt ngay", "Install MuMu", "MuMu installieren", "Installer MuMu", "Instalar MuMu", "Установите MuMu",
    "安装MuMu", "安裝MuMu", "Instal MuMu", "MuMuをインストール", "MuMu 설치", "ติดตั้ง MuMu", "Cài đặt MuMu", "Install", "Installieren",
    "Installer", "Instalar", "Установить", "安装", "安裝", "Instal", "インストール", "설치", "ติดตั้ง",
    "Cài đặt", "Accept", "Akzeptieren", "Accepter", "Aceptar", "Aceitar", "Принять", "接受", "同意",
    "Terima", "同意する", "동의", "ยอมรับ", "Chấp nhận", "Next step", "Nächster Schritt", "Étape suivante", "Siguiente paso",
    "Próximo passo", "Следующий шаг", "下一步", "下一步", "Langkah selanjutnya", "次へ", "다음", "ขั้นตอนต่อไป", "Bước tiếp theo",
    "Continue", "Weitermachen", "Continuer", "Continuar", "Продолжить", "继续", "繼續", "Lanjutkan", "続ける",
    "계속", "ดำเนินการต่อ", "Tiếp tục", "仍要继续", "仍要繼續", "それでも続けますか", "계속 진행", "Retry", "Wiederholen",
    "Réessayer", "Reintentar", "Reiniciar", "Повторить", "重试", "重新嘗試", "Coba Lagi", "リトライ", "다시 시도",
    "ลองใหม่", "Thử lại",
    "Installa ora", "Installa", "Avanti", "Finish", "OK",
];

/// The most important button on the page: its number in PRESS and its middle.
fn button(bits: &[Bit]) -> Option<(usize, i32, i32)> {
    PRESS.iter().enumerate().find_map(|(i, name)| bits.iter().find(|b| plain(b.text.trim()) == plain(name)).map(|b| (i, ((b.at[0] + b.at[2]) / 2) as i32, ((b.at[1] + b.at[3]) / 2) as i32)))
}

/// The folder the installer runs in: only administrators can write there, so nobody can exchange it or put a library beside it.
/// `mark` is made up anew for each installation; both Oranges know it.
pub fn place(mark: &str) -> Option<PathBuf> {
    let base = if testing() { crate::store::data_dir().join("downloads") } else { guard::windows().join("Temp") };
    (mark.len() == 32 && mark.bytes().all(|b| b.is_ascii_hexdigit())).then(|| base.join(format!("Orange-{mark}")))
}
/// Where the installer's own progress is noted.
pub fn progress(place: &Path) -> PathBuf {
    place.join("percent")
}
/// NetEase's installer in that folder, checked there and held open, so that what was checked is what runs.
fn bring(from: &Path, to: &Path) -> Option<(PathBuf, fs::File)> {
    let mut from = guard::hold(from).ok()?;
    from.seek(SeekFrom::Start(0)).ok()?;
    let exe = to.join("MuMu-Installer.exe");
    copy(&mut from, &mut fs::File::create_new(&exe).ok()?).ok()?;
    let held = guard::hold(&exe).ok()?;
    signed_by_netease(&exe).then_some((exe, held))
}
/// Everything the second Orange does. The number says how it went: 0 done, 2 not the right file, 3 no folder for it.
pub fn work(file: &Path, mark: &str) -> u32 {
    let Some(place) = place(mark) else { return 3 };
    let made = if testing() { fs::create_dir(&place) } else { guard::admin_folder(&place) };
    if made.is_err() {
        return 3; // also when somebody was quicker: a folder that is there already may belong to anybody
    }
    let r = match bring(file, &place) {
        Some((exe, held)) => {
            run(&exe, &place);
            drop(held);
            0
        }
        None => 2,
    };
    // something it started may still be at work
    for _ in 0..20 {
        if fs::remove_dir_all(&place).is_ok() {
            break;
        }
        sleep(Duration::from_millis(500));
    }
    r
}
fn percent(t: &str) -> Option<u32> {
    let head = t.split_once('%')?.0.trim_end();
    let digits: String = head.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse::<f64>().ok().filter(|p| *p <= 100.0).map(|p| p as u32)
}
/// True while the installer or something it unpacked is at work.
pub fn runs() -> bool {
    let out = crate::emulator::run(&guard::system("tasklist.exe"), &["/fo", "csv", "/nh"], 20).map(|(_, o)| String::from_utf8_lossy(&o).to_lowercase()).unwrap_or_default();
    ["mumu-installer.exe", "nemu-downloader.exe", "mumudownloader.exe"].iter().any(|n| out.contains(n))
}
fn ready(bits: &[Bit]) -> bool {
    bits.iter().any(|b| DONE.iter().any(|d| plain(b.text.trim().trim_end_matches('!')) == plain(d.trim_end_matches('!'))))
}

/// Visible windows of the installer; it unpacks itself and goes on under other names.
fn windows() -> Vec<HWND> {
    unsafe extern "system" fn each(w: HWND, out: LPARAM) -> BOOL {
        let (mut pid, mut name, mut n) = (0, [0u16; 512], 512u32);
        if IsWindowVisible(w).as_bool() {
            GetWindowThreadProcessId(w, Some(&mut pid));
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n).is_ok();
                let _ = CloseHandle(p);
                let exe = Path::new(&String::from_utf16_lossy(&name[..n as usize * ok as usize])).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                if (exe.contains("mumu") || exe.contains("nemu")) && ["install", "setup", "download"].iter().any(|k| exe.contains(k)) {
                    (*(out.0 as *mut Vec<HWND>)).push(w);
                }
            }
        }
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}

const ZOOM: i32 = 2; // small letters are read better when they are enlarged
/// The texts in a window, measured from its upper left corner.
fn texts(w: HWND) -> Option<Vec<Bit>> {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let (cx, cy) = (r.right - r.left, r.bottom - r.top);
        if !(60..=3000).contains(&cx) || !(40..=2000).contains(&cy) {
            return None;
        }
        let screen = GetDC(None);
        let (a, b) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
        let (pa, pb) = (CreateCompatibleBitmap(screen, cx, cy), CreateCompatibleBitmap(screen, cx * ZOOM, cy * ZOOM));
        let (oa, ob) = (SelectObject(a, pa.into()), SelectObject(b, pb.into()));
        let drawn = PrintWindow(w, a, PRINT_WINDOW_FLAGS(2)).as_bool(); // 2: also what the graphics card draws
        SetStretchBltMode(b, HALFTONE);
        let _ = StretchBlt(b, 0, 0, cx * ZOOM, cy * ZOOM, Some(a), 0, 0, cx, cy, SRCCOPY);
        SelectObject(b, ob);
        let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: cx * ZOOM, biHeight: -cy * ZOOM, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (cx * ZOOM * cy * ZOOM * 4) as usize];
        let lines = GetDIBits(b, pb, 0, (cy * ZOOM) as u32, Some(px.as_mut_ptr().cast()), &mut head, DIB_RGB_COLORS);
        SelectObject(a, oa);
        let _ = (DeleteObject(pa.into()), DeleteObject(pb.into()), DeleteDC(a), DeleteDC(b), ReleaseDC(None, screen));
        if !drawn || lines == 0 {
            return None;
        }
        px.iter_mut().skip(3).step_by(4).for_each(|v| *v = 255);
        let mut bits = look::read_pixels(&px, cx * ZOOM, cy * ZOOM).ok()?;
        bits.iter_mut().for_each(|b| b.at = b.at.map(|v| v / ZOOM as i64));
        Some(bits)
    }
}

/// A click at that spot of the window: first as a message, which leaves the user's mouse alone, then with the mouse itself.
fn click(w: HWND, x: i32, y: i32, mouse: bool) {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(w, &mut r).is_err() {
            return;
        }
        let at = POINT { x: r.left + x, y: r.top + y };
        if mouse {
            let mut old = POINT::default();
            let _ = (GetCursorPos(&mut old), SetForegroundWindow(w), SetCursorPos(at.x, at.y));
            sleep(Duration::from_millis(80));
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            sleep(Duration::from_millis(60));
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
            let _ = SetCursorPos(old.x, old.y);
            return;
        }
        let mut to = w;
        let p = loop {
            let mut p = at;
            let _ = ScreenToClient(to, &mut p);
            let inner = RealChildWindowFromPoint(to, p);
            if inner.is_invalid() || inner == to {
                break p;
            }
            to = inner;
        };
        let l = LPARAM(((p.y as isize) << 16) | (p.x as isize & 0xffff));
        let _ = PostMessageW(Some(to), WM_MOUSEMOVE, WPARAM(0), l);
        let _ = PostMessageW(Some(to), WM_LBUTTONDOWN, WPARAM(1), l);
        sleep(Duration::from_millis(60));
        let _ = PostMessageW(Some(to), WM_LBUTTONUP, WPARAM(0), l);
    }
}

/// Runs the installer to its end, half an hour at most.
fn run(file: &Path, place: &Path) {
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let Ok(mut child) = Command::new(file).current_dir(place).spawn() else { return };
    let (end, mut pressed, mut gone) = (now() + 1800.0, HashMap::<usize, (u32, f64)>::new(), 0);
    while now() < end && gone < 10 {
        sleep(Duration::from_millis(700));
        let all = windows();
        // between unpacking and installing there can be a moment without a window
        gone = if all.is_empty() && !matches!(child.try_wait(), Ok(None)) { gone + 1 } else { 0 };
        for w in all {
            let Some(bits) = texts(w) else { continue };
            if let Some(p) = bits.iter().find_map(|b| percent(&b.text)) {
                let _ = fs::write(progress(place), p.to_string()); // the first Orange shows it
            }
            if ready(&bits) {
                // Orange starts Android itself, without MuMu's welcome
                unsafe { let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                continue;
            }
            let Some((i, x, y)) = button(&bits) else { continue };
            let (times, last) = pressed.get(&i).copied().unwrap_or_default();
            if times >= 8 || now() - last < 4.0 {
                continue;
            }
            pressed.insert(i, (times + 1, now()));
            click(w, x, y, times % 2 == 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that NetEase did not sign is not brought along, and the folder's name cannot lead elsewhere.
    #[test]
    fn a_foreign_installer_is_refused() {
        let d = std::env::temp_dir().join(format!("orange-bring-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        for foreign in [guard::windows().join("explorer.exe"), std::env::current_exe().unwrap()] {
            assert!(bring(&foreign, &d).is_none(), "{}", foreign.display());
            fs::remove_file(d.join("MuMu-Installer.exe")).unwrap();
        }
        fs::remove_dir_all(d).unwrap();
        assert!(place(&"a1".repeat(16)).is_some());
        assert!(["", "..", r"..\..\x", &format!("..{}", "a".repeat(30))].iter().all(|m| place(m).is_none()));
    }

    #[test]
    fn the_right_button_is_chosen() {
        let page = |t: &[&str]| t.iter().enumerate().map(|(i, t)| look::bit(t, [100, 100 * i as i64, 300, 100 * i as i64 + 40])).collect::<Vec<_>>();
        let name = |t: &[&str]| button(&page(t)).map(|b| (PRESS[b.0], b.1, b.2));
        assert_eq!(name(&["MuMuPlayer", "Kundenspezifische installation", "Jetzt installieren", "Durch Fortfahren stimmen Sie der Nutzungsvereinbarung zu."]), Some(("Jetzt installieren", 200, 220)));
        assert_eq!((percent("Wird heruntergeladen 45 %"), percent("12.7%"), percent("3 MB/s")), (Some(45), Some(12), None));
        assert_eq!(name(&["Installing 45%", "Pause", "Exit"]), None);
        assert!(ready(&page(&["Installation abgeschlossen!", "MuMu starten"])) && !ready(&page(&["Wird installiert...", "Jetzt installieren"])));
    }
}
