use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use super::{Step, engine, kit, run};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::tools::News;
use crate::{log, net};

#[derive(Debug)]
pub struct Pack {
    pub id: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    size: (u32, u32),
}

impl PartialEq for Pack {
    fn eq(&self, other: &Pack) -> bool {
        self.id == other.id
    }
}

pub static ALL: [Pack; 8] = [
    Pack {
        id: FILEE,
        name: "Filee",
        title: k!("File converter"),
        about: k!("Turns pictures, PDFs, Word files, archives and many others into hundreds of formats, and does most of the jobs offered on the island: join, split, one ZIP, remove the background. Without it Adareva makes only what Windows can, such as JPG, PNG, PDF, MP4 and MP3. All packages below except FFmpeg work through it and bring it along."),
        size: (0, 0),
    },
    Pack {
        id: FFMPEG,
        name: "FFmpeg",
        title: k!("Video and sound"),
        about: k!("For video and music: the video editor, cropping and cutting, sharper videos for YouTube or WhatsApp, other video and sound formats, and HEIC pictures. It also reads videos that Windows can't, so they can be a wallpaper."),
        size: (0, 0),
    },
    Pack {
        id: "libreoffice",
        name: "LibreOffice",
        title: k!("Office documents"),
        about: k!("Opens old and other Office files: DOC, PPT, ODT, ODP and RTF. Word, Excel and PowerPoint files keep their look better when they become a PDF or a picture. Not needed where Microsoft Office is installed."),
        size: (423, 1265),
    },
    Pack {
        id: "pandoc",
        name: "Pandoc",
        title: k!("Writing formats"),
        about: k!("For the formats of writers and programmers: LaTeX, RST, Org, AsciiDoc and the like, and to make a PowerPoint out of a Word file. PDF, Word and plain text don't need it."),
        size: (0, 0),
    },
    Pack {
        id: "calibre",
        name: "calibre",
        title: k!("E-books for Kindle"),
        about: k!("Makes books for Kindle and other readers: MOBI, AZW3, LIT and more. Reading them, and making EPUB or PDF, works without it."),
        size: (297, 663),
    },
    Pack {
        id: "tesseract",
        name: "Tesseract",
        title: k!("Reading text in pictures"),
        about: k!("Makes a scanned PDF searchable, and writes down subtitles that are only pictures (DVD, SUP). It reads Turkish and English."),
        size: (0, 0),
    },
    Pack {
        id: "ghostscript",
        name: "Ghostscript",
        title: k!("Print files (EPS, PS)"),
        about: k!("Opens and makes the files printing houses and drawing programs use: EPS and PS. PDFs don't need it."),
        size: (0, 0),
    },
    Pack {
        id: "weasyprint",
        name: "WeasyPrint",
        title: k!("Web pages as a PDF"),
        about: k!("Saved web pages, e-mails and Markdown files become a PDF that looks as it does in the browser. Without it they become one too, but plainer."),
        size: (32, 65),
    },
];

pub const FILEE: &str = "filee";
pub const FFMPEG: &str = "ffmpeg";

static FOR_DVDS: Pack = Pack { id: DVDS, name: "FFmpeg (DVD)", title: "", about: "", size: (105, 272) };
pub(super) const DVDS: &str = "ffmpeg-dvd";

pub fn by_id(id: &str) -> Option<&'static Pack> {
    ALL.iter().chain([&FOR_DVDS]).find(|p| p.id == id)
}

pub fn all_of(ids: &[String]) -> Option<Vec<&'static Pack>> {
    ids.iter().map(|id| by_id(id)).collect()
}

pub fn mb(packs: &[&Pack]) -> u32 {
    packs.iter().map(|p| p.mb()).sum()
}

pub fn names(packs: &[&Pack]) -> String {
    packs.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")
}

impl Pack {
    pub fn mb(&self) -> u32 {
        kit::of(self.id).map_or(self.size.0, |k| k.mb())
    }

    pub fn open_mb(&self) -> u32 {
        kit::of(self.id).map_or(self.size.1, |k| (k.open as f64 / 1e6).round() as u32)
    }

    fn needs_filee(&self) -> bool {
        !matches!(self.id, FILEE | FFMPEG)
    }

    fn folder(&self) -> PathBuf {
        engine::own_data().join("engines").join(if self.id == DVDS { FFMPEG } else { self.id })
    }

    pub fn is_here(&self) -> bool {
        #[cfg(test)]
        if tests::THERE.get().contains(&self.id) {
            return true;
        }
        match self.id {
            FILEE => engine::ready(),
            DVDS => self.folder().is_dir() && !kit::reads_no_dvds(),
            _ => kit::of(self.id).map_or_else(|| self.folder().is_dir(), |k| k.is_here()),
        }
    }

    pub fn is_the_users(&self) -> bool {
        match self.id {
            "libreoffice" => super::super::libre::is_here(),
            FFMPEG => !self.is_here() && super::super::film::can_edit(),
            _ => false,
        }
    }

    fn places(&self) -> Vec<PathBuf> {
        if self.id == FILEE {
            return engine::folders();
        }
        let kits = kit::of(self.id).map(|k| k.folders).unwrap_or_default();
        let mut all: Vec<PathBuf> = kits.iter().map(|f| engine::home().join(f)).collect();
        if !all.contains(&self.folder()) {
            all.push(self.folder());
        }
        all
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Away,
    Here,
    Theirs,
    Waiting,
    Getting(Step, f32),
    Leaving,
    Removing,
}

struct Asked {
    id: &'static str,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct Work {
    now: Option<(&'static str, Step, f32)>,
    asked: Vec<Asked>,
    going: Vec<&'static str>,
    leaving: Vec<Asked>,
    trouble: Vec<(&'static str, String)>,
}

static WORK: Mutex<Work> = Mutex::new(Work { now: None, asked: Vec::new(), going: Vec::new(), leaving: Vec::new(), trouble: Vec::new() });

fn work() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn state(p: &Pack) -> State {
    {
        let w = work();
        if w.going.contains(&p.id) {
            return State::Removing;
        }
        if w.leaving.iter().any(|a| a.id == p.id) {
            return State::Leaving;
        }
        if let Some((_, step, part)) = w.now.filter(|(id, ..)| *id == p.id) {
            return State::Getting(step, part);
        }
        if w.asked.iter().any(|a| a.id == p.id) {
            return State::Waiting;
        }
    }
    match (p.is_here(), p.is_the_users()) {
        (true, _) => State::Here,
        (_, true) => State::Theirs,
        _ => State::Away,
    }
}

pub fn trouble(p: &Pack) -> Option<String> {
    work().trouble.iter().find(|(id, _)| *id == p.id).map(|(_, why)| why.clone())
}

static GETTING: Mutex<()> = Mutex::new(());

fn turn(stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<MutexGuard<'static, ()>, String> {
    loop {
        match GETTING.try_lock() {
            Ok(g) => return Ok(g),
            Err(TryLockError::Poisoned(p)) => return Ok(p.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let now = work().now;
        if let Some((_, step, part)) = now {
            say(step, part);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn get(p: &'static Pack, stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    let _mine = turn(stop, say)?;
    let first = by_id(FILEE).filter(|f| p.needs_filee() && !f.is_here());
    for p in first.into_iter().chain([p]).filter(|p| !p.is_here()) {
        fetch(p, stop, say)?;
    }
    Ok(())
}

fn fetch(p: &'static Pack, stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    let tell = |step: Step, part: f32| {
        work().now = Some((p.id, step, part));
        say(step, part);
    };
    tell(Step::Getting(p.name, p.mb()), 0.0);
    let done = match kit::of(p.id) {
        Some(k) => kit::get(k, stop, &tell),
        None => run::install(p, stop, &tell),
    };
    let mut w = work();
    w.now = None;
    w.trouble.retain(|(id, _)| *id != p.id);
    if let Err(why) = &done && !why.is_empty() {
        w.trouble.push((p.id, why.clone()));
    }
    drop(w);
    run::forget();
    done
}

pub fn begin(p: &'static Pack, tx: EventSender) {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut w = work();
        if w.asked.iter().chain(&w.leaving).any(|a| a.id == p.id) || w.going.contains(&p.id) {
            return;
        }
        if p.needs_filee() && let Some(a) = w.leaving.iter().find(|a| a.id == FILEE) {
            a.stop.store(true, Ordering::Relaxed);
        }
        w.trouble.retain(|(id, _)| *id != p.id);
        w.asked.push(Asked { id: p.id, stop: stop.clone() });
    }
    net::spawn("pack-get", move || {
        let done = get(p, &stop, &|_, _| {});
        let mut w = work();
        w.asked.retain(|a| a.id != p.id);
        if let Err(why) = done && !why.is_empty() && !w.trouble.iter().any(|(id, _)| *id == p.id) {
            w.trouble.push((p.id, why));
        }
        drop(w);
        run::ask_usual(tx.clone());
        tx.send(AppEvent::Tool(News::Known));
    });
}

pub fn is_asked(p: &Pack) -> bool {
    work().asked.iter().any(|a| a.id == p.id)
}

pub fn cancel(p: &Pack) {
    let w = work();
    if let Some(a) = w.asked.iter().chain(&w.leaving).find(|a| a.id == p.id) {
        a.stop.store(true, Ordering::Relaxed);
    }
}

fn is_needed(w: &Work, p: &Pack) -> bool {
    let through_filee = |id: &str| by_id(id).is_some_and(|p| p.needs_filee());
    super::super::convert::busy() || p.id == FILEE && w.now.iter().map(|(id, ..)| *id).chain(w.asked.iter().map(|a| a.id)).any(through_filee)
}

pub fn remove(p: &'static Pack, tx: EventSender) {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut w = work();
        if w.asked.iter().chain(&w.leaving).any(|a| a.id == p.id) || w.going.contains(&p.id) {
            return;
        }
        w.trouble.retain(|(id, _)| *id != p.id);
        if is_needed(&w, p) {
            w.leaving.push(Asked { id: p.id, stop: stop.clone() });
        } else {
            w.going.push(p.id);
        }
    }
    net::spawn("pack-remove", move || {
        if !wait_until_free(p, &stop) {
            tx.send(AppEvent::Tool(News::Known));
            return;
        }
        let mut done = take_away(&p.places(), &|from, to| std::fs::rename(from, to));
        for _ in 0..10 {
            if done.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
            done = take_away(&p.places(), &|from, to| std::fs::rename(from, to));
        }
        let mut w = work();
        w.going.retain(|id| *id != p.id);
        if let Err(e) = done {
            log::debug(&format!("packs: {} is still there: {e}", p.id));
            w.trouble.push((p.id, in_use(p)));
        }
        drop(w);
        run::forget();
        tx.send(AppEvent::Tool(News::Known));
    });
}

fn wait_until_free(p: &Pack, stop: &AtomicBool) -> bool {
    loop {
        let mut w = work();
        if w.going.contains(&p.id) {
            return true;
        }
        let stays = stop.load(Ordering::Relaxed);
        if stays || !is_needed(&w, p) {
            w.leaving.retain(|a| a.id != p.id);
            if stays {
                return false;
            }
            w.going.push(p.id);
            return true;
        }
        drop(w);
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn in_use(p: &Pack) -> String {
    trf("{} is being used right now. Try again in a moment.", &[&p.name])
}

fn take_away(places: &[PathBuf], rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> std::io::Result<()> {
    let mut aside: Vec<(&PathBuf, PathBuf)> = Vec::new();
    for from in places.iter().filter(|p| p.is_dir()) {
        let mut name = from.file_name().unwrap_or_default().to_os_string();
        name.push(".gone");
        let to = from.with_file_name(name);
        let _ = std::fs::remove_dir_all(&to);
        if let Err(e) = rename(from, &to) {
            for (from, to) in aside {
                let _ = rename(&to, from);
            }
            return Err(e);
        }
        aside.push((from, to));
    }
    for (from, to) in aside {
        if let Err(e) = std::fs::remove_dir_all(&to) {
            log::debug(&format!("packs: {} is left: {e}", to.display()));
        }
        if let Some(above) = from.parent() {
            let _ = std::fs::remove_dir(above);
        }
    }
    Ok(())
}

pub fn old() -> Vec<&'static Pack> {
    ALL.iter().filter(|p| if p.id == FILEE { engine::is_old() } else { kit::of(p.id).is_some_and(|k| k.is_old()) }).collect()
}

pub fn renew(old: &[&'static Pack]) -> bool {
    let kits: Vec<&'static kit::Kit> = old.iter().filter_map(|p| kit::of(p.id)).collect();
    let never = AtomicBool::new(false);
    let Ok(_mine) = turn(&never, &|_, _| {}) else { return false };
    kit::may(&kits) && old.iter().all(|p| fetch(p, &never, &|_, _| {}).is_ok())
}

pub fn words(p: &Pack, state: State) -> String {
    match state {
        State::Away => trf("{} MB to download, {} MB on the drive", &[&p.mb(), &p.open_mb()]),
        State::Here => trf("Installed, {} MB on the drive", &[&p.open_mb()]),
        State::Theirs => tr("Already on this PC").into(),
        State::Waiting => tr("Waiting for its turn").into(),
        State::Getting(Step::Unpacking, _) => tr("Unpacking…").into(),
        State::Getting(..) => trf("Downloading… ({} MB)", &[&p.mb()]),
        State::Leaving => tr("Goes as soon as what is running is done").into(),
        State::Removing => tr("Removing…").into(),
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        pub static THERE: Cell<&'static [&'static str]> = const { Cell::new(&[]) };
    }

    #[test]
    fn each_of_them_can_be_had_and_says_what_it_is_for() {
        for p in &ALL {
            assert!(p.mb() > 5 && p.open_mb() > p.mb(), "{}: {} {}", p.id, p.mb(), p.open_mb());
            assert!(kit::of(p.id).is_some() == (p.size == (0, 0)), "{}: from here or from its makers", p.id);
            assert!(p.about.len() > 60 && !p.title.is_empty());
            assert_eq!(by_id(p.id), Some(p));
        }
        assert_eq!((ALL[0].id, ALL[1].id), (FILEE, FFMPEG));
        assert!(super::super::kits::KITS.iter().all(|k| ALL.iter().any(|p| p.id == k.id)));
        assert_eq!(by_id(DVDS).unwrap().folder(), ALL[1].folder());
        assert_eq!(all_of(&["ffmpeg".into(), "upscayl".into()]), None);
    }

    #[test]
    fn a_folder_that_cant_be_moved_keeps_all_of_it() {
        let dir = std::env::temp_dir().join(format!("np-packs-{}", std::process::id()));
        let places: Vec<PathBuf> = ["a/one", "a/two", "none"].iter().map(|n| dir.join(n)).collect();
        for p in &places[..2] {
            std::fs::create_dir_all(p.join("in")).unwrap();
            std::fs::write(p.join("in").join("x.exe"), b"x").unwrap();
        }
        let held = |from: &Path, to: &Path| if from == places[1] { Err(std::io::ErrorKind::PermissionDenied.into()) } else { std::fs::rename(from, to) };
        assert!(take_away(&places, &held).is_err());
        assert!(places[0].join("in").join("x.exe").is_file() && places[1].is_dir());
        take_away(&places, &|from, to| std::fs::rename(from, to)).unwrap();
        assert!(!dir.join("a").exists() && dir.is_dir(), "nor is an empty folder left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_done_with_one_shows() {
        let p = by_id("calibre").unwrap();
        assert_eq!(state(p), State::Away);
        work().asked.push(Asked { id: "calibre", stop: Arc::default() });
        assert_eq!(state(p), State::Waiting);
        work().now = Some(("calibre", Step::Unpacking, 0.5));
        assert_eq!(state(p), State::Getting(Step::Unpacking, 0.5));
        cancel(p);
        assert!(work().asked[0].stop.load(Ordering::Relaxed));
        let mut w = work();
        (w.now, w.asked) = (None, Vec::new());
        w.going.push("calibre");
        drop(w);
        assert_eq!(state(p), State::Removing);
        work().going.clear();
    }

    #[test]
    fn filee_goes_once_the_others_it_fetches_are_here() {
        let (filee, office) = (by_id(FILEE).unwrap(), by_id("libreoffice").unwrap());
        let mut w = Work { asked: vec![Asked { id: FFMPEG, stop: Arc::default() }], ..Work::default() };
        assert!(!is_needed(&w, filee), "FFmpeg comes without it");
        w.now = Some(("libreoffice", Step::Getting("LibreOffice", 423), 0.8));
        assert!(is_needed(&w, filee) && !is_needed(&w, by_id("pandoc").unwrap()), "only Filee is at work");
        (w.now, w.asked) = (None, vec![Asked { id: "calibre", stop: Arc::default() }]);
        assert!(is_needed(&w, filee), "one that waits needs it, too");
        let mine = Arc::new(AtomicBool::new(false));
        {
            let mut w = work();
            w.now = Some((office.id, Step::Getting("LibreOffice", 423), 0.8));
            w.leaving.push(Asked { id: FILEE, stop: mine.clone() });
        }
        assert_eq!(state(filee), State::Leaving);
        let waits = std::thread::spawn({
            let mine = mine.clone();
            move || wait_until_free(by_id(FILEE).unwrap(), &mine)
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!waits.is_finished());
        work().now = None;
        assert!(waits.join().unwrap());
        assert_eq!(state(filee), State::Removing);
        {
            let mut w = work();
            w.going.clear();
            w.now = Some((office.id, Step::Unpacking, 0.1));
            w.leaving.push(Asked { id: FILEE, stop: mine.clone() });
        }
        cancel(filee);
        assert!(!wait_until_free(filee, &mine));
        let mut w = work();
        assert!(w.leaving.is_empty() && w.going.is_empty());
        w.now = None;
    }

    #[test]
    fn whoever_waits_can_stop_waiting() {
        let mine = GETTING.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(get(by_id("weasyprint").unwrap(), &AtomicBool::new(true), &|_, _| {}), Err(String::new()));
        drop(mine);
    }
}
