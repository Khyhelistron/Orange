//! What the bot wrote down: match rows and recorded frames. Everything the window shows comes from here and from course.rs.
use crate::{battles, msg};
use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
};

const MIN_TICKS: f64 = 1200.0; // 60 s; shorter rows are fragments, not matches
const EARLY: f64 = 3500.0; // 2:55, before the three minutes are over

/// The clock on the wall. Tests may put it forward by ORANGE_SHIFT minutes, to see midnight without waiting for it.
pub fn clock() -> chrono::DateTime<Local> {
    let by = if cfg!(debug_assertions) { std::env::var("ORANGE_SHIFT").ok().and_then(|m| m.parse().ok()).unwrap_or(0) } else { 0 };
    Local::now() + chrono::Duration::minutes(by)
}
pub fn today() -> String {
    clock().format("%Y-%m-%d").to_string()
}

pub fn read_lines(p: &Path) -> Vec<Value> {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

/// Match rows, oldest first. The bot's file stays as it is: here pieces of one match are joined, crowns are put right
/// (`judge`, and `battles` where Supercell has told the result), and every row gets a date, "result" and "sure".
pub fn read(p: &Path, battles: &[Value]) -> Vec<Value> {
    let mut rows = read_lines(p);
    // old rows carry only a clock time: walk back from the file's date, one day further whenever the clock jumps forward
    let mut day = fs::metadata(p).and_then(|m| m.modified()).map(|t| chrono::DateTime::<Local>::from(t).date_naive()).unwrap_or_else(|_| Local::now().date_naive());
    let mut prev: Option<String> = None;
    for r in rows.iter_mut().rev() {
        let t = r["t"].as_str().unwrap_or("").to_string();
        if let Some(d) = r["date"].as_str().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
            day = d;
        } else {
            if prev.as_ref().is_some_and(|p| t > *p) {
                day = day.pred_opt().unwrap_or(day);
            }
            r["date"] = json!(day.format("%Y-%m-%d").to_string());
            r["guessed"] = json!(true);
        }
        prev = Some(t);
    }
    let mut rows = join(rows);
    rows.retain(|r| r["ticks"].as_f64().is_none_or(|t| t >= MIN_TICKS));
    rows.iter_mut().for_each(judge);
    battles::assign(&mut rows, battles);
    rows
}

/// What tells one match from another, also where the bot gave it no name yet.
pub fn key(r: &Value) -> (String, String) {
    let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
    (s("date"), s("t"))
}
/// When the match ended, in seconds since 1970.
pub fn ended(r: &Value) -> Option<f64> {
    let t = NaiveDateTime::parse_from_str(&format!("{} {}", r["date"].as_str()?, r["t"].as_str()?), "%Y-%m-%d %H:%M:%S").ok()?;
    Some(Local.from_local_datetime(&t).earliest()?.timestamp() as f64)
}
pub fn seconds(r: &Value) -> f64 {
    r["ticks"].as_f64().unwrap_or(0.0) / 20.0
}

/// The bot sometimes takes a moment without elixir for the end and goes on as if a new match had begun.
/// What starts within 7 seconds of the end before it is the same match; "pieces" says which parts it has and when they start.
fn join(rows: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<(Option<f64>, Value)> = Vec::with_capacity(rows.len());
    for mut r in rows {
        let (end, long) = (ended(&r), seconds(&r));
        let gap = |a: &(Option<f64>, Value)| Some(end? - long - a.0?).filter(|g| long > 0.0 && seconds(&a.1) > 0.0 && *g > -5.0 && *g < 7.0);
        if let Some((gap, (_, a))) = out.last().and_then(gap).and_then(|g| Some((g, out.pop()?))) {
            let start = seconds(&a) + gap;
            for k in ["frames", "tap_ok", "tap_fail"] {
                if let (Some(x), Some(y)) = (a[k].as_i64(), r[k].as_i64()) { r[k] = json!(x + y); }
            }
            for k in ["crowns_own", "crowns_enemy"] { r[k] = json!(a[k].as_i64().max(r[k].as_i64())); }
            for (k, h) in a["tower_hp"].as_object().into_iter().flatten() {
                if r["tower_hp"][k].as_f64().is_none_or(|x| h.as_f64().is_some_and(|h| h < x)) { r["tower_hp"][k] = h.clone(); }
            }
            let mut pieces = a["pieces"].as_array().cloned().unwrap_or_else(|| vec![json!([a["match_id"], 0])]);
            pieces.push(json!([r["match_id"], start]));
            (r["ticks"], r["pieces"]) = (json!(((start + long) * 20.0).round()), json!(pieces));
        }
        out.push((end, r));
    }
    out.into_iter().map(|x| x.1).collect()
}

/// The bot only sees princess towers fall. A match that ends before its three minutes are over ended with a king, that is three crowns.
/// Level after overtime, the weakest tower decides. Everything else that looks level is open, not a draw.
fn judge(r: &mut Value) {
    const KING: f64 = 4824.0;
    let ticks = r["ticks"].as_f64().unwrap_or(4000.0);
    let (mut own, mut foe) = crowns(r);
    let hp = |k: &str| r["tower_hp"][k].as_f64();
    let weakest = |s: &str| ["left", "right"].iter().filter_map(|k| hp(&format!("{s}_{k}"))).fold(f64::MAX, f64::min);
    if own == foe && ticks < EARLY && r["result_source"].is_null() && hp("own_king").is_some_and(|h| h < KING * 0.95) {
        foe += 1; // newer bots compare both kings themselves
    } else if own == foe && ticks >= 5900.0 {
        match weakest("own").total_cmp(&weakest("enemy")) {
            Ordering::Greater => own += 1,
            Ordering::Less => foe += 1,
            Ordering::Equal => {}
        }
    }
    if ticks < EARLY && own != foe {
        *(if own > foe { &mut own } else { &mut foe }) = 3;
    }
    set_result(r, own, foe);
    r["sure"] = json!(own != foe);
}
pub fn set_result(r: &mut Value, own: i64, foe: i64) {
    (r["crowns_own"], r["crowns_enemy"]) = (json!(own), json!(foe));
    r["result"] = json!(match own.cmp(&foe) { Ordering::Greater => "win", Ordering::Less => "loss", Ordering::Equal => "draw" });
}
pub fn open(r: &Value) -> bool {
    r["sure"] == false
}

pub fn crowns(r: &Value) -> (i64, i64) {
    (r["crowns_own"].as_i64().unwrap_or(0), r["crowns_enemy"].as_i64().unwrap_or(0))
}

pub fn summarize<'a>(rows: impl IntoIterator<Item = &'a Value>) -> Value {
    let (mut n, mut w, mut l, mut open) = (0, 0, 0, 0);
    for r in rows {
        n += 1;
        w += (r["result"] == "win") as i64;
        l += (r["result"] == "loss") as i64;
        open += self::open(r) as i64;
    }
    json!({"matches": n, "wins": w, "losses": l, "draws": n - w - l - open, "open": open, "balance": w - l})
}

pub fn loss_streak(rows: &[Value]) -> i64 {
    rows.iter().rev().filter(|r| !open(r)).take_while(|r| r["result"] == "loss").count() as i64
}

/// What the page may know of a match. How the bot plays stays here; "frames" is only whether there are pictures, never the bot's own count.
pub fn shown(r: &Value) -> Value {
    Value::Object(["match_id", "date", "t", "result", "sure", "crowns_own", "crowns_enemy", "opp", "gain", "frames"].iter().filter(|k| !r[**k].is_null() && (**k != "frames" || r[**k].is_boolean())).map(|k| (k.to_string(), r[*k].clone())).collect())
}

/// The start screen's numbers for one day, or for the last one with matches. The line is real trophies when they were measured, else wins minus losses.
pub fn stats(rows: &[Value], trophies: &[Value], wanted: Option<&str>, recorded: impl Fn(&Value) -> bool) -> Value {
    let day = today();
    let of_today: Vec<&Value> = rows.iter().filter(|r| r["date"] == day.as_str()).collect();
    // the last day with matches, so the screen is not empty in the morning
    let last_day = of_today.first().or(rows.last().as_ref()).map(|r| r["date"].clone()).unwrap_or(Value::Null);
    // days one can go back to: only those the bot itself wrote down, not the ones worked out from the clock
    let mut days: Vec<&str> = rows.iter().filter(|r| r["guessed"].is_null()).filter_map(|r| r["date"].as_str()).chain(last_day.as_str()).collect();
    days.sort_unstable();
    days.dedup();
    let shown_day = wanted.filter(|d| days.contains(d)).map(|d| json!(d)).unwrap_or(last_day.clone());
    let shown: Vec<&Value> = rows.iter().filter(|r| r["date"] == shown_day).collect();
    let mut sum = 0;
    let balance: Vec<Value> = shown.iter().map(|r| {
        let step = match r["result"].as_str() { Some("win") => 1, Some("loss") => -1, _ => 0 };
        sum += step;
        json!({"v": sum, "r": r["result"], "t": r["t"]})
    }).collect();
    // not every day has 24 hours
    let begin = |d: NaiveDate| Some(Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest()?.timestamp());
    let (midnight, next) = shown_day.as_str().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).and_then(|d| Some((begin(d)?, begin(d.succ_opt()?)?))).unwrap_or((0, 0));
    let measured: Vec<Value> = trophies.iter().filter(|t| { let ts = t["ts"].as_i64().unwrap_or(0); ts >= midnight && ts < next }).map(|t| json!({"v": t["trophies"], "ts": t["ts"]})).collect();
    let full = |r: &Value| {
        let mut r = r.clone();
        r["frames"] = json!(recorded(&r));
        self::shown(&r)
    };
    let recent: Vec<Value> = rows.iter().skip(rows.len().saturating_sub(40)).map(full).collect();
    json!({
        "day": shown_day, "days": days, "is_today": shown_day == day.as_str(), "of_day": summarize(shown.iter().copied()),
        "all": summarize(rows), "balance": balance, "trophies": measured, "trophies_now": trophies.last().map(|t| t["trophies"].clone()),
        "recent": recent, "rows": shown.iter().map(|r| full(r)).collect::<Vec<_>>()
    })
}

// ---------------------------------------------------------------- recorded frames: m1212_204327/204331_t000120.jpg
pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 12 && b[0] == b'm' && b[5] == b'_' && b.iter().enumerate().all(|(i, c)| i == 0 || i == 5 || c.is_ascii_digit())
}

fn frame_tick(name: &str) -> Option<u32> {
    let (clock, rest) = name.strip_suffix(".jpg")?.split_once("_t")?;
    (clock.len() == 6 && clock.bytes().all(|c| c.is_ascii_digit()) && rest.len() == 6).then(|| rest.parse().ok())?
}

/// The pictures of a match with their second, in order.
pub fn frames(dir: &Path) -> Vec<(String, f64)> {
    let mut f: Vec<(u32, String)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| { let n = e.file_name().into_string().ok()?; Some((frame_tick(&n)?, n)) }).collect();
    f.sort();
    f.into_iter().map(|(t, n)| (n, t as f64 / 20.0)).collect()
}

pub fn has_frames(dir: &Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.file_name().to_str().and_then(frame_tick).is_some())
}

/// One picture. `name` comes from the page: "match/picture", both in the form the bot gives them, and nothing on the way may be a link.
pub fn frame(dirs: &[PathBuf], name: &str) -> Option<Vec<u8>> {
    let (id, name) = name.split_once('/').filter(|(id, n)| valid_id(id) && frame_tick(n).is_some())?;
    dirs.iter().find_map(|d| fs::read(inside(d, &[id, name])?).ok())
}
/// The path `parts` below `dir`, when it exists, really lies there and none of its parts is a link.
pub fn inside(dir: &Path, parts: &[&str]) -> Option<PathBuf> {
    use std::os::windows::fs::MetadataExt;
    const LINK: u32 = 0x400; // FILE_ATTRIBUTE_REPARSE_POINT
    let mut p = dir.to_path_buf();
    for part in parts {
        p.push(part);
        if fs::symlink_metadata(&p).ok()?.file_attributes() & LINK != 0 {
            return None;
        }
    }
    p.canonicalize().ok()?.starts_with(dir.canonicalize().ok()?).then_some(p)
}

/// Keeps the newest `keep` recorded matches, and only as many as fit into `gb`.
pub fn prune(record_dir: &Path, keep: usize, gb: u64) {
    let mut d: Vec<_> = fs::read_dir(record_dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(valid_id)).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    d.sort();
    let mut size = 0;
    for (i, (_, p)) in d.iter().rev().enumerate() {
        size += fs::read_dir(p).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>();
        if i >= keep || (i > 0 && size > gb.saturating_mul(1_000_000_000)) {
            let _ = fs::remove_dir_all(p);
        }
    }
}

/// The list as a table for Excel in the chosen language; its Excel expects "," as separator only where numbers have a point.
pub fn csv(rows: &[Value], lang: &str) -> String {
    let (sep, point) = if ["en", "zh"].contains(&lang) { (",", ".") } else { (";", ",") };
    let num = |v: &Value, by: f64, digits: usize| v.as_f64().map(|v| format!("{:.*}", digits, v * by).replace('.', point)).unwrap_or_default();
    // a name that begins like a formula must not become one in Excel
    let text = |v: &Value| v.as_str().unwrap_or_default().replace([';', ',', '\r', '\n', '\t', '"'], " ").trim_start_matches(['=', '+', '-', '@', ' ']).to_string();
    let mut s = String::from("\u{feff}") + &msg!("csv_head").tr(lang).split(';').collect::<Vec<_>>().join(sep) + "\r\n";
    for r in rows {
        let result = msg!(if open(r) { "res_open".into() } else { format!("res_{}", text(&r["result"])) }, a = "", b = "").tr(lang);
        s += &[
            text(&r["date"]), text(&r["t"]), result.trim_end_matches([' ', ':']).to_string(),
            num(&r["crowns_own"], 1.0, 0), num(&r["crowns_enemy"], 1.0, 0), num(&r["ticks"], 0.05, 0),
            text(&r["opp"]), num(&r["gain"], 1.0, 0),
        ].join(sep);
        s += "\r\n";
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_the_same_columns_everywhere() {
        let rows = [json!({"date": "2026-12-12", "t": "20:46:01", "result": "win", "crowns_own": 1, "crowns_enemy": 0, "ticks": 3166, "plays": 27, "elixir_mean": 6.04, "at_full": 0.09, "model": "a;b.pt", "opp": "=1+1;Max", "gain": -29})];
        let de = csv(&rows, "de");
        assert_eq!(de.lines().nth(1).unwrap(), "2026-12-12;20:46:01;Sieg;1;0;158;1+1 Max;-29");
        assert_eq!(csv(&rows, "en").lines().nth(1).unwrap(), "2026-12-12,20:46:01,Win,1,0,158,1+1 Max,-29");
        for l in crate::store::LANGS {
            let t = csv(&rows, l);
            let n: Vec<usize> = t.lines().map(|x| x.matches(if ["en", "zh"].contains(&l) { ',' } else { ';' }).count()).collect();
            assert_eq!(n, [7, 7], "{l}: {t}");
        }
    }

    #[test]
    fn frame_names_cannot_leave_the_folder() {
        assert!(valid_id("m1212_204327") && !valid_id("m1212_20432/") && !valid_id("../../secret"));
        assert_eq!(frame_tick("204331_t000120.jpg"), Some(120));
        assert_eq!(frame_tick("..\\x_t000120.jpg"), None);
        let top = std::env::temp_dir().join(format!("orange-frame-{}", std::process::id()));
        let (dir, out) = (top.join("recordings"), top.join("out"));
        fs::create_dir_all(dir.join("m1212_204327")).unwrap();
        fs::create_dir_all(&out).unwrap();
        fs::write(dir.join("m1212_204327/204331_t000120.jpg"), "bild").unwrap();
        for f in ["204331_t000120.jpg", "m1212_204327"] { fs::write(out.join(f), "geheim").unwrap(); }
        // a junction needs no rights, unlike a symbolic link
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(dir.join("m1212_204328")).arg(&out).output().unwrap();
        assert!(dir.join("m1212_204328/204331_t000120.jpg").exists());
        let get = |n: &str| frame(&[dir.clone()], n);
        assert_eq!(get("m1212_204327/204331_t000120.jpg").as_deref(), Some(&b"bild"[..]));
        let full = dir.join("m1212_204327/204331_t000120.jpg").to_string_lossy().into_owned();
        for bad in ["m1212_204328/204331_t000120.jpg", "../out/204331_t000120.jpg", "m1212_204327/../../out/204331_t000120.jpg", "m1212_204327\\204331_t000120.jpg", "m1212_204327/204331_t000120.jpg:x", "m1212_204327/", "204331_t000120.jpg", "", "m1212_204327/trace.jsonl", &full] {
            assert_eq!(get(bad), None, "{bad}");
        }
        let _ = fs::remove_dir(dir.join("m1212_204328")); // the junction itself, not what it leads to
        let _ = fs::remove_dir_all(top);
    }

    #[test]
    fn one_can_go_back_to_days_with_a_date() {
        let r = |d: &str, res: &str| json!({"date": d, "t": "10:00:00", "result": res});
        let mut rows = vec![r("2026-01-01", "win"), r("2026-01-02", "win"), r("2026-01-02", "win"), r("2026-01-04", "loss")];
        rows[0]["guessed"] = json!(true);
        let s = |d| stats(&rows, &[], d, |_| false);
        assert_eq!(s(None)["days"], json!(["2026-01-02", "2026-01-04"]));
        assert_eq!((&s(None)["day"], &s(None)["of_day"]["balance"]), (&json!("2026-01-04"), &json!(-1)));
        assert_eq!((&s(Some("2026-01-02"))["day"], &s(Some("2026-01-02"))["of_day"]["balance"]), (&json!("2026-01-02"), &json!(2)));
        assert_eq!(s(Some("2026-01-03"))["day"], "2026-01-04"); // nothing was played then
    }

    /// The day the clocks are put back has 25 hours, the one they are put forward 23.
    #[test]
    fn trophies_belong_to_their_day_when_the_clocks_change() {
        for (day, next) in [("2026-10-25", "2026-10-26"), ("2026-03-29", "2026-03-30"), ("2026-12-24", "2026-12-25")] {
            let at = |d: &str, t: &str| ended(&json!({"date": d, "t": t})).unwrap() as i64;
            let ts = [at(day, "00:00:00"), at(day, "23:30:00"), at(next, "00:00:00"), at(next, "00:30:00")].map(|t| json!({"ts": t, "trophies": 1}));
            let s = stats(&[json!({"date": day, "t": "10:00:00", "result": "win"})], &ts, None, |_| false);
            assert_eq!(s["trophies"].as_array().unwrap().len(), 2, "{day}");
        }
    }

    #[test]
    fn the_real_match_log_reads_completely() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl");
        if !p.exists() {
            return;
        }
        let rows = read(&p, &[]);
        let s = stats(&rows, &[], None, |_| false);
        assert_eq!(s["days"], json!(["2026-12-12"])); // the only day in the file that has a date
        assert!(rows.len() > 200, "{}", rows.len());
        assert_eq!(s["all"]["matches"], rows.len());
        assert_eq!(s["all"]["wins"].as_i64().unwrap() + s["all"]["losses"].as_i64().unwrap() + s["all"]["draws"].as_i64().unwrap() + s["all"]["open"].as_i64().unwrap(), rows.len() as i64);
        assert_eq!(s["balance"].as_array().unwrap().last().unwrap()["v"], s["of_day"]["balance"]);
        // nothing about how the bot plays or what it is
        assert!(["model", "plays", "elixir", "hog26", "tap_"].iter().all(|w| !s.to_string().contains(w)));
        println!("{} rows; {}", rows.len(), s["of_day"]);
    }

    /// The numbers of design/ideen/nutzer.md, worked out there with nutzer.py from the same file.
    #[test]
    fn real_results_come_out_as_expected() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/matches.jsonl");
        if !p.exists() {
            return;
        }
        let raw = read_lines(&p);
        let rows = read(&p, &[]);
        assert_eq!((raw.len(), rows.len(), rows.iter().filter(|r| !r["pieces"].is_null()).count()), (354, 304, 21));
        let n = |f: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| f(r)).count();
        let (win, loss) = (|r: &Value| r["result"] == "win", |r: &Value| r["result"] == "loss");
        assert_eq!((n(&win), n(&|r| win(r) && r["crowns_own"] == 3), n(&loss), n(&|r| loss(r) && r["crowns_enemy"] == 3), n(&open)), (15, 10, 271, 252, 18));
        assert_eq!(summarize(&rows), json!({"matches": 304, "wins": 15, "losses": 271, "draws": 0, "open": 18, "balance": -256}));
        // Supercell's own result screens (testdaten/menues) show 0:3 for these; the bot had written 0:1, 0:2, 0:1, 0:1
        for t in ["13:02:55", "19:42:04", "22:15:51", "11:51:13"] {
            assert!(rows.iter().any(|r| r["t"] == t && crowns(r) == (0, 3)), "{t}");
        }
        assert!(rows.iter().any(|r| r["t"] == "13:00:14" && crowns(r) == (0, 1))); // this one went on until the time was up
    }

    #[test]
    fn an_open_result_is_no_draw() {
        let row = |ticks: i64, own: i64, foe: i64, hp: Value| { let mut r = json!({"ticks": ticks, "crowns_own": own, "crowns_enemy": foe, "tower_hp": hp}); judge(&mut r); (r["result"].as_str().unwrap().to_string(), crowns(&r), r["sure"] == true) };
        let hp = |a: i64, b: i64| json!({"own_left": a, "own_right": 3052, "enemy_left": b, "enemy_right": 3052});
        assert_eq!(row(1800, 1, 0, hp(9, 0)), ("win".into(), (3, 0), true));
        assert_eq!(row(1800, 1, 1, hp(0, 0)), ("draw".into(), (1, 1), false));
        assert_eq!(row(3600, 1, 0, hp(9, 0)), ("win".into(), (1, 0), true));
        assert_eq!(row(6000, 1, 1, hp(500, 400)), ("win".into(), (2, 1), true));
        assert_eq!(row(6000, 0, 0, hp(300, 400)), ("loss".into(), (0, 1), true));
        assert_eq!(row(6000, 0, 0, hp(400, 400)), ("draw".into(), (0, 0), false));
        let r = |x: &str, sure: bool| json!({"result": x, "sure": sure});
        assert_eq!(loss_streak(&[r("win", true), r("loss", true), r("draw", false), r("loss", true)]), 2);
        assert_eq!(loss_streak(&[r("loss", true), r("draw", true), r("loss", true)]), 1);
    }
}
