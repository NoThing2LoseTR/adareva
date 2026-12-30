use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Map, Value, json};

use crate::config::{Config, Own};
use crate::gpu::{self, Gpu};
use crate::pc::{self, Parts};
use crate::{dil, smbios, t, tn};

#[derive(Clone, Debug)]
pub struct Roots {
    pub sys: PathBuf,
    pub proc: PathBuf,
    pub power: PathBuf,
    pub memory: PathBuf,
    pub top: PathBuf,
}

impl Roots {
    pub fn real() -> Roots {
        if let Some(t) = std::env::var_os("ADAREVA_TEST_ROOT").map(PathBuf::from) {
            return Roots::at(&t);
        }
        Roots { sys: "/sys".into(), proc: "/proc".into(), power: crate::power::FILE.into(), memory: crate::power::STICKS.into(), top: "/".into() }
    }

    pub fn at(top: &Path) -> Roots {
        Roots { sys: top.join("sys"), proc: top.join("proc"), power: top.join("run/adareva/cpu-power"), memory: top.join("run/adareva/memory"), top: top.into() }
    }

    pub fn is_real(&self) -> bool {
        self.sys == Path::new("/sys")
    }
}

#[derive(Clone, Debug)]
pub struct Chip {
    pub name: String,
    pub dir: PathBuf,
}

pub fn text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

pub fn num(path: &Path) -> Option<f64> {
    text(path)?.parse::<f64>().ok()
}

pub fn battery(sys: &Path) -> Option<(u8, bool)> {
    let (mut full, mut drains, mut mains) = (Vec::new(), false, None);
    for e in std::fs::read_dir(sys.join("class/power_supply")).ok()?.flatten() {
        let (dir, kind) = (e.path(), text(&e.path().join("type")).unwrap_or_default());
        if kind == "Battery" && text(&dir.join("scope")).as_deref() != Some("Device") {
            full.extend(num(&dir.join("capacity")));
            drains |= text(&dir.join("status")).as_deref() == Some("Discharging");
        } else if kind == "Mains" || kind == "USB" {
            mains = Some(mains.unwrap_or(false) || num(&dir.join("online")) == Some(1.0));
        }
    }
    let level = full.iter().sum::<f64>() / full.len().max(1) as f64;
    (!full.is_empty()).then(|| (level.round().clamp(0.0, 100.0) as u8, mains.unwrap_or(!drains)))
}

pub fn chips(sys: &Path) -> Vec<Chip> {
    let Ok(all) = std::fs::read_dir(sys.join("class/hwmon")) else { return Vec::new() };
    let mut out: Vec<Chip> = all
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let name = text(&dir.join("name"))?;
            Some(Chip { name, dir })
        })
        .collect();
    out.sort_by_key(|c| natural(&c.dir));
    out
}

fn natural(p: &Path) -> (String, u64) {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    (name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string(), digits.parse().unwrap_or(0))
}

fn inputs(chip: &Chip, kind: &str) -> Vec<(usize, String, f64)> {
    let Ok(all) = std::fs::read_dir(&chip.dir) else { return Vec::new() };
    let mut out: Vec<(usize, String, f64)> = all
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let n: usize = file.strip_prefix(kind)?.strip_suffix("_input")?.parse().ok()?;
            let value = num(&e.path())?;
            let label = text(&chip.dir.join(format!("{kind}{n}_label"))).unwrap_or_else(|| format!("{kind}{n}"));
            Some((n, label, value))
        })
        .collect();
    out.sort_by_key(|(n, _, _)| *n);
    out
}

pub fn temps(chip: &Chip) -> Vec<(usize, String, f64)> {
    inputs(chip, "temp").into_iter().map(|(n, l, v)| (n, l, v / 1000.0)).collect()
}

fn is_board_chip(name: &str) -> bool {
    ["nct6", "nct7", "it8", "f71", "f81", "w83", "sch"].iter().any(|n| name.starts_with(n))
}

fn is_card_chip(name: &str) -> bool {
    ["amdgpu", "nouveau", "radeon", "i915", "xe", "nvidia"].contains(&name)
}

pub fn cpu_list(s: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for part in s.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                    out.extend(a..=b);
                }
            }
            None => {
                if let Ok(n) = part.trim().parse() {
                    out.push(n);
                }
            }
        }
    }
    out
}

pub fn cpu_times(stat: &str) -> Vec<(String, u64, u64)> {
    stat.lines()
        .filter(|l| l.starts_with("cpu"))
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let name = parts.next()?.to_string();
            let v: Vec<u64> = parts.take(8).filter_map(|p| p.parse().ok()).collect();
            if v.len() < 5 {
                return None;
            }
            let all: u64 = v.iter().sum();
            let idle = v[3] + v[4];
            Some((name, all.saturating_sub(idle), all))
        })
        .collect()
}

pub fn net_bytes(dev: &str, physical: impl Fn(&str) -> bool) -> (u64, u64) {
    let mut rx = 0;
    let mut tx = 0;
    for line in dev.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else { continue };
        let name = name.trim();
        if name == "lo" || !physical(name) {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|p| p.parse().ok()).collect();
        if v.len() >= 9 {
            rx += v[0];
            tx += v[8];
        }
    }
    (rx, tx)
}

pub fn ram_used(meminfo: &str) -> Option<f64> {
    let field = |name: &str| meminfo.lines().find_map(|l| l.strip_prefix(name)?.trim().strip_suffix("kB")?.trim().parse::<f64>().ok());
    let (total, free) = (field("MemTotal:")?, field("MemAvailable:")?);
    Some(round1((total - free) / 1024.0 / 1024.0))
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[derive(Clone, Debug)]
pub struct Found {
    pub what: String,
    pub from: Option<String>,
    pub value: Option<String>,
    pub hint: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub of: String,
    pub kind: ThingKind,
    pub plain: String,
    pub now: String,
    pub left_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThingKind {
    Fan,
    Disk,
    Memory,
}

impl ThingKind {
    pub fn name(self) -> &'static str {
        match self {
            ThingKind::Fan => "fan",
            ThingKind::Disk => "disk",
            ThingKind::Memory => "bellek",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Now {
    pub panel: Value,
    pub found: Vec<Found>,
    pub things: Vec<Thing>,
    pub parts: Value,
}

fn cpu_chip(chips: &[Chip]) -> Option<&Chip> {
    ["coretemp", "zenpower", "k10temp", "cpu_thermal"].iter().find_map(|n| chips.iter().find(|c| c.name == *n))
}

fn whole_cpu(temps: &[(usize, String, f64)]) -> Option<&(usize, String, f64)> {
    ["Package", "Tdie", "Tctl"].iter().find_map(|n| temps.iter().find(|(_, l, _)| l.starts_with(n))).or_else(|| temps.first())
}

pub fn cpu_heat(roots: &Roots) -> Option<f64> {
    cpu_sensor(&roots.sys)?.heat()
}

pub fn cpu_sensor(sys: &Path) -> Option<CpuSensor> {
    let chip = cpu_chip(&chips(sys))?.clone();
    let n = whole_cpu(&temps(&chip))?.0;
    Some(CpuSensor(chip.dir.join(format!("temp{n}_input"))))
}

pub struct CpuSensor(PathBuf);

impl CpuSensor {
    pub fn heat(&self) -> Option<f64> {
        num(&self.0).map(|t| t / 1000.0)
    }
}

const FANS: usize = 6;
const DISKS: usize = 4;

const BOARD_HINT: &str = tn!("Anakartın sensör yongası okunamıyor. Bazı anakartlarda (ASUS gibi) çekirdek satırına acpi_enforce_resources=lax eklenince okunur; ayrıntısı BENIOKU.md'de.");

pub struct Linux {
    roots: Roots,
    fans: Vec<usize>,
    own: Own,
    parts: Parts,
    system: String,
    turned: HashSet<String>,
    gpu: Gpu,
    cpu_before: Option<Vec<(String, u64, u64)>>,
    net_before: Option<(Instant, u64, u64)>,
    rapl_before: Option<(Instant, u64)>,
    throttle_before: Option<u64>,
    throttled: Option<Instant>,
}

const THROTTLE_SHOWN: Duration = Duration::from_secs(10);

impl Linux {
    pub fn new(roots: Roots, cfg: &Config, gpu: Gpu) -> Linux {
        let (parts, system) = (pc::parts(&roots), pc::system_name(&roots.top));
        Linux { roots, fans: cfg.fans.clone(), own: cfg.own.clone(), parts, system, turned: HashSet::new(), gpu, cpu_before: None, net_before: None, rapl_before: None, throttle_before: None, throttled: None }
    }

    pub fn read(&mut self, now: Instant) -> Now {
        let mut root = Map::new();
        let mut found = Vec::new();
        let mut things = Vec::new();
        if self.parts.sticks.is_empty() {
            self.parts.sticks = pc::sticks(&self.roots);
        }
        let chips = chips(&self.roots.sys);
        let board = chips.iter().find(|c| is_board_chip(&c.name));
        self.cpu(&chips, board, now, &mut root, &mut found);
        let parts = self.gpu_values(&mut root, &mut found);
        self.fan_values(&chips, board, &mut root, &mut found, &mut things);
        self.memory(&chips, &mut root, &mut found, &mut things);
        self.disks(&chips, &mut root, &mut found, &mut things);
        self.board(&chips, board, &mut root, &mut found);
        self.network(now, &mut root, &mut found);
        self.errors(&mut root, &mut found);
        Now { panel: Value::Object(root), found, things, parts }
    }

    fn cpu(&mut self, chips: &[Chip], board: Option<&Chip>, now: Instant, root: &mut Map<String, Value>, found: &mut Vec<Found>) {
        const HINT: &str = tn!("İşlemcinin sıcaklık sürücüsü (coretemp ya da k10temp) yüklü değil.");
        let core = cpu_chip(chips);
        let temps = core.map(temps).unwrap_or_default();
        let package = whole_cpu(&temps);
        put(root, found, "cpu.temp", t!("İşlemci sıcaklığı"), package.map(|t| round1(t.2)), core.zip(package).map(|(c, p)| format!("{} › {}", c.name, p.1)), HINT);
        let hottest = most(temps.iter().filter(|(_, l, _)| l.starts_with("Core") || l.starts_with("Tccd")).map(|t| t.2));
        put(root, found, "cpu.hot", t!("En sıcak çekirdek"), hottest.map(round1), core.map(|c| c.name.clone()), HINT);

        let stat = std::fs::read_to_string(self.roots.proc.join("stat")).unwrap_or_default();
        let times = cpu_times(&stat);
        let (mut load, mut busiest) = (None, None);
        if let Some(before) = &self.cpu_before {
            let share = |a: &(String, u64, u64), b: &(String, u64, u64)| {
                let all = a.2.saturating_sub(b.2);
                (all > 0).then(|| (a.1.saturating_sub(b.1) as f64 * 100.0 / all as f64).min(100.0))
            };
            load = times.first().zip(before.first()).and_then(|(a, b)| share(a, b));
            busiest = most(times.iter().skip(1).filter_map(|a| before.iter().find(|b| b.0 == a.0).and_then(|b| share(a, b))));
        }
        if !times.is_empty() {
            self.cpu_before = Some(times);
        }
        put(root, found, "cpu.load", t!("İşlemci yükü"), load.map(|v| v.round()), Some("/proc/stat".into()), "");
        put(root, found, "cpu.thread", t!("En yoğun iş parçacığı"), busiest.map(|v| v.round()), Some("/proc/stat".into()), "");

        let power = self.cpu_power(now);
        put(root, found, "cpu.power", t!("İşlemci gücü"), power.map(round1), Some("adareva-power (RAPL)".into()), t!("Adareva'nın güç yardımcısı (adareva-power) çalışmıyor (sudo systemctl enable --now adareva-power) ya da bu işlemci gücünü söylemiyor."));

        let cpus = self.roots.sys.join("devices/system/cpu");
        let list = |kind: &str| text(&self.roots.sys.join(format!("devices/{kind}/cpus"))).map(|s| cpu_list(&s)).unwrap_or_default();
        let (mut p_cores, e_cores) = (list("cpu_core"), list("cpu_atom"));
        if p_cores.is_empty() {
            p_cores = text(&cpus.join("online")).map(|s| cpu_list(&s)).unwrap_or_default();
        }
        let clock = |n: usize| num(&cpus.join(format!("cpu{n}/cpufreq/scaling_cur_freq"))).map(|khz| round2(khz / 1_000_000.0));
        let fastest = |cores: &[usize]| most(cores.iter().filter_map(|n| clock(*n)));
        let p = fastest(&p_cores).or_else(|| clock(0));
        put(root, found, "cpu.clock", t!("P çekirdek saati (en hızlısı)"), p, Some("cpufreq › scaling_cur_freq".into()), "");
        let e = fastest(&e_cores);
        put(root, found, "cpu.eClock", t!("E çekirdek saati (en hızlısı)"), e, (!e_cores.is_empty()).then(|| "cpufreq › scaling_cur_freq".into()), t!("Bu işlemcide E çekirdek yok ya da Linux göstermiyor."));

        let vcore = board.and_then(|b| inputs(b, "in").into_iter().find(|(n, _, _)| *n == 0)).map(|t| round2(t.2 / 1000.0));
        put(root, found, "cpu.vcore", t!("İşlemci gerilimi (Vcore)"), vcore.filter(|v| (0.3..2.0).contains(v)), board.map(|b| format!("{} › in0", b.name)), BOARD_HINT);
        let vrm = chips.iter().filter(|c| !is_card_chip(&c.name)).flat_map(self::temps).find(|(_, l, t)| l.to_uppercase().starts_with("VRM") && (5.0..150.0).contains(t));
        if vrm.is_some() {
            put(root, found, "cpu.vrm", t!("VRM sıcaklığı"), vrm.map(|t| round1(t.2)), Some(t!("anakart").into()), "");
        }

        let thermal = self.throttle(&cpus, now);
        if let Some(t) = thermal {
            let mut lim = Map::new();
            lim.insert("thermal".into(), json!(t));
            insert(root, "cpu.lim", Value::Object(lim));
            root.insert("throttle".into(), json!(t));
        }
        found.push(Found { what: t!("Isıl kısma").into(), from: thermal.map(|_| t!("thermal_throttle sayaçları").into()), value: thermal.map(|t| if t { t!("var") } else { t!("yok") }.into()), hint: "" });
    }

    fn cpu_power(&mut self, now: Instant) -> Option<f64> {
        let fresh = std::fs::metadata(&self.roots.power).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age < Duration::from_secs(5));
        if fresh && let Some(w) = num(&self.roots.power) {
            return Some(w);
        }
        let energy = num(&crate::power::package(&self.roots.sys)?.join("energy_uj"))? as u64;
        let before = self.rapl_before.replace((now, energy));
        let (at, e0) = before?;
        let secs = now.saturating_duration_since(at).as_secs_f64();
        (secs > 0.2 && energy >= e0).then(|| (energy - e0) as f64 / 1e6 / secs)
    }

    fn throttle(&mut self, cpus: &Path, now: Instant) -> Option<bool> {
        let Ok(all) = std::fs::read_dir(cpus) else { return None };
        let mut total = 0u64;
        let mut any = false;
        for e in all.flatten() {
            let dir = e.path().join("thermal_throttle");
            for f in ["core_throttle_count", "package_throttle_count"] {
                if let Some(v) = num(&dir.join(f)) {
                    total += v as u64;
                    any = true;
                }
            }
        }
        if !any {
            return None;
        }
        if self.throttle_before.is_some_and(|b| total > b) {
            self.throttled = Some(now);
        }
        self.throttle_before = Some(total);
        Some(self.throttled.is_some_and(|t| now.saturating_duration_since(t) < THROTTLE_SHOWN))
    }

    fn gpu_values(&self, root: &mut Map<String, Value>, found: &mut Vec<Found>) -> Value {
        let nvidia = self.gpu.latest();
        let amd = if nvidia.is_none() { gpu::amd(&self.roots.sys) } else { None };
        let from = nvidia.as_ref().map(|_| "nvidia-smi").or_else(|| amd.as_ref().map(|_| "amdgpu")).map(str::to_string);
        let g = nvidia.or(amd).or_else(|| self.gpu.known()).unwrap_or_default();
        let gb = |mib: f64| (mib / 1024.0).round();
        let (vram, limit) = (g.vram_all_mib.map(gb).filter(|v| *v >= 2.0), g.limit.map(f64::round));
        let mut parts = self.parts.json(&g.name, vram, limit, &self.own);
        if let (Some((level, plugged)), Some(parts)) = (battery(&self.roots.sys), parts.as_object_mut()) {
            parts.insert("bat".into(), level.into());
            parts.insert("plug".into(), plugged.into());
        }
        root.insert("pc".into(), parts);
        const HINT: &str = tn!("Ekran kartı değerini söylemiyor. NVIDIA'da nvidia-smi aracı (nvidia-utils), AMD'de amdgpu sürücüsü gerekir.");
        put(root, found, "gpu.temp", t!("Ekran kartı sıcaklığı"), g.temp.map(round1), from.clone(), HINT);
        put(root, found, "gpu.load", t!("Ekran kartı yükü"), g.load, from.clone(), HINT);
        put(root, found, "gpu.memLoad", t!("Bellek denetleyicisi yükü"), g.mem_load, from.clone(), HINT);
        put(root, found, "gpu.power", t!("Ekran kartı gücü"), g.power.map(round1), from.clone(), HINT);
        put(root, found, "gpu.clock", t!("Ekran kartı saati"), g.clock, from.clone(), HINT);
        put(root, found, "gpu.vram", t!("Kullanılan ekran belleği"), g.vram_mib.map(|m| round1(m / 1024.0)), from.clone(), HINT);
        put(root, found, "gpu.fan", t!("Ekran kartı fanı"), g.fan, from.clone(), HINT);
        if g.hot_spot.is_some() || g.mem_temp.is_some() {
            put(root, found, "gpu.hot", t!("Ekran kartının sıcak noktası"), g.hot_spot, from.clone(), HINT);
            put(root, found, "gpu.mem", t!("Ekran belleğinin sıcaklığı"), g.mem_temp, from.clone(), HINT);
        }
        if g.power_cap.is_some() || g.hot.is_some() {
            let mut lim = Map::new();
            if let Some(p) = g.power_cap {
                lim.insert("power".into(), json!(p));
            }
            if let Some(t) = g.hot {
                lim.insert("thermal".into(), json!(t));
            }
            insert(root, "gpu.lim", Value::Object(lim));
        }
        self.parts.found_json(&g.name, vram, limit)
    }

    fn fan_values(&mut self, chips: &[Chip], board: Option<&Chip>, root: &mut Map<String, Value>, found: &mut Vec<Found>, things: &mut Vec<Thing>) {
        let mut all: Vec<Fan> = Vec::new();
        if self.fans.is_empty() {
            for c in chips.iter().filter(|c| !is_card_chip(&c.name)) {
                let is_board = board.is_some_and(|b| b.dir == c.dir);
                for (n, label, rpm) in inputs(c, "fan") {
                    let of = if is_board { format!("fan{n}") } else { format!("{} fan{n}", c.name) };
                    if rpm > 0.0 {
                        self.turned.insert(of.clone());
                    }
                    if self.turned.contains(&of) {
                        all.push(Fan { kind: fan_kind(c, n, &label), of, label: Some(label).filter(|l| *l != format!("fan{n}")), rpm: rpm.round(), from: format!("{} › fan{n}", c.name) });
                    }
                }
            }
            if let [one] = all.as_mut_slice()
                && one.label.is_none()
            {
                one.kind = FanKind::Cpu;
            }
        } else {
            let read = board.map(|b| inputs(b, "fan")).unwrap_or_default();
            for (i, n) in self.fans.iter().enumerate() {
                let kind = [FanKind::Pump, FanKind::Cpu].get(i).copied().unwrap_or(FanKind::Case);
                match (board, read.iter().find(|t| t.0 == *n)) {
                    (Some(b), Some(t)) => all.push(Fan { of: format!("fan{n}"), kind, label: None, rpm: t.2.round(), from: format!("{} › fan{n}", b.name) }),
                    _ => found.push(Found { what: format!("fan{n}"), from: None, value: None, hint: dil::word(BOARD_HINT) }),
                }
            }
        }
        for f in &mut all {
            f.kind = named(&self.own, &f.of).and_then(kind_said).unwrap_or(f.kind);
        }
        if self.fans.is_empty() {
            all.sort_by_key(|f| f.kind);
        }
        if self.fans.is_empty() || all.iter().all(|f| place(&self.own, &f.of) < usize::MAX) {
            all.sort_by_key(|f| place(&self.own, &f.of));
        }
        let mut case = 0;
        let mut list = Vec::new();
        for (i, f) in all.iter().enumerate() {
            let plain = f.label.clone().unwrap_or_else(|| match f.kind {
                FanKind::Pump => t!("Pompa").into(),
                FanKind::Cpu => t!("İşlemci").into(),
                FanKind::Case => {
                    case += 1;
                    t!("Kasa {}", case)
                }
            });
            let name = named(&self.own, &f.of).map_or_else(|| plain.clone(), str::to_string);
            found.push(Found { what: format!("Fan: {name}"), from: Some(f.from.clone()), value: Some(t!("{} dev/dk", f.rpm)), hint: "" });
            things.push(Thing { of: f.of.clone(), kind: ThingKind::Fan, plain, now: t!("{} dev/dk", f.rpm), left_out: i >= FANS });
            list.push(json!({ "n": name, "rpm": f.rpm, "pump": f.kind == FanKind::Pump }));
        }
        if all.is_empty() {
            found.push(Found { what: t!("Fanlar").into(), from: None, value: None, hint: dil::word(BOARD_HINT) });
            return;
        }
        list.truncate(FANS);
        root.insert("fans".into(), Value::Array(list));
        let of = |k: FanKind| all.iter().filter(move |f| f.kind == k).map(|f| f.rpm);
        let cases: Vec<f64> = of(FanKind::Case).collect();
        let avg = (!cases.is_empty()).then(|| (cases.iter().sum::<f64>() / cases.len() as f64).round());
        root.insert("cool".into(), json!({ "pump": of(FanKind::Pump).next(), "cpu": of(FanKind::Cpu).next(), "case": avg }));
    }

    fn memory(&self, chips: &[Chip], root: &mut Map<String, Value>, found: &mut Vec<Found>, things: &mut Vec<Thing>) {
        let used = std::fs::read_to_string(self.roots.proc.join("meminfo")).ok().and_then(|m| ram_used(&m));
        put(root, found, "ram.used", t!("Kullanılan bellek"), used, Some("/proc/meminfo".into()), "");
        let heat = chips.iter().filter(|c| c.name == "spd5118" || c.name == "jc42").filter_map(|c| temps(c).first().map(|t| round1(t.2)));
        let mut list = Vec::new();
        let mut heat: Vec<(String, f64)> = heat.enumerate().map(|(i, t)| (format!("dimm{}", i + 1), t)).collect();
        let sticks = &self.parts.sticks;
        let names: Vec<String> = (0..heat.len()).map(|i| sticks.get(i).filter(|_| sticks.len() == heat.len()).map_or_else(|| smbios::dimm("", i + 1), |s| s.name(i + 1))).collect();
        let names_n = names.len();
        let mut named_so: Vec<String> = names;
        let mut order: Vec<usize> = (0..heat.len()).collect();
        order.sort_by_key(|i| place(&self.own, &heat[*i].0));
        for i in order {
            let ((of, t), plain) = (std::mem::take(&mut heat[i]), std::mem::take(&mut named_so[i]));
            list.push(json!({ "n": named(&self.own, &of).unwrap_or(&plain), "t": t }));
            let stick = sticks.get(i).filter(|_| sticks.len() == names_n);
            let now = [Some(format!("{t:.0}°")), stick.map(|s| s.model.clone()), stick.map(|s| format!("{:.0} GB", s.gb))];
            things.push(Thing { of, kind: ThingKind::Memory, plain, now: now.into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "), left_out: false });
        }
        found.push(Found {
            what: t!("Bellek sıcaklığı (DIMM)").into(),
            from: (!list.is_empty()).then(|| "spd5118".into()),
            value: (!list.is_empty()).then(|| list.iter().map(|d| format!("{} °C", d["t"])).collect::<Vec<_>>().join(", ")),
            hint: t!("DDR5 bellekte spd5118 sürücüsü gerekiyor (yeni çekirdeklerde kendiliğinden gelir); eski belleklerin çoğu sıcaklığını söylemez."),
        });
        if !list.is_empty() {
            insert(root, "ram.dimm", Value::Array(list));
        }
    }

    fn disks(&self, chips: &[Chip], root: &mut Map<String, Value>, found: &mut Vec<Found>, things: &mut Vec<Thing>) {
        const HINT: &str = tn!("SATA disklerin sıcaklığı için drivetemp modülü gerekiyor (kurulum yükler).");
        let disks = disk_temps(&self.roots, chips);
        let system = system_disks(&self.roots);
        let labels = disk_labels(&self.roots);
        let mut out: Vec<(usize, Value, Thing)> = Vec::new();
        if !system.is_empty() {
            let mine: Vec<Option<&DiskTemp>> = system.iter().map(|s| disks.iter().find(|d| &d.disk == s)).collect();
            let raid = match btrfs_profile(&self.roots) {
                Some(p) if p.starts_with("RAID") => Some(p),
                _ => None,
            };
            let plain = match (system.len(), raid) {
                (1, _) => self.system.clone(),
                (_, Some(p)) => format!("{} {p}", self.system),
                (n, None) => format!("{} ×{n} SSD", self.system),
            };
            let name = named(&self.own, "/").unwrap_or(&plain);
            let heat: Vec<Option<f64>> = mine.iter().map(|d| d.map(|d| round1(d.temp))).collect();
            for (s, d) in system.iter().zip(&mine) {
                let from = d.map(|d| {
                    let span = d.span.map(|(lo, hi)| t!(" · bu açılışta {}–{}°", lo.round(), hi.round())).unwrap_or_default();
                    format!("{} · {} · {}{span}", d.disk, short_model(&d.model), d.sensor)
                });
                found.push(Found { what: format!("Disk: {name}"), from: from.or_else(|| Some(s.clone())), value: d.map(|d| format!("{} °C", round1(d.temp))), hint: dil::word(HINT) });
            }
            let t = if heat.len() == 1 { json!(heat[0]) } else { json!(heat) };
            let shown = json!({ "n": name, "t": t, "hdd": system.iter().any(|d| self.spins(d)) });
            let now = heat.iter().flatten().map(|t| format!("{t:.0}°")).collect::<Vec<_>>().join(" · ");
            let at = self.own.names.iter().position(|(of, _)| of == "/").map_or(0, |i| i + 1);
            out.push((at, shown, Thing { of: "/".into(), kind: ThingKind::Disk, plain: plain.clone(), now, left_out: false }));
        }
        let others: Vec<&DiskTemp> = disks.iter().filter(|d| !system.contains(&d.disk)).collect();
        for d in others {
            let model = short_model(&d.model);
            let plain = labels.iter().find(|(disk, _)| *disk == d.disk).map(|(_, l)| l.clone()).unwrap_or_else(|| if model.is_empty() { d.disk.clone() } else { model.clone() });
            let of = if model.is_empty() { d.disk.clone() } else { model };
            let (at, own) = disk_name(&self.own, d).map_or((usize::MAX, ""), |(i, n)| (i + 1, n));
            let name = if own.is_empty() { plain.as_str() } else { own };
            found.push(Found { what: format!("Disk: {name}"), from: Some(format!("{} · {} · {}", d.disk, short_model(&d.model), d.sensor)), value: Some(format!("{} °C", round1(d.temp))), hint: "" });
            let shown = json!({ "n": name, "t": round1(d.temp), "hdd": self.spins(&d.disk) });
            out.push((at, shown, Thing { of, kind: ThingKind::Disk, plain: plain.clone(), now: format!("{:.0}°", d.temp), left_out: false }));
        }
        if disks.is_empty() {
            found.push(Found { what: t!("Disk sıcaklığı").into(), from: None, value: None, hint: dil::word(HINT) });
        }
        out.sort_by_key(|(at, _, _)| *at);
        things.extend(out.iter().enumerate().map(|(i, (_, _, t))| Thing { left_out: i >= DISKS, ..t.clone() }));
        if !out.is_empty() {
            root.insert("disks".into(), out.into_iter().take(DISKS).map(|(_, v, _)| v).collect());
        }
    }

    fn spins(&self, disk: &str) -> bool {
        num(&self.roots.sys.join("class/block").join(disk).join("queue/rotational")) == Some(1.0)
    }

    fn board(&self, chips: &[Chip], board: Option<&Chip>, root: &mut Map<String, Value>, found: &mut Vec<Found>) {
        let of_board = board.map(temps).unwrap_or_default();
        let pch = of_board.iter().find(|(_, l, _)| l == "PCH_CHIP_TEMP").or_else(|| of_board.iter().find(|(_, l, _)| l.starts_with("PCH_CHIP"))).cloned();
        let pch = pch.map(|t| (board.map(|b| b.name.clone()).unwrap_or_default(), t)).or_else(|| {
            let own = chips.iter().filter(|c| !is_card_chip(&c.name)).flat_map(|c| temps(c).into_iter().map(|t| (c.name.clone(), t)));
            own.into_iter().find(|(_, t)| matches!(t.1.to_lowercase().as_str(), "chipset" | "pch"))
        });
        let from = pch.as_ref().map(|(c, t)| format!("{c} › {}", t.1));
        put(root, found, "mb.pch", t!("Yonga seti"), pch.map(|(_, t)| round1(t.2)).filter(|t| *t > 0.0 && *t < 125.0), from, BOARD_HINT);
        let asus = text(&self.roots.sys.join("class/dmi/id/board_vendor")).is_some_and(|v| v.to_uppercase().contains("ASUS"));
        let volts = board.map(|b| inputs(b, "in")).unwrap_or_default();
        let all = chips.iter().filter(|c| !is_card_chip(&c.name)).flat_map(|c| inputs(c, "in").into_iter().map(|t| (c.name.clone(), t))).collect::<Vec<_>>();
        let v = |label: &str, n: usize, times: f64, range: std::ops::Range<f64>| {
            let by_label = all.iter().find(|(_, t)| t.1.to_uppercase().starts_with(label)).map(|(c, t)| (round2(t.2 / 1000.0), format!("{c} › {}", t.1)));
            let known = if asus { volts.iter().find(|t| t.0 == n).map(|t| (round2(t.2 / 1000.0 * times), format!("{} › in{n}", board.map_or("", |b| &b.name)))) } else { None };
            by_label.filter(|x| range.contains(&x.0)).or(known.filter(|x| range.contains(&x.0)))
        };
        const HINT: &str = tn!("Linux bu anakartta hangi girişin hangi gerilim olduğunu bilmiyor.");
        for (field, what, x) in [("mb.v12", "+12V", v("+12V", 4, 12.0, 10.5..13.5)), ("mb.v5", "+5V", v("+5V", 1, 5.0, 4.4..5.6)), ("mb.v33", "+3.3V", v("+3.3V", 3, 1.0, 2.9..3.7))] {
            put(root, found, field, what, x.as_ref().map(|x| x.0), x.map(|x| x.1), if board.is_none() { BOARD_HINT } else { HINT });
        }
    }

    fn network(&mut self, now: Instant, root: &mut Map<String, Value>, found: &mut Vec<Found>) {
        let dev = std::fs::read_to_string(self.roots.proc.join("net/dev")).unwrap_or_default();
        let class = self.roots.sys.join("class/net");
        let (rx, tx) = net_bytes(&dev, |name| class.join(name).join("device").exists());
        let before = self.net_before.replace((now, rx, tx));
        let rates = before.and_then(|(at, r0, t0)| {
            let secs = now.saturating_duration_since(at).as_secs_f64();
            (secs > 0.2).then(|| (rx.saturating_sub(r0) as f64 * 8.0 / 1e6 / secs, tx.saturating_sub(t0) as f64 * 8.0 / 1e6 / secs))
        });
        if let Some((down, up)) = rates {
            let gb = |bytes: u64| round1(bytes as f64 / 1024.0 / 1024.0 / 1024.0);
            root.insert("net".into(), json!({ "down": round1(down), "up": round1(up), "totDown": gb(rx), "totUp": gb(tx) }));
        }
        found.push(Found { what: t!("Ağ (indirme / yükleme)").into(), from: rates.map(|_| "/proc/net/dev".into()), value: rates.map(|(d, u)| format!("{:.1} / {:.1} Mbit/s", d, u)), hint: "" });
    }

    fn errors(&self, root: &mut Map<String, Value>, found: &mut Vec<Found>) {
        let dir = self.roots.sys.join("devices/system/edac/mc");
        let controllers: Vec<PathBuf> = std::fs::read_dir(&dir).map(|all| all.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("mc")).map(|e| e.path()).collect()).unwrap_or_default();
        let (count, from) = if controllers.is_empty() {
            (if self.roots.is_real() { kernel_errors() } else { None }, t!("çekirdek günlüğü (journalctl -k)"))
        } else {
            (Some(controllers.iter().map(|c| num(&c.join("ce_count")).unwrap_or(0.0) + num(&c.join("ue_count")).unwrap_or(0.0)).sum::<f64>() as u64), "EDAC")
        };
        if let Some(c) = count {
            root.insert("whea".into(), json!(c));
        }
        found.push(Found { what: t!("Donanım hataları (WHEA yerine)").into(), from: count.map(|_| from.into()), value: count.map(|c| c.to_string()), hint: t!("Çekirdek günlüğü okunamadı.") });
    }
}

fn most(all: impl Iterator<Item = f64>) -> Option<f64> {
    all.fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum FanKind {
    Pump,
    Cpu,
    Case,
}

struct Fan {
    of: String,
    kind: FanKind,
    label: Option<String>,
    rpm: f64,
    from: String,
}

fn kind_said(name: &str) -> Option<FanKind> {
    let l = name.to_lowercase();
    let says = |all: &[&str]| all.iter().any(|w| l.contains(w));
    if says(&["pump", "aio", "pompa"]) {
        Some(FanKind::Pump)
    } else if says(&["cpu", "processor", "işlemci", "radyatör", "radiator"]) {
        Some(FanKind::Cpu)
    } else {
        None
    }
}

fn fan_kind(chip: &Chip, n: usize, label: &str) -> FanKind {
    let on_board = match &chip.name {
        c if c.starts_with("nct6") => n == 2,
        c if is_board_chip(c) => n == 1,
        _ => false,
    };
    kind_said(label).unwrap_or(if label == format!("fan{n}") && on_board { FanKind::Cpu } else { FanKind::Case })
}

fn named<'a>(own: &'a Own, of: &str) -> Option<&'a str> {
    own.names.iter().find(|(o, _)| o.eq_ignore_ascii_case(of)).map(|(_, n)| n.as_str()).filter(|n| !n.is_empty())
}

fn place(own: &Own, of: &str) -> usize {
    own.names.iter().position(|(o, _)| o.eq_ignore_ascii_case(of)).unwrap_or(usize::MAX)
}

fn disk_name<'a>(own: &'a Own, d: &DiskTemp) -> Option<(usize, &'a str)> {
    let (model, short) = (d.model.to_lowercase(), short_model(&d.model).to_lowercase());
    let is = |of: &str| {
        let of = of.to_lowercase();
        of == d.disk || (of.len() > 3 && !of.starts_with("fan") && !of.starts_with("dimm") && (model.contains(&of) || short == of))
    };
    own.names.iter().enumerate().find(|(_, (of, _))| is(of)).map(|(i, (_, n))| (i, n.as_str()))
}

fn put(root: &mut Map<String, Value>, found: &mut Vec<Found>, field: &str, what: &str, value: Option<f64>, from: Option<String>, hint: &'static str) {
    if let Some(v) = value {
        insert(root, field, json!(v));
    }
    found.push(Found { what: what.into(), from: value.and(from), value: value.map(|v| format!("{v}")), hint: dil::word(hint) });
}

fn insert(root: &mut Map<String, Value>, field: &str, value: Value) {
    let mut parts = field.split('.');
    let Some(first) = parts.next() else { return };
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        root.insert(first.into(), value);
        return;
    }
    let entry = root.entry(first.to_string()).or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(m) = entry {
        insert(m, &rest.join("."), value);
    }
}

#[derive(Clone, Debug)]
pub struct DiskTemp {
    pub disk: String,
    pub model: String,
    pub temp: f64,
    pub sensor: String,
    pub span: Option<(f64, f64)>,
}

pub fn disk_temps(roots: &Roots, chips: &[Chip]) -> Vec<DiskTemp> {
    let block = roots.sys.join("class/block");
    let Ok(all) = std::fs::read_dir(&block) else { return Vec::new() };
    let disks: Vec<(String, PathBuf)> = all
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let dir = e.path();
            (!dir.join("partition").exists()).then_some(())?;
            Some((name, std::fs::canonicalize(dir.join("device")).ok()?))
        })
        .collect();
    let mut out = Vec::new();
    for chip in chips.iter().filter(|c| c.name == "nvme" || c.name == "drivetemp") {
        let Ok(dev) = std::fs::canonicalize(chip.dir.join("device")) else { continue };
        let Some(t) = temps(chip).first().map(|t| t.2) else { continue };
        for (name, _) in disks.iter().filter(|(_, d)| *d == dev) {
            let model = text(&block.join(name).join("device/model")).unwrap_or_default();
            let sensor = chip.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let span = num(&chip.dir.join("temp1_lowest")).zip(num(&chip.dir.join("temp1_highest"))).map(|(lo, hi)| (lo / 1000.0, hi / 1000.0));
            out.push(DiskTemp { disk: name.clone(), model, temp: t, sensor, span });
        }
    }
    out.sort_by(|a, b| a.disk.cmp(&b.disk));
    out
}

fn disk_labels(roots: &Roots) -> Vec<(String, String)> {
    let Ok(all) = std::fs::read_dir(roots.top.join("dev/disk/by-label")) else { return Vec::new() };
    let mut best: Vec<(String, String, f64)> = Vec::new();
    for e in all.flatten() {
        let Some(part) = std::fs::read_link(e.path()).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())) else { continue };
        let Some(disk) = disk_of(roots, &part) else { continue };
        let size = num(&roots.sys.join("class/block").join(&part).join("size")).unwrap_or(0.0);
        if size < 4_000_000.0 {
            continue;
        }
        let label = udev_name(&e.file_name().to_string_lossy());
        match best.iter_mut().find(|b| b.0 == disk) {
            Some(b) if b.2 >= size => {}
            Some(b) => (b.1, b.2) = (label, size),
            None => best.push((disk, label, size)),
        }
    }
    best.into_iter().map(|(d, l, _)| (d, l)).collect()
}

fn udev_name(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'\\' && b.get(i + 1) == Some(&b'x')).then(|| s.get(i + 2..i + 4)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(c) = hex {
            out.push(c);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn system_disks(roots: &Roots) -> Vec<String> {
    let mounts = std::fs::read_to_string(roots.proc.join("mounts")).unwrap_or_default();
    let Some((source, kind)) = mounts.lines().find_map(|l| {
        let p: Vec<&str> = l.split_whitespace().collect();
        (p.len() >= 3 && p[1] == "/").then(|| (p[0].to_string(), p[2].to_string()))
    }) else {
        return Vec::new();
    };
    let Some(part) = source.strip_prefix("/dev/").map(str::to_string) else { return Vec::new() };
    let mut parts = vec![part.clone()];
    if kind == "btrfs"
        && let Ok(all) = std::fs::read_dir(roots.sys.join("fs/btrfs"))
    {
        for fs in all.flatten() {
            let names: Vec<String> = std::fs::read_dir(fs.path().join("devices")).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            if names.contains(&part) {
                parts = names;
                break;
            }
        }
    }
    let mut disks: Vec<String> = parts.iter().filter_map(|p| disk_of(roots, p)).collect();
    disks.sort();
    disks.dedup();
    disks
}

pub fn btrfs_profile(roots: &Roots) -> Option<String> {
    let mounts = std::fs::read_to_string(roots.proc.join("mounts")).ok()?;
    let source = mounts.lines().find_map(|l| {
        let p: Vec<&str> = l.split_whitespace().collect();
        (p.len() >= 3 && p[1] == "/" && p[2] == "btrfs").then(|| p[0].trim_start_matches("/dev/").to_string())
    })?;
    for fs in std::fs::read_dir(roots.sys.join("fs/btrfs")).ok()?.flatten() {
        let has = std::fs::read_dir(fs.path().join("devices")).map(|d| d.flatten().any(|e| e.file_name().to_string_lossy() == source)).unwrap_or(false);
        if !has {
            continue;
        }
        let best = std::fs::read_dir(fs.path().join("allocation/data")).ok()?.flatten().filter(|e| e.path().is_dir()).max_by_key(|e| num(&e.path().join("total_bytes")).unwrap_or(0.0) as u64)?;
        let name = best.file_name().to_string_lossy().to_lowercase();
        return Some(match name.as_str() {
            "single" => t!("tek kopya").into(),
            "dup" => "DUP".into(),
            n => n.strip_prefix("raid").map(|r| format!("RAID {}", r.to_uppercase())).unwrap_or_else(|| n.to_uppercase()),
        });
    }
    None
}

pub fn short_model(model: &str) -> String {
    let words: Vec<&str> = model.split_whitespace().collect();
    let (maker, rest) = match words.first().map(|w| w.to_uppercase()).as_deref() {
        Some("SAMSUNG") => ("Samsung", &words[1..]),
        Some("KINGSTON") => ("Kingston", &words[1..]),
        Some("WDC") => ("WD", &words[1..]),
        Some("CRUCIAL") => ("Crucial", &words[1..]),
        _ => ("", &words[..]),
    };
    let rest: Vec<&str> = rest.iter().copied().filter(|w| !w.eq_ignore_ascii_case("SSD") && !["GB", "TB"].iter().any(|u| w.to_uppercase().ends_with(u))).collect();
    let mut code = rest.join(" ");
    if maker == "Kingston" && !code.contains(' ') && code.len() > 6 {
        code.truncate(6);
    }
    if (code.starts_with("ST") || code.starts_with("WD"))
        && let Some((front, _)) = code.split_once('-')
    {
        code = front.to_string();
    }
    let maker = if code.starts_with("WD") { "" } else { maker };
    format!("{maker} {code}").trim().to_string()
}

fn kernel_errors() -> Option<u64> {
    use std::sync::Mutex;
    static LAST: Mutex<(Option<Instant>, Option<u64>, bool)> = Mutex::new((None, None, false));
    let mut last = LAST.lock().ok()?;
    let stale = last.0.is_none_or(|at| at.elapsed().as_secs() >= 60);
    if stale && !last.2 {
        last.2 = true;
        std::thread::spawn(|| {
            let found = count_kernel_errors();
            if let Ok(mut l) = LAST.lock() {
                *l = (Some(Instant::now()), found, false);
            }
        });
    }
    last.1
}

fn count_kernel_errors() -> Option<u64> {
    let exe = crate::jobs::which("journalctl")?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["-k", "-b", "-q", "--no-pager", "-o", "cat", "-g", "Hardware Error|AER: (Corrected|Uncorrected|Multiple)|EDAC .* (CE|UE) "]);
    match crate::jobs::run(cmd, &crate::jobs::Progress::quiet(), std::time::Duration::from_secs(20)) {
        Ok(out) => Some(out.lines().filter(|l| !l.trim().is_empty()).count() as u64),
        Err(why) if why.trim().is_empty() => Some(0),
        Err(_) => None,
    }
}

fn disk_of(roots: &Roots, part: &str) -> Option<String> {
    let dir = roots.sys.join("class/block").join(part);
    if !dir.join("partition").exists() {
        return dir.exists().then(|| part.to_string());
    }
    let real = std::fs::canonicalize(&dir).ok()?;
    Some(real.parent()?.file_name()?.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_lists_read_as_linux_writes_them() {
        assert_eq!(cpu_list("0-3,8,10-11\n"), vec![0, 1, 2, 3, 8, 10, 11]);
        assert_eq!(cpu_list(""), Vec::<usize>::new());
    }

    #[test]
    fn cpu_times_count_idle_and_iowait_as_idle() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 60 0 20 400 20 0 0 0 0 0\nintr 1 2 3\n";
        let t = cpu_times(stat);
        assert_eq!(t[0], ("cpu".to_string(), 150, 1000));
        assert_eq!(t[1], ("cpu0".to_string(), 80, 500));
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn only_the_pcs_own_adapters_count() {
        let dev = "Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n    lo: 500 5 0 0 0 0 0 0 500 5 0 0 0 0 0 0\n  enp5s0: 1000 10 0 0 0 0 0 0 200 2 0 0 0 0 0 0\n docker0: 9999 1 0 0 0 0 0 0 9999 1 0 0 0 0 0 0\n";
        assert_eq!(net_bytes(dev, |n| n == "enp5s0"), (1000, 200));
    }

    #[test]
    fn used_memory_is_total_less_available() {
        let m = "MemTotal:       49152000 kB\nMemFree:         1000000 kB\nMemAvailable:   30000000 kB\n";
        assert_eq!(ram_used(m), Some(18.3));
    }

    pub fn a_pc(root: &Path) -> Roots {
        use std::os::unix::fs::symlink;
        let _ = std::fs::remove_dir_all(root);
        let w = |p: &str, v: &str| {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, v).unwrap();
        };
        let dir = |p: &str| std::fs::create_dir_all(root.join(p)).unwrap();
        let link = |to: &str, from: &str| {
            std::fs::create_dir_all(root.join(from).parent().unwrap()).unwrap();
            symlink(root.join(to), root.join(from)).unwrap();
        };
        w("sys/devices/platform/coretemp.0/hwmon/hwmon3/name", "coretemp\n");
        for (n, label, t) in [(1, "Package id 0", 47000), (2, "Core 0", 44000), (3, "Core 4", 51000), (4, "Core 8", 46000)] {
            w(&format!("sys/devices/platform/coretemp.0/hwmon/hwmon3/temp{n}_label"), label);
            w(&format!("sys/devices/platform/coretemp.0/hwmon/hwmon3/temp{n}_input"), &format!("{t}\n"));
        }
        link("sys/devices/platform/coretemp.0/hwmon/hwmon3", "sys/class/hwmon/hwmon3");
        let nct = "sys/devices/platform/nct6775.656/hwmon/hwmon5";
        w(&format!("{nct}/name"), "nct6798\n");
        for (n, rpm) in [(1, 1028), (2, 1095), (3, 0), (4, 1068), (5, 1090), (7, 2419)] {
            w(&format!("{nct}/fan{n}_input"), &format!("{rpm}\n"));
        }
        for (n, mv) in [(0, 1359), (1, 1008), (3, 3312), (4, 992)] {
            w(&format!("{nct}/in{n}_input"), &format!("{mv}\n"));
        }
        w(&format!("{nct}/temp7_label"), "PCH_CHIP_TEMP");
        w(&format!("{nct}/temp7_input"), "61000");
        link(nct, "sys/class/hwmon/hwmon5");
        w("sys/class/dmi/id/board_vendor", "ASUSTeK COMPUTER INC.\n");
        for (i, t) in [(6, 48500), (7, 46250)] {
            w(&format!("sys/devices/pci0000:00/i2c-0/0-005{i}/hwmon/hwmon{i}0/name"), "spd5118");
            w(&format!("sys/devices/pci0000:00/i2c-0/0-005{i}/hwmon/hwmon{i}0/temp1_input"), &t.to_string());
            link(&format!("sys/devices/pci0000:00/i2c-0/0-005{i}/hwmon/hwmon{i}0"), &format!("sys/class/hwmon/hwmon{i}0"));
        }
        for (ctrl, disk, model, t) in [("nvme0", "nvme0n1", "Samsung SSD 990 PRO 2TB", 39850), ("nvme1", "nvme1n1", "WD_BLACK SN850X 1000GB", 41000)] {
            let c = format!("sys/devices/pci0000:00/{ctrl}");
            w(&format!("{c}/model"), model);
            w(&format!("{c}/hwmon9{}/name", &ctrl[4..]), "nvme");
            w(&format!("{c}/hwmon9{}/temp1_input", &ctrl[4..]), &t.to_string());
            link(&c, &format!("{c}/hwmon9{}/device", &ctrl[4..]));
            link(&format!("{c}/hwmon9{}", &ctrl[4..]), &format!("sys/class/hwmon/hwmon9{}", &ctrl[4..]));
            w(&format!("{c}/{disk}/queue/rotational"), "0\n");
            link(&c, &format!("{c}/{disk}/device"));
            link(&format!("{c}/{disk}"), &format!("sys/class/block/{disk}"));
        }
        for (host, disk, model, t) in [("0:0:0:0", "sda", "Samsung SSD 870 ", 33000), ("1:0:0:0", "sdb", "CT500MX500SSD1", 35000), ("2:0:0:0", "sdc", "ST2000DM008-2FR1", 36000)] {
            let d = format!("sys/devices/pci0000:00/ata/{host}");
            w(&format!("{d}/model"), model);
            w(&format!("{d}/hwmon/hwmon8{}/name", &disk[2..]), "drivetemp");
            w(&format!("{d}/hwmon/hwmon8{}/temp1_input", &disk[2..]), &t.to_string());
            link(&d, &format!("{d}/hwmon/hwmon8{}/device", &disk[2..]));
            link(&format!("{d}/hwmon/hwmon8{}", &disk[2..]), &format!("sys/class/hwmon/hwmon8{}", &disk[2..]));
            w(&format!("{d}/block/{disk}/queue/rotational"), if disk == "sdc" { "1\n" } else { "0\n" });
            link(&d, &format!("{d}/block/{disk}/device"));
            link(&format!("{d}/block/{disk}"), &format!("sys/class/block/{disk}"));
        }
        for (disk, part, size) in [("sda", "sda2", 200_000_000), ("sdb", "sdb1", 200_000_000), ("sdc", "sdc1", 3_900_000_000u64), ("sdc", "sdc2", 1_000_000)] {
            let d = std::fs::canonicalize(root.join(format!("sys/class/block/{disk}"))).unwrap();
            std::fs::create_dir_all(d.join(part)).unwrap();
            std::fs::write(d.join(part).join("partition"), "2").unwrap();
            std::fs::write(d.join(part).join("size"), size.to_string()).unwrap();
            symlink(d.join(part), root.join(format!("sys/class/block/{part}"))).unwrap();
        }
        dir("dev/disk/by-label");
        symlink("../../sdc1", root.join("dev/disk/by-label/Film\\x20Ar\\xc5\\x9fivi")).unwrap();
        symlink("../../sdc2", root.join("dev/disk/by-label/EFI")).unwrap();
        dir("sys/fs/btrfs/0b1e5a0c/devices/sda2");
        dir("sys/fs/btrfs/0b1e5a0c/devices/sdb1");
        w("sys/fs/btrfs/0b1e5a0c/allocation/data/raid0/total_bytes", "214748364800\n");
        w("sys/fs/btrfs/0b1e5a0c/allocation/data/single/total_bytes", "8388608\n");
        w("proc/mounts", "/dev/sda2 / btrfs rw,noatime 0 0\n/dev/sdc1 /mnt/arsiv ntfs3 rw 0 0\n");
        w("etc/os-release", "NAME=\"CachyOS Linux\"\nPRETTY_NAME=\"CachyOS\"\nID=cachyos\n");
        w("sys/devices/cpu_core/cpus", "0-15\n");
        w("sys/devices/cpu_atom/cpus", "16-27\n");
        w("sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq", "800000\n");
        w("sys/devices/system/cpu/cpu4/cpufreq/scaling_cur_freq", "5500000\n");
        w("sys/devices/system/cpu/cpu16/cpufreq/scaling_cur_freq", "4200000\n");
        w("sys/devices/system/cpu/cpu17/cpufreq/scaling_cur_freq", "800000\n");
        w("sys/devices/system/cpu/cpu0/thermal_throttle/core_throttle_count", "3\n");
        w("sys/devices/system/cpu/cpu0/thermal_throttle/package_throttle_count", "1\n");
        w("proc/cpuinfo", "processor\t: 0\nmodel name\t: 13th Gen Intel(R) Core(TM) i7-13700K\n");
        w("proc/stat", "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 60 0 20 400 20 0 0 0 0 0\ncpu1 40 0 30 400 30 0 0 0 0 0\n");
        w("proc/meminfo", "MemTotal:       32600000 kB\nMemAvailable:   13400000 kB\n");
        w("proc/net/dev", "h1\nh2\n    lo: 500 5 0 0 0 0 0 0 500 5 0 0 0 0 0 0\n  enp5s0: 1000 10 0 0 0 0 0 0 200 2 0 0 0 0 0 0\n");
        dir("sys/class/net/enp5s0/device");
        w("sys/devices/system/edac/mc/mc0/ce_count", "0\n");
        w("sys/devices/system/edac/mc/mc0/ue_count", "0\n");
        w("run/adareva/cpu-power", "118.4\n");
        w("run/adareva/memory", "A2\t16\t6000\nB2\t16\t6000\n");
        Roots::at(root)
    }

    fn tree(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("adareva-{name}-{}", std::process::id()))
    }

    fn cfg(text: &str) -> Config {
        crate::config::parse(text)
    }

    fn names(v: &Value, k: &str) -> Vec<String> {
        v[k].as_array().unwrap().iter().map(|f| f["n"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn disk_models_read_as_people_say_them() {
        assert_eq!(short_model("Samsung SSD 870 "), "Samsung 870");
        assert_eq!(short_model("Samsung SSD 870 EVO 500GB"), "Samsung 870 EVO");
        assert_eq!(short_model("Samsung SSD 990 PRO 2TB"), "Samsung 990 PRO");
        assert_eq!(short_model("KINGSTON SA40024"), "Kingston SA4002");
        assert_eq!(short_model("WDC WD10EZEX-08W"), "WD10EZEX");
        assert_eq!(short_model("ST2000DM008-2FR1"), "ST2000DM008");
    }

    #[test]
    fn linux_gives_the_panel_what_hwinfo_gives_on_windows() {
        let root = tree("tree");
        let mut linux = Linux::new(a_pc(&root), &Config::default(), Gpu::default());
        let t0 = Instant::now();
        let _ = linux.read(t0);
        std::fs::write(root.join("proc/stat"), "cpu  200 0 100 1600 100 0 0 0 0 0\ncpu0 160 0 70 400 20 0 0 0 0 0\ncpu1 40 0 30 800 80 0 0 0 0 0\n").unwrap();
        std::fs::write(root.join("proc/net/dev"), "h1\nh2\n  enp5s0: 2501000 10 0 0 0 0 0 0 250200 2 0 0 0 0 0 0\n").unwrap();
        std::fs::write(root.join("sys/devices/system/cpu/cpu0/thermal_throttle/core_throttle_count"), "4\n").unwrap();
        let Now { panel: v, found, things, mut parts } = linux.read(t0 + Duration::from_secs(1));
        assert_eq!(v["cpu"]["temp"], 47.0);
        assert_eq!(v["cpu"]["hot"], 51.0);
        assert_eq!(v["cpu"]["load"], 15.0, "150 busy of 1000");
        assert_eq!(v["cpu"]["thread"], 100.0, "cpu0 was busy all the second");
        assert_eq!(v["cpu"]["power"], 118.4);
        assert_eq!((v["cpu"]["clock"].as_f64(), v["cpu"]["eClock"].as_f64()), (Some(5.5), Some(4.2)));
        assert_eq!(v["cpu"]["vcore"], 1.36);
        assert_eq!(v["cpu"]["lim"]["thermal"], true, "the counter went up");
        assert_eq!(v["throttle"], true);
        assert_eq!((v["pc"]["cpu"].as_str(), v["pc"]["ram"].as_f64(), v["pc"]["gpu"].as_str()), (Some("Intel Core i7-13700K"), Some(32.0), Some("")));
        assert_eq!(
            v["fans"],
            json!([{ "n": "İşlemci", "rpm": 1095.0, "pump": false }, { "n": "Kasa 1", "rpm": 1028.0, "pump": false }, { "n": "Kasa 2", "rpm": 1068.0, "pump": false }, { "n": "Kasa 3", "rpm": 1090.0, "pump": false }, { "n": "Kasa 4", "rpm": 2419.0, "pump": false }]),
            "every fan that turns, without the empty socket"
        );
        assert_eq!(v["ram"], json!({ "used": 18.3, "dimm": [{ "n": "DIMM A2", "t": 48.5 }, { "n": "DIMM B2", "t": 46.3 }] }));
        assert!(parts.as_object_mut().unwrap().remove("ramM").is_some(), "what the sticks are is for the settings window alone");
        assert_eq!((v["pc"]["ramS"].as_str(), &parts), (Some("6000 MT/s"), &v["pc"]), "nothing is set by hand");
        assert_eq!(
            v["disks"],
            json!([{ "n": "CachyOS RAID 0", "t": [33.0, 35.0], "hdd": false }, { "n": "Samsung 990 PRO", "t": 39.9, "hdd": false }, { "n": "WD_BLACK SN850X", "t": 41.0, "hdd": false }, { "n": "Film Arşivi", "t": 36.0, "hdd": true }]),
            "the system's two SSDs together, then each disk by its label or its model"
        );
        assert_eq!(v["mb"], json!({ "pch": 61.0, "v12": 11.9, "v5": 5.04, "v33": 3.31 }));
        assert_eq!(v["net"]["down"], 20.0, "2.5 MB in a second");
        assert_eq!(v["net"]["up"], 2.0);
        assert_eq!((v["net"]["totDown"].as_f64(), v["net"]["totUp"].as_f64()), (Some(0.0), Some(0.0)), "GB since the PC started");
        assert_eq!(v["whea"], 0.0);
        assert!(v.get("gpu").is_none(), "no card's tool here");
        assert!(v.get("fps").is_none());
        assert!(found.iter().any(|f| f.what == "Fan: İşlemci" && f.from.as_deref() == Some("nct6798 › fan2")));
        assert!(found.iter().any(|f| f.what == "Ekran kartı sıcaklığı" && f.value.is_none() && !f.hint.is_empty()));
        let of: Vec<&str> = things.iter().map(|t| t.of.as_str()).collect();
        assert_eq!(of, ["fan2", "fan1", "fan4", "fan5", "fan7", "dimm1", "dimm2", "/", "Samsung 990 PRO", "WD_BLACK SN850X", "ST2000DM008"], "what may be given a name");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn names_of_ones_own_come_first_and_in_their_order() {
        let root = tree("names");
        let roots = a_pc(&root);
        let read = |text: &str| Linux::new(roots.clone(), &cfg(text), Gpu::default()).read(Instant::now());
        let v = read("fanlar = 7, 2, 5, 4, 1\nad = fan7 : Pompa\nad = fan5 : Ön fan\nad = 990 PRO : E: Oyunlar\nad = st2000dm008 : D: Depo\nad = dimm2 : B2\nisik = 55, 65\nguc = 850\n").panel;
        assert_eq!(names(&v, "fans"), ["Pompa", "İşlemci", "Ön fan", "Kasa 2", "Kasa 3"]);
        assert_eq!(v["cool"], json!({ "pump": 2419.0, "cpu": 1095.0, "case": 1062.0 }));
        assert_eq!(names(&v, "disks"), ["CachyOS RAID 0", "E: Oyunlar", "D: Depo", "WD_BLACK SN850X"], "the system's, the ones with a name, then the rest");
        assert_eq!((v["ram"]["dimm"][0]["n"].as_str(), v["ram"]["dimm"][1]["n"].as_str()), (Some("B2"), Some("DIMM A2")));
        assert_eq!((v["pc"]["psu"].as_f64(), v["pc"]["light"].clone()), (Some(850.0), json!([55, 65])));
        let v = read("ad = fan1 : Arka\nad = fan2 : Radyatör\nad = fan7 : AIO\nad = / : Sistem\n").panel;
        assert_eq!(names(&v, "fans"), ["Arka", "Radyatör", "AIO", "Kasa 2", "Kasa 3"]);
        assert_eq!((v["cool"]["pump"].as_f64(), v["fans"][2]["pump"].as_bool()), (Some(2419.0), Some(true)), "its name says it is the pump");
        assert_eq!(names(&v, "disks")[0], "Sistem");
        let Now { panel: v, things, .. } = read("ad = fan7 :\nad = fan2 :\nad = SN850X :\nad = 990 PRO : Oyun\nad = / :\n");
        assert_eq!(names(&v, "fans")[..2], ["Kasa 1", "İşlemci"]);
        assert_eq!(names(&v, "disks"), ["WD_BLACK SN850X", "Oyun", "CachyOS RAID 0", "Film Arşivi"]);
        assert!(things.iter().all(|t| !t.left_out));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn without_the_board_chip_the_fans_are_left_out() {
        let root = tree("nochip");
        let roots = a_pc(&root);
        std::fs::remove_file(root.join("sys/class/hwmon/hwmon5")).unwrap();
        for text in ["", "fanlar = 7, 2\n"] {
            let Now { panel: v, found, .. } = Linux::new(roots.clone(), &cfg(text), Gpu::default()).read(Instant::now());
            assert!(v.get("fans").is_none() && v.get("cool").is_none() && v.get("mb").is_none());
            assert!(v["cpu"].get("vcore").is_none());
            assert_eq!(v["cpu"]["temp"], 47.0);
            assert!(found.iter().any(|f| f.what == "Fanlar" && f.value.is_none() && f.hint.contains("acpi_enforce_resources")));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_amd_laptop_gives_what_it_has() {
        let root = tree("laptop");
        let w = |p: &str, v: &str| {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, v).unwrap();
        };
        let _ = std::fs::remove_dir_all(&root);
        w("sys/class/hwmon/hwmon1/name", "k10temp\n");
        w("sys/class/hwmon/hwmon1/temp1_label", "Tctl\n");
        w("sys/class/hwmon/hwmon1/temp1_input", "61375\n");
        w("sys/class/hwmon/hwmon1/temp3_label", "Tccd1\n");
        w("sys/class/hwmon/hwmon1/temp3_input", "63000\n");
        w("sys/class/hwmon/hwmon2/name", "thinkpad\n");
        w("sys/class/hwmon/hwmon2/fan1_input", "2900\n");
        w("sys/class/hwmon/hwmon3/name", "amdgpu\n");
        w("sys/class/hwmon/hwmon3/fan1_input", "900\n");
        w("proc/cpuinfo", "model name\t: AMD Ryzen 7 7840HS with Radeon 780M Graphics\n");
        let v = Linux::new(Roots::at(&root), &Config::default(), Gpu::default()).read(Instant::now()).panel;
        assert_eq!((v["cpu"]["temp"].as_f64(), v["cpu"]["hot"].as_f64()), (Some(61.4), Some(63.0)));
        assert_eq!(v["fans"], json!([{ "n": "İşlemci", "rpm": 2900.0, "pump": false }]), "its only fan; the card's own isn't one");
        assert_eq!(v["pc"]["cpuS"], "Ryzen 7 7840HS");
        assert!(v["pc"].get("bat").is_none(), "no battery, no word of one");
        w("sys/class/power_supply/hidpp_battery_0/type", "Battery\n");
        w("sys/class/power_supply/hidpp_battery_0/scope", "Device\n");
        w("sys/class/power_supply/hidpp_battery_0/capacity", "12\n");
        assert_eq!(battery(&root.join("sys")), None, "a mouse's isn't the PC's");
        w("sys/class/power_supply/BAT0/type", "Battery\n");
        w("sys/class/power_supply/BAT0/capacity", "80\n");
        w("sys/class/power_supply/BAT0/status", "Discharging\n");
        assert_eq!(battery(&root.join("sys")), Some((80, false)));
        w("sys/class/power_supply/BAT1/type", "Battery\n");
        w("sys/class/power_supply/BAT1/capacity", "61\n");
        w("sys/class/power_supply/AC/type", "Mains\n");
        w("sys/class/power_supply/AC/online", "1\n");
        let v = Linux::new(Roots::at(&root), &Config::default(), Gpu::default()).read(Instant::now()).panel;
        assert_eq!((v["pc"]["bat"].as_u64(), v["pc"]["plug"].as_bool()), (Some(71), Some(true)), "two of them count as one");
        assert!(v.get("disks").is_none() && v.get("mb").is_none() && v["ram"].is_null());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fields_nest_as_the_panel_reads_them() {
        let mut root = Map::new();
        insert(&mut root, "cpu.temp", json!(64));
        insert(&mut root, "cpu.lim", json!({ "thermal": false }));
        insert(&mut root, "net", json!(1));
        assert_eq!(Value::Object(root), json!({ "cpu": { "temp": 64, "lim": { "thermal": false } }, "net": 1 }));
    }
}
