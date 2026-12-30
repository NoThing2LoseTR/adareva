use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use chrono::{Datelike, Local, NaiveDateTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

use super::facts::system_drive;
use super::{Group, JOBS, News, Preset, gone, run};
use crate::brand::{self, before};
use crate::calendar::dates::Day;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::kept;
use crate::taskbar::clock::time_of;

pub fn folder() -> PathBuf {
    system_drive().join("BakimRaporlari")
}

pub fn reports() -> PathBuf {
    let texts = folder().join(TEXTS);
    if texts.is_dir() { texts } else { folder() }
}

const TEXTS: &str = "Raporlar";

pub fn is_text(path: &Path) -> bool {
    let inside = path.starts_with(folder()) && !path.components().any(|c| c == Component::ParentDir);
    inside && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Kept {
    ad: String,
    rapor: String,
    sayi: Option<[u32; 3]>,
    tamam: bool,
    isler: Vec<String>,
}

fn kept(dir: &Path) -> Vec<Kept> {
    let lists = before::HISTORY.into_iter().chain(["adareva-gecmis.jsonl"]);
    let text: Vec<String> = lists.filter_map(|name| std::fs::read_to_string(dir.join(name)).ok()).collect();
    text.iter().flat_map(|t| t.lines()).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    pub report: PathBuf,
    pub counts: Option<Counts>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub done: u32,
    pub warnings: u32,
    pub advice: u32,
}

impl Counts {
    pub fn words(&self) -> String {
        let mut s = trf("Done: {}", &[&self.done]);
        if self.warnings > 0 {
            s += &format!(" · {}", trf("Warnings: {}", &[&self.warnings]));
        }
        if self.advice > 0 {
            s += &format!(" · {}", trf("Advice: {}", &[&self.advice]));
        }
        s
    }
}

pub fn past(running: Option<&Path>) -> Option<Past> {
    let mut last = past_in(&folder(), running)?;
    if let (Some(c), Some((warnings, advice))) = (&mut last.counts, gone::left_of(&last.report)) {
        (c.warnings, c.advice) = (warnings, advice);
    }
    Some(last)
}

fn past_in(dir: &Path, running: Option<&Path>) -> Option<Past> {
    let mut all: Vec<(NaiveDateTime, Past)> = kept(dir).into_iter().filter_map(|k| Some((begun(&k.ad)?.0, Past { report: dir.join(TEXTS).join(Path::new(&k.rapor).file_name().unwrap_or_default()), counts: k.sayi.map(|[done, warnings, advice]| Counts { done, warnings, advice }) }))).collect();
    all.extend(std::fs::read_dir(dir).ok()?.flatten().filter_map(|e| {
        let (at, _) = begun(e.file_name().to_str()?)?;
        let path = e.path();
        (path.is_dir() && running != Some(path.as_path())).then(|| {
            let summary = path.join("ozet.txt");
            let counts = std::fs::read(&summary).ok().and_then(|t| counts(&String::from_utf8_lossy(&t)));
            (at, Past { counts, report: if summary.is_file() { summary } else { path } })
        })
    }));
    all.into_iter().max_by_key(|(at, _)| *at).map(|(_, p)| p)
}

fn begun(folder: &str) -> Option<(NaiveDateTime, &str)> {
    let at = NaiveDateTime::parse_from_str(folder.get(..19)?, "%Y-%m-%d_%H-%M-%S").ok()?;
    Some((at, folder.get(19..)?.strip_prefix('_')?))
}

fn counts(summary: &str) -> Option<Counts> {
    let of = |heads: [&str; 2]| summary.lines().find_map(|l| heads.iter().find_map(|h| l.trim().strip_prefix(h))?.trim().strip_prefix('(')?.strip_suffix(')')?.parse().ok());
    Some(Counts { done: of(DONE)?, warnings: of(WARNINGS).unwrap_or(0), advice: of(ADVICE).unwrap_or(0) })
}

const DONE: [&str; 2] = ["YAPILANLAR", "DONE"];
const WARNINGS: [&str; 2] = ["UYARILAR", "WARNINGS"];
const ADVICE: [&str; 2] = ["ÖNERİLER", "ADVICE"];

const DAY: i64 = 86_400;
pub const MONTH: i64 = 30 * DAY;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    jobs: BTreeMap<String, i64>,
    presets: BTreeMap<String, i64>,
    said: i64,
    broken: i64,
    desktop: bool,
}

impl Last {
    pub fn knows(&self, begun: i64) -> bool {
        begun <= self.broken
    }

    pub fn of(&self, p: Preset) -> Option<i64> {
        self.presets.get(p.slug()).copied()
    }

    pub fn of_job(&self, id: &str) -> Option<i64> {
        self.jobs.get(id).copied()
    }

    #[cfg(test)]
    pub fn of_presets(all: &[(Preset, i64)]) -> Last {
        Last { presets: all.iter().map(|(p, t)| (p.slug().to_string(), *t)).collect(), ..Last::default() }
    }

    #[cfg(test)]
    pub fn did(&mut self, jobs: &[&str], at: i64) {
        self.jobs.extend(jobs.iter().map(|j| (j.to_string(), at)));
    }

    fn take(&mut self, at: i64, slug: &str, whole: bool, jobs: &[String]) {
        let newest = |all: &mut BTreeMap<String, i64>, key: &str| {
            let t = all.entry(key.to_string()).or_insert(at);
            *t = at.max(*t);
        };
        for id in jobs {
            newest(&mut self.jobs, id);
        }
        for p in Preset::ALL {
            if covers(p, slug, whole, jobs) {
                newest(&mut self.presets, p.slug());
            }
        }
    }

    pub fn due(&self, now: i64) -> bool {
        let Some(from) = self.of(Preset::Full).map(|t| t + MONTH).or(brand::ALL_ON.then_some(0)) else { return false };
        now >= from && (self.said < from || now - self.said >= MONTH)
    }

    pub fn late(&self, p: Preset, now: i64) -> bool {
        p != Preset::Settings && self.of(p).is_none_or(|t| now - t >= MONTH)
    }

    pub fn next(&self, now: i64) -> Option<String> {
        let at = self.of(Preset::Full)? + MONTH;
        (at > now).then(|| day_name(local(at), local(now)))
    }
}

fn covers(p: Preset, slug: &str, whole: bool, jobs: &[String]) -> bool {
    let did = |ids: &[&str]| ids.iter().all(|i| jobs.iter().any(|j| j == i));
    let full = whole && matches!(slug, "tam-bakim" | "tek-tikla-bakim");
    match p {
        Preset::Full => full || did(&["saglik", "gecici", "dism", "sfc"]),
        Preset::Quick => did(&["gecici"]),
        Preset::Repair => did(&["dism", "sfc"]),
        Preset::Settings => whole && matches!(slug, "oyun-ayarlari" | "performans-ayarlari" | "tek-tikla-bakim"),
        Preset::Virus => did(&["virus"]),
        Preset::Reports => did(&["saglik"]),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Trace {
    tamam: bool,
    isler: Vec<String>,
}

fn done_in(folder: &Path, slug: &str) -> Option<(bool, Vec<String>)> {
    if let Ok(t) = std::fs::read(folder.join("adareva.json")) {
        let t: Trace = serde_json::from_slice(&t).ok()?;
        return Some((t.tamam, t.isler));
    }
    let of = |p: Preset| JOBS.iter().filter(|j| p.has(j) && j.id != "virus").map(|j| j.id.to_string()).collect();
    let settings = || JOBS.iter().filter(|j| j.group == Group::Settings).map(|j| j.id.to_string()).collect::<Vec<_>>();
    let one = |id: &str| vec![id.to_string()];
    folder.join("ozet.txt").is_file().then(|| {
        let jobs = match slug {
            "tam-bakim" | "tek-tikla-bakim" => [of(Preset::Full), settings()].concat(),
            "hizli-temizlik" => of(Preset::Quick),
            "sistem-onarimi" => of(Preset::Repair),
            "oyun-ayarlari" | "performans-ayarlari" => settings(),
            "virus-taramasi" => one("virus"),
            "saglik-raporu" => one("saglik"),
            "cokme-analizi" => one("cokme"),
            "update-onarimi" => one("update"),
            "program-guncelleme" => one("programlar"),
            _ => Vec::new(),
        };
        (true, jobs)
    })
}

fn with_all(mut last: Last, dir: &Path) -> Last {
    for k in kept(dir) {
        if let Some((at, slug)) = begun(&k.ad) {
            last.take(unix(at), slug, k.tamam, &k.isler);
        }
    }
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some((at, slug)) = name.to_str().and_then(begun) else { continue };
        if let Some((whole, jobs)) = done_in(&e.path(), slug) {
            last.take(unix(at), slug, whole, &jobs);
        }
    }
    last
}

static LAST: LazyLock<Mutex<Last>> = LazyLock::new(|| Mutex::new(kept::load(&file())));

fn file() -> PathBuf {
    crate::config::data_dir().join("bakim-son.json")
}

fn lock() -> std::sync::MutexGuard<'static, Last> {
    LAST.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn last() -> Last {
    lock().clone()
}

pub fn track() {
    let found = with_all(last(), &folder());
    keep(|last| {
        (last.jobs, last.presets) = (found.jobs, found.presets);
    });
}

pub fn said(now: i64) {
    keep(|last| last.said = now);
}

pub fn wants_desktop() -> bool {
    lock().desktop
}

pub fn set_wants_desktop(yes: bool) {
    keep(|last| last.desktop = yes);
}

pub fn seen(begun: i64) {
    keep(|last| last.broken = last.broken.max(begun));
}

fn keep(change: impl FnOnce(&mut Last)) {
    let mut last = lock();
    let was = last.clone();
    change(&mut last);
    if *last != was
        && let Err(e) = kept::save(&file(), &*last)
    {
        crate::log::debug(&format!("upkeep: {e}"));
    }
}

pub fn watch_month(tx: &EventSender) {
    static BEGUN: AtomicBool = AtomicBool::new(false);
    const FIRST: Duration = Duration::from_secs(120);
    const AGAIN: Duration = Duration::from_secs(600);
    const AWAY_MS: u32 = 60_000;
    if BEGUN.swap(true, Ordering::Relaxed) {
        return;
    }
    let tx = tx.clone();
    crate::net::spawn("upkeep-month", move || {
        track();
        std::thread::sleep(FIRST);
        loop {
            track();
            if last().due(Local::now().timestamp()) && crate::screentime::watch::idle_ms() < AWAY_MS && !run::now().active() {
                tx.send(AppEvent::Upkeep(News::Due));
            }
            std::thread::sleep(AGAIN);
        }
    });
}

pub fn due_words(last: &Last, now: i64) -> String {
    match last.of(Preset::Full) {
        Some(t) => trf("Last full maintenance: {}", &[&inside(&ago(t, now))]),
        None => tr("There was no full maintenance yet").into(),
    }
}

fn local(at: i64) -> NaiveDateTime {
    Local.timestamp_opt(at, 0).earliest().map(|t| t.naive_local()).unwrap_or_default()
}

fn unix(at: NaiveDateTime) -> i64 {
    Local.from_local_datetime(&at).earliest().map_or_else(|| at.and_utc().timestamp(), |t| t.timestamp())
}

fn days(at: i64, now: i64) -> i64 {
    (local(now).date() - local(at).date()).num_days().max(0)
}

pub fn inside(words: &str) -> String {
    let mut c = words.chars();
    c.next().map(|first| first.to_lowercase().chain(c).collect()).unwrap_or_default()
}

pub fn ago(at: i64, now: i64) -> String {
    match days(at, now) {
        0 | 1 => ago_short(at, now),
        d @ ..60 => trf("{} days ago", &[&d]),
        d @ ..730 => trf("{} months ago", &[&(d / 30)]),
        d => trf("{} years ago", &[&(d / 365)]),
    }
}

pub fn ago_short(at: i64, now: i64) -> String {
    match days(at, now) {
        0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        d @ ..60 => trf("{} days", &[&d]),
        d => trf("{} months", &[&(d / 30)]),
    }
}

fn day_name(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let day = Day { year: at.year(), month: at.month() as u8, day: at.day() as u8 };
    let near = at.year() == now.year() || (at > now && (at - now).num_days() < 300);
    day.text(if near { "d MMMM" } else { "d MMMM yyyy" })
}

pub fn day_and_time(at: i64, now: i64) -> String {
    let t = local(at);
    format!("{} {}", day_name(t, local(now)), time_of((t.hour() * 60 + t.minute()) as u16))
}

pub fn clock(at: i64) -> String {
    let t = local(at);
    time_of((t.hour() * 60 + t.minute()) as u16)
}

pub fn kept_values() -> Vec<String> {
    std::fs::read(folder().join("orijinal-ayarlar.json")).map(|t| kept_in(&t)).unwrap_or_default()
}

fn kept_in(json: &[u8]) -> Vec<String> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else { return Vec::new() };
    let all = match v {
        serde_json::Value::Array(all) => all,
        one => vec![one],
    };
    all.iter().filter_map(|k| Some(k.get("Anahtar")?.as_str()?.to_string())).collect()
}

const OTHERS: &str = k!("Other settings");

pub fn kept_words(kept: &[String]) -> Vec<&'static str> {
    const WORDS: [(&str, &str); 15] = [
        ("GUC|", k!("Power plan")),
        ("MOD|", k!("Power mode")),
        ("SVC|DiagTrack", k!("Telemetry service")),
        ("GameBar|", k!("Game Mode")),
        ("|HistoricalCaptureEnabled", k!("Game recording")),
        ("|HwSchMode", k!("GPU scheduling")),
        ("|DirectXUserGlobalSettings", k!("Optimisations for windowed games")),
        ("|Mouse", k!("Mouse acceleration")),
        ("|MenuShowDelay", k!("Menu delay")),
        ("|HiberbootEnabled", k!("Fast Startup")),
        ("StorageSense", k!("Storage Sense")),
        ("|CrashDumpEnabled", k!("Blue screen dumps")),
        ("|DisableSearchBoxSuggestions", k!("Web results in Start")),
        ("ContentDeliveryManager|", k!("Ads and suggestions")),
        ("AdvertisingInfo|", k!("Advertising ID")),
    ];
    let mut out = Vec::new();
    for k in kept {
        let word = WORDS.iter().find(|(part, _)| k.contains(part)).map_or(OTHERS, |(_, w)| *w);
        if !out.contains(&word) {
            out.push(word);
        }
    }
    out.sort_by_key(|w| *w == OTHERS);
    out.into_iter().map(tr).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn a_folders_name_says_when_and_which() {
        let (when, which) = begun("2026-12-12_14-20-05_tam-bakim").unwrap();
        assert_eq!((when.format("%d.%m %H:%M:%S").to_string().as_str(), which), ("12.12 14:20:05", "tam-bakim"));
        for not in ["eski", "2026-12-12", "2026-12-12_14-20-05", "2026-13-12_14-20-05_x", "ğğğğğğğğğğğğğğğğğğğğ_x"] {
            assert!(begun(not).is_none(), "{not}");
        }
    }

    #[test]
    fn a_summary_of_the_bat_or_of_adareva_gives_its_counts() {
        let s = "\u{feff}Windows Bakım Aracı - Oyun Sürümü v3.1 - 12.12.2026 14:20\r\nToplam süre: 00:52:10\r\n\r\nYAPILANLAR (14)\r\n  + DNS önbelleği temizlendi.\r\n\r\nÖNERİLER (3)\r\n  > x\r\n";
        let c = counts(s).unwrap();
        assert_eq!(c, Counts { done: 14, warnings: 0, advice: 3 });
        assert_eq!(c.words(), "Done: 14 · Advice: 3");
        assert_eq!(counts("DONE (2)\r\n\r\nWARNINGS (1)\r\n\r\nADVICE (4)"), Some(Counts { done: 2, warnings: 1, advice: 4 }), "an English one");
        assert_eq!(counts("yarım"), None);
    }

    #[test]
    fn only_its_own_texts_are_opened() {
        let at = |p: &str| is_text(&folder().join(p));
        assert!(at(r"Raporlar\2026-12-24 02.23 Tam bakım.txt") && at(r"2026-12-24_02-23-41_tam-bakim\islem-gunlugu.txt"));
        for not in [r"Raporlar\x.exe", "x.txt.lnk", r"..\Users\x\y.txt", r"C:\Users\x\y.txt", r"\\server\share\y.txt", "Raporlar", ""] {
            assert!(!at(not), "{not}");
        }
        assert!(!is_text(Path::new("y.txt")));
    }

    #[test]
    fn the_last_one_is_found_and_the_running_one_isnt_it() {
        let dir = std::env::temp_dir().join(format!("adareva-raporlar-{}", std::process::id()));
        for (name, summary) in [("2026-12-01_10-00-00_hizli-temizlik", true), ("2026-12-12_14-20-05_tam-bakim", true), ("2026-12-20_01-00-00_virus-taramasi", false), ("baska", false)] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            if summary {
                std::fs::write(dir.join(name).join("ozet.txt"), "YAPILANLAR (2)\nUYARILAR (1)\n").unwrap();
            }
        }
        let broken = dir.join("2026-12-20_01-00-00_virus-taramasi");
        assert_eq!(past_in(&dir, None), Some(Past { report: broken.clone(), counts: None }));
        let last = past_in(&dir, Some(&broken)).unwrap();
        assert!(last.report.ends_with("2026-12-12_14-20-05_tam-bakim/ozet.txt"));
        assert_eq!(last.counts, Some(Counts { done: 2, warnings: 1, advice: 0 }));
        std::fs::write(dir.join("adareva-gecmis.jsonl"), "{\"ad\":\"2026-12-24_02-23-41_tam-bakim\",\"rapor\":\"2026-12-24 02.23 Tam bakım.txt\",\"sayi\":[14,2,3],\"tamam\":true,\"isler\":[\"saglik\"]}\nyarım kal\n{\"ad\":\"2026-12-02_10-00-00_hizli-temizlik\",\"rapor\":\"x.txt\",\"sayi\":null,\"tamam\":false,\"isler\":[]}\n").unwrap();
        assert_eq!(past_in(&dir, None), Some(Past { report: dir.join("Raporlar").join("2026-12-24 02.23 Tam bakım.txt"), counts: Some(Counts { done: 14, warnings: 2, advice: 3 }) }));
        let mut f = std::fs::OpenOptions::new().append(true).open(dir.join("adareva-gecmis.jsonl")).unwrap();
        std::io::Write::write_all(&mut f, b"{\"ad\":\"2026-12-24_03-00-00_virus-taramasi\",\"rapor\":\"C:\\\\Users\\\\x\\\\kotu.exe\"}\n").unwrap();
        drop(f);
        assert_eq!(past_in(&dir, None).unwrap().report, dir.join("Raporlar").join("kotu.exe"));
        let did = with_all(Last::default(), &dir);
        assert_eq!((did.of(Preset::Full), did.of_job("saglik")), (Some(sec("2026-12-24 02:23") + 41), Some(sec("2026-12-24 02:23") + 41)));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(past_in(&dir, None), None);
    }

    fn sec(s: &str) -> i64 {
        unix(at(s))
    }

    fn ids(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_maintenance_counts_for_what_it_did() {
        let of = |slug: &str, whole: bool, jobs: &[&str]| Preset::ALL.into_iter().filter(|p| covers(*p, slug, whole, &ids(jobs))).map(Preset::short).collect::<Vec<_>>();
        assert_eq!(of("tam-bakim", true, &["saglik", "gecici", "dism", "sfc", "virus"]), ["Full maintenance", "Quick clean-up", "Repair", "Virus scan", "Reports"]);
        assert_eq!(of("tam-bakim", false, &["saglik", "gecici"]), ["Quick clean-up", "Reports"], "stopped on the way");
        assert_eq!(of("secilen-isler", true, &["saglik", "gecici", "dism", "sfc"]), ["Full maintenance", "Quick clean-up", "Repair", "Reports"], "all but the scan");
        assert_eq!(of("oyun-ayarlari", true, &["menu"]), ["Settings"]);
        assert!(of("sorun-giderme", true, &["yazici"]).is_empty());
    }

    #[test]
    fn the_folders_say_when_each_was_last_done() {
        let dir = std::env::temp_dir().join(format!("adareva-son-{}", std::process::id()));
        for (name, file, text) in [
            ("2026-11-02_10-00-00_tam-bakim", "ozet.txt", "YAPILANLAR (2)"),
            ("2026-12-01_10-00-00_hizli-temizlik", "ozet.txt", "YAPILANLAR (2)"),
            ("2026-12-10_10-00-00_tam-bakim", "islem-gunlugu.txt", "yarıda kaldı"),
            ("2026-12-12_14-20-00_tam-bakim", "adareva.json", r#"{"tamam":false,"isler":["saglik","cokme"]}"#),
            ("2026-12-13_14-20-00_secilen-isler", "adareva.json", r#"{"tamam":true,"isler":["yazici"]}"#),
        ] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join(file), text).unwrap();
        }
        let last = with_all(Last::default(), &dir);
        assert_eq!(last.of(Preset::Full), Some(sec("2026-11-02 10:00")), "a stopped one isn't a full one");
        assert_eq!(last.of(Preset::Quick), Some(sec("2026-12-01 10:00")));
        assert_eq!(last.of(Preset::Reports), Some(sec("2026-12-12 14:20")));
        assert_eq!(last.of(Preset::Virus), None, "the .bat doesn't say");
        assert_eq!((last.of_job("yazici"), last.of_job("dism")), (Some(sec("2026-12-13 14:20")), Some(sec("2026-11-02 10:00"))));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(with_all(last.clone(), &dir), last);
        let kept: Last = serde_json::from_str(&serde_json::to_string(&last).unwrap()).unwrap();
        assert_eq!(kept, last);
        let seen = Last { broken: 200, ..last };
        assert!(seen.knows(200) && seen.knows(100) && !seen.knows(201) && !kept.knows(200));
    }

    #[test]
    fn the_island_says_once_a_month_that_it_is_time() {
        let done = sec("2026-12-01 10:00");
        let mut last = Last::default();
        assert_eq!(last.due(done), brand::ALL_ON, "never done");
        last.said = done;
        assert!(!last.due(done + 29 * DAY) && last.due(done + 30 * DAY) == brand::ALL_ON, "and then once a month");
        last.take(done, "tam-bakim", true, &[]);
        assert!(!last.due(done + 29 * DAY));
        assert!(last.due(done + 30 * DAY));
        last.said = done + 30 * DAY;
        assert!(!last.due(done + 31 * DAY) && !last.due(done + 59 * DAY));
        assert!(last.due(done + 60 * DAY), "it still wasn't done");
        last.take(done + 31 * DAY, "tam-bakim", true, &[]);
        assert!(!last.due(done + 60 * DAY) && last.due(done + 61 * DAY));
        last.take(done + 50 * DAY, "hizli-temizlik", true, &ids(&["gecici"]));
        assert!(last.due(done + 61 * DAY));
        assert_eq!((last.late(Preset::Full, done + 61 * DAY), last.late(Preset::Quick, done + 61 * DAY)), (true, false));
        assert!(!last.late(Preset::Settings, done) && last.late(Preset::Virus, done));
    }

    #[test]
    fn how_long_ago_and_when_next_read_well() {
        let now = sec("2026-12-23 19:00");
        let words = |s: &str| ago(sec(s), now);
        assert_eq!([words("2026-12-23 01:00"), words("2026-12-22 23:59"), words("2026-12-12 14:20"), words("2026-09-01 10:00")], ["Today", "Yesterday", "11 days ago", "3 months ago"]);
        assert_eq!(ago_short(sec("2026-12-12 14:20"), now), "11 days");
        let mut last = Last::default();
        assert_eq!((last.next(now), due_words(&last, now).as_str()), (None, "There was no full maintenance yet"));
        last.take(sec("2026-12-12 14:20"), "tam-bakim", true, &[]);
        assert_eq!(last.next(now).as_deref(), Some("11 January"));
        assert_eq!(due_words(&last, now), "Last full maintenance: 11 days ago");
    }

    #[test]
    fn a_day_has_its_year_only_when_that_is_needed() {
        let now = at("2026-12-23 19:00");
        assert_eq!(day_name(at("2026-12-12 09:05"), now), "12 December");
        assert_eq!(day_name(at("2025-08-02 09:05"), now), "2 August 2025");
        assert_eq!(day_name(at("2027-01-11 09:05"), now), "11 January");
    }

    #[test]
    fn the_kept_values_are_read_and_named() {
        let many = br#"[{"Anahtar":"REG|HKCU:\\Control Panel\\Mouse|MouseSpeed","Tip":"Reg"},{"Anahtar":"REG|HKCU:\\Control Panel\\Mouse|MouseThreshold1"},{"Anahtar":"GUC|plan"},{"Anahtar":"REG|HKCU:\\Baska|x"},{"Anahtar":"SVC|DiagTrack"}]"#;
        let kept = kept_in(many);
        assert_eq!(kept.len(), 5);
        assert_eq!(kept_words(&kept), ["Mouse acceleration", "Power plan", "Telemetry service", "Other settings"]);
        let one = b"\xEF\xBB\xBF{\"Anahtar\":\"GUC|plan\",\"Tip\":\"Guc\"}";
        assert_eq!(kept_in(one), ["GUC|plan"]);
        assert!(kept_in(b"bozuk").is_empty());
    }
}
