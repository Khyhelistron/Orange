//! What happened to an account while nobody was looking: every notice it has given, and the match worth watching.
use crate::{
    bot::Bot,
    course,
    matches::{self, read_lines},
    msg,
    store::{now, write, Msg},
};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

const KEEP: usize = 5000;

pub fn note(dir: &Path, m: &Msg) {
    let p = dir.join("ereignisse.jsonl");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{}", json!({"ts": now() as i64, "k": m.k, "a": m.a}));
    }
    if fs::metadata(&p).is_ok_and(|m| m.len() > 1_000_000) {
        let all = read_lines(&p);
        let text: String = all[all.len().saturating_sub(KEEP)..].iter().map(|l| format!("{l}\n")).collect();
        let _ = write(&p, text.as_bytes());
    }
}

/// Why a won match is worth watching: won from far behind, with the last tower, or with hardly a tower left.
pub fn why(row: &Value, course: &Value) -> Option<Msg> {
    let n = |k: &str, none: f64| course[k].as_f64().unwrap_or(none);
    if n("back", 0.0) >= 1000.0 {
        Some(msg!("won_back"))
    } else if n("last", 0.0) >= 160.0 && row["ticks"].as_f64() >= Some(3400.0) {
        Some(msg!("won_last"))
    } else {
        (n("weak", 9999.0) <= 400.0).then(|| msg!("won_close"))
    }
}

impl Bot {
    /// Everything since `since`; None when nothing has happened.
    pub fn away(&self, since: f64) -> Option<Value> {
        let rows: Vec<Value> = self.rows().iter().filter(|r| matches::ended(r).is_some_and(|t| t >= since)).cloned().collect();
        let all: Vec<Value> = read_lines(&self.dir.join("ereignisse.jsonl")).into_iter().filter(|e| e["ts"].as_f64() >= Some(since)).collect();
        if rows.is_empty() && all.is_empty() {
            return None;
        }
        let sum = matches::summarize(&rows);
        let courses = course::text(&self.dir.join("verlauf.jsonl")); // once for all of them, after days away that are hundreds
        let best = rows.iter().filter(|r| r["result"] == "win").map(|r| (r, course::weights(r, &courses))).max_by(|a, b| a.1["back"].as_f64().unwrap_or(0.0).total_cmp(&b.1["back"].as_f64().unwrap_or(0.0)));
        let events: Vec<Value> = all.iter().rev().take(50).rev().map(|e| json!({"ts": e["ts"], "text": {"k": e["k"], "a": e["a"]}})).collect();
        Some(json!({
            "since": since as i64, "wins": sum["wins"], "losses": sum["losses"], "draws": sum["draws"], "events": events,
            "best": best.map(|(r, c)| json!({"date": r["date"], "t": r["t"], "why": why(r, &c)})),
        }))
    }
}

/// What the last five matches say about the bot itself: silent at the end, too slow, taps that get lost.
/// `quiet`: seconds without a card at the end of each of them. Slow means slower than two pictures a second and than this computer usually is.
pub fn odd(rows: &[Value], quiet: &[f64]) -> Option<Msg> {
    let last = rows.get(rows.len().checked_sub(5)?..)?;
    let silent = quiet.iter().filter(|q| **q >= 30.0).count();
    if silent >= 3 {
        return Some(msg!("odd"));
    }
    let sum = |k: &str| last.iter().filter_map(|r| r[k].as_i64()).sum::<i64>();
    let (ok, lost) = (sum("tap_ok"), sum("tap_fail"));
    if ok + lost >= 20 && lost * 5 >= ok + lost {
        return Some(msg!("odd"));
    }
    let pace = |r: &[Value]| { let mut v: Vec<f64> = r.iter().filter_map(|r| Some(r["frames"].as_f64()? / matches::seconds(r).max(1.0))).collect(); v.sort_by(f64::total_cmp); (v.len(), v.get(v.len() / 2).copied().unwrap_or(0.0)) };
    let ((n, is), (many, usual)) = (pace(last), pace(&rows[rows.len().saturating_sub(55)..rows.len() - 5]));
    (n == 5 && many >= 10 && is < 2.0 && is < usual * 0.6).then(|| msg!("odd"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{battles, course};

    /// The night of design/ideen/nutzer.md, with the real matches and traces.
    #[test]
    fn the_match_worth_watching_and_the_warnings_of_that_night() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl");
        if !p.exists() {
            return;
        }
        let rows = matches::read(&p, &battles::read(Path::new("none")));
        let of = |r: &Value| course::detail(r, &[], Path::new("none"), Some(&p.with_file_name("trace.jsonl")));
        let night: Vec<&Value> = rows.iter().filter(|r| { let k = matches::key(r); let at = format!("{} {}", k.0, k.1); r["result"] == "win" && ("2026-12-11 17:41"..="2026-12-12 13:43").contains(&at.as_str()) }).collect();
        let found: Vec<(String, f64, String)> = night.iter().map(|r| { let c = of(r); (matches::key(r).1, c["back"].as_f64().unwrap(), why(r, &c).map(|m| m.k).unwrap_or_default()) }).collect();
        println!("{found:?}");
        assert_eq!(found.len(), 8);
        let best = found.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        assert_eq!((best.0.as_str(), best.1, best.2.as_str()), ("12:18:55", 1806.0, "won_back"));
        assert_eq!(found.iter().filter(|f| f.2 == "won_last").count(), 1);
        // 12.12.: silent in the evening, and slow never at once with it
        let i = rows.iter().position(|r| r["t"] == "19:39:55").unwrap();
        let quiet: Vec<f64> = rows[i - 4..=i].iter().map(|r| of(r)["quiet"].as_f64().unwrap_or(0.0)).collect();
        assert_eq!(odd(&rows[..=i], &quiet).unwrap().k, "odd");
        let slow: Vec<usize> = (5..=rows.len()).filter(|n| odd(&rows[..*n], &[]).is_some()).collect();
        println!("langsam oder Tipps: {} von {}", slow.len(), rows.len() - 4);
    }

    #[test]
    fn a_warning_needs_a_reason() {
        let r = |frames: i64, ok: i64, lost: i64| json!({"ticks": 3600, "frames": frames, "tap_ok": ok, "tap_fail": lost});
        let mut rows = vec![r(900, 10, 0); 20];
        assert_eq!(odd(&rows, &[40.0, 40.0, 0.0, 0.0, 0.0]), None);
        assert_eq!(odd(&rows[..4], &[40.0; 4]), None);
        rows.extend(vec![r(200, 10, 0); 5]);
        assert_eq!(odd(&rows, &[]).unwrap().k, "odd");
        assert_eq!(odd(&vec![r(200, 10, 0); 25], &[]), None); // this computer is never faster
        rows.extend(vec![r(900, 7, 3); 5]);
        assert_eq!(odd(&rows, &[]), Some(msg!("odd")));
    }
}
