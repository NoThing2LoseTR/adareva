use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::chart::{Chart, DAY, Drawn, HOUR, Own, Span, Total, Totals};
use super::files::{EVERY, Files, Kind, Means};
use super::frame::{APPS, AppUse, Before, Fold, Frame, NONE, Names, strain, whole};
use crate::config::PastTime;
use crate::events::{AppEvent, EventSender};
use crate::sensors::heat::CARD_RED;
use crate::store::STORE;
use crate::taskmgr::calc::{AppRow, Moved};
use crate::taskmgr::panel::MIB;
use crate::taskmgr::sampler::{Quiet, SystemSample};
use crate::{config, log, net, power};

const SETTLE: Duration = Duration::from_secs(20);
const SPARING: i64 = 2 * EVERY;
const TOGETHER: usize = 12;
const WAITING_MOST: usize = 720;
const SLEPT_MS: u64 = 60_000;
const SETTLED_MS: u64 = 10 * 60_000;
const FINE_SPAN: i64 = 2 * DAY;
const MOMENTS: usize = 60;
const TOTALS: usize = 60;
const ALL_LEAST: i64 = 3 * HOUR;

#[derive(Default)]
struct Live {
    keep: Option<i64>,
    turn: u64,
    names: Names,
    waiting: Vec<Frame>,
    paths: HashMap<String, String>,
    memory: u32,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn live<T>(f: impl FnOnce(&mut Live) -> T) -> T {
    let mut l: MutexGuard<Option<Live>> = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    f(l.get_or_insert_with(Live::default))
}

fn folder() -> PathBuf {
    config::data_dir().join("history")
}

fn files() -> Files {
    Files::new(folder())
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn ticks() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn set(keep: PastTime) {
    let keep = if STORE { PastTime::Off } else { keep };
    if keep != PastTime::Off {
        files().remember(keep.name());
    }
    let keep = keep.days();
    let begin = live(|l| {
        let was = std::mem::replace(&mut l.keep, keep);
        if was.is_some() == keep.is_some() {
            return None;
        }
        l.turn += 1;
        keep.map(|_| l.turn)
    });
    match begin {
        Some(turn) => net::spawn("history", move || run(turn)),
        None if keep.is_none() => save_now(),
        None => {}
    }
}

pub fn again() -> PastTime {
    files().again(now())
}

pub fn is_on() -> bool {
    live(|l| l.keep.is_some())
}

pub fn save_now() {
    live(|l| save(l, &files()));
}

fn save(l: &mut Live, files: &Files) {
    if l.waiting.is_empty() {
        return;
    }
    match files.add(&l.waiting, &l.names) {
        Ok(()) => l.waiting.clear(),
        Err(e) => {
            log::debug(&format!("noting the PC's past failed: {e}"));
            let over = l.waiting.len().saturating_sub(WAITING_MOST);
            l.waiting.drain(..over);
        }
    }
}

fn load(a: &AppRow, s: &SystemSample) -> f32 {
    strain(&taken(a, 0), (s.mem_total / MIB) as u32)
}

fn taken(a: &AppRow, name: u32) -> AppUse {
    AppUse {
        name,
        cpu: (a.cpu * 10.0).round().clamp(0.0, 1000.0) as u16,
        mem: (a.mem / MIB) as u32,
        gpu: whole(a.gpu.map(f64::from)),
        disk: kb(a.disk.map_or(0, Moved::all)),
        wrote: a.disk.map(|d| kb(d.wrote)),
    }
}

fn kb(bytes: u64) -> u32 {
    (bytes / 1024).min(u32::MAX.into()) as u32
}

fn noted(at: i64, s: &SystemSample, names: &mut Names) -> Frame {
    let (cpu, gpu) = (whole(Some(s.cpu.into())), whole(s.gpu.map(f64::from)));
    Frame {
        at,
        before: Before::Going,
        cpu,
        mem: if s.mem_total > 0 { whole(Some(f64::from(s.mem_part()) * 100.0)) } else { NONE },
        gpu,
        cpu_temp: whole(s.sensors.cpu_temp),
        gpu_temp: whole(s.sensors.gpu_temp.or(s.gpu_temp_c.map(f64::from))),
        cpu_top: cpu,
        gpu_top: gpu,
        disk: kb(s.disk_bps),
        wrote: s.wrote_bps.map(kb),
        down: kb(s.down_bps),
        up: kb(s.up_bps),
        apps: s.apps.iter().map(|a| taken(a, names.of(&a.display))).collect(),
    }
}

fn why(last: Option<i64>, on_since: i64) -> Before {
    match last {
        Some(l) if on_since > l => Before::Off,
        _ => Before::Unknown,
    }
}

fn on_since() -> i64 {
    let booted = now() - (ticks() / 1000) as i64;
    crate::screentime::watch::signed_in().unwrap_or(booted).max(booted)
}

fn run(turn: u64) {
    let still = || live(|l| l.turn == turn && l.keep.is_some());
    std::thread::sleep(SETTLE);
    if !still() {
        return;
    }
    let files = files();
    let mut before = why(files.last(), on_since());
    let mut quiet = Quiet::new();
    let mut last = ticks();
    let (mut day, mut since, mut sorted) = (now().div_euclid(DAY), last, false);
    loop {
        std::thread::sleep(Duration::from_secs(if power::on_battery() { SPARING } else { EVERY } as u64));
        let tick = ticks();
        let gone = tick - std::mem::replace(&mut last, tick);
        if !still() {
            return;
        }
        if gone >= SLEPT_MS {
            before = Before::Slept;
            quiet.again();
            continue;
        }
        let s = quiet.look(APPS, load);
        let at = now();
        live(|l| {
            if l.turn != turn {
                return;
            }
            l.memory = (s.mem_total / MIB) as u32;
            for a in &s.apps {
                if let (Some(p), false) = (&a.exe_path, l.paths.contains_key(&a.display)) {
                    l.paths.insert(a.display.clone(), p.clone());
                }
            }
            if l.waiting.last().is_some_and(|f| f.at > at) {
                save(l, &files);
            }
            let frame = Frame { before: std::mem::take(&mut before), ..noted(at, &s, &mut l.names) };
            l.waiting.push(frame);
            if l.waiting.len() >= TOGETHER {
                save(l, &files);
            }
        });
        let today = at.div_euclid(DAY);
        if today != day {
            (day, since, sorted) = (today, tick, false);
        }
        if !sorted && tick - since >= SETTLED_MS {
            sorted = true;
            live(|l| {
                if let Some(keep) = l.keep
                    && let Err(e) = files.tidy(today, keep, l.memory)
                {
                    log::debug(&format!("sorting the PC's past failed: {e}"));
                }
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Span(Option<Span>, Option<String>, u64),
    Then(Span),
    Clear,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Busy {
    pub name: String,
    pub path: Option<String>,
    pub took: AppUse,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Then {
    pub span: Span,
    pub frame: Option<Frame>,
    pub apps: Vec<Busy>,
    pub memory: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taker {
    pub name: String,
    pub path: Option<String>,
    pub took: Total,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub number: u64,
    pub span: Span,
    pub drawn: Drawn,
    pub names: Vec<Option<String>>,
    pub own: Option<(String, Vec<Option<Frame>>)>,
    pub takers: Vec<Taker>,
    pub all: (f64, f64),
    pub first: Option<i64>,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub enum Told {
    Seen(Box<Seen>),
    Then(Box<Then>),
    Cleared(bool),
}

pub struct Reader {
    ask: Sender<Ask>,
}

impl Reader {
    pub fn start(tx: EventSender) -> Reader {
        let (ask, asked) = channel();
        net::spawn("history-reader", move || {
            let known = known_paths();
            while let Some(all) = next(&asked) {
                for a in all {
                    tx.send(AppEvent::Past(answer(a, &known)));
                }
            }
        });
        Reader { ask }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }

    pub fn number() -> u64 {
        static LAST: AtomicU64 = AtomicU64::new(0);
        LAST.fetch_add(1, Ordering::Relaxed) + 1
    }
}

fn next(asked: &Receiver<Ask>) -> Option<Vec<Ask>> {
    let mut all = vec![asked.recv().ok()?];
    all.extend(asked.try_iter());
    let last = |of: fn(&Ask) -> bool| all.iter().rev().find(|a| of(a)).cloned();
    Some([last(|a| matches!(a, Ask::Clear)), last(|a| matches!(a, Ask::Then(_))), last(|a| matches!(a, Ask::Span(..)))].into_iter().flatten().collect())
}

fn known_paths() -> HashMap<String, String> {
    let read = crate::kept::read(&config::data_dir().join("screentime.json"));
    let log: crate::screentime::Log = read.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    log.known().iter().map(|(n, p)| (n.clone(), p.clone())).collect()
}

fn answer(a: Ask, known: &HashMap<String, String>) -> Told {
    let files = files();
    match a {
        Ask::Clear => Told::Cleared(live(|l| {
            l.waiting.clear();
            l.names = Names::default();
            files.clear()
        })),
        Ask::Span(span, app, number) => Told::Seen(Box::new(seen(&files, span, app, number, known))),
        Ask::Then(span) => Told::Then(Box::new(then(&files, span, known))),
    }
}

fn each(files: &Files, span: Span, fine: bool, names: &mut Names, mut f: impl FnMut(&Frame, i64)) {
    let (waiting, own, memory) = live(|l| (l.waiting.clone(), l.names.clone(), l.memory));
    let begun = waiting.first().map_or(i64::MAX, |w| w.at);
    let today = now().div_euclid(DAY);
    let days = |kind| files.days(kind);
    let (single, means) = (days(Kind::Fine), days(Kind::Means));
    let mut of_day = |day: i64, names: &mut Names| {
        let kinds = if fine || !means.contains(&day) { [Kind::Fine, Kind::Means] } else { [Kind::Means, Kind::Fine] };
        let kind = kinds.into_iter().find(|k| if *k == Kind::Fine { single.contains(&day) } else { means.contains(&day) });
        let mut waits: Vec<Frame> = Vec::new();
        if day == today {
            for w in &waiting {
                let apps = w.apps.iter().map(|a| AppUse { name: names.of(own.get(a.name)), ..*a }).collect();
                waits.push(Frame { apps, ..*w });
            }
        }
        let Some(kind) = kind else {
            waits.iter().for_each(|w| f(w, EVERY));
            return;
        };
        if fine || kind == Kind::Means {
            files.read(day, kind, names, |l| if l.at < begun { f(&l, kind.stands()) });
            waits.iter().for_each(|w| f(w, EVERY));
            return;
        }
        let mut mean = Means::default();
        mean.memory = memory;
        let mut one = |l: &Frame| {
            if let Some(m) = mean.add(l) {
                f(&m, Kind::Means.stands());
            }
        };
        files.read(day, kind, names, |l| if l.at < begun { one(&l) });
        waits.iter().for_each(one);
        if let Some(m) = mean.end() {
            f(&m, (now() - m.at).clamp(EVERY, Kind::Means.stands()));
        }
    };
    let all = &single | &means;
    let (from, to) = (span.from.div_euclid(DAY), (span.to - 1).div_euclid(DAY));
    let mut wanted: Vec<i64> = all.range(..from).next_back().into_iter().chain(all.range(from..=to)).chain(all.range(to + 1..).next()).copied().collect();
    if !waiting.is_empty() && !wanted.contains(&today) && wanted.iter().all(|d| *d <= to) {
        wanted.push(today);
    }
    for day in wanted {
        of_day(day, names);
    }
}

fn path_of(name: &str, known: &HashMap<String, String>) -> Option<String> {
    live(|l| l.paths.get(name).cloned()).or_else(|| known.get(name).cloned())
}

fn seen(files: &Files, span: Option<Span>, app: Option<String>, number: u64, known: &HashMap<String, String>) -> Seen {
    let first = files.first().or(live(|l| l.waiting.first().map(|f| f.at)));
    let span = span.unwrap_or_else(|| {
        let to = now();
        Span { from: first.unwrap_or(to).min(to - ALL_LEAST), to }
    });
    let red = (crate::sensors::red().min(200) as u8, CARD_RED as u8);
    let mut chart = Chart::new(span, red);
    let mut names = Names::default();
    let mut totals = Totals::default();
    let mut own = app.as_deref().map(|a| Own::new(span, names.of(a), live(|l| l.memory)));
    each(files, span, span.long() <= FINE_SPAN, &mut names, |f, stands| {
        chart.add(f, stands);
        if span.holds(f.at) {
            totals.add(f, stands);
        }
        if let Some(own) = &mut own {
            own.add(f, stands);
        }
    });
    let drawn = chart.done(MOMENTS);
    let (takers, cpu, gpu) = totals.done(TOTALS);
    let takers = takers.into_iter().map(|took| Taker { name: names.get(took.name).into(), path: path_of(names.get(took.name), known), took }).collect();
    let names = drawn.moments.iter().map(|m| m.app.map(|a| names.get(a).to_string())).collect();
    Seen { number, span, drawn, names, own: app.zip(own.map(Own::done)), takers, all: (cpu, gpu), first, size: files.size() }
}

fn then(files: &Files, span: Span, known: &HashMap<String, String>) -> Then {
    let mut names = Names::default();
    let (mut fold, memory) = (Fold::default(), live(|l| l.memory));
    each(files, span, span.long() <= FINE_SPAN, &mut names, |f, stands| {
        if f.at < span.to && f.at + stands > span.from {
            fold.add(f);
        }
    });
    let mut frame = fold.done(memory);
    let apps = frame.as_mut().map(|f| std::mem::take(&mut f.apps)).unwrap_or_default();
    let apps = apps.into_iter().map(|took| Busy { name: names.get(took.name).into(), path: path_of(names.get(took.name), known), took }).collect();
    Then { span, frame, apps, memory }
}

#[cfg(test)]
mod tests {
    use super::super::chart::{COLS, HOUR};
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn look(at: i64, cpu: u8, name: u32) -> Frame {
        Frame { at, cpu, cpu_top: cpu, mem: 40, apps: vec![AppUse { name, cpu: u16::from(cpu) * 10, mem: 100, gpu: NONE, ..AppUse::default() }], ..Frame::default() }
    }

    #[test]
    fn what_was_written_and_what_still_waits_are_shown_together() {
        let here = Folder(std::env::temp_dir().join(format!("adareva-past-{}", std::process::id())));
        let files = Files::new(here.0.clone());
        let end = now();
        let begin = end - 2 * HOUR;
        let mut names = Names::default();
        let (a, b) = (names.of("One"), names.of("Two"));
        let all: Vec<Frame> = (0..2 * HOUR / EVERY).map(|i| look(begin + i * EVERY, if i < 720 { 20 } else { 60 }, if i < 720 { a } else { b })).collect();
        let (written, waits) = all.split_at(all.len() - 12);
        files.add(written, &names).unwrap();
        live(|l| (l.waiting, l.names, l.memory) = (waits.to_vec(), names.clone(), 16_000));

        let span = Span { from: end - 3 * HOUR, to: end };
        let known = HashMap::from([("One".to_string(), "C:\\one.exe".to_string())]);
        let s = seen(&files, Some(span), Some("One".into()), 5, &known);
        assert_eq!((s.number, s.span, s.drawn.cols.len(), s.first), (5, span, COLS, Some(begin)));
        assert!(s.drawn.cols[..118].iter().all(Option::is_none) && s.drawn.cols[121..].iter().all(Option::is_some), "an hour of nothing, then all of it");
        assert!(s.size > 0 && s.drawn.moments.is_empty());
        let took: Vec<_> = s.takers.iter().map(|t| (t.name.as_str(), t.took.seen, t.took.cpu.round(), t.path.is_some())).collect();
        assert_eq!(took, [("Two", 3600, 2160.0, false), ("One", 3600, 720.0, true)]);
        assert!((s.all.0 - 2880.0).abs() < 1.0);
        let (name, own) = s.own.unwrap();
        assert_eq!((name.as_str(), own[130].as_ref().unwrap().cpu, own[COLS - 2].as_ref().unwrap().cpu, own[10].is_none()), ("One", 20, 0, true));

        let t = then(&files, span.of_col(130), &known);
        assert_eq!((t.apps.len(), t.apps[0].name.as_str(), t.apps[0].path.as_deref(), t.apps[0].took.cpu), (1, "One", Some("C:\\one.exe"), 200));
        let t = then(&files, span.of_col(COLS - 2), &known);
        assert_eq!((t.apps[0].name.as_str(), t.frame.unwrap().cpu, t.memory), ("Two", 60, 16_000));
        assert!(then(&files, span.of_col(10), &known).frame.is_none());

        let s = seen(&files, None, None, 6, &known);
        assert!((end - ALL_LEAST..end - ALL_LEAST + 60).contains(&s.span.from), "all there is, but never less than three hours");
        assert_eq!((s.takers.len(), s.own.is_none()), (2, true));
        let s = seen(&files, Some(Span { from: end - 7 * DAY, to: end }), None, 6, &known);
        assert!(s.takers[0].name == "Two" && (s.takers[0].took.cpu - 2160.0).abs() < 200.0);
        assert!(s.drawn.cols[COLS - 1].as_ref().is_some_and(|f| f.cpu == 60) && s.drawn.cols[..300].iter().all(Option::is_none));
        live(|l| (l.waiting, l.names) = (Vec::new(), Names::default()));
    }

    #[test]
    fn only_the_last_question_of_each_kind_is_answered() {
        let (tx, rx) = channel();
        let s = |i| Span { from: i, to: i + 1 };
        let look = |i, n| Ask::Span(Some(s(i)), None, n);
        for a in [look(1, 1), Ask::Then(s(1)), Ask::Then(s(2)), look(2, 2), Ask::Then(s(3))] {
            tx.send(a).unwrap();
        }
        assert_eq!(next(&rx), Some(vec![Ask::Then(s(3)), look(2, 2)]));
        tx.send(look(1, 3)).unwrap();
        tx.send(Ask::Clear).unwrap();
        assert_eq!(next(&rx).unwrap()[0], Ask::Clear, "before anything is read");
        drop(tx);
        assert_eq!(next(&rx), None);
    }

    #[test]
    fn a_look_says_only_the_names_of_the_apps() {
        let app = AppRow { key: "a.exe".into(), display: "An app".into(), exe_path: Some("C:\\secret\\a.exe".into()), cpu: 12.34, mem: 300 * MIB, gpu: Some(7.6), disk: Some(Moved { read: 3 * MIB, wrote: 2 * MIB }), ..AppRow::default() };
        let s = SystemSample { cpu: 48.4, mem_used: 8 * 1024 * MIB, mem_total: 16 * 1024 * MIB, gpu: None, disk_bps: 3 * MIB, wrote_bps: Some(MIB), gpu_temp_c: Some(66), apps: vec![app], ..SystemSample::default() };
        let mut names = Names::default();
        let f = noted(9, &s, &mut names);
        assert_eq!((f.at, f.cpu, f.cpu_top, f.mem, f.gpu, f.cpu_temp, f.gpu_temp, f.disk, f.wrote), (9, 48, 48, 50, NONE, NONE, 66, 3072, Some(1024)));
        assert_eq!(f.apps, [AppUse { name: 0, cpu: 123, mem: 300, gpu: 8, disk: 5120, wrote: Some(2048) }]);
        assert_eq!((names.len(), names.get(0)), (1, "An app"));
        let written = super::super::frame::write(&[f], &names);
        assert!(!String::from_utf8_lossy(&written).contains("secret"));
    }

    #[test]
    fn a_start_after_the_last_look_means_it_was_off() {
        assert_eq!(why(Some(100), 200), Before::Off);
        assert_eq!(why(Some(300), 200), Before::Unknown, "only the program was closed");
        assert_eq!(why(None, 200), Before::Unknown);
        assert!(on_since() <= now());
    }

    #[test]
    #[ignore = "measures"]
    fn live_history_of_a_year() {
        let here = Folder(std::env::temp_dir().join(format!("adareva-year-{}", std::process::id())));
        std::fs::create_dir_all(&here.0).unwrap();
        let files = Files::new(here.0.clone());
        let mut names = Names::default();
        let ids: Vec<u32> = (0..40).map(|i| names.of(&format!("Some application {i}"))).collect();
        let today = now().div_euclid(DAY);
        for day in today - 365..today {
            let all: Vec<Frame> = (0..DAY / 300)
                .map(|i| Frame { at: day * DAY + i * 300, cpu: 30, mem: 50, gpu: 20, apps: (0..APPS).map(|k| AppUse { name: ids[(k * 5 + day as usize) % 40], cpu: 37, mem: 900, gpu: 3, disk: 80, wrote: Some(30) }).collect(), ..Frame::default() })
                .collect();
            let bytes: Vec<u8> = all.chunks(48).flat_map(|c| super::super::frame::write(c, &names)).collect();
            std::fs::write(here.0.join(format!("{day}.sum")), bytes).unwrap();
        }
        let t = std::time::Instant::now();
        let s = seen(&files, None, Some("Some application 3".into()), 1, &HashMap::new());
        println!("a year: {:?}, {} KB, {} apps", t.elapsed(), s.size / 1024, s.takers.len());
        assert!(s.takers.len() == 40 && s.span.long() > 364 * DAY);
    }

    #[test]
    #[ignore = "measures"]
    fn live_history_cost() {
        let mut quiet = Quiet::new();
        let mut took = Vec::new();
        for _ in 0..12 {
            std::thread::sleep(Duration::from_secs(2));
            let t = std::time::Instant::now();
            let s = quiet.look(APPS, load);
            took.push(t.elapsed());
            assert!(s.apps.len() <= APPS && s.mem_total > 0);
        }
        took.sort();
        let mean = took.iter().sum::<Duration>() / took.len() as u32;
        println!("a look: {:?} in the middle, {mean:?} on average: {:.3} % of one core every {EVERY} s", took[took.len() / 2], mean.as_secs_f64() / EVERY as f64 * 100.0);
    }
}
