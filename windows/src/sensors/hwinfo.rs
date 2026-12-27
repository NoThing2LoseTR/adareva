use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW};
use windows::core::{PCWSTR, PWSTR, w};

const MOST: usize = 512;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub sensor: String,
    pub label: String,
    pub value: String,
    pub raw: String,
    pub plain: Option<Arc<(String, String)>>,
}

impl Entry {
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        [Some(self.label.as_str()), self.plain.as_ref().map(|p| p.1.as_str())].into_iter().flatten()
    }

    pub fn sensors(&self) -> impl Iterator<Item = &str> {
        [Some(self.sensor.as_str()), self.plain.as_ref().map(|p| p.0.as_str())].into_iter().flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reading {
    pub label: String,
    pub text: String,
    pub unit: String,
    pub raw: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Group {
    pub name: String,
    pub items: Vec<Reading>,
}

fn texts(key: HKEY) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut name = [0u16; 64];
        let mut data = [0u16; 512];
        let (mut name_len, mut data_len, mut kind) = (name.len() as u32, (data.len() * 2) as u32, 0u32);
        let r = unsafe { RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut name_len, None, Some(&mut kind), Some(data.as_mut_ptr().cast()), Some(&mut data_len)) };
        if r == ERROR_MORE_DATA {
            continue;
        }
        if r.is_err() {
            break;
        }
        if kind == REG_SZ.0 {
            let text = &data[..(data_len as usize / 2).min(data.len())];
            let text = &text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())];
            out.push((String::from_utf16_lossy(&name[..name_len as usize]), String::from_utf16_lossy(text)));
        }
    }
    out
}

const PLACES: [(HKEY, PCWSTR); 3] = [
    (HKEY_CURRENT_USER, w!("Software\\HWiNFO64\\VSB")),
    (HKEY_LOCAL_MACHINE, w!("SOFTWARE\\HWiNFO64\\VSB")),
    (HKEY_CURRENT_USER, w!("Software\\HWiNFO32\\VSB")),
];

pub fn read() -> Vec<Entry> {
    let mut all = PLACES.iter().map(|(root, key)| read_at(*root, *key)).find(|all| !all.is_empty()).unwrap_or_default();
    name_in_english(&mut all, &names());
    all
}

pub fn read_at(root: HKEY, path: PCWSTR) -> Vec<Entry> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(root, path, None, KEY_READ, &mut key) }.is_err() {
        return Vec::new();
    }
    let all = texts(key);
    unsafe { _ = RegCloseKey(key) };
    entries(all)
}

pub type Names = HashMap<(String, String), Arc<(String, String)>>;

static NAMES: Mutex<Option<Arc<Names>>> = Mutex::new(None);

fn names() -> Arc<Names> {
    let Ok(mut known) = NAMES.lock() else { return Arc::default() };
    known.get_or_insert_with(|| Arc::new(super::arrange::names())).clone()
}

pub fn learn_names() {
    if let Ok(mut known) = NAMES.lock() {
        *known = None;
    }
}

fn name_in_english(all: &mut [Entry], names: &Names) {
    if names.is_empty() {
        return;
    }
    for e in all {
        e.plain = names.get(&(e.sensor.clone(), e.label.clone())).cloned();
    }
}

fn entries(texts: Vec<(String, String)>) -> Vec<Entry> {
    let mut all: BTreeMap<u32, Entry> = BTreeMap::new();
    for (name, text) in texts {
        let Some((what, n)) = name.find(|c: char| c.is_ascii_digit()).map(|i| name.split_at(i)) else { continue };
        let Ok(n) = n.parse() else { continue };
        let of = all.entry(n).or_default();
        match what {
            "Sensor" => of.sensor = text,
            "Label" => of.label = text,
            "Value" => of.value = text,
            "ValueRaw" => of.raw = text,
            _ => {}
        }
    }
    all.into_values().filter(|e| !e.label.is_empty()).take(MOST).collect()
}

pub fn runs() -> bool {
    static SEEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, runs)) = *seen
        && at.elapsed() < Duration::from_secs(4)
    {
        return runs;
    }
    let now = !processes().is_empty();
    *seen = Some((Instant::now(), now));
    now
}

pub fn known() -> bool {
    let mut key = HKEY::default();
    unsafe {
        let there = RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\HWiNFO64"), None, KEY_READ, &mut key).is_ok();
        if there {
            _ = RegCloseKey(key);
        }
        there
    }
}

pub fn processes() -> Vec<u32> {
    let mut found = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..end]);
            if ["HWiNFO64.exe", "HWiNFO32.exe"].iter().any(|n| name.eq_ignore_ascii_case(n)) {
                found.push(e.th32ProcessID);
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        _ = CloseHandle(all);
    }
    found
}

pub fn short_name(sensor: &str) -> String {
    match sensor.find("]: ") {
        Some(i) => sensor[i + 3..].trim().to_string(),
        None => sensor.trim().to_string(),
    }
}

pub fn split_value(value: &str) -> (String, String) {
    let v = value.trim();
    let chars: Vec<char> = v.chars().collect();
    let digit_at = |i: usize| chars.get(i).is_some_and(|c| c.is_ascii_digit());
    let mut end = 0;
    if chars.first().is_some_and(|c| *c == '-' || *c == '+') {
        end = 1;
    }
    if !digit_at(end) {
        return (v.to_string(), String::new());
    }
    while end < chars.len() {
        let c = chars[end];
        let joins = matches!(c, '.' | ',' | '\'' | '\u{a0}' | '\u{202f}') && digit_at(end + 1);
        if c.is_ascii_digit() || joins {
            end += 1;
        } else {
            break;
        }
    }
    let number: String = chars[..end].iter().collect();
    let unit: String = chars[end..].iter().collect();
    (number, unit.trim().to_string())
}

pub fn parse_number(s: &str) -> Option<f64> {
    let t: String = s.trim().chars().filter(|c| !matches!(c, ' ' | '\'' | '\u{a0}' | '\u{202f}')).collect();
    if t.is_empty() {
        return None;
    }
    let (dots, commas) = (t.matches('.').count(), t.matches(',').count());
    let plain = match (dots, commas) {
        (_, 0) if dots > 1 => t.replace('.', ""),
        (0, _) if commas > 1 => t.replace(',', ""),
        (_, 0) => t,
        (0, _) => t.replace(',', "."),
        _ if t.rfind('.') > t.rfind(',') => t.replace(',', ""),
        _ => t.replace('.', "").replace(',', "."),
    };
    plain.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn groups(entries: &[Entry]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for e in entries {
        let name = short_name(&e.sensor);
        let (text, unit) = split_value(&e.value);
        let raw = parse_number(&e.raw);
        let reading = Reading { label: e.label.trim().to_string(), text, unit, raw };
        match out.last_mut() {
            Some(g) if g.name == name => g.items.push(reading),
            _ => out.push(Group { name, items: vec![reading] }),
        }
    }
    out
}

pub fn stale(same_for: Duration) -> bool {
    same_for >= Duration::from_secs(60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(sensor: &str, label: &str, value: &str, raw: &str) -> Entry {
        Entry { sensor: sensor.into(), label: label.into(), value: value.into(), raw: raw.into(), plain: None }
    }

    #[test]
    fn a_value_splits_into_its_number_and_unit() {
        assert_eq!(split_value("52 °C"), ("52".into(), "°C".into()));
        assert_eq!(split_value("4,298.9 MHz"), ("4,298.9".into(), "MHz".into()));
        assert_eq!(split_value("4.298,9 MHz"), ("4.298,9".into(), "MHz".into()), "Turkish separators");
        assert_eq!(split_value("4\u{a0}298,9 MHz"), ("4\u{a0}298,9".into(), "MHz".into()));
        assert_eq!(split_value("24.1 %"), ("24.1".into(), "%".into()));
        assert_eq!(split_value("-3.5 °C"), ("-3.5".into(), "°C".into()));
        assert_eq!(split_value("1.250 V"), ("1.250".into(), "V".into()));
        assert_eq!(split_value("12.3 MB/s"), ("12.3".into(), "MB/s".into()));
        assert_eq!(split_value("Yes"), ("Yes".into(), String::new()), "no number");
        assert_eq!(split_value("  7 "), ("7".into(), String::new()));
    }

    #[test]
    fn numbers_read_in_either_language() {
        assert_eq!(parse_number("4298.9"), Some(4298.9));
        assert_eq!(parse_number("4298,9"), Some(4298.9), "Turkish decimal comma");
        assert_eq!(parse_number("4,298.9"), Some(4298.9));
        assert_eq!(parse_number("4.298,9"), Some(4298.9));
        assert_eq!(parse_number("4\u{a0}298,9"), Some(4298.9));
        assert_eq!(parse_number("1.234.567"), Some(1_234_567.0));
        assert_eq!(parse_number("1,359"), Some(1.359), "a voltage");
        assert_eq!(parse_number("-3,5"), Some(-3.5));
        assert_eq!(parse_number("12"), Some(12.0));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("Evet"), None);
    }

    #[test]
    fn numbers_that_hwinfo_leaves_out_dont_end_the_list() {
        let t = |all: &[(&str, &str)]| all.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect::<Vec<_>>();
        let all = t(&[("Sensor1", "CPU"), ("Label1", "CPU Tümü"), ("Value1", "52 °C"), ("ValueRaw1", "52"), ("Color1", "ff0000"), ("Label10", "GPU Saati"), ("Sensor10", "dGPU"), ("Label3", "Vcore"), ("Sensor3", "ASUS"), ("Value3", "1,250 V"), ("ValueRaw3", "1.25"), ("Value4", "9"), ("Sürüm", "8.70")]);
        let got = entries(all);
        assert_eq!(got.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["CPU Tümü", "Vcore", "GPU Saati"], "4 has no name");
        assert_eq!(got[0], e("CPU", "CPU Tümü", "52 °C", "52"));
        assert!(entries(Vec::new()).is_empty());
    }

    #[test]
    fn what_hwinfo_writes_is_read_from_the_registry() {
        use windows::Win32::System::Registry::{REG_DWORD, REG_OPTION_VOLATILE, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW};
        use windows::core::HSTRING;
        let mut key = HKEY::default();
        unsafe {
            RegCreateKeyExW(HKEY_CURRENT_USER, w!("Software\\AdarevaDeneme\\VSB"), None, None, REG_OPTION_VOLATILE, windows::Win32::System::Registry::KEY_ALL_ACCESS, None, &mut key, None).ok().unwrap();
            let set = |name: &str, kind, data: &[u8]| RegSetValueExW(key, &HSTRING::from(name), None, kind, Some(data)).ok().unwrap();
            let text = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
            set("Sensor7", REG_SZ, &text("CPU [#0]: Intel"));
            set("Label7", REG_SZ, &text("CPU Tümü"));
            set("Value7", REG_SZ, &text("52 °C"));
            set("ValueRaw7", REG_SZ, &text("52"));
            set("Label8", REG_DWORD, &7u32.to_le_bytes());
            set("Uzun", REG_SZ, &text(&"x".repeat(900)));
            set("Label9", REG_SZ, &text("Vcore"));
            let got = entries(texts(key));
            _ = RegCloseKey(key);
            RegDeleteTreeW(HKEY_CURRENT_USER, w!("Software\\AdarevaDeneme")).ok().unwrap();
            assert_eq!(got, [e("CPU [#0]: Intel", "CPU Tümü", "52 °C", "52"), e("", "Vcore", "", "")]);
        }
    }

    #[test]
    fn its_words_of_another_language_are_known_in_english_too() {
        let mut all = [e("CPU [#0]: AMD Ryzen 5: Erweitert", "CPU Gehäuse", "52 °C", "52"), e("System: Board", "Fremd", "1", "1")];
        let english = ("CPU [#0]: AMD Ryzen 5: Enhanced".to_string(), "CPU Package".to_string());
        let names = HashMap::from([((all[0].sensor.clone(), all[0].label.clone()), Arc::new(english))]);
        name_in_english(&mut all, &names);
        assert_eq!(all[0].labels().collect::<Vec<_>>(), ["CPU Gehäuse", "CPU Package"]);
        assert_eq!(all[0].sensors().last(), Some("CPU [#0]: AMD Ryzen 5: Enhanced"));
        assert_eq!(all[1].labels().collect::<Vec<_>>(), ["Fremd"], "one that isn't known stays as it is");
    }

    #[test]
    fn readings_are_grouped_by_sensor_in_hwinfos_order() {
        let all = [
            e("CPU [#0]: Intel Core i5-13600K", "CPU Package", "52 °C", "52"),
            e("CPU [#0]: Intel Core i5-13600K", "Total CPU Usage", "24.1 %", "24.1"),
            e("GPU [#0]: NVIDIA GeForce RTX 4070", "GPU Temperature", "48 °C", "48"),
            e("CPU [#0]: Intel Core i5-13600K", "CPU Package Power", "95.3 W", "95.3"),
        ];
        let g = groups(&all);
        assert_eq!(g.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Intel Core i5-13600K", "NVIDIA GeForce RTX 4070", "Intel Core i5-13600K"]);
        assert_eq!(g[0].items[1], Reading { label: "Total CPU Usage".into(), text: "24.1".into(), unit: "%".into(), raw: Some(24.1) });
        assert_eq!(g[2].items[0].raw, Some(95.3));
    }

    #[test]
    fn a_reading_without_a_number_has_no_raw_value() {
        let g = groups(&[e("System", "Thermal Throttling", "No", "")]);
        assert_eq!(g[0].items[0].raw, None);
        assert_eq!(g[0].items[0].text, "No");
    }

    #[test]
    fn hwinfos_prefix_is_left_off_the_sensors_name() {
        assert_eq!(short_name("GPU [#0]: NVIDIA GeForce RTX 4070"), "NVIDIA GeForce RTX 4070");
        assert_eq!(short_name("System: Some Maker B760 GAMING"), "System: Some Maker B760 GAMING");
    }

    #[test]
    fn a_minute_of_the_same_numbers_means_hwinfo_stopped() {
        use std::time::Duration;
        assert!(!stale(Duration::from_secs(5)));
        assert!(stale(Duration::from_secs(60)));
    }
}
