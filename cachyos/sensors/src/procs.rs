use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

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
    pub ticks: u64,
    pub rss: u64,
}

pub fn parse_stat(stat: &str) -> Option<(String, u64)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_string();
    let rest: Vec<&str> = stat.get(close + 2..)?.split_whitespace().collect();
    let utime: u64 = rest.get(11)?.parse().ok()?;
    let stime: u64 = rest.get(12)?.parse().ok()?;
    Some((name, utime + stime))
}

fn page() -> u64 {
    (unsafe { sysconf(SC_PAGESIZE) }).max(4096) as u64
}

pub fn me() -> u32 {
    unsafe { getuid() }
}

pub fn ticks_per_second() -> f64 {
    (unsafe { sysconf(SC_CLK_TCK) }).max(1) as f64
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
        let Some((name, ticks)) = std::fs::read_to_string(dir.join("stat")).ok().as_deref().and_then(parse_stat) else { continue };
        let rss = std::fs::read_to_string(dir.join("statm")).ok().and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0) * page();
        let exe = std::fs::read_link(dir.join("exe")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().trim_end_matches(" (deleted)").to_string())).unwrap_or(name);
        out.push(Proc { pid, exe, ticks, rss });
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

pub fn parse_desktop(id: &str, text: &str) -> Option<(Vec<String>, App)> {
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
                    keys.push(app.to_lowercase());
                }
            } else if !base.is_empty() {
                keys.push(base);
            }
        }
    }
    keys.extend(class);
    let id = id.trim_end_matches(".desktop").to_lowercase();
    keys.push(id.rsplit('.').next().unwrap_or(&id).to_string());
    keys.push(id);
    let icon = icon.unwrap_or_else(|| "application-x-executable".into());
    if hidden && keys.is_empty() {
        return None;
    }
    Some((keys, App { name, icon }))
}

fn apps() -> HashMap<String, App> {
    static CACHE: Mutex<Option<(Instant, bool, HashMap<String, App>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, turkish, map)) = cache.as_ref()
        && at.elapsed().as_secs() < 300
        && *turkish == dil::turkish()
    {
        return map.clone();
    }
    let mut map: HashMap<String, App> = HashMap::new();
    for dir in desktop_dirs() {
        let Ok(all) = std::fs::read_dir(&dir) else { continue };
        for e in all.flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".desktop") {
                continue;
            }
            let Some((keys, app)) = std::fs::read_to_string(e.path()).ok().and_then(|t| parse_desktop(&id, &t)) else { continue };
            for k in keys {
                map.entry(k).or_insert_with(|| app.clone());
            }
        }
    }
    *cache = Some((Instant::now(), dil::turkish(), map.clone()));
    map
}

fn app_for<'a>(exe: &str, apps: &'a HashMap<String, App>) -> Option<&'a App> {
    let e = exe.to_lowercase();
    let trimmed = ["-bin", "-wrapped", ".bin", "-stable", "-real"].iter().find_map(|s| e.strip_suffix(s)).unwrap_or(&e);
    apps.get(&e).or_else(|| apps.get(trimmed))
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
        let app = app_for(&p.exe, &apps);
        let name = app.map(|a| a.name.clone()).unwrap_or_else(|| p.exe.clone());
        let kept = KEPT.contains(&p.exe.to_lowercase().as_str());
        match groups.iter_mut().find(|g| g.name == name) {
            Some(g) => {
                g.cpu += cpu;
                g.rss += p.rss;
                g.pids.push(p.pid);
                g.kept |= kept;
            }
            None => groups.push(Group { name, icon: app.map(|a| a.icon.clone()).unwrap_or_else(|| "application-x-executable".into()), cpu, rss: p.rss, pids: vec![p.pid], kept }),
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
        let stat = "1234 (Web Content (x)) S 1 1234 1234 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 30 0 100 1000 200";
        assert_eq!(parse_stat(stat), Some(("Web Content (x)".to_string(), 300)));
        assert_eq!(parse_stat("garbage"), None);
    }

    #[test]
    fn desktop_files_name_their_programs() {
        let zen = "[Desktop Entry]\nType=Application\nName=Zen Browser\nName[tr]=Zen Tarayıcı\nExec=/opt/zen-browser-bin/zen-bin %u\nIcon=zen-browser\nStartupWMClass=zen\n[Desktop Action new]\nName=New\n";
        let (keys, app) = parse_desktop("zen.desktop", zen).unwrap();
        assert_eq!(app, App { name: "Zen Tarayıcı".into(), icon: "zen-browser".into() });
        assert!(keys.contains(&"zen-bin".to_string()) && keys.contains(&"zen".to_string()));
        let flat = "[Desktop Entry]\nType=Application\nName=Discord\nExec=/usr/bin/flatpak run --branch=stable --command=com.discordapp.Discord com.discordapp.Discord\nIcon=com.discordapp.Discord\n";
        let (keys, _) = parse_desktop("com.discordapp.Discord.desktop", flat).unwrap();
        assert!(keys.contains(&"com.discordapp.discord".to_string()) && keys.contains(&"discord".to_string()));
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
    fn this_users_processes_are_read_and_the_desktop_is_never_ended() {
        let me = read(Path::new("/proc"), unsafe { getuid() });
        assert!(me.iter().any(|p| p.pid == std::process::id() as i32));
        assert_eq!(end(&[1, std::process::id() as i32], false), 0);
        let v = list_json();
        assert!(v["uygulamalar"].as_array().is_some());
    }
}
