pub mod feed;
pub mod news;
pub mod window;
mod zip;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL};

use crate::brand;
use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::log;
use crate::net::{self, Net};
use crate::setup::install;
use crate::store::STORE;
use crate::window::tray::TrayCommand;
pub use feed::sha256;
use feed::{Found, Offer};

const FEED: Option<&str> = match option_env!("ADAREVA_FEED") {
    Some(f) => Some(f),
    None => brand::FEED,
};
const PAGE: &str = match option_env!("ADAREVA_PAGE") {
    Some(p) => p,
    None => brand::PAGE,
};
const SETUP: &str = "Adareva-Setup.exe";
const FETCHED: &str = "release.zip";
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const FIRST: Duration = Duration::from_secs(60);
const QUIET_LOOK: Duration = Duration::from_secs(60);
const QUIET_MS: u32 = 5 * 60 * 1000;
const TRIAL: Duration = Duration::from_secs(20);
const MOST_STARTS: u32 = 3;
pub const BACK: &str = "back";

static AT_WORK: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Unknown,
    Looking,
    Latest,
    Ready(Offer),
    Trouble,
}

thread_local! {
    static THREAD: RefCell<Option<(bool, Sender<()>)>> = const { RefCell::new(None) };
    static TO_APP: RefCell<Option<EventSender>> = const { RefCell::new(None) };
    static STATUS: RefCell<Status> = const { RefCell::new(Status::Unknown) };
    static WAS: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn page_to_read() -> Option<String> {
    page().map(|p| readable(p, crate::i18n::is_turkish()))
}

fn readable(page: &str, turkish: bool) -> String {
    if turkish { page.to_string() } else { format!("{page}/blob/main/README.en.md") }
}

pub fn has_feed() -> bool {
    FEED.is_some() && !STORE
}

pub fn page() -> Option<&'static str> {
    (!PAGE.is_empty()).then_some(PAGE)
}

fn folder() -> PathBuf {
    data_dir().join("update")
}

pub fn trial_file(data: &Path) -> PathBuf {
    data.join("update").join("from.txt")
}

fn failed_file() -> PathBuf {
    data_dir().join("update-failed.txt")
}

pub fn sync(by_itself: bool, tx: &EventSender) {
    TO_APP.set(Some(tx.clone()));
    let (Some(feed), false) = (FEED, STORE) else { return };
    THREAD.with_borrow_mut(|t| {
        if t.as_ref().is_some_and(|(h, _)| *h == by_itself) {
            return;
        }
        let (ask, asked) = channel();
        let tx = tx.clone();
        net::spawn("update", move || run(feed, &tx, &asked, by_itself));
        *t = Some((by_itself, ask));
    });
}

pub fn status() -> Status {
    STATUS.with_borrow(Clone::clone)
}

#[cfg(test)]
pub fn pretend(s: Status) {
    STATUS.set(s);
}

pub fn check_now() {
    let sent = THREAD.with_borrow(|t| t.as_ref().is_some_and(|(_, ask)| ask.send(()).is_ok()));
    if sent && !matches!(status(), Status::Ready(_)) {
        STATUS.set(Status::Looking);
    }
}

pub fn ask_install() {
    ask(TrayCommand::Update);
}

pub fn ask_restart() {
    ask(TrayCommand::Restart);
}

fn ask(what: TrayCommand) {
    TO_APP.with_borrow(|t| {
        if let Some(tx) = t {
            tx.send(AppEvent::Run(what));
        }
    });
}

pub fn note(now: Status) -> bool {
    let was = STATUS.replace(now.clone());
    matches!(now, Status::Ready(_)) && was != now
}

fn after(found: Option<Status>, ready: &Option<Offer>) -> Status {
    match (found, ready) {
        (Some(s @ Status::Ready(_)), _) => s,
        (_, Some(o)) => Status::Ready(o.clone()),
        (Some(s), None) => s,
        (None, None) => Status::Trouble,
    }
}

fn run(feed: &str, tx: &EventSender, asked: &Receiver<()>, by_itself: bool) {
    let mut ready: Option<Offer> = None;
    let mut next = Instant::now() + FIRST;
    loop {
        let left = next.saturating_duration_since(Instant::now());
        let woken = match (by_itself, &ready) {
            (true, Some(_)) => asked.recv_timeout(left.min(QUIET_LOOK)),
            (true, None) => asked.recv_timeout(left),
            (false, _) => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if woken == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        if woken.is_err() && Instant::now() < next {
            let failed = std::fs::read_to_string(failed_file()).unwrap_or_default();
            if let Some(o) = &ready
                && failed.trim() != o.version
                && crate::screentime::watch::idle_ms() >= QUIET_MS
                && !crate::power::on_battery()
            {
                tx.send(AppEvent::QuietUpdate);
            }
            continue;
        }
        next = Instant::now() + EVERY;
        let found = look(feed).inspect_err(|e| log::debug(&format!("update: {e}"))).ok();
        let now = after(found, &ready);
        if let Status::Ready(o) = &now {
            ready = Some(o.clone());
        }
        tx.send(AppEvent::Update(now));
    }
}

fn fetched(offer: &Offer) -> Option<Vec<u8>> {
    std::fs::read(folder().join(FETCHED)).ok().filter(|f| offer.matches(f))
}

fn look(feed: &str) -> Result<Status, String> {
    let net = Net::new().map_err(|e| e.to_string())?;
    let json = net.json(feed).map_err(|e| e.to_string())?.ok_or("no releases to be found")?;
    let offer = match feed::read(json, env!("ADAREVA_VERSION"), PAGE, crate::i18n::current().code()) {
        Found::Latest => return Ok(Status::Latest),
        Found::Refused => return Err("this isn't the project's file".into()),
        Found::Newer(o) => o,
    };
    if fetched(&offer).is_some() {
        return Ok(Status::Ready(offer));
    }
    let file = net.bytes_up_to(&offer.url, feed::MAX_SIZE).map_err(|e| e.to_string())?.ok_or("the release isn't there")?;
    if !offer.matches(&file) {
        return Err("the release isn't the one the project speaks of".into());
    }
    std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(folder().join(FETCHED), file)).map_err(|e| e.to_string())?;
    Ok(Status::Ready(offer))
}

pub fn install() -> Result<(), String> {
    if AT_WORK.load(Ordering::Acquire) {
        return Ok(());
    }
    let Status::Ready(offer) = status() else { return Err(tr("There is no update").into()) };
    let Some(file) = fetched(&offer) else {
        check_now();
        return Err(tr("The update is being fetched again").into());
    };
    let program = zip::program(file, feed::MAX_SIZE as usize).ok_or_else(|| tr("There is no update").to_string())?;
    let (setup, _held) = install::stage_temp(SETUP, &program).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no folder")?;
    let _ = std::fs::remove_file(starts_file(&data_dir()));
    let from = trial_file(&data_dir());
    let _ = std::fs::write(&from, format!("{}\n{}\n", env!("ADAREVA_VERSION"), offer.version));
    let mut setup = install::start_setup(&setup, crate::setup::UPDATE, dir).inspect_err(|_| {
        let _ = std::fs::remove_file(&from);
    })?;
    AT_WORK.store(true, Ordering::Release);
    let app = TO_APP.with_borrow(Clone::clone);
    net::spawn("update-setup", move || {
        let _ = setup.wait();
        log::debug(&format!("update: the setup of {} couldn't do it", offer.version));
        let _ = std::fs::remove_file(&from);
        let _ = std::fs::write(failed_file(), &offer.version);
        AT_WORK.store(false, Ordering::Release);
        if let Some(app) = app {
            app.send(AppEvent::UpdateFailed);
        }
    });
    Ok(())
}

fn told_file(data: &Path) -> PathBuf {
    data.join("news-told.txt")
}

fn untold(data: &Path, first: bool) -> Option<String> {
    let now = env!("ADAREVA_VERSION");
    let line = |f: PathBuf| std::fs::read_to_string(f).ok().map(|t| t.lines().next().unwrap_or_default().trim().to_string());
    let (seen, went) = (line(told_file(data)), went(data));
    let was = match &seen {
        Some(v) => v.clone(),
        None if went == Some(Finished::New) => line(trial_file(data)).unwrap_or_default(),
        None if went.is_none() && !first => String::new(),
        None => now.into(),
    };
    let news = was.is_empty() || feed::compare(&was, now) == Some(std::cmp::Ordering::Less);
    if !was.is_empty() && (!news || seen.is_none()) {
        let _ = std::fs::create_dir_all(data);
        let _ = std::fs::write(told_file(data), if news { &was } else { now });
    }
    news.then_some(was)
}

pub fn look_back(first: bool) {
    WAS.set(untold(&data_dir(), first));
}

pub fn news() -> Vec<news::News> {
    WAS.with_borrow(|w| w.as_deref().map(|was| news::since(was, env!("ADAREVA_VERSION"), crate::i18n::is_turkish(), feed::compare)).unwrap_or_default())
}

pub fn told() {
    WAS.set(None);
    let _ = std::fs::write(told_file(&data_dir()), env!("ADAREVA_VERSION"));
}

#[derive(Debug, PartialEq)]
pub enum Finished {
    New,
    Not(String),
    Back(String),
}

fn how_it_went(from: &str) -> Finished {
    let mut lines = from.lines().map(str::trim);
    if lines.next() != Some(env!("ADAREVA_VERSION")) {
        return Finished::New;
    }
    let to = lines.next().unwrap_or_default().to_string();
    if lines.next() == Some(BACK) { Finished::Back(to) } else { Finished::Not(to) }
}

fn went(data: &Path) -> Option<Finished> {
    std::fs::read_to_string(trial_file(data)).ok().map(|f| how_it_went(&f))
}

pub fn gives_way() -> bool {
    let data = data_dir();
    if STORE || went(&data) != Some(Finished::New) || !count_start(&data) {
        return false;
    }
    log::debug("update: this version doesn't work; the one before comes back");
    let Some(app) = data.parent() else { return false };
    install::Trial::of(app).is_some_and(|t| install::go_back(app, &t).inspect_err(|e| log::debug(&format!("update: {e}"))).is_ok())
}

fn starts_file(data: &Path) -> PathBuf {
    data.join("update").join("starts.txt")
}

fn count_start(data: &Path) -> bool {
    let file = starts_file(data);
    let starts = std::fs::read_to_string(&file).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0u32).saturating_add(1);
    let _ = std::fs::write(&file, starts.to_string());
    starts > MOST_STARTS
}

pub fn proven() {
    if !STORE && went(&data_dir()) == Some(Finished::New) {
        let _ = std::fs::remove_file(failed_file());
        let _ = std::fs::remove_file(trial_file(&data_dir()));
        let _ = std::fs::remove_file(starts_file(&data_dir()));
        tidy(false);
    }
}

pub fn finish(app: HWND) -> Option<Finished> {
    if STORE {
        return None;
    }
    crate::setup::old::tidy();
    let went = went(&data_dir());
    match &went {
        Some(Finished::Not(version) | Finished::Back(version)) => {
            let _ = std::fs::write(failed_file(), version);
        }
        Some(Finished::New) => {
            let app = app.0 as usize;
            net::spawn("update-trial", move || {
                for _ in 0..4 {
                    std::thread::sleep(TRIAL);
                    if answers(HWND(app as *mut _)) {
                        return proven();
                    }
                }
            });
            return went;
        }
        None => {}
    }
    tidy(went.is_none() && has_feed());
    went
}

fn answers(app: HWND) -> bool {
    unsafe { SendMessageTimeoutW(app, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 10_000, None) }.0 != 0
}

fn tidy(keep: bool) {
    if let Some(app) = data_dir().parent() {
        install::tidy(app);
    }
    let dir = folder();
    if !keep && dir.exists() {
        net::spawn("update-tidy", move || {
            for _ in 0..20 {
                install::clear_staged();
                let setup = std::env::temp_dir().join(SETUP);
                if (!setup.exists() || std::fs::remove_file(&setup).is_ok()) && std::fs::remove_dir_all(&dir).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            log::debug("update: its folder is still in use");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_are_told_until_the_window_is_closed() {
        let data = std::env::temp_dir().join(format!("adareva-news-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let now = env!("ADAREVA_VERSION");
        let told = || std::fs::read_to_string(told_file(&data)).ok();
        assert_eq!((untold(&data, true), told().as_deref()), (None, Some(now)), "the very first start");
        assert_eq!(untold(&data, false), None, "the next one");
        std::fs::remove_file(told_file(&data)).unwrap();
        std::fs::create_dir_all(data.join("update")).unwrap();
        std::fs::write(trial_file(&data), format!("0.0\n{now}\n")).unwrap();
        assert_eq!((untold(&data, false).as_deref(), told().as_deref()), (Some("0.0"), Some("0.0")));
        std::fs::remove_file(trial_file(&data)).unwrap();
        assert_eq!(untold(&data, false).as_deref(), Some("0.0"));
        std::fs::write(told_file(&data), now).unwrap();
        assert_eq!(untold(&data, false), None, "closed");
        std::fs::remove_file(told_file(&data)).unwrap();
        assert_eq!((untold(&data, false).as_deref(), told()), (Some(""), None));
        std::fs::write(trial_file(&data), format!("{now}\n9.9\n{BACK}\n")).unwrap();
        assert_eq!(untold(&data, false), None);
        std::fs::write(told_file(&data), "99.0").unwrap();
        assert_eq!((untold(&data, false), told().as_deref()), (None, Some(now)));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn a_fetched_update_stays_without_a_network() {
        let o = feed::sample("9.0.0");
        assert_eq!(after(None, &None), Status::Trouble);
        assert_eq!(after(None, &Some(o.clone())), Status::Ready(o.clone()));
        assert_eq!(after(Some(Status::Latest), &None), Status::Latest);
        assert_eq!(after(Some(Status::Ready(o.clone())), &None), Status::Ready(o));
    }

    #[test]
    fn a_version_whose_starts_all_end_early_gives_way() {
        let data = std::env::temp_dir().join(format!("adareva-trial-{}", std::process::id()));
        std::fs::create_dir_all(data.join("update")).unwrap();
        assert_eq!(went(&data), None);
        std::fs::write(trial_file(&data), "0.0\n9.0.0\n").unwrap();
        assert_eq!(went(&data), Some(Finished::New));
        assert_eq!((1..=5).map(|_| count_start(&data)).collect::<Vec<_>>(), [false, false, false, true, true]);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn the_same_version_again_means_it_didnt_work() {
        assert_eq!(how_it_went(concat!(env!("ADAREVA_VERSION"), "\r\n9.0.0\r\n")), Finished::Not("9.0.0".into()));
        assert_eq!(how_it_went("0.0\n9.0.0\n"), Finished::New);
        assert_eq!(how_it_went(concat!(env!("ADAREVA_VERSION"), "\n9.0.0\nback\n")), Finished::Back("9.0.0".into()));
    }

    #[test]
    #[ignore = "puts a release in the place of this very program: under Wine only"]
    fn a_release_takes_the_place_of_this_program() {
        let said = serde_json::from_slice(&std::fs::read(std::env::var("NP_FEED").unwrap()).unwrap()).unwrap();
        let Found::Newer(offer) = feed::read(said, "0.0", PAGE, "tr") else { panic!("no release") };
        let zip = std::fs::read(std::env::var("NP_RELEASE").unwrap()).unwrap();
        assert!(offer.matches(&zip) && !offer.notes.is_empty());
        std::fs::create_dir_all(folder()).unwrap();
        std::fs::write(folder().join(FETCHED), zip).unwrap();
        assert!(fetched(&offer).is_some());
        STATUS.set(Status::Ready(offer));
        install().unwrap();
    }

    #[test]
    fn who_reads_no_turkish_gets_the_english_page() {
        assert_eq!(readable("https://example.org/app", true), "https://example.org/app");
        assert_eq!(readable("https://example.org/app", false), "https://example.org/app/blob/main/README.en.md");
    }

    #[test]
    fn an_update_is_news_once() {
        let o = feed::sample("9.0.0");
        assert!(!note(Status::Latest));
        assert!(note(Status::Ready(o.clone())));
        assert!(!note(Status::Ready(o)));
        pretend(Status::Unknown);
    }
}
