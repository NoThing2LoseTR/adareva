use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::linux::{num, text};
use crate::log;

const FULL: &str = "temperature.gpu,utilization.gpu,utilization.memory,power.draw,clocks.gr,memory.used,fan.speed,name,memory.total,power.limit,clocks_event_reasons.sw_power_cap,clocks_event_reasons.hw_thermal_slowdown,clocks_event_reasons.sw_thermal_slowdown";
const PLAIN: &str = "temperature.gpu,utilization.gpu,utilization.memory,power.draw,clocks.gr,memory.used,fan.speed,name,memory.total,power.limit";
const STALE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub name: String,
    pub temp: Option<f64>,
    pub hot_spot: Option<f64>,
    pub mem_temp: Option<f64>,
    pub load: Option<f64>,
    pub mem_load: Option<f64>,
    pub power: Option<f64>,
    pub clock: Option<f64>,
    pub vram_mib: Option<f64>,
    pub vram_all_mib: Option<f64>,
    pub limit: Option<f64>,
    pub fan: Option<f64>,
    pub power_cap: Option<bool>,
    pub hot: Option<bool>,
}

pub fn parse(line: &str) -> Reading {
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok());
    let flag = |i: usize| f.get(i).and_then(|v| match *v {
        "Active" => Some(true),
        "Not Active" => Some(false),
        _ => None,
    });
    let hot = match (flag(11), flag(12)) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(false) || b.unwrap_or(false)),
    };
    let name = f.get(7).map(|n| crate::pc::plain(n)).unwrap_or_default();
    Reading { name, temp: n(0), load: n(1), mem_load: n(2), power: n(3), clock: n(4), vram_mib: n(5), fan: n(6), vram_all_mib: n(8), limit: n(9), power_cap: flag(10), hot, ..Reading::default() }
}

fn amd_name(ids: &str, device: &str, revision: &str) -> Option<String> {
    let bare = |s: &str| s.trim().trim_start_matches("0x").to_uppercase();
    let (device, revision) = (bare(device), bare(revision));
    ids.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut p = l.splitn(3, ',').map(str::trim);
        (p.next()?.to_uppercase() == device && p.next()?.to_uppercase() == revision).then(|| p.next().map(str::to_string)).flatten()
    })
}

pub fn amd_card(sys: &Path) -> Option<PathBuf> {
    let cards = std::fs::read_dir(sys.join("class/drm")).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().strip_prefix("card").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))));
    cards.map(|p| p.join("device")).filter(|d| text(&d.join("vendor")).as_deref() == Some("0x1002") && !asleep(d)).max_by_key(|d| num(&d.join("mem_info_vram_total")).unwrap_or(0.0) as u64)
}

pub fn asleep(dev: &Path) -> bool {
    text(&dev.join("power/runtime_status")).as_deref() == Some("suspended")
}

pub fn nvidia_card(sys: &Path) -> Option<PathBuf> {
    let has = |d: &Path, file: &str, start: &str| text(&d.join(file)).is_some_and(|t| t.starts_with(start));
    std::fs::read_dir(sys.join("bus/pci/devices")).ok()?.flatten().map(|e| e.path()).find(|d| has(d, "vendor", "0x10de") && has(d, "class", "0x03"))
}

pub fn amd(sys: &Path) -> Option<Reading> {
    let dev = amd_card(sys)?;
    let chip: Option<PathBuf> = std::fs::read_dir(dev.join("hwmon")).ok().and_then(|all| all.flatten().map(|e| e.path()).next());
    let of = |file: &str, scale: f64| num(&chip.as_ref()?.join(file)).map(|v| v / scale);
    let heat = |label: &str| (1..=3).find(|n| chip.as_ref().and_then(|c| text(&c.join(format!("temp{n}_label")))).as_deref() == Some(label)).and_then(|n| of(&format!("temp{n}_input"), 1000.0));
    let ids = std::fs::read_to_string("/usr/share/libdrm/amdgpu.ids").unwrap_or_default();
    let id = |f: &str| text(&dev.join(f)).unwrap_or_default();
    const MIB: f64 = 1024.0 * 1024.0;
    Some(Reading {
        name: amd_name(&ids, &id("device"), &id("revision")).unwrap_or_else(|| "AMD Radeon".into()),
        temp: heat("edge").or_else(|| of("temp1_input", 1000.0)),
        hot_spot: heat("junction"),
        mem_temp: heat("mem"),
        load: num(&dev.join("gpu_busy_percent")),
        mem_load: num(&dev.join("mem_busy_percent")),
        power: of("power1_average", 1e6).or_else(|| of("power1_input", 1e6)),
        limit: of("power1_cap", 1e6),
        clock: of("freq1_input", 1e6),
        vram_mib: num(&dev.join("mem_info_vram_used")).map(|b| b / MIB),
        vram_all_mib: num(&dev.join("mem_info_vram_total")).map(|b| b / MIB),
        fan: of("pwm1", 2.55).map(f64::round),
        ..Reading::default()
    })
}

#[derive(Clone, Default)]
pub struct Gpu(Arc<Mutex<Option<(Instant, Reading)>>>);

impl Reading {
    fn card(self) -> Reading {
        Reading { name: self.name, vram_all_mib: self.vram_all_mib, limit: self.limit, ..Reading::default() }
    }
}

impl Gpu {
    pub fn latest(&self) -> Option<Reading> {
        let now = self.0.lock().ok()?.clone()?;
        (now.0.elapsed() < STALE).then_some(now.1)
    }

    pub fn known(&self) -> Option<Reading> {
        self.0.lock().ok()?.clone().map(|(_, r)| r.card())
    }

    fn set(&self, r: Reading) {
        if let Ok(mut now) = self.0.lock() {
            *now = Some((Instant::now(), r));
        }
    }
}

pub fn start() -> Gpu {
    let gpu = Gpu::default();
    let shared = gpu.clone();
    let _ = std::thread::Builder::new().name("gpu".into()).spawn(move || {
        let mut fields = FULL;
        let mut first = true;
        loop {
            if !std::mem::take(&mut first) {
                crate::okuma::card_rests();
            }
            if crate::pil::now().on_battery {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
            let started = Instant::now();
            let lines = run(fields, &shared);
            if lines == 0 && fields == FULL {
                fields = PLAIN;
                continue;
            }
            let wait = if started.elapsed() < Duration::from_secs(10) && lines == 0 { 60 } else { 5 };
            if crate::okuma::wanted() {
                std::thread::sleep(Duration::from_secs(wait));
            }
        }
    });
    gpu
}

fn run(fields: &str, gpu: &Gpu) -> usize {
    let child = Command::new("nvidia-smi")
        .args([&format!("--query-gpu={fields}"), "--format=csv,noheader,nounits", "-lms", "1000"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            log(&format!("nvidia-smi: {e}"));
            return 0;
        }
    };
    let mut count = 0;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let r = parse(&line);
            if r.temp.is_some() {
                gpu.set(r);
                count += 1;
            }
            if !crate::okuma::wanted() || crate::pil::now().on_battery {
                break;
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_nvidia_smi_reads_as_the_panel_wants() {
        let r = parse("45, 12, 3, 31.42, 210, 1534, 30, NVIDIA GeForce RTX 4070, 12282, 200.00, Not Active, Not Active, Active");
        let want = Reading { name: "NVIDIA GeForce RTX 4070".into(), temp: Some(45.0), load: Some(12.0), mem_load: Some(3.0), power: Some(31.42), clock: Some(210.0), vram_mib: Some(1534.0), vram_all_mib: Some(12282.0), limit: Some(200.0), fan: Some(30.0), power_cap: Some(false), hot: Some(true), ..Reading::default() };
        assert_eq!(r, want);
    }

    #[test]
    fn what_the_card_doesnt_tell_is_left_out() {
        let r = parse("50, 0, 0, [N/A], 210, 900, [N/A], NVIDIA GeForce GTX 1050, 2048, [N/A]");
        assert_eq!((r.power, r.fan, r.power_cap, r.hot), (None, None, None, None));
        assert_eq!(r.temp, Some(50.0));
    }

    #[test]
    fn an_amd_card_is_read_from_its_drivers_files() {
        let root = std::env::temp_dir().join(format!("adareva-amd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let w = |p: &str, v: &str| {
            let f = root.join("class/drm").join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, v).unwrap();
        };
        assert_eq!(amd(&root), None);
        w("card0/device/vendor", "0x1002\n");
        w("card0/device/mem_info_vram_total", "536870912\n");
        w("card1-DP-1/status", "connected\n");
        for (f, v) in [("vendor", "0x1002"), ("mem_info_vram_total", "17163091968"), ("mem_info_vram_used", "7516192768"), ("gpu_busy_percent", "97"), ("mem_busy_percent", "61"), ("device", "0xffff"), ("revision", "0x00")] {
            w(&format!("card1/device/{f}"), v);
        }
        for (f, v) in [("temp1_label", "edge"), ("temp1_input", "55000"), ("temp2_label", "junction"), ("temp2_input", "70000"), ("temp3_label", "mem"), ("temp3_input", "74000"), ("power1_average", "251000000"), ("power1_cap", "263000000"), ("freq1_input", "2430000000"), ("pwm1", "97")] {
            w(&format!("card1/device/hwmon/hwmon4/{f}"), v);
        }
        let r = amd(&root).unwrap();
        assert_eq!((r.temp, r.hot_spot, r.mem_temp, r.load, r.mem_load), (Some(55.0), Some(70.0), Some(74.0), Some(97.0), Some(61.0)));
        assert_eq!((r.power, r.limit, r.clock, r.fan, r.vram_mib), (Some(251.0), Some(263.0), Some(2430.0), Some(38.0), Some(7168.0)));
        assert_eq!(r.name, "AMD Radeon", "a card libdrm has no name for");
        let ids = "# List of AMDGPU IDs\n1.0.0\n747E,\tC8,\tAMD Radeon RX 7800 XT\n747E,\tFF,\tAMD Radeon RX 7700 XT\n";
        assert_eq!(amd_name(ids, "0x747e", "0xc8").as_deref(), Some("AMD Radeon RX 7800 XT"));
        assert_eq!(amd_name(ids, "0x747e", "0x01"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
