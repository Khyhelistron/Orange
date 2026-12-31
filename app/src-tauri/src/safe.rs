//! Secrets lie in the safe of Windows (Credential Manager), where only this user can read them; never in a file.
use std::{path::Path, ptr::null_mut, slice::from_raw_parts};
use windows_sys::Win32::Security::Credentials::*;

/// The name of an entry. Test versions run side by side, each with its own data folder, and never touch the real entries.
pub fn name(what: &str, at: &Path) -> String {
    if cfg!(debug_assertions) { format!("Orange (Test): {what}, {}", at.display()) } else { format!("Orange: {what}") }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn put(name: &str, text: &str) -> bool {
    let (mut n, mut u) = (wide(name), wide("Orange"));
    // SAFETY: all pointers belong to buffers that live until the call returns, the size is that of the text
    unsafe {
        let mut c: CREDENTIALW = std::mem::zeroed();
        (c.Type, c.TargetName, c.UserName, c.Persist) = (CRED_TYPE_GENERIC, n.as_mut_ptr(), u.as_mut_ptr(), CRED_PERSIST_LOCAL_MACHINE);
        (c.CredentialBlob, c.CredentialBlobSize) = (text.as_ptr() as *mut u8, text.len() as u32);
        CredWriteW(&c, 0) != 0
    }
}
pub fn get(name: &str) -> Option<String> {
    let mut c: *mut CREDENTIALW = null_mut();
    // SAFETY: Windows fills `c` on success; it is read before it is freed, and an empty entry has no text to point to
    unsafe {
        if CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 {
            return None;
        }
        let (p, n) = ((*c).CredentialBlob, (*c).CredentialBlobSize as usize);
        let t = if p.is_null() { None } else { String::from_utf8(from_raw_parts(p, n).to_vec()).ok() };
        CredFree(c as *const _);
        t
    }
}
pub fn forget(name: &str) {
    // SAFETY: plain call with a zero-terminated name
    unsafe { CredDeleteW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0) };
}
