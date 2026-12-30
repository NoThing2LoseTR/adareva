use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Tab { tab: String, target: String },
    Settings(Map<String, Value>),
    Upkeep(Value),
    Code { digits: Option<String>, device: String },
    Carried(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub no: u64,
    pub ask: Ask,
}

struct State {
    no: u64,
    events: VecDeque<Event>,
    islands: Vec<(String, Instant)>,
    came_up: Option<Instant>,
}

const KEPT: usize = 64;

static STATE: Mutex<State> = Mutex::new(State { no: 0, events: VecDeque::new(), islands: Vec::new(), came_up: None });
static NEWS: Condvar = Condvar::new();

const ALIVE: Duration = Duration::from_secs(90);

fn lock() -> std::sync::MutexGuard<'static, State> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.no == 0 {
        s.no = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
    }
    s
}

fn target_for(islands: &[(String, Instant)], screen: &str, now: Instant) -> String {
    match islands.iter().find(|(s, _)| s == screen) {
        Some((_, seen)) if !screen.is_empty() && now.duration_since(*seen) < ALIVE => screen.to_string(),
        _ => "ana".to_string(),
    }
}

fn add(s: &mut State, ask: Ask) -> Event {
    s.no += 1;
    let event = Event { no: s.no, ask };
    s.events.push_back(event.clone());
    if s.events.len() > KEPT {
        s.events.pop_front();
    }
    NEWS.notify_all();
    event
}

pub fn post(tab: &str, screen: &str) -> (u64, String) {
    let mut s = lock();
    let target = target_for(&s.islands, screen, Instant::now());
    (add(&mut s, Ask::Tab { tab: tab.to_string(), target: target.clone() }).no, target)
}

pub fn post_settings(settings: Map<String, Value>) -> u64 {
    add(&mut lock(), Ask::Settings(settings)).no
}

pub fn post_upkeep(how: Value) -> u64 {
    add(&mut lock(), Ask::Upkeep(how)).no
}

pub fn post_code(digits: Option<&str>, device: &str) {
    add(&mut lock(), Ask::Code { digits: digits.map(str::to_string), device: device.to_string() });
}

pub fn post_carried(carried: bool) {
    add(&mut lock(), Ask::Carried(carried));
}

pub fn islands() -> usize {
    let now = Instant::now();
    lock().islands.iter().filter(|(_, seen)| now.duration_since(*seen) < ALIVE).count()
}

pub fn came_up() -> Option<u64> {
    lock().came_up.map(|t| t.elapsed().as_millis() as u64)
}

fn next(events: &VecDeque<Event>, after: u64) -> Option<&Event> {
    let last = |of: fn(&Ask) -> bool| events.iter().rev().find(|e| of(&e.ask)).map(|e| e.no);
    let newest = [last(|a| matches!(a, Ask::Tab { .. })), last(|a| matches!(a, Ask::Upkeep(_))), last(|a| matches!(a, Ask::Code { .. })), last(|a| matches!(a, Ask::Carried(_)))];
    events.iter().find(|e| e.no > after && (matches!(e.ask, Ask::Settings(_)) || newest.contains(&Some(e.no))))
}

pub fn wait(after: Option<u64>, screen: &str, most: Duration) -> (u64, Option<Event>) {
    let mut s = lock();
    if !screen.is_empty() {
        let now = Instant::now();
        s.islands.retain(|(name, seen)| name != screen && now.duration_since(*seen) < ALIVE);
        s.islands.push((screen.to_string(), now));
    }
    if after.is_none() {
        s.came_up = Some(Instant::now());
    }
    let Some(after) = after.filter(|a| *a <= s.no) else { return (s.no, None) };
    let until = Instant::now() + most;
    loop {
        if let Some(e) = next(&s.events, after) {
            return (s.no, Some(e.clone()));
        }
        let now = Instant::now();
        if now >= until {
            return (s.no, None);
        }
        s = NEWS.wait_timeout(s, until - now).unwrap_or_else(|e| e.into_inner()).0;
    }
}

pub fn wait_json(after: Option<u64>, screen: &str, most: Duration) -> Value {
    let (no, event) = wait(after, screen, most);
    match event {
        Some(Event { no, ask: Ask::Tab { tab, target } }) => json!({"no": no, "sekme": tab, "hedef": target}),
        Some(Event { no, ask: Ask::Settings(settings) }) => json!({"no": no, "ayarlar": settings}),
        Some(Event { no, ask: Ask::Upkeep(how) }) => json!({"no": no, "bakim": how}),
        Some(Event { no, ask: Ask::Code { digits, device } }) => json!({"no": no, "kod": {"rakamlar": digits, "cihaz": device, "saniye": crate::guests::code().map(|(_, secs)| secs)}}),
        Some(Event { no, ask: Ask::Carried(carried) }) => json!({"no": no, "tasima": carried}),
        None => json!({"no": no}),
    }
}

pub fn valid_tab(tab: &str) -> bool {
    !tab.is_empty() && tab.len() <= 40 && tab.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

pub fn active_screen() -> String {
    let out = std::process::Command::new("busctl")
        .args(["--user", "--json=short", "call", "org.kde.KWin", "/KWin", "org.kde.KWin", "activeOutputName"])
        .output();
    out.ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .and_then(|v| v["data"][0].as_str().map(str::to_string))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_goes_to_the_island_on_the_active_screen_or_else_the_main_one() {
        let now = Instant::now();
        let long_ago = now.checked_sub(Duration::from_secs(600)).unwrap_or(now);
        let islands = vec![("DP-1".to_string(), now), ("HDMI-A-1".to_string(), long_ago)];
        assert_eq!(target_for(&islands, "DP-1", now), "DP-1");
        if long_ago != now {
            assert_eq!(target_for(&islands, "HDMI-A-1", now), "ana", "that island stopped asking long ago");
        }
        assert_eq!(target_for(&islands, "DP-2", now), "ana");
        assert_eq!(target_for(&islands, "", now), "ana");
    }

    #[test]
    fn islands_wait_for_newer_requests_only() {
        let (start, none) = wait(None, "TEST-1", Duration::from_secs(5));
        assert!(none.is_none());
        assert!(came_up().is_some_and(|ms| ms < 5000), "an island came up");
        let t = std::thread::spawn(move || wait(Some(start), "TEST-1", Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(100));
        let (no, target) = post("ara", "TEST-1");
        let (_, got) = t.join().unwrap();
        let got = got.expect("the waiting island hears it");
        assert_eq!((got.no, got.ask, target.as_str()), (no, Ask::Tab { tab: "ara".into(), target: "TEST-1".into() }, "TEST-1"));
        assert!(islands() >= 1);
        let begun = Instant::now();
        let (_, again) = wait(Some(no), "TEST-1", Duration::from_millis(200));
        assert!(again.is_none());
        assert!(begun.elapsed() >= Duration::from_millis(190));
        let (_, late) = wait(Some(start - 5000), "TEST-1", Duration::from_secs(5));
        assert_eq!(late.map(|e| e.no), Some(no));
        let begun = Instant::now();
        assert!(wait(Some(u64::MAX), "TEST-1", Duration::from_secs(5)).1.is_none());
        assert!(begun.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn no_change_of_the_settings_is_missed_but_old_tabs_are() {
        let tab = |no, t: &str| Event { no, ask: Ask::Tab { tab: t.into(), target: "ana".into() } };
        let set = |no, k: &str| Event { no, ask: Ask::Settings(json!({k: 1}).as_object().unwrap().clone()) };
        let upkeep = |no| Event { no, ask: Ask::Upkeep(json!({"asama": "calisiyor"})) };
        let carried = |no, c| Event { no, ask: Ask::Carried(c) };
        let all = VecDeque::from([set(1, "a"), tab(2, "ara"), set(3, "b"), tab(4, "pano"), set(5, "c"), upkeep(6), upkeep(7), carried(8, true), carried(9, false)]);
        let mut seen = Vec::new();
        let mut after = 0;
        while let Some(e) = next(&all, after) {
            seen.push(e.no);
            after = e.no;
        }
        assert_eq!(seen, [1, 3, 4, 5, 7, 9]);
    }

    #[test]
    fn only_plain_tab_names_are_taken() {
        assert!(valid_tab("ara"));
        assert!(valid_tab("org.kde.kcalc"));
        assert!(!valid_tab(""));
        assert!(!valid_tab("ara; rm -rf"));
        assert!(!valid_tab("../x"));
    }
}
