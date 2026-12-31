//! The user's own skins: one file each in the data folder. What is inside a skin is checked by the page (skin.ts); here only names, sizes and places matter.
use crate::{app::app, login, msg, store::{data_dir, Msg}, sync};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use tauri_plugin_dialog::DialogExt;

const MAX: usize = 40_000_000;
const MANY: usize = 200;

/// Only small letters and digits, so a name can never lead out of the folder.
pub fn sane(name: &str) -> bool {
    !name.is_empty() && name.len() <= 24 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}
fn file(id: &str) -> Option<PathBuf> {
    sane(id).then(|| data_dir().join("skins").join(format!("{id}.json")))
}
fn read(p: PathBuf) -> Option<Value> {
    if fs::metadata(&p).ok()?.len() > MAX as u64 {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(p).ok()?).ok().filter(Value::is_object)
}

/// Whether pictures, sounds and letters in it are what the kit writes: the same bounds as `harmless` in skin.ts. A small file can unpack to something huge.
/// What the values of the skin are the page looks at itself, whenever it reads one (`clean`).
pub fn harmless(packed: &Value) -> bool {
    let known = |s: &Value| s["light"].is_object() || s["dark"].is_object();
    packed["orange"] == 1 && known(&packed["skin"]) && packed["assets"].as_object().is_some_and(|a| a.len() <= 20 && a.iter().all(|(k, v)| sane(k) && v.as_str().is_some_and(asset)))
}
fn asset(url: &str) -> bool {
    let Some((mime, data)) = url.strip_prefix("data:").and_then(|u| u.split_once(";base64,")) else { return false };
    if !data.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)) {
        return false;
    }
    let Some(b) = data.get(..80).and_then(|d| STANDARD.decode(d).ok()) else { return false };
    let (u16, u24) = (|i: usize| b[i] as u32 | (b[i + 1] as u32) << 8, |i: usize| b[i] as u32 | (b[i + 1] as u32) << 8 | (b[i + 2] as u32) << 16);
    match mime {
        "font/woff2" => b.starts_with(b"wOF2"),
        "font/otf" => b.starts_with(b"OTTO"),
        "font/ttf" => b.starts_with(&[0, 1, 0, 0]) || b.starts_with(b"true"),
        "audio/wav" => data.len() < 2_050_000 && b.starts_with(b"RIFF") && b[8..16] == *b"WAVEfmt " && u16(20) == 1 && u16(22) <= 2 && u24(24) == 48000 && b[27] == 0 && u16(34) == 16,
        "image/webp" if b.starts_with(b"RIFF") && b[8..12] == *b"WEBP" => {
            let (w, h) = match &b[12..16] {
                b"VP8 " => (u16(26) & 0x3fff, u16(28) & 0x3fff),
                b"VP8L" => { let l = u24(21) | (b[24] as u32) << 24; ((l & 0x3fff) + 1, (l >> 14 & 0x3fff) + 1) }
                b"VP8X" if b[20] & 2 == 0 => (u24(24) + 1, u24(27) + 1),
                _ => return false,
            };
            (1..=2560).contains(&w) && (1..=2560).contains(&h)
        }
        _ => false,
    }
}

/// All own skins, without the pictures and sounds they carry.
#[tauri::command(async)]
pub fn skins() -> Vec<Value> {
    let mut all: Vec<_> = fs::read_dir(data_dir().join("skins")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    all.sort();
    all.into_iter().take(MANY).filter_map(|p| {
        let id = p.file_stem()?.to_str()?.to_string();
        let Some(mut s) = read(p.clone()).map(|mut v| v["skin"].take()).filter(Value::is_object) else {
            let _ = fs::rename(&p, p.with_extension("defekt")); // put aside, so that it is neither shown nor lost
            return None;
        };
        s["id"] = json!(id);
        sane(&id).then_some(s)
    }).collect()
}

/// One picture, sound or font of a skin as a data URL.
#[tauri::command(async)]
pub fn skin_file(id: String, name: String) -> Option<String> {
    read(file(&id)?)?["assets"][name].as_str().map(str::to_string)
}

#[tauri::command(async)]
pub fn skin_put(skin: Value) -> Result<(), Msg> {
    let p = skin["skin"].get("id").and_then(Value::as_str).and_then(file).ok_or(msg!("not_saved"))?;
    let text = skin.to_string();
    let dir = p.parent().unwrap();
    let _ = fs::create_dir_all(dir);
    let full = !p.exists() && fs::read_dir(dir).map(|d| d.count() >= MANY).unwrap_or(false);
    if text.len() > MAX || full {
        return Err(msg!("sk_too_big"));
    }
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, &p)).map_err(|_| msg!("not_saved"))
}

#[tauri::command(async)]
pub fn skin_del(id: String) {
    if let Some(p) = file(&id) {
        if sync::keeps() {
            let _ = fs::write(p.with_extension("weg"), ""); // the other PCs hear of it, only then this goes too
        }
        let _ = fs::remove_file(p);
        sync::nudge();
    }
}
/// Which skin is being built right now: it is left alone meanwhile.
#[tauri::command(async)]
pub fn skin_open(id: Option<String>) {
    sync::open(id);
}

// ---------------------------------------------------------------- sharing by a short code
fn plain_code(code: &str) -> Option<String> {
    let c: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    (c.len() == 8 && c.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(c)
}
/// The service gives the same skin the same code again.
#[tauri::command(async)]
pub fn share_put(skin: Value) -> Result<String, Msg> {
    if skin.to_string().len() > sync::MAX {
        return Err(msg!("sh_big"));
    }
    if !harmless(&skin) {
        return Err(msg!("sk_bad"));
    }
    let r = login::ask_big("share/put", json!({ "data": skin })).map_err(no)?;
    r["code"].as_str().and_then(plain_code).ok_or(msg!("login_offline"))
}
fn no(f: login::Failure) -> Msg {
    match &f {
        login::Failure::No(why, _) if why == "quota" => msg!("sh_full"),
        login::Failure::No(why, _) if why == "too_large" => msg!("sh_big"),
        login::Failure::No(why, _) if why == "bad_code" => msg!("sh_none"),
        login::Failure::Out => msg!("sh_needs"),
        _ => f.msg(),
    }
}
/// A skin somebody has shared. The page builds a sound one out of it, as it does with a file.
#[tauri::command(async)]
pub fn share_get(code: String) -> Result<Value, Msg> {
    let code = plain_code(&code).ok_or(msg!("sh_none"))?;
    let r = login::ask("share/get", json!({ "code": code })).map_err(no)?;
    if r["data"].to_string().len() > sync::MAX || !harmless(&r["data"]) {
        return Err(msg!("sk_bad"));
    }
    Ok(json!({"data": r["data"], "by": r["by"]}))
}
#[tauri::command(async)]
pub fn share_list() -> Result<Vec<Value>, Msg> {
    let r = login::ask("share/list", json!({})).map_err(no)?;
    Ok(r["skins"].as_array().into_iter().flatten().filter(|x| x["code"].is_string()).map(|x| json!({"code": x["code"], "name": x["name"]})).collect())
}
#[tauri::command(async)]
pub fn share_remove(code: String) -> Result<(), Msg> {
    login::ask("share/remove", json!({ "code": plain_code(&code).ok_or(msg!("sh_none"))? })).map(|_| ()).map_err(no)
}

/// Asks where to, then writes the text there. False when the user changed their mind.
#[tauri::command(async)]
pub fn save_file(name: String, kind: String, content: String) -> Result<bool, Msg> {
    let ext = if ["orange", "json", "csv"].contains(&kind.as_str()) { kind } else { "txt".into() };
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(40).collect();
    let Some(p) = app().h.dialog().file().add_filter(&ext, &[ext.as_str()]).set_file_name(format!("{}.{ext}", if name.trim().is_empty() { "Orange" } else { name.trim() })).blocking_save_file().and_then(|p| p.into_path().ok()) else { return Ok(false) };
    fs::write(p, content).map(|_| true).map_err(|_| msg!("not_saved"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strangers_files_are_what_the_kit_writes() {
        let with = |mime: &str, head: &[u8]| { let mut b = head.to_vec(); b.resize(90, 0); json!({"orange": 1, "skin": {"light": {}}, "assets": {"f1": format!("data:{mime};base64,{}", STANDARD.encode(b))}}) };
        let webp = |kind: &[u8], rest: &[u8]| [b"RIFF\0\0\0\0WEBP", kind, &[0; 4], rest].concat();
        let wav = |rate: u32, bits: u8| [&b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0"[..], &rate.to_le_bytes(), &[0; 6], &[bits, 0]].concat();
        let vp8 = |w: u16, h: u16| webp(b"VP8 ", &[&[0; 6][..], &w.to_le_bytes(), &h.to_le_bytes()].concat());
        for good in [with("image/webp", &vp8(2560, 1440)), with("image/webp", &webp(b"VP8X", &[0, 0, 0, 0, 0xff, 9, 0, 9, 0, 0])), with("audio/wav", &wav(48000, 16)), with("font/woff2", b"wOF2"), json!({"orange": 1, "skin": {"dark": {}}, "assets": {}})] {
            assert!(harmless(&good), "{good}");
        }
        for bad in [with("image/webp", &vp8(9000, 10)), with("image/webp", &vp8(0, 10)), with("image/webp", &webp(b"VP8X", &[2, 0, 0, 0, 9, 9, 0, 9, 0, 0])), with("image/webp", &webp(b"VP8X", &[0, 0, 0, 0, 0xff, 0xff, 0, 9, 0, 0])), with("audio/wav", &wav(192000, 16)), with("audio/wav", &wav(48000, 24)),
            with("image/png", b"\x89PNG"), with("image/svg+xml", b"<svg"), with("font/woff2", b"<svg"), with("text/html", b"<html>"),
            json!({"orange": 1, "skin": {"light": {}}, "assets": {"f1": "data:font/ttf;base64,AAAA"}}), json!({"orange": 1, "skin": {"light": {}}, "assets": {"f1": "https://boese"}}), json!({"orange": 1, "skin": {"light": {}}, "assets": {"../x": ""}}), json!({"orange": 1, "skin": {}, "assets": {}}), json!({"skin": {"light": {}}}), json!(3)] {
            assert!(!harmless(&bad), "{bad}");
        }
        assert_eq!((plain_code(" abcd-2345 ").as_deref(), plain_code("ABCD234"), plain_code("ABCD/345")), (Some("ABCD2345"), None, None));
    }

    #[test]
    fn a_skin_comes_back_and_its_name_stays_in_the_folder() {
        for bad in ["", "../x", "a.b", "A", "c:x", "abcdefghijklmnopqrstuvwxy"] {
            assert!(file(bad).is_none(), "{bad}");
        }
        for bad in [json!({"skin": {"id": "../boese"}}), json!({"skin": 3}), json!([]), json!("x")] {
            assert!(skin_put(bad).is_err());
        }
        let _ = fs::create_dir_all(data_dir().join("skins"));
        for (n, bad) in ["[1]", "{", "{\"skin\": 3}", "3"].iter().enumerate() {
            let p = file(&format!("kaputt{n}")).unwrap();
            fs::write(&p, bad).unwrap();
            assert!(!skins().iter().any(|s| s["id"] == format!("kaputt{n}").as_str()));
            assert!(!p.exists() && p.with_extension("defekt").exists(), "{bad}");
            fs::write(&p, bad).unwrap();
            assert_eq!(skin_file(format!("kaputt{n}"), "b".into()), None);
            for x in ["json", "defekt"] { let _ = fs::remove_file(p.with_extension(x)); }
        }
        skin_put(json!({"orange": 1, "skin": {"id": "probe1", "name": "Probe"}, "assets": {"b": "data:image/png;base64,AAAA"}})).unwrap();
        let mine = skins().into_iter().find(|s| s["id"] == "probe1").unwrap();
        assert_eq!(mine["name"], "Probe");
        assert!(mine.get("assets").is_none());
        assert_eq!(skin_file("probe1".into(), "b".into()).unwrap(), "data:image/png;base64,AAAA");
        assert!(skin_file("probe1".into(), "x".into()).is_none());
        skin_del("probe1".into());
        assert!(!skins().iter().any(|s| s["id"] == "probe1"));
    }
}
