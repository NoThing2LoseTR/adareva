pub mod plan;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use crate::convert::{self, writable_dir};
use crate::edit::{No, UNREADABLE, UNWRITTEN, Unfinished, cannot};
use crate::filee::job;
use crate::jobs::{self, Progress};
use crate::offers::size_text;
use crate::{dil, media, names, t};
use plan::{CARDS, Coder, Goal, Own, SIDES, Wish};

const ASKED: Duration = Duration::from_secs(30);

fn probe(file: &Path, args: &[String]) -> Result<String, String> {
    let mut cmd = Command::new(jobs::which("ffprobe").ok_or(t!("ffmpeg kurulu değil"))?);
    cmd.args(args).arg(file);
    jobs::run(cmd, &Progress::unheard(), ASKED).map_err(|e| cannot(UNREADABLE, e))
}

fn changed(file: &Path) -> Option<(u64, SystemTime)> {
    let m = file.metadata().ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?))
}

pub fn own(file: &Path) -> Result<Own, String> {
    type Known = (PathBuf, (u64, SystemTime), Own);
    static LAST: Mutex<Option<Known>> = Mutex::new(None);
    let now = changed(file).ok_or_else(|| dil::word(UNREADABLE).to_string())?;
    let last = || LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, own)) = last().as_ref().filter(|(f, at, _)| f == file && *at == now) {
        return Ok(own.clone());
    }
    let said = probe(file, &plan::PROBE.map(String::from))?;
    let own = serde_json::from_str(&said).ok().and_then(|v: Value| plan::own(&v)).ok_or_else(|| dil::word(UNREADABLE).to_string())?;
    *last() = Some((file.to_path_buf(), now, own.clone()));
    Ok(own)
}

pub fn side(files: &[PathBuf]) -> Option<u32> {
    files.iter().take(6).filter_map(|f| own(f).ok()).map(|o| o.w.min(o.h)).max()
}

fn done(file: &Path, own: &Own, wish: &Wish) -> Wish {
    let (from, to) = wish.span(own);
    if wish.time.is_none() || from <= 0.0 || !wish.copies(own) {
        return wish.clone();
    }
    let at = probe(file, &plan::before_args(own, from)).ok().and_then(|said| plan::before(own, &said, from));
    at.map_or_else(|| Wish { exact: true, ..wish.clone() }, |from| Wish { time: Some((from, to)), ..wish.clone() })
}

fn stem(file: &Path, own: &Own, wish: &Wish) -> String {
    names::film_stem(&plan::tag(own, wish), &file.file_stem().unwrap_or_default().to_string_lossy())
}

pub fn too_long(mb: u32) -> String {
    t!("Bu video {} MB'a sığmayacak kadar uzun", mb)
}

fn is_there(file: &Path, own: &Own, wish: &Wish) -> bool {
    let named = matches!(media::ending(file).as_str(), "mp4" | "m4v");
    wish.is_there(own) && (named || wish.goal != Goal::Source)
}

pub fn make(file: &Path, wish: &Wish, progress: &Progress, (from, to): (f64, f64)) -> Result<(PathBuf, (u64, u64)), No> {
    let own = own(file)?;
    if is_there(file, &own, wish) {
        return Err(No::Pointless(match wish.goal {
            Goal::Source => t!("Bu video zaten böyle").into(),
            Goal::YouTube => t!("Bu video YouTube'a olduğu gibi yüklenebilir").into(),
            goal => t!("Bu video zaten {} MB'tan küçük", goal.mb().unwrap_or(0)),
        }));
    }
    let wish = done(file, &own, wish);
    let dir = writable_dir(file.parent().unwrap_or(Path::new("/")));
    let stem = stem(file, &own, &wish);
    let new = Unfinished(jobs::free_name(&dir, &format!(".{stem}.adareva-{}", std::process::id()), "mp4"));
    let log = std::env::temp_dir().join(format!("adareva-film-{}-{}", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let made = write(file, &own, &wish, &new.0, &log.to_string_lossy(), progress, (from, to));
    for end in ["-0.log", "-0.log.mbtree"] {
        let _ = std::fs::remove_file(format!("{}{end}", log.display()));
    }
    let is = made?;
    let made = job::named_free(&new.0, &dir, &stem, "mp4").map_err(|e| cannot(UNWRITTEN, e))?;
    Ok((made, (own.bytes, is)))
}

static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn write(file: &Path, own: &Own, wish: &Wish, new: &Path, log: &str, progress: &Progress, (from, to): (f64, f64)) -> Result<u64, String> {
    let seconds = wish.seconds(own);
    let (path, out) = (file.to_string_lossy(), new.to_string_lossy());
    let (mut less, mut at) = (1.0, from);
    let mut last = String::new();
    for coder in plan::coders(own, wish, &CARDS) {
        for _ in 0..plan::TRIES {
            let mb = wish.goal.mb();
            let runs = plan::runs(own, wish, coder, less, &path, &out, log).ok_or_else(|| too_long(mb.unwrap_or(0)))?;
            let end = if mb.is_some() { at + (to - at) * 0.8 } else { to };
            let mut step = at;
            let mut went = Ok(());
            for (i, run) in runs.iter().enumerate() {
                let until = if i + 1 == runs.len() { end } else { at + (end - at) * 0.35 };
                let args: Vec<&str> = run.iter().map(String::as_str).collect();
                went = jobs::ffmpeg(&args, Some(seconds), progress, (step, until));
                step = until;
                if went.is_err() {
                    break;
                }
            }
            if progress.stopped() {
                return Err(went.err().unwrap_or_default());
            }
            let is = new.metadata().map(|m| m.len()).unwrap_or(0);
            match (went, mb) {
                (Ok(()), Some(mb)) if is > plan::bytes(mb) => {
                    crate::log(&format!("film: {is} bytes for {mb} MB, once more"));
                    last = too_long(mb);
                    at = end;
                    if coder == Coder::Copy {
                        break;
                    }
                    less = plan::less(mb, is, less);
                }
                (Ok(()), _) if is > 0 => return Ok(is),
                (went, _) => {
                    last = cannot(UNREADABLE, format!("{coder:?}: {}", went.err().unwrap_or_default()));
                    break;
                }
            }
        }
    }
    Err(last)
}

pub fn wish(v: &Value) -> Wish {
    let n = |k: &str| v.get(k).and_then(Value::as_f64);
    let is = |k: &str| v.get(k).and_then(Value::as_bool) == Some(true);
    let part: Vec<f64> = v.get("parca").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_f64).collect();
    Wish {
        time: n("bas").zip(n("son")),
        turn: (n("don").unwrap_or(0.0) as i64).rem_euclid(4) as u8,
        mirror: is("ayna"),
        part: part.try_into().unwrap_or(plan::ALL_OF_IT),
        silent: is("sessiz"),
        goal: v.get("hedef").and_then(Value::as_str).and_then(Goal::by_id).unwrap_or_default(),
        side: n("boy").map(|s| s as u32).filter(|s| (2..=4320).contains(s)),
        exact: is("tam"),
        common: false,
    }
}

pub fn look(file: &Path) -> Result<Value, String> {
    let o = own(file)?;
    let name = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    Ok(json!({
        "yol": file.to_string_lossy(), "ad": name(file.file_name()), "klasor": file.parent().map(|d| d.to_string_lossy()),
        "en": o.w, "boy": o.h, "kare": (o.fps * 100.0).round() / 100.0, "sure": o.seconds, "ses": o.sound.is_some(),
        "boyut": size_text(o.bytes), "boylar": SIDES.iter().map(|(s, n)| json!({"boy": s, "ad": n})).collect::<Vec<_>>(),
        "kisa": plan::side_name(o.w.min(o.h)), "parlak": o.hdr.is_some(), "dil": dil::code(), "jeton": crate::api::token(),
    }))
}

pub fn outcome(file: &Path, wish: &Wish) -> Result<Value, String> {
    let own = own(file)?;
    let there = is_there(file, &own, wish);
    let will = done(file, &own, wish);
    let copy = will.copies(&own);
    let n = plan::numbers(&own, &will, 1.0);
    let size = if copy { will.size(&own) } else { n.map_or((0, 0), |n| n.size) };
    let (from, to) = will.span(&own);
    let bytes = if copy { size_text(will.taken_over(&own) as u64) } else { String::new() };
    Ok(json!({
        "en": size.0, "boy": size.1, "kare": if copy { own.fps } else { n.map_or(0.0, |n| n.fps) }.round(),
        "kopya": copy, "bas": from, "son": to, "ayni": there, "uzun": !copy && n.is_none(),
        "mb": wish.goal.mb(), "boyut": bytes, "ad": format!("{}.mp4", stem(file, &own, &will)),
    }))
}

pub fn picture(file: &Path, at: f64) -> Result<Vec<u8>, String> {
    if !at.is_finite() || at < 0.0 {
        return Err("an".into());
    }
    let mut cmd = Command::new(jobs::which("ffmpeg").ok_or(t!("ffmpeg kurulu değil"))?);
    cmd.args(["-v", "error", "-nostdin", "-noaccurate_seek", "-ss", &format!("{at:.3}"), "-i"]).arg(file);
    cmd.args(["-map", "0:V:0", "-frames:v", "1", "-vf", "scale=-2:120", "-pix_fmt", "yuvj420p", "-q:v", "5", "-f", "mjpeg", "pipe:1"]);
    let said = cmd.stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
    if said.stdout.is_empty() { Err(dil::word(UNREADABLE).into()) } else { Ok(said.stdout) }
}

pub fn job(file: &Path, wish: &Wish, progress: &Progress) -> Result<Vec<String>, String> {
    progress.say(t!("Video hazırlanıyor"));
    match make(file, wish, progress, (0.0, 1.0)) {
        Ok((made, (was, is))) => {
            let sizes = t!("Önce {}, şimdi {}", size_text(was), size_text(is));
            progress.sizes(&sizes);
            crate::notify("video-x-generic", t!("Video hazır"), &format!("{}\n{sizes}", made.file_name().unwrap_or_default().to_string_lossy()));
            Ok(vec![made.to_string_lossy().into_owned()])
        }
        Err(No::Pointless(why) | No::Cannot(why)) => Err(why),
    }
}

pub fn is_film(file: &Path) -> bool {
    file.is_absolute() && convert::kind_of(file) == Some(convert::Kind::Video) && file.is_file()
}

#[cfg(test)]
mod tests;
