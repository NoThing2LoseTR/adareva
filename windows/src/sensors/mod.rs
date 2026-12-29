mod adb;
pub mod arrange;
mod card;
pub mod disks;
pub mod guests;
pub mod heat;
pub mod hwinfo;
mod itself;
pub mod panel;
pub mod pc;
pub mod server;
pub mod smbios;
pub mod usb;
mod watts;

use std::collections::HashSet;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::{Duration, Instant};

use crate::config::{PcCfg, SensorsCfg};
use crate::events::{AppEvent, EventSender};
use crate::log;

const PAGE: &str = include_str!("panel.html");
const FRESH: Duration = Duration::from_millis(700);
const FRESH_SPARING: Duration = Duration::from_millis(1900);

struct Running {
    cfg: SensorsCfg,
    _server: Option<server::Server>,
    _usb: Option<usb::Usb>,
}

static RUN: Mutex<Option<Running>> = Mutex::new(None);
static PORT: AtomicU16 = AtomicU16::new(0);
static WIFI: AtomicBool = AtomicBool::new(false);
static SERVING: AtomicBool = AtomicBool::new(false);
static OWN: Mutex<Option<PcCfg>> = Mutex::new(None);
static TELL: OnceLock<EventSender> = OnceLock::new();

pub fn sync(cfg: &SensorsCfg, tx: &EventSender) {
    TELL.get_or_init(|| tx.clone());
    let pc = cfg.pc.clone();
    if let Ok(mut own) = OWN.lock() {
        *own = Some(pc);
    }
    let Ok(mut run) = RUN.lock() else { return };
    let want = cfg.enabled.then(|| cfg.clone());
    let same = |a: &SensorsCfg, b: &SensorsCfg| (a.wifi, a.usb, a.port) == (b.wifi, b.usb, b.port);
    if run.is_some() == want.is_some() && run.as_ref().zip(want.as_ref()).is_none_or(|(r, w)| same(&r.cfg, w)) {
        return;
    }
    *run = None;
    SERVING.store(false, Ordering::SeqCst);
    let Some(cfg) = want else { return };
    PORT.store(cfg.port, Ordering::SeqCst);
    WIFI.store(cfg.wifi, Ordering::SeqCst);
    match server::start(cfg.port, cfg.wifi) {
        Ok(s) => {
            let port = cfg.port;
            *run = Some(begin(cfg, port, s));
        }
        Err(e) => {
            log::debug(&format!("sensor screen on port {}: {e}", cfg.port));
            *run = Some(Running { cfg: cfg.clone(), _server: None, _usb: None });
            drop(run);
            find_port(cfg);
        }
    }
}

fn begin(cfg: SensorsCfg, port: u16, server: server::Server) -> Running {
    PORT.store(port, Ordering::SeqCst);
    SERVING.store(true, Ordering::SeqCst);
    arrange::start_with_adareva();
    let usb = cfg.usb.then(|| usb::start(port));
    Running { cfg, _server: Some(server), _usb: usb }
}

fn find_port(cfg: SensorsCfg) {
    let _ = std::thread::Builder::new().name("sensor-port".into()).spawn(move || {
        for look in 0..OWN_LOOKS + OTHER_PORTS {
            std::thread::sleep(if look < OWN_LOOKS { PORT_LOOK } else { Duration::ZERO });
            let Ok(mut run) = RUN.lock() else { return };
            if !run.as_ref().is_some_and(|r| r._server.is_none() && r.cfg == cfg) {
                return;
            }
            let Some(port) = cfg.port.checked_add(look.saturating_sub(OWN_LOOKS - 1)) else { return };
            if let Ok(s) = server::start(port, cfg.wifi) {
                log::debug(&format!("sensor screen: on port {port} now"));
                *run = Some(begin(cfg, port, s));
                return;
            }
        }
    });
}

const PORT_LOOK: Duration = Duration::from_millis(500);
const OWN_LOOKS: u16 = 16;
const OTHER_PORTS: u16 = 20;

pub fn stop() {
    if let Ok(mut run) = RUN.lock() {
        *run = None;
    }
    SERVING.store(false, Ordering::SeqCst);
}

fn tell(event: AppEvent) {
    if let Some(tx) = TELL.get() {
        tx.send(event);
    }
}

pub fn rest_phones() {
    usb::rest();
}

pub fn wake_phones() {
    usb::wake();
}

pub fn serving() -> bool {
    SERVING.load(Ordering::SeqCst)
}

pub fn local_url() -> String {
    format!("http://localhost:{}/", PORT.load(Ordering::SeqCst))
}

pub fn on_wifi() -> bool {
    serving() && WIFI.load(Ordering::SeqCst)
}

#[cfg(test)]
pub fn pretend(port: Option<u16>) {
    SERVING.store(port.is_some(), Ordering::SeqCst);
    WIFI.store(port.is_some(), Ordering::SeqCst);
    PORT.store(port.unwrap_or(0), Ordering::SeqCst);
    PRETENDED.store(port.is_some(), Ordering::SeqCst);
}

#[cfg(test)]
static PRETENDED: AtomicBool = AtomicBool::new(false);

pub fn lan_ip() -> Option<Ipv4Addr> {
    #[cfg(test)]
    if PRETENDED.load(Ordering::SeqCst) {
        return Some(Ipv4Addr::new(192, 168, 1, 23));
    }
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
        _ => None,
    }
}

pub fn wifi_url() -> Option<String> {
    if !on_wifi() {
        return None;
    }
    lan_ip().map(|ip| format!("http://{ip}:{}/", PORT.load(Ordering::SeqCst)))
}

pub fn ticket_url() -> Option<String> {
    let url = wifi_url()?;
    guests::ticket().map(|word| format!("{url}qr?b={word}"))
}

pub const FONTS: &[(&str, &[u8])] = &[
    ("saira-latin-400.woff2", include_bytes!("fonts/saira-latin-400.woff2")),
    ("saira-latin-500.woff2", include_bytes!("fonts/saira-latin-500.woff2")),
    ("saira-latin-600.woff2", include_bytes!("fonts/saira-latin-600.woff2")),
    ("saira-latin-ext-400.woff2", include_bytes!("fonts/saira-latin-ext-400.woff2")),
    ("saira-latin-ext-500.woff2", include_bytes!("fonts/saira-latin-ext-500.woff2")),
    ("saira-latin-ext-600.woff2", include_bytes!("fonts/saira-latin-ext-600.woff2")),
    ("saira-condensed-latin-500.woff2", include_bytes!("fonts/saira-condensed-latin-500.woff2")),
    ("saira-condensed-latin-600.woff2", include_bytes!("fonts/saira-condensed-latin-600.woff2")),
    ("saira-condensed-latin-700.woff2", include_bytes!("fonts/saira-condensed-latin-700.woff2")),
    ("saira-condensed-latin-ext-500.woff2", include_bytes!("fonts/saira-condensed-latin-ext-500.woff2")),
    ("saira-condensed-latin-ext-600.woff2", include_bytes!("fonts/saira-condensed-latin-ext-600.woff2")),
    ("saira-condensed-latin-ext-700.woff2", include_bytes!("fonts/saira-condensed-latin-ext-700.woff2")),
    ("inter-latin-400.woff2", include_bytes!("fonts/inter-latin-400.woff2")),
    ("inter-latin-600.woff2", include_bytes!("fonts/inter-latin-600.woff2")),
    ("inter-latin-700.woff2", include_bytes!("fonts/inter-latin-700.woff2")),
    ("inter-latin-800.woff2", include_bytes!("fonts/inter-latin-800.woff2")),
    ("inter-latin-ext-400.woff2", include_bytes!("fonts/inter-latin-ext-400.woff2")),
    ("inter-latin-ext-600.woff2", include_bytes!("fonts/inter-latin-ext-600.woff2")),
    ("inter-latin-ext-700.woff2", include_bytes!("fonts/inter-latin-ext-700.woff2")),
    ("inter-latin-ext-800.woff2", include_bytes!("fonts/inter-latin-ext-800.woff2")),
];
pub const FONT_LICENCE: &str = include_str!("fonts/OFL.txt");

const LATIN: &str = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD";
const LATIN_EXT: &str = "U+0100-02BA,U+02BD-02C5,U+02C7-02CC,U+02CE-02D7,U+02DD-02FF,U+0304,U+0308,U+0329,U+1D00-1DBF,U+1E00-1E9F,U+1EF2-1EFF,U+2020,U+20A0-20AB,U+20AD-20C0,U+2113,U+2C60-2C7F,U+A720-A7FF";

fn font_faces() -> String {
    let mut css = String::new();
    for (name, _) in FONTS {
        let family = if name.starts_with("saira-condensed") {
            "Saira Condensed"
        } else if name.starts_with("inter") {
            "Inter"
        } else {
            "Saira"
        };
        let weight = &name[name.len() - 9..name.len() - 6];
        let range = if name.contains("-ext-") { LATIN_EXT } else { LATIN };
        css.push_str(&format!("@font-face{{font-family:'{family}';font-style:normal;font-weight:{weight};font-display:swap;src:url(/fonts/{name}) format('woff2');unicode-range:{range}}}\n"));
    }
    css
}

const SWAPS: &[(&str, &str)] = &[
    (
        "<link rel=\"preconnect\" href=\"https://fonts.googleapis.com\">\n<link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin>\n<link href=\"https://fonts.googleapis.com/css2?family=Inter:wght@400;600;700;800&family=Saira+Condensed:wght@500;600;700&family=Saira:wght@400;500;600&display=swap\" rel=\"stylesheet\">",
        "<link rel=\"manifest\" href=\"/manifest.webmanifest\" crossorigin=\"use-credentials\">\n<meta name=\"theme-color\" content=\"#03051a\">\n<meta name=\"mobile-web-app-capable\" content=\"yes\">\n<meta name=\"apple-mobile-web-app-capable\" content=\"yes\">\n<meta name=\"apple-mobile-web-app-status-bar-style\" content=\"black-translucent\">\n<meta name=\"apple-mobile-web-app-title\" content=\"Adareva\">\n<link rel=\"apple-touch-icon\" href=\"/icon.png\">\n<style>/*FONTS*/#cap{display:none!important}\n/*OLD*/</style>\n<script>/*NFG*/</script>",
    ),
    ("const SRC = Q.get('src');", "const SRC = Q.get('src') || '/sensors.json';"),
    (
        "</body>",
        "<script>/*PHONE*/</script>\n</body>",
    ),
];

const OLD_BROWSERS: &str = ".aura,.val,.spark{top:0;right:0;bottom:0;left:0}
.nfg header>:not(:last-child){margin-right:10px}
.nfg .chips>:not(:last-child){margin-right:6px}
.nfg .chip>b{margin-left:6px}.nfg .chip>.dot,.nfg .chip>.ldot{margin-right:6px}
.nfg .pan h2>small,.nfg .blk h2>small{margin-left:10px}
.nfg .led::before{margin-right:6px}
.nfg .lg>i{margin-right:6px}.nfg .lg>i+i{margin-left:16px}
.nfg .mini>b{margin-top:3px}
.nfg .card>:not(:last-child){margin-bottom:7px}
.nfg .vleds>:not(:last-child){margin-bottom:4px}
.nfg .pw>:not(:last-child){margin-bottom:2px}
.nfg .tc>:not(:last-child),.nfg .fan>:not(:last-child){margin-bottom:3px}
.nfg .pw .r2 .stack{margin-left:14px}
.nfg .tc>h3:not(:last-child){margin-bottom:4px}
.nfg .fan .fr>*+*{margin-left:5px}";

const FLEX_GAP_CHECK: &str = "
(function () {
  var d = document.createElement('div');
  d.style.cssText = 'display:flex;flex-direction:column;row-gap:1px;position:absolute;visibility:hidden';
  d.appendChild(document.createElement('div'));
  d.appendChild(document.createElement('div'));
  document.documentElement.appendChild(d);
  var gap = d.scrollHeight === 1;
  d.parentNode.removeChild(d);
  if (!gap) document.documentElement.className += ' nfg';
})();
";

const HEADING: &str = "<h1>Bilgisayar</h1>";

const ON_A_PHONE: &str = include_str!("phone.js");

pub const ICON: &[u8] = include_bytes!("icon.png");

fn pc_name() -> String {
    use windows::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
    let mut name = [0u16; 256];
    let mut len = name.len() as u32;
    let got = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut len) };
    let name = String::from_utf16_lossy(&name[..(len as usize).min(name.len())]);
    if got.is_ok() && !name.trim().is_empty() { name } else { "PC".into() }
}

const IN_TURKISH: &str = "<html lang=\"tr\">";

pub fn page() -> String {
    let mut p = PAGE.to_string();
    if !crate::i18n::is_turkish() {
        p = p.replacen(IN_TURKISH, "<html lang=\"en\">", 1);
    }
    for (from, to) in SWAPS {
        p = p.replacen(from, to, 1);
    }
    p = p.replacen(HEADING, &format!("<h1>{}</h1>", panel::esc(&pc_name())), 1);
    p.replacen("/*FONTS*/", &font_faces(), 1).replacen("/*OLD*/", OLD_BROWSERS, 1).replacen("/*NFG*/", FLEX_GAP_CHECK, 1).replacen("/*PHONE*/", &ON_A_PHONE.replacen("ADAREVA_VERSION", env!("ADAREVA_VERSION"), 1), 1)
}

pub fn manifest() -> String {
    serde_json::json!({
        "name": "Adareva",
        "short_name": "Adareva",
        "start_url": "/",
        "display": "fullscreen",
        "orientation": "any",
        "background_color": "#05060c",
        "theme_color": "#05060c",
        "icons": [{"src": "/icon.png", "sizes": "180x180", "type": "image/png"}],
    })
    .to_string()
}

struct Watch {
    last: Vec<String>,
    since: Instant,
    made: Option<(Instant, String)>,
    fps: Option<(Instant, serde_json::Value)>,
    quiet: Option<(Instant, bool)>,
    turned: HashSet<String>,
    itself: itself::Itself,
    phone: Option<Instant>,
    aside: bool,
}

impl Watch {
    fn new() -> Watch {
        Watch { last: Vec::new(), since: Instant::now(), made: None, fps: None, quiet: None, turned: HashSet::new(), itself: itself::Itself::default(), phone: None, aside: false }
    }

    fn watched(&self) -> bool {
        self.phone.is_some_and(|t| t.elapsed() < Duration::from_secs(10))
    }
}

fn this_pc() -> pc::Pc {
    let own = OWN.lock().ok().and_then(|o| o.clone()).unwrap_or_default();
    pc::now(&own)
}

const QUIET: Duration = Duration::from_secs(60);

fn say_quiet(quiet: &mut Option<(Instant, bool)>, state: &str, now: Instant) -> bool {
    if state != "waiting" {
        *quiet = None;
        return false;
    }
    let (since, said) = quiet.get_or_insert((now, false));
    !*said && now.saturating_duration_since(*since) >= QUIET && {
        *said = true;
        true
    }
}

const FPS_HOLD: Duration = Duration::from_secs(6);

fn hold_fps(v: &mut serde_json::Value, last: &mut Option<(Instant, serde_json::Value)>, now: Instant) {
    let rate = v.get("fps").and_then(|f| f.get("rate")).and_then(serde_json::Value::as_f64).filter(|r| *r > 0.0);
    if rate.is_some() {
        *last = Some((now, v["fps"].clone()));
        return;
    }
    match last {
        Some((at, fps)) if now.saturating_duration_since(*at) < FPS_HOLD => {
            if let serde_json::Value::Object(m) = v {
                m.insert("fps".into(), fps.clone());
            }
        }
        _ => *last = None,
    }
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

pub fn state_of(entries: usize, same_for: Duration, runs: impl FnOnce() -> bool, known: impl FnOnce() -> bool) -> &'static str {
    if entries == 0 {
        if runs() {
            "waiting"
        } else if known() {
            "closed"
        } else {
            "none"
        }
    } else if hwinfo::stale(same_for) {
        "stale"
    } else {
        "ok"
    }
}

fn readings(w: &mut Watch) -> (Vec<hwinfo::Entry>, &'static str) {
    let entries = hwinfo::read();
    let raws: Vec<String> = entries.iter().map(|e| e.raw.clone()).collect();
    if raws != w.last {
        w.last = raws;
        w.since = Instant::now();
    }
    w.turned.extend(panel::turning(&entries));
    let state = state_of(entries.len(), w.since.elapsed(), hwinfo::runs, hwinfo::known);
    if !w.aside
        && say_quiet(&mut w.quiet, state, Instant::now())
        && let Some(tx) = TELL.get()
    {
        tx.send(AppEvent::SensorsQuiet);
    }
    (entries, state)
}

fn all_now(w: &mut Watch, pc: &pc::Pc) -> (serde_json::Value, Vec<panel::Row>, Vec<hwinfo::Entry>, &'static str) {
    let (entries, state) = readings(w);
    let (mut value, mut rows) = panel::build(&entries, pc, &w.turned, state, &disks::heat);
    let tool = w.watched();
    if let serde_json::Value::Object(root) = &mut value {
        w.itself.fill(root, pc.card, state == "stale", tool);
        if let (Some((level, plugged)), Some(parts)) = (crate::controls::system::battery(), root.get_mut("pc").and_then(serde_json::Value::as_object_mut)) {
            parts.insert("bat".into(), level.into());
            parts.insert("plug".into(), plugged.into());
        }
    }
    panel::from_windows(&mut rows, &value, pc.tr);
    (value, rows, entries, state)
}

pub fn snapshot_json() -> String {
    if let Ok(mut guard) = WATCH.lock() {
        guard.get_or_insert_with(Watch::new).phone = Some(Instant::now());
    }
    snapshot()
}

fn snapshot() -> String {
    let Ok(mut guard) = WATCH.lock() else { return "{}".into() };
    let w = guard.get_or_insert_with(Watch::new);
    if let Some((at, json)) = &w.made
        && at.elapsed() < if crate::power::on_battery() { FRESH_SPARING } else { FRESH }
    {
        return json.clone();
    }
    let (mut value, ..) = all_now(w, &this_pc());
    hold_fps(&mut value, &mut w.fps, Instant::now());
    let json = value.to_string();
    w.made = Some((Instant::now(), json.clone()));
    json
}

pub fn values<const N: usize>(names: [&str; N]) -> [Option<f64>; N] {
    let all: serde_json::Value = serde_json::from_str(&snapshot()).unwrap_or_default();
    pick(&all, names)
}

const HEAT_EVERY: Duration = Duration::from_secs(10);
const HEAT_SPARING: Duration = Duration::from_secs(30);
const RED: u32 = 85;

static MIND: AtomicBool = AtomicBool::new(false);
static MINDER: Mutex<Option<std::thread::Thread>> = Mutex::new(None);

pub fn red() -> u32 {
    let light = OWN.lock().ok().and_then(|o| o.as_ref().map(|p| p.light.clone())).unwrap_or_default();
    if light.len() == 2 { light[1] } else { RED }
}

pub fn mind_heat(on: bool) {
    if MIND.swap(on, Ordering::SeqCst) == on || !on {
        return;
    }
    let Ok(mut minder) = MINDER.lock() else { return };
    if let Some(t) = &*minder {
        t.unpark();
        return;
    }
    let begun = std::thread::Builder::new().name("heat".into()).spawn(|| {
        let (mut cpu, mut card) = (heat::Heat::default(), heat::Heat::default());
        loop {
            if !MIND.load(Ordering::SeqCst) {
                (cpu, card) = Default::default();
                std::thread::park();
                continue;
            }
            std::thread::sleep(if crate::power::on_battery() { HEAT_SPARING } else { HEAT_EVERY });
            let red = red();
            let ([c, g], now) = (aside(["cpu.temp", "gpu.temp"]), Instant::now());
            for (part, temp, red, is_card) in [(&mut cpu, c, red, false), (&mut card, g, heat::CARD_RED, true)] {
                if let Some(most) = part.step(temp, red, now) {
                    log::debug(&format!("heat: {} {most} °C, red at {red}", if is_card { "graphics card" } else { "processor" }));
                    tell(AppEvent::Heat { card: is_card, most, red });
                }
            }
        }
    });
    *minder = begun.ok().map(|t| t.thread().clone());
}

pub fn aside<const N: usize>(names: [&str; N]) -> [Option<f64>; N] {
    let set = |on: bool| {
        if let Ok(mut w) = WATCH.lock() {
            w.get_or_insert_with(Watch::new).aside = on;
        }
    };
    set(true);
    let got = values(names);
    set(false);
    got
}

pub fn disk_heat() -> Vec<(String, f64)> {
    let all: serde_json::Value = serde_json::from_str(&snapshot()).unwrap_or_default();
    heat(&all)
}

fn fresh(all: &serde_json::Value) -> bool {
    all.get("hwinfo").and_then(serde_json::Value::as_str).is_some_and(|s| s != "stale")
}

fn heat(all: &serde_json::Value) -> Vec<(String, f64)> {
    if !fresh(all) {
        return Vec::new();
    }
    let disks = all.get("disks").and_then(serde_json::Value::as_array);
    let one = |d: &serde_json::Value| Some((d.get("n")?.as_str()?.split(':').next()?.to_string(), d.get("t")?.as_f64()?));
    disks.into_iter().flatten().filter_map(one).take(2).collect()
}

fn pick<const N: usize>(all: &serde_json::Value, names: [&str; N]) -> [Option<f64>; N] {
    let sends = fresh(all);
    names.map(|n| n.split('.').try_fold(all, |v, part| v.get(part)).and_then(serde_json::Value::as_f64).filter(|_| sends))
}

pub fn setup_page() -> String {
    let Ok(mut guard) = WATCH.lock() else { return String::new() };
    let w = guard.get_or_insert_with(Watch::new);
    w.phone = Some(Instant::now());
    let pc = this_pc();
    let (_, rows, entries, state) = all_now(w, &pc);
    panel::setup_page(&entries, &pc, &rows, state, (state == "waiting").then(arrange::gap), &arrange::found().missing)
}

pub fn records() -> String {
    let Ok(mut guard) = WATCH.lock() else { return String::new() };
    let w = guard.get_or_insert_with(Watch::new);
    let (_, rows, _, state) = all_now(w, &this_pc());
    said_of(&rows, state)
}

fn said_of(rows: &[panel::Row], state: &str) -> String {
    let group = |r: &panel::Row| if crate::i18n::is_turkish() { r.group.0 } else { r.group.1 };
    let what = |r: &panel::Row| if r.field.is_empty() { group(r).to_string() } else { r.what.clone() };
    let mut out: Vec<String> = rows.iter().filter_map(|r| r.from.first().map(|(k, v)| format!("{}: {v} ({k})", what(r)))).collect();
    let none: Vec<String> = rows.iter().filter(|r| r.from.is_empty() && !r.waits).map(what).collect();
    if !none.is_empty() {
        out.push(format!("–: {}", none.join(", ")));
    }
    out.push(format!("HWiNFO: {state}"));
    out.join("\n")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub of: String,
    pub kind: ThingKind,
    pub plain: String,
    pub own: String,
    pub what: String,
    pub now: String,
    pub left_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThingKind {
    Fan,
    Disk,
    Memory,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub pc: pc::Pc,
    pub hwinfo: &'static str,
    pub sends: usize,
    pub gap: Option<arrange::Gap>,
    pub set_up: arrange::Found,
    pub things: Vec<Thing>,
    pub cpu_max: Option<f64>,
}

pub fn overview(own: &PcCfg) -> Overview {
    let Ok(mut guard) = WATCH.lock() else { return Overview::default() };
    let w = guard.get_or_insert_with(Watch::new);
    let pc = pc::now(own);
    let (entries, hwinfo) = readings(w);
    let things = things(&entries, &pc, &w.turned, &disks::heat);
    let cpu_max = panel::cpu_limit(&entries).or_else(|| watts::most(&pc.cpu));
    Overview { pc, hwinfo, sends: entries.len(), gap: (hwinfo == "waiting").then(arrange::gap), set_up: arrange::found(), things, cpu_max }
}

fn things(entries: &[hwinfo::Entry], pc: &pc::Pc, turned: &HashSet<String>, heat: &dyn Fn(char) -> Option<disks::Heat>) -> Vec<Thing> {
    let own = |name: Option<(usize, &str)>| name.map(|(_, n)| n.to_string()).unwrap_or_default();
    let degrees = |t: f64| format!("{t:.0}°");
    let fans = panel::fans(entries, pc, turned).into_iter().enumerate().map(|(i, f)| {
        let label = f.from.label.trim().to_string();
        Thing { kind: ThingKind::Fan, own: own(pc.own.named(&label)), what: label.clone(), of: label, plain: f.plain, now: format!("{:.0}", f.rpm), left_out: i >= panel::FANS }
    });
    let disks = panel::disks(entries, pc, heat).into_iter().enumerate().map(|(i, d)| {
        let of = d.letter.to_string();
        let model = pc.drives.iter().find(|x| x.letter == d.letter).map(|x| x.model.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        Thing { kind: ThingKind::Disk, own: own(pc.own.named(&of)), of, plain: d.plain, what: model, now: d.temp.map(degrees).unwrap_or_default(), left_out: i >= panel::DISKS }
    });
    let sticks = panel::sticks(entries, pc).into_iter().map(|d| {
        let of = d.of().to_string();
        let stick = pc.sticks.iter().enumerate().find(|(i, s)| s.name(i + 1) == d.plain).map(|(_, s)| s);
        let what = stick.filter(|s| !s.model.is_empty()).map(|s| format!("{} · {:.0} GB", s.model, s.gb)).unwrap_or_default();
        Thing { kind: ThingKind::Memory, own: own(pc.own.found_in(&d.from.sensor)), of, what, now: degrees(d.temp), plain: d.plain, left_out: false }
    });
    fans.chain(disks).chain(sticks).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_has_none_of_the_users_names() {
        let row = |field, group, what: &str, from: &[(&str, &str)]| panel::Row { field, group, what: what.into(), from: from.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), ..panel::Row::default() };
        let rows = [
            row("cpu.temp", ("İşlemci", "Processor"), "CPU temperature", &[("CPU [#0]: Intel Core i5: Enhanced › CPU Package", "41 °C")]),
            row("", ("Diskler", "Disks"), "Ada's films", &[("S.M.A.R.T.: Samsung SSD 990 PRO 2TB › Drive Temperature", "38 °C")]),
            row("fps.rate", ("Oyun (PresentMon)", "Games (PresentMon)"), "Frame rate", &[]),
        ];
        assert_eq!(said_of(&rows, "ok"), "CPU temperature: 41 °C (CPU [#0]: Intel Core i5: Enhanced › CPU Package)\nDisks: 38 °C (S.M.A.R.T.: Samsung SSD 990 PRO 2TB › Drive Temperature)\n–: Frame rate\nHWiNFO: ok");
    }

    #[test]
    fn the_task_manager_gets_no_old_readings() {
        for state in ["ok", "closed", "none"] {
            let now = serde_json::json!({ "hwinfo": state, "cpu": { "temp": 41.0 }, "throttle": false });
            assert_eq!(pick(&now, ["cpu.temp", "cpu.power", "gpu.temp", "throttle"]), [Some(41.0), None, None, None]);
        }
        let old = serde_json::json!({ "hwinfo": "stale", "cpu": { "temp": 41.0 } });
        assert_eq!(pick(&old, ["cpu.temp"]), [None]);
        assert_eq!(pick(&serde_json::Value::Null, ["cpu.temp"]), [None]);
        let two = serde_json::json!({ "hwinfo": "ok", "disks": [{ "n": "C: Windows", "t": 41.0 }, { "n": "D: Games", "t": null }, { "n": "E: Films", "t": 33.5 }] });
        assert_eq!(heat(&two), [("C".to_string(), 41.0), ("E".to_string(), 33.5)]);
    }

    #[test]
    fn every_change_to_the_panel_finds_its_line() {
        for (from, _) in SWAPS {
            assert_eq!(PAGE.matches(from).count(), 1, "the panel changed: {from}");
        }
        assert_eq!(PAGE.matches(HEADING).count(), 1, "the panel changed: {HEADING}");
        assert_eq!(PAGE.matches(IN_TURKISH).count(), 1, "the panel changed: {IN_TURKISH}");
        let p = page();
        assert!(!p.contains("fonts.googleapis.com"), "no fonts from the internet");
        assert!(p.contains("@font-face{font-family:'Saira Condensed'"));
        assert!(p.contains("|| '/sensors.json'"));
        assert!(p.contains("navigator.wakeLock"));
        assert!(p.contains(&format!("version = '{}'", env!("ADAREVA_VERSION"))));
        assert_eq!(p.matches("</body>").count(), 1);
        assert!(p.contains(".aura,.val,.spark{top:0;right:0;bottom:0;left:0}"), "for browsers without inset");
        assert!(p.contains("className += ' nfg'"), "flex gap is checked");
        assert!(!p.contains("/*OLD*/") && !p.contains("/*NFG*/") && !p.contains("/*FONTS*/") && !p.contains("/*PHONE*/"));
        let old = p.find(".nfg .card").unwrap();
        assert!(old < p.find(".card{padding:14px 18px").unwrap(), "before the panel's own rules, which win where they speak");
    }

    #[test]
    fn the_heading_is_this_pcs_own_name() {
        let name = pc_name();
        assert!(!name.trim().is_empty());
        let p = page();
        assert!(p.contains(&format!("<h1>{}</h1>", panel::esc(&name))));
        assert!(!p.contains(HEADING) || name == "Bilgisayar");
    }

    #[test]
    fn a_game_frame_rate_outlasts_a_moment_without_one() {
        use serde_json::json;
        let t0 = Instant::now();
        let mut last = None;
        let mut v = json!({ "fps": { "rate": 160.0, "time": 6.2 } });
        hold_fps(&mut v, &mut last, t0);
        let mut gone = json!({ "cpu": { "temp": 70.0 } });
        hold_fps(&mut gone, &mut last, t0 + Duration::from_secs(2));
        assert_eq!(gone["fps"]["rate"], 160.0, "kept for a moment");
        let mut zero = json!({ "fps": { "rate": 0.0 } });
        hold_fps(&mut zero, &mut last, t0 + Duration::from_secs(4));
        assert_eq!(zero["fps"]["rate"], 160.0, "0 is no reading");
        let mut later = json!({ "cpu": { "temp": 60.0 } });
        hold_fps(&mut later, &mut last, t0 + Duration::from_secs(7));
        assert!(later.get("fps").is_none(), "the game has ended");
        assert!(last.is_none());
    }

    #[test]
    fn every_font_is_named_with_its_weight() {
        let css = font_faces();
        assert_eq!(css.matches("@font-face").count(), FONTS.len());
        assert!(css.contains("font-family:'Saira';font-style:normal;font-weight:400"));
        assert!(css.contains("font-family:'Saira Condensed';font-style:normal;font-weight:700"));
        assert!(css.contains("font-family:'Inter';font-style:normal;font-weight:800"), "the new styles' font");
        assert!(FONT_LICENCE.contains("The Inter Project Authors"), "Inter's copyright with the licence");
        assert!(FONTS.iter().all(|(_, b)| b.starts_with(b"wOF2")), "woff2 files");
    }

    #[test]
    fn the_island_says_once_that_hwinfo_gives_nothing() {
        let (mut quiet, t0) = (None, Instant::now());
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut say = |state: &str, s: u64| say_quiet(&mut quiet, state, at(s));
        assert!(!say("waiting", 0) && !say("waiting", 59), "it may be starting");
        assert!(say("waiting", 61) && !say("waiting", 62) && !say("waiting", 600));
        assert!(!say("ok", 601) && !say("waiting", 602) && !say("waiting", 650) && say("waiting", 663), "and again the next time");
        assert!(!say("closed", 700) && !say("closed", 900));
    }

    #[test]
    fn a_snapshot_says_whether_hwinfo_sends() {
        let not = || -> bool { unreachable!() };
        assert_eq!(state_of(0, Duration::ZERO, || true, not), "waiting", "its sensors window isn't open");
        assert_eq!(state_of(0, Duration::ZERO, || false, || true), "closed");
        assert_eq!(state_of(0, Duration::ZERO, || false, || false), "none", "it has never been on this PC");
        assert_eq!(state_of(12, Duration::from_secs(3), not, not), "ok");
        assert_eq!(state_of(12, Duration::from_secs(90), not, not), "stale");
    }

    #[test]
    fn a_pc_without_hwinfo_still_has_a_panel() {
        let mut w = Watch::new();
        let (v, rows, ..) = all_now(&mut w, &pc::now(&PcCfg::default()));
        assert!(v["ram"]["used"].as_f64().is_some_and(|gb| gb > 0.0) && v["hwinfo"].is_string());
        let ram = rows.iter().find(|r| r.field == "ram.used").unwrap();
        assert!(ram.from.iter().any(|(from, said)| from == "Windows" && said.ends_with(" GB")), "{ram:?}");
    }

    #[test]
    fn the_manifest_opens_full_screen() {
        let m: serde_json::Value = serde_json::from_str(&manifest()).unwrap();
        assert_eq!(m["display"], "fullscreen");
        assert_eq!(m["start_url"], "/");
    }
}
