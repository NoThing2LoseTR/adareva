use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::isler::{folder_size, restart_waits, snapper_configs};
use super::kisi::{self, APPS, BROWSERS};
use super::{depo, karantina, size, some_of, virus};
use crate::t;
use crate::jobs::which;

#[derive(Clone, Debug, PartialEq)]
pub enum Now {
    Says(String),
    Already(String),
    Absent,
}
use Now::{Absent, Already, Says};

#[derive(Default)]
struct Store {
    now: BTreeMap<&'static str, Now>,
    more: BTreeMap<&'static str, String>,
    at: BTreeMap<&'static str, Instant>,
    asking: Vec<&'static str>,
    updates: Option<usize>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    f(STORE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Store::default))
}

type Answers = Vec<(&'static str, Now)>;
type Question = (&'static str, u64, bool, fn() -> Answers);

static QUESTIONS: [Question; 14] = [
    ("guncelle", 900, false, updates),
    ("paket", 60, false, package_cache),
    ("aur", 120, true, aur),
    ("gunluk", 120, true, logs),
    ("onbellek", 60, true, caches),
    ("kucuk", 120, true, thumbnails),
    ("flatpak", 600, true, flatpak),
    ("anlik", 600, true, snapshots),
    ("sahipsiz", 120, true, orphans),
    ("cop", 10, true, trash),
    ("ayar", 5, true, settings),
    ("fare", 5, true, mouse),
    ("sorun", 10, true, trouble),
    ("virus", 10, true, scanner),
];

const WAITED_FOR: [(&str, &str); 6] = [("guncelle", "guncelle"), ("paket", "paket"), ("aur", "aur"), ("gunluk", "gunluk"), ("tarayici", "onbellek"), ("sahipsiz", "sahipsiz")];

pub fn look(all: bool) {
    for (name, good, window, ask) in QUESTIONS {
        let start = with(|s| {
            let fresh = s.at.get(name).is_some_and(|t| t.elapsed() < Duration::from_secs(good));
            if (window && !all) || fresh || s.asking.contains(&name) {
                return false;
            }
            s.asking.push(name);
            true
        });
        if !start {
            continue;
        }
        let spawned = std::thread::Builder::new().name(format!("bakim-{name}")).spawn(move || {
            let answers = ask();
            with(|s| {
                s.asking.retain(|a| *a != name);
                s.at.insert(name, Instant::now());
                for (job, now) in answers {
                    s.now.insert(job, now);
                }
            });
        });
        if spawned.is_err() {
            with(|s| s.asking.retain(|a| *a != name));
        }
    }
}

pub fn forget() {
    with(|s| s.at.clear());
}

pub fn of(job: &str) -> Option<Now> {
    with(|s| s.now.get(job).cloned())
}

pub fn looking(job: &str) -> bool {
    let Some((_, question)) = WAITED_FOR.iter().find(|(j, _)| *j == job) else { return false };
    with(|s| !s.now.contains_key(job) && s.asking.iter().any(|a| a == question))
}

pub fn more(job: &str) -> Option<String> {
    with(|s| s.more.get(job).cloned())
}

pub fn update_count() -> Option<usize> {
    with(|s| s.updates)
}

fn said(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn names(job: &'static str, all: &[String], what: &str) {
    with(|s| {
        if all.is_empty() {
            s.more.remove(job);
        } else {
            s.more.insert(job, some_of(all, 12, what));
        }
    });
}

fn updates() -> Answers {
    if which("checkupdates").is_none() {
        return vec![("guncelle", Says(t!("Kaç tane olduğu öğrenilemedi").into()))];
    }
    let out = Command::new("timeout").args(["90", "checkupdates"]).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).output();
    let Ok(out) = out else { return Vec::new() };
    let list: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.contains(" -> ")).filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect();
    let known = out.status.success() || out.status.code() == Some(2);
    names("guncelle", &list, t!("paket"));
    with(|s| s.updates = known.then_some(list.len()));
    vec![("guncelle", match (known, list.len()) {
        (false, _) => Says(t!("Kaç tane olduğu öğrenilemedi").into()),
        (_, 0) => Says(t!("Sistem güncel").into()),
        (_, n) => Says(t!("{} paket", n)),
    })]
}

fn package_cache() -> Answers {
    vec![("paket", Says(size(folder_size(Path::new("/var/cache/pacman/pkg")))))]
}

fn aur() -> Answers {
    let builds = kisi::aur_builds();
    let bytes: u64 = builds.iter().map(|d| folder_size(d)).sum();
    vec![("aur", if which("paru").or_else(|| which("yay")).is_none() && builds.is_empty() { Absent } else { Says(size(bytes)) })]
}

fn logs() -> Answers {
    vec![("gunluk", Says(size(folder_size(Path::new("/var/log/journal")) + folder_size(Path::new("/var/lib/systemd/coredump")))))]
}

fn caches() -> Answers {
    let ran = kisi::running();
    let (browsers, apps) = kisi::cache_sizes();
    let words = |bytes: u64, open: Vec<&str>| Says(if open.is_empty() { size(bytes) } else { t!("{}; açık, atlanır: {}", size(bytes), open.join(", ")) });
    vec![("tarayici", words(browsers, kisi::open_ones(&BROWSERS, &ran))), ("uygulama", words(apps, kisi::open_ones(&APPS, &ran)))]
}

fn thumbnails() -> Answers {
    vec![("kucuk", Says(size(folder_size(&kisi::thumbnail_dir()))))]
}

fn flatpak() -> Answers {
    let there = which("flatpak").is_some() && said("flatpak", &["list", "--app", "--columns=application"]).is_some_and(|t| !t.trim().is_empty());
    let runtimes = there || which("flatpak").is_some() && said("flatpak", &["list", "--runtime", "--columns=application"]).is_some_and(|t| !t.trim().is_empty());
    vec![("flatpak", if there { Says(t!("Kurulu").into()) } else { Absent }), ("flatpak-artik", if runtimes { Says(String::new()) } else { Absent })]
}

fn scanner() -> Answers {
    let scan = match (virus::there(), which("pacman").is_some()) {
        (true, _) => Says(String::new()),
        (false, true) => Says(t!("Seçince ClamAV kurulur").into()),
        _ => Absent,
    };
    let held = karantina::names(&crate::media::home());
    names("karantina-geri", &held, t!("dosya"));
    let shelf = if held.is_empty() { Absent } else { Says(t!("{} dosya", held.len())) };
    let aur = if which("pacman").is_some() { Says(String::new()) } else { Absent };
    vec![("virus", scan.clone()), ("virus-tam", scan), ("aur-denetim", aur), ("karantina-geri", shelf.clone()), ("karantina-sil", shelf)]
}

fn snapshots() -> Answers {
    let there = which("snapper").is_some() && !snapper_configs(Path::new("/etc/snapper/configs")).is_empty();
    vec![("anlik", if there { Says(String::new()) } else { Absent })]
}

fn orphans() -> Answers {
    let list: Vec<String> = said("pacman", &["-Qdtq"]).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(str::to_string).collect();
    names("sahipsiz", &list, t!("paket"));
    vec![("sahipsiz", if list.is_empty() { Already(t!("Yok").into()) } else { Says(t!("{} paket", list.len())) })]
}

fn trash() -> Answers {
    let (n, bytes) = kisi::trash_now();
    vec![("cop", if n == 0 { Already(t!("Boş").into()) } else { Says(t!("{} öğe, {}", n, size(bytes))) })]
}

fn enabled(unit: &str) -> Option<bool> {
    let t = said("systemctl", &["is-enabled", unit])?;
    match t.trim() {
        "" | "not-found" => None,
        s => Some(s == "enabled"),
    }
}

fn already(how: &str) -> Now {
    Already(t!("Zaten böyle: {}", how))
}

fn settings() -> Answers {
    let timer = |unit: &str| match enabled(unit) {
        None => Absent,
        Some(true) => already(t!("Açık")),
        Some(false) => Says(t!("Kapalı").into()),
    };
    let profile = which("powerprofilesctl").and_then(|_| said("powerprofilesctl", &["get"])).map(|t| t.trim().to_string()).unwrap_or_default();
    let power = match profile.as_str() {
        "" => Absent,
        "performance" => already(t!("Performans")),
        "balanced" => Says(t!("Dengeli").into()),
        "power-saver" => Says(t!("Güç tasarrufu").into()),
        other => Says(other.into()),
    };
    vec![("guc", power), ("haftalik-trim", timer("fstrim.timer")), ("haftalik-paket", timer("paccache.timer"))]
}

fn mouse() -> Answers {
    let mice = kisi::mice();
    vec![("fare", if mice.is_empty() { Absent } else if mice.iter().all(|(.., flat)| *flat) { already(t!("Kapalı")) } else { Says(t!("Açık").into()) })]
}

fn trouble() -> Answers {
    let locked = Path::new("/var/lib/pacman/db.lck").exists();
    let packages = depo::look();
    let btrfs = said("findmnt", &super::isler::FIND_BTRFS).is_some_and(|m| !super::isler::btrfs_mounts(&m).is_empty());
    vec![
        ("kilit", if locked { Says(t!("Kilit var").into()) } else { Already(t!("Kilit yok").into()) }),
        ("depo", if packages.any() { Says(if packages.sure() { packages.words() } else { String::new() }) } else { Already(t!("Sağlam").into()) }),
        ("yansi", if which("cachyos-rate-mirrors").is_none() { Absent } else { Says(String::new()) }),
        ("yazici", if which("cancel").is_some() { Says(String::new()) } else { Absent }),
        ("btrfs", if btrfs { Says(String::new()) } else { Absent }),
    ]
}

pub fn rows() -> Vec<(&'static str, String, bool)> {
    let mut out = Vec::new();
    if let Some((free, all)) = super::isci::free_room(Path::new("/")) {
        out.push((t!("CachyOS diski"), t!("{} boş", size(free)), free < all / 10));
    }
    out.push((t!("Güncellemeler"), match update_count() {
        None => "…".into(),
        Some(0) => t!("Yok").into(),
        Some(n) => t!("{} paket", n),
    }, false));
    if restart_waits() {
        out.push((t!("Yeniden başlatma"), t!("Gerekiyor").into(), true));
    } else if let Some(Says(s)) = of("depo").filter(|a| *a != Says(String::new())) {
        out.push((t!("Paket depoları"), s, true));
    } else if let Some(Says(s)) = of("paket") {
        out.push((t!("Paket önbelleği"), s, false));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{JOBS, job_of};
    use super::*;

    #[test]
    fn what_is_asked_belongs_to_a_job() {
        for (job, question) in WAITED_FOR {
            assert!(job_of(job).is_some() && QUESTIONS.iter().any(|q| q.0 == question), "{job}");
        }
        let mut seen = Vec::new();
        for q in [package_cache, trash, thumbnails] {
            for (job, _) in q() {
                assert!(JOBS.iter().any(|j| j.id == job), "{job}");
                seen.push(job);
            }
        }
        assert_eq!(seen, ["paket", "cop", "kucuk"]);
    }

    #[test]
    fn an_answer_is_kept_until_it_is_old() {
        assert!(!looking("trim"), "nothing is asked for it");
        with(|s| {
            s.now.insert("guc", Already("Performans".into()));
            s.at.insert("guc", Instant::now());
        });
        assert_eq!(of("guc"), Some(Already("Performans".into())));
        names("sahipsiz", &["a", "b"].map(String::from), "paket");
        assert_eq!(more("sahipsiz").as_deref(), Some("a ve b"));
        names("sahipsiz", &[], "paket");
        assert_eq!(more("sahipsiz"), None);
        forget();
        assert_eq!(of("guc"), Some(Already("Performans".into())), "the old words stay until there are new ones");
    }
}
