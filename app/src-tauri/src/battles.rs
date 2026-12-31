//! The last battles as Supercell knows them: who the opponent was, the real crowns, the trophies.
//! Supercell only remembers 25, so they are fetched after every match and kept in battles.jsonl (the file of the old Clashbot app).
use crate::{
    matches::{ended, read_lines, seconds, set_result},
    store::{write, Msg},
    trophies,
};
use chrono::NaiveDateTime;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

const KEEP: usize = 20_000; // what goes takes the opponent and the real result of its match with it, so that is many months
const NEAR: f64 = 45.0; // seconds between Supercell's time and the bot's

pub fn file(dir: &Path) -> PathBuf {
    dir.join("battles.jsonl")
}
pub fn read(dir: &Path) -> Vec<Value> {
    read_lines(&file(dir))
}

/// The file as it is written, oldest first.
pub fn text(all: &[Value]) -> String {
    all[all.len().saturating_sub(KEEP)..].iter().map(|b| format!("{b}\n")).collect()
}
/// Fetches the list and keeps what is new in it; returns how many that were. A battle that came from another PC has no name yet (sync.rs).
pub fn fetch(dir: &Path, tag: &str, key: &str) -> Result<usize, Msg> {
    let list = trophies::ask(tag, "/battlelog", key)?;
    let mut all = read(dir);
    let n = take(&mut all, list.as_array().into_iter().flatten().filter_map(battle).collect());
    if n > 0 {
        let _ = write(&file(dir), text(&all).as_bytes());
    }
    Ok(n)
}
fn take(all: &mut Vec<Value>, mut new: Vec<Value>) -> usize {
    let named: HashSet<String> = new.iter().filter(|b| !b["opponent"].is_null()).filter_map(|b| b["time"].as_str().map(str::to_string)).collect();
    all.retain(|b| !b["opponent"].is_null() || !named.contains(b["time"].as_str().unwrap_or("")));
    let have: HashSet<String> = all.iter().filter_map(|b| b["time"].as_str().map(str::to_string)).collect();
    new.retain(|b| !have.contains(b["time"].as_str().unwrap_or("")));
    let n = new.len();
    all.extend(new);
    all.sort_by(|a, b| a["time"].as_str().cmp(&b["time"].as_str()));
    n
}
/// One against one only: the bot plays nothing else.
fn battle(b: &Value) -> Option<Value> {
    let (me, op) = (b["team"].as_array()?, b["opponent"].as_array()?);
    let ([me], [op]) = (me.as_slice(), op.as_slice()) else { return None };
    Some(json!({"time": b["battleTime"].as_str()?, "type": b["type"], "mode": b["gameMode"]["name"], "crowns": [me["crowns"].as_i64()?, op["crowns"].as_i64()?], "change": me["trophyChange"], "opponent": op["name"]}))
}
fn time(b: &Value) -> Option<f64> {
    Some(NaiveDateTime::parse_from_str(b["time"].as_str()?, "%Y%m%dT%H%M%S%.fZ").ok()?.and_utc().timestamp() as f64)
}

/// Gives every battle to the match it belongs to; one that belongs to none was played by the user.
/// Whether Supercell's time is the start or the end of a battle is not documented, so the reading that lies closer to the matches counts.
pub fn assign(rows: &mut [Value], battles: &[Value]) {
    let times: Vec<f64> = battles.iter().map(|b| time(b).unwrap_or(0.0)).collect();
    if times.is_empty() {
        return;
    }
    let fit = |at_end: bool| {
        let mut at: Vec<(f64, usize)> = rows.iter().enumerate().filter_map(|(i, r)| Some((ended(r)? - if at_end { 0.0 } else { seconds(r) }, i))).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut found: Vec<Option<(f64, usize)>> = vec![None; rows.len()]; // for every match how far away its battle is, and which one
        let mut far = 0.0;
        for (b, t) in times.iter().enumerate() {
            let k = at.partition_point(|x| x.0 < *t);
            let near = at[k.saturating_sub(1)..at.len().min(k + 1)].iter().map(|x| ((x.0 - t).abs(), x.1)).min_by(|a, b| a.0.total_cmp(&b.0));
            far += near.map_or(NEAR, |x| x.0.min(NEAR));
            if let Some((d, i)) = near.filter(|x| x.0 < NEAR) {
                if found[i].is_none_or(|x| d < x.0) {
                    found[i] = Some((d, b));
                }
            }
        }
        (far, found)
    };
    let (start, end) = (fit(false), fit(true));
    for (r, f) in rows.iter_mut().zip(if start.0 < end.0 { start.1 } else { end.1 }) {
        let Some(b) = f.map(|f| &battles[f.1]) else { continue };
        let c = |i: usize| b["crowns"][i].as_i64().unwrap_or(0);
        set_result(r, c(0), c(1));
        r["sure"] = json!(true);
        for (to, from) in [("opp", "opponent"), ("gain", "change")] {
            if !b[from].is_null() {
                r[to] = b[from].clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches;

    /// The real matches, and battles made up from them: whatever Supercell's time means, every battle finds its own match.
    #[test]
    fn every_battle_finds_its_match() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl");
        if !p.exists() {
            return;
        }
        let rows = matches::read(&p, &[]);
        let gaps: Vec<f64> = rows.windows(2).filter_map(|w| Some(ended(&w[1])? - seconds(&w[1]) - ended(&w[0])?)).collect();
        println!("kürzeste Pause zwischen zwei Matches: {} s", gaps.iter().copied().fold(f64::MAX, f64::min));
        for (at_end, shift, last) in [(true, 3.0, 25), (false, -4.0, 25), (true, -6.0, 200), (false, 6.0, 200), (true, 2.0, 1), (false, 2.0, 1)] {
            let of = &rows[rows.len() - last..];
            let mut b: Vec<Value> = of.iter().enumerate().map(|(i, r)| {
                let t = chrono::DateTime::from_timestamp((ended(r).unwrap() - if at_end { 0.0 } else { seconds(r) } + shift) as i64, 0).unwrap();
                json!({"time": t.format("%Y%m%dT%H%M%S.000Z").to_string(), "crowns": [i % 3, 1], "opponent": format!("G{i}"), "change": 30 - i as i64})
            }).collect();
            b.insert(0, json!({"time": "20261209T101112.000Z", "crowns": [3, 0], "opponent": "eigenes Match"}));
            let mut got = rows.clone();
            assign(&mut got, &b);
            let right = got[rows.len() - last..].iter().enumerate().filter(|(i, r)| r["opp"] == format!("G{i}")).count();
            println!("Ende {at_end}, {shift} s verschoben: {right} von {last}");
            assert_eq!((right, got.iter().filter(|r| !r["opp"].is_null()).count()), (last, last));
            assert_eq!((&got[rows.len() - 1]["sure"], &got[rows.len() - 1]["gain"]), (&json!(true), &json!(31 - last as i64)));
        }
    }

    #[test]
    fn a_missing_name_is_filled_in_and_none_is_lost() {
        let b = |t: &str, name: Option<&str>| json!({"time": t, "crowns": [1, 0], "opponent": name});
        let mut all = vec![b("1", Some("Max")), b("2", None), b("3", None)];
        assert_eq!(take(&mut all, vec![b("1", None), b("2", Some("Eva")), b("3", None), b("4", Some("Tom"))]), 2);
        assert_eq!(all, [b("1", Some("Max")), b("2", Some("Eva")), b("3", None), b("4", Some("Tom"))]);
        assert_eq!(take(&mut all, vec![b("2", Some("Eva")), b("3", None)]), 0);
    }

    /// Whoever plays day and night has 2000 matches after ten days; the opponents of the first day still stand there.
    #[test]
    fn months_of_battles_are_kept() {
        let all: Vec<Value> = (0..15_000).map(|i| json!({"time": i})).collect();
        assert_eq!(text(&all).lines().count(), 15_000);
    }

    #[test]
    fn supercells_list_is_understood() {
        let one = |n: usize| json!({"type": "PvP", "battleTime": "20261224T183015.000Z", "gameMode": {"name": "Ladder"}, "team": vec![json!({"crowns": 1, "trophyChange": -27}); n], "opponent": vec![json!({"name": "Max", "crowns": 2, "cards": [{"name": "Knight"}]}); n]});
        assert_eq!(battle(&one(1)), Some(json!({"time": "20261224T183015.000Z", "type": "PvP", "mode": "Ladder", "crowns": [1, 2], "change": -27, "opponent": "Max"})));
        assert_eq!(battle(&one(2)), None); // two against two
        assert_eq!(time(&json!({"time": "20261224T183015.000Z"})), Some(1_798_137_015.0));
    }
}
