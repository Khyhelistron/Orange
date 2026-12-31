//! A recorded match as a short film: its pictures one after another, without the upper edge where the opponent's name stands.
use crate::{
    bot::{bot_dir, Bot},
    course, matches, msg,
    store::{data_dir, Msg},
};
use std::{fs, io::Write, os::windows::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}};

const LEAST: usize = 60; // pictures; fewer are no film
const QUIET: u32 = 0x0800_0000 | 0x0000_4000; // no window, below normal priority: the bot may be playing

/// Ten pictures a second. They go in through a pipe, so no list of files is needed.
pub fn film(ffmpeg: &Path, pictures: &[PathBuf], to: &Path) -> bool {
    let c = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "image2pipe", "-framerate", "10", "-c:v", "mjpeg", "-i", "-", "-vf", "crop=iw:ih-110*ih/1170:0:110*ih/1170,scale=trunc(iw/2)*2:trunc(ih/2)*2,format=nv12"])
        .args(["-c:v", "h264_mf", "-b:v", "3M", "-map_metadata", "-1", "-movflags", "+faststart", "-f", "mp4"])
        .arg(to).creation_flags(QUIET).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut c) = c else { return false };
    if let Some(mut pipe) = c.stdin.take() {
        for p in pictures {
            if !fs::read(p).is_ok_and(|b| pipe.write_all(&b).is_ok()) {
                break;
            }
        }
    }
    c.wait().is_ok_and(|s| s.success()) && fs::metadata(to).is_ok_and(|m| m.len() > 10_000)
}

impl Bot {
    pub fn video(&self, id: &str) -> Result<PathBuf, Msg> {
        let rows = self.rows();
        let row = rows.iter().rev().find(|r| r["match_id"] == id).ok_or(msg!("no_video"))?;
        let dirs = self.record_dirs();
        let pictures: Vec<PathBuf> = course::pieces(row).iter().flat_map(|(id, _)| dirs.iter().find_map(|d| matches::inside(d, &[id])).into_iter().flat_map(|d| matches::frames(&d).into_iter().filter_map(move |(n, _)| matches::inside(&d, &[&n])))).collect();
        if pictures.len() < LEAST {
            return Err(if pictures.is_empty() { msg!("no_video") } else { msg!("video_short") });
        }
        let ffmpeg = bot_dir(&self.set).map(|d| d.join("tools/ffmpeg/ffmpeg.exe")).filter(|p| p.is_file()).ok_or(msg!("video_failed"))?;
        let dir = data_dir().join("videos");
        let _ = fs::create_dir_all(&dir);
        let (day, t) = matches::key(row);
        let to = dir.join(format!("Orange {day} {}.mp4", t.replace(':', "-")));
        if film(&ffmpeg, &pictures, &to) {
            return Ok(to);
        }
        let _ = fs::remove_file(to);
        Err(msg!("video_failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With pictures of a real match and the ffmpeg that comes with Orange.
    #[test]
    fn a_film_comes_out() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (exe, dir) = (root.join("Programm/bot/tools/ffmpeg/ffmpeg.exe"), root.join("test/daten/recordings/1/m1212_204327"));
        if !exe.exists() || !dir.exists() {
            return;
        }
        let p: Vec<PathBuf> = matches::frames(&dir).into_iter().map(|(n, _)| dir.join(n)).collect();
        let to = data_dir().join("probe.mp4");
        let t = std::time::Instant::now();
        assert!(film(&exe, &p, &to));
        println!("{} Bilder, {} KB, {} ms: {}", p.len(), fs::metadata(&to).unwrap().len() / 1000, t.elapsed().as_millis(), to.display());
    }
}
