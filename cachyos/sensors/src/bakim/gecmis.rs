use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

use super::isci::DIR;
use super::zaman::{self, DAY, ago, day_name};
use super::{Preset, kos, rapor};
use crate::{ada, brand, jobs, log, media, t};

pub const MONTH: i64 = 30 * DAY;

#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    pub report: PathBuf,
    pub counts: Option<(u32, u32, u32)>,
}

pub fn past(dir: &Path, running: Option<&str>) -> Option<Past> {
    let mut all: Vec<(i64, Past)> = rapor::kept(dir).into_iter().filter_map(|(name, k)| Some((zaman::stamped(&name)?.0, Past { report: rapor::place(dir).join(k.file), counts: k.counts }))).collect();
    all.extend(folders(dir).filter(|(_, _, p)| running != p.to_str()).map(|(at, _, p)| {
        let report = ["ozet.txt", rapor::LOG].iter().map(|f| p.join(f)).find(|f| f.is_file());
        (at, Past { counts: rapor::in_folder(&p).and_then(|k| k.counts), report: report.unwrap_or(p) })
    }));
    all.into_iter().max_by_key(|(at, _)| *at).map(|(_, p)| p)
}

fn folders(dir: &Path) -> impl Iterator<Item = (i64, String, PathBuf)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name();
        let (at, slug) = zaman::stamped(name.to_str()?)?;
        e.path().is_dir().then(|| (at, slug.to_string(), e.path()))
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Last {
    pub jobs: BTreeMap<String, i64>,
    pub presets: BTreeMap<String, i64>,
    pub said: i64,
    pub remind: bool,
    pub broken_seen: i64,
}

impl Default for Last {
    fn default() -> Self {
        Last { jobs: BTreeMap::new(), presets: BTreeMap::new(), said: 0, remind: true, broken_seen: 0 }
    }
}

impl Last {
    pub fn of(&self, p: Preset) -> Option<i64> {
        self.presets.get(p.slug()).copied()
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
        self.remind && now >= from && (self.said < from || now - self.said >= MONTH)
    }

    pub fn waits(&self, now: i64) -> bool {
        self.remind && self.of(Preset::Full).map_or(brand::ALL_ON, |t| now - t >= MONTH)
    }

    pub fn seen(&self, begun: i64) -> bool {
        begun <= self.broken_seen
    }

    pub fn next(&self, now: i64) -> Option<String> {
        let at = self.of(Preset::Full)? + MONTH;
        (at > now).then(|| day_name(at, now))
    }

    fn json(&self) -> Value {
        json!({"isler": self.jobs, "hazir": self.presets, "soylendi": self.said, "hatirlat": self.remind, "gorulen": self.broken_seen})
    }

    fn read(v: &Value) -> Last {
        let map = |k: &str| v[k].as_object().into_iter().flatten().filter_map(|(k, t)| Some((k.clone(), t.as_i64()?))).collect();
        Last { jobs: map("isler"), presets: map("hazir"), said: v["soylendi"].as_i64().unwrap_or(0), remind: v["hatirlat"].as_bool().unwrap_or(true), broken_seen: v["gorulen"].as_i64().unwrap_or(0) }
    }
}

fn covers(p: Preset, slug: &str, whole: bool, jobs: &[String]) -> bool {
    let did = |ids: &[&str]| ids.iter().all(|i| jobs.iter().any(|j| j == i));
    let full = whole && slug == Preset::Full.slug();
    match p {
        Preset::Full => full || did(&["saglik", "guncelle", "paket", "trim"]),
        Preset::Quick => did(&["paket", "gunluk"]),
        Preset::Update => did(&["guncelle"]),
        Preset::Repair => did(&["dosya", "trim"]),
        Preset::Settings => whole && slug == p.slug(),
        Preset::Virus => did(&["virus"]) || did(&["virus-tam"]),
        Preset::Reports => did(&["saglik"]),
    }
}

fn with_kept(mut last: Last, dir: &Path) -> Last {
    for (name, k) in rapor::kept(dir) {
        if let Some((at, slug)) = zaman::stamped(&name) {
            last.take(at, slug, k.whole, &k.jobs);
        }
    }
    for (at, slug, folder) in folders(dir) {
        if let Some(k) = rapor::in_folder(&folder) {
            last.take(at, &slug, k.whole, &k.jobs);
        }
    }
    last
}

static LAST: Mutex<Option<Last>> = Mutex::new(None);

fn file() -> PathBuf {
    media::data_dir().join("bakim-son.json")
}

fn with<T>(f: impl FnOnce(&mut Last) -> T) -> T {
    let mut held = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let last = held.get_or_insert_with(|| std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).map_or_else(Last::default, |v: Value| Last::read(&v)));
    let was = last.clone();
    let out = f(last);
    if *last != was {
        let path = file();
        let tmp = path.with_extension("json.yeni");
        let done = std::fs::create_dir_all(media::data_dir()).and_then(|_| std::fs::write(&tmp, last.json().to_string())).and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = done {
            log(&format!("bakim-son.json: {e}"));
        }
    }
    out
}

pub fn last() -> Last {
    with(|l| l.clone())
}

pub fn track() {
    with(|l| *l = with_kept(l.clone(), Path::new(DIR)));
}

pub fn set_remind(on: bool) {
    with(|l| l.remind = on);
    kos::tell_islands();
}

pub fn set_seen(begun: i64) {
    with(|l| l.broken_seen = l.broken_seen.max(begun));
}

pub fn watch_month() {
    let _ = std::thread::Builder::new().name("bakim-ay".into()).spawn(|| {
        track();
        kos::tell_islands();
        std::thread::sleep(Duration::from_secs(120));
        loop {
            track();
            kos::tell_islands();
            let now = zaman::now();
            let last = last();
            if last.due(now) && !kos::now().active() {
                with(|l| l.said = now);
                let words = match last.of(Preset::Full) {
                    Some(t) => t!("Son tam bakım {} yapıldı.", ago(t, now).to_lowercase()),
                    None => t!("Henüz tam bakım yapılmadı.").into(),
                };
                tell(t!("Aylık bakım zamanı"), &t!("{} Adareva'nın Bakım sekmesinden başlatabilirsin.", words));
            }
            std::thread::sleep(Duration::from_secs(600));
        }
    });
}

pub fn tell(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    let _ = std::thread::Builder::new().name("bakim-bildirim".into()).spawn(move || {
        if jobs::which("notify-send").is_none() {
            crate::notify("run-build-configure", &title, &body);
            return;
        }
        let out = Command::new("notify-send").args(["-a", "Adareva", "-i", "run-build-configure", "-A", &format!("default={}", t!("Bakımı aç")), "-A", &format!("ac={}", t!("Bakımı aç")), &title, &body]).stdin(Stdio::null()).output();
        if out.is_ok_and(|o| matches!(String::from_utf8_lossy(&o.stdout).trim(), "ac" | "default")) {
            ada::post("bakim", &ada::active_screen());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::zaman::tests::at;
    use super::*;

    fn ids(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_maintenance_counts_for_what_it_did() {
        let of = |slug: &str, whole: bool, jobs: &[&str]| Preset::ALL.into_iter().filter(|p| covers(*p, slug, whole, &ids(jobs))).map(Preset::slug).collect::<Vec<_>>();
        assert_eq!(of("tam-bakim", true, &["saglik", "guncelle", "paket", "gunluk", "dosya", "trim"]), ["tam-bakim", "hizli-temizlik", "guncelleme", "sistem-onarimi", "saglik-raporu"]);
        assert_eq!(of("tam-bakim", false, &["saglik", "guncelle"]), ["guncelleme", "saglik-raporu"], "stopped on the way");
        assert_eq!(of("secilen-isler", true, &["saglik", "guncelle", "paket", "trim"]), ["tam-bakim", "guncelleme", "saglik-raporu"]);
        assert_eq!(of("oyun-ayarlari", true, &["guc"]), ["oyun-ayarlari"]);
        assert!(of("sorun-giderme", true, &["yazici"]).is_empty());
    }

    #[test]
    fn what_they_left_says_when_each_was_last_done() {
        let dir = std::env::temp_dir().join(format!("adareva-son-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, file, text) in [
            ("2026-11-02_10-00-00_tam-bakim", "adareva.json", r#"{"tamam":true,"isler":["saglik","paket"]}"#),
            ("2026-12-10_10-00-00_tam-bakim", "gunluk.txt", "yarıda kaldı"),
            ("2026-12-12_14-20-00_tam-bakim", "adareva.json", r#"{"tamam":false,"isler":["saglik"]}"#),
            ("2026-12-13_14-20-00_secilen-isler", "adareva.json", r#"{"tamam":true,"isler":["yazici"]}"#),
            ("2026-12-13_14-20-00_secilen-isler", "ozet.txt", "YAPILANLAR (1)\nUYARILAR (2)\n"),
        ] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join(file), text).unwrap();
        }
        let last = with_kept(Last::default(), &dir);
        assert_eq!(last.of(Preset::Full), Some(at(2026, 11, 2, 10, 0)), "a stopped one isn't a full one");
        assert_eq!(last.of(Preset::Reports), Some(at(2026, 12, 12, 14, 20)));
        assert_eq!(last.of(Preset::Update), None);
        assert_eq!((last.jobs["yazici"], last.jobs["paket"]), (at(2026, 12, 13, 14, 20), at(2026, 11, 2, 10, 0)));
        let newest = dir.join("2026-12-13_14-20-00_secilen-isler");
        assert_eq!(past(&dir, None), Some(Past { report: newest.join("ozet.txt"), counts: Some((1, 2, 0)) }));
        assert_eq!(past(&dir, newest.to_str()).unwrap().counts, None);
        rapor::take_in(&dir);
        assert!(!newest.exists());
        assert_eq!(past(&dir, None), Some(Past { report: dir.join("raporlar/2026-12-13 14.20 Seçilen işler.txt"), counts: Some((1, 2, 0)) }));
        assert_eq!(with_kept(Last::default(), &dir), last);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(with_kept(last.clone(), &dir), last);
        assert_eq!(Last::read(&last.json()), last);
        assert_eq!(past(&dir, None), None);
    }

    #[test]
    fn the_user_is_told_once_a_month() {
        let done = at(2026, 12, 1, 10, 0);
        let mut last = Last::default();
        assert_eq!((last.due(done), last.waits(done)), (brand::ALL_ON, brand::ALL_ON), "never done");
        last.said = done;
        assert!(!last.due(done + 29 * DAY) && last.due(done + 30 * DAY) == brand::ALL_ON, "and then once a month");
        last.take(done, "tam-bakim", true, &[]);
        assert_eq!(last.next(done + DAY).as_deref(), Some("31 Aralık"));
        assert!(!last.due(done + 29 * DAY) && last.due(done + 30 * DAY));
        last.said = done + 30 * DAY;
        assert!(!last.due(done + 59 * DAY) && last.due(done + 60 * DAY), "it still wasn't done");
        last.take(done + 31 * DAY, "tam-bakim", true, &[]);
        assert!(!last.due(done + 60 * DAY) && last.due(done + 61 * DAY), "a month from then");
        last.remind = false;
        assert!(!last.due(done + 61 * DAY) && !last.waits(done + 90 * DAY));
        assert!(!Last::read(&last.json()).remind);
    }
}
