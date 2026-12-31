use std::cmp::Ordering;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

use crate::config;
use crate::jobs::{self, Progress};
use crate::{anahtar, brand, dil, guests, log, media, news, t, tn};

fn trying() -> bool {
    std::env::var_os("ADAREVA_FEED").is_some()
}

fn feed() -> Option<String> {
    std::env::var("ADAREVA_FEED").ok().or_else(|| brand::FEED.map(str::to_string))
}

fn page_to_read(page: &str, turkish: bool) -> String {
    if turkish || page.is_empty() { page.to_string() } else { format!("{page}/blob/main/README.en.md") }
}

pub fn page() -> String {
    std::env::var("ADAREVA_PAGE").unwrap_or_else(|_| brand::PAGE.to_string())
}

const FIRST: Duration = Duration::from_secs(120);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_SIZE: u64 = 200 * 1024 * 1024;
const NOTES: usize = 6;
const PLACES: [&str; 2] = ["/raw/indir/", "/releases/download/"];
const UNIT: &str = "adareva-guncelle";
const PACKED: &str = "paket.tar.gz";
const NOT_ASKED: &str = tn!("GitHub'a ulaşılamadı. İnternet bağlantısını denetleyip yeniden dene.");
const NOT_OURS: &str = tn!("Yayın sayfasındaki dosya beklenen dosya değil; hiçbir şey kurulmadı.");

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub version: String,
    url: String,
    size: u64,
    sha256: String,
    notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Unknown,
    Looking,
    Latest,
    Ready,
    Opening,
    Fetching(f64),
    Installing,
    Trouble(String),
}

impl Stage {
    fn busy(&self) -> bool {
        matches!(self, Stage::Opening | Stage::Fetching(_) | Stage::Installing)
    }
}

#[derive(Clone, Debug, Default)]
struct Now {
    stage: Stage,
    offer: Option<Offer>,
}

static NOW: Mutex<Now> = Mutex::new(Now { stage: Stage::Unknown, offer: None });

fn with<T>(f: impl FnOnce(&mut Now) -> T) -> T {
    f(&mut NOW.lock().unwrap_or_else(|e| e.into_inner()))
}

fn numbers(s: &str) -> Option<Vec<u32>> {
    let all: Option<Vec<u32>> = s.split('.').map(|p| p.parse().ok()).collect();
    all.filter(|p| (2..=4).contains(&p.len()))
}

fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (mut a, mut b) = (numbers(a)?, numbers(b)?);
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    Some(a.cmp(&b))
}

fn read(feed: &Value, now: &str, page: &str) -> Result<Option<Offer>, String> {
    let r = feed.get("cachyos").filter(|v| v.is_object() || v.is_null()).ok_or("no releases in it")?;
    let best = {
        let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let said = r.get("notes").and_then(|n| n.get("tr").or_else(|| n.get("en"))).and_then(Value::as_array);
        let notes = said.into_iter().flatten().filter_map(Value::as_str).map(|l| l.chars().filter(|c| !c.is_control()).take(160).collect()).take(NOTES).collect();
        Offer { version: text("version"), url: text("url"), size: r.get("size").and_then(Value::as_u64).unwrap_or(0), sha256: text("sha256"), notes }
    };
    if compare(&best.version, now) != Some(Ordering::Greater) {
        return Ok(None);
    }
    let secure = page.starts_with("https://") || trying();
    let under = secure && best.url.strip_prefix(page).is_some_and(|rest| PLACES.iter().any(|p| rest.starts_with(p)) && !rest.contains(".."));
    let whole = (1..=MAX_SIZE).contains(&best.size) && best.sha256.len() == 64 && best.sha256.bytes().all(|b| b.is_ascii_hexdigit());
    if under && whole { Ok(Some(best)) } else { Err(format!("{} isn't a release of the project", best.url)) }
}

fn curl(url: &str, most: u64) -> Result<Command, String> {
    let mut cmd = Command::new(jobs::which("curl").ok_or(t!("curl bulunamadı: sudo pacman -S curl"))?);
    cmd.args(["-fsSL", "--retry", "2", "--connect-timeout", "20", "--max-filesize", &most.to_string()]);
    if !trying() {
        cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    cmd.arg(url);
    Ok(cmd)
}

fn look() {
    let Some(address) = feed() else { return };
    with(|n| n.stage = Stage::Looking);
    let got = curl(&address, 1024 * 1024).and_then(|cmd| jobs::run(cmd, &Progress::quiet(), Duration::from_secs(60)));
    let found = got.and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())).and_then(|v| read(&v, broken_off().as_deref().unwrap_or(env!("ADAREVA_VERSION")), &page()));
    with(|n| match found {
        Ok(Some(o)) => *n = Now { stage: Stage::Ready, offer: Some(o) },
        Ok(None) => *n = Now { stage: Stage::Latest, offer: None },
        Err(e) => {
            log(&format!("güncelleme: {e}"));
            n.stage = if n.offer.is_some() { Stage::Ready } else { Stage::Trouble(dil::word(NOT_ASKED).into()) };
        }
    });
}

fn result_file() -> PathBuf {
    media::data_dir().join("guncelleme.txt")
}

fn told_file() -> PathBuf {
    media::data_dir().join("guncelleme-soylendi.txt")
}

fn failed_file() -> PathBuf {
    media::data_dir().join("guncelleme-olmadi.txt")
}

fn half_file() -> PathBuf {
    media::data_dir().join("guncelleme-yarim.txt")
}

fn news_file(data: &Path) -> PathBuf {
    data.join("yenilikler-soylendi.txt")
}

fn untold(data: &Path) -> Option<String> {
    let now = env!("ADAREVA_VERSION");
    let was = std::fs::read_to_string(news_file(data)).ok()?.trim().to_string();
    if was == now || data.join("guncelleme-yarim.txt").exists() {
        return None;
    }
    if compare(&was, now) == Some(Ordering::Less) {
        return Some(was);
    }
    let _ = std::fs::write(news_file(data), now);
    None
}

pub fn news_json() -> Value {
    let now = env!("ADAREVA_VERSION");
    let all = untold(&media::data_dir()).map(|was| news::since(&was, now, dil::turkish(), compare)).unwrap_or_default();
    json!({"surum": now, "dil": dil::code(), "surumler": told(all)})
}

pub fn notes_json() -> Value {
    let now = env!("ADAREVA_VERSION");
    json!({"surum": now, "surumler": told(news::all(now, dil::turkish(), compare))})
}

fn told(all: Vec<news::News>) -> Vec<Value> {
    all.into_iter().map(|n| json!({"surum": n.version, "yeni": n.new, "duzelen": n.fixed})).collect()
}

pub fn news_told() {
    let _ = std::fs::write(news_file(&media::data_dir()), env!("ADAREVA_VERSION"));
}

fn installing() -> bool {
    Command::new("systemctl").args(["--user", "is-active", "--quiet", UNIT]).status().is_ok_and(|s| s.success())
}

fn broken_off() -> Option<String> {
    let from = std::fs::read_to_string(half_file()).ok()?.trim().to_string();
    (numbers(&from).is_some() && !installing()).then_some(from)
}

pub fn start() {
    if feed().is_none() {
        return;
    }
    let _ = std::thread::Builder::new().name("guncelle".into()).spawn(|| {
        let _ = std::fs::remove_file(result_file());
        std::thread::sleep(FIRST);
        if with(|n| !n.stage.busy()) {
            let _ = std::fs::remove_dir_all(home());
        }
        if broken_off().is_some() {
            let _ = std::fs::remove_file(told_file());
        }
        loop {
            if config::load().updates {
                look();
                tell();
            }
            std::thread::sleep(EVERY);
        }
    });
}

fn tell() {
    let Some(o) = with(|n| n.offer.clone()) else { return };
    let says = |file: PathBuf| std::fs::read_to_string(file).is_ok_and(|v| v.trim() == o.version);
    if says(told_file()) || says(failed_file()) {
        return;
    }
    let _ = std::fs::write(told_file(), &o.version);
    let title = t!("Adareva {} hazır", o.version);
    let body = if broken_off().is_some() {
        t!("Son güncelleme yarıda kalmış. Yeniden kurunca tamamlanır.").to_string()
    } else if o.notes.is_empty() { t!("Adareva Ayarları → Yedek ve durum sayfasından kurabilirsin.").to_string() } else { o.notes.iter().map(|n| format!("• {n}")).collect::<Vec<_>>().join("\n") };
    let _ = std::thread::Builder::new().name("guncelle-bildirim".into()).spawn(move || {
        if jobs::which("notify-send").is_none() {
            crate::notify("system-software-update", &title, &body);
            return;
        }
        let out = Command::new("notify-send").args(["-a", "Adareva", "-i", "system-software-update", "-A", &format!("kur={}", t!("Güncelle")), &title, &body]).stdin(Stdio::null()).output();
        if out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "kur") {
            let _ = install();
        }
    });
}

fn home() -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| media::home().join(".cache"));
    cache.join("adareva/guncelleme")
}

pub fn install() -> Result<(), String> {
    let offer = with(|n| {
        if n.stage.busy() {
            return Err(t!("Güncelleme zaten sürüyor").to_string());
        }
        let o = n.offer.clone().ok_or(t!("Yeni bir sürüm yok"))?;
        n.stage = Stage::Fetching(0.0);
        Ok(o)
    })?;
    put(move || Ok((fetch(&offer, &home())?, offer.sha256)));
    Ok(())
}

pub fn install_file(file: PathBuf) -> Result<(), String> {
    with(|n| {
        if n.stage.busy() {
            return Err(t!("Güncelleme zaten sürüyor").to_string());
        }
        n.stage = Stage::Opening;
        Ok(())
    })?;
    put(move || open(&file, &home()));
    Ok(())
}

fn put(ready: impl FnOnce() -> Result<(PathBuf, String), String> + Send + 'static) {
    let _ = std::thread::Builder::new().name("guncelle-kur".into()).spawn(move || match ready().and_then(|(dir, sum)| run_installer(&dir, &sum)) {
        Ok(()) => with(|n| n.stage = Stage::Installing),
        Err(e) => {
            log(&format!("güncelleme: {e}"));
            crate::notify("dialog-warning", t!("Adareva güncellenemedi"), &e);
            with(|n| n.stage = Stage::Trouble(e));
        }
    });
}

fn sum_of(packed: &Path) -> Result<String, String> {
    let mut sum = Command::new("sha256sum");
    sum.arg("--").arg(packed);
    let said = jobs::run(sum, &Progress::quiet(), Duration::from_secs(300))?;
    Ok(said.trim_start_matches('\\').split_whitespace().next().unwrap_or_default().to_ascii_lowercase())
}

fn unpack(packed: &Path, home: &Path) -> Result<PathBuf, String> {
    let into = home.join("paket");
    std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar");
    tar.arg("-xzf").arg(packed).arg("-C").arg(&into).args(["--strip-components=1", "--no-same-owner"]);
    jobs::run(tar, &Progress::quiet(), Duration::from_secs(300))?;
    Ok(into)
}

fn open(file: &Path, home: &Path) -> Result<(PathBuf, String), String> {
    let none = |_: String| t!("Bu dosyada Adareva'nın kurulumu yok").to_string();
    let size = std::fs::metadata(file).map_err(|e| none(e.to_string()))?.len();
    if size > MAX_SIZE {
        return Err(none(String::new()));
    }
    let _ = std::fs::remove_dir_all(home);
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let packed = home.join(PACKED);
    std::fs::copy(file, &packed).map_err(|e| e.to_string())?;
    let into = unpack(&packed, home).map_err(none)?;
    let there = ["kur.sh", "kok.sh"].iter().all(|f| into.join(f).is_file());
    let says = Command::new(into.join("bin/adareva-sensors")).arg("--version").stdin(Stdio::null()).output().map_err(|e| none(e.to_string()))?;
    let version = String::from_utf8_lossy(&says.stdout).trim().strip_prefix("adareva-sensors ").filter(|v| there && numbers(v).is_some()).ok_or_else(|| none(String::new()))?.to_string();
    if compare(&version, broken_off().as_deref().unwrap_or(env!("ADAREVA_VERSION"))) != Some(Ordering::Greater) {
        return Err(t!("Bu dosyadaki sürüm ({}) daha yeni değil", version));
    }
    log(&format!("güncelleme: {version}, from a file"));
    Ok((into, sum_of(&packed)?))
}

fn fetch(o: &Offer, home: &Path) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(home);
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let packed = home.join(PACKED);
    let mut cmd = curl(&o.url, o.size)?;
    cmd.arg("-o").arg(&packed);
    let arrived = || std::fs::metadata(&packed).map_or(0, |m| m.len());
    jobs::run_while(cmd, &Progress::quiet(), Duration::from_secs(3600), &mut || with(|n| n.stage = Stage::Fetching(arrived() as f64 / o.size as f64))).map_err(|e| {
        log(&format!("güncelleme: {e}"));
        dil::word(NOT_ASKED).to_string()
    })?;
    let right = sum_of(&packed)?.eq_ignore_ascii_case(&o.sha256);
    if arrived() != o.size || !right {
        let _ = std::fs::remove_dir_all(home);
        return Err(dil::word(NOT_OURS).into());
    }
    let into = unpack(&packed, home)?;
    if into.join("kur.sh").is_file() { Ok(into) } else { Err(dil::word(NOT_OURS).into()) }
}

pub fn as_root(args: &[String]) -> i32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    let [package, sum, rest @ ..] = args else { return 2 };
    if unsafe { geteuid() } != 0 {
        eprintln!("{}", t!("Bu iş yönetici olarak çalışır; kendin çalıştırma."));
        return 1;
    }
    let into = PathBuf::from(format!("/run/adareva-guncelleme-{}", std::process::id()));
    let done = unpack_for_root(Path::new(package), sum, &into).and_then(|_| {
        let status = Command::new("/usr/bin/bash").arg(into.join("kok.sh")).args(rest).stdin(Stdio::null()).status();
        status.map(|s| s.code().unwrap_or(1)).map_err(|e| e.to_string())
    });
    let _ = std::fs::remove_dir_all(&into);
    done.unwrap_or_else(|e| {
        eprintln!("{e}");
        1
    })
}

fn unpack_for_root(package: &Path, sum: &str, into: &Path) -> Result<(), String> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(package).and_then(|f| f.take(MAX_SIZE).read_to_end(&mut bytes));
    if read.is_err() || !anahtar::hex(&guests::sha256(&bytes)).eq_ignore_ascii_case(sum) {
        return Err(dil::word(NOT_OURS).into());
    }
    std::fs::DirBuilder::new().mode(0o700).create(into).map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar").args(["-xz", "--strip-components=1", "--no-same-owner", "-C"]).arg(into).stdin(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let fed = tar.stdin.take().is_some_and(|mut to| to.write_all(&bytes).is_ok());
    let done = tar.wait().is_ok_and(|s| s.success());
    if fed && done && into.join("kok.sh").is_file() { Ok(()) } else { Err(dil::word(NOT_OURS).into()) }
}

fn run_installer(dir: &Path, sum: &str) -> Result<(), String> {
    let _ = Command::new("systemctl").args(["--user", "reset-failed", UNIT]).output();
    let out = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", &format!("--unit={UNIT}"), &format!("--description={}", t!("Adareva: güncelleme")), "--service-type=exec", "--", "/usr/bin/bash"])
        .arg(dir.join("kur.sh"))
        .arg("--guncelle")
        .arg(dir.with_file_name(PACKED))
        .arg(sum)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| t!("Kurucu başlatılamadı: {}", e))?;
    if out.status.success() { Ok(()) } else { Err(t!("Kurucu başlatılamadı: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or(t!("bilinmeyen sebep")))) }
}

pub fn json() -> Value {
    let now = with(|n| n.clone());
    let gone = now.stage == Stage::Installing && !installing();
    if gone {
        let how = std::fs::read_to_string(result_file()).unwrap_or_default();
        let _ = std::fs::remove_file(result_file());
        let why = how.trim().strip_prefix("olmadı").map(str::trim).filter(|w| !w.is_empty()).unwrap_or(t!("Güncelleme tamamlanmadı. Ayrıntısı: ~/.local/share/adareva/guncelleme-gunluk.txt"));
        with(|n| n.stage = Stage::Trouble(why.to_string()));
        return json();
    }
    let c = config::load();
    let (stage, part, why) = match &now.stage {
        Stage::Unknown => ("bilinmiyor", 0.0, String::new()),
        Stage::Looking => ("bakiliyor", 0.0, String::new()),
        Stage::Latest => ("guncel", 0.0, String::new()),
        Stage::Ready => ("hazir", 0.0, String::new()),
        Stage::Opening => ("aciliyor", 0.0, String::new()),
        Stage::Fetching(p) => ("iniyor", *p, String::new()),
        Stage::Installing => ("kuruluyor", 0.0, String::new()),
        Stage::Trouble(w) => ("olmadi", 0.0, w.clone()),
    };
    json!({
        "var": feed().is_some(), "surum": env!("ADAREVA_VERSION"), "sayfa": page(), "oku": page_to_read(&page(), dil::turkish()),
        "durum": stage, "pay": part, "neden": why,
        "yeni": now.offer.map(|o| json!({"surum": o.version, "notlar": o.notes, "calismadi": std::fs::read_to_string(failed_file()).is_ok_and(|v| v.trim() == o.version)})),
        "kendisi": c.updates,
    })
}

pub fn ask(what: &str, file: Option<&str>) -> Result<(), String> {
    if feed().is_none() {
        return Err(t!("Bu kopyanın yayın sayfası yok").into());
    }
    match what {
        "bak" => {
            if !with(|n| n.stage == Stage::Looking || n.stage.busy()) {
                with(|n| n.stage = Stage::Looking);
                std::thread::spawn(look);
            }
            Ok(())
        }
        "kur" => install(),
        "dosya" => install_file(file.map(PathBuf::from).filter(|f| f.is_absolute()).ok_or(t!("Bilinmeyen iş"))?),
        _ => Err(t!("Bilinmeyen iş").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://example.org/app";

    #[test]
    fn the_news_are_told_until_the_window_is_closed() {
        let data = std::env::temp_dir().join(format!("adareva-news-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let now = env!("ADAREVA_VERSION");
        assert_eq!(untold(&data), None, "the installer hasn't written anything");
        std::fs::write(news_file(&data), "0.0\n").unwrap();
        assert_eq!(untold(&data).as_deref(), Some("0.0"));
        std::fs::write(data.join("guncelleme-yarim.txt"), "0.0\n").unwrap();
        assert_eq!(untold(&data), None);
        std::fs::remove_file(data.join("guncelleme-yarim.txt")).unwrap();
        assert_eq!(untold(&data).as_deref(), Some("0.0"), "nobody has looked yet");
        std::fs::write(news_file(&data), now).unwrap();
        assert_eq!(untold(&data), None, "closed");
        std::fs::write(news_file(&data), "99.0\n").unwrap();
        assert_eq!((untold(&data), std::fs::read_to_string(news_file(&data)).unwrap().as_str()), (None, now));
        std::fs::remove_dir_all(&data).unwrap();
    }

    fn release(version: &str) -> Value {
        json!({"version": version, "url": format!("{PAGE}/releases/download/v{version}/App.tar.gz"), "size": 1000, "sha256": "ab".repeat(32), "notes": {"en": ["Faster"], "tr": ["Daha hızlı", "satır\nsonu"]}})
    }

    fn find(release: Value, now: &str) -> Result<Option<String>, String> {
        read(&json!({"windows": null, "cachyos": release}), now, PAGE).map(|o| o.map(|o| o.version))
    }

    #[test]
    fn who_reads_no_turkish_gets_the_english_page() {
        assert_eq!(page_to_read(PAGE, true), PAGE);
        assert_eq!(page_to_read(PAGE, false), format!("{PAGE}/blob/main/README.en.md"));
        assert_eq!(page_to_read("", false), "");
    }

    #[test]
    fn only_a_newer_release_is_offered() {
        let some = |v: &str| Ok(Some(v.to_string()));
        assert_eq!(find(release("0.0.1"), "0.0"), some("0.0.1"));
        assert_eq!(find(release("0.1"), "0.0.9"), some("0.1"));
        for (there, now) in [("0.0", "0.0"), ("0.0.1", "0.0.1"), ("0.0.1", "0.0.2"), ("0.0", "0.0.0")] {
            assert_eq!(find(release(there), now), Ok(None), "{there} for {now}");
        }
        assert_eq!(find(Value::Null, "0.0"), Ok(None), "none yet");
        assert_eq!(find(release("new"), "0.0"), Ok(None), "no number");
        let o = read(&json!({"cachyos": release("9.0.0")}), "1.0.0", PAGE).unwrap().unwrap();
        assert_eq!(o.notes, ["Daha hızlı", "satırsonu"]);
    }

    #[test]
    fn a_release_from_elsewhere_is_refused() {
        let with = |k: &str, v: Value| {
            let mut r = release("9.0.0");
            r[k] = v;
            find(r, "1.0.0")
        };
        assert!(with("url", json!("https://example.org.evil.net/app/releases/download/a")).is_err());
        assert!(with("url", json!(format!("{PAGE}/releases/download/../../b"))).is_err());
        assert!(with("url", json!(format!("{PAGE}/raw/other/App.tar.gz"))).is_err());
        assert_eq!(with("url", json!(format!("{PAGE}/raw/indir/App.tar.gz"))), Ok(Some("9.0.0".into())));
        assert!(with("sha256", json!("abc")).is_err() && with("size", json!(0)).is_err());
        for other in [json!([]), json!({}), json!({"cachyos": []})] {
            assert!(read(&other, "1.0.0", PAGE).is_err(), "{other}");
        }
    }

    #[test]
    fn a_package_of_the_users_must_be_adareva_and_newer() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("adareva-dosyadan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pack = |name: &str, says: &str, parts: &[&str]| {
            let app = dir.join(name).join("App");
            std::fs::create_dir_all(app.join("bin")).unwrap();
            for p in parts {
                std::fs::write(app.join(p), "exit 0\n").unwrap();
            }
            std::fs::write(app.join("bin/adareva-sensors"), format!("#!/bin/sh\necho '{says}'\n")).unwrap();
            std::fs::set_permissions(app.join("bin/adareva-sensors"), std::fs::Permissions::from_mode(0o755)).unwrap();
            let file = dir.join(format!("{name}.tar.gz"));
            assert!(Command::new("tar").arg("-czf").arg(&file).arg("App").current_dir(dir.join(name)).status().unwrap().success());
            file
        };
        let home = dir.join("home");
        let whole = ["kur.sh", "kok.sh"];
        let (into, sum) = open(&pack("new", "adareva-sensors 99.0", &whole), &home).unwrap();
        assert!(into.join("kur.sh").is_file());
        assert_eq!(sum, sum_of(&home.join(PACKED)).unwrap());
        assert_eq!(sum.len(), 64);
        let none = t!("Bu dosyada Adareva'nın kurulumu yok");
        assert_eq!(open(&pack("same", &format!("adareva-sensors {}", env!("ADAREVA_VERSION")), &whole), &home), Err(t!("Bu dosyadaki sürüm ({}) daha yeni değil", env!("ADAREVA_VERSION"))));
        assert_eq!(open(&pack("other", "something 99.0", &whole), &home).unwrap_err(), none);
        assert_eq!(open(&pack("half", "adareva-sensors 99.0", &["kur.sh"]), &home).unwrap_err(), none);
        std::fs::write(dir.join("text.tar.gz"), "no package").unwrap();
        assert_eq!(open(&dir.join("text.tar.gz"), &home).unwrap_err(), none);
        assert_eq!(open(&dir.join("not there"), &home).unwrap_err(), none);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_very_package_is_unpacked() {
        let dir = std::env::temp_dir().join(format!("adareva-guncelle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("App-1")).unwrap();
        std::fs::write(dir.join("App-1/kur.sh"), "exit 0\n").unwrap();
        let tar = |args: &[&str]| Command::new("tar").args(args).current_dir(&dir).status().unwrap().success();
        assert!(tar(&["-czf", "a.tar.gz", "App-1"]));
        let bytes = std::fs::metadata(dir.join("a.tar.gz")).unwrap().len();
        let sum = String::from_utf8(Command::new("sha256sum").arg(dir.join("a.tar.gz")).output().unwrap().stdout).unwrap()[..64].to_string();
        let o = Offer { version: "9.0.0".into(), url: format!("file://{}", dir.join("a.tar.gz").display()), size: bytes, sha256: sum, notes: vec![] };
        unsafe { std::env::set_var("ADAREVA_FEED", "file:///yok") };
        let home = dir.join("ev");
        assert!(fetch(&o, &home).unwrap().join("kur.sh").is_file());
        assert_eq!(fetch(&Offer { sha256: "0".repeat(64), ..o.clone() }, &home), Err(NOT_OURS.into()));
        assert!(!home.exists(), "what isn't the project's doesn't stay");
        std::fs::write(dir.join("App-1/kok.sh"), "exit 0\n").unwrap();
        assert!(tar(&["-czf", "b.tar.gz", "App-1"]));
        let sum = anahtar::hex(&guests::sha256(&std::fs::read(dir.join("b.tar.gz")).unwrap()));
        let root = dir.join("kok");
        assert_eq!(unpack_for_root(&dir.join("a.tar.gz"), &sum, &root), Err(NOT_OURS.into()));
        assert_eq!(unpack_for_root(&dir.join("yok.tar.gz"), &sum, &root), Err(NOT_OURS.into()));
        assert!(!root.exists() && unpack_for_root(&dir.join("b.tar.gz"), &sum, &root).is_ok());
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&root).unwrap().permissions()) & 0o777, 0o700);
        assert!(root.join("kok.sh").is_file() && unpack_for_root(&dir.join("b.tar.gz"), &sum, &root).is_err());
        unsafe { std::env::remove_var("ADAREVA_FEED") };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
