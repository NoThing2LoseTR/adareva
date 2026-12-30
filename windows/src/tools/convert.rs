use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use windows::core::HSTRING;

use super::documents::{self, Engine, WorkDir};
use super::filee::packs::{self, FFMPEG, FILEE, Pack};
use super::filee::run::{self, How};
use super::filee::{self, Step};
use super::office::Made;
use super::pdf::{self, Page};
use super::edit::No;
use super::film::{self, plan::Wish};
use super::{News, media};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net;
use crate::render::picture;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Picture,
    Sound,
    Video,
    Document,
    Pdf,
    Sheet,
    Slides,
}

impl Kind {
    pub fn is_document(self) -> bool {
        !matches!(self, Kind::Picture | Kind::Sound | Kind::Video)
    }
}

pub const SOUND: [&str; 9] = ["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"];
pub const VIDEO: [&str; 11] = ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg", "mpeg"];

pub const DOCUMENT: [&str; 7] = ["docx", "doc", "docm", "dotx", "rtf", "odt", "txt"];
pub const SHEET: [&str; 6] = ["xlsx", "xls", "xlsm", "xlsb", "ods", "csv"];
pub const SLIDES: [&str; 6] = ["pptx", "ppt", "pptm", "ppsx", "pps", "odp"];

#[cfg(test)]
fn endings() -> impl Iterator<Item = &'static str> {
    let of = |l: &'static [&'static str]| l.iter().copied();
    of(&picture::ENDINGS).chain(of(&SOUND)).chain(of(&VIDEO)).chain(of(&DOCUMENT)).chain(of(&SHEET)).chain(of(&SLIDES)).chain(["pdf"])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Png,
    Jpg,
    Pdf,
    Bmp,
    Tiff,
    Mp4,
    Mp4At(u32),
    Mp3,
    M4a,
    Wav,
    Flac,
    Docx,
    Rtf,
    Txt,
    Xlsx,
    Csv,
    Pptx,
}

pub const SIZES: [To; 4] = [To::Mp4At(2160), To::Mp4At(1440), To::Mp4At(1080), To::Mp4At(720)];

impl To {
    pub fn label(self) -> &'static str {
        match self {
            To::Png => "PNG",
            To::Jpg => "JPG",
            To::Pdf => "PDF",
            To::Bmp => "BMP",
            To::Tiff => "TIFF",
            To::Mp4 => "MP4",
            To::Mp4At(2160) => "MP4 4K",
            To::Mp4At(1440) => "MP4 1440p",
            To::Mp4At(1080) => "MP4 1080p",
            To::Mp4At(_) => "MP4 720p",
            To::Mp3 => "MP3",
            To::M4a => "M4A",
            To::Wav => "WAV",
            To::Flac => "FLAC",
            To::Docx => "Word",
            To::Rtf => "RTF",
            To::Txt => crate::i18n::tr("Text"),
            To::Xlsx => "Excel",
            To::Csv => "CSV",
            To::Pptx => "PowerPoint",
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            To::Png => "png",
            To::Jpg => "jpg",
            To::Pdf => "pdf",
            To::Bmp => "bmp",
            To::Tiff => "tiff",
            To::Mp4 | To::Mp4At(_) => "mp4",
            To::Mp3 => "mp3",
            To::M4a => "m4a",
            To::Wav => "wav",
            To::Flac => "flac",
            To::Docx => "docx",
            To::Rtf => "rtf",
            To::Txt => "txt",
            To::Xlsx => "xlsx",
            To::Csv => "csv",
            To::Pptx => "pptx",
        }
    }
}

pub fn ending_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let e = ending_of(path);
    let e = e.as_str();
    let kinds: [(&[&str], Kind); 7] = [
        (&picture::ENDINGS, Kind::Picture),
        (&SOUND, Kind::Sound),
        (&VIDEO, Kind::Video),
        (&DOCUMENT, Kind::Document),
        (&["pdf"], Kind::Pdf),
        (&SHEET, Kind::Sheet),
        (&SLIDES, Kind::Slides),
    ];
    kinds.into_iter().find(|(all, _)| all.contains(&e)).map(|(_, k)| k)
}

pub fn together(files: &[String]) -> Option<(Kind, Vec<String>)> {
    let kind = files.iter().find_map(|f| kind_of(f))?;
    Some((kind, files.iter().filter(|f| kind_of(f) == Some(kind)).cloned().collect()))
}

pub fn offers(kind: Kind, files: &[String], engine: Option<Engine>, side: Option<u32>) -> Vec<To> {
    let own = side.unwrap_or(1080 + 1);
    let film: Vec<To> = std::iter::once(To::Mp4).chain(SIZES.into_iter().filter(|to| matches!(to, To::Mp4At(s) if *s < own))).chain([To::Mp3, To::Wav]).collect();
    let all: &[To] = match kind {
        Kind::Picture => &[To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp],
        Kind::Sound => &[To::Mp3, To::M4a, To::Wav, To::Flac],
        Kind::Video => &film,
        Kind::Pdf if engine == Some(Engine::Libre) => &[To::Docx, To::Jpg, To::Png],
        Kind::Pdf if engine.is_some() => &[To::Docx, To::Txt, To::Jpg, To::Png],
        Kind::Pdf => &[To::Jpg, To::Png],
        _ if engine.is_none() => &[],
        Kind::Document => &[To::Pdf, To::Docx, To::Txt, To::Rtf, To::Jpg, To::Png],
        Kind::Sheet => &[To::Pdf, To::Xlsx, To::Csv],
        Kind::Slides => &[To::Pdf, To::Pptx, To::Jpg, To::Png],
    };
    let same = |to: To, file: &str| match ending_of(file).as_str() {
        "jpeg" | "jfif" => to == To::Jpg,
        "tif" => to == To::Tiff,
        e => !matches!(to, To::Mp4At(_)) && e == to.ending(),
    };
    all.iter().copied().filter(|to| !files.iter().all(|f| same(*to, f))).collect()
}

pub fn free_name(dir: &Path, stem: &str, ending: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let name = |stem: &str| if ending.is_empty() { stem.to_string() } else { format!("{stem}.{ending}") };
    let first = dir.join(name(stem));
    if !taken(&first) {
        return first;
    }
    (2..).map(|n| dir.join(name(&format!("{stem} ({n})")))).find(|p| !taken(p)).unwrap_or(first)
}

pub(super) fn until_free<T>(dir: &Path, stem: &str, ending: &str, make: impl Fn(&Path) -> io::Result<T>) -> io::Result<(PathBuf, T)> {
    const TRIES: usize = 50;
    let mut last = io::Error::from(ErrorKind::AlreadyExists);
    for _ in 0..TRIES {
        let path = free_name(dir, stem, ending, Path::exists);
        match make(&path) {
            Ok(t) => return Ok((path, t)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

pub fn write_new(dir: &Path, stem: &str, ending: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let (path, mut file) = until_free(dir, stem, ending, |p| OpenOptions::new().write(true).create_new(true).open(p))?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })?;
    Ok(path)
}

pub(super) struct Unfinished(pub(super) PathBuf);

impl Unfinished {
    pub(super) fn begin(dir: &Path, name: &str) -> io::Result<Unfinished> {
        write_new(dir, name, "part", &[]).map(Unfinished)
    }

    pub(super) fn finish(self, dir: &Path, stem: &str, ending: &str) -> io::Result<PathBuf> {
        let from = HSTRING::from(self.0.as_path());
        let moved = |to: &Path| unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from);
        until_free(dir, stem, ending, moved).map(|(path, _)| path)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn cannot(what: &str, e: impl std::fmt::Display) -> String {
    log::debug(&format!("convert: {what}: {e}"));
    crate::i18n::tr(what).to_string()
}

pub(super) const UNREADABLE: &str = k!("Windows can't read that picture");

pub(super) fn read(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, file: &str) -> Result<(u32, u32, Vec<u8>), String> {
    picture::open(wic, Path::new(file)).and_then(|p| picture::pixels(wic, &p, u32::MAX)).map_err(|e| cannot(UNREADABLE, e))
}

fn picture_bytes(files: &[String], to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<u8>, String> {
    let wic = picture::factory().map_err(|e| cannot(k!("Windows' picture support is missing"), e))?;
    let format = match to {
        To::Jpg | To::Pdf => picture::Format::Jpeg,
        To::Bmp => picture::Format::Bmp,
        To::Tiff => picture::Format::Tiff,
        _ => picture::Format::Png,
    };
    let encode = |file: &String| -> Result<Page, String> {
        let (w, h, px) = read(&wic, file)?;
        let jpeg = picture::encode(&wic, w, h, &px, format).map_err(|e| cannot(k!("That picture couldn't be written"), e))?;
        Ok(Page { jpeg, size: (w, h) })
    };
    if to != To::Pdf {
        return files.first().ok_or_else(|| crate::i18n::tr(UNREADABLE).to_string()).and_then(encode).map(|p| p.jpeg);
    }
    let mut pages = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let named = |why: String| format!("{why}: {}", Path::new(f).file_name().unwrap_or_default().to_string_lossy());
        pages.push(encode(f).map_err(|e| if files.len() > 1 { named(e) } else { e })?);
        progress((i + 1) as f32 / files.len() as f32);
    }
    Ok(pdf::write(&pages))
}

pub(super) const NO_ROOM: &str = k!("That folder can't be written to");

fn cleaned(name: &str) -> String {
    let ok = |c: char| !c.is_control() && !"<>:\"/\\|?*".contains(c);
    let name: String = name.chars().map(|c| if ok(c) { c } else { '_' }).collect();
    name.trim().trim_end_matches('.').to_string()
}

fn new_folder(dir: &Path, name: &str) -> io::Result<PathBuf> {
    free_folder(dir, name, |p| std::fs::create_dir(p))
}

pub(super) fn free_folder(dir: &Path, name: &str, make: impl Fn(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} ({n})")));
    for path in names.map(|n| dir.join(n)).take(1000) {
        match make(&path) {
            Err(_) if path.exists() => {}
            done => return done.map(|()| path),
        }
    }
    Err(io::Error::from(ErrorKind::AlreadyExists))
}

fn place(made: &[Made], dir: &Path, stem: &str, ending: &str, stop: &AtomicBool) -> io::Result<PathBuf> {
    if let [(one, _)] = made {
        let part = Unfinished::begin(dir, &format!("{stem}.{ending}"))?;
        std::fs::copy(one, &part.0)?;
        return part.finish(dir, stem, ending);
    }
    let folder = new_folder(dir, &format!("{stem}.part"))?;
    let digits = made.len().to_string().len();
    let fill = || {
        for (i, (file, name)) in made.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(io::Error::from(ErrorKind::Interrupted));
            }
            let own = if name.is_empty() { format!("{stem} {:0digits$}", i + 1) } else { format!("{stem} - {}", cleaned(name)) };
            std::fs::copy(file, free_name(&folder, &own, ending, Path::exists))?;
        }
        let from = HSTRING::from(folder.as_path());
        free_folder(dir, stem, |to| unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from))
    };
    fill().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&folder);
    })
}

fn make(files: &[String], kind: Kind, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<String, No> {
    let first = Path::new(&files[0]);
    if matches!(to, To::Mp4 | To::Mp4At(_)) {
        let own = film::own(first)?;
        let side = if let To::Mp4At(s) = to { Some(s).filter(|s| *s < own.w.min(own.h)) } else { None };
        let wish = Wish { side, common: true, ..Wish::default() };
        return film::make(first, &wish, stop, progress).map(|(made, _)| made.to_string_lossy().into_owned());
    }
    let (dir, stem) = first.parent().zip(first.file_stem()).ok_or_else(|| No::Cannot(crate::i18n::tr("That file has no name").into()))?;
    let stem = stem.to_string_lossy();
    if kind.is_document() {
        let work = WorkDir::new().map_err(|e| cannot(k!("There is no room to work in"), e))?;
        let made = documents::make(first, kind, to, &work, stop, progress)?;
        if stop.load(Ordering::Relaxed) || made.is_empty() {
            return Err(if made.is_empty() { No::Cannot(crate::i18n::tr("Nothing came out of that file").into()) } else { No::Stopped });
        }
        let placed = place(&made, dir, &stem, to.ending(), stop).map(|p| p.to_string_lossy().into_owned());
        return placed.map_err(|e| if e.kind() == ErrorKind::Interrupted { No::Stopped } else { No::Cannot(cannot(NO_ROOM, e)) });
    }
    let part = Unfinished::begin(dir, &format!("{stem}.{}", to.ending())).map_err(|e| cannot(NO_ROOM, e))?;
    match kind {
        Kind::Picture => std::fs::write(&part.0, picture_bytes(files, to, stop, progress)?).map_err(|e| cannot(NO_ROOM, e))?,
        _ => media::convert(first, &part.0, to, stop, progress)?,
    }
    let done = part.finish(dir, &stem, to.ending()).map_err(|e| cannot(NO_ROOM, e))?;
    Ok(done.to_string_lossy().into_owned())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub made: Vec<String>,
    pub failed: Vec<String>,
    pub why: String,
    pub stopped: bool,
    pub missing: Vec<&'static Pack>,
    pub sizes: (u64, u64),
}

impl Outcome {
    pub(super) fn fail(&mut self, files: &[String], why: String) {
        if self.failed.is_empty() {
            self.why = why;
        }
        self.failed.extend_from_slice(files);
    }

    pub(super) fn miss(&mut self, id: &str) {
        let pack = packs::by_id(id).filter(|p| !(p.is_here() || p.is_the_users() || self.missing.contains(p)));
        self.missing.extend(pack);
    }

    fn miss_filee(&mut self, file: &str, to: To) {
        let known = filee::formats::of(file).and_then(run::known);
        let (Some(a), Some(to)) = (known, super::offers::format_of(to)) else { return };
        let more = a.later.iter().find(|(t, _)| t == to.id).map(|(_, needs)| needs.as_slice());
        if more.is_some() || a.now.iter().any(|t| t == to.id) {
            [FILEE].into_iter().chain(more.unwrap_or_default().iter().map(String::as_str)).for_each(|id| self.miss(id));
        }
    }
}

pub fn convert(files: &[String], kind: Kind, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    let jobs: Vec<&[String]> = if to == To::Pdf && kind == Kind::Picture { vec![files] } else { files.chunks(1).collect() };
    let mut out = Outcome::default();
    for (i, job) in jobs.iter().enumerate() {
        let part = |p: f32| progress((i as f32 + p) / jobs.len() as f32);
        let done = if stop.load(Ordering::Relaxed) { Err(No::Stopped) } else { make(job, kind, to, stop, &part) };
        match done {
            Ok(file) => out.made.push(file),
            Err(No::Stopped) => {
                out.stopped = true;
                break;
            }
            Err(No::Pointless(why)) => out.fail(&job[..1], why),
            Err(No::Cannot(why)) => match by_filee(job, to, stop, &part) {
                Some((file, without, its)) => {
                    out.made.push(file);
                    if !without.is_empty() {
                        out.fail(&without, its);
                    }
                }
                None => {
                    match to {
                        To::Mp4 | To::Mp4At(_) => out.miss(FFMPEG),
                        _ => out.miss_filee(&job[0], to),
                    }
                    out.fail(&job[..1], why);
                }
            },
        }
        part(1.0);
    }
    out
}

fn by_filee(files: &[String], to: To, stop: &AtomicBool, part: &dyn Fn(f32)) -> Option<(String, Vec<String>, String)> {
    let f = super::offers::format_of(to).filter(|_| filee::engine::ready())?;
    let how = if files.len() > 1 { How::Recipe(super::offers::MERGE) } else { How::To(f) };
    let o = filee::job::make(files, how, stop, part);
    o.made.into_iter().next().map(|file| (file, o.failed, o.why))
}

struct Going {
    stop: Arc<AtomicBool>,
    own: bool,
}

static RUNNING: Mutex<Vec<Going>> = Mutex::new(Vec::new());

fn running() -> std::sync::MutexGuard<'static, Vec<Going>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn busy() -> bool {
    !running().is_empty()
}

pub fn taken() -> bool {
    running().iter().any(|g| g.own)
}

pub(super) fn begin(own: bool) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    running().push(Going { stop: stop.clone(), own });
    stop
}

pub(super) fn over(stop: &Arc<AtomicBool>) {
    running().retain(|g| !Arc::ptr_eq(&g.stop, stop));
}

pub fn end() {
    const WAIT: Duration = Duration::from_secs(3);
    let since = Instant::now();
    for g in running().iter() {
        g.stop.store(true, Ordering::Relaxed);
    }
    while busy() && since.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn start(job: u64, files: Vec<String>, kind: Kind, to: To, tx: EventSender) -> Arc<AtomicBool> {
    start_with(job, tx, move |stop, progress| convert(&files, kind, to, stop, progress))
}

pub(super) fn start_with(job: u64, tx: EventSender, make: impl FnOnce(&AtomicBool, &(dyn Fn(f32) + Sync)) -> Outcome + Send + 'static) -> Arc<AtomicBool> {
    let stop = begin(true);
    let flag = stop.clone();
    net::spawn("convert", move || {
        let tell = std::sync::Mutex::new((tx.clone(), 0.0f32));
        let progress = |part: f32| {
            if let Ok(mut t) = tell.lock() {
                if part - t.1 >= 0.01 {
                    t.1 = part;
                    t.0.send(AppEvent::Tool(News::Progress { job, part, step: Step::Converting }));
                }
            }
        };
        let outcome = make(&flag, &progress);
        over(&flag);
        tx.send(AppEvent::Tool(News::Converted { job, outcome }));
    });
    stop
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn files_are_told_apart_by_their_endings() {
        assert_eq!(kind_of("D:\\a.JPG"), Some(Kind::Picture));
        assert_eq!(kind_of("D:\\a.flac"), Some(Kind::Sound));
        assert_eq!(kind_of("D:\\a.mkv"), Some(Kind::Video));
        assert_eq!(kind_of("D:\\a.DOCX"), Some(Kind::Document));
        assert_eq!(kind_of("D:\\a.pdf"), Some(Kind::Pdf));
        assert_eq!(kind_of("D:\\a.csv"), Some(Kind::Sheet));
        assert_eq!(kind_of("D:\\a.ppt"), Some(Kind::Slides));
        assert_eq!(kind_of("D:\\a.exe"), None);
        assert!(endings().all(|e| kind_of(&format!("a.{e}")).is_some()));
        assert_eq!(kind_of("D:\\folder"), None);
    }

    #[test]
    fn a_mixed_lot_goes_by_the_first_that_can_be_converted() {
        let (k, f) = together(&s(&["x.zip", "a.png", "b.mp3", "c.jpg"])).unwrap();
        assert_eq!((k, f), (Kind::Picture, s(&["a.png", "c.jpg"])));
        assert!(together(&s(&["x.zip"])).is_none());
    }

    #[test]
    fn the_format_it_already_has_is_not_offered() {
        let offers = |k, f: &[&str]| offers(k, &s(f), Some(Engine::Office), None);
        assert!(!offers(Kind::Picture, &["a.jpeg"]).contains(&To::Jpg));
        assert!(offers(Kind::Picture, &["a.jpeg", "b.png"]).contains(&To::Jpg));
        assert_eq!(offers(Kind::Document, &["a.docx"]), [To::Pdf, To::Txt, To::Rtf, To::Jpg, To::Png]);
        assert!(offers(Kind::Document, &["a.doc"]).contains(&To::Docx));
        let film = offers(Kind::Video, &["a.mp4"]);
        assert!(!film.contains(&To::Mp4) && film.contains(&To::Mp4At(720)) && film.contains(&To::Mp3));
    }

    #[test]
    fn a_film_is_offered_the_sizes_below_its_own() {
        let of = |f: &str, side| super::offers(Kind::Video, &s(&[f]), None, side).into_iter().map(To::label).collect::<Vec<_>>();
        assert_eq!(of("a.mp4", Some(2160)), ["MP4 1440p", "MP4 1080p", "MP4 720p", "MP3", "WAV"]);
        assert_eq!(of("a.mkv", Some(4320))[..2], ["MP4", "MP4 4K"]);
        assert_eq!(of("a.mkv", Some(480)), ["MP4", "MP3", "WAV"]);
        assert_eq!(of("a.mkv", None), ["MP4", "MP4 1080p", "MP4 720p", "MP3", "WAV"]);
    }

    #[test]
    fn without_an_office_only_what_windows_can_do_is_offered() {
        assert_eq!(offers(Kind::Pdf, &s(&["a.pdf"]), None, None), [To::Jpg, To::Png]);
        assert!(offers(Kind::Document, &s(&["a.docx"]), None, None).is_empty());
        assert!(!offers(Kind::Picture, &s(&["a.webp"]), None, None).is_empty());
        assert!(offers(Kind::Pdf, &s(&["a.pdf"]), Some(Engine::Libre), None).contains(&To::Docx));
    }

    #[test]
    fn several_results_get_a_folder_of_their_own() {
        let dir = std::env::temp_dir().join(format!("np-place-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let go = AtomicBool::new(false);
        let made = |names: &[&str]| -> Vec<Made> {
            let file = |(i, n): (usize, &&str)| {
                let p = dir.join("in").join(format!("{i}"));
                std::fs::write(&p, [i as u8]).unwrap();
                (p, n.to_string())
            };
            names.iter().enumerate().map(file).collect()
        };
        assert_eq!(place(&made(&["Only"]), &dir, "a", "csv", &go).unwrap(), dir.join("a.csv"));
        let pages = place(&made(&[""; 10]), &dir, "a", "png", &go).unwrap();
        assert!(pages == dir.join("a") && pages.join("a 01.png").exists() && pages.join("a 10.png").exists());
        let sheets = place(&made(&["In|Out", "In\"Out"]), &dir, "a", "csv", &go).unwrap();
        assert_eq!(sheets, dir.join("a (2)"));
        assert!(sheets.join("a - In_Out.csv").exists() && sheets.join("a - In_Out (2).csv").exists());
        go.store(true, Ordering::Relaxed);
        assert!(place(&made(&["", ""]), &dir, "b", "png", &go).is_err());
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with('b')));
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().contains(".part")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_is_ever_written_over() {
        let d = Path::new("D:\\x");
        assert_eq!(free_name(d, "a", "png", |_| false), d.join("a.png"));
        let taken = [d.join("a.png"), d.join("a (2).png")];
        assert_eq!(free_name(d, "a", "png", |p| taken.contains(&p.to_path_buf())), d.join("a (3).png"));
    }

    #[test]
    fn a_name_taken_meanwhile_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("np-taken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = Unfinished::begin(&dir, "a.png").unwrap();
        std::fs::write(&part.0, b"new").unwrap();
        let taken = dir.join("a.png");
        let raced = std::cell::Cell::new(false);
        let (path, ()) = until_free(&dir, "a", "png", |p| {
            if !raced.replace(true) {
                std::fs::write(&taken, b"theirs").unwrap();
            }
            unsafe { MoveFileExW(&HSTRING::from(part.0.as_path()), &HSTRING::from(p), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from)
        })
        .unwrap();
        assert_eq!((std::fs::read(&taken).unwrap(), std::fs::read(&path).unwrap()), (b"theirs".to_vec(), b"new".to_vec()));
        let again = Unfinished::begin(&dir, "a.png").unwrap().finish(&dir, "a", "png").unwrap();
        assert!(again.ends_with("a (3).png"));
        let p = Unfinished::begin(&dir, "b.png").unwrap();
        let name = p.0.clone();
        drop(p);
        assert!(!name.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pictures_are_converted_beside_the_originals() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join(format!("np-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wic = picture::factory().unwrap();
        let files: Vec<String> = ["a.png", "b.png"]
            .map(|n| {
                let p = dir.join(n);
                std::fs::write(&p, picture::encode(&wic, 2, 1, &[9, 9, 9, 255, 0, 0, 0, 0], picture::Format::Png).unwrap()).unwrap();
                p.to_string_lossy().into_owned()
            })
            .to_vec();
        let go = AtomicBool::new(false);
        let made = convert(&files, Kind::Picture, To::Jpg, &go, &|_| {}).made;
        assert_eq!(made.len(), 2);
        assert!(std::fs::read(&made[0]).unwrap().starts_with(&[0xFF, 0xD8]));
        let one = convert(&files, Kind::Picture, To::Pdf, &go, &|_| {}).made;
        assert_eq!(one.len(), 1);
        assert!(std::fs::read(&one[0]).unwrap().windows(8).any(|w| w == b"/Count 2"));
        let bad = dir.join("bad.png");
        std::fs::write(&bad, b"no picture").unwrap();
        let mixed = [files[0].clone(), bad.to_string_lossy().into_owned(), files[1].clone()];
        let o = convert(&mixed, Kind::Picture, To::Bmp, &go, &|_| {});
        assert_eq!((o.made.len(), o.failed.as_slice(), o.why.as_str()), (2, &mixed[1..2], UNREADABLE));
        let o = convert(&mixed, Kind::Picture, To::Pdf, &go, &|_| {});
        if filee::engine::ready() {
            assert_eq!((o.made.len(), o.failed.as_slice()), (1, &mixed[1..2]));
            assert!(!o.why.is_empty());
        } else {
            assert!(o.made.is_empty() && o.why.ends_with("bad.png"));
        }
        go.store(true, Ordering::Relaxed);
        assert_eq!(convert(&files, Kind::Picture, To::Jpg, &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
        assert!(files.iter().all(|f| Path::new(f).exists()));
        let left = std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "part"));
        assert!(!left, "an unfinished file stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn office_converts_documents() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let dir = PathBuf::from(std::env::var("NP_DOCS").expect("NP_DOCS"));
        std::fs::write(dir.join("n.csv"), "চা,10\nকফি,20\n").unwrap();
        std::fs::write(dir.join("n.txt"), "চা and coffee\n").unwrap();
        let go = AtomicBool::new(false);
        let run = |file: &str, to: To| {
            let since = Instant::now();
            let path = dir.join(file).to_string_lossy().into_owned();
            let before = std::fs::read(&path).unwrap();
            let kind = kind_of(&path).unwrap();
            let o = convert(&[path.clone()], kind, to, &go, &|_| {});
            assert_eq!(std::fs::read(&path).unwrap(), before, "{file} was changed");
            let name = |p: &String| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
            println!("{file} -> {}: {:?} {} ({} ms)", to.label(), o.made.iter().map(name).collect::<Vec<_>>(), o.why, since.elapsed().as_millis());
            o
        };
        let pairs = [
            ("a.docx", To::Pdf), ("a.docx", To::Txt), ("a.docx", To::Rtf), ("a.docx", To::Jpg), ("n.txt", To::Docx),
            ("a.pdf", To::Docx), ("a.pdf", To::Txt), ("a.pdf", To::Png),
            ("b.xlsx", To::Pdf), ("b.xlsx", To::Csv), ("n.csv", To::Xlsx),
            ("c.pptx", To::Pdf), ("c.pptx", To::Png), ("b.pdf", To::Jpg),
        ];
        for (file, to) in pairs {
            assert_eq!(run(file, to).made.len(), 1, "{file}");
        }
        for file in ["lockeda.docx", "locked.xlsx", "lockedc.pptx"] {
            assert_eq!(run(file, To::Pdf).why, super::super::pages::LOCKED);
        }
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(700));
                go.store(true, Ordering::Relaxed);
            });
            let o = run("a.pdf", To::Docx);
            assert!(o.stopped && o.made.is_empty());
        });
    }
}
