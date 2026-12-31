//! Schutz der Modelle in weitergegebenen Fassungen.
//!
//! In einer weitergegebenen Fassung liegt kein Modell, und es wird auch nie eines auf die Platte
//! geschrieben. Vor jedem Botstart lädt die App das Modell frisch beim Dienst des Besitzers
//! (`modell/holen`), über die eigene abgesicherte Sitzung des Kontos. Der Dienst gibt es nur
//! einem gültigen Konto (und, wo so vermerkt, nur mit Pro) und zählt die Geräte je Konto.
//!
//! Das Modell bleibt allein im Arbeitsspeicher und wird dem Bot durch eine Leitung gereicht
//! (bot.rs). Es steht nie als Datei da, auch nicht verschlüsselt: Es gibt nichts zu kopieren und
//! nichts, was nach einer Frist übrig bliebe. Ohne Netz startet der Bot nicht — zum Spielen
//! braucht die App jedes Mal kurz den Dienst. Wer das Modell holen will, müsste es aus dem
//! laufenden Speicher auslesen, nicht einfach eine Datei nehmen.
//!
//! Die Besitzerfassung hat das Modell im Klartext daneben und kommt hier nie vorbei.

use crate::{
    login,
    msg,
    store::{data_dir, log, Msg},
};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}};

/// Der Klartext eines Checkpoints, zum Durchreichen an den Bot — nie auf der Platte.
/// Besitzerfassung: die offene Datei. Sonst: bei jedem Start frisch beim Dienst holen.
pub fn checkpoint(ckpt: &Path) -> Result<Vec<u8>, Msg> {
    if ckpt.is_file() {
        return fs::read(ckpt).map_err(|_| msg!("no_bot"));
    }
    let name = model_name(ckpt);
    match login::fetch("modell/holen", json!({ "name": name })) {
        Ok(plain) => Ok(plain),
        Err(e) => {
            log("modell", &format!("Modell {name} nicht bekommen: {}", e.msg().k));
            Err(e.msg())
        }
    }
}

/// Gibt es für diesen Checkpoint ein Modell — als offene Datei oder über den Dienst?
pub fn present(ckpt: &Path) -> bool {
    ckpt.is_file() || login::passed_on()
}

/// Nur die Besitzerfassung hat den Klartext daneben; nur dann darf ohne Anmeldung gespielt werden.
pub fn is_plain(ckpt: &Path) -> bool {
    ckpt.is_file()
}

/// Der Name, unter dem der Dienst das Modell führt: der Dateiname ohne `.pt`.
fn model_name(ckpt: &Path) -> String {
    ckpt.file_name().map(|n| n.to_string_lossy().trim_end_matches(".pt").to_string()).unwrap_or_default()
}

// ---------------------------------------------------------------- Seh-Modelle (YOLO, über Dateipfad)

/// Die Seh-Modelle, die der Bot über einen Dateipfad lädt (YOLO kann nur von einer Datei lesen),
/// mit der Umgebungsvariable, über die der Bot sie findet. In der Besitzerfassung liegen sie offen
/// daneben; in einer weitergegebenen Fassung holt die App sie pro Konto beim Dienst und legt sie
/// für die Laufzeit in einen Ordner, der nach dem Lauf gelöscht wird. Das ist schwächer als beim
/// Spielmodell (kurz als Datei da, nicht nur im RAM), aber sie liegen nie dauerhaft im Klartext.
const VISION: &[(&str, &str)] = &[("UNITS_WEIGHTS", "clashai_yolo11s_ft11"), ("BARS_WEIGHTS", "bars_v1")];

/// Holt die Seh-Modelle beim Dienst in einen frischen Ordner dieses Bots und nennt die Pfade je
/// Umgebungsvariable. Gibt den Ordner zum späteren Löschen zurück. Nur für die weitergegebene Fassung.
pub fn vision_to_temp(id: &str) -> Result<(PathBuf, Vec<(&'static str, PathBuf)>), Msg> {
    let dir = data_dir().join("sicht-tmp").join(id);
    let _ = fs::remove_dir_all(&dir); // nichts aus einem früheren Lauf liegen lassen
    fs::create_dir_all(&dir).map_err(|_| msg!("no_bot"))?;
    let mut envs = Vec::new();
    for (var, name) in VISION {
        match login::fetch("modell/holen", json!({ "name": name })) {
            Ok(bytes) => {
                let p = dir.join(format!("{name}.pt"));
                if fs::write(&p, &bytes).is_err() {
                    let _ = fs::remove_dir_all(&dir);
                    return Err(msg!("no_bot"));
                }
                envs.push((*var, p));
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                log("modell", &format!("Modell {name} nicht bekommen: {}", e.msg().k));
                return Err(e.msg());
            }
        }
    }
    Ok((dir, envs))
}

/// Löscht den Laufzeit-Ordner der Seh-Modelle wieder.
pub fn vision_clear(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- Befehl, ein Modell zu prüfen (Besitzer)

/// `orange modell pruefen <modell.pt>`: nennt die Größe einer Modelldatei, bevor der Besitzer sie
/// mit `orange-admin modell hinzufuegen` auf den Dienst legt (server/README.md). Läuft vor allem
/// anderen, nur auf dem Rechner des Besitzers.
pub fn admin_cli() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let ["modell", "pruefen", file] = &args.get(1..4)?.iter().map(String::as_str).collect::<Vec<_>>()[..] else {
        return None;
    };
    Some(match fs::metadata(file) {
        Ok(m) if m.len() > 0 => {
            println!("{file}: {} MB", m.len() / (1 << 20));
            0
        }
        _ => {
            eprintln!("Datei nicht lesbar: {file}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_model_name_is_the_file_without_pt() {
        assert_eq!(model_name(&PathBuf::from("a/b/hog26-specialist2.pt")), "hog26-specialist2");
        assert_eq!(model_name(&PathBuf::from("league-v4.pt")), "league-v4");
    }

    #[test]
    fn a_plain_checkpoint_is_the_owners() {
        let dir = std::env::temp_dir().join(format!("orange-ckpt-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let there = dir.join("da.pt");
        fs::write(&there, b"modell").unwrap();
        assert!(is_plain(&there) && present(&there));
        let missing = dir.join("weg.pt");
        assert!(!is_plain(&missing)); // keine offene Datei: das wäre der Weg über den Dienst
        let _ = fs::remove_dir_all(dir);
    }
}
