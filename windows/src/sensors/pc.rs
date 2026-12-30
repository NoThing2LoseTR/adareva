use std::sync::OnceLock;

use serde_json::{Value, json};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{GetPhysicallyInstalledSystemMemory, GetSystemFirmwareTable, RSMB};
use windows::core::w;

use super::card;
use super::disks::{self, Drive};
use super::itself::Card;
use super::smbios::{self, Stick};
use super::watts;
use crate::config::PcCfg;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pc {
    pub tr: bool,
    pub cpu: String,
    pub gpu: String,
    pub ram: Option<f64>,
    pub vram: Option<f64>,
    pub sticks: Vec<Stick>,
    pub gpu_max: Option<f64>,
    pub card: Option<Card>,
    pub drives: Vec<Drive>,
    pub own: Own,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own(pub PcCfg);

impl Own {
    pub fn named(&self, of: &str) -> Option<(usize, &str)> {
        let bare = |s: &str| s.trim().trim_end_matches(':').to_lowercase();
        let of = bare(of);
        self.0.names.iter().enumerate().find(|(_, n)| bare(&n.of) == of).map(|(i, n)| (i, n.name.trim()))
    }

    pub fn found_in(&self, sensor: &str) -> Option<(usize, &str)> {
        let s = sensor.to_lowercase();
        self.0.names.iter().enumerate().find(|(_, n)| n.of.trim().len() > 3 && s.contains(&n.of.trim().to_lowercase())).map(|(i, n)| (i, n.name.trim()))
    }
}

pub fn plain(name: &str) -> String {
    let name = name.replace("(R)", " ").replace("(TM)", " ").replace("(tm)", " ");
    let name = name.split(" @").next().unwrap_or_default();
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

pub fn cpu_name() -> String {
    let mut buf = [0u16; 256];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), w!("ProcessorNameString"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
    if r.is_ok() { plain(&String::from_utf16_lossy(&buf[..end])) } else { String::new() }
}

fn gpu() -> (String, Option<f64>, Option<Card>) {
    const NVIDIA: u32 = 0x10DE;
    let all = unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return (String::new(), None, None) };
        (0..16).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok()).filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).collect::<Vec<_>>()
    };
    let Some(best) = all.iter().max_by_key(|d| d.DedicatedVideoMemory) else { return (String::new(), None, None) };
    let end = best.Description.iter().position(|c| *c == 0).unwrap_or(best.Description.len());
    let gb = (best.DedicatedVideoMemory as f64 / (1u64 << 30) as f64).round();
    (plain(&String::from_utf16_lossy(&best.Description[..end])), (gb >= 2.0).then_some(gb), Some(Card { nvidia: best.VendorId == NVIDIA, luid: (best.AdapterLuid.LowPart, best.AdapterLuid.HighPart) }))
}

fn ram() -> Option<f64> {
    let mut kb = 0u64;
    unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.ok()?;
    (kb > 0).then(|| (kb as f64 / 1_048_576.0).round())
}

fn sticks() -> Vec<Stick> {
    const HEAD: usize = 8;
    let table = unsafe {
        let mut buf = vec![0u8; GetSystemFirmwareTable(RSMB, 0, None) as usize];
        let got = GetSystemFirmwareTable(RSMB, 0, Some(&mut buf)) as usize;
        buf.truncate(got.min(buf.len()));
        buf
    };
    smbios::sticks(table.get(HEAD..).unwrap_or_default())
}

pub fn now(own: &PcCfg) -> Pc {
    static PARTS: OnceLock<Pc> = OnceLock::new();
    let found = PARTS.get_or_init(|| {
        let (gpu, vram, card) = gpu();
        Pc { cpu: cpu_name(), gpu, ram: ram(), vram, card, sticks: sticks(), ..Pc::default() }
    });
    let gpu_max = found.card.filter(|c| c.nvidia).and_then(|_| card::limit());
    Pc { tr: crate::i18n::is_turkish(), gpu_max, drives: disks::drives(), own: Own(own.clone()), ..found.clone() }
}

impl Pc {
    pub fn ram_speed(&self) -> String {
        match self.own.0.ram.trim() {
            "" => smbios::speed(&self.sticks).map(|s| format!("{s} MT/s")).unwrap_or_default(),
            own => own.to_string(),
        }
    }

    pub fn json(&self, cpu: Option<String>, gpu: Option<String>, cpu_max: Option<f64>) -> Value {
        let own = &self.own.0;
        let cpu = if self.cpu.is_empty() { cpu.map(|n| plain(&n)).unwrap_or_default() } else { self.cpu.clone() };
        let gpu = if self.gpu.is_empty() { gpu.map(|n| plain(&n)).unwrap_or_default() } else { self.gpu.clone() };
        let set = |v: u32| (v > 0).then_some(f64::from(v));
        json!({
            "cpu": cpu, "cpuS": short(&cpu), "gpu": gpu, "gpuS": short(&gpu),
            "ram": self.ram, "vram": self.vram, "ramS": self.ram_speed(),
            "cpuMax": set(own.cpu_max).or(cpu_max).or_else(|| watts::most(&cpu)), "gpuMax": set(own.gpu_max).or(self.gpu_max.map(f64::round)), "psu": (own.psu > 0).then_some(own.psu),
            "light": (own.light.len() == 2).then_some(&own.light),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OwnName;

    #[test]
    fn names_of_parts_are_short() {
        assert_eq!(plain("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
        assert_eq!(plain("AMD Ryzen 7 7800X3D 8-Core Processor           "), "AMD Ryzen 7 7800X3D");
        assert_eq!(plain("12th Gen Intel(R) Core(TM) i5-12400F"), "Intel Core i5-12400F");
        assert_eq!(plain("NVIDIA GeForce RTX 4070"), "NVIDIA GeForce RTX 4070");
        assert_eq!(short("Intel Core i7-9700K"), "i7-9700K");
        assert_eq!(short("AMD Ryzen 7 7800X3D"), "Ryzen 7 7800X3D");
        assert_eq!(short("NVIDIA GeForce RTX 4070"), "RTX 4070");
        assert_eq!(short("AMD Radeon RX 7800 XT"), "RX 7800 XT");
        assert_eq!(short("Intel Arc B580 Graphics"), "Arc B580 Graphics");
    }

    #[test]
    fn a_name_of_ones_own_is_found_by_reading_letter_or_sensor() {
        let n = |of: &str, name: &str| OwnName { of: of.into(), name: name.into() };
        let own = Own(PcCfg { names: vec![n("Chassis2", "Front"), n("E:", "Games"), n("DIMM [#3]", "B2")], ..PcCfg::default() });
        assert_eq!(own.named("chassis2 "), Some((0, "Front")));
        assert_eq!(own.named("E"), Some((1, "Games")));
        assert_eq!(own.named("Chassis"), None);
        assert_eq!(own.found_in("DDR5 DIMM [#3]: Some Maker"), Some((2, "B2")));
        assert_eq!(own.found_in("Chassis E"), None, "a letter is no sensor's name");
    }

    #[test]
    fn what_isnt_set_isnt_sent() {
        let pc = Pc { ram: Some(32.0), ..Pc::default() };
        let v = pc.json(Some("AMD Ryzen 5 7600".into()), None, None);
        assert_eq!((v["cpu"].as_str(), v["cpuS"].as_str(), v["ram"].as_f64()), (Some("AMD Ryzen 5 7600"), Some("Ryzen 5 7600"), Some(32.0)));
        assert!(v["psu"].is_null() && v["light"].is_null() && v["vram"].is_null() && v["gpuMax"].is_null());
        assert_eq!((v["ramS"].as_str(), v["cpuMax"].as_f64()), (Some(""), Some(88.0)), "its maker's number");
        assert!(pc.json(Some("Some CPU".into()), None, None)["cpuMax"].is_null());
    }

    #[test]
    fn what_the_pc_says_itself_gives_way_to_what_is_set() {
        let stick = |slot: &str| Stick { slot: slot.into(), gb: 16.0, speed: 6000, ..Stick::default() };
        let found = Pc { sticks: vec![stick("A2"), stick("B2")], gpu_max: Some(219.8), ..Pc::default() };
        let v = found.json(None, None, Some(125.0));
        assert_eq!((v["ramS"].as_str(), v["cpuMax"].as_f64(), v["gpuMax"].as_f64()), (Some("6000 MT/s"), Some(125.0), Some(220.0)));
        let own = Own(PcCfg { ram: " 6400 MT/s ".into(), cpu_max: 90, gpu_max: 200, psu: 750, ..PcCfg::default() });
        let v = Pc { own, ..found }.json(None, None, Some(125.0));
        assert_eq!((v["ramS"].as_str(), v["cpuMax"].as_f64(), v["gpuMax"].as_f64(), v["psu"].as_u64()), (Some("6400 MT/s"), Some(90.0), Some(200.0), Some(750)));
    }

    #[test]
    fn this_pcs_parts_can_be_read() {
        let pc = now(&PcCfg::default());
        assert!(pc.ram.is_none_or(|gb| gb > 0.0));
        assert!(pc.sticks.iter().all(|s| s.gb > 0.0), "{:?}", pc.sticks);
    }
}
