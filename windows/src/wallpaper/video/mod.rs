pub mod desktop;
pub mod engine;
pub mod lock;
pub mod optimize;
pub mod saver;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::UI::Shell::{QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::core::HSTRING;

use super::frames::{self, Want};
use crate::events::{AppEvent, EventSender};
use crate::helpers::{self, Getting, Helper};
use crate::i18n::{either, tr};
use crate::layout::RectI;
use crate::log;
use crate::monitors::{self, Front, is_desktop, is_fullscreen};
use crate::window::foreground::{self, AppWindow};

const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;
const KINDS: &str = "*.mp4;*.m4v;*.mov;*.mkv;*.webm;*.avi;*.wmv";
const END_WAIT: Duration = Duration::from_millis(800);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Film {
    pub screen: String,
    pub source: String,
    pub file: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub on: bool,
    pub films: Vec<Film>,
    pub host: String,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { on: true, films: Vec::new(), host: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub id: String,
    pub rect: RectI,
    pub primary: bool,
}

impl Screen {
    pub fn size(&self) -> (u32, u32) {
        (self.rect.width().max(1) as u32, self.rect.height().max(1) as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Playing,
    Paused,
    Failed,
}

#[derive(Debug)]
pub enum News {
    Picked { screen: String, path: String },
    Progress { screen: String, job: u64, done: f32 },
    Prepared { screen: String, job: u64, source: String, result: Result<optimize::Made, String> },
    States(Vec<(String, State)>),
    Trouble(String),
    Screens,
    Ffmpeg(Result<(), String>),
    Thumb { screen: String, w: u32, h: u32, px: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub screen: String,
    pub label: String,
    pub size: (u32, u32),
    pub film: Option<String>,
    pub progress: Option<f32>,
    pub trouble: Option<String>,
    pub ffmpeg: bool,
    pub state: Option<State>,
    pub shrunk: Option<(u64, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub on: bool,
    pub cards: Vec<Card>,
    pub trouble: Option<String>,
}

#[derive(Default)]
struct Here {
    tx: Option<EventSender>,
    saved: Saved,
    screens: Vec<Screen>,
    engine: Option<engine::Handle>,
    jobs: HashMap<String, (u64, Arc<AtomicBool>)>,
    next_job: u64,
    progress: HashMap<String, f32>,
    trouble: HashMap<String, String>,
    unread: HashMap<String, String>,
    states: HashMap<String, State>,
    shrunk: HashMap<String, (u64, u64)>,
    general: Option<String>,
    stills: Option<bool>,
}

thread_local! {
    static HERE: RefCell<Here> = RefCell::new(Here::default());
}

fn kept_file() -> PathBuf {
    let dir = crate::config::data_dir().join("wallpapers");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("video.json")
}

pub fn films_dir() -> PathBuf {
    let dir = crate::config::data_dir().join("wallpapers").join("video");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn save(s: &Saved) {
    if let Err(e) = crate::kept::save(&kept_file(), s) {
        log::debug(&format!("video.json: {e}"));
    }
}

pub fn start(tx: &EventSender) {
    HERE.with_borrow_mut(|h| {
        h.tx = Some(tx.clone());
        h.saved = crate::kept::load(&kept_file());
        h.screens = screens();
        let found = found_again(&mut h.saved.films, &films_dir(), |p| p.is_file());
        if adopt(&mut h.saved.films, &h.screens) || found {
            save(&h.saved);
        }
        if h.saved.on && !h.saved.films.is_empty() {
            note(&format!("Adareva {} {}: {}", env!("ADAREVA_VERSION"), either("başladı, video", "started, videos"), h.saved.films.len()));
        }
    });
    sync_engine(true);
}

fn adopt(films: &mut [Film], screens: &[Screen]) -> bool {
    let mut changed = false;
    for s in screens {
        let Some(make) = make_of(&s.id).filter(|_| !films.iter().any(|f| f.screen == s.id)) else { continue };
        let orphan = films.iter_mut().find(|f| make_of(&f.screen) == Some(make) && !screens.iter().any(|s| s.id == f.screen));
        if let Some(f) = orphan {
            note(either("bir ekranın Windows'taki adı değişmiş, videosu yeni ada geçti", "Windows calls a screen by another name now; its video goes by that"));
            f.screen = s.id.clone();
            changed = true;
        }
    }
    changed
}

fn make_of(id: &str) -> Option<&str> {
    let mut parts = id.split('#');
    parts.next().filter(|p| p.to_ascii_uppercase().ends_with("DISPLAY"))?;
    parts.next().filter(|m| !m.is_empty() && !m.eq_ignore_ascii_case("Default_Monitor"))
}

fn notes_file() -> PathBuf {
    crate::config::data_dir().join("wallpapers").join("video-gunluk.txt")
}
const NOTES: usize = 300;

pub(crate) fn note(what: &str) {
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Mutex, OnceLock};
    static LINES: OnceLock<Mutex<Sender<(String, String)>>> = OnceLock::new();
    log::debug(&format!("video: {what}"));
    if cfg!(test) {
        return;
    }
    let when = crate::diary::stamp();
    let lines = LINES.get_or_init(|| {
        let (tx, rx) = channel::<(String, String)>();
        let _ = std::thread::Builder::new().name("video-log".into()).spawn(move || {
            let (mut last, mut more) = (String::new(), 0u32);
            for (when, what) in rx {
                if last == what && more < 50 {
                    more += 1;
                    continue;
                }
                let again = if more > 0 { format!("  ({}: {more})", either("önceki satır yeniden oldu, kez", "the line before came again, times")) } else { String::new() };
                crate::diary::add(&notes_file(), &format!("{when}  {what}{again}"), NOTES);
                (last, more) = (what, 0);
            }
        });
        Mutex::new(tx)
    });
    if let Ok(tx) = lines.lock() {
        let _ = tx.send((when, what.to_string()));
    }
}

pub(crate) fn last_note(what: &str) {
    log::debug(&format!("video: {what}"));
    if !cfg!(test) {
        crate::diary::add(&notes_file(), &format!("{}  {what}", crate::diary::stamp()), NOTES);
    }
}

fn found_again(films: &mut [Film], dir: &Path, there: impl Fn(&Path) -> bool) -> bool {
    let mut changed = false;
    for f in films.iter_mut() {
        for path in [&mut f.file, &mut f.source] {
            let was = Path::new(path.as_str());
            let in_films = was.parent().is_some_and(|d| d.to_string_lossy().to_lowercase().ends_with(r"data\wallpapers\video"));
            let Some(name) = was.file_name().filter(|_| in_films && !there(was)) else { continue };
            let now = dir.join(name);
            if there(&now) {
                *path = now.to_string_lossy().into_owned();
                changed = true;
            }
        }
    }
    changed
}

fn sync_engine(tell: bool) {
    HERE.with_borrow_mut(|h| {
        let films: Vec<Film> = if h.saved.on { h.saved.films.clone() } else { Vec::new() };
        if films.is_empty() {
            if let Some(e) = h.engine.take() {
                e.stop(Duration::ZERO);
            }
            h.states.clear();
            h.general = None;
            return;
        }
        if h.engine.as_ref().is_some_and(engine::Handle::ended) {
            h.engine = None;
        }
        let fresh = h.engine.is_none();
        if fresh {
            let Some(tx) = h.tx.clone() else { return };
            h.engine = engine::Handle::spawn(tx);
        }
        if let Some(e) = &h.engine
            && (tell || fresh)
        {
            e.send(engine::Command::Show { films, into_worker: h.saved.host == "worker" });
        }
    });
}

pub fn set_stills(on: bool) {
    if HERE.with_borrow_mut(|h| h.stills.replace(on)) != Some(on) {
        look_stills(false);
    }
}

fn look_stills(changed: bool) {
    let (lock_screen, films, want) = HERE.with_borrow(|h| {
        let on = h.stills == Some(true);
        let films = if on && h.saved.on { h.saved.films.clone() } else { Vec::new() };
        let want = frames_wanted(&h.screens, &films);
        (main_film(&h.screens, &h.saved.films).filter(|_| on), films, want)
    });
    match lock_screen {
        Some(f) if !changed => lock::set(f),
        None if HERE.with_borrow(|h| h.stills == Some(false)) => lock::give_back(),
        _ => {}
    }
    if !want.is_empty() || films.is_empty() {
        frames::sync(frames::Ask { want, films, changed });
    }
}

pub fn desktop_changed() {
    if HERE.with_borrow(|h| h.stills == Some(true) && h.saved.on && !h.saved.films.is_empty()) {
        look_stills(true);
    }
}

fn frames_wanted(screens: &[Screen], films: &[Film]) -> Vec<Want> {
    let film = |s: &Screen| films.iter().find(|f| f.screen == s.id && !f.file.is_empty()).cloned();
    screens.iter().filter_map(|s| film(s).map(|film| Want { screen: s.id.clone(), size: s.size(), film })).collect()
}

fn main_film(screens: &[Screen], films: &[Film]) -> Option<Film> {
    let main = screens.iter().find(|s| s.primary).map(|s| s.id.as_str());
    films.iter().find(|f| Some(f.screen.as_str()) == main).or_else(|| films.first()).filter(|f| !f.file.is_empty()).cloned()
}

pub fn wants_foreground() -> bool {
    HERE.with_borrow(|h| h.engine.is_some())
}

pub fn is_on() -> bool {
    HERE.with_borrow(|h| h.saved.on)
}

pub fn has_films() -> bool {
    HERE.with_borrow(|h| !h.saved.films.is_empty())
}

pub fn look() {
    HERE.with_borrow(|h| {
        if let Some(e) = &h.engine {
            e.send(engine::Command::Look);
        }
    });
}

pub fn displays_changed() {
    let renamed = HERE.with_borrow_mut(|h| {
        h.screens = screens();
        let renamed = adopt(&mut h.saved.films, &h.screens);
        if renamed {
            save(&h.saved);
        }
        renamed
    });
    sync_engine(renamed);
    look_stills(false);
}

pub fn shutdown() {
    HERE.with_borrow_mut(|h| {
        for (_, stop) in h.jobs.values() {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(e) = h.engine.take() {
            e.stop(END_WAIT);
        }
    });
}

pub fn set_on(on: bool) {
    let changed = HERE.with_borrow_mut(|h| {
        let changed = h.saved.on != on;
        h.saved.on = on;
        if changed {
            save(&h.saved);
        }
        changed
    });
    if changed {
        sync_engine(true);
        look_stills(false);
    }
}

pub fn pick(screen: &str) {
    let Some(tx) = HERE.with_borrow(|h| h.tx.clone()) else { return };
    choose_file(tx, screen.to_string());
}

pub fn remove(screen: &str) {
    HERE.with_borrow_mut(|h| {
        if let Some((_, stop)) = h.jobs.remove(screen) {
            stop.store(true, Ordering::Relaxed);
        }
        h.progress.remove(screen);
        h.trouble.remove(screen);
        h.unread.remove(screen);
        h.shrunk.remove(screen);
        h.states.remove(screen);
        let old: Vec<Film> = h.saved.films.iter().filter(|f| f.screen == screen).cloned().collect();
        h.saved.films.retain(|f| f.screen != screen);
        save(&h.saved);
        for f in old {
            forget_copy(&f.file, &h.saved.films);
        }
    });
    sync_engine(true);
    look_stills(false);
}

pub fn ask_thumbs() {
    let (tx, films) = HERE.with_borrow(|h| (h.tx.clone(), h.saved.films.clone()));
    let Some(tx) = tx else { return };
    for f in films {
        optimize::thumb(tx.clone(), f.screen, f.file);
    }
}

pub fn on_news(n: &News) {
    match n {
        News::Picked { screen, path } => prepare(screen, path),
        News::Progress { screen, job, done } => HERE.with_borrow_mut(|h| {
            if h.jobs.get(screen).is_some_and(|(j, _)| j == job) {
                h.progress.insert(screen.clone(), *done);
            }
        }),
        News::Prepared { screen, job, source, result } => on_prepared(screen, *job, source, result),
        News::States(list) => HERE.with_borrow_mut(|h| {
            h.states = list.iter().cloned().collect();
            let failed = tr("Windows couldn't play this video");
            for (screen, state) in list {
                if *state == State::Failed {
                    h.trouble.insert(screen.clone(), failed.to_string());
                } else if h.trouble.get(screen).is_some_and(|t| t == failed) {
                    h.trouble.remove(screen);
                }
            }
        }),
        News::Trouble(why) => HERE.with_borrow_mut(|h| h.general = (!why.is_empty()).then(|| why.clone())),
        News::Screens => displays_changed(),
        News::Ffmpeg(how) => on_ffmpeg(how),
        News::Thumb { .. } => {}
    }
}

pub fn get_ffmpeg() {
    let Some(tx) = HERE.with_borrow(|h| h.tx.clone()) else { return };
    helpers::get(Helper::Ffmpeg, move |how| tx.send(AppEvent::Video(News::Ffmpeg(how))));
    if helpers::state(Helper::Ffmpeg) == Getting::Now {
        HERE.with_borrow_mut(|h| {
            for screen in h.unread.keys() {
                h.trouble.insert(screen.clone(), tr("Installing FFmpeg…").to_string());
            }
        });
    }
}

fn on_ffmpeg(how: &Result<(), String>) {
    let waiting: Vec<(String, String)> = HERE.with_borrow_mut(|h| match how {
        Ok(()) => h.unread.drain().collect(),
        Err(why) => {
            for screen in h.unread.keys() {
                h.trouble.insert(screen.clone(), why.clone());
            }
            Vec::new()
        }
    });
    for (screen, path) in waiting {
        prepare(&screen, &path);
    }
}

fn prepare(screen: &str, path: &str) {
    HERE.with_borrow_mut(|h| {
        let Some(size) = h.screens.iter().find(|s| s.id == screen).map(Screen::size) else { return };
        let Some(tx) = h.tx.clone() else { return };
        if let Some((_, old)) = h.jobs.remove(screen) {
            old.store(true, Ordering::Relaxed);
        }
        h.next_job += 1;
        let job = h.next_job;
        let stop = Arc::new(AtomicBool::new(false));
        h.jobs.insert(screen.to_string(), (job, stop.clone()));
        h.progress.insert(screen.to_string(), 0.0);
        h.trouble.remove(screen);
        h.unread.remove(screen);
        h.shrunk.remove(screen);
        optimize::spawn(tx, optimize::Job { screen: screen.to_string(), job, source: path.to_string(), size }, stop);
    });
}

fn on_prepared(screen: &str, job: u64, source: &str, result: &Result<optimize::Made, String>) {
    let shown = HERE.with_borrow_mut(|h| {
        let current = h.jobs.get(screen).is_some_and(|(j, s)| *j == job && !s.load(Ordering::Relaxed));
        if !current {
            return false;
        }
        h.jobs.remove(screen);
        h.progress.remove(screen);
        match result {
            Ok(made) => {
                let film = Film { screen: screen.to_string(), source: source.to_string(), file: made.file.clone(), w: made.w, h: made.h };
                let old: Vec<Film> = h.saved.films.iter().filter(|f| f.screen == screen).cloned().collect();
                h.saved.films.retain(|f| f.screen != screen);
                h.saved.films.push(film);
                h.saved.on = true;
                save(&h.saved);
                for f in old {
                    forget_copy(&f.file, &h.saved.films);
                }
                h.trouble.remove(screen);
                h.shrunk.insert(screen.to_string(), (made.before, made.after));
                true
            }
            Err(why) => {
                if !why.is_empty() {
                    h.trouble.insert(screen.to_string(), why.clone());
                }
                if why == tr(optimize::GET_FFMPEG) {
                    h.unread.insert(screen.to_string(), source.to_string());
                }
                false
            }
        }
    });
    if shown {
        sync_engine(true);
        ask_thumbs();
        look_stills(false);
    }
}

fn forget_copy(file: &str, films: &[Film]) {
    if films.iter().any(|f| f.file.eq_ignore_ascii_case(file)) {
        return;
    }
    if ours(Path::new(file), &films_dir()) {
        let _ = std::fs::remove_file(file);
    }
}

fn ours(file: &Path, dir: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    file.parent().is_some_and(|d| lower(d) == lower(dir))
}

#[cfg(test)]
pub fn pretend(film: &str) {
    HERE.with_borrow_mut(|h| {
        let screen = |id: &str, w, x, primary| Screen { id: id.into(), rect: RectI { left: x, top: 0, right: x + w, bottom: w * 9 / 16 }, primary };
        h.screens = vec![screen("a", 3840, 0, true), screen("b", 2560, 3840, false)];
        h.saved.films = vec![Film { screen: "a".into(), source: film.into(), ..Film::default() }];
        h.states.insert("a".into(), State::Playing);
        h.shrunk.insert("a".into(), (412 << 20, 61 << 20));
    });
}

pub fn view() -> View {
    HERE.with_borrow(|h| {
        let cards = h
            .screens
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let film = h.saved.films.iter().find(|f| f.screen == s.id);
                Card {
                    screen: s.id.clone(),
                    label: monitors::ScreenName::of(i, s.primary, h.screens.len()).text(),
                    size: s.size(),
                    film: film.map(|f| file_name(&f.source)),
                    progress: h.progress.get(&s.id).copied(),
                    trouble: h.trouble.get(&s.id).cloned(),
                    ffmpeg: h.unread.contains_key(&s.id) && helpers::state(Helper::Ffmpeg) != Getting::Now,
                    state: film.and_then(|_| h.states.get(&s.id).copied()),
                    shrunk: h.shrunk.get(&s.id).copied(),
                }
            })
            .collect();
        View { on: h.saved.on, cards, trouble: h.general.clone() }
    })
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

pub fn screens() -> Vec<Screen> {
    let mut out: Vec<Screen> =
        monitors::enumerate().into_iter().map(|m| Screen { id: device_path(&m.id).unwrap_or_else(|| m.id.clone()), rect: m.rect, primary: m.primary }).collect();
    sort_screens(&mut out);
    out
}

fn sort_screens(s: &mut [Screen]) {
    s.sort_by_key(|s| (!s.primary, s.rect.left, s.rect.top));
}

pub(crate) fn device_path(display: &str) -> Option<String> {
    let mut dd = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    let name = HSTRING::from(display);
    let ok = unsafe { EnumDisplayDevicesW(&name, 0, &mut dd, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool();
    let n = dd.DeviceID.iter().position(|&c| c == 0).unwrap_or(dd.DeviceID.len());
    let id = String::from_utf16_lossy(&dd.DeviceID[..n]);
    (ok && !id.is_empty()).then_some(id)
}

pub(crate) fn covered(screen: RectI) -> bool {
    hidden_by(&foreground::app_windows(screen), screen)
}

fn hidden_by(windows: &[AppWindow], screen: RectI) -> bool {
    let front = windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default();
    front.iter().any(|w| w.zoomed || is_fullscreen(w.rect, screen, &w.class))
}

pub(crate) fn fullscreen_anywhere(screens: &[Screen]) -> Option<String> {
    let says = unsafe { SHQueryUserNotificationState() }.unwrap_or_default();
    busy(says, monitors::front).or_else(|| {
        screens.iter().find_map(|s| {
            let windows = foreground::app_windows(s.rect);
            foreground::screen_state(&windows, s.rect).0.then(|| windows.first().map(|w| w.class.clone()).unwrap_or_default())
        })
    })
}

fn busy(says: QUERY_USER_NOTIFICATION_STATE, front: impl Fn() -> Front) -> Option<String> {
    match says {
        QUNS_PRESENTATION_MODE => Some(either("sunu", "a presentation").into()),
        QUNS_BUSY => match front() {
            Front::Window { class, fills: true } => Some(class),
            _ => None,
        },
        QUNS_RUNNING_D3D_FULL_SCREEN => match front() {
            Front::Window { class, .. } => Some(class),
            Front::Desktop => None,
        },
        _ => None,
    }
}

pub fn plan(covered: &[bool], quiet: bool) -> Vec<bool> {
    covered.iter().map(|c| !quiet && !c).collect()
}

fn choose_file(tx: EventSender, screen: String) {
    static UP: AtomicBool = AtomicBool::new(false);
    if UP.swap(true, Ordering::Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new().name("video-file".into()).spawn(move || {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        match open_dialog() {
            Ok(path) => tx.send(AppEvent::Video(News::Picked { screen, path })),
            Err(e) => log::debug(&format!("video dialog: {e}")),
        }
        UP.store(false, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        UP.store(false, Ordering::Relaxed);
        log::debug(&format!("video dialog thread failed: {e}"));
    }
}

fn open_dialog() -> windows::core::Result<String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    use windows::core::PCWSTR;
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
        dialog.SetTitle(&HSTRING::from(tr("Choose a video")))?;
        let name = HSTRING::from(tr("Videos"));
        let spec = HSTRING::from(KINDS);
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
        dialog.Show(None)?;
        let p = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RectI = RectI { left: 0, top: 0, right: 2560, bottom: 1440 };

    fn app(rect: RectI, zoomed: bool) -> AppWindow {
        AppWindow { rect, class: "App".into(), zoomed, framed: true, topmost: false, snapped: false, exe: String::new() }
    }

    #[test]
    fn a_maximised_or_fullscreen_window_hides_the_film_on_its_screen() {
        let small = app(RectI { left: 100, top: 100, right: 900, bottom: 700 }, false);
        let maxed = app(RectI { left: -8, top: -8, right: 2568, bottom: 1400 }, true);
        let full = app(SCREEN, false);
        assert!(!hidden_by(std::slice::from_ref(&small), SCREEN));
        assert!(hidden_by(&[small.clone(), maxed.clone()], SCREEN));
        assert!(hidden_by(std::slice::from_ref(&full), SCREEN));
        let desk = AppWindow { class: "WorkerW".into(), ..app(SCREEN, false) };
        assert!(!hidden_by(&[small, desk, maxed], SCREEN));
    }

    #[test]
    fn the_desktop_with_films_on_it_is_no_fullscreen_program() {
        let window = |fills| move || Front::Window { class: "App".into(), fills };
        let desk = || Front::Desktop;
        assert_eq!(busy(QUNS_BUSY, desk), None);
        assert_eq!(busy(QUNS_BUSY, window(false)), None, "a small window, or our own settings");
        assert_eq!(busy(QUNS_BUSY, window(true)).as_deref(), Some("App"));
        assert_eq!(busy(QUNS_RUNNING_D3D_FULL_SCREEN, window(false)).as_deref(), Some("App"));
        assert_eq!(busy(QUNS_RUNNING_D3D_FULL_SCREEN, desk), None);
        assert!(busy(QUNS_PRESENTATION_MODE, desk).is_some());
        assert_eq!(busy(QUERY_USER_NOTIFICATION_STATE(5), window(true)), None, "notifications are welcome: nothing is fullscreen");
    }

    #[test]
    fn films_play_only_where_they_can_be_seen_and_not_while_all_is_quiet() {
        assert_eq!(plan(&[false, true], false), [true, false]);
        assert_eq!(plan(&[false, false], true), [false, false]);
        assert!(plan(&[], false).is_empty());
    }

    #[test]
    fn the_main_screen_comes_first_then_left_to_right() {
        let s = |id: &str, left: i32, primary: bool| Screen { id: id.into(), rect: RectI { left, top: 0, right: left + 100, bottom: 100 }, primary };
        let mut list = vec![s("b", 1920, false), s("main", 0, true), s("a", -1080, false)];
        sort_screens(&mut list);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["main", "a", "b"]);
    }

    #[test]
    fn only_our_own_copies_are_deleted() {
        let dir = Path::new(r"C:\Apps\Adareva\data\wallpapers\video");
        assert!(ours(Path::new(r"C:\Apps\Adareva\data\wallpapers\video\sea-2560x1440-ab12cd34.mp4"), dir));
        assert!(ours(Path::new(r"c:\apps\adareva\DATA\wallpapers\video\x.mp4"), dir));
        assert!(!ours(Path::new(r"C:\Users\me\Videos\sea.mp4"), dir));
        assert!(!ours(Path::new(r"C:\Apps\Adareva\data\wallpapers\video\more\x.mp4"), dir));
    }

    #[test]
    fn films_are_found_again_after_the_folder_moved() {
        let old = r"C:\Users\B\AppData\Local\Programs\Before\data\wallpapers\video\sea-2560x1440-ab12cd34.mp4";
        let mine = r"C:\Users\B\Videos\sea.mp4";
        let dir = Path::new(r"C:\Users\B\AppData\Local\Programs\Adareva\data\wallpapers\video");
        let mut films = vec![Film { screen: "a".into(), source: mine.into(), file: old.into(), w: 2560, h: 1440 }];
        let there = |p: &Path| p.starts_with(dir) || p == Path::new(mine);
        assert!(found_again(&mut films, dir, there));
        assert_eq!(films[0].file, dir.join("sea-2560x1440-ab12cd34.mp4").to_string_lossy());
        assert_eq!(films[0].source, mine, "the user's own file is never moved");
        assert!(!found_again(&mut films, dir, there), "once is enough");
        let mut gone = vec![Film { screen: "a".into(), source: mine.into(), file: old.into(), w: 2560, h: 1440 }];
        assert!(!found_again(&mut gone, dir, |_| false), "a copy that is nowhere stays as it was");
        assert_eq!(gone[0].file, old);
    }

    #[test]
    fn a_monitor_that_came_back_under_another_name_keeps_its_film() {
        const TV: &str = r"\\?\DISPLAY#MON32A1#5&1a2b&0&UID4352#{e6f07b5f}";
        const TV_AGAIN: &str = r"\\?\DISPLAY#MON32A1#5&1a2b&0&UID4355#{e6f07b5f}";
        const SIDE: &str = r"\\?\DISPLAY#MON24B2#5&1a2b&0&UID4353#{e6f07b5f}";
        let screen = |id: &str| Screen { id: id.into(), rect: SCREEN, primary: false };
        let film = |id: &str| Film { screen: id.into(), file: "a.mp4".into(), ..Film::default() };
        assert_eq!((make_of(TV), make_of(SIDE)), (Some("MON32A1"), Some("MON24B2")));
        assert_eq!(make_of(r"\\.\DISPLAY1"), None, "a display's name, not a monitor's");
        assert_eq!(make_of(r"\\?\DISPLAY#Default_Monitor#5&1#{x}"), None, "not read yet");
        let mut films = [film(TV), film(SIDE)];
        assert!(!adopt(&mut films, &[screen(TV), screen(SIDE)]));
        assert!(!adopt(&mut films, &[screen(SIDE)]));
        assert!(adopt(&mut films, &[screen(TV_AGAIN), screen(SIDE)]));
        assert_eq!((films[0].screen.as_str(), films[1].screen.as_str()), (TV_AGAIN, SIDE));
        assert!(!adopt(&mut films, &[screen(TV_AGAIN), screen(SIDE)]), "once is enough");
        let third = TV.replace("UID4352", "UID9");
        let mut films = [film(TV), film(TV_AGAIN)];
        assert!(!adopt(&mut films, &[screen(TV), screen(TV_AGAIN), screen(&third)]));
    }

    #[test]
    fn kept_films_read_back_and_unknown_keys_are_fine() {
        let s = Saved { on: false, films: vec![Film { screen: "a".into(), source: "b".into(), file: "c".into(), w: 2560, h: 1440 }], host: "worker".into() };
        let back: Saved = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        let old: Saved = serde_json::from_str(r#"{"films":[{"screen":"a","later":1}]}"#).unwrap();
        assert!(old.on && old.films[0].screen == "a" && old.films[0].w == 0 && old.host.is_empty());
    }
}
