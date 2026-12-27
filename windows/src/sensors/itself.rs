use std::time::Instant;

use serde_json::{Map, Value, json};
use windows::Win32::Foundation::LUID;
use windows::Win32::System::Performance::{PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhOpenQueryW};
use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX};
use windows::core::{PCWSTR, w};

use super::card;
use super::panel::{put, round2};
use crate::taskmgr::{calc, sys};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Card {
    pub nvidia: bool,
    pub luid: (u32, i32),
}

struct Counters {
    query: PDH_HQUERY,
    busy: Option<PDH_HCOUNTER>,
    speed: Option<PDH_HCOUNTER>,
    base: Option<PDH_HCOUNTER>,
    energy: Option<PDH_HCOUNTER>,
    engines: Option<PDH_HCOUNTER>,
    vram: Option<PDH_HCOUNTER>,
}

unsafe impl Send for Counters {}

impl Counters {
    fn open() -> Option<Counters> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: PCWSTR| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, path, 0, &mut c) } == 0).then_some(c)
        };
        Some(Counters {
            query,
            busy: add(w!("\\Processor Information(*)\\% Processor Time")),
            speed: add(w!("\\Processor Information(*)\\% Processor Performance")),
            base: add(w!("\\Processor Information(*)\\Processor Frequency")),
            energy: add(w!("\\Energy Meter(*)\\Power")),
            engines: add(w!("\\GPU Engine(*)\\Utilization Percentage")),
            vram: add(w!("\\GPU Adapter Memory(*)\\Dedicated Usage")),
        })
    }

    fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn all(c: Option<PDH_HCOUNTER>) -> Vec<(String, f64)> {
    c.map(sys::instances).unwrap_or_default()
}

fn is_one(name: &str) -> bool {
    name.split_once(',').is_some_and(|(g, n)| [g, n].iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
}

fn most(all: impl Iterator<Item = f64>) -> Option<f64> {
    all.filter(|v| v.is_finite()).reduce(f64::max)
}

fn load(busy: &[(String, f64)]) -> (Option<f64>, Option<f64>) {
    let whole = busy.iter().find(|(n, _)| n == "_Total").map(|(_, v)| *v);
    let round = |v: f64| v.clamp(0.0, 100.0).round();
    (whole.map(round), most(busy.iter().filter(|(n, _)| is_one(n)).map(|(_, v)| *v)).map(round))
}

fn clock(speed: &[(String, f64)], base: &[(String, f64)], which: impl Fn(&str) -> bool) -> Option<f64> {
    let one = |(n, percent): &(String, f64)| {
        let mhz = base.iter().find(|(b, _)| b == n)?.1;
        (is_one(n) && which(n)).then_some(percent * mhz / 100_000.0)
    };
    most(speed.iter().filter_map(one)).filter(|g| (0.05..10.0).contains(g)).map(round2)
}

fn power(energy: &[(String, f64)]) -> Option<f64> {
    let whole: Vec<f64> = energy.iter().filter(|(n, _)| n.starts_with("RAPL_") && n.ends_with("_PKG")).map(|(_, mw)| mw / 1000.0).collect();
    let sum = whole.iter().sum::<f64>();
    (!whole.is_empty() && (0.5..2000.0).contains(&sum)).then(|| round2(sum))
}

fn small_cores() -> Vec<String> {
    let mut len = 0u32;
    let buf = unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        if buf.is_empty() || GetLogicalProcessorInformationEx(RelationProcessorCore, Some(buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()), &mut len).is_err() {
            return Vec::new();
        }
        buf
    };
    let bytes: Vec<u8> = buf.iter().flat_map(|w| w.to_le_bytes()).take(len as usize).collect();
    small_of(&cores(&bytes))
}

fn cores(b: &[u8]) -> Vec<(u8, u16, u32)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(size) = b.get(at + 4..at + 8).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize) {
        let Some(one) = b.get(at..at + size).filter(|_| size >= 48) else { break };
        let class = one[9];
        let groups = u16::from_le_bytes([one[30], one[31]]) as usize;
        for g in one[32..].chunks_exact(16).take(groups) {
            let mask = u64::from_le_bytes(g[..8].try_into().unwrap_or_default());
            let group = u16::from_le_bytes([g[8], g[9]]);
            out.extend((0..64).filter(|n| mask >> n & 1 == 1).map(|n| (class, group, n)));
        }
        at += size;
    }
    out
}

fn small_of(cores: &[(u8, u16, u32)]) -> Vec<String> {
    let (Some(least), Some(most)) = (cores.iter().map(|c| c.0).min(), cores.iter().map(|c| c.0).max()) else { return Vec::new() };
    if least == most {
        return Vec::new();
    }
    cores.iter().filter(|c| c.0 == least).map(|(_, g, n)| format!("{g},{n}")).collect()
}

fn at<'a>(root: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    let (first, rest) = path.split_once('.').map_or((path, ""), |(a, b)| (a, b));
    let v = root.get(first)?;
    if rest.is_empty() { Some(v) } else { at(v.as_object()?, rest) }
}

fn place(root: &mut Map<String, Value>, path: &str, v: Option<f64>, over: bool) {
    if let Some(v) = v
        && (over || at(root, path).is_none_or(Value::is_null))
    {
        put(root, path, json!(v));
    }
}

fn gb(bytes: u64) -> f64 {
    round2(bytes as f64 / 1_073_741_824.0)
}

#[derive(Default)]
pub struct Itself {
    counters: Option<Option<Counters>>,
    small: Option<Vec<String>>,
    net: Option<(Instant, (u64, u64))>,
    rate: Option<(f64, f64)>,
}

impl Itself {
    pub fn fill(&mut self, root: &mut Map<String, Value>, card: Option<Card>, over: bool, tool: bool) {
        let empty = |root: &Map<String, Value>, all: &[&str]| over || all.iter().any(|p| at(root, p).is_none_or(Value::is_null));
        let (cpu, gpu) = (empty(root, &["cpu.load", "cpu.thread", "cpu.clock", "cpu.power"]), empty(root, &["gpu.temp", "gpu.load", "gpu.power", "gpu.vram"]));
        let counters = if cpu || gpu {
            let c = self.counters.get_or_insert_with(Counters::open).as_ref();
            if let Some(c) = c {
                c.collect();
            }
            c
        } else {
            None
        };
        if let Some(c) = counters.filter(|_| cpu) {
            let (whole, busiest) = load(&all(c.busy));
            place(root, "cpu.load", whole, over);
            place(root, "cpu.thread", busiest, over);
            let small = self.small.get_or_insert_with(small_cores);
            let (speed, base) = (all(c.speed), all(c.base));
            place(root, "cpu.clock", clock(&speed, &base, |n| !small.iter().any(|s| s == n)), over);
            if !small.is_empty() {
                place(root, "cpu.eClock", clock(&speed, &base, |n| small.iter().any(|s| s == n)), over);
            }
            place(root, "cpu.power", power(&all(c.energy)), over);
        }
        if let Some(card) = card.filter(|_| gpu) {
            if card.nvidia && tool
                && let Some(r) = card::latest()
            {
                for (path, v) in [("gpu.temp", r.temp), ("gpu.load", r.load), ("gpu.memLoad", r.mem_load), ("gpu.power", r.power.map(round2)), ("gpu.clock", r.clock), ("gpu.vram", r.vram.map(round2)), ("gpu.fan", r.fan)] {
                    place(root, path, v, over);
                }
                for (path, v) in [("gpu.lim.power", r.power_cap), ("gpu.lim.thermal", r.hot)] {
                    if let Some(v) = v.filter(|_| over || at(root, path).is_none()) {
                        put(root, path, json!(v));
                    }
                }
            }
            if let Some(c) = counters {
                let engines = all(c.engines);
                let mine = |low: Option<u32>| low.is_none_or(|l| l == card.luid.0);
                if at(root, "gpu.load").is_none_or(Value::is_null) {
                    place(root, "gpu.load", calc::engines_percent(&engines, mine).map(|v| f64::from(v).round()), false);
                }
                if at(root, "gpu.temp").is_none_or(Value::is_null) && calc::luid_busy(&engines, card.luid.0) {
                    let (temp, fan) = sys::gpu_heat(LUID { LowPart: card.luid.0, HighPart: card.luid.1 });
                    place(root, "gpu.temp", temp.map(f64::from), false);
                    place(root, "gpu.fan", fan.map(f64::from), false);
                }
                let tag = format!("0x{:08x}", card.luid.0);
                let used = all(c.vram).into_iter().filter(|(n, _)| n.to_lowercase().contains(&tag)).map(|(_, v)| v).sum::<f64>();
                place(root, "gpu.vram", (used > 0.0).then(|| round2(used / 1_073_741_824.0)), false);
            }
        }
        if empty(root, &["ram.used"]) {
            let (used, total) = sys::memory();
            place(root, "ram.used", (total > 0).then(|| gb(used)), over);
        }
        if empty(root, &["net.down"]) {
            self.network(root);
        }
    }

    fn network(&mut self, root: &mut Map<String, Value>) {
        let (now, bytes) = (Instant::now(), sys::net_octets_each_way());
        if let Some((then, before)) = self.net {
            let secs = now.saturating_duration_since(then).as_secs_f64();
            if secs > 0.2 {
                let mbit = |a: u64, b: u64| round2(a.saturating_sub(b) as f64 * 8.0 / 1e6 / secs);
                self.rate = Some((mbit(bytes.0, before.0), mbit(bytes.1, before.1)));
                self.net = Some((now, bytes));
            }
        } else {
            self.net = Some((now, bytes));
        }
        if let Some((down, up)) = self.rate {
            root.insert("net".into(), json!({ "down": down, "up": up, "totDown": gb(bytes.0), "totUp": gb(bytes.1) }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(all: &[(&str, f64)]) -> Vec<(String, f64)> {
        all.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn the_processor_is_read_from_windows_counters() {
        let busy = named(&[("0,0", 12.0), ("0,1", 97.4), ("0,_Total", 30.0), ("_Total", 30.4)]);
        assert_eq!(load(&busy), (Some(30.0), Some(97.0)));
        assert_eq!(load(&[]), (None, None));
        let speed = named(&[("0,0", 160.0), ("0,1", 40.0), ("0,16", 150.0), ("_Total", 170.0)]);
        let base = named(&[("0,0", 3400.0), ("0,1", 3400.0), ("0,16", 2500.0), ("_Total", 3400.0)]);
        assert_eq!(clock(&speed, &base, |n| n != "0,16"), Some(5.44));
        assert_eq!(clock(&speed, &base, |n| n == "0,16"), Some(3.75));
        assert_eq!(clock(&speed, &[], |_| true), None);
        assert_eq!(power(&named(&[("RAPL_Package0_PKG", 48_250.0), ("RAPL_Package0_PP0", 31_000.0), ("RAPL_Package0_DRAM", 900.0), ("_Total", 80_150.0)])), Some(48.25));
        assert_eq!(power(&named(&[("RAPL_Package0_PKG", 48_000.0), ("RAPL_Package1_PKG", 50_000.0)])), Some(98.0));
        assert_eq!((power(&named(&[("Battery", 9_000.0)])), power(&named(&[("RAPL_Package0_PKG", 0.0)]))), (None, None));
    }

    #[test]
    fn small_cores_are_told_by_their_class() {
        let core = |class: u8, mask: u64, group: u16| {
            let mut b = vec![0u8; 48];
            b[4] = 48;
            b[9] = class;
            b[30] = 1;
            b[32..40].copy_from_slice(&mask.to_le_bytes());
            b[40..42].copy_from_slice(&group.to_le_bytes());
            b
        };
        let two = [core(1, 0b11, 0), core(1, 0b1100, 0), core(0, 0b1_0000, 0), core(0, 1, 1)].concat();
        assert_eq!(small_of(&cores(&two)), ["0,4", "1,0"]);
        let one = [core(0, 0b11, 0), core(0, 0b1100, 0)].concat();
        assert_eq!((cores(&one).len(), small_of(&cores(&one)).len()), (4, 0), "all of one kind");
        assert!(cores(&two[..60]).len() == 2 && cores(&[]).is_empty(), "a list cut short");
    }

    #[test]
    fn only_empty_places_are_filled_unless_what_is_there_is_old() {
        let mut root = json!({ "cpu": { "load": 40.0, "clock": null }, "hwinfo": "ok" }).as_object().unwrap().clone();
        place(&mut root, "cpu.load", Some(12.0), false);
        place(&mut root, "cpu.clock", Some(5.1), false);
        place(&mut root, "ram.used", Some(9.0), false);
        place(&mut root, "cpu.power", None, false);
        assert_eq!(Value::Object(root.clone()), json!({ "cpu": { "load": 40.0, "clock": 5.1 }, "ram": { "used": 9.0 }, "hwinfo": "ok" }));
        place(&mut root, "cpu.load", Some(12.0), true);
        assert_eq!(at(&root, "cpu.load"), Some(&json!(12.0)));
    }

    #[test]
    fn this_pc_tells_its_memory_and_never_touches_what_hwinfo_sends() {
        let mut own = Itself::default();
        let mut root = Map::new();
        own.fill(&mut root, None, false, false);
        assert!(at(&root, "ram.used").and_then(Value::as_f64).is_some_and(|v| v > 0.0));
        let all = json!({ "cpu": { "load": 1.0, "thread": 2.0, "clock": 3.0, "power": 4.0 }, "gpu": { "temp": 1.0, "load": 2.0, "power": 3.0, "vram": 4.0 }, "ram": { "used": 5.0 }, "net": { "down": 6.0 } });
        let mut full = all.as_object().unwrap().clone();
        let mut quiet = Itself::default();
        quiet.fill(&mut full, Some(Card::default()), false, true);
        assert!(Value::Object(full) == all && quiet.counters.is_none(), "nothing is even asked");
    }
}
