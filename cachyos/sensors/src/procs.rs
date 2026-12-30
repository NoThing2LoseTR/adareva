use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime};

use serde_json::{Value, json};

use crate::dil;

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn getuid() -> u32;
    fn sysconf(name: i32) -> i64;
}

const SC_CLK_TCK: i32 = 2;
const SC_PAGESIZE: i32 = 30;
const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

const MOST: usize = 14;

const KEPT: [&str; 26] = [
    "plasmashell", "kwin_wayland", "kwin_x11", "kwin_wayland_wrapper", "ksmserver", "startplasma-wayland", "startplasma-x11", "plasma_session",
    "systemd", "dbus-daemon", "dbus-broker", "dbus-broker-launch", "pipewire", "pipewire-pulse", "wireplumber", "xwayland", "kded6", "kactivitymanagerd",
    "polkit-kde-authentication-agent-1", "org_kde_powerdevil", "xdg-desktop-portal", "xdg-desktop-portal-kde", "kglobalacceld", "adareva-sensors", "sddm-helper", "plasmalogin",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: i32,
    pub exe: String,
    pub shown: Option<String>,
    pub ticks: u64,
    pub rss: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub name: String,
    pub parent: i32,
    pub kernel: bool,
    pub ticks: u64,
    pub start: u64,
    pub rss: u64,
}

pub fn parse_stat(stat: &str) -> Option<Stat> {
    const PF_KTHREAD: u64 = 0x0020_0000;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_string();
    let mut rest = [""; 22];
    for (at, v) in rest.iter_mut().zip(stat.get(close + 2..)?.split_ascii_whitespace()) {
        *at = v;
    }
    let field = |n: usize| rest[n - 3].parse::<u64>().ok();
    Some(Stat { name, parent: rest[1].parse().ok()?, kernel: field(9)? & PF_KTHREAD != 0, ticks: field(14)? + field(15)?, start: field(22)?, rss: field(24).unwrap_or(0) * page() })
}

fn page() -> u64 {
    static PAGE: OnceLock<u64> = OnceLock::new();
    *PAGE.get_or_init(|| (unsafe { sysconf(SC_PAGESIZE) }).max(4096) as u64)
}

pub fn me() -> u32 {
    unsafe { getuid() }
}

pub fn ticks_per_second() -> f64 {
    (unsafe { sysconf(SC_CLK_TCK) }).max(1) as f64
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub exe: String,
    pub shown: Option<String>,
}

fn runs_others(program: &str) -> bool {
    program.starts_with("python") || ["bash", "sh", "dash", "zsh", "perl", "ruby", "node"].contains(&program)
}

fn last_part(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn steam_folder(path: &str) -> Option<&str> {
    let mut parts = path.split(['/', '\\']).peekable();
    let mut before = "";
    while let Some(p) = parts.next() {
        if p.eq_ignore_ascii_case("common") && (before.eq_ignore_ascii_case("steamapps") || before.eq_ignore_ascii_case("s:")) {
            let folder = parts.next()?;
            return parts.peek().is_some().then_some(folder);
        }
        before = p;
    }
    None
}

fn windows_program(path: &str) -> Who {
    let file = last_part(path);
    let low = path.to_lowercase();
    if low.contains(":\\windows\\") || !low.contains(['\\', '/']) {
        return Who { exe: file.to_string(), shown: Some("Wine".into()) };
    }
    let stem = file.get(..file.len().saturating_sub(4)).unwrap_or(file);
    let stem = ["-Win64-Shipping", "-WinGDK-Shipping", "-Win32-Shipping"].iter().find_map(|s| stem.strip_suffix(s)).unwrap_or(stem);
    Who { exe: file.to_string(), shown: Some(steam_folder(path).unwrap_or(stem).to_string()) }
}

pub fn who(dir: &Path, name: &str) -> Who {
    let path = std::fs::read_link(dir.join("exe")).ok().map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_string());
    let words = || {
        let line = std::fs::read(dir.join("cmdline")).unwrap_or_default();
        line.split(|b| *b == 0).map(|w| String::from_utf8_lossy(w).into_owned()).collect::<Vec<_>>()
    };
    named(path.as_deref(), name, words)
}

fn named(path: Option<&str>, name: &str, words: impl Fn() -> Vec<String>) -> Who {
    let plain = |exe: &str| Who { exe: exe.to_string(), shown: None };
    let whole = |words: &[String]| words.iter().map(|w| last_part(w)).find(|w| w.starts_with(name) && !w.contains(' ')).unwrap_or(name).to_string();
    let Some(path) = path else { return plain(&whole(words().get(..1).unwrap_or(&[]))) };
    let file = last_part(path);
    if file.starts_with("wine") {
        let program = words().into_iter().take(3).find(|w| w.to_lowercase().ends_with(".exe"));
        return program.map_or(Who { exe: file.to_string(), shown: Some("Wine".into()) }, |p| windows_program(&p));
    }
    if file.starts_with("qml") && words().iter().any(|w| w.contains("/org.adareva.island/")) {
        return plain("adareva-sensors");
    }
    if runs_others(file) && !file.starts_with(name) {
        return plain(&whole(words().get(1..).unwrap_or(&[])));
    }
    let shown = match steam_folder(path) {
        Some(f) if !f.starts_with("Proton") && !f.starts_with("SteamLinuxRuntime") => Some(f),
        Some(_) => Some("Steam"),
        None => path.contains("/ubuntu12_").then_some("Steam"),
    };
    Who { exe: file.to_string(), shown: shown.map(str::to_string) }
}

pub fn read(proc_dir: &Path, uid: u32) -> Vec<Proc> {
    use std::os::unix::fs::MetadataExt;
    let mut out = Vec::new();
    let Ok(all) = std::fs::read_dir(proc_dir) else { return out };
    for e in all.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        let dir = e.path();
        if std::fs::metadata(&dir).map(|m| m.uid()).ok() != Some(uid) {
            continue;
        }
        let Some(s) = std::fs::read_to_string(dir.join("stat")).ok().as_deref().and_then(parse_stat) else { continue };
        let Who { exe, shown } = who(&dir, &s.name);
        out.push(Proc { pid, exe, shown, ticks: s.ticks, rss: s.rss });
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    pub icon: String,
}

fn desktop_dirs() -> Vec<PathBuf> {
    let home = crate::media::home();
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let mut dirs = vec![data_home.join("applications"), home.join(".local/share/flatpak/exports/share/applications")];
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(system.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("applications")));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    Own,
    Starts,
    Borrows,
}

pub fn parse_desktop(id: &str, text: &str) -> Option<(Vec<(Sure, String)>, App)> {
    let mut in_entry = false;
    let (mut name, mut name_tr, mut icon, mut exec, mut class, mut hidden) = (None, None, None, None, None, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "Name[tr]" => name_tr = Some(v.trim().to_string()),
            "Icon" => icon = Some(v.trim().to_string()),
            "Exec" => exec = Some(v.trim().to_string()),
            "StartupWMClass" => class = Some(v.trim().to_lowercase()),
            "NoDisplay" | "Hidden" if v.trim() == "true" => hidden = true,
            "Type" if v.trim() != "Application" => return None,
            _ => {}
        }
    }
    let name = name_tr.filter(|_| dil::turkish()).or(name)?;
    let mut keys = Vec::new();
    if let Some(exec) = exec {
        let mut words = exec.split_whitespace().filter(|w| !w.contains('=') && *w != "env");
        if let Some(first) = words.next() {
            let first = first.trim_matches('"');
            let base = Path::new(first).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if base == "flatpak" {
                if let Some(app) = exec.split_whitespace().rev().find(|w| w.contains('.') && !w.starts_with('-') && !w.starts_with('@')) {
                    keys.push((Sure::Starts, app.to_lowercase()));
                }
            } else if !base.is_empty() {
                let mut rest = exec.split_whitespace().skip_while(|w| w.trim_matches('"') != first).skip(1);
                let sure = if rest.all(|w| w.starts_with('%') || (w.starts_with('-') && !w.starts_with("--app"))) { Sure::Starts } else { Sure::Borrows };
                keys.push((sure, base));
            }
        }
    }
    keys.extend(class.map(|c| (Sure::Own, c)));
    let id = id.trim_end_matches(".desktop").to_lowercase();
    keys.extend(id.rsplit('.').next().filter(|last| *last != "qml").map(|last| (Sure::Own, last.to_string())));
    keys.push((Sure::Own, id));
    let icon = icon.unwrap_or_else(|| "application-x-executable".into());
    if hidden && keys.is_empty() {
        return None;
    }
    Some((keys, App { name, icon }))
}

pub type Apps = HashMap<String, App>;

pub fn apps() -> Arc<Apps> {
    struct Kept {
        looked: Instant,
        turkish: bool,
        dirs: Vec<Option<SystemTime>>,
        apps: Arc<Apps>,
    }
    static CACHE: Mutex<Option<Kept>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let turkish = dil::turkish();
    if let Some(k) = cache.as_ref().filter(|k| k.turkish == turkish && k.looked.elapsed().as_secs() < 300) {
        return k.apps.clone();
    }
    let dirs = desktop_dirs();
    let changed: Vec<_> = dirs.iter().map(|d| std::fs::metadata(d).and_then(|m| m.modified()).ok()).collect();
    if let Some(k) = cache.as_mut().filter(|k| k.turkish == turkish && k.dirs == changed) {
        k.looked = Instant::now();
        return k.apps.clone();
    }
    let mut found: HashMap<String, (Sure, App)> = HashMap::new();
    for dir in &dirs {
        let Ok(all) = std::fs::read_dir(dir) else { continue };
        for e in all.flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".desktop") {
                continue;
            }
            if let Some((keys, app)) = std::fs::read_to_string(e.path()).ok().and_then(|t| parse_desktop(&id, &t)) {
                take(&mut found, keys, &app);
            }
        }
    }
    let apps: Arc<Apps> = Arc::new(found.into_iter().map(|(k, (_, app))| (k, app)).collect());
    *cache = Some(Kept { looked: Instant::now(), turkish, dirs: changed, apps: apps.clone() });
    apps
}

fn take(found: &mut HashMap<String, (Sure, App)>, keys: Vec<(Sure, String)>, app: &App) {
    for (sure, k) in keys {
        if found.get(&k).is_none_or(|(was, _)| sure < *was) {
            found.insert(k, (sure, app.clone()));
        }
    }
}

fn app_for<'a>(exe: &str, apps: &'a Apps) -> Option<&'a App> {
    let e = exe.to_lowercase();
    let trimmed = ["-bin", "-wrapped", ".bin", "-stable", "-real"].iter().find_map(|s| e.strip_suffix(s)).unwrap_or(&e);
    apps.get(&e).or_else(|| apps.get(trimmed))
}

pub fn app_of(exe: &str, shown: Option<&str>, apps: &Apps) -> App {
    let plain = |name: &str, icon: &str| App { name: name.into(), icon: icon.into() };
    if exe == "adareva-sensors" {
        return plain("Adareva", "adareva");
    }
    app_for(exe, apps).or_else(|| app_for(shown?, apps)).cloned().unwrap_or_else(|| plain(shown.unwrap_or(exe), "application-x-executable"))
}

static LAST: Mutex<Option<(Instant, HashMap<i32, u64>)>> = Mutex::new(None);

pub fn list_json() -> Value {
    let procs = read(Path::new("/proc"), unsafe { getuid() });
    let now = Instant::now();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let before = last.take();
    *last = Some((now, procs.iter().map(|p| (p.pid, p.ticks)).collect()));
    drop(last);
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    let secs = before.as_ref().map(|(at, _)| now.duration_since(*at).as_secs_f64()).filter(|s| *s > 0.2);
    let apps = apps();
    struct Group {
        name: String,
        icon: String,
        cpu: f64,
        rss: u64,
        pids: Vec<i32>,
        kept: bool,
    }
    let mut groups: Vec<Group> = Vec::new();
    for p in &procs {
        let cpu = match (secs, before.as_ref().and_then(|(_, m)| m.get(&p.pid))) {
            (Some(s), Some(t0)) => (p.ticks.saturating_sub(*t0) as f64 / ticks_per_second() / s / cores * 100.0).max(0.0),
            _ => 0.0,
        };
        let App { name, icon } = app_of(&p.exe, p.shown.as_deref(), &apps);
        let kept = KEPT.contains(&p.exe.to_lowercase().as_str());
        match groups.iter_mut().find(|g| g.name == name) {
            Some(g) => {
                g.cpu += cpu;
                g.rss += p.rss;
                g.pids.push(p.pid);
                g.kept |= kept;
            }
            None => groups.push(Group { name, icon, cpu, rss: p.rss, pids: vec![p.pid], kept }),
        }
    }
    groups.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal).then(b.rss.cmp(&a.rss)));
    let list: Vec<Value> = groups
        .iter()
        .filter(|g| g.rss > 0)
        .take(MOST)
        .map(|g| json!({"ad": g.name, "simge": g.icon, "cpu": (g.cpu * 10.0).round() / 10.0, "bellek": g.rss, "pidler": g.pids, "korumali": g.kept}))
        .collect();
    json!({"uygulamalar": list, "ilk": secs.is_none()})
}

pub fn end(pids: &[i32], force: bool) -> usize {
    let uid = unsafe { getuid() };
    let kept: Vec<i32> = read(Path::new("/proc"), uid).iter().filter(|p| KEPT.contains(&p.exe.to_lowercase().as_str())).map(|p| p.pid).collect();
    let mut sent = 0;
    for &pid in pids {
        if pid <= 1 || kept.contains(&pid) || pid == std::process::id() as i32 {
            continue;
        }
        if unsafe { kill(pid, if force { SIGKILL } else { SIGTERM }) } == 0 {
            sent += 1;
        }
    }
    sent
}

pub fn alive(pids: &[i32]) -> usize {
    pids.iter().filter(|p| Path::new(&format!("/proc/{p}")).exists()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stat_line_gives_the_name_and_ticks_even_with_odd_names() {
        let stat = "1234 (Web Content (x)) S 7 1234 1234 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 30 0 100 1000 200 18446744073709551615 1 1";
        assert_eq!(parse_stat(stat), Some(Stat { name: "Web Content (x)".into(), parent: 7, kernel: false, ticks: 300, start: 100, rss: 200 * page() }));
        let kernel = "61 (kworker/3:1-events) I 2 0 0 0 -1 69238880 0 0 0 0 0 42 0 0 20 0 1 0 24 0 0 18446744073709551615 0 0";
        assert!(parse_stat(kernel).is_some_and(|s| s.kernel && s.ticks == 42 && s.rss == 0));
        assert_eq!(parse_stat("garbage"), None);
    }

    #[test]
    fn desktop_files_name_their_programs() {
        let zen = "[Desktop Entry]\nType=Application\nName=Zen Browser\nName[tr]=Zen Tarayıcı\nExec=/opt/zen-browser-bin/zen-bin %u\nIcon=zen-browser\nStartupWMClass=zen\n[Desktop Action new]\nName=New\n";
        let (keys, app) = parse_desktop("zen.desktop", zen).unwrap();
        assert_eq!(app, App { name: "Zen Tarayıcı".into(), icon: "zen-browser".into() });
        assert!(keys.contains(&(Sure::Starts, "zen-bin".to_string())) && keys.contains(&(Sure::Own, "zen".to_string())));
        let flat = "[Desktop Entry]\nType=Application\nName=Discord\nExec=/usr/bin/flatpak run --branch=stable --command=com.discordapp.Discord com.discordapp.Discord\nIcon=com.discordapp.Discord\n";
        let (keys, _) = parse_desktop("com.discordapp.Discord.desktop", flat).unwrap();
        assert!(keys.contains(&(Sure::Own, "com.discordapp.discord".to_string())) && keys.contains(&(Sure::Own, "discord".to_string())));
        assert_eq!(parse_desktop("x.desktop", "[Desktop Entry]\nType=Link\nName=X\n"), None);
    }

    #[test]
    fn programs_find_their_apps_by_their_file_names() {
        let mut map = HashMap::new();
        map.insert("zen".to_string(), App { name: "Zen".into(), icon: "zen".into() });
        assert_eq!(app_for("zen-bin", &map).map(|a| a.name.as_str()), Some("Zen"));
        assert_eq!(app_for("ZEN", &map).map(|a| a.name.as_str()), Some("Zen"));
        assert_eq!(app_for("steam", &map), None);
    }

    #[test]
    fn a_game_made_for_steam_is_not_steams_name() {
        let file = |name: &str, exec: &str| format!("[Desktop Entry]\nType=Application\nName={name}\nIcon={name}\nExec={exec}\n");
        let mut found = HashMap::new();
        for (id, text) in [("Squad.desktop", file("Squad", "steam steam://rungameid/393380")), ("mail.desktop", file("Mail", "/usr/bin/chromium --app-id=abc")), ("steam.desktop", file("Steam", "/usr/bin/steam-runtime %U")), ("chromium-browser.desktop", file("Chromium", "/usr/bin/chromium %U"))] {
            let (keys, app) = parse_desktop(id, &text).unwrap();
            take(&mut found, keys, &app);
        }
        let apps: Apps = found.into_iter().map(|(k, (_, a))| (k, a)).collect();
        assert_eq!((apps["steam"].name.as_str(), apps["chromium"].name.as_str(), apps["squad"].name.as_str()), ("Steam", "Chromium", "Squad"));
        assert_eq!(app_of("SquadGame.exe", Some("Squad"), &apps), apps["squad"]);
        assert_eq!(app_of("steamwebhelper", Some("Steam"), &apps).icon, "Steam");
        assert_eq!(app_of("clamd", None, &apps), App { name: "clamd".into(), icon: "application-x-executable".into() });
        assert_eq!(app_of("adareva-sensors", None, &apps).name, "Adareva");
        let run = |file: &str| named(Some("/usr/lib/qt6/bin/qml"), "qml", || vec!["qml6".into(), file.into()]).exe;
        assert_eq!((run("/home/a/.local/share/plasma/plasmoids/org.adareva.island/contents/ui/pencere/AdarevaBakim.qml"), run("/home/a/game.qml")), ("adareva-sensors".into(), "qml".into()));
        assert!(parse_desktop("adareva.film.qml.desktop", "[Desktop Entry]\nName=Video\nExec=adareva-sensors --ada x\n").unwrap().0.iter().all(|(_, k)| k != "qml"));
    }

    #[test]
    fn a_process_is_called_by_what_it_really_is() {
        let of = |path: Option<&str>, name: &str, words: &[&str]| {
            let w = named(path, name, || words.iter().map(|w| w.to_string()).collect());
            (w.exe, w.shown)
        };
        let some = |s: &str| Some(s.to_string());
        let wine = Some("/home/a/.local/share/Steam/steamapps/common/Proton 10.0/files/bin/wine64-preloader");
        assert_eq!(of(wine, "SquadGame-Win64", &["S:\\common\\Squad\\SquadGame\\Binaries\\Win64\\SquadGame-Win64-Shipping.exe", "-x"]), ("SquadGame-Win64-Shipping.exe".into(), some("Squad")));
        assert_eq!(of(wine, "bg3.exe", &["Z:\\mnt\\oyun\\steamapps\\common\\Baldurs Gate 3\\bin\\bg3.exe"]).1, some("Baldurs Gate 3"));
        assert_eq!(of(Some("/usr/bin/wine-preloader"), "Oyun.exe", &["C:\\Oyunlar\\Oyun.exe"]), ("Oyun.exe".into(), some("Oyun")));
        assert_eq!(of(wine, "services.exe", &["C:\\windows\\system32\\services.exe"]).1, some("Wine"));
        assert_eq!(of(Some("/usr/bin/wineserver"), "wineserver", &["/usr/bin/wineserver"]).1, some("Wine"));
        assert_eq!(of(Some("/mnt/o/steamapps/common/Counter-Strike Global Offensive/game/bin/linuxsteamrt64/cs2"), "cs2", &[]), ("cs2".into(), some("Counter-Strike Global Offensive")));
        assert_eq!(of(Some("/home/a/.local/share/Steam/ubuntu12_64/steamwebhelper"), "steamwebhelper", &[]).1, some("Steam"));
        assert_eq!(of(Some("/home/a/.local/share/Steam/steamapps/common/SteamLinuxRuntime_sniper/pressure-vessel/bin/pv-adverb"), "pv-adverb", &[]).1, some("Steam"));
        assert_eq!(of(Some("/usr/bin/bash"), "arch-update", &["/bin/bash", "/usr/bin/arch-update", "--tray"]).0, "arch-update");
        assert_eq!(of(Some("/usr/bin/python3.13"), "a-very-long-scr", &["python3", "-I", "/opt/a-very-long-script"]).0, "a-very-long-script");
        assert_eq!(of(Some("/usr/bin/python3.13"), "python3", &["python3", "a.py"]).0, "python3.13");
        assert_eq!(of(Some("/usr/bin/bash"), "bash", &["-bash"]).0, "bash");
        assert_eq!(of(None, "systemd-journal", &["/usr/lib/systemd/systemd-journald"]).0, "systemd-journald");
        assert_eq!(of(None, "sshd-session", &["sshd-session: ali [priv]"]).0, "sshd-session");
        assert_eq!(of(None, "clamd", &[]).0, "clamd");
        assert_eq!(of(Some("/opt/zen/zen-bin"), "Isolated Web Co", &[]), ("zen-bin".into(), None));
    }

    #[test]
    fn this_users_processes_are_read_and_the_desktop_is_never_ended() {
        let me = read(Path::new("/proc"), unsafe { getuid() });
        assert!(me.iter().any(|p| p.pid == std::process::id() as i32));
        assert_eq!(end(&[1, std::process::id() as i32], false), 0);
        let v = list_json();
        assert!(v["uygulamalar"].as_array().is_some());
    }
}
