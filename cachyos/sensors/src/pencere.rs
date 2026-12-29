use std::path::PathBuf;
use std::process::Command;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::{ada, jobs, t};

struct State {
    no: u64,
    settings: Value,
    version: String,
    front: u64,
    known: u64,
    waiting: usize,
    fresh: Vec<(String, Value, Instant)>,
}

static STATE: Mutex<State> = Mutex::new(State { no: 0, settings: Value::Null, version: String::new(), front: 0, known: 0, waiting: 0, fresh: Vec::new() });
static NEWS: Condvar = Condvar::new();

const ANSWERS: Duration = Duration::from_millis(1200);

const HEARD: Duration = Duration::from_secs(2);

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn open(settings: Map<String, Value>, version: &str) -> bool {
    let mut s = lock();
    s.settings = settings.into();
    s.version = version.chars().take(20).collect();
    s.no += 1;
    s.front = s.no;
    let mine = s.no;
    if s.waiting == 0 {
        return false;
    }
    NEWS.notify_all();
    let until = Instant::now() + ANSWERS;
    while s.known < mine {
        let now = Instant::now();
        if now >= until {
            return false;
        }
        s = NEWS.wait_timeout(s, until - now).unwrap_or_else(|e| e.into_inner()).0;
    }
    true
}

pub fn update(mut settings: Map<String, Value>) {
    let mut s = lock();
    s.fresh.retain(|(key, value, at)| at.elapsed() < HEARD && settings.get(key) != Some(value));
    for (key, value, _) in &s.fresh {
        settings.insert(key.clone(), value.clone());
    }
    let settings = Value::Object(settings);
    if s.waiting > 0 && s.settings != settings {
        s.settings = settings;
        s.no += 1;
        NEWS.notify_all();
    }
}

pub fn write(changes: Map<String, Value>) {
    for (key, value) in &changes {
        let mut s = lock();
        s.settings[key] = value.clone();
        s.fresh.retain(|(k, ..)| k != key);
        s.fresh.push((key.clone(), value.clone(), Instant::now()));
    }
    ada::post_settings(changes);
}

pub fn wait_json(after: Option<u64>, most: Duration) -> Value {
    let mut s = lock();
    if let Some(after) = after.filter(|a| *a <= s.no) {
        s.known = s.known.max(after);
        NEWS.notify_all();
        let until = Instant::now() + most;
        s.waiting += 1;
        while s.no <= after {
            let now = Instant::now();
            if now >= until {
                break;
            }
            s = NEWS.wait_timeout(s, until - now).unwrap_or_else(|e| e.into_inner()).0;
        }
        s.waiting -= 1;
    }
    json!({"no": s.no, "ayarlar": s.settings, "surum": s.version, "dil": crate::dil::code(), "one": after.is_some_and(|a| s.front > a)})
}

fn runner() -> Option<PathBuf> {
    let known = ["/usr/lib/qt6/bin/qml", "/usr/lib64/qt6/bin/qml", "/usr/lib/x86_64-linux-gnu/qt6/bin/qml"];
    jobs::which("qml6").or_else(|| known.iter().map(PathBuf::from).find(|p| p.is_file()))
}

pub fn run(file: &str, port: &str, guide: bool) -> String {
    use std::os::unix::process::CommandExt;
    let Some(qml) = runner() else { return t!("qml6 bulunamadı (qt6-declarative paketi)").into() };
    let mut cmd = Command::new(qml);
    cmd.env("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop").args(["-a", "widget", file, "--"]).args(guide.then_some("rehber")).arg(port);
    cmd.env("QT_WAYLAND_DISABLED_INTERFACES", "xdg_toplevel_icon_manager_v1");
    cmd.exec().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn the_window_gets_the_settings_and_comes_to_the_front() {
        assert!(!open(map(json!({"kartBoyutu": 100})), "9.9"), "no window yet: the island starts one");
        let first = wait_json(None, Duration::from_secs(5));
        assert_eq!((first["ayarlar"]["kartBoyutu"].as_u64(), first["surum"].as_str(), first["one"].as_bool()), (Some(100), Some("9.9"), Some(false)));
        let no = first["no"].as_u64().unwrap();
        let window = std::thread::spawn(move || {
            let v = wait_json(Some(no), Duration::from_secs(5));
            let known = v["no"].as_u64().unwrap();
            std::thread::spawn(move || wait_json(Some(known), Duration::from_millis(300)));
            v
        });
        std::thread::sleep(Duration::from_millis(80));
        assert!(open(map(json!({"kartBoyutu": 120})), "9.9"));
        let heard = window.join().unwrap();
        assert_eq!((heard["ayarlar"]["kartBoyutu"].as_u64(), heard["one"].as_bool()), (Some(120), Some(true)));
        std::thread::sleep(Duration::from_millis(400));
        let no = heard["no"].as_u64().unwrap();
        let gone = std::thread::spawn(move || wait_json(Some(no), Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(80));
        assert!(!open(map(json!({"kartBoyutu": 130})), "9.9"));
        assert_eq!(gone.join().unwrap()["one"], true);
        write(map(json!({"adaSekli": "yuzen"})));
        let v = wait_json(None, Duration::ZERO);
        assert_eq!((v["ayarlar"]["kartBoyutu"].as_u64(), v["ayarlar"]["adaSekli"].as_str()), (Some(130), Some("yuzen")));
        let begun = Instant::now();
        assert_eq!(wait_json(Some(u64::MAX), Duration::from_secs(5))["one"], false);
        assert!(begun.elapsed() < Duration::from_secs(1));
        update(map(json!({"kartBoyutu": 1})));
        assert_eq!(wait_json(None, Duration::ZERO)["ayarlar"]["kartBoyutu"], 130);
        let heard = |news: Value| {
            let no = wait_json(None, Duration::ZERO)["no"].as_u64().unwrap();
            let window = std::thread::spawn(move || wait_json(Some(no), Duration::from_millis(400)));
            std::thread::sleep(Duration::from_millis(80));
            update(map(news));
            window.join().unwrap()["ayarlar"].clone()
        };
        write(map(json!({"adaSekli": "yuzen"})));
        write(map(json!({"adaSekli": "asili"})));
        assert_eq!(heard(json!({"adaSekli": "yuzen", "kartBoyutu": 110})), json!({"adaSekli": "asili", "kartBoyutu": 110}));
        assert_eq!(heard(json!({"adaSekli": "asili", "kartBoyutu": 110}))["adaSekli"], "asili");
        assert_eq!(heard(json!({"adaSekli": "yuzen", "kartBoyutu": 110}))["adaSekli"], "yuzen");
    }
}
