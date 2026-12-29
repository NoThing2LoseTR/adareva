use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::disks::{self, Drive, Heat};
use super::arrange::Gap;
use super::hwinfo::{Entry, parse_number, short_name, split_value};
use super::pc::Pc;
use super::smbios;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    Same,
    Ghz,
    Gb,
    Mbps,
    Flag,
}

pub type Said = (&'static str, &'static str);

pub struct Rule {
    pub field: &'static str,
    pub what: Said,
    pub own: &'static str,
    pub sensors: &'static [&'static str],
    pub labels: &'static [&'static str],
    pub units: &'static [&'static str],
    pub conv: Conv,
    pub sum: bool,
    pub avoid: &'static [&'static str],
    pub hint: Said,
    pub note: Said,
}

const fn rule(field: &'static str, what: Said, own: &'static str, sensors: &'static [&'static str], labels: &'static [&'static str], units: &'static [&'static str], conv: Conv, hint: Said) -> Rule {
    Rule { field, what, own, sensors, labels, units, conv, sum: false, avoid: &[], hint, note: ("", "") }
}

impl Rule {
    const fn sum(mut self) -> Self {
        self.sum = true;
        self
    }
    const fn avoid(mut self, sensors: &'static [&'static str]) -> Self {
        self.avoid = sensors;
        self
    }
    const fn note(mut self, note: Said) -> Self {
        self.note = note;
        self
    }
}

const CPU: &[&str] = &["CPU ["];
const GPU: &[&str] = &["GPU ["];
const ANY: &[&str] = &[];
const SYSTEM: &[&str] = &["Sistem", "System"];
const NET: &[&str] = &["Ağ:", "Network"];
const C: &[&str] = &["°C"];
const PCT: &[&str] = &["%"];
const W: &[&str] = &["W"];
const V: &[&str] = &["V"];
const RPM: &[&str] = &["RPM"];
const MHZ: &[&str] = &["MHz", "GHz"];
const MB: &[&str] = &["MB", "GB"];
const RATE: &[&str] = &["KB/s", "MB/s", "B/s", "Mbps", "Mbit/s"];
const SMART: &[&str] = &["S.M.A.R.T."];
const DESKTOP: &[&str] = &["[dwm.exe]", "[explorer.exe]", "[adareva.exe]"];

pub const RULES: &[Rule] = &[
    rule("cpu.temp", ("İşlemci sıcaklığı", "CPU temperature"), "İşlemci sıcaklık", CPU, &["CPU Tümü", "CPU Package", "CPU (Tctl/Tdie)", "CPU Tctl/Tdie*", "CPU (Tctl)", "CPU Die (average)"], C, Conv::Same, ("CPU Tümü", "CPU Package · AMD: CPU (Tctl/Tdie)")),
    rule("cpu.hot", ("En sıcak çekirdek", "Hottest core"), "İşlemci en sıcak", CPU, &["Çekirdek Maksimum", "Core Max", "CPU Core Max", "CPU CCD1 (Tdie)", "CPU Die (average)"], C, Conv::Same, ("Çekirdek Maksimum", "Core Max · AMD: CPU CCD1 (Tdie)")),
    rule("cpu.load", ("İşlemci yükü", "CPU load"), "İşlemci yük", CPU, &["Toplam CPU Kullanımı", "Total CPU Usage"], PCT, Conv::Same, ("Toplam CPU Kullanımı", "Total CPU Usage")),
    rule("cpu.thread", ("En yoğun iş parçacığı", "Busiest thread"), "İşlemci en yoğun", CPU, &["Maksimum CPU/İş parçacığı Kullanımı", "Max CPU/Thread Usage"], PCT, Conv::Same, ("Maksimum CPU/İş parçacığı Kullanımı", "Max CPU/Thread Usage")),
    rule("cpu.power", ("İşlemci gücü", "CPU power"), "İşlemci güç", CPU, &["CPU Tüm Güç Tüketimi", "CPU Package Power", "CPU PPT"], W, Conv::Same, ("CPU Tüm Güç Tüketimi", "CPU Package Power")),
    rule("cpu.clock", ("İşlemci saati", "CPU clock"), "İşlemci saat", CPU, &["P-core 0 Saati*", "P-core 0 Clock*", "P-core * Saati", "Core 0 Clock*", "Çekirdek 0 Saati*", "Çekirdek Saatler*", "P-core Clocks*", "Core Clocks*"], MHZ, Conv::Ghz, ("P-core 0 Saati", "P-core 0 Clock · Core 0 Clock")),
    rule("cpu.eClock", ("E çekirdek saati", "E-core clock"), "E çekirdek saat", CPU, &["E-core * Saati*", "E-core * Clock*", "E-core Clocks*"], MHZ, Conv::Ghz, ("E-core 8 Saati", "E-core 8 Clock")),
    rule("cpu.vrm", ("VRM sıcaklığı", "VRM temperature"), "VRM", ANY, &["VRM", "VRM Temperature", "VRM MOS", "VR VCC Sıcaklık (SVID)", "VR VCC Temperature (SVID)"], C, Conv::Same, ("VR VCC Sıcaklık (SVID)", "VRM · VR VCC Temperature (SVID)")),
    rule("cpu.vcore", ("Çekirdek gerilimi", "Core voltage"), "İşlemci voltaj", ANY, &["Vcore", "CPU Core Voltage*", "Core VIDs*", "VR VCC Voltage (SVID)"], V, Conv::Same, ("Vcore", "Vcore · CPU Core Voltage")),
    rule("cpu.lim.thermal", ("İşlemci ısıl kısma", "CPU thermal throttling"), "İşlemci ısıl kısma", CPU, &["Paket/Halka Termal Kısma", "Package/Ring Thermal Throttling", "Çekirdek Termal Kısma*", "Core Thermal Throttling*", "Thermal Throttling*"], ANY, Conv::Flag, ("Paket/Halka Termal Kısma", "Package/Ring Thermal Throttling")),
    rule("cpu.lim.power", ("İşlemci güç sınırı", "CPU power limit"), "İşlemci güç sınırı", CPU, &["Paket/Halka Güç Sınırı Aşıldı", "Package/Ring Power Limit Exceeded", "Çekirdek Güç Sınırı Aşıldı*", "Core Power Limit Exceeded*"], ANY, Conv::Flag, ("Paket/Halka Güç Sınırı Aşıldı", "Package/Ring Power Limit Exceeded")),
    rule("cpu.lim.current", ("İşlemci akım sınırı", "CPU current limit"), "İşlemci akım sınırı", CPU, &["IA: Elektrik Tasarım Noktası*", "IA: Electrical Design Point*", "IA: VR TDC"], ANY, Conv::Flag, ("IA: Elektrik Tasarım Noktası", "IA: Electrical Design Point")),
    rule("gpu.temp", ("Ekran kartı sıcaklığı", "GPU temperature"), "Ekran kartı sıcaklık", GPU, &["GPU Sıcaklığı", "GPU Temperature"], C, Conv::Same, ("GPU Sıcaklığı", "GPU Temperature")),
    rule("gpu.hot", ("Ekran kartı sıcak nokta", "GPU hot spot"), "Ekran kartı sıcak nokta", GPU, &["GPU Sıcak Nokta Sıcaklığı", "GPU Hot Spot Temperature", "GPU Hotspot Temperature"], C, Conv::Same, ("GPU Sıcak Nokta Sıcaklığı", "GPU Hot Spot Temperature")),
    rule("gpu.mem", ("Ekran kartı bellek sıcaklığı", "GPU memory temperature"), "Ekran kartı bellek sıcaklık", GPU, &["GPU Bellek Bağlantı Sıcaklığı", "GPU Memory Junction Temperature", "GPU Memory Temperature"], C, Conv::Same, ("GPU Bellek Bağlantı Sıcaklığı", "GPU Memory Junction Temperature")),
    rule("gpu.load", ("Ekran kartı yükü", "GPU load"), "Ekran kartı yük", GPU, &["GPU Çekirdek Yükü", "GPU Core Load", "GPU Utilization", "GPU D3D Kullanımı", "GPU D3D Usage"], PCT, Conv::Same, ("GPU Çekirdek Yükü", "GPU Core Load · AMD: GPU Utilization")),
    rule("gpu.memLoad", ("Ekran kartı bellek yükü", "GPU memory load"), "Ekran kartı bellek yük", GPU, &["GPU Bellek Denetleyici Yükü", "GPU Memory Controller Load"], PCT, Conv::Same, ("GPU Bellek Denetleyici Yükü", "GPU Memory Controller Load")),
    rule("gpu.power", ("Ekran kartı gücü", "GPU power"), "Ekran kartı güç", GPU, &["GPU Güç Tüketimi", "GPU Power", "Total Board Power*", "Total Graphics Power*", "GPU Board Power", "GPU ASIC Power"], W, Conv::Same, ("GPU Güç Tüketimi", "GPU Power · AMD: Total Board Power (TBP)")),
    rule("gpu.clock", ("Ekran kartı saati", "GPU clock"), "Ekran kartı saat", GPU, &["GPU Saati", "GPU Clock", "GPU Clock (Effective)"], MHZ, Conv::Same, ("GPU Saati", "GPU Clock")),
    rule("gpu.vram", ("Kullanılan ekran belleği", "GPU memory in use"), "Ekran kartı VRAM", GPU, &["Ayrılan GPU Belleği", "GPU Memory Allocated", "GPU D3D Bellek Ayrılmış", "GPU D3D Memory Dedicated", "GPU Memory Used", "GPU Memory Usage"], MB, Conv::Gb, ("Ayrılan GPU Belleği", "GPU Memory Allocated · AMD: GPU Memory Usage")),
    rule("gpu.fan", ("Ekran kartı fanı (%)", "GPU fan (%)"), "Ekran kartı fan", GPU, &["GPU Fanlar1", "GPU Fan", "GPU Fan1", "GPU Fan 1", "GPU Fan PWM"], PCT, Conv::Same, ("GPU Fanlar1", "GPU Fan1 · AMD: GPU Fan PWM")).note(("iki tane var: % olanı", "there are two: the one in %")),
    rule("gpu.v12", ("Ekran kartı 12 V girişi", "GPU 12 V input"), "Ekran kartı 12V", GPU, &["GPU 12VHPWR Voltaj", "GPU 16-pin HVPWR Voltage", "GPU 12VHPWR Voltage", "GPU 16-pin*Voltage", "GPU PCIe +12V Giriş gerilimi", "GPU PCIe +12V Input Voltage"], V, Conv::Same, ("GPU 12VHPWR Voltaj", "GPU 16-pin HVPWR Voltage")),
    rule("gpu.lim.power", ("Ekran kartı güç sınırı", "GPU power limit"), "Ekran kartı güç sınırı", GPU, &["Performans Sınırı - Güç Tüketimi", "Performance Limit - Power"], ANY, Conv::Flag, ("Performans Sınırı - Güç Tüketimi", "Performance Limit - Power")),
    rule("gpu.lim.thermal", ("Ekran kartı ısı sınırı", "GPU thermal limit"), "Ekran kartı ısı sınırı", GPU, &["Performans Sınırı - Termal", "Performance Limit - Thermal"], ANY, Conv::Flag, ("Performans Sınırı - Termal", "Performance Limit - Thermal")),
    rule("gpu.lim.voltage", ("Ekran kartı gerilim sınırı", "GPU voltage limit"), "Ekran kartı voltaj sınırı", GPU, &["Performans Sınırı - Güvenilirlik Gerilimi", "Performance Limit - Reliability Voltage", "Performans Sınırı - Maksimum Çalışma Gerilimi", "Performance Limit - Max Operating Voltage"], ANY, Conv::Flag, ("Performans Sınırı - Güvenilirlik Gerilimi", "Performance Limit - Reliability Voltage")),
    rule("fps.rate", ("Kare hızı (FPS)", "Frame rate (FPS)"), "Kare hızı", ANY, &["Kare Hızı Presented (avg)", "Framerate Presented (avg)", "Framerate (Presented)", "Kare Hızı Displayed (avg)", "Framerate Displayed (avg)", "Framerate (Displayed)", "Framerate", "Frames Per Second"], ANY, Conv::Same, ("PresentMon › Kare Hızı Presented (avg)", "PresentMon › Framerate Presented (avg)")).avoid(DESKTOP),
    rule("fps.time", ("Kare süresi", "Frame time"), "Kare süresi", ANY, &["Frame Time Presented (avg)", "Kare Süresi Presented (avg)", "Frame Time (Presented)", "Frametime"], &["ms"], Conv::Same, ("PresentMon › Frame Time Presented (avg)", "PresentMon › Frame Time Presented (avg)")).avoid(DESKTOP),
    rule("ram.used", ("Kullanılan bellek", "Memory in use"), "Bellek kullanılan", SYSTEM, &["Kullanılan Fiziksel Bellek", "Physical Memory Used"], MB, Conv::Gb, ("Kullanılan Fiziksel Bellek", "Physical Memory Used")),
    rule("mb.pch", ("Yonga seti sıcaklığı", "Chipset temperature"), "Yonga seti", ANY, &["PCH", "PCH Sıcaklık", "Chipset", "PCH Temperature"], C, Conv::Same, ("PCH", "PCH · Chipset")),
    rule("mb.v12", ("Anakart +12 V", "Mainboard +12 V"), "Anakart 12V", ANY, &["+12V", "12V"], V, Conv::Same, ("+12V", "+12V")),
    rule("mb.v5", ("Anakart +5 V", "Mainboard +5 V"), "Anakart 5V", ANY, &["+5V", "5V"], V, Conv::Same, ("+5V", "+5V")),
    rule("mb.v33", ("Anakart +3,3 V", "Mainboard +3.3 V"), "Anakart 3.3V", ANY, &["3VCC", "+3.3V", "3.3V"], V, Conv::Same, ("3VCC", "3VCC · +3.3V")),
    rule("net.down", ("İndirme hızı", "Download speed"), "İndirme hızı", NET, &["Mevcut İndirme oranı", "Current DL rate"], RATE, Conv::Mbps, ("Mevcut İndirme oranı", "Current DL rate")).sum(),
    rule("net.up", ("Yükleme hızı", "Upload speed"), "Yükleme hızı", NET, &["Mevcut Yükleme oranı", "Current UP rate"], RATE, Conv::Mbps, ("Mevcut Yükleme oranı", "Current UP rate")).sum(),
    rule("net.totDown", ("Toplam indirilen", "Downloaded in all"), "Toplam indirilen", NET, &["Toplam İndirilen", "Total DL"], MB, Conv::Gb, ("Toplam İndirilen", "Total DL")).sum(),
    rule("net.totUp", ("Toplam yüklenen", "Uploaded in all"), "Toplam yüklenen", NET, &["Toplam Yüklenen", "Total UP"], MB, Conv::Gb, ("Toplam Yüklenen", "Total UP")).sum(),
    rule("whea", ("Donanım hataları (WHEA)", "Hardware errors (WHEA)"), "WHEA", &["WHEA"], &["Toplam Hata", "Total Errors"], ANY, Conv::Same, ("Windows Hardware Errors (WHEA) › Toplam Hata", "Windows Hardware Errors (WHEA) › Total Errors")),
];

fn watched(sensor: &str) -> bool {
    let exe = sensor.trim_end().strip_suffix(']').and_then(|s| s.rsplit_once('['));
    exe.is_some_and(|(_, exe)| crate::window::foreground::is_video_app(exe.trim()))
}

pub fn label_is(label: &str, pattern: &str) -> bool {
    let l = label.trim().to_lowercase();
    let p = pattern.to_lowercase();
    if !p.contains('*') {
        return l == p;
    }
    let parts: Vec<&str> = p.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !l.starts_with(first) || !l.ends_with(last) || l.len() < first.len() + last.len() {
        return false;
    }
    let mut at = first.len();
    let end = l.len() - last.len();
    for part in &parts[1..parts.len() - 1] {
        match l[at..end].find(part) {
            Some(i) => at += i + part.len(),
            None => return false,
        }
    }
    true
}

fn unit_ok(e: &Entry, units: &[&str]) -> bool {
    units.is_empty() || {
        let (_, unit) = split_value(&e.value);
        units.iter().any(|u| unit.eq_ignore_ascii_case(u))
    }
}

fn sensor_ok(e: &Entry, sensors: &[&str]) -> bool {
    sensors.is_empty() || e.sensors().any(|s| { let s = s.to_lowercase(); sensors.iter().any(|w| s.contains(&w.to_lowercase())) })
}

fn is(e: &Entry, pattern: &str) -> bool {
    e.labels().any(|l| label_is(l, pattern))
}

pub fn letters_in(sensor: &str) -> Vec<char> {
    let Some(inside) = sensor.trim_end().strip_suffix(']').and_then(|s| s.rfind('[').map(|i| &s[i + 1..])) else { return Vec::new() };
    let letters: Vec<Option<char>> = inside
        .split([',', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.strip_suffix(':')?.chars();
            c.next().filter(|l| l.is_ascii_alphabetic() && c.next().is_none()).map(|l| l.to_ascii_uppercase())
        })
        .collect();
    letters.into_iter().collect::<Option<Vec<char>>>().unwrap_or_default()
}

fn rank(sensor: &str) -> i32 {
    let s = sensor.to_lowercase();
    let said = if s.contains("dgpu [") { 4 } else if s.contains("igpu [") { -4 } else { 0 };
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    let named = if has(&["nvidia", "geforce", "radeon rx", "radeon pro", " arc "]) {
        2
    } else if has(&["uhd", "iris", "hd graphics", "radeon(tm)", "radeon graphics", "vega"]) {
        -2
    } else {
        0
    };
    said + named
}

fn card_of(sensor: &str) -> &str {
    sensor.find(']').map_or(sensor, |i| &sensor[..=i])
}

pub fn main_card(entries: &[Entry]) -> Option<&str> {
    let mut best: Option<(&str, i32)> = None;
    for e in entries.iter().filter(|e| sensor_ok(e, GPU)) {
        let r = rank(&e.sensor);
        if best.is_none_or(|(_, b)| r > b) {
            best = Some((&e.sensor, r));
        }
    }
    best.map(|(s, _)| card_of(s))
}

pub fn matches<'a>(entries: &'a [Entry], rule: &Rule) -> Vec<&'a Entry> {
    find(entries, rule, true)
}

pub fn ticked<'a>(entries: &'a [Entry], rule: &Rule) -> Vec<&'a Entry> {
    find(entries, rule, false)
}

fn find<'a>(entries: &'a [Entry], rule: &Rule, leave_aside: bool) -> Vec<&'a Entry> {
    let usable = |e: &Entry| {
        let s = e.sensor.to_lowercase();
        !leave_aside || rule.avoid.is_empty() || !(watched(&s) || rule.avoid.iter().any(|a| s.contains(&a.to_lowercase())))
    };
    let own_name = rule.own.to_lowercase();
    let own: Vec<&Entry> = entries.iter().filter(|e| e.label.trim().to_lowercase() == own_name && usable(e)).collect();
    if !own.is_empty() {
        return if rule.sum { own } else { own.into_iter().take(1).collect() };
    }
    let card = if rule.sensors == GPU { main_card(entries) } else { None };
    let fits = |e: &&Entry| sensor_ok(e, rule.sensors) && unit_ok(e, rule.units) && usable(e) && card.is_none_or(|c| card_of(&e.sensor) == c);
    if rule.sum {
        return entries.iter().filter(fits).filter(|e| rule.labels.iter().any(|p| is(e, p))).collect();
    }
    for pattern in rule.labels {
        if let Some(e) = entries.iter().filter(fits).find(|e| is(e, pattern)) {
            return vec![e];
        }
    }
    Vec::new()
}

fn says_yes(text: &str) -> bool {
    matches!(text.trim().to_lowercase().as_str(), "yes" | "evet" | "true" | "on")
}

pub fn number(e: &Entry, conv: Conv) -> Option<f64> {
    let (text, unit) = split_value(&e.value);
    let raw = parse_number(&e.raw);
    let u = unit.to_ascii_lowercase();
    let v = match conv {
        Conv::Flag => {
            let yes = raw.map(|r| r > 0.5).unwrap_or_else(|| says_yes(&text) || says_yes(&e.raw));
            return Some(if yes { 1.0 } else { 0.0 });
        }
        Conv::Same => raw?,
        Conv::Ghz => match u.as_str() {
            "ghz" => raw?,
            _ => raw? / 1000.0,
        },
        Conv::Gb => match u.as_str() {
            "gb" => raw?,
            "kb" => raw? / 1_048_576.0,
            "tb" => raw? * 1024.0,
            _ => raw? / 1024.0,
        },
        Conv::Mbps => match u.as_str() {
            "mb/s" => raw? * 8.388_608,
            "b/s" => raw? * 8.0 / 1_000_000.0,
            "mbps" | "mbit/s" => raw?,
            _ => raw? * 0.008_192,
        },
    };
    Some(v)
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn put(root: &mut Map<String, Value>, path: &str, v: Value) {
    let mut parts = path.split('.').peekable();
    let mut map = root;
    while let Some(p) = parts.next() {
        if parts.peek().is_none() {
            map.insert(p.to_string(), v);
            return;
        }
        let next = map.entry(p.to_string()).or_insert_with(|| Value::Object(Map::new()));
        if !next.is_object() {
            *next = Value::Object(Map::new());
        }
        let Value::Object(m) = next else { return };
        map = m;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Pump,
    Cpu,
    Case,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fan<'a> {
    pub name: String,
    pub plain: String,
    pub kind: Kind,
    pub rpm: f64,
    pub from: &'a Entry,
}

pub const FANS: usize = 6;

pub fn key(e: &Entry) -> String {
    format!("{} › {}", e.sensor, e.label.trim())
}

pub fn fan_entries(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
    entries.iter().filter(|e| unit_ok(e, RPM) && !sensor_ok(e, GPU))
}

pub fn turning(entries: &[Entry]) -> impl Iterator<Item = String> {
    fan_entries(entries).filter(|e| parse_number(&e.raw).is_some_and(|r| r > 0.0)).map(key)
}

fn kind_of(label: &str) -> Kind {
    let l = label.trim().to_lowercase();
    if l.contains("pump") || l.contains("pompa") {
        Kind::Pump
    } else if l.starts_with("cpu") || l.starts_with("işlemci") {
        Kind::Cpu
    } else {
        Kind::Case
    }
}

fn fan_name(label: &str, kind: Kind, tr: bool) -> Option<String> {
    let l = label.trim().to_lowercase();
    let digits: String = l.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    let word = l.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '_' || c == '#');
    let is = |all: &[&str]| all.contains(&word);
    let plain = match kind {
        Kind::Pump if is(&["aio pompa", "aio pump", "pump", "pompa", "w_pump+", "aio_pump", "pump fan", "water pump"]) => Some(if tr { "Pompa" } else { "Pump" }),
        Kind::Cpu if is(&["cpu", "cpu fan", "cpu_fan"]) => Some(if tr { "İşlemci" } else { "CPU" }),
        Kind::Case if is(&["şasi", "chassis", "chassis fan", "cha_fan", "cha fan", "sys_fan", "sys fan", "system", "system fan", "case", "case fan"]) => Some(if tr { "Kasa" } else { "Case" }),
        _ => None,
    };
    plain.map(|p| if kind == Kind::Case && !digits.is_empty() { format!("{p} {digits}") } else { p.to_string() })
}

pub fn fans<'a>(entries: &'a [Entry], pc: &Pc, turned: &HashSet<String>) -> Vec<Fan<'a>> {
    let mut all: Vec<(usize, Fan)> = Vec::new();
    for e in fan_entries(entries) {
        let Some(rpm) = number(e, Conv::Same) else { continue };
        if rpm <= 0.0 && !turned.contains(&key(e)) {
            continue;
        }
        let kind = e.labels().map(kind_of).min().unwrap_or(Kind::Case);
        let known = e.labels().find_map(|l| fan_name(l, kind, pc.tr));
        let plain = known.unwrap_or_else(|| e.label.trim().to_string());
        let (at, name) = own_name(pc.own.named(&e.label), &plain);
        all.push((at, Fan { name, plain, kind, rpm: round2(rpm), from: e }));
    }
    all.sort_by_key(|(at, f)| (*at, f.kind));
    all.into_iter().map(|(_, f)| f).collect()
}

fn own_name(own: Option<(usize, &str)>, plain: &str) -> (usize, String) {
    match own {
        Some((i, "")) => (i, plain.to_string()),
        Some((i, n)) => (i, n.to_string()),
        None => (usize::MAX, plain.to_string()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dimm<'a> {
    pub name: String,
    pub plain: String,
    pub temp: f64,
    pub from: &'a Entry,
}

impl Dimm<'_> {
    pub fn of(&self) -> &str {
        let s = &self.from.sensor;
        match (s.find("DIMM ["), s.find(']')) {
            (Some(a), Some(b)) if a < b => &s[a..=b],
            _ => s,
        }
    }
}

pub fn sticks<'a>(entries: &'a [Entry], pc: &Pc) -> Vec<Dimm<'a>> {
    const NAMES: &[&str] = &["SPD Hub Sıcaklık", "SPD Hub Temperature", "Sıcaklık", "Temperature", "DIMM Temperature", "DIMM Temperature Sensor"];
    let mut found: Vec<(&Entry, f64)> = Vec::new();
    for e in entries.iter().filter(|e| e.sensor.contains("DIMM") && unit_ok(e, C) && NAMES.iter().any(|n| is(e, n))) {
        if found.iter().any(|(f, _)| f.sensor == e.sensor) {
            continue;
        }
        let Some(t) = number(e, Conv::Same) else { continue };
        found.push((e, round2(t)));
    }
    let listed = pc.sticks.len() == found.len();
    found
        .into_iter()
        .enumerate()
        .map(|(i, (e, temp))| {
            let slot = Some(slot_in(&e.sensor)).filter(|s| !s.is_empty()).or_else(|| pc.sticks.get(i).filter(|_| listed).map(|s| s.slot.clone())).unwrap_or_default();
            let plain = smbios::dimm(&slot, i + 1);
            let (_, name) = own_name(pc.own.found_in(&e.sensor), &plain);
            Dimm { name, plain, temp, from: e }
        })
        .collect()
}

fn slot_in(sensor: &str) -> String {
    let inside = sensor.trim_end().strip_suffix(')').and_then(|s| s.rfind('(').map(|i| &s[i + 1..]));
    inside.and_then(|s| s.split_once('/')).map(|(bank, device)| smbios::slot(device, bank)).filter(|s| s.len() == 2).unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub name: String,
    pub plain: String,
    pub letter: char,
    pub temp: Option<f64>,
    pub life: Option<f64>,
    pub bad: bool,
    pub spins: bool,
    pub from: Vec<(String, String)>,
}

pub const DISKS: usize = 4;

const WINDOWS: &str = "Windows";

const DISK_TEMP: &[&str] = &["Disk Sıcaklığı", "Drive Temperature", "Drive Temperature 1"];
const DISK_LIFE: &[&str] = &["Diskin Kalan Ömrü", "Drive Remaining Life"];
const DISK_WARNS: &[&str] = &["Disk Arızası", "Disk Uyarısı", "Drive Failure", "Drive Warning"];

pub fn disk_entries(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
    entries.iter().filter(|e| sensor_ok(e, SMART) && [DISK_TEMP, DISK_LIFE, DISK_WARNS].concat().iter().any(|n| is(e, n)))
}

pub fn disks(entries: &[Entry], pc: &Pc, heat: &dyn Fn(char) -> Option<Heat>) -> Vec<Disk> {
    let mut sensors: Vec<&str> = Vec::new();
    for e in entries.iter().filter(|e| sensor_ok(e, SMART)) {
        if !sensors.contains(&e.sensor.as_str()) {
            sensors.push(&e.sensor);
        }
    }
    let of = |d: &Drive| {
        let named = sensors.iter().find(|s| letters_in(s).contains(&d.letter));
        named.or_else(|| sensors.iter().find(|s| letters_in(s).is_empty() && disks::same_disk(s, &d.model))).copied()
    };
    let mut drives: Vec<Drive> = pc.drives.clone();
    for l in sensors.iter().flat_map(|s| letters_in(s)) {
        if !drives.iter().any(|d| d.letter == l) {
            drives.push(Drive { letter: l, ..Drive::default() });
        }
    }
    let own = |d: &Drive| pc.own.named(&d.letter.to_string());
    drives.sort_by_key(|d| (own(d).map_or(usize::MAX, |(i, _)| i), !d.system, d.letter));
    let plain = |d: &Drive| d.shown();
    let name = |d: &Drive| match own(d) {
        Some((_, n)) if !n.is_empty() => format!("{}: {n}", d.letter),
        _ => d.shown(),
    };
    let mut out = Vec::new();
    if sensors.is_empty() {
        let mut taken: Vec<u32> = Vec::new();
        for d in &drives {
            let Some(h) = heat(d.letter).filter(|h| !taken.contains(&h.disk)) else { continue };
            taken.push(h.disk);
            let said = [h.temp.map(|t| format!("{t:.0} °C")), h.life.map(|l| format!("{l:.0} %"))].into_iter().flatten().collect::<Vec<_>>().join(", ");
            out.push(Disk { name: name(d), plain: plain(d), letter: d.letter, temp: h.temp, life: h.life, bad: h.bad, spins: d.spins && h.life.is_none(), from: vec![(WINDOWS.into(), said)] });
        }
        return out;
    }
    let mut taken: Vec<&str> = Vec::new();
    for d in &drives {
        let Some(sensor) = of(d) else { continue };
        if taken.contains(&sensor) {
            continue;
        }
        taken.push(sensor);
        let mine: Vec<&Entry> = entries.iter().filter(|e| e.sensor == sensor).collect();
        let one = |names: &[&str], units: &[&str]| names.iter().find_map(|n| mine.iter().find(|e| unit_ok(e, units) && is(e, n))).copied();
        let temp = one(DISK_TEMP, C);
        let life = one(DISK_LIFE, PCT);
        let warns: Vec<&Entry> = mine.iter().filter(|e| DISK_WARNS.iter().any(|n| is(e, n))).copied().collect();
        if temp.is_none() && life.is_none() && warns.is_empty() {
            continue;
        }
        let bad = warns.iter().any(|e| number(e, Conv::Flag).is_some_and(|v| v > 0.5));
        out.push(Disk {
            name: name(d),
            plain: plain(d),
            letter: d.letter,
            temp: temp.and_then(|e| number(e, Conv::Same)).map(round2),
            life: life.and_then(|e| number(e, Conv::Same)).map(round2),
            bad,
            spins: d.spins && life.is_none(),
            from: temp.into_iter().chain(life).chain(warns).map(taken_from).collect(),
        });
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub field: &'static str,
    pub group: Said,
    pub what: String,
    pub hint: String,
    pub note: &'static str,
    pub from: Vec<(String, String)>,
    pub waits: bool,
}

const GROUPS: &[(&str, Said)] = &[
    ("cpu.", ("İşlemci", "Processor")),
    ("gpu.", ("Ekran kartı", "Graphics card")),
    ("fps.", ("Oyun (PresentMon)", "Games (PresentMon)")),
    ("fan.", ("Fanlar", "Fans")),
    ("ram.", ("Bellek", "Memory")),
    ("disk.", ("Diskler", "Disks")),
    ("mb.", ("Anakart", "Mainboard")),
    ("net.", ("Ağ", "Network")),
    ("whea", ("Hatalar", "Errors")),
];

fn group_of(field: &str) -> Said {
    GROUPS.iter().find(|(f, _)| field.starts_with(f)).map_or(("", ""), |(_, g)| *g)
}

const fn say(said: Said, tr: bool) -> &'static str {
    if tr { said.0 } else { said.1 }
}

fn both(said: Said, tr: bool) -> String {
    if tr && said.0 != said.1 { format!("{} ya da {}", said.0, said.1) } else { say(said, tr).to_string() }
}

fn taken_from(e: &Entry) -> (String, String) {
    (without_its_number(&key(e)), e.value.clone())
}

fn without_its_number(key: &str) -> String {
    let disk = ["S.M.A.R.T.", "Drive:"].iter().any(|d| key.starts_with(d));
    match key.split_once(" (").and_then(|(a, r)| Some((a, r.split_once(')')?.1))) {
        Some((a, b)) if disk => format!("{a}{b}"),
        _ => key.to_string(),
    }
}

pub fn cpu_limit(entries: &[Entry]) -> Option<f64> {
    let of = |names: [&str; 2]| entries.iter().filter(|e| sensor_ok(e, CPU) && unit_ok(e, W) && names.iter().any(|n| is(e, n))).find_map(|e| number(e, Conv::Same).filter(|w| (15.0..=400.0).contains(w)));
    of(["PL2 Güç Sınırı*", "PL2 Power Limit*"]).or_else(|| of(["PL1 Güç Sınırı*", "PL1 Power Limit*"])).map(f64::round)
}

pub fn build(entries: &[Entry], pc: &Pc, turned: &HashSet<String>, state: &str, heat: &dyn Fn(char) -> Option<Heat>) -> (Value, Vec<Row>) {
    let tr = pc.tr;
    let mut root = Map::new();
    let mut rows = Vec::new();
    for rule in RULES {
        let used = matches(entries, rule);
        let numbers: Vec<f64> = used.iter().filter_map(|e| number(e, rule.conv)).collect();
        rows.push(Row {
            field: rule.field,
            group: group_of(rule.field),
            what: say(rule.what, tr).into(),
            hint: both(rule.hint, tr),
            note: say(rule.note, tr),
            from: used.iter().map(|e| taken_from(e)).collect(),
            waits: used.is_empty() && !ticked(entries, rule).is_empty(),
        });
        let Some(first) = numbers.first().copied() else { continue };
        let value = round2(if rule.sum { numbers.iter().sum::<f64>() } else { first });
        put(&mut root, rule.field, if rule.conv == Conv::Flag { json!(value > 0.5) } else { json!(value) });
    }
    let more = |field: &str, what: String, hint: Said, from: Vec<(String, String)>| Row { group: group_of(field), what, hint: both(hint, tr), from, ..Row::default() };

    let fans = fans(entries, pc, turned);
    if !fans.is_empty() {
        root.insert("fans".into(), fans.iter().take(FANS).map(|f| json!({ "n": f.name, "rpm": f.rpm, "pump": f.kind == Kind::Pump })).collect());
        let of = |k: Kind| fans.iter().filter(move |f| f.kind == k).map(|f| f.rpm).collect::<Vec<_>>();
        let case = of(Kind::Case);
        let avg = (!case.is_empty()).then(|| (case.iter().sum::<f64>() / case.len() as f64).round());
        root.insert("cool".into(), json!({ "pump": of(Kind::Pump).first(), "cpu": of(Kind::Cpu).first(), "case": avg }));
    }
    const EVERY_FAN: Said = ("birimi RPM olan bütün değerler", "every reading in RPM");
    if fans.is_empty() {
        rows.push(more("fan.", say(("Fanlar", "Fans"), tr).into(), EVERY_FAN, Vec::new()));
    }
    rows.extend(fans.iter().map(|f| more("fan.", f.name.clone(), EVERY_FAN, vec![taken_from(f.from)])));

    let sticks = sticks(entries, pc);
    if !sticks.is_empty() {
        put(&mut root, "ram.dimm", sticks.iter().map(|d| json!({ "n": d.name, "t": d.temp })).collect());
    }
    const SPD: Said = ("DDR5 DIMM › SPD Hub Sıcaklık", "DDR5 DIMM › SPD Hub Temperature");
    if sticks.is_empty() {
        rows.push(more("ram.", say(("Bellek sıcaklığı", "Memory temperature"), tr).into(), SPD, Vec::new()));
    }
    rows.extend(sticks.iter().map(|d| more("ram.", d.name.clone(), SPD, vec![taken_from(d.from)])));

    let found = disks(entries, pc, heat);
    if !found.is_empty() {
        root.insert("disks".into(), found.iter().take(DISKS).map(|d| json!({ "n": d.name, "t": d.temp, "life": d.life, "hdd": d.spins, "bad": d.bad })).collect());
    }
    const SMART_OF: Said = ("S.M.A.R.T. › Disk Sıcaklığı, Diskin Kalan Ömrü", "S.M.A.R.T. › Drive Temperature, Drive Remaining Life");
    if found.is_empty() {
        rows.push(more("disk.", say(("Diskler", "Disks"), tr).into(), SMART_OF, Vec::new()));
    }
    rows.extend(found.iter().map(|d| more("disk.", d.name.clone(), SMART_OF, d.from.clone())));

    let thermal = root.get("cpu").and_then(|c| c.get("lim")).and_then(|l| l.get("thermal")).and_then(Value::as_bool).unwrap_or(false);
    root.insert("throttle".into(), json!(thermal));
    root.insert("hwinfo".into(), json!(state));
    root.insert("pc".into(), pc.json(named_after(entries, CPU), main_card(entries).and_then(|c| named_after(entries, &[c])), cpu_limit(entries)));
    (Value::Object(root), rows)
}

pub fn from_windows(rows: &mut [Row], panel: &Value, tr: bool) {
    for r in rows.iter_mut().filter(|r| r.from.is_empty() && !r.field.is_empty()) {
        let Some(rule) = RULES.iter().find(|x| x.field == r.field) else { continue };
        let v = r.field.split('.').try_fold(panel, |v, part| v.get(part));
        let said = match v {
            Some(Value::Bool(b)) => say(if *b { ("Evet", "Yes") } else { ("Hayır", "No") }, tr).to_string(),
            Some(Value::Number(n)) => {
                let unit = match (rule.conv, rule.units.first()) {
                    (Conv::Ghz, _) => "GHz",
                    (Conv::Gb, _) => "GB",
                    (Conv::Mbps, _) => "Mbit/s",
                    (_, Some(u)) => u,
                    _ => "",
                };
                format!("{} {unit}", n.as_f64().unwrap_or_default()).trim_end().to_string()
            }
            _ => continue,
        };
        let said = if tr { said.replace('.', ",") } else { said };
        r.from.push((WINDOWS.into(), said));
        r.waits = false;
    }
}

fn named_after(entries: &[Entry], sensors: &[&str]) -> Option<String> {
    let name = short_name(&entries.iter().find(|e| sensor_ok(e, sensors))?.sensor);
    let name = name.split(": ").next().unwrap_or_default().trim();
    (!name.is_empty()).then(|| name.to_string())
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn setup_page(entries: &[Entry], pc: &Pc, rows: &[Row], state: &str, gap: Option<Gap>, missing: &[String]) -> String {
    let tr = pc.tr;
    let t = |a: &'static str, b: &'static str| if tr { a } else { b };
    let have = rows.iter().filter(|r| !r.from.is_empty() || r.waits).count();
    let said = match state {
        "ok" => t("HWiNFO değer gönderiyor", "HWiNFO sends its readings"),
        "stale" => t("HWiNFO bir dakikadır yeni değer göndermiyor: kapalı olabilir", "HWiNFO has sent nothing new for a minute: it may be closed"),
        "waiting" => match gap {
            Some(Gap::NoTicks) => t(
                "HWiNFO açık ama hiçbir değer gönderilmek üzere işaretli değil. Enable reporting to Gadget tek başına yetmez: listeden seçilen her değerde Report value in Gadget da işaretli olmalı",
                "HWiNFO runs, but no value is ticked in it for sending. Enable reporting to Gadget alone isn't enough: each value picked in the list needs Report value in Gadget too",
            ),
            Some(Gap::Off) => t("HWiNFO açık ama Enable reporting to Gadget kapalı", "HWiNFO runs, but Enable reporting to Gadget is off in it"),
            _ => t(
                "HWiNFO açık ama değer vermiyor: Sensors (Sensörler) penceresi açık değil ya da bir soru soruyor (yeni sürüm gibi)",
                "HWiNFO runs but sends nothing: its Sensors window isn't open, or it asks something (about a newer version, say)",
            ),
        },
        "none" => t(
            "HWiNFO bu bilgisayarda yok: değerler Windows'tan geliyor. İşlemcinin sıcaklığı, fanlar, gerilimler ve kare hızı için ücretsiz HWiNFO gerekir: Ayarlar › Sensör ekranı'ndaki düğme kurar ve ayarlar",
            "HWiNFO isn't on this PC: the values come from Windows. The processor's temperature, the fans, voltages and the frame rate need HWiNFO, which is free: a button in Settings › Sensor screen installs it and sets it up",
        ),
        _ => t("HWiNFO çalışmıyor: aç ve Sensors (Sensörler) penceresine gir. O zamana kadar Windows'un verdiği değerler görünür", "HWiNFO isn't running: open it and go to its Sensors window. Until then the panel shows what Windows gives"),
    };
    let mut table = String::new();
    for (_, group) in GROUPS {
        let mine: Vec<&Row> = rows.iter().filter(|r| r.group == *group).collect();
        if mine.is_empty() {
            continue;
        }
        table.push_str(&format!("<tr class=\"g\"><td colspan=\"3\">{}</td></tr>\n", esc(say(*group, tr))));
        for r in mine {
            let note = if r.note.is_empty() || !r.from.is_empty() { String::new() } else { format!("<small>{}</small>", esc(r.note)) };
            let from: Vec<String> = r.from.iter().map(|(k, _)| esc(k)).collect();
            let (class, value, place) = if !r.from.is_empty() {
                ("ok", r.from.iter().map(|(_, v)| esc(v)).collect::<Vec<_>>().join(" + "), from.join("<br>"))
            } else if r.waits {
                ("wait", t("masaüstü", "desktop").to_string(), t("Oyun açılınca dolar", "Comes with a game").to_string())
            } else if !r.field.is_empty() && missing.iter().any(|m| m == r.field) {
                ("gone", t("yok", "none").to_string(), t("Bu bilgisayar ölçmüyor", "This PC doesn’t measure it").to_string())
            } else {
                ("no", t("İşaretle", "Tick it").to_string(), esc(&r.hint))
            };
            table.push_str(&format!("<tr class=\"{class}\"><td><b>{}</b></td><td class=\"v\">{value}</td><td>{place}{note}</td></tr>\n", esc(&r.what)));
        }
    }
    let used: HashSet<&str> = rows.iter().filter(|r| r.from.iter().all(|(k, _)| k != WINDOWS)).flat_map(|r| r.from.iter().map(|(k, _)| k.as_str())).chain(["PresentMon"]).collect();
    let mut spare = String::new();
    for e in entries {
        let k = without_its_number(&key(e));
        if !used.contains(k.as_str()) && !e.sensor.starts_with("PresentMon") {
            spare.push_str(&format!("<li>{} <span>{}</span></li>\n", esc(&k), esc(&e.value)));
        }
    }
    if spare.is_empty() {
        spare = format!("<li>{}</li>", t("Yok", "None"));
    }
    let mut parts: Vec<(&str, String)> = Vec::new();
    let mut part = |what: Said, text: String| {
        if !text.is_empty() {
            parts.push((say(what, tr), text));
        }
    };
    let up_to = |w: f64| if tr { format!("en çok {w:.0} W") } else { format!("up to {w:.0} W") };
    part(("İşlemci", "Processor"), [Some(pc.cpu.clone()), super::watts::most(&pc.cpu).map(up_to)].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "));
    part(("Ekran kartı", "Graphics card"), [Some(pc.gpu.clone()), pc.vram.map(|gb| format!("{gb:.0} GB")), pc.gpu_max.map(up_to)].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "));
    let slots = pc.sticks.iter().enumerate().map(|(i, s)| format!("{} {:.0} GB", s.name(i + 1), s.gb)).collect::<Vec<_>>().join(" + ");
    part(("Bellek", "Memory"), [pc.ram.map(|gb| format!("{gb:.0} GB")).unwrap_or_default(), pc.ram_speed(), smbios::models(&pc.sticks), slots].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "));
    let found_parts: String = parts.iter().map(|(what, text)| format!("<li><b>{}</b> {}</li>\n", esc(what), esc(text))).collect();
    let mut drives = String::new();
    for d in &pc.drives {
        drives.push_str(&format!("<li><b>{}</b> {}</li>\n", esc(&d.shown()), esc(&d.model)));
    }
    if drives.is_empty() {
        drives = format!("<li>{}</li>", t("Bulunamadı", "None found"));
    }
    let words: HashMap<&str, &str> = HashMap::from([
        ("title", t("HWiNFO eşleşmesi", "HWiNFO's readings")),
        (
            "easy",
            t(
                "Adareva’da <b>Ayarlar › Sensör ekranı › HWiNFO’yu ayarla</b>’ya bas ve Windows’un sorusuna <b>Evet</b> de. Bir dakika içinde panelin kullandığı değerleri kendisi işaretler, ötekilerin işaretini kaldırır, HWiNFO’yu yeniden açar. Bundan sonra Windows’la birlikte açılır; bir daha yapman gerekmez.",
                "In Adareva press <b>Settings › Sensor screen › Set HWiNFO up</b> and answer Windows’ question with <b>Yes</b>. Within a minute it ticks the values the panel uses, unticks the others and starts HWiNFO again. From then on it starts with Windows; you won’t have to do it again.",
            ),
        ),
        (
            "how",
            t(
                "<li><b>HWiNFO’yu başlat.</b> Açılan küçük pencerede <b>Sensors-only</b>’yi seç (yeni sürümlerde açılır listede) ve <b>Settings</b>’e gir: <b>Auto Start</b>, <b>Show Sensors on Startup</b>, <b>Minimize Main Window on Startup</b> ve <b>Minimize Sensors on Startup</b> işaretli, <b>Show Welcome Screen and Progress</b> işaretsiz olsun. <b>OK</b>’e, sonra <b>Start</b>’a bas.</li>
<li><b>Göndermeyi aç.</b> <b>Sensors</b> penceresinin altındaki <b>Configure Sensors</b> düğmesine (dişli) bas, <b>HWiNFO Gadget</b> sekmesinde <b>Enable reporting to Gadget</b>’ı işaretle.</li>
<li><b>Değerleri işaretle.</b> Bu adım atlanırsa hiçbir değer gelmez. Aynı pencerede aşağıda “İşaretle” yazan değerleri listede bul, seç (birden çoğunu Ctrl ile), <b>Report value in Gadget</b>’ı işaretle ve <b>OK</b>’e bas.</li>
<li><b>Bu kadar.</b> İşaretlediklerin birkaç saniye içinde burada yeşile döner ve öyle kalır. Listede olmayan bir değeri bilgisayarın vermiyordur: panelde boş kalır, zararı yok.</li>",
                "<li><b>Start HWiNFO.</b> In its small first window choose <b>Sensors-only</b> (from a list in newer versions) and go to <b>Settings</b>: <b>Auto Start</b>, <b>Show Sensors on Startup</b>, <b>Minimize Main Window on Startup</b> and <b>Minimize Sensors on Startup</b> ticked, <b>Show Welcome Screen and Progress</b> not. Press <b>OK</b>, then <b>Start</b>.</li>
<li><b>Turn sending on.</b> Press <b>Configure Sensors</b> (a gear) at the bottom of the <b>Sensors</b> window, go to <b>HWiNFO Gadget</b> and tick <b>Enable reporting to Gadget</b>.</li>
<li><b>Tick the values.</b> Without this step nothing comes. In the same window find the values that say “Tick it” below, select them (several with Ctrl), tick <b>Report value in Gadget</b> and press <b>OK</b>.</li>
<li><b>That’s all.</b> What you ticked turns green here within seconds, and stays so. What isn’t in the list your PC doesn’t measure: it stays empty on the panel, no harm done.</li>",
            ),
        ),
        ("phone", t("Telefonu USB ile bağlamak (Android)", "A phone on USB (Android)")),
        (
            "phone2",
            t(
                "<li>Telefonda <b>Ayarlar › Telefon hakkında</b> (Samsung’da <b>› Yazılım bilgileri</b>) sayfasına gir ve <b>Yapım numarası</b>’na yedi kez dokun.</li>
<li><b>Ayarlar › Geliştirici seçenekleri</b>’nde <b>USB hata ayıklama</b>’yı aç.</li>
<li>Telefonu kabloyla tak. Telefonda çıkan soruda <b>Bu bilgisayardan her zaman izin ver</b>’i işaretleyip <b>İzin ver</b>’e dokun. Panel birkaç saniye içinde kendiliğinden açılır; bir daha sorulmaz.</li>",
                "<li>On the phone go to <b>Settings › About phone</b> (on a Samsung <b>› Software information</b>) and tap <b>Build number</b> seven times.</li>
<li>Switch <b>USB debugging</b> on in <b>Settings › Developer options</b>.</li>
<li>Plug the phone in. It asks something: tick <b>Always allow from this computer</b> and tap <b>Allow</b>. The panel opens by itself within seconds; it won’t ask again.</li>",
            ),
        ),
        ("names", t("Fanlara, disklere ve belleklere Ayarlar › Sensör ekranı’nda kendi adını verebilir, sıralarını değiştirebilirsin.", "You can name fans, disks and memory yourself, and put them in order, in Settings › Sensor screen.")),
        ("letters", t("Bu bilgisayardaki parçalar", "The parts of this PC")),
        ("spare", t("Panelde kullanılmayan değerler", "Readings the panel doesn’t use")),
        ("spare2", t("HWiNFO’da işaretli olup panelin kullanmadığı değerler. İşaretlerini kaldırabilirsin.", "Ticked in HWiNFO, but not used by the panel. You can untick them.")),
        ("found", t("panelin {} / {} değeri bulundu", "{} of the panel’s {} values found")),
    ]);
    let found = words["found"].replacen("{}", &have.to_string(), 1).replacen("{}", &rows.len().to_string(), 1);
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="refresh" content="5">
<title>{title}</title>
<style>
:root{{color-scheme:dark}}body{{margin:0;padding:24px;background:#03051a;color:#eef0ff;font:15px/1.5 "Segoe UI",system-ui,sans-serif}}
main{{max-width:980px;margin:0 auto}}h1{{font-size:24px;margin:0 0 8px}}h2{{font-size:17px;margin:28px 0 8px}}
p,ol{{color:#c3c8ee;max-width:760px}}ol{{padding-left:22px}}ol li{{margin:8px 0}}.sum{{font-weight:600;color:#eef0ff}}.easy{{padding:14px 18px;border-radius:12px;background:#0c1040;border:1px solid #2a2f7a;color:#eef0ff}}b{{color:#fff}}
table{{width:100%;border-collapse:collapse;margin-top:12px}}td{{padding:7px 10px;border-top:1px solid #1d2360;vertical-align:top}}
tr.g td{{padding:18px 10px 6px;border-top:0;color:#9aa2d8;font-weight:600;font-size:14px}}
tr.ok td:first-child{{border-left:3px solid #2ee06e}}tr.no td:first-child{{border-left:3px solid #6f7599}}tr.wait td:first-child{{border-left:3px solid #6f7dff}}
tr.gone td{{color:#6f7599}}tr.gone td:first-child{{border-left:3px solid #2a2f5c}}tr.gone b{{color:#9aa2d8}}
td.v{{white-space:nowrap;font-variant-numeric:tabular-nums}}tr.no td.v{{color:#c3c8ee;font-weight:600}}tr.wait td.v{{color:#aab3ff}}td:last-child{{color:#9aa2d8}}
small{{display:block;color:#8088c0;font-size:13px}}
ul{{columns:2;color:#9aa2d8;padding-left:18px}}li span{{color:#eef0ff;margin-left:6px}}
</style></head><body><main>
<h1>{title}</h1>
<p class="sum">{said} · {found}</p>
<h2>{once}</h2>
<p class="easy">{easy}</p>
<h2>{by_hand}</h2>
<ol>
{how}
</ol>
<p>{names}</p>
<table>
{table}</table>
<h2 id="telefon">{phone}</h2>
<ol>
{phone2}
</ol>
<h2>{letters}</h2>
<ul>{found_parts}{drives}</ul>
<h2>{spare1}</h2>
<p>{spare2}</p>
<ul>{spare}</ul>
</main></body></html>"#,
        lang = if tr { "tr" } else { "en" },
        title = words["title"],
        how = words["how"],
        easy = words["easy"],
        once = t("Kolay yol: tek düğme", "The easy way: one button"),
        by_hand = t("Elle yapmak istersen", "By hand"),
        names = words["names"],
        letters = words["letters"],
        phone = words["phone"],
        phone2 = words["phone2"],
        spare1 = words["spare"],
        spare2 = words["spare2"],
    )
}

#[cfg(test)]
mod tests;
