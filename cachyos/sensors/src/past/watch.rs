use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::chart::{Chart, DAY, Drawn, HOUR, Own, Span, Total, Totals};
use super::files::{EVERY, Files, Kind, Means};
use super::frame::{APPS, AppUse, Before, Fold, Frame, NONE, Names, whole};
use super::sampler::{Look, Quiet, kb, up};
use crate::linux::Roots;
use crate::{api, config, heat, log, media, pil, procs};

const SETTLE: Duration = Duration::from_secs(20);
const SPARING: i64 = 2 * EVERY;
const TOGETHER: usize = 12;
const WAITING_MOST: usize = 720;
const SLEPT: f64 = 60.0;
const SETTLED: f64 = 600.0;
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
    icons: HashMap<String, String>,
    memory: u32,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn live<T>(f: impl FnOnce(&mut Live) -> T) -> T {
    let mut l: MutexGuard<Option<Live>> = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    f(l.get_or_insert_with(Live::default))
}

fn folder() -> PathBuf {
    media::data_dir().join("history")
}

fn files() -> Files {
    Files::new(folder())
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn start(c: &config::Config) {
    if c.past != config::PastTime::Off {
        files().remember(c.past.name());
    }
    let Some(turn) = live(|l| {
        l.keep = c.past.days();
        l.turn += 1;
        l.keep.map(|_| l.turn)
    }) else {
        return;
    };
    let _ = std::thread::Builder::new().name("history".into()).stack_size(512 * 1024).spawn(move || run(turn));
}

pub fn again() -> config::PastTime {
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
            log(&format!("noting the PC's past failed: {e}"));
            let over = l.waiting.len().saturating_sub(WAITING_MOST);
            l.waiting.drain(..over);
        }
    }
}

fn noted(at: i64, s: &Look, names: &mut Names) -> Frame {
    let (cpu, gpu) = (whole(s.cpu), whole(s.gpu));
    Frame {
        at,
        before: Before::Going,
        cpu,
        mem: if s.memory > 0 { whole(Some(s.used as f64 / s.memory as f64 * 100.0)) } else { NONE },
        gpu,
        cpu_temp: whole(s.cpu_temp),
        gpu_temp: whole(s.gpu_temp),
        cpu_top: cpu,
        gpu_top: gpu,
        disk: kb(s.disk.all()),
        wrote: Some(kb(s.disk.wrote)),
        down: kb(s.down),
        up: kb(s.up),
        apps: s.apps.iter().map(|a| a.taken(names.of(&a.name))).collect(),
    }
}

fn why(last: Option<i64>, on_since: i64) -> Before {
    match last {
        Some(l) if on_since > l => Before::Off,
        _ => Before::Unknown,
    }
}

fn on_since() -> i64 {
    use std::os::unix::fs::MetadataExt;
    let booted = now() - up() as i64;
    let signed_in = std::fs::metadata(format!("/run/user/{}/systemd", procs::me())).map_or(0, |m| m.ctime());
    signed_in.clamp(booted, now())
}

fn run(turn: u64) {
    let still = || live(|l| l.turn == turn && l.keep.is_some());
    std::thread::sleep(SETTLE);
    if !still() {
        return;
    }
    let files = files();
    let mut before = why(files.last(), on_since());
    let mut quiet = Quiet::new(Roots::real());
    let mut last = up();
    let (mut day, mut since, mut sorted) = (now().div_euclid(DAY), last, false);
    loop {
        std::thread::sleep(Duration::from_secs(if pil::now().on_battery { SPARING } else { EVERY } as u64));
        let tick = up();
        let gone = tick - std::mem::replace(&mut last, tick);
        if !still() {
            return;
        }
        if gone >= SLEPT {
            before = Before::Slept;
            quiet.again();
            continue;
        }
        let s = quiet.look(APPS);
        let at = now();
        live(|l| {
            if l.turn != turn {
                return;
            }
            l.memory = (s.memory >> 20) as u32;
            for a in &s.apps {
                if !l.icons.contains_key(&a.name) {
                    l.icons.insert(a.name.clone(), a.icon.clone());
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
        if !sorted && tick - since >= SETTLED {
            sorted = true;
            live(|l| {
                if let Some(keep) = l.keep
                    && let Err(e) = files.tidy(today, keep, l.memory)
                {
                    log(&format!("sorting the PC's past failed: {e}"));
                }
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Busy {
    pub name: String,
    pub icon: String,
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
    pub icon: String,
    pub took: Total,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub span: Span,
    pub drawn: Drawn,
    pub names: Vec<Option<String>>,
    pub own: Option<(String, Vec<Option<Frame>>)>,
    pub takers: Vec<Taker>,
    pub all: (f64, f64),
    pub first: Option<i64>,
    pub size: u64,
}

pub fn clear() -> bool {
    let files = files();
    live(|l| {
        l.waiting.clear();
        l.names = Names::default();
        files.clear()
    })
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

struct Pictures {
    ran: HashMap<String, String>,
    all: std::sync::Arc<procs::Apps>,
}

impl Pictures {
    fn new() -> Pictures {
        Pictures { ran: live(|l| l.icons.clone()), all: procs::apps() }
    }

    fn of(&self, name: &str) -> String {
        let known = || self.all.values().find(|a| a.name == name).map(|a| a.icon.clone());
        self.ran.get(name).cloned().or_else(known).unwrap_or_else(|| procs::app_of(name, None, &self.all).icon)
    }
}

pub fn see(span: Option<Span>, app: Option<String>) -> Seen {
    seen(&files(), span, app, &Pictures::new())
}

pub fn see_then(span: Span) -> Then {
    then(&files(), span, &Pictures::new())
}

fn seen(files: &Files, span: Option<Span>, app: Option<String>, pictures: &Pictures) -> Seen {
    let first = files.first().or(live(|l| l.waiting.first().map(|f| f.at)));
    let span = span.unwrap_or_else(|| {
        let to = now();
        Span { from: first.unwrap_or(to).min(to - ALL_LEAST), to }
    });
    let light = config::load().own.light.map_or(api::LIGHT[1], |l| l[1]);
    let red = (light.min(200) as u8, heat::CARD_RED as u8);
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
    let takers = takers.into_iter().map(|took| Taker { name: names.get(took.name).into(), icon: pictures.of(names.get(took.name)), took }).collect();
    let names = drawn.moments.iter().map(|m| m.app.map(|a| names.get(a).to_string())).collect();
    Seen { span, drawn, names, own: app.zip(own.map(Own::done)), takers, all: (cpu, gpu), first, size: files.size() }
}

fn then(files: &Files, span: Span, pictures: &Pictures) -> Then {
    let mut names = Names::default();
    let (mut fold, memory) = (Fold::default(), live(|l| l.memory));
    each(files, span, span.long() <= FINE_SPAN, &mut names, |f, stands| {
        if f.at < span.to && f.at + stands > span.from {
            fold.add(f);
        }
    });
    let mut frame = fold.done(memory);
    let apps = frame.as_mut().map(|f| std::mem::take(&mut f.apps)).unwrap_or_default();
    let apps = apps.into_iter().map(|took| Busy { name: names.get(took.name).into(), icon: pictures.of(names.get(took.name)), took }).collect();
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
        let known = Pictures { ran: HashMap::from([("One".to_string(), "one".to_string())]), all: Default::default() };
        let s = seen(&files, Some(span), Some("One".into()), &known);
        assert_eq!((s.span, s.drawn.cols.len(), s.first), (span, COLS, Some(begin)));
        assert!(s.drawn.cols[..118].iter().all(Option::is_none) && s.drawn.cols[121..].iter().all(Option::is_some), "an hour of nothing, then all of it");
        assert!(s.size > 0 && s.drawn.moments.is_empty());
        let took: Vec<_> = s.takers.iter().map(|t| (t.name.as_str(), t.took.seen, t.took.cpu.round(), t.icon == "one")).collect();
        assert_eq!(took, [("Two", 3600, 2160.0, false), ("One", 3600, 720.0, true)]);
        assert!((s.all.0 - 2880.0).abs() < 1.0);
        let (name, own) = s.own.unwrap();
        assert_eq!((name.as_str(), own[130].as_ref().unwrap().cpu, own[COLS - 2].as_ref().unwrap().cpu, own[10].is_none()), ("One", 20, 0, true));

        let t = then(&files, span.of_col(130), &known);
        assert_eq!((t.apps.len(), t.apps[0].name.as_str(), t.apps[0].icon.as_str(), t.apps[0].took.cpu), (1, "One", "one", 200));
        let t = then(&files, span.of_col(COLS - 2), &known);
        assert_eq!((t.apps[0].name.as_str(), t.frame.unwrap().cpu, t.memory), ("Two", 60, 16_000));
        assert!(then(&files, span.of_col(10), &known).frame.is_none());

        let s = seen(&files, None, None, &known);
        assert!((end - ALL_LEAST..end - ALL_LEAST + 60).contains(&s.span.from), "all there is, but never less than three hours");
        assert_eq!((s.takers.len(), s.own.is_none()), (2, true));
        let s = seen(&files, Some(Span { from: end - 7 * DAY, to: end }), None, &known);
        assert!(s.takers[0].name == "Two" && (s.takers[0].took.cpu - 2160.0).abs() < 200.0);
        assert!(s.drawn.cols[COLS - 1].as_ref().is_some_and(|f| f.cpu == 60) && s.drawn.cols[..300].iter().all(Option::is_none));
        live(|l| (l.waiting, l.names) = (Vec::new(), Names::default()));
    }

    #[test]
    fn a_look_says_only_the_names_of_the_apps() {
        const MIB: u64 = 1 << 20;
        let app = crate::past::sampler::Busy { name: "An app".into(), icon: "secret".into(), cpu: 12.34, mem: 300 * MIB, gpu: Some(7.6), disk: crate::past::sampler::Moved { read: 3 * MIB, wrote: 2 * MIB } };
        let s = Look { cpu: Some(48.4), used: 8 * 1024 * MIB, memory: 16 * 1024 * MIB, gpu: None, disk: crate::past::sampler::Moved { read: 2 * MIB, wrote: MIB }, gpu_temp: Some(66.0), apps: vec![app], ..Look::default() };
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
        let s = seen(&files, None, Some("Some application 3".into()), &Pictures::new());
        println!("a year: {:?}, {} KB, {} apps", t.elapsed(), s.size / 1024, s.takers.len());
        assert!(s.takers.len() == 40 && s.span.long() > 364 * DAY);
    }

    #[test]
    #[ignore = "writes a folder"]
    fn make_a_year() {
        let (Ok(dir), Ok(called)) = (std::env::var("ADAREVA_ORNEK"), std::env::var("ADAREVA_ADLAR")) else { return };
        let files = Files::new(dir.into());
        let mut names = Names::default();
        let ids: Vec<u32> = called.split(',').map(|n| names.of(n)).collect();
        let [game, web, photo, mail, music, notes, compiler, plasma] = ids[..] else { panic!("eight names") };
        let (end, day0) = (now(), now().div_euclid(DAY));
        let mut last = None;
        for day in day0 - 260..=day0 {
            let fine = day > day0 - 7;
            let step = if fine { EVERY } else { 300 };
            let (games, films, builds) = (day % 3 != 1, day % 5 == 2, day % 4 == 0);
            let mut all = Vec::new();
            for i in 0..DAY / step {
                let at = day * DAY + i * step;
                let h = (i * step) as f64 / 3600.0 + 3.0;
                if at > end || !(9.0..25.2).contains(&h) || (13.0..13.9).contains(&h) {
                    continue;
                }
                let before = match last.replace(at) {
                    Some(l) if at - l > 3 * step => if (13.0..15.0).contains(&h) { Before::Slept } else { Before::Off },
                    _ => Before::Going,
                };
                let w = |k: f64, base: f64, swing: f64| (base + swing * ((h * k + day as f64).sin() + (h * k * 2.7).sin() + (h * k * 9.1 + day as f64).sin() * 0.5) / 2.0).clamp(0.0, 100.0);
                let (plays, cuts, builds) = (games && (20.3..23.4).contains(&h), films && (16.0..17.4).contains(&h), builds && (10.5..10.9).contains(&h));
                let (cpu, gpu) = match (plays, cuts, builds) {
                    (true, ..) => (w(7.0, 46.0, 14.0), w(5.0, 92.0, 6.0)),
                    (_, true, _) => (w(9.0, 95.0, 4.0), w(9.0, 34.0, 8.0)),
                    (.., true) => (w(9.0, 93.0, 6.0), w(9.0, 3.0, 2.0)),
                    _ => (w(3.1, 8.0, 7.0), w(3.7, 4.0, 5.0)),
                };
                let app = |name: u32, cpu: f64, mem: u32, gpu: f64, disk: u32| AppUse { name, cpu: (cpu * 10.0) as u16, mem, gpu: gpu as u8, disk, wrote: Some(disk / 5) };
                let mut apps = vec![app(plasma, 0.9, 610, 1.0, 4), app(web, 3.1, 2560, 2.0, 420), app(mail, 0.6, 340, 0.0, 30), app(music, 0.5, 318, 0.0, 0), app(notes, 0.1, 84, 0.0, 0)];
                if plays {
                    apps.push(app(game, cpu * 0.8, 9480, gpu * 0.96, 2150));
                }
                if cuts {
                    apps.push(app(photo, 86.0, 3890, 30.0, 48_000));
                }
                if builds {
                    apps.push(app(compiler, 84.0, 2100, 0.0, 9_000));
                }
                let whole = |v: f64| v.min(100.0) as u8;
                let top = if fine { 0.0 } else { 9.0 + w(31.0, 4.0, 6.0) };
                all.push(Frame { at, before, cpu: whole(cpu), mem: if plays { 58 } else { 36 + (h / 3.0) as u8 }, gpu: whole(gpu), cpu_temp: (38.0 + cpu * 0.5) as u8, gpu_temp: (36.0 + gpu * 0.38) as u8, cpu_top: whole(cpu + top), gpu_top: whole(gpu + top / 3.0), disk: if cuts { 50_000 } else { 2600 }, wrote: Some(if cuts { 9_700 } else { 520 }), down: 900, up: 110, apps });
            }
            if fine {
                files.add(&all, &names).unwrap();
            } else if !all.is_empty() {
                std::fs::create_dir_all(std::env::var("ADAREVA_ORNEK").unwrap()).unwrap();
                let bytes: Vec<u8> = all.chunks(48).flat_map(|c| super::super::frame::write(c, &names)).collect();
                std::fs::write(std::path::Path::new(&std::env::var("ADAREVA_ORNEK").unwrap()).join(format!("{day}.sum")), bytes).unwrap();
            }
        }
    }

    #[test]
    #[ignore = "measures"]
    fn live_history_cost() {
        let mut quiet = Quiet::new(Roots::real());
        let mut took = Vec::new();
        for _ in 0..12 {
            std::thread::sleep(Duration::from_secs(2));
            let t = std::time::Instant::now();
            let s = quiet.look(APPS);
            took.push(t.elapsed());
            assert!(s.apps.len() <= APPS && s.memory > 0);
        }
        took.sort();
        let mean = took.iter().sum::<Duration>() / took.len() as u32;
        println!("a look: {:?} in the middle, {mean:?} on average: {:.3} % of one core every {EVERY} s", took[took.len() / 2], mean.as_secs_f64() / EVERY as f64 * 100.0);
    }
}
