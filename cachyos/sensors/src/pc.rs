use std::path::Path;

use serde_json::{Value, json};

use crate::config::Own;
use crate::linux::{Roots, num, text};
use crate::smbios::{self, Stick};
use crate::watts;

pub fn plain(name: &str) -> String {
    let name = name.replace("(R)", " ").replace("(TM)", " ").replace("(tm)", " ");
    let name = name.split(" @").next().unwrap_or_default().split(" with ").next().unwrap_or_default();
    let mut words: Vec<&str> = name.split_whitespace().filter(|w| !matches!(*w, "CPU" | "Processor") && !w.ends_with("-Core")).collect();
    if words.len() > 2 && words[1] == "Gen" {
        words.drain(..2);
    }
    words.join(" ")
}

pub fn short(name: &str) -> String {
    let mut rest = name.trim();
    for front in ["Intel Core ", "Intel ", "AMD Radeon ", "AMD ", "NVIDIA GeForce ", "NVIDIA "] {
        if let Some(r) = rest.strip_prefix(front) {
            rest = r;
            break;
        }
    }
    rest.to_string()
}

fn cpu_name(proc: &Path) -> String {
    let info = std::fs::read_to_string(proc.join("cpuinfo")).unwrap_or_default();
    info.lines().find_map(|l| l.strip_prefix("model name")?.split_once(':')).map(|(_, n)| plain(n)).unwrap_or_default()
}

pub fn installed(meminfo: &str) -> Option<f64> {
    let kb: f64 = meminfo.lines().find_map(|l| l.strip_prefix("MemTotal:")?.trim().strip_suffix("kB")?.trim().parse().ok())?;
    let gb = kb / 1_048_576.0;
    let step = if gb <= 8.0 { 1.0 } else if gb <= 16.0 { 2.0 } else { 8.0 };
    Some((gb / step).ceil() * step)
}

fn cpu_max(sys: &Path) -> Option<f64> {
    let dir = crate::power::package(sys)?;
    let w = |n: usize| num(&dir.join(format!("constraint_{n}_power_limit_uw"))).map(|uw| (uw / 1e6).round()).filter(|w| (15.0..=400.0).contains(w));
    w(1).or_else(|| w(0))
}

pub fn system_name(root: &Path) -> String {
    let release = std::fs::read_to_string(root.join("etc/os-release")).unwrap_or_default();
    let name = release.lines().find_map(|l| l.strip_prefix("NAME=")).map(|n| n.trim_matches('"').trim().to_string()).unwrap_or_default();
    let bare = name.strip_suffix(" Linux").unwrap_or(&name).to_string();
    if bare.is_empty() { "Linux".into() } else { bare }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub cpu: String,
    pub ram: Option<f64>,
    pub cpu_max: Option<f64>,
    pub sticks: Vec<Stick>,
}

pub fn sticks(roots: &Roots) -> Vec<Stick> {
    std::fs::read_to_string(&roots.memory).map(|t| smbios::from_text(&t)).unwrap_or_default()
}

pub fn parts(roots: &Roots) -> Parts {
    Parts { cpu: cpu_name(&roots.proc), ram: text(&roots.proc.join("meminfo")).and_then(|m| installed(&m)), cpu_max: cpu_max(&roots.sys), sticks: sticks(roots) }
}

impl Parts {
    fn ram_speed(&self, own: &Own) -> String {
        match own.ram.trim() {
            "" => smbios::speed(&self.sticks).map(|s| format!("{s} MT/s")).unwrap_or_default(),
            own => own.to_string(),
        }
    }

    fn most(&self) -> Option<f64> {
        self.cpu_max.or_else(|| watts::most(&self.cpu))
    }

    pub fn found_json(&self, gpu: &str, vram: Option<f64>, gpu_max: Option<f64>) -> Value {
        let mut v = self.json(gpu, vram, gpu_max, &Own::default());
        v["ramM"] = json!(smbios::models(&self.sticks));
        v
    }

    pub fn json(&self, gpu: &str, vram: Option<f64>, gpu_max: Option<f64>, own: &Own) -> Value {
        let set = |v: u32| (v > 0).then_some(f64::from(v));
        json!({
            "cpu": self.cpu, "cpuS": short(&self.cpu), "gpu": gpu, "gpuS": short(gpu),
            "ram": self.ram, "vram": vram, "ramS": self.ram_speed(own),
            "cpuMax": set(own.cpu_max).or(self.most()), "gpuMax": set(own.gpu_max).or(gpu_max), "psu": set(own.psu),
            "light": own.light,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_parts_are_short() {
        assert_eq!(plain("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
        assert_eq!(plain("AMD Ryzen 7 7800X3D 8-Core Processor"), "AMD Ryzen 7 7800X3D");
        assert_eq!(plain("AMD Ryzen 7 7840HS with Radeon 780M Graphics"), "AMD Ryzen 7 7840HS");
        assert_eq!((short("Intel Core i7-9700K"), short("AMD Radeon RX 7800 XT")), ("i7-9700K".into(), "RX 7800 XT".into()));
    }

    #[test]
    fn memory_is_what_was_put_in() {
        let gb = |kb: u64| installed(&format!("MemTotal:       {kb} kB\n")).unwrap();
        assert_eq!((gb(7_900_000), gb(16_200_000), gb(32_600_000), gb(49_152_000), gb(65_500_000), gb(98_300_000)), (8.0, 16.0, 32.0, 48.0, 64.0, 96.0));
    }

    #[test]
    fn what_the_user_sets_comes_before_what_the_drivers_say() {
        let p = Parts { cpu: "AMD Ryzen 5 7600".into(), ram: Some(32.0), cpu_max: Some(88.0), sticks: vec![Stick { slot: "A2".into(), gb: 16.0, speed: 6000, model: "Kingston KF560C36-16".into(), ..Stick::default() }] };
        let v = p.json("", None, Some(263.0), &Own { gpu_max: 300, light: Some([60, 75]), ..Own::default() });
        assert_eq!((v["cpuMax"].as_f64(), v["gpuMax"].as_f64(), v["psu"].is_null()), (Some(88.0), Some(300.0), true));
        assert_eq!((v["cpuS"].as_str(), v["light"].clone(), v["ramS"].as_str()), (Some("Ryzen 5 7600"), json!([60, 75]), Some("6000 MT/s")));
        assert_eq!(p.json("", None, None, &Own { ram: "5600 CL30".into(), ..Own::default() })["ramS"], "5600 CL30");
        assert_eq!(p.found_json("", None, None)["ramM"], "Kingston KF560C36-16");
        let p = Parts { cpu: "Intel Core i5-13400F".into(), ..Parts::default() };
        assert_eq!(p.json("", None, None, &Own::default())["cpuMax"].as_f64(), Some(148.0));
        assert!(Parts { cpu: "Some CPU".into(), ..Parts::default() }.json("", None, None, &Own::default())["cpuMax"].is_null());
    }
}
