use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::dates::Day;
use super::ics::{self, Event};
use super::remind;
use super::words::DAY_MIN;
use crate::clipboard::secret;
use crate::config::{Rgba, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::net::{self, Net};
use crate::{kept, log};

const EVERY: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(20);
pub const NOTE_BEFORE: i64 = 10;
const DAYS_BACK: i64 = 62;
const DAYS_ON: i64 = 400;
const MOST_FEEDS: usize = 8;
const LONGEST_LINK: usize = 2048;
const MOST_BYTES: u32 = 10 * 1024 * 1024;
const COLOURS: [Rgba; 6] = [
    Rgba(0x4C, 0x9A, 0xFF, 0xFF),
    Rgba(0x34, 0xC7, 0x59, 0xFF),
    Rgba(0xFF, 0x9F, 0x0A, 0xFF),
    Rgba(0xFF, 0x5E, 0x8A, 0xFF),
    Rgba(0xB4, 0x7C, 0xFF, 0xFF),
    Rgba(0x30, 0xC8, 0xC8, 0xFF),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    name: String,
    link: String,
    colour: usize,
}

#[derive(Clone, PartialEq)]
pub struct Feed {
    id: u64,
    pub name: String,
    link: String,
    pub colour: Rgba,
    colour_index: usize,
    pub count: Option<usize>,
}

impl std::fmt::Debug for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feed").field("id", &self.id).field("name", &self.name).field("colour_index", &self.colour_index).field("count", &self.count).finish()
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn new_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Check {
    #[default]
    Idle,
    Checking,
    Found { name: String, events: usize },
    NotALink,
    NotCalendar,
    NoAnswer,
    Already,
    TooMany,
}

#[derive(Default)]
struct State {
    loaded: bool,
    feeds: Vec<Feed>,
    events: Vec<(u64, Event)>,
    check: Check,
}

static STATE: Mutex<State> = Mutex::new(State { loaded: false, feeds: Vec::new(), events: Vec::new(), check: Check::Idle });
static NOTES: AtomicBool = AtomicBool::new(true);

pub fn set_notes(on: bool) {
    NOTES.store(on, Ordering::Relaxed);
}

static WAKE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, State> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !s.loaded {
        s.feeds = load();
        s.loaded = true;
    }
    s
}

fn file() -> std::path::PathBuf {
    data_dir().join("calendars.json")
}

pub fn start(tx: EventSender) {
    if WAKE.get().is_some() {
        return;
    }
    let (wake, woken) = mpsc::channel();
    if WAKE.set(Mutex::new(wake)).is_err() {
        return;
    }
    net::spawn("calendars", move || run(&tx, &woken));
}

fn load() -> Vec<Feed> {
    let kept: Vec<Kept> = kept::load(&file());
    kept.into_iter()
        .filter_map(|k| {
            let link = secret::unseal(&k.link)?;
            Some(Feed { id: new_id(), name: k.name, link, colour: COLOURS[k.colour % COLOURS.len()], colour_index: k.colour, count: None })
        })
        .collect()
}

fn save(feeds: &[Feed]) {
    let kept: Vec<Kept> = feeds
        .iter()
        .filter_map(|f| {
            let link = secret::seal(&f.link);
            if link.is_none() {
                log::debug(&format!("sealing the link of calendar {} failed: it isn't kept", f.id));
            }
            Some(Kept { name: f.name.clone(), link: link?, colour: f.colour_index })
        })
        .collect();
    if let Err(e) = kept::save(&file(), &kept) {
        log::debug(&format!("keeping the calendars failed: {e}"));
    }
}

fn wake() {
    if let Some(w) = WAKE.get() {
        let _ = w.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

fn run(tx: &EventSender, woken: &Receiver<()>) {
    let mut fetched: Option<Instant> = None;
    let mut failures = 0;
    let mut noted: HashSet<(i64, std::sync::Arc<str>)> = HashSet::new();
    loop {
        if fetched.is_none_or(|t| t.elapsed() >= wait_after(failures)) {
            failures = if fetch_all() { 0 } else { failures + 1 };
            fetched = Some(Instant::now());
            tx.send(AppEvent::CalendarsChanged);
        }
        if NOTES.load(Ordering::Relaxed) {
            let today = remind::now();
            let events: Vec<Event> = state().events.iter().filter(|(_, e)| e.start >= today && e.start - today <= NOTE_BEFORE).map(|(_, e)| e.clone()).collect();
            for e in due(&events, remind::now(), &noted) {
                noted.insert((e.start, e.title.clone()));
                tx.send(AppEvent::EventSoon { what: e.title.chars().take(200).collect(), at: e.start });
            }
        }
        let next = if state().feeds.is_empty() {
            woken.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        } else {
            woken.recv_timeout(LOOK)
        };
        match next {
            Ok(()) => fetched = None,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn wait_after(failures: u32) -> Duration {
    match failures {
        0 => EVERY,
        n => RETRY.saturating_mul(1 << (n - 1).min(10)).min(EVERY),
    }
}

fn due<'a>(events: &'a [Event], now: i64, noted: &HashSet<(i64, std::sync::Arc<str>)>) -> Vec<&'a Event> {
    events.iter().filter(|e| !e.all_day && e.start > now && e.start - now <= NOTE_BEFORE && !noted.contains(&(e.start, e.title.clone()))).collect()
}

fn window() -> (i64, i64) {
    let today = Day::today().number();
    ((today - DAYS_BACK) * DAY_MIN, (today + DAYS_ON) * DAY_MIN)
}

fn local(t: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDateTime {
    t.with_timezone(&chrono::Local).naive_local()
}

fn fetch(link: &str) -> Result<(Option<String>, Vec<Event>), Check> {
    let net = Net::new().map_err(|_| Check::NoAnswer)?;
    let bytes = net.bytes_up_to(link, MOST_BYTES).map_err(|_| Check::NoAnswer)?.ok_or(Check::NoAnswer)?;
    let text = String::from_utf8_lossy(&bytes);
    let (from, to) = window();
    let events = ics::read(&text, from, to, &local).ok_or(Check::NotCalendar)?;
    Ok((ics::name(&text), events))
}

fn fetch_all() -> bool {
    let feeds: Vec<(u64, String)> = state().feeds.iter().map(|f| (f.id, f.link.clone())).collect();
    let fetched: Vec<(u64, Result<Vec<Event>, Check>)> = feeds
        .into_iter()
        .map(|(id, link)| {
            let found = fetch(&link).map(|(_, list)| list);
            if found.is_err() {
                log::debug(&format!("calendar {id} couldn't be read"));
            }
            (id, found)
        })
        .collect();
    let all = fetched.iter().all(|(_, found)| found.is_ok());
    apply(&mut state(), fetched);
    all
}

fn apply(s: &mut State, fetched: Vec<(u64, Result<Vec<Event>, Check>)>) {
    for (id, found) in fetched {
        let Ok(list) = found else { continue };
        let Some(feed) = s.feeds.iter_mut().find(|f| f.id == id) else { continue };
        feed.count = Some(list.len());
        s.events.retain(|(of, _)| *of != id);
        s.events.extend(list.into_iter().map(|e| (id, e)));
    }
}

fn drop_feed(s: &mut State, i: usize) -> bool {
    if i >= s.feeds.len() {
        return false;
    }
    let id = s.feeds.remove(i).id;
    s.events.retain(|(of, _)| *of != id);
    true
}

fn room_for(feeds: &[Feed], link: &str) -> Result<(), Check> {
    if feeds.iter().any(|f| f.link == link) {
        return Err(Check::Already);
    }
    if feeds.len() >= MOST_FEEDS {
        return Err(Check::TooMany);
    }
    Ok(())
}

pub fn normal_link(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.len() > LONGEST_LINK || t.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let rest = ["https://", "webcal://", "webcals://"].iter().find_map(|p| lower.starts_with(p).then(|| &t[p.len()..]))?;
    (rest.contains('.') && !rest.starts_with('/')).then(|| format!("https://{rest}"))
}

pub fn name_from_link(link: &str) -> String {
    let host = link.trim_start_matches("https://").split(['/', '?']).next().unwrap_or("").to_ascii_lowercase();
    let name = if host.ends_with("google.com") {
        "Google Calendar"
    } else if host.contains("outlook") || host.ends_with("office365.com") || host.ends_with("live.com") {
        "Outlook"
    } else if host.ends_with("todoist.com") {
        "Todoist"
    } else {
        "Calendar"
    };
    name.into()
}

fn free_colour(feeds: &[Feed]) -> usize {
    (0..COLOURS.len()).find(|c| feeds.iter().all(|f| f.colour_index != *c)).unwrap_or(feeds.len() % COLOURS.len())
}

pub fn add(text: &str) {
    let Some(link) = normal_link(text) else {
        state().check = Check::NotALink;
        return;
    };
    {
        let mut s = state();
        if s.check == Check::Checking {
            return;
        }
        s.check = match room_for(&s.feeds, &link) {
            Ok(()) => Check::Checking,
            Err(why) => why,
        };
        if s.check != Check::Checking {
            return;
        }
    }
    net::spawn("calendar check", move || {
        let found = fetch(&link);
        let mut s = state();
        s.check = match found.and_then(|f| room_for(&s.feeds, &link).map(|()| f)) {
            Ok((name, events)) => {
                let name = name.unwrap_or_else(|| name_from_link(&link));
                let colour_index = free_colour(&s.feeds);
                let count = events.len();
                let id = new_id();
                s.feeds.push(Feed { id, name: name.clone(), link, colour: COLOURS[colour_index], colour_index, count: Some(count) });
                s.events.extend(events.into_iter().map(|e| (id, e)));
                save(&s.feeds);
                Check::Found { name, events: count }
            }
            Err(why) => why,
        };
        drop(s);
        wake();
    });
}

pub fn remove(i: usize) {
    let mut s = state();
    if !drop_feed(&mut s, i) {
        return;
    }
    save(&s.feeds);
    s.check = Check::Idle;
    drop(s);
    wake();
}

pub fn feeds() -> Vec<Feed> {
    state().feeds.clone()
}

pub fn check() -> Check {
    state().check.clone()
}

fn touches(start: i64, end: i64, d: Day) -> bool {
    let day = d.number() * DAY_MIN;
    start < day + DAY_MIN && end.max(start + 1) > day
}

pub fn on(d: Day) -> Vec<(Rgba, Event)> {
    let s = state();
    let colour = |id: u64| s.feeds.iter().find(|f| f.id == id).map_or(COLOURS[0], |f| f.colour);
    let mut out: Vec<(Rgba, Event)> = s.events.iter().filter(|(_, e)| touches(e.start, e.end, d)).map(|(id, e)| (colour(*id), e.clone())).collect();
    out.sort_by_key(|(_, e)| (!e.all_day, e.start));
    out
}

pub fn colours_on(d: Day) -> Vec<Rgba> {
    let s = state();
    let seen: HashSet<u64> = s.events.iter().filter(|(_, e)| touches(e.start, e.end, d)).map(|(id, _)| *id).collect();
    s.feeds.iter().filter(|f| seen.contains(&f.id)).map(|f| f.colour).collect()
}

#[cfg(test)]
pub fn pretend(names: &[&str], events: Vec<(usize, Event)>) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.loaded = true;
    s.feeds = names.iter().enumerate().map(|(i, n)| Feed { id: i as u64, name: (*n).into(), link: String::new(), colour: COLOURS[i], colour_index: i, count: Some(events.iter().filter(|(f, _)| *f == i).count()) }).collect();
    s.events = events.into_iter().map(|(i, e)| (i as u64, e)).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_fetch_is_tried_again_soon_and_less_often_each_time() {
        assert_eq!(wait_after(0), EVERY);
        let minutes: Vec<u64> = (1..=6).map(|n| wait_after(n).as_secs() / 60).collect();
        assert_eq!(minutes, [1, 2, 4, 8, 16, 30]);
        assert_eq!(wait_after(u32::MAX), EVERY);
    }

    #[test]
    #[ignore = "fetches Google's public holiday calendar"]
    fn live_a_public_google_calendar_reads() {
        let link = normal_link("https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics").unwrap();
        let t = Instant::now();
        let (name, events) = fetch(&link).expect("read");
        println!("name given: {}, events: {}, all day: {}, took {} ms", name.is_some(), events.len(), events.iter().filter(|e| e.all_day).count(), t.elapsed().as_millis());
        assert!(!events.is_empty() && events.iter().all(|e| e.all_day && e.end > e.start));
        assert!(matches!(fetch("https://calendar.google.com/"), Err(Check::NotCalendar | Check::NoAnswer)));
    }

    #[test]
    fn only_web_links_are_taken_and_webcal_is_https() {
        assert_eq!(normal_link("  webcal://p01.calendar.example.com/a.ics "), Some("https://p01.calendar.example.com/a.ics".into()));
        assert_eq!(normal_link("https://calendar.google.com/calendar/ical/x/private-y/basic.ics").as_deref(), Some("https://calendar.google.com/calendar/ical/x/private-y/basic.ics"));
        assert_eq!(normal_link("HTTPS://Example.com/x").as_deref(), Some("https://Example.com/x"));
        for bad in ["", "http://example.com/a.ics", "file:///C:/x.ics", "https://", "https:///x", "call mum at 6", "https://a b.com", "javascript:alert(1)"] {
            assert_eq!(normal_link(bad), None, "{bad}");
        }
        assert_eq!(normal_link(&format!("https://e.com/{}", "a".repeat(LONGEST_LINK))), None);
    }

    #[test]
    fn a_calendar_without_a_name_is_named_after_where_it_comes_from() {
        assert_eq!(name_from_link("https://calendar.google.com/calendar/ical/x/basic.ics"), "Google Calendar");
        assert_eq!(name_from_link("https://outlook.live.com/owa/calendar/x/calendar.ics"), "Outlook");
        assert_eq!(name_from_link("https://outlook.office365.com/owa/calendar/x/calendar.ics"), "Outlook");
        assert_eq!(name_from_link("https://ext.todoist.com/export/ical/todoist?user_id=1"), "Todoist");
        assert_eq!(name_from_link("https://example.org/cal.ics"), "Calendar");
    }

    fn ev(start: i64, all_day: bool) -> Event {
        Event { title: format!("e{start}").into(), start, end: start + 30, all_day }
    }

    #[test]
    fn the_note_comes_within_ten_minutes_of_the_start_and_only_once() {
        let events = [ev(1000, false), ev(1005, false), ev(1011, false), ev(990, false), ev(1003, true)];
        let mut noted = HashSet::new();
        let first: Vec<i64> = due(&events, 1000, &noted).iter().map(|e| e.start).collect();
        assert_eq!(first, [1005], "not one already begun, too far off or all day");
        noted.insert((1005, "e1005".into()));
        assert!(due(&events, 1000, &noted).is_empty(), "noted once");
        let later: Vec<i64> = due(&events, 1001, &noted).iter().map(|e| e.start).collect();
        assert_eq!(later, [1011], "now 10 minutes away");
    }

    #[test]
    fn an_event_is_on_every_day_it_touches() {
        let d = Day { year: 2026, month: 12, day: 10 };
        let midnight = d.number() * DAY_MIN;
        assert!(touches(midnight + 600, midnight + 660, d));
        assert!(!touches(midnight + DAY_MIN, midnight + DAY_MIN + 60, d), "the next day's");
        assert!(!touches(midnight - DAY_MIN, midnight, d), "yesterday's all-day event ends at midnight");
        assert!(touches(midnight - 60, midnight + 60, d), "over midnight");
        assert!(touches(midnight, midnight, d), "no length at all");
    }

    fn followed(id: u64, link: &str) -> Feed {
        Feed { id, name: format!("f{id}"), link: link.into(), colour: COLOURS[id as usize % COLOURS.len()], colour_index: id as usize, count: None }
    }

    fn three() -> State {
        State { loaded: true, feeds: vec![followed(1, "https://a.com/1"), followed(2, "https://a.com/2"), followed(3, "https://a.com/3")], events: Vec::new(), check: Check::Idle }
    }

    fn ids_of(s: &State) -> Vec<(u64, i64)> {
        s.events.iter().map(|(id, e)| (*id, e.start)).collect()
    }

    #[test]
    fn a_calendar_removed_while_fetching_takes_no_one_elses_events() {
        let mut s = three();
        let fetched = vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false)])), (3, Ok(vec![ev(30, false)]))];
        drop_feed(&mut s, 1);
        apply(&mut s, fetched);
        assert_eq!(ids_of(&s), [(1, 10), (3, 30)]);
        assert_eq!(s.feeds.iter().map(|f| f.count).collect::<Vec<_>>(), [Some(1), Some(1)]);
    }

    #[test]
    fn a_calendar_that_cant_be_read_keeps_its_last_events() {
        let mut s = three();
        apply(&mut s, vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false), ev(21, false)]))]);
        apply(&mut s, vec![(1, Err(Check::NoAnswer)), (2, Ok(vec![ev(22, false)]))]);
        assert_eq!(ids_of(&s), [(1, 10), (2, 22)]);
        assert_eq!(s.feeds[0].count, Some(1), "still the last count");
    }

    #[test]
    fn removing_a_calendar_leaves_the_others_events() {
        let mut s = three();
        apply(&mut s, vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false)])), (3, Ok(vec![ev(30, false)]))]);
        drop_feed(&mut s, 0);
        assert_eq!(ids_of(&s), [(2, 20), (3, 30)]);
        drop_feed(&mut s, 9);
        assert_eq!(s.feeds.len(), 2, "no such calendar: nothing happens");
    }

    #[test]
    fn the_same_link_twice_or_one_too_many_is_refused() {
        let s = three();
        assert_eq!(room_for(&s.feeds, "https://a.com/2"), Err(Check::Already));
        assert_eq!(room_for(&s.feeds, "https://a.com/4"), Ok(()));
        let full: Vec<Feed> = (0..MOST_FEEDS as u64).map(|i| followed(i, &format!("https://b.com/{i}"))).collect();
        assert_eq!(room_for(&full, "https://a.com/4"), Err(Check::TooMany));
    }

    #[test]
    fn a_calendars_secret_link_is_never_printed() {
        let f = followed(1, "https://calendar.google.com/private-secret123/basic.ics");
        let shown = format!("{f:?}");
        assert!(!shown.contains("secret123") && shown.contains("f1"), "{shown}");
    }

    #[test]
    fn each_calendar_gets_a_colour_of_its_own() {
        let feed = |c: usize| Feed { id: c as u64, name: String::new(), link: String::new(), colour: COLOURS[c], colour_index: c, count: None };
        assert_eq!(free_colour(&[]), 0);
        assert_eq!(free_colour(&[feed(0), feed(2)]), 1);
        let all: Vec<Feed> = (0..COLOURS.len()).map(feed).collect();
        assert_eq!(free_colour(&all), 0);
    }
}
