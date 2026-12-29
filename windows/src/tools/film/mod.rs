mod crop;
mod ffmpeg;
pub mod plan;
mod sight;
mod sound;
mod view;
pub mod window;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use serde_json::Value;

use super::convert::{NO_ROOM, Unfinished, cannot, ending_of};
use super::edit::No;
use super::{media, names};
use crate::i18n::{tr, trf};
use crate::log;
use plan::{CARDS, Coder, Goal, Own, Wish};

const UNREADABLE: &str = k!("The video can't be read");

#[derive(Debug)]
pub enum News {
    Side { of: String, side: Option<u32> },
    Open(String),
    Made(String),
    Unmade(String),
}

pub fn can_edit() -> bool {
    ffmpeg::programs().is_some()
}

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|w| w.to_string()).collect()
}

fn probe(program: &Path, file: &Path, mut args: Vec<String>) -> Result<Vec<u8>, String> {
    args.push(file.to_string_lossy().into_owned());
    ffmpeg::ask(program, &args, &|| false)
}

fn changed(file: &Path) -> Option<(u64, SystemTime)> {
    let m = file.metadata().ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?))
}

pub fn own(file: &Path) -> Result<Own, String> {
    type Known = (PathBuf, (u64, SystemTime), Own);
    static LAST: Mutex<Option<Known>> = Mutex::new(None);
    let now = changed(file).ok_or_else(|| tr(UNREADABLE).to_string())?;
    let last = || LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, own)) = last().as_ref().filter(|(f, at, _)| f == file && *at == now) {
        return Ok(own.clone());
    }
    let by_ffprobe = || {
        let (_, program) = ffmpeg::programs()?;
        let said = probe(&program, file, words(&plan::PROBE)).inspect_err(|e| log::debug(&format!("film: ffprobe: {e}"))).ok()?;
        plan::own(&serde_json::from_slice::<Value>(&said).ok()?)
    };
    let own = by_ffprobe().or_else(|| media::own(file)).filter(|o| o.w > 0 && o.h > 0).ok_or_else(|| tr(UNREADABLE).to_string())?;
    *last() = Some((file.to_path_buf(), now, own.clone()));
    Ok(own)
}

pub fn side(files: &[String]) -> Option<u32> {
    files.iter().take(6).filter_map(|f| own(Path::new(f)).ok()).map(|o| o.w.min(o.h)).max()
}

fn is_there(file: &Path, own: &Own, wish: &Wish) -> bool {
    let named = matches!(ending_of(&file.to_string_lossy()).as_str(), "mp4" | "m4v");
    wish.is_there(own) && (named || wish.goal != Goal::Source)
}

fn done(file: &Path, own: &Own, wish: &Wish) -> Wish {
    let (from, to) = wish.span(own);
    if wish.time.is_none() || from <= 0.0 || !wish.copies(own) {
        return wish.clone();
    }
    let said = ffmpeg::programs().and_then(|(_, program)| probe(&program, file, plan::before_args(own, from)).ok());
    let at = said.and_then(|said| plan::before(own, &String::from_utf8_lossy(&said), from));
    at.map_or_else(|| Wish { exact: true, ..wish.clone() }, |from| Wish { time: Some((from, to)), ..wish.clone() })
}

fn stem(file: &Path, own: &Own, wish: &Wish) -> String {
    names::film_stem(&plan::tag(own, wish), &file.file_stem().unwrap_or_default().to_string_lossy())
}

pub fn too_long(mb: u32) -> String {
    trf("That film is too long to fit into {} MB", &[&mb])
}

pub fn make(file: &Path, wish: &Wish, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(PathBuf, (u64, u64)), No> {
    let own = own(file)?;
    if is_there(file, &own, wish) {
        return Err(No::Pointless(match (wish.goal, wish.goal.mb()) {
            (_, Some(mb)) => trf("That film is smaller than {} MB as it is", &[&mb]),
            (Goal::YouTube, _) => tr("This video can go to YouTube just as it is").into(),
            _ => tr("This video is already like that").into(),
        }));
    }
    let wish = done(file, &own, wish);
    let dir = file.parent().ok_or_else(|| No::Cannot(tr("That file has no name").into()))?;
    let stem = stem(file, &own, &wish);
    let part = Unfinished::begin(dir, &format!("{stem}.mp4")).map_err(|e| cannot(NO_ROOM, e))?;
    let by_windows = || media::film(file, &part.0, &own, &wish, stop, progress);
    match ffmpeg::programs() {
        Some((program, _)) => match write(&program, file, &own, &wish, &part.0, stop, progress) {
            Err(e) if !e.is_empty() && media::can(&wish) && e != too_long(wish.goal.mb().unwrap_or(0)) => by_windows()?,
            done => done?,
        },
        None => by_windows()?,
    }
    let is = part.0.metadata().map(|m| m.len()).unwrap_or(0);
    let made = part.finish(dir, &stem, "mp4").map_err(|e| cannot(NO_ROOM, e))?;
    Ok((made, (own.bytes, is)))
}

fn write(program: &Path, file: &Path, own: &Own, wish: &Wish, new: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<(), String> {
    let seconds = wish.seconds(own);
    let notes = ffmpeg::Notes::new();
    let (path, out, log) = (file.to_string_lossy(), new.to_string_lossy(), notes.0.to_string_lossy());
    let (mut less, mut at) = (1.0, 0.0f32);
    let mut last = String::new();
    for coder in plan::coders(own, wish, &CARDS) {
        for _ in 0..plan::TRIES {
            let mb = wish.goal.mb();
            let runs = plan::runs(own, wish, coder, less, &path, &out, &log).ok_or_else(|| too_long(mb.unwrap_or(0)))?;
            let end = if mb.is_some() { at + (1.0 - at) * 0.8 } else { 1.0 };
            let mut step = at;
            let mut went = Ok(());
            for (i, run) in runs.iter().enumerate() {
                let until = if i + 1 == runs.len() { end } else { at + (end - at) * 0.35 };
                went = ffmpeg::run(program, run, seconds, stop, &|p| progress(step + (until - step) * p));
                step = until;
                if went.is_err() {
                    break;
                }
            }
            if stop.load(Ordering::Relaxed) {
                return Err(String::new());
            }
            let is = new.metadata().map(|m| m.len()).unwrap_or(0);
            match (went, mb) {
                (Ok(()), Some(mb)) if is > plan::bytes(mb) => {
                    log::debug(&format!("film: {is} bytes for {mb} MB, once more"));
                    last = too_long(mb);
                    at = end;
                    if coder == Coder::Copy {
                        break;
                    }
                    less = plan::less(mb, is, less);
                }
                (Ok(()), _) if is > 0 => return Ok(()),
                (went, _) => {
                    last = cannot(k!("This file couldn't be converted"), format!("{coder:?}: {}", went.err().unwrap_or_default()));
                    break;
                }
            }
        }
    }
    Err(last)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Coming {
    pub size: (u32, u32),
    pub copy: bool,
    pub span: (f64, f64),
    pub there: bool,
    pub long: bool,
    pub bytes: Option<u64>,
}

pub fn coming(file: &Path, own: &Own, wish: &Wish) -> Coming {
    let will = done(file, own, wish);
    let copy = will.copies(own);
    let n = plan::numbers(own, &will, 1.0);
    Coming {
        size: if copy { will.size(own) } else { n.map_or((0, 0), |n| n.size) },
        copy,
        span: will.span(own),
        there: is_there(file, own, wish),
        long: !copy && n.is_none(),
        bytes: copy.then(|| will.taken_over(own) as u64),
    }
}

#[cfg(test)]
mod tests;
