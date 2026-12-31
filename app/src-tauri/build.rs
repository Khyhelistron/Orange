use std::{env, fs, path::Path};

fn main() {
    // tauri_build does not watch the icons itself: without this line the program keeps its first icon for ever
    println!("cargo:rerun-if-changed=icons");
    login();
    tauri_build::build()
}

/// ORANGE_LOGIN_CONFIG names the file of the sign-in service (server/README.md). It becomes a part of the program, which then lets nobody in without a code.
/// Without it: the owner's version, without signing in.
fn login() {
    println!("cargo:rerun-if-env-changed=ORANGE_LOGIN_CONFIG");
    let text = env::var_os("ORANGE_LOGIN_CONFIG").map_or(String::new(), |p| {
        println!("cargo:rerun-if-changed={}", Path::new(&p).display());
        let text = fs::read_to_string(&p).expect("ORANGE_LOGIN_CONFIG ist nicht lesbar");
        let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("ORANGE_LOGIN_CONFIG ist kein JSON");
        let s = |k: &str| v[k].as_str().is_some_and(|s| !s.trim().is_empty());
        assert!(s("host") && s("name") && s("cert") && v["port"].is_u64(), "ORANGE_LOGIN_CONFIG braucht host, port, name und cert");
        // "false" in quotes would lock the owner out, or worse, be read as something else one day
        assert!(v.get("required").is_none_or(|r| r.is_boolean()), "ORANGE_LOGIN_CONFIG: required muss true oder false sein");
        assert!(!text.contains("PRIVATE KEY"), "ORANGE_LOGIN_CONFIG enthält einen geheimen Schlüssel");
        text
    });
    fs::write(Path::new(&env::var_os("OUT_DIR").unwrap()).join("login.json"), text).unwrap();
}
