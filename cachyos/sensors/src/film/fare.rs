use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{anahtar, kwin};

struct State {
    no: u64,
    window: Value,
    loaded: bool,
    waiting: usize,
    asked: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State { no: 0, window: Value::Null, loaded: false, waiting: 0, asked: None });
static NEWS: Condvar = Condvar::new();

const NAME: &str = "adareva-fare";

const REST: Duration = Duration::from_secs(4);

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn script(port: u16, key: &str) -> String {
    format!(
        r#"import QtQuick
import org.kde.kwin

Timer {{
    property string son: "-"
    property int olmadi: 0
    interval: 200
    repeat: true
    running: true
    onTriggered: {{
        const w = Workspace.windowAt(Workspace.cursorPos)[0];
        const s = JSON.stringify(w ? {{pid: w.pid, adlar: [w.desktopFileName, w.resourceClass, w.resourceName].map(String)}} : {{pid: 0, adlar: []}});
        if (s === son) {{
            return;
        }}
        son = s;
        const x = new XMLHttpRequest();
        x.open("POST", "http://127.0.0.1:{port}/api/film/fare");
        x.setRequestHeader("X-Adareva", "{key}");
        x.setRequestHeader("Content-Type", "application/json");
        x.onreadystatechange = () => {{
            if (x.readyState !== XMLHttpRequest.DONE) {{
                return;
            }}
            olmadi = x.status === 200 ? 0 : olmadi + 1;
            if (olmadi > 0) {{
                son = "-";
                running = olmadi < 10;
            }}
        }};
        x.send(s);
    }}
}}
"#
    )
}

fn load() -> Option<()> {
    kwin::load(NAME, &script(anahtar::doors()?.0, anahtar::ours()))
}

pub fn wait_json(after: Option<u64>, most: Duration) -> Value {
    let mut s = lock();
    s.asked = Some(Instant::now());
    if !s.loaded {
        s.loaded = true;
        std::thread::spawn(watch);
    }
    let until = Instant::now() + most;
    s.waiting += 1;
    while after == Some(s.no) || s.no == 0 {
        let now = Instant::now();
        if now >= until {
            break;
        }
        s = NEWS.wait_timeout(s, until - now).unwrap_or_else(|e| e.into_inner()).0;
    }
    s.waiting -= 1;
    s.asked = Some(Instant::now());
    json!({"no": s.no, "pid": s.window["pid"].as_i64().unwrap_or(0), "adlar": s.window["adlar"].as_array().cloned().unwrap_or_default()})
}

pub fn say(window: Value) {
    let mut s = lock();
    s.window = window;
    s.no += 1;
    NEWS.notify_all();
}

fn watch() {
    let done = load().is_some();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let mut s = lock();
        if s.waiting == 0 && s.asked.is_none_or(|a| a.elapsed() > REST) {
            s.loaded = false;
            break;
        }
    }
    if done {
        kwin::unload(NAME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_whole() {
        let s = script(8642, "ab");
        assert_eq!(s.matches('{').count(), s.matches('}').count());
        assert!(s.contains("127.0.0.1:8642/api/film/fare") && s.contains(r#""X-Adareva", "ab""#) && !s.contains("{{"), "{s}");
    }

    #[test]
    fn who_asks_hears_of_another_window() {
        let first = std::thread::spawn(|| wait_json(None, Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(60));
        say(json!({"pid": 77, "adlar": ["spotify"]}));
        let first = first.join().unwrap();
        assert_eq!((first["pid"].as_i64(), first["adlar"][0].as_str()), (Some(77), Some("spotify")));
        let no = first["no"].as_u64();
        assert_eq!(wait_json(no, Duration::from_millis(30))["no"].as_u64(), no, "nothing new");
        let next = std::thread::spawn(move || wait_json(no, Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(60));
        say(json!({"pid": 0}));
        assert_eq!(next.join().unwrap(), json!({"no": no.unwrap() + 1, "pid": 0, "adlar": []}));
    }
}
