pub mod desktop;
pub mod engine;
mod eyes;
pub mod lock;
pub mod optimize;
pub mod saver;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::UI::Shell::{QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::core::HSTRING;

use super::frames::{self, Want};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{either, tr};
use crate::layout::RectI;
use crate::log;
use crate::monitors::{self, Front, is_desktop, is_fullscreen};
use crate::tools::filee::packs;
use crate::window::foreground::{self, AppWindow};

const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;
const KINDS: &str = "*.mp4;*.m4v;*.mov;*.mkv;*.webm;*.avi;*.wmv;*.mpg;*.mpeg;*.ts;*.mts;*.m2ts;*.vob;*.flv;*.3gp;*.ogv";
const END_WAIT: Duration = Duration::from_millis(800);
const ANEW_WAIT: Duration = Duration::from_millis(400);
const ANEW: u32 = 2;
const CALM: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Film {
    pub screen: String,
    pub source: String,
    pub file: String,
    pub w: u32,
    pub h: u32,
    pub raw: bool,
    pub calm: bool,
}

impl Film {
    pub(super) fn same(&self, other: &Film) -> bool {
        self.screen == other.screen && self.file.eq_ignore_ascii_case(&other.file)
    }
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
    Paused(Why),
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Why {
    #[default]
    Covered,
    Fullscreen,
    Battery,
    Mode,
    Away,
}

impl Why {
    pub fn text(self) -> Option<&'static str> {
        match self {
            Why::Covered => Some(tr("Paused: a window is in front of it")),
            Why::Fullscreen => Some(tr("Paused: a program is fullscreen")),
            Why::Battery => Some(tr("Paused: the PC is on its battery")),
            Why::Mode => Some(tr("Paused: the videos rest in the mode you chose")),
            Why::Away => None,
        }
    }
}

#[derive(Debug)]
pub enum News {
    Picked { screen: String, path: String },
    Known { screen: String, job: u64, source: String, size: (u32, u32) },
    Progress { screen: String, job: u64, done: f32 },
    Prepared { screen: String, job: u64, source: String, result: Result<optimize::Made, String> },
    States(Vec<(String, State)>),
    OnScreen { screen: String, moves: bool },
    Trouble(String),
    Screens,
    Framed,
    Ffmpeg(Result<(), String>),
    Thumb { screen: String, w: u32, h: u32, px: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub screen: String,
    pub label: String,
    pub size: (u32, u32),
    pub film: Option<String>,
    pub raw: bool,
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
    fetching: bool,
    before: HashMap<String, Film>,
    told: Option<Instant>,
    stuck: HashMap<String, u32>,
    asked: bool,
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
    if cfg!(test) {
        return;
    }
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
    finish_raw();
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
    tell_engine(tell, false);
}

fn tell_engine(tell: bool, anew: bool) {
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
            let asked = std::mem::take(&mut h.asked);
            e.send(engine::Command::Show { films, into_worker: h.saved.host == "worker", anew, asked });
            h.told = Some(Instant::now());
        }
    });
}

pub fn set_stills(on: bool) {
    if HERE.with_borrow_mut(|h| h.stills.replace(on)) != Some(on) {
        look_stills(false);
    }
}

fn look_stills(changed: bool) {
    let (tx, stills, lock_screen, asked) = HERE.with_borrow(|h| (h.tx.clone(), h.stills, h.lock_screen(), h.frames(changed)));
    match lock_screen {
        Some(f) if !changed => lock::set(f),
        None if stills == Some(false) => lock::give_back(),
        _ => {}
    }
    if let Some(ask) = asked {
        frames::sync(ask, move || {
            if let Some(tx) = tx {
                tx.send(AppEvent::Video(News::Framed));
            }
        });
    }
}

impl Here {
    fn lock_screen(&self) -> Option<Film> {
        main_film(&self.screens, &self.ready()).filter(|_| self.stills == Some(true))
    }

    fn ready(&self) -> Vec<Film> {
        self.saved.films.iter().filter(|f| !f.raw).cloned().collect()
    }

    fn frames(&self, changed: bool) -> Option<frames::Ask> {
        let on = self.stills == Some(true);
        let films = if on { self.ready() } else { Vec::new() };
        let shown = self.saved.on && !films.is_empty();
        let want = if shown { frames_wanted(&self.screens, &films) } else { Vec::new() };
        if shown && want.is_empty() {
            return None;
        }
        let up = self.told.map_or(CALM, |t| t.elapsed());
        let wait = if shown && !changed { CALM.saturating_sub(up) } else { Duration::ZERO };
        Some(frames::Ask { want, films, changed, wait })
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
    finish_raw();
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
    if switch(on) {
        note(if on { either("Oynat açıldı", "Play was switched on") } else { either("Oynat kapatıldı", "Play was switched off") });
    }
}

pub fn make_way() {
    if has_films() && switch(false) {
        note(either("duvar kâğıdı olarak bir resim seçildi, videolar kapandı", "a picture was picked as the wallpaper, the videos went off"));
    }
}

fn switch(on: bool) -> bool {
    let changed = HERE.with_borrow_mut(|h| {
        let changed = h.saved.on != on;
        h.saved.on = on;
        h.asked = on;
        if changed {
            save(&h.saved);
        }
        changed
    });
    if changed {
        sync_engine(true);
        look_stills(false);
    }
    changed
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
        let mut old: Vec<Film> = h.saved.films.iter().filter(|f| f.screen == screen).cloned().collect();
        old.extend(h.before.remove(screen));
        h.saved.films.retain(|f| f.screen != screen);
        save(&h.saved);
        for f in old {
            forget_copy(&f.file, &h.saved.films);
        }
    });
    note(either("bir ekranın videosu kaldırıldı", "a screen's video was taken away"));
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

pub fn on_news(n: &News) -> bool {
    match n {
        News::Picked { screen, path } => prepare(screen, path),
        News::Known { screen, job, source, size } => on_known(screen, *job, source, *size),
        News::Progress { screen, job, done } => HERE.with_borrow_mut(|h| {
            if h.jobs.get(screen).is_some_and(|(j, _)| j == job) {
                h.progress.insert(screen.clone(), *done);
            }
        }),
        News::Prepared { screen, job, source, result } => on_prepared(screen, *job, source, result),
        News::States(list) => return on_states(list),
        News::OnScreen { screen, moves } => on_screen(screen, *moves),
        News::Trouble(why) => HERE.with_borrow_mut(|h| h.general = (!why.is_empty()).then(|| why.clone())),
        News::Screens => displays_changed(),
        News::Framed => tell_engine(true, true),
        News::Ffmpeg(how) => on_ffmpeg(how),
        News::Thumb { .. } => {}
    }
    false
}

fn on_screen(screen: &str, moves: bool) {
    let anew = HERE.with_borrow_mut(|h| {
        let Some(film) = h.saved.films.iter_mut().find(|f| f.screen == screen) else { return false };
        if moves {
            h.stuck.remove(&film.file);
            return false;
        }
        let times = h.stuck.entry(film.file.clone()).or_default();
        *times += 1;
        if *times <= ANEW {
            return true;
        }
        film.calm = true;
        save(&h.saved);
        false
    });
    if anew {
        note(either("Oynat kapatılıp açılıyormuş gibi yeniden başlatılıyor", "begun anew, as if Play were switched off and on"));
        if let Some(e) = HERE.with_borrow_mut(|h| h.engine.take()) {
            e.stop(ANEW_WAIT);
        }
        sync_engine(true);
    }
}

fn on_states(list: &[(String, State)]) -> bool {
    HERE.with_borrow_mut(|h| {
        let came = |(screen, now): &(String, State)| matches!(now, State::Playing | State::Paused(_)) && matches!(h.states.get(screen), None | Some(State::Starting));
        let up = list.iter().any(came);
        h.states = list.iter().cloned().collect();
        let failed = tr("Windows couldn't play this video");
        for (screen, state) in list {
            let raw = h.saved.films.iter().any(|f| f.raw && f.screen == *screen);
            if *state == State::Failed && !raw {
                h.trouble.insert(screen.clone(), failed.to_string());
            } else if h.trouble.get(screen).is_some_and(|t| t == failed) {
                h.trouble.remove(screen);
            }
        }
        up
    })
}

pub fn get_ffmpeg() {
    let Some(pack) = packs::by_id(packs::FFMPEG) else { return };
    let tx = HERE.with_borrow_mut(|h| {
        if h.fetching {
            return None;
        }
        for screen in h.unread.keys() {
            h.trouble.insert(screen.clone(), tr("Installing FFmpeg…").to_string());
        }
        h.fetching = h.tx.is_some();
        h.tx.clone()
    });
    let Some(tx) = tx else { return };
    crate::net::spawn("video-ffmpeg", move || {
        let how = packs::get(pack, &AtomicBool::new(false), &|_, _| {});
        tx.send(AppEvent::Video(News::Ffmpeg(how)));
        tx.send(AppEvent::Tool(crate::tools::News::Known));
    });
}

fn on_ffmpeg(how: &Result<(), String>) {
    let waiting: Vec<(String, String)> = HERE.with_borrow_mut(|h| {
        h.fetching = false;
        match how {
            Ok(()) => h.unread.drain().collect(),
            Err(why) => {
                for screen in h.unread.keys() {
                    h.trouble.insert(screen.clone(), why.clone());
                }
                Vec::new()
            }
        }
    });
    for (screen, path) in waiting {
        prepare(&screen, &path);
    }
}

fn prepare(screen: &str, path: &str) {
    HERE.with_borrow_mut(|h| {
        let Some(size) = h.screens.iter().find(|s| s.id == screen).map(Screen::size) else {
            note(either("video seçilen ekran artık bağlı değil", "the screen the video was picked for is gone"));
            return;
        };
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

fn finish_raw() {
    let left: Vec<(String, String)> = HERE.with_borrow(|h| {
        let left = |f: &&Film| f.raw && !h.jobs.contains_key(&f.screen) && h.screens.iter().any(|s| s.id == f.screen);
        h.saved.films.iter().filter(left).map(|f| (f.screen.clone(), f.source.clone())).collect()
    });
    for (screen, source) in left {
        prepare(&screen, &source);
    }
}

impl Here {
    fn current(&self, screen: &str, job: u64) -> bool {
        self.jobs.get(screen).is_some_and(|(j, stop)| *j == job && !stop.load(Ordering::Relaxed))
    }

    fn give(&mut self, film: Film) -> Vec<Film> {
        let (old, mut others): (Vec<Film>, Vec<Film>) = std::mem::take(&mut self.saved.films).into_iter().partition(|f| f.screen == film.screen);
        others.push(film);
        self.saved.films = others;
        old
    }
}

fn on_known(screen: &str, job: u64, source: &str, (w, h): (u32, u32)) {
    let shown = HERE.with_borrow_mut(|here| {
        let film = Film { screen: screen.to_string(), source: source.to_string(), file: source.to_string(), w, h, raw: true, calm: false };
        if !here.current(screen, job) || here.saved.films.contains(&film) {
            return false;
        }
        for old in here.give(film).into_iter().filter(|f| !f.raw) {
            here.before.insert(screen.to_string(), old);
        }
        here.saved.on = true;
        here.asked = true;
        save(&here.saved);
        true
    });
    if shown {
        sync_engine(true);
        ask_thumbs();
    }
}

fn on_prepared(screen: &str, job: u64, source: &str, result: &Result<optimize::Made, String>) {
    let mut again = false;
    let changed = HERE.with_borrow_mut(|h| {
        if !h.current(screen, job) {
            return false;
        }
        h.jobs.remove(screen);
        h.progress.remove(screen);
        let up = h.saved.films.iter().position(|f| f.raw && f.screen == screen && f.source == source);
        match result {
            Ok(made) => {
                let film = Film { screen: screen.to_string(), source: source.to_string(), file: made.file.clone(), w: made.w, h: made.h, ..Film::default() };
                h.stuck.remove(&film.file);
                let mut old = h.give(film.clone());
                again = old.iter().any(|f| f.same(&film));
                old.extend(h.before.remove(screen));
                if up.is_none() {
                    h.saved.on = true;
                    h.asked = true;
                }
                save(&h.saved);
                for f in old {
                    forget_copy(&f.file, &h.saved.films);
                }
                h.trouble.remove(screen);
                h.shrunk.insert(screen.to_string(), (made.before, made.after));
                true
            }
            Err(why) => {
                let unread = *why == optimize::ask_for_ffmpeg();
                let plays = !unread && h.states.get(screen) != Some(&State::Failed);
                match up {
                    Some(i) if plays => {
                        h.saved.films[i].raw = false;
                        if let Some(old) = h.before.remove(screen) {
                            forget_copy(&old.file, &h.saved.films);
                        }
                    }
                    Some(i) => {
                        h.saved.films.remove(i);
                        h.saved.films.extend(h.before.remove(screen));
                    }
                    None => {}
                }
                if up.is_some() {
                    save(&h.saved);
                }
                if !why.is_empty() && !(up.is_some() && plays) {
                    h.trouble.insert(screen.to_string(), why.clone());
                }
                if unread {
                    h.unread.insert(screen.to_string(), source.to_string());
                }
                up.is_some()
            }
        }
    });
    if changed {
        tell_engine(true, again);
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

#[cfg(test)]
pub fn pretend_still(making: Option<f32>, why: Option<Why>, on: bool) {
    HERE.with_borrow_mut(|h| {
        h.saved.on = on;
        h.saved.films[0].raw = making.is_some();
        h.progress = making.map(|m| ("a".to_string(), m)).into_iter().collect();
        h.states.insert("a".into(), why.map_or(State::Playing, State::Paused));
        if making.is_some() {
            h.shrunk.clear();
        }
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
                    raw: film.is_some_and(|f| f.raw),
                    progress: h.progress.get(&s.id).copied(),
                    trouble: h.trouble.get(&s.id).cloned(),
                    ffmpeg: h.unread.contains_key(&s.id) && !h.fetching,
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
        let mut films = vec![Film { screen: "a".into(), source: mine.into(), file: old.into(), w: 2560, h: 1440, ..Film::default() }];
        let there = |p: &Path| p.starts_with(dir) || p == Path::new(mine);
        assert!(found_again(&mut films, dir, there));
        assert_eq!(films[0].file, dir.join("sea-2560x1440-ab12cd34.mp4").to_string_lossy());
        assert_eq!(films[0].source, mine, "the user's own file is never moved");
        assert!(!found_again(&mut films, dir, there), "once is enough");
        let mut gone = vec![Film { screen: "a".into(), source: mine.into(), file: old.into(), w: 2560, h: 1440, ..Film::default() }];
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

    fn two_screens(job: u64) {
        HERE.with_borrow_mut(|h| {
            *h = Here::default();
            let at = |id: &str, left: i32, primary| Screen { id: id.into(), rect: RectI { left, right: left + 1920, bottom: 1080, top: 0 }, primary };
            h.screens = vec![at("main", 0, true), at("side", 1920, false)];
            h.saved.films = vec![film_of("main", "old.mp4", r"C:\n\old-1920x1080.mp4", false), film_of("side", "b.mp4", r"C:\n\b-1920x1080.mp4", false)];
            h.jobs.insert("main".into(), (job, Arc::new(AtomicBool::new(false))));
        });
    }

    fn film_of(screen: &str, source: &str, file: &str, raw: bool) -> Film {
        Film { screen: screen.into(), source: source.into(), file: file.into(), w: 3840, h: 2160, raw, ..Film::default() }
    }

    fn main_screen() -> (Option<Film>, bool, Card) {
        let film = HERE.with_borrow(|h| h.saved.films.iter().find(|f| f.screen == "main").cloned());
        let v = view();
        (film, v.on, v.cards[0].clone())
    }

    fn made(file: &str) -> Result<optimize::Made, String> {
        Ok(optimize::Made { file: file.into(), w: 1920, h: 1080, before: 400, after: 60 })
    }

    #[test]
    fn a_picked_film_is_shown_at_once_and_its_copy_later() {
        two_screens(7);
        HERE.with_borrow_mut(|h| h.saved.on = false);
        on_news(&News::Known { screen: "main".into(), job: 7, source: "new.mov".into(), size: (3840, 2160) });
        let (film, on, card) = main_screen();
        assert_eq!((film, on, card.raw), (Some(film_of("main", "new.mov", "new.mov", true)), true, true), "as it is, and films are on");
        assert!(HERE.with_borrow_mut(|h| std::mem::take(&mut h.asked)), "on the battery, too");
        on_news(&News::Progress { screen: "main".into(), job: 7, done: 0.4 });
        assert_eq!(main_screen().2.progress, Some(0.4));
        HERE.with_borrow_mut(|h| h.stills = Some(true));
        assert_eq!(HERE.with_borrow(|h| h.frames(false)).unwrap().want.iter().map(|w| w.screen.clone()).collect::<Vec<_>>(), ["side"]);
        HERE.with_borrow_mut(|h| h.saved.on = false);
        on_news(&News::Prepared { screen: "main".into(), job: 7, source: "new.mov".into(), result: made(r"C:\n\new-1920x1080.mp4") });
        let (film, on, card) = main_screen();
        assert_eq!(film.map(|f| (f.file, f.raw, f.w)), Some((r"C:\n\new-1920x1080.mp4".into(), false, 1920)));
        assert!(!on && !card.raw && card.progress.is_none() && card.shrunk == Some((400, 60)));
        assert!(!HERE.with_borrow(|h| h.asked), "nobody asked for that");
        assert_eq!(HERE.with_borrow(|h| (h.saved.films.len(), h.before.len())), (2, 0));
    }

    #[test]
    fn a_film_that_is_ready_at_once_switches_films_on() {
        two_screens(1);
        HERE.with_borrow_mut(|h| h.saved.on = false);
        on_news(&News::Prepared { screen: "main".into(), job: 1, source: "small.mp4".into(), result: made("small.mp4") });
        assert!(main_screen().1);
    }

    #[test]
    fn what_was_there_comes_back_when_the_new_film_cant_be_shown() {
        let known = |job| on_news(&News::Known { screen: "main".into(), job, source: "new.mov".into(), size: (3840, 2160) });
        let not = |job, why: &str| on_news(&News::Prepared { screen: "main".into(), job, source: "new.mov".into(), result: Err(why.into()) });
        two_screens(3);
        known(3);
        on_news(&News::States(vec![("main".into(), State::Failed)]));
        assert_eq!(main_screen().2.trouble, None, "it isn't lost yet: its copy may play");
        not(3, &optimize::ask_for_ffmpeg());
        let (film, _, card) = main_screen();
        assert_eq!(film, Some(film_of("main", "old.mp4", r"C:\n\old-1920x1080.mp4", false)));
        assert!(card.trouble.is_some() && card.ffmpeg);
        two_screens(4);
        known(4);
        on_news(&News::States(vec![("main".into(), State::Playing)]));
        not(4, "Windows couldn't make the video smaller");
        let (film, on, card) = main_screen();
        assert_eq!(film, Some(film_of("main", "new.mov", "new.mov", false)));
        assert!(on && card.trouble.is_none());
        two_screens(6);
        known(5);
        not(5, "x");
        assert_eq!(main_screen().0, Some(film_of("main", "old.mp4", r"C:\n\old-1920x1080.mp4", false)));
    }

    #[test]
    fn a_film_that_stands_still_on_the_screen_is_begun_anew_a_few_times() {
        let say = |moves| on_news(&News::OnScreen { screen: "side".into(), moves });
        let side = || HERE.with_borrow(|h| (h.stuck.values().sum::<u32>(), h.saved.films.iter().find(|f| f.screen == "side").unwrap().calm));
        two_screens(1);
        say(false);
        assert_eq!(side(), (1, false));
        say(true);
        assert_eq!(side(), (0, false));
        for _ in 0..ANEW {
            say(false);
        }
        assert_eq!(side(), (ANEW, false));
        say(false);
        assert_eq!(side(), (ANEW + 1, true));
        assert!(!HERE.with_borrow(|h| h.saved.films[0].calm), "the other screen's isn't");
        HERE.with_borrow_mut(|h| h.jobs.insert("side".into(), (9, Arc::new(AtomicBool::new(false)))));
        on_news(&News::Prepared { screen: "side".into(), job: 9, source: "b.mp4".into(), result: made(r"C:\n\b-1920x1080.mp4") });
        assert_eq!(side(), (0, false));
        on_news(&News::OnScreen { screen: "gone".into(), moves: false });
    }

    #[test]
    fn memory_is_handed_back_after_films_came_up() {
        two_screens(1);
        let say = |s: State| on_news(&News::States(vec![("main".into(), s)]));
        assert!(!say(State::Starting));
        assert!(say(State::Playing));
        assert!(!say(State::Paused(Why::Covered)) && !say(State::Playing), "a window came and went");
    }

    #[test]
    fn frames_wait_until_the_films_are_up_and_their_files_outlive_the_switch() {
        two_screens(1);
        HERE.with_borrow_mut(|h| {
            h.stills = Some(true);
            h.told = Some(Instant::now());
        });
        let ask = |changed| HERE.with_borrow(|h| h.frames(changed)).unwrap();
        assert!(ask(false).want.len() == 2 && ask(false).wait > CALM / 2);
        assert_eq!(ask(true).wait, Duration::ZERO, "somebody else's picture");
        HERE.with_borrow_mut(|h| h.told = None);
        assert_eq!(ask(false).wait, Duration::ZERO);
        HERE.with_borrow_mut(|h| {
            h.saved.on = false;
            h.told = Some(Instant::now());
        });
        assert_eq!((ask(false).want.len(), ask(false).films.len(), ask(false).wait), (0, 2, Duration::ZERO));
        HERE.with_borrow_mut(|h| h.stills = Some(false));
        assert!(ask(false).films.is_empty());
    }

    #[test]
    fn kept_films_read_back_and_unknown_keys_are_fine() {
        let s = Saved { on: false, films: vec![Film { screen: "a".into(), source: "b".into(), file: "c".into(), w: 2560, h: 1440, ..Film::default() }], host: "worker".into() };
        let back: Saved = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        let old: Saved = serde_json::from_str(r#"{"films":[{"screen":"a","later":1}]}"#).unwrap();
        assert!(old.on && old.films[0].screen == "a" && old.films[0].w == 0 && old.host.is_empty());
    }
}
