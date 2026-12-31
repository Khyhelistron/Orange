//! What keeps others out: addresses compared exactly, programs of Windows by their full path, signatures read by Windows itself,
//! and a folder that only administrators can write to.
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::{AsRawHandle, FromRawHandle, OwnedHandle}},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use tauri::Url;
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        Cryptography::{szOID_ORGANIZATION_NAME, BCryptHash, CertGetNameStringW, BCRYPT_SHA256_ALG_HANDLE, CERT_NAME_ATTR_TYPE},
        WinTrust::*,
        SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{CreateDirectoryW, FILE_SHARE_READ},
    System::{
        Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
        SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW},
        Threading::{GetExitCodeProcess, WaitForSingleObject},
    },
    UI::{
        Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
        WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL},
    },
};

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

// ---------------------------------------------------------------- addresses
/// Same scheme, host and port; nothing that only looks alike.
pub fn same_site(a: &Url, b: &Url) -> bool {
    let (a, b) = (a.origin(), b.origin());
    a.is_tuple() && a == b
}
/// Where Orange's own page may be: inside the program, while developing on the dev server.
pub fn own_page(u: &Url, dev: Option<&Url>) -> bool {
    match dev {
        Some(d) => same_site(u, d) || u.as_str() == "about:blank", // the tests show plain pages too
        None => ["http", "https"].contains(&u.scheme()) && u.host_str() == Some("tauri.localhost") && u.port().is_none(),
    }
}

// ---------------------------------------------------------------- programs of Windows
fn folder(ask: unsafe extern "system" fn(*mut u16, u32) -> u32) -> PathBuf {
    let mut b = [0u16; 300];
    // SAFETY: the size is that of the buffer; the result is the length without the closing zero
    let n = unsafe { ask(b.as_mut_ptr(), b.len() as u32) } as usize;
    PathBuf::from(if n > 0 && n < b.len() { String::from_utf16_lossy(&b[..n]) } else { String::new() })
}
/// A program in Windows' system folder, never one of the same name from anywhere else.
pub fn system(name: &str) -> PathBuf {
    folder(GetSystemDirectoryW).join(name)
}
pub fn windows() -> PathBuf {
    folder(GetSystemWindowsDirectoryW)
}
pub fn powershell() -> PathBuf {
    system(r"WindowsPowerShell\v1.0\powershell.exe")
}

/// A program started through the shell of Windows; with `admin` Windows asks the user first.
pub struct Started(OwnedHandle);
impl Started {
    /// How it ended; None while it runs.
    pub fn end(&self) -> Option<u32> {
        let (h, mut code) = (self.0.as_raw_handle(), 0);
        // SAFETY: the handle belongs to this value and is open
        unsafe { (WaitForSingleObject(h, 0) == 0 && GetExitCodeProcess(h, &mut code) != 0).then_some(code) }
    }
}
pub fn start(exe: &Path, args: &str, admin: bool, hidden: bool) -> Option<Started> {
    let (exe, args, verb) = (wide(exe), wide(args), wide(if admin { "runas" } else { "open" }));
    // a thread of its own: the shell wants COM set up its way
    std::thread::spawn(move || {
        // SAFETY: the texts live until the call returns, and what it opens is handed on to one owner
        unsafe {
            let com = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
            let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
            i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            (i.lpVerb, i.lpFile, i.lpParameters) = (verb.as_ptr(), exe.as_ptr(), args.as_ptr());
            i.nShow = if hidden { SW_HIDE } else { SW_SHOWNORMAL };
            let ok = ShellExecuteExW(&mut i) != 0 && !i.hProcess.is_null();
            if com >= 0 {
                CoUninitialize();
            }
            ok.then(|| Started(OwnedHandle::from_raw_handle(i.hProcess)))
        }
    }).join().ok()?
}

// ---------------------------------------------------------------- files
/// Opens a file for reading and keeps everybody from changing, replacing or deleting it until it is closed.
pub fn hold(p: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(p)
}
/// Whose signature a program carries (the organization in the certificate); None unless Windows finds file and signature intact and trusted.
pub fn signer(p: &Path) -> Option<String> {
    let f = hold(p).or_else(|_| File::open(p)).ok()?; // a running program can be read, but not held
    let name = wide(p);
    // SAFETY: every structure lives until the state is closed below, and what the certificate says is copied before
    unsafe {
        let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: name.as_ptr(), hFile: f.as_raw_handle(), pgKnownSubject: null_mut() };
        let mut d: WINTRUST_DATA = std::mem::zeroed();
        d.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        (d.dwUIChoice, d.fdwRevocationChecks, d.dwUnionChoice, d.dwStateAction) = (WTD_UI_NONE, WTD_REVOKE_NONE, WTD_CHOICE_FILE, WTD_STATEACTION_VERIFY);
        d.Anonymous.pFile = &mut file;
        let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let ok = WinVerifyTrust(null_mut(), &mut how, &mut d as *mut _ as *mut _) == 0;
        let mut who = None;
        if ok {
            let s = WTHelperGetProvSignerFromChain(WTHelperProvDataFromStateData(d.hWVTStateData), 0, 0, 0);
            let c = if s.is_null() { null_mut() } else { WTHelperGetProvCertFromChain(s, 0) };
            if !c.is_null() {
                let mut b = [0u16; 256];
                let n = CertGetNameStringW((*c).pCert, CERT_NAME_ATTR_TYPE, 0, szOID_ORGANIZATION_NAME.cast(), b.as_mut_ptr(), b.len() as u32) as usize;
                who = (n > 1).then(|| String::from_utf16_lossy(&b[..n - 1]));
            }
        }
        d.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut how, &mut d as *mut _ as *mut _);
        who
    }
}
/// The organization's name begins with this word. NetEase signs through several of its companies, so the rest may differ.
fn is_from(org: &str, maker: &str) -> bool {
    org.split(|c: char| !c.is_alphanumeric()).next().is_some_and(|w| w.eq_ignore_ascii_case(maker))
}
pub fn signed_by(p: &Path, makers: &[&str]) -> bool {
    signer(p).is_some_and(|o| makers.iter().any(|m| is_from(&o, m)))
}
/// SHA-256 as text.
pub fn print(p: &Path) -> Option<String> {
    let (all, mut out) = (std::fs::read(p).ok()?, [0u8; 32]);
    // SAFETY: both buffers are passed with their own sizes
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, all.as_ptr(), all.len().try_into().ok()?, out.as_mut_ptr(), 32) } == 0;
    ok.then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Administrators and Windows may do everything, other users may read, nothing is inherited. The owner counts too: he could change the rights.
const RIGHTS: &str = "O:BAG:BAD:PAI(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;0x1200a9;;;BU)";
/// Makes a folder that belongs to the administrators from its first moment. Fails when there is one already.
pub fn admin_folder(p: &Path) -> io::Result<()> {
    folder_with(p, RIGHTS)
}
fn folder_with(p: &Path, rights: &str) -> io::Result<()> {
    let (p, rights, mut sd) = (wide(p), wide(rights), null_mut());
    // SAFETY: Windows allocates the descriptor, it is used once and freed
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(rights.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut()) == 0 {
            return Err(io::Error::last_os_error());
        }
        let a = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd, bInheritHandle: 0 };
        let r = if CreateDirectoryW(p.as_ptr(), &a) == 0 { Err(io::Error::last_os_error()) } else { Ok(()) };
        LocalFree(sd);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn only_the_very_same_site_counts() {
        let real = url("https://developer.clashroyale.com");
        assert!(same_site(&url("https://developer.clashroyale.com/#/login"), &real) && same_site(&url("https://developer.clashroyale.com:443/x?y"), &real));
        for u in ["http://developer.clashroyale.com/", "https://developer.clashroyale.com.evil.example/", "https://evil.example/developer.clashroyale.com", "https://clashroyale.com/",
            "https://developer.clashroyale.com:8443/", "https://developer.clashroyale.com@evil.example/", "about:blank", "data:text/html,x", "file:///C:/x.html"] {
            assert!(!same_site(&url(u), &real), "{u}");
        }
        assert!(!same_site(&url("data:text/html,x"), &url("data:text/html,x")));
    }

    #[test]
    fn the_window_stays_with_its_own_page() {
        let dev = url("http://localhost:5179");
        assert!(own_page(&url("http://tauri.localhost/index.html"), None) && own_page(&url("http://localhost:5179/"), Some(&dev)));
        for u in ["file:///C:/bild.png", "https://example.org/", "http://tauri.localhost.example.org/", "http://tauri.localhost:81/", "http://localhost:5179/", "about:blank", "data:text/html,x"] {
            assert!(!own_page(&url(u), None), "{u}");
        }
        assert!(!own_page(&url("http://localhost:5180/"), Some(&dev)) && !own_page(&url("file:///C:/bild.png"), Some(&dev)));
    }

    #[test]
    fn programs_of_windows_have_a_full_path() {
        for p in [system("tasklist.exe"), system("rundll32.exe"), system("shutdown.exe"), powershell(), windows().join("explorer.exe")] {
            assert!(p.is_absolute() && p.is_file(), "{}", p.display());
        }
    }

    /// Nobody starts a program by its bare name, and what is there for tests only stays out of the released program.
    #[test]
    fn the_source_keeps_to_the_rules() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let (bare, test_only) = (regex::Regex::new(r#"(?:Command::new|run)\(\s*(?:Path::new\()?"[^"\\/]+"|Start-Process (?:'|\w)"#).unwrap(), regex::Regex::new(r#"env::var(?:_os)?\("ORANGE_"#).unwrap());
        // a switch counts only together with the debug version, not beside it
        let only_debug = |l: &str| l.contains("cfg!(debug_assertions)") && !l.contains("!cfg!(debug_assertions)") && !l.contains("cfg!(debug_assertions) ||");
        assert!(only_debug(r#"cfg!(debug_assertions) && env::var("ORANGE_X")"#) && !only_debug(r#"cfg!(debug_assertions) || env::var("ORANGE_X")"#) && !only_debug(r#"env::var("ORANGE_X")"#));
        for was in [r#"run(Path::new("powershell.exe"), &["-NoProfile"])"#, r#"Command::new("rundll32.exe")"#, "try{Start-Process shutdown -ArgumentList $a"] {
            assert!(bare.is_match(was), "{was}");
        }
        let mut bad = vec![];
        for f in fs::read_dir(&src).unwrap().chain(fs::read_dir(src.join("setup")).unwrap()).flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs") && !p.ends_with("guard.rs")) {
            let code = fs::read_to_string(&f).unwrap();
            let code = code.split("#[cfg(test)]\nmod tests").next().unwrap().split("#[cfg(test)]\r\nmod tests").next().unwrap();
            for (i, l) in code.lines().enumerate() {
                if bare.is_match(l) || test_only.is_match(l) && !only_debug(l) {
                    bad.push(format!("{}:{} {}", f.file_name().unwrap().to_string_lossy(), i + 1, l.trim()));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn a_changed_program_has_no_signer() {
        let real = windows().join("explorer.exe");
        assert_eq!(signer(&real).as_deref(), Some("Microsoft Corporation"));
        assert!(signed_by(&real, &["microsoft"]) && !signed_by(&real, &["netease", "google"]));
        let copy = std::env::temp_dir().join(format!("orange-signer-{}.exe", std::process::id()));
        let mut b = fs::read(&real).unwrap();
        let at = b.len() / 2;
        b[at] ^= 1;
        fs::write(&copy, &b).unwrap();
        assert_eq!(signer(&copy), None);
        assert_ne!(print(&copy), print(&real));
        fs::write(&copy, b"abc").unwrap();
        assert_eq!(print(&copy).as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(signer(&copy), None);
        fs::remove_file(copy).unwrap();
        assert!(is_from("Netease Interactive Entertainment Pte. Ltd.", "netease") && is_from("NetEase(Hangzhou) Network Co., Ltd", "netease"));
        assert!(!is_from("Not Netease GmbH", "netease") && !is_from("Neteasex", "netease") && !is_from("", "netease"));
    }

    #[test]
    fn a_held_file_cannot_be_exchanged() {
        let d = std::env::temp_dir().join(format!("orange-hold-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (f, other) = (d.join("a.exe"), d.join("b.exe"));
        fs::write(&f, "gut").unwrap();
        fs::write(&other, "boese").unwrap();
        let held = hold(&f).unwrap();
        assert!(fs::write(&f, "boese").is_err() && fs::remove_file(&f).is_err() && fs::rename(&other, &f).is_err() && fs::rename(&f, d.join("c.exe")).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "gut");
        drop(held);
        fs::rename(&other, &f).unwrap();
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_admin_folder_is_closed_to_others() {
        // the owner can only be set by an administrator; everything else is the same
        let rights = RIGHTS.split_once("D:").unwrap().1;
        let d = std::env::temp_dir().join(format!("orange-admin-{}", std::process::id()));
        folder_with(&d, &format!("D:{rights}")).unwrap();
        assert!(folder_with(&d, &format!("D:{rights}")).is_err()); // a folder that somebody put there before is refused
        let write = fs::write(d.join("x.dll"), "boese");
        fs::remove_dir(&d).unwrap();
        assert!(write.is_err() || std::env::var_os("ORANGE_TEST_ADMIN").is_some(), "every user can write there");
    }

    #[test]
    fn started_programs_report_their_end() {
        let s = start(&system("cmd.exe"), "/c exit 3", false, true).unwrap();
        for _ in 0..100 {
            if let Some(c) = s.end() {
                assert_eq!(c, 3);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("no end");
    }
}
