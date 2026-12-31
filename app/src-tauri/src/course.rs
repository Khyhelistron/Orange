//! The course of a match: elixir over time, when each tower fell, how close it was. Worked out from the bot's trace,
//! one line per picture, about 200 KB a match. What comes out has about 3 KB and is kept for every match, recorded or not.
use crate::matches::{ended, frames, read_lines, seconds, valid_id};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const FULL_FILE: u64 = 20_000_000; // several thousand matches; then the older half goes
const TOWER: f64 = 3052.0; // a princess tower on level 11

fn leading_t(line: &[u8]) -> Option<f64> {
    let s = std::str::from_utf8(line.get(..40.min(line.len()))?).ok()?;
    s.strip_prefix("{\"t\":")?.trim_start().split([',', '}']).next()?.parse().ok()
}

/// Trace rows between two times, read backwards: traces grow to hundreds of MB.
fn trace_between(p: &Path, t0: f64, t1: f64) -> Vec<Value> {
    let Ok(mut f) = File::open(p) else { return vec![] };
    let mut pos = f.seek(SeekFrom::End(0)).unwrap_or(0);
    let (mut out, mut tail) = (Vec::new(), Vec::new());
    while pos > 0 {
        let n = pos.min(1 << 20);
        pos -= n;
        let mut buf = vec![0; n as usize];
        if f.seek(SeekFrom::Start(pos)).is_err() || f.read_exact(&mut buf).is_err() {
            break;
        }
        buf.extend_from_slice(&tail);
        let cut = if pos > 0 { buf.iter().position(|b| *b == b'\n').map(|i| i + 1).unwrap_or(buf.len()) } else { 0 };
        for line in buf[cut..].rsplit(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let Some(t) = leading_t(line) else { continue };
            if t < t0 {
                out.reverse();
                return out;
            }
            if t <= t1 {
                if let Ok(v) = serde_json::from_slice::<Value>(line) {
                    out.push(v);
                }
            }
        }
        tail = buf[..cut].to_vec();
    }
    out.reverse();
    out
}

/// The parts of a match with the second they start at; nearly always it is one.
pub fn pieces(row: &Value) -> Vec<(String, f64)> {
    let one = |id: &Value, s: f64| (id.as_str().unwrap_or("").to_string(), s);
    let v = row["pieces"].as_array().map_or_else(|| vec![one(&row["match_id"], 0.0)], |p| p.iter().map(|x| one(&x[0], x[1].as_f64().unwrap_or(0.0))).collect());
    v.into_iter().filter(|p| valid_id(&p.0)).collect()
}
/// Keeps what the trace of a finished match says.
pub fn keep(file: &Path, id: &str, trace: &Path) {
    let lines = read_lines(trace);
    if lines.is_empty() {
        return;
    }
    if fs::metadata(file).is_ok_and(|m| m.len() > FULL_FILE) {
        let b = fs::read(file).unwrap_or_default();
        let half = &b[b.len() / 2..];
        let _ = crate::store::write(file, &half[half.iter().position(|c| *c == b'\n').map_or(0, |i| i + 1)..]);
    }
    let mut out = json!({ "id": id });
    out.as_object_mut().unwrap().extend(analyse(&lines).as_object().cloned().unwrap_or_default());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(format!("{out}\n").as_bytes());
    }
}
/// What was kept of every match.
pub fn text(file: &Path) -> String {
    fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}
/// How close a match was, from what was kept of it alone: enough to compare hundreds of them.
pub fn weights(row: &Value, text: &str) -> Value {
    let mut all = json!({});
    for (id, start) in pieces(row) {
        if let Some(part) = kept(text, &id) {
            append(&mut all, part, start);
        }
    }
    all
}
fn kept(text: &str, id: &str) -> Option<Value> {
    let from = &text[text.rfind(&format!("{{\"id\":\"{id}\""))?..];
    serde_json::from_str(from.lines().next()?).ok()
}
/// Puts the next part of a match behind the ones before.
fn append(all: &mut Value, part: Value, start: f64) {
    let later = |x: &Value| json!(round(x.as_f64().unwrap_or(0.0) + start));
    for (k, times) in [("points", vec![json!(0)]), ("falls", vec![json!("s")])] {
        let mut l = part[k].as_array().cloned().unwrap_or_default();
        for x in &mut l {
            for t in &times {
                let v = match t.as_str() { Some(name) => &mut x[name], None => &mut x[t.as_u64().unwrap_or(0) as usize] };
                *v = later(v);
            }
        }
        match all[k].as_array_mut() { Some(a) => a.extend(l), None => all[k] = json!(l) }
    }
    let of = |v: &Value, k: &str, none: f64| v[k].as_f64().unwrap_or(none);
    let end = |v: &Value| part_end(v, start);
    (all["back"], all["weak"], all["last"], all["quiet"]) = (json!(of(all, "back", 0.0).max(of(&part, "back", 0.0))), json!(of(all, "weak", TOWER).min(of(&part, "weak", TOWER))), json!(of(all, "last", 0.0).max(end(&part))), part["quiet"].clone());
}
fn part_end(part: &Value, start: f64) -> f64 {
    part["last"].as_f64().filter(|s| *s > 0.0).map_or(0.0, |s| s + start)
}

/// One match: its curve and pictures, and how close it was. `dirs`: where its recording may be. `file`: what was kept of every match.
/// `old`: the one trace for all matches from before Orange.
pub fn detail(row: &Value, dirs: &[PathBuf], file: &Path, old: Option<&Path>) -> Value {
    let text = text(file);
    let (mut all, mut pictures) = (json!({}), vec![]);
    for (id, start) in pieces(row) {
        let dir = dirs.iter().map(|d| d.join(&id)).find(|d| d.is_dir());
        if let Some(part) = kept(&text, &id).or_else(|| Some(analyse(&read_lines(&dir.as_ref()?.join("trace.jsonl"))))) {
            append(&mut all, part, start);
        }
        pictures.extend(dir.iter().flat_map(|d| frames(d)).map(|(n, s)| json!({"n": format!("{id}/{n}"), "s": s + start})));
    }
    if all["points"].as_array().is_none_or(Vec::is_empty) {
        if let (Some(p), Some(end)) = (old, ended(row)) {
            let start = end - seconds(row);
            let mut lines = trace_between(p, start - 15.0, end + 5.0);
            if !row["pieces"].is_null() {
                // every piece has begun its own clock
                lines.retain(|l| l["t"].as_f64().is_some_and(|t| t >= start));
                lines.iter_mut().for_each(|l| l["tick"] = json!((l["t"].as_f64().unwrap_or(0.0) - start) * 20.0));
            }
            all = analyse(&lines);
        }
    }
    for k in ["points", "falls"] {
        if all[k].is_null() {
            all[k] = json!([]);
        }
    }
    (all["row"], all["frames"]) = (row.clone(), json!(pictures));
    all
}

fn round(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
fn tick(v: &Value) -> f64 {
    v["tick"].as_f64().unwrap_or(0.0)
}

pub fn analyse(lines: &[Value]) -> Value {
    // the window may touch the neighbouring matches: keep the longest stretch in which the match clock runs forward
    let (mut best, mut a) = (0..0, 0);
    for i in 1..=lines.len() {
        if i == lines.len() || tick(&lines[i]) + 200.0 < tick(&lines[i - 1]) {
            if i - a > best.len() {
                best = a..i;
            }
            a = i;
        }
    }
    let run = &lines[best];
    // the bot corrects its match clock now and then; readings from before such a step back would draw the curve backwards
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for r in run {
        if let Some(e) = r["elixir"].as_f64().filter(|_| pts.last().is_none_or(|p| tick(r) / 20.0 > p.0)) {
            pts.push((tick(r) / 20.0, e));
        }
    }
    let line = if pts.len() > 8 { corners(&true_elixir(&pts), 0.12) } else { vec![] };
    let mut falls = Vec::new();
    for t in ["own_left", "own_right", "own_king", "enemy_left", "enemy_right", "enemy_king"] {
        let hp = |r: &Value| r["towers"][t].as_f64();
        let gone = run.iter().rev().find_map(hp) == Some(0.0);
        if let (true, Some(last)) = (gone, run.iter().rposition(|r| hp(r).is_some_and(|h| h > 0.0))) {
            falls.push(json!({"tower": t, "s": tick(&run[last]) / 20.0}));
        }
    }
    falls.sort_by(|a, b| a["s"].as_f64().partial_cmp(&b["s"].as_f64()).unwrap());
    let points: Vec<Value> = line.iter().map(|(s, e)| json!([round(*s), round(*e)])).collect();
    let mut out = json!({"points": points, "falls": falls});
    if let (Some(a), Some(z)) = (run.first(), run.last()) {
        let (back, last, weak) = towers(run);
        let played = run.iter().rfind(|r| r["actions"].as_array().is_some_and(|a| !a.is_empty())).unwrap_or(a);
        (out["back"], out["last"], out["weak"]) = (json!(back), json!(round(last)), json!(weak));
        out["quiet"] = json!(round(z["t"].as_f64().unwrap_or(0.0) - played["t"].as_f64().unwrap_or(0.0)));
    }
    out
}

/// How far behind the player was at worst, when the last tower of the opponent fell, and what the weaker own tower had left.
/// Towers never heal; the middle of five readings counts, and none of the first 20 seconds, which are often misread.
fn towers(run: &[Value]) -> (f64, f64, f64) {
    const T: [&str; 4] = ["own_left", "own_right", "enemy_left", "enemy_right"];
    let (mut hp, mut seen) = ([TOWER; 4], [const { vec![] }; 4]);
    let (mut back, mut last) = (0.0f64, 0.0);
    for r in run.iter().filter(|r| tick(r) >= 400.0) {
        for (i, k) in T.iter().enumerate() {
            let Some(v) = r["towers"][k].as_f64() else { continue };
            let s: &mut Vec<f64> = &mut seen[i];
            s.push(v);
            let mut five = s[s.len().saturating_sub(5)..].to_vec();
            five.sort_by(f64::total_cmp);
            let mid = five[five.len() / 2];
            if mid == 0.0 && hp[i] > 0.0 && i > 1 {
                last = tick(r) / 20.0;
            }
            hp[i] = hp[i].min(mid);
        }
        back = back.max(hp[2] + hp[3] - hp[0] - hp[1]);
    }
    (back, last, hp[0].min(hp[1]))
}

/// The bot reads whole numbers and sometimes misreads one. In the game elixir rises evenly and only falls when a card is
/// played, by whole numbers. So: drop readings their neighbours contradict, then fill in the part between two whole numbers.
fn true_elixir(raw: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut n: Vec<(f64, f64)> = Vec::with_capacity(raw.len());
    let (mut a, mut b) = (0, 0);
    for (t, _) in raw {
        while raw[a].0 < t - 0.6 { a += 1; }
        while b < raw.len() && raw[b].0 <= t + 0.6 { b += 1; }
        let mut near: Vec<f64> = raw[a..b].iter().map(|p| (p.1 + 0.05).floor()).collect();
        near.sort_by(f64::total_cmp);
        n.push((*t, near[near.len() / 2]));
    }
    for i in 1..n.len().saturating_sub(1) {
        if n[i - 1].1 == n[i + 1].1 { n[i].1 = n[i - 1].1; }
    }
    // one elixir takes 2.8 seconds, half that in the last minute, a third late in overtime
    let one = |t: f64| if t < 120.0 { 2.8 } else if t < 240.0 { 1.4 } else { 2.8 / 3.0 };
    // moments at which the elixir was exactly a whole number: it reached the next one (perhaps just as a card was played), or left 10
    let mut whole: Vec<f64> = Vec::new();
    for w in n.windows(2) {
        let ((_, a), (t, b)) = (w[0], w[1]);
        if b > a || (a >= 10.0 && b < 10.0) || (b < a && whole.last().is_some_and(|x| t - x > one(t) * 0.9)) {
            whole.push(t);
        }
    }
    let mut k = 0;
    let line: Vec<(f64, f64)> = n.iter().map(|&(t, e)| {
        while k < whole.len() && whole[k] <= t { k += 1; }
        if e >= 10.0 { return (t, 10.0); }
        let part = match (k.checked_sub(1).map(|i| whole[i]), whole.get(k)) {
            (Some(x), Some(y)) if y - x < one(t) * 1.4 => (t - x) / (y - x),
            (Some(x), _) => (t - x) / one(t),
            (None, Some(y)) => 1.0 - (y - t) / one(t),
            _ => 0.0,
        };
        // nobody stays between 9 and 10 for longer than one elixir takes: then it is full and the reading is late
        (t, if e >= 9.0 && part >= 1.0 { 10.0 } else { e + part.clamp(0.0, 0.99) })
    }).collect();
    // no readings for a while, then full: it rose as always and stayed there
    let mut out = Vec::with_capacity(line.len());
    for (i, &(t, e)) in line.iter().enumerate() {
        if let Some((t0, e0)) = i.checked_sub(1).map(|j| line[j]).filter(|p| e >= 10.0 && p.0 + (10.0 - p.1) * one(p.0) < t - 0.3) {
            out.push((t0 + (10.0 - e0) * one(t0), 10.0));
        }
        out.push((t, e));
    }
    out
}

/// Leaves out points that lie on the line between their neighbours (Douglas-Peucker, distance in elixir).
fn corners(p: &[(f64, f64)], off: f64) -> Vec<(f64, f64)> {
    let mut keep = vec![false; p.len()];
    let mut todo = vec![(0, p.len() - 1)];
    (keep[0], keep[p.len() - 1]) = (true, true);
    while let Some((a, b)) = todo.pop() {
        let dist = |i: usize| (p[a].1 + (p[b].1 - p[a].1) * (p[i].0 - p[a].0) / (p[b].0 - p[a].0).max(1e-9) - p[i].1).abs();
        if let Some(m) = (a + 1..b).max_by(|&x, &y| dist(x).total_cmp(&dist(y))).filter(|&m| dist(m) > off) {
            keep[m] = true;
            todo.extend([(a, m), (m, b)]);
        }
    }
    p.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(tick: u32, e: f64, own_right: u32) -> Value {
        json!({"t": tick as f64 / 20.0, "tick": tick, "elixir": e, "towers": {"own_right": own_right, "own_left": 3052}})
    }

    #[test]
    fn finds_the_fall_of_a_tower() {
        let mut l: Vec<Value> = (0..400).step_by(4).map(|t| row(5000 + t, 3.0, 900)).collect(); // end of the match before
        for t in (0..2400).step_by(4) {
            l.push(row(t, if (400..500).contains(&t) { 10.0 } else if t == 800 { 10.0 } else { 4.0 }, if t < 1200 { 700 } else { 0 }));
        }
        let d = analyse(&l);
        assert_eq!(d["falls"].as_array().unwrap().len(), 1);
        assert_eq!(d["falls"][0]["tower"], "own_right");
        assert!((d["falls"][0]["s"].as_f64().unwrap() - 59.8).abs() < 0.01);
    }

    #[test]
    fn whole_number_readings_become_the_true_curve() {
        // rises by one every 2.8 s; a card for 4 at 14 s, a card for 3 at 30 s; two misreadings
        let truth = |t: f64| 3.0 + t / 2.8 - if t >= 14.0 { 4.0 } else { 0.0 } - if t >= 30.0 { 3.0 } else { 0.0 };
        let raw: Vec<(f64, f64)> = (0..180).map(|i| i as f64 * 0.2).map(|t| (t, if (t - 9.0).abs() < 0.01 { 1.0 } else if (t - 21.0).abs() < 0.01 { 9.0 } else { truth(t).floor() })).collect();
        let c = true_elixir(&raw);
        assert!(c.iter().filter(|(t, e)| (e - truth(*t)).abs() > 0.35).count() <= 4, "{c:?}"); // only right at a jump
        assert!(corners(&c, 0.12).len() < 12);
    }

    /// All real matches of testdaten with their traces; the numbers are those of design/ideen/nutzer.md.
    #[test]
    fn the_real_traces_say_what_was_worked_out_by_hand() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl");
        if !p.exists() {
            return;
        }
        let trace = read_lines(&p.with_file_name("trace.jsonl"));
        let t = |l: &Value| l["t"].as_f64().unwrap_or(0.0);
        let rows = crate::matches::read(&p, &[]);
        let (mut sizes, mut wins, mut quiet) = (vec![], vec![], vec![]);
        for r in &rows {
            let (end, secs) = (ended(r).unwrap(), seconds(r));
            let (a, b) = (trace.partition_point(|l| t(l) < end - secs - 15.0), trace.partition_point(|l| t(l) <= end + 5.0));
            let d = analyse(&trace[a..b]);
            sizes.push(d.to_string().len());
            quiet.push((r["t"].as_str().unwrap().to_string(), d["quiet"].as_f64().unwrap_or(0.0)));
            if r["result"] == "win" {
                wins.push((format!("{} {}", &r["date"].as_str().unwrap()[8..], &r["t"].as_str().unwrap()[..5]), d["back"].as_f64().unwrap(), d["last"].as_f64().unwrap(), d["weak"].as_f64().unwrap()));
            }
        }
        let still: Vec<&str> = quiet.windows(5).filter(|w| w.iter().filter(|x| x.1 >= 30.0).count() >= 3).map(|w| w[4].0.as_str()).collect();
        sizes.sort();
        println!("Bytes je Match: Median {}, größtes {}, zusammen {}", sizes[sizes.len() / 2], sizes[sizes.len() - 1], sizes.iter().sum::<usize>());
        assert_eq!((still.len(), still[0]), (19, "19:39:55"));
        assert!(sizes[sizes.len() - 1] < 5000);
        let win = |t: &str| wins.iter().find(|w| w.0 == t).unwrap();
        assert_eq!((win("12 12:18").1, win("12 19:45").1, win("12 11:42").2, win("11 15:40").3), (1806.0, 2333.0, 177.4, 264.0));
        assert_eq!(wins.len(), 15);
    }
}
