//! Trophies from the official Clash Royale API, through the RoyaleAPI proxy: a key made for its address works from any home line.
use crate::{
    msg,
    store::{now, Msg},
};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path, time::Duration};

const API: &str = "https://proxy.royaleapi.dev/v1";
const PROXY: &str = "45.79.218.79"; // RoyaleAPI's published address: a key has to name who may use it

/// An address that only the tests may replace by a stand-in.
pub fn address(env: &str, real: &str) -> String {
    std::env::var(env).ok().filter(|_| cfg!(debug_assertions)).unwrap_or(real.into())
}
/// Supercell's page for keys. The user signs in there in a window of its own; Orange never sees the password.
pub fn portal() -> String {
    address("ORANGE_PORTAL_URL", "https://developer.clashroyale.com")
}
/// Makes the key with the session of that window, or takes the one it made before. None while nobody is signed in.
pub fn make_key(cookies: &str) -> Option<String> {
    let ask = |what: &str, body: Value| -> Option<Value> {
        let mut r = agent(20).post(format!("{}/api/apikey/{what}", portal())).header("Cookie", cookies).send_json(body).ok()?;
        (r.status().as_u16() == 200).then(|| r.body_mut().read_json().ok())?
    };
    let all = ask("list", json!({}))?;
    let ours = |k: &&Value| k["name"] == "Orange" && k["cidrRanges"].as_array().is_some_and(|c| c.iter().any(|a| a.as_str().is_some_and(|a| a.starts_with(PROXY))));
    let text = |v: &Value| v.as_str().filter(|k| !k.is_empty()).map(str::to_string);
    all["keys"].as_array()?.iter().find(ours).and_then(|k| text(&k["key"])).or_else(|| {
        text(&ask("create", json!({"name": "Orange", "description": "Trophies", "cidrRanges": [PROXY], "scopes": null}))?["key"]["key"])
    })
}

pub fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(secs))).http_status_as_error(false).build().into()
}

/// Supercell tags use 14 characters; the letter O is always a zero.
pub fn norm_tag(tag: &str) -> Option<String> {
    let t = tag.trim().trim_start_matches('#').to_uppercase().replace('O', "0");
    (t.len() >= 3 && t.chars().all(|c| "0289PYLQGRJCUV".contains(c))).then_some(t)
}

/// What Supercell says about a player; `more`: "" or "/battlelog".
pub fn ask(tag: &str, more: &str, key: &str) -> Result<Value, Msg> {
    if key.is_empty() {
        return Err(msg!("no_key"));
    }
    let tag = norm_tag(tag).ok_or(msg!("bad_tag"))?;
    let mut r = agent(15).get(format!("{}/players/%23{tag}{more}", address("ORANGE_API_URL", API))).header("Authorization", format!("Bearer {key}")).call().map_err(|_| msg!("no_net"))?;
    match r.status().as_u16() {
        200 => r.body_mut().read_json().map_err(|_| msg!("no_net")),
        403 => Err(msg!("bad_key")),
        404 => Err(msg!("bad_tag")),
        c => Err(msg!("api_error", n = c)),
    }
}
pub fn player(tag: &str, key: &str) -> Result<Value, Msg> {
    let d = ask(tag, "", key)?;
    let deck: Vec<&Value> = d["currentDeck"].as_array().into_iter().flatten().map(|c| &c["name"]).collect();
    Ok(json!({"tag": norm_tag(tag), "name": d["name"], "trophies": d["trophies"], "best": d["bestTrophies"], "arena": d["arena"]["name"], "deck": deck}))
}

/// One measurement more; the start screen draws its line from these.
pub fn note(dir: &Path, p: &Value) {
    if let (Some(t), Ok(mut f)) = (p["trophies"].as_i64(), fs::OpenOptions::new().create(true).append(true).open(dir.join("trophies.jsonl"))) {
        let _ = writeln!(f, "{}", json!({"ts": now() as i64, "trophies": t}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags() {
        assert_eq!(norm_tag(" #2pyo8 ").as_deref(), Some("2PY08"));
        assert_eq!(norm_tag("#ABC"), None);
        assert_eq!(norm_tag("../x"), None);
    }
}
