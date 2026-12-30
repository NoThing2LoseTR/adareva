use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::frame::{AppUse, strain, whole};
use crate::linux::{self, CpuSensor, Roots, num};
use crate::procs::{self, App};
use crate::{gpu, log, pil};

const MIB: u64 = 1024 * 1024;
const SECTOR: u64 = 512;
const SEEK_USERS: u32 = 12;

unsafe extern "C" {
    fn clock_gettime(clock: i32, at: *mut [i64; 2]) -> i32;
}

pub fn up() -> f64 {
    const CLOCK_BOOTTIME: i32 = 7;
    let mut at = [0i64; 2];
    unsafe { clock_gettime(CLOCK_BOOTTIME, &mut at) };
    at[0] as f64 + at[1] as f64 / 1e9
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Busy {
    pub name: String,
    pub icon: String,
    pub cpu: f64,
    pub mem: u64,
    pub gpu: Option<f64>,
    pub disk: Moved,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub read: u64,
    pub wrote: u64,
}

impl Moved {
    pub fn all(self) -> u64 {
        self.read + self.wrote
    }

    fn since(self, before: Moved) -> Moved {
        Moved { read: self.read.saturating_sub(before.read), wrote: self.wrote.saturating_sub(before.wrote) }
    }

    fn each(self, f: impl Fn(u64) -> u64) -> Moved {
        Moved { read: f(self.read), wrote: f(self.wrote) }
    }
}

pub fn kb(bytes: u64) -> u32 {
    (bytes / 1024).min(u32::MAX.into()) as u32
}

impl Busy {
    pub fn taken(&self, name: u32) -> AppUse {
        AppUse {
            name,
            cpu: (self.cpu * 10.0).round().clamp(0.0, 1000.0) as u16,
            mem: (self.mem / MIB) as u32,
            gpu: whole(self.gpu),
            disk: kb(self.disk.all()),
            wrote: Some(kb(self.disk.wrote)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub cpu: Option<f64>,
    pub used: u64,
    pub memory: u64,
    pub gpu: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub disk: Moved,
    pub down: u64,
    pub up: u64,
    pub apps: Vec<Busy>,
}

struct Known {
    start: u64,
    app: usize,
    ticks: u64,
    own: bool,
    io: Option<Moved>,
}

#[derive(Default)]
struct Small(String);

impl Small {
    fn read(&mut self, path: &Path) -> Option<&str> {
        self.0.clear();
        std::fs::File::open(path).ok()?.read_to_string(&mut self.0).ok()?;
        Some(&self.0)
    }
}

pub struct Quiet {
    roots: Roots,
    me: u32,
    cores: f64,
    known: HashMap<i32, Known>,
    apps: Vec<App>,
    by: HashMap<String, usize>,
    real: HashMap<String, bool>,
    at: f64,
    cpu: Option<(u64, u64)>,
    disk: Option<Moved>,
    net: Option<(u64, u64)>,
    sensor: Option<CpuSensor>,
    card: Card,
    small: Small,
}

fn since(before: Option<u64>, now: u64) -> u64 {
    before.map_or(0, |b| now.saturating_sub(b))
}

fn sectors(stats: &str, mut real: impl FnMut(&str) -> bool) -> Moved {
    stats
        .lines()
        .filter_map(|l| {
            let mut f = l.split_ascii_whitespace().skip(2);
            let name = f.next()?;
            let (read, written) = (f.nth(2)?.parse::<u64>().ok()?, f.nth(3)?.parse::<u64>().ok()?);
            real(name).then_some((read, written))
        })
        .fold(Moved::default(), |m, (read, written)| Moved { read: m.read + read, wrote: m.wrote + written })
}

fn moved(io: &str) -> Option<Moved> {
    let of = |key: &str| io.lines().find_map(|l| l.strip_prefix(key)?.trim().parse::<u64>().ok());
    Some(Moved { read: of("read_bytes:")?, wrote: of("write_bytes:")? })
}

fn memory(info: &str) -> Option<(u64, u64)> {
    let of = |key: &str| info.lines().find_map(|l| l.strip_prefix(key)?.trim().strip_suffix("kB")?.trim().parse::<u64>().ok());
    let (all, free) = (of("MemTotal:")?, of("MemAvailable:")?);
    Some((all * 1024, all.saturating_sub(free) * 1024))
}

impl Quiet {
    pub fn new(roots: Roots) -> Quiet {
        let card = Card::find(&roots);
        let sensor = linux::cpu_sensor(&roots.sys);
        let mut q = Quiet { me: procs::me(), cores: std::thread::available_parallelism().map_or(1, |n| n.get()) as f64, known: HashMap::new(), apps: Vec::new(), by: HashMap::new(), real: HashMap::new(), at: 0.0, cpu: None, disk: None, net: None, sensor, card, small: Small::default(), roots };
        q.again();
        q
    }

    pub fn again(&mut self) {
        self.known.clear();
        (self.cpu, self.disk, self.net) = (None, None, None);
        self.look(0);
    }

    fn place(&mut self, app: App) -> usize {
        if let Some(i) = self.by.get(&app.name) {
            return *i;
        }
        self.by.insert(app.name.clone(), self.apps.len());
        self.apps.push(app);
        self.apps.len() - 1
    }

    fn meet(&mut self, pid: i32, dir: &Path, stat: &procs::Stat) -> Known {
        use std::os::unix::fs::MetadataExt;
        let app = if stat.kernel {
            App { name: "Linux".into(), icon: "preferences-system-linux".into() }
        } else {
            let who = procs::who(dir, &stat.name);
            let ours = who.exe == "nvidia-smi" && stat.parent == std::process::id() as i32;
            procs::app_of(if ours { "adareva-sensors" } else { &who.exe }, who.shown.as_deref(), &procs::apps())
        };
        let own = !stat.kernel && std::fs::metadata(dir).is_ok_and(|m| m.uid() == self.me);
        if own {
            self.card.met(pid);
        }
        Known { start: stat.start, app: self.place(app), ticks: 0, own, io: None }
    }

    pub fn look(&mut self, most: usize) -> Look {
        let now = up();
        let secs = (now - std::mem::replace(&mut self.at, now)).max(0.001);
        let proc = self.roots.proc.clone();
        let mut out = Look::default();

        if let Some((busy, all)) = self.small.read(&proc.join("stat")).and_then(|t| linux::cpu_times(t.lines().next()?).pop()).map(|(_, b, a)| (b, a)) {
            if let Some((b0, a0)) = self.cpu.replace((busy, all)) {
                out.cpu = (all > a0).then(|| busy.saturating_sub(b0) as f64 / (all - a0) as f64 * 100.0);
            }
        }
        (out.memory, out.used) = self.small.read(&proc.join("meminfo")).and_then(memory).unwrap_or_default();
        out.cpu_temp = self.sensor.as_ref().and_then(CpuSensor::heat);

        let a_second = |v: u64| (v as f64 / secs) as u64;
        let (sys, real) = (&self.roots.sys, &mut self.real);
        let mut is_real = |class: &str, name: &str| {
            let key = format!("{class}/{name}");
            *real.entry(key).or_insert_with_key(|k| sys.join(k).join("device").exists())
        };
        if let Some(n) = self.small.read(&proc.join("diskstats")).map(|t| sectors(t, |name| is_real("block", name))) {
            out.disk = self.disk.replace(n).map_or(Moved::default(), |b| n.since(b)).each(|v| a_second(v * SECTOR));
        }
        if let Some((down, up)) = self.small.read(&proc.join("net/dev")).map(|t| {
            let names: HashMap<&str, bool> = t.lines().filter_map(|l| l.split_once(':')).map(|(n, _)| (n.trim(), is_real("class/net", n.trim()))).collect();
            linux::net_bytes(t, |n| names.get(n) == Some(&true))
        }) {
            let before = self.net.replace((down, up));
            (out.down, out.up) = (a_second(since(before.map(|b| b.0), down)), a_second(since(before.map(|b| b.1), up)));
        }

        self.card.look(secs);
        (out.gpu, out.gpu_temp) = self.card.whole();
        let told = out.gpu.is_some();

        let mut took: HashMap<usize, Busy> = HashMap::new();
        let mut alive: HashMap<i32, Known> = HashMap::with_capacity(self.known.len() + 16);
        let ticks = (secs * procs::ticks_per_second() * self.cores).max(1.0);
        let begun = (now - secs) * procs::ticks_per_second();
        for e in std::fs::read_dir(&proc).into_iter().flatten().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
            let dir = e.path();
            let Some(s) = self.small.read(&dir.join("stat")).and_then(procs::parse_stat) else { continue };
            let (mut k, new) = match self.known.remove(&pid).filter(|k| k.start == s.start) {
                Some(k) => (k, false),
                None => (self.meet(pid, &dir, &s), true),
            };
            let fresh = new && s.start as f64 >= begun && most > 0;
            let worked = if new && !fresh { 0 } else { s.ticks.saturating_sub(k.ticks) };
            let mut disk = Moved::default();
            if k.own && (new || worked > 0) {
                let io = self.small.read(&dir.join("io")).and_then(moved);
                disk = match (k.io, io) {
                    (Some(b), Some(n)) => n.since(b),
                    (None, Some(n)) if fresh => n,
                    _ => Moved::default(),
                };
                k.io = io.or(k.io);
            }
            k.ticks = s.ticks;
            let t = took.entry(k.app).or_default();
            t.cpu += worked as f64 / ticks * 100.0;
            t.mem += s.rss;
            t.disk = Moved { read: t.disk.read + disk.read, wrote: t.disk.wrote + disk.wrote };
            if told {
                *t.gpu.get_or_insert(0.0) += self.card.of(pid);
            }
            alive.insert(pid, k);
        }
        self.known = alive;
        self.card.only(|pid| self.known.contains_key(&pid));

        let mb = (out.memory / MIB) as u32;
        let mut apps: Vec<(usize, Busy)> = took.into_iter().map(|(i, b)| (i, Busy { gpu: b.gpu.map(|g| g.min(100.0)), disk: b.disk.each(a_second), ..b })).collect();
        apps.sort_by(|a, b| strain(&b.1.taken(0), mb).total_cmp(&strain(&a.1.taken(0), mb)));
        apps.truncate(most);
        out.apps = apps.into_iter().map(|(i, b)| Busy { name: self.apps[i].name.clone(), icon: self.apps[i].icon.clone(), ..b }).collect();
        out
    }
}

enum Card {
    None,
    Amd(Amd),
    Nvidia(Nvidia),
}

impl Card {
    fn find(roots: &Roots) -> Card {
        if let Some(dev) = gpu::nvidia_card(&roots.sys).filter(|_| roots.proc.join("driver/nvidia/version").exists()) {
            return Card::Nvidia(Nvidia { tool: "nvidia-smi".into(), dev, portable: linux::battery(&roots.sys).is_some(), told: Arc::default(), run: Vec::new(), since: Instant::now(), rest: None });
        }
        match gpu::amd_card(&roots.sys) {
            Some(dev) => {
                let slot = std::fs::canonicalize(&dev).ok().and_then(|p| Some(p.file_name()?.to_str()?.to_string())).unwrap_or_default();
                let heat = std::fs::read_dir(dev.join("hwmon")).ok().and_then(|all| Some(all.flatten().next()?.path().join("temp1_input")));
                Card::Amd(Amd { dev, slot, heat, proc: roots.proc.clone(), users: HashMap::new(), new: Vec::new(), looks: 0, small: Small::default() })
            }
            None => Card::None,
        }
    }

    fn look(&mut self, secs: f64) {
        match self {
            Card::Amd(a) => a.look(secs),
            Card::Nvidia(n) => n.look(),
            Card::None => {}
        }
    }

    fn whole(&self) -> (Option<f64>, Option<f64>) {
        match self {
            Card::Amd(a) if !gpu::asleep(&a.dev) => (num(&a.dev.join("gpu_busy_percent")), a.heat.as_ref().and_then(|h| num(h)).map(|t| t / 1000.0)),
            Card::Nvidia(n) => n.told().card.filter(|(at, ..)| at.elapsed() < STALE).map_or((None, None), |(_, load, temp)| (Some(load), Some(temp))),
            _ => (None, None),
        }
    }

    fn of(&self, pid: i32) -> f64 {
        match self {
            Card::Amd(a) => a.users.get(&pid).map_or(0.0, |u| u.iter().map(|c| c.part).sum()),
            Card::Nvidia(n) => n.told().apps.get(&pid).filter(|(at, _)| at.elapsed() < STALE).map_or(0.0, |(_, v)| *v),
            Card::None => 0.0,
        }
    }

    fn met(&mut self, pid: i32) {
        if let Card::Amd(a) = self {
            a.new.push(pid);
        }
    }

    fn only(&mut self, alive: impl Fn(i32) -> bool) {
        match self {
            Card::Amd(a) => a.users.retain(|pid, _| alive(*pid)),
            Card::Nvidia(n) => n.told().apps.retain(|pid, _| alive(*pid)),
            Card::None => {}
        }
    }
}

struct Amd {
    dev: PathBuf,
    slot: String,
    heat: Option<PathBuf>,
    proc: PathBuf,
    users: HashMap<i32, Vec<Client>>,
    new: Vec<i32>,
    looks: u32,
    small: Small,
}

struct Client {
    fd: String,
    id: u64,
    worked: Vec<(String, u64)>,
    part: f64,
}

fn client(info: &str) -> Option<(&str, u64, Vec<(String, u64)>)> {
    let of = |key: &str| info.lines().find_map(|l| l.strip_prefix(key).map(str::trim));
    let engines = info.lines().filter_map(|l| l.strip_prefix("drm-engine-")?.split_once(':')).filter(|(name, _)| !name.starts_with("capacity"));
    let engines = engines.filter_map(|(name, v)| Some((name.to_string(), v.trim().strip_suffix("ns")?.trim().parse().ok()?))).collect();
    Some((of("drm-pdev:").unwrap_or(""), of("drm-client-id:")?.parse().ok()?, engines))
}

impl Amd {
    fn look(&mut self, secs: f64) {
        self.looks += 1;
        let mut seek = std::mem::take(&mut self.new);
        if self.looks % SEEK_USERS == 1 {
            seek = std::fs::read_dir(&self.proc).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        }
        for (pid, clients) in &mut self.users {
            let dir = self.proc.join(pid.to_string()).join("fdinfo");
            clients.retain_mut(|c| {
                let Some((_, id, worked)) = self.small.read(&dir.join(&c.fd)).and_then(client) else { return false };
                if id != c.id {
                    return false;
                }
                let most = worked.iter().map(|(name, ns)| since(c.worked.iter().find(|(n, _)| n == name).map(|(_, b)| *b), *ns)).max().unwrap_or(0);
                (c.part, c.worked) = (most as f64 / 1e9 / secs * 100.0, worked);
                true
            });
        }
        for pid in seek {
            self.seek(pid);
        }
        self.users.retain(|_, c| !c.is_empty());
    }

    fn seek(&mut self, pid: i32) {
        let dir = self.proc.join(pid.to_string());
        let Ok(all) = std::fs::read_dir(dir.join("fd")) else { return };
        for e in all.flatten() {
            if !std::fs::read_link(e.path()).is_ok_and(|t| t.starts_with("/dev/dri/")) {
                continue;
            }
            let fd = e.file_name().to_string_lossy().into_owned();
            let Some((slot, id, worked)) = self.small.read(&dir.join("fdinfo").join(&fd)).and_then(client) else { continue };
            let mine = self.users.entry(pid).or_default();
            if (slot.is_empty() || slot == self.slot) && !mine.iter().any(|c| c.id == id) {
                mine.push(Client { fd, id, worked, part: 0.0 });
            }
        }
    }
}

const STALE: Duration = Duration::from_secs(9);
const SPELL: Duration = Duration::from_secs(60);
const LET_SLEEP: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_secs(120);

struct Nvidia {
    tool: PathBuf,
    dev: PathBuf,
    portable: bool,
    told: Arc<Mutex<Told>>,
    run: Vec<Child>,
    since: Instant,
    rest: Option<Instant>,
}

#[derive(Default)]
struct Told {
    card: Option<(Instant, f64, f64)>,
    apps: HashMap<i32, (Instant, f64)>,
}

fn whole_card(line: &str) -> Option<(f64, f64)> {
    let (load, temp) = line.split_once(',')?;
    Some((load.trim().parse().ok()?, temp.trim().parse().ok()?))
}

fn one_app(line: &str) -> Option<(i32, f64)> {
    let mut f = line.split_ascii_whitespace();
    if f.next()? != "0" {
        return None;
    }
    let pid = f.next()?.parse().ok()?;
    Some((pid, f.nth(1)?.parse().unwrap_or(0.0)))
}

impl Nvidia {
    fn told(&self) -> std::sync::MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn look(&mut self) {
        let ended = self.run.iter_mut().any(|c| !matches!(c.try_wait(), Ok(None)));
        let spare = pil::now().on_battery || gpu::asleep(&self.dev);
        let long = self.portable && self.since.elapsed() >= SPELL;
        if !self.run.is_empty() && (ended || spare || long) {
            self.stop();
            self.rest = Some(Instant::now() + if ended { PAUSE } else { LET_SLEEP });
        }
        if self.run.is_empty() && !spare && self.rest.is_none_or(|r| Instant::now() >= r) {
            self.start();
        }
    }

    fn start(&mut self) {
        self.since = Instant::now();
        let every = super::files::EVERY.to_string();
        let told = self.told.clone();
        let whole = move |line: &str| {
            if let Some((load, temp)) = whole_card(line) {
                told.lock().unwrap_or_else(PoisonError::into_inner).card = Some((Instant::now(), load, temp));
            }
        };
        let told = self.told.clone();
        let apps = move |line: &str| {
            if let Some((pid, part)) = one_app(line) {
                told.lock().unwrap_or_else(PoisonError::into_inner).apps.insert(pid, (Instant::now(), part));
            }
        };
        let ways: [(&[&str], Box<dyn Fn(&str) + Send>); 2] = [(&["--id=0", "--query-gpu=utilization.gpu,temperature.gpu", "--format=csv,noheader,nounits", "-l", &every], Box::new(whole)), (&["pmon", "-i", "0", "-s", "u", "-d", &every], Box::new(apps))];
        for (args, hear) in ways {
            let child = Command::new("stdbuf").arg("-oL").arg(&self.tool).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            match child {
                Ok(mut c) => {
                    if let Some(out) = c.stdout.take() {
                        let _ = std::thread::Builder::new().name("card".into()).stack_size(128 * 1024).spawn(move || BufReader::with_capacity(1024, out).lines().map_while(Result::ok).for_each(|l| hear(&l)));
                    }
                    self.run.push(c);
                }
                Err(e) => log(&format!("the past: nvidia-smi: {e}")),
            }
        }
        if self.run.is_empty() {
            self.rest = Some(Instant::now() + PAUSE);
        }
    }

    fn stop(&mut self) {
        for mut c in self.run.drain(..) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_disks_count_and_each_once() {
        let stats = " 259 0 nvme0n1 100 5 2000 9 50 6 1000 8 0 7 7\n 259 1 nvme0n1p1 100 5 2000 9 50 6 1000 8 0 7 7\n 7 0 loop0 9 0 900 0 0 0 0 0 0 0 0\n 8 0 sda 1 0 10 0 1 0 20 0 0 0 0\n";
        assert_eq!(sectors(stats, |n| ["nvme0n1", "sda"].contains(&n)), Moved { read: 2010, wrote: 1020 });
        assert_eq!(moved("rchar: 9\nwchar: 9\nsyscr: 1\nsyscw: 1\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 1\n"), Some(Moved { read: 4096, wrote: 8192 }));
        assert_eq!(memory("MemTotal:       1000 kB\nMemFree: 1 kB\nMemAvailable:   400 kB\n"), Some((1_024_000, 614_400)));
        assert_eq!((since(None, 9), since(Some(4), 9), since(Some(9), 4)), (0, 5, 0));
    }

    #[test]
    fn nvidias_tool_is_understood() {
        assert_eq!(whole_card("37, 61"), Some((37.0, 61.0)));
        assert_eq!(whole_card("[N/A], 61"), None);
        assert_eq!(one_app("# gpu         pid   type     sm    mem    enc    dec    jpg    ofa    command "), None);
        assert_eq!(one_app("    0       1234     G      3      1      -      -      -      -    Xwayland       "), Some((1234, 3.0)));
        assert_eq!(one_app("    0       1234   C+G      -      -      -      -    kwin_wayland"), Some((1234, 0.0)));
        assert_eq!(one_app("    0          -     -      -      -      -      -      -              "), None);
        assert_eq!(one_app("    1       1234     G      3      1      -      -      -      -    Xwayland"), None, "another card's");
    }

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let t = Tree(std::env::temp_dir().join(format!("adareva-gecmis-{name}-{}", std::process::id())));
            let _ = std::fs::remove_dir_all(&t.0);
            t
        }

        fn put(&self, file: &str, text: &str) {
            let f = self.0.join(file);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_amd_card_tells_which_program_it_works_for() {
        let t = Tree::new("amd");
        t.put("sys/class/drm/card1/device/vendor", "0x1002\n");
        t.put("sys/class/drm/card1/device/mem_info_vram_total", "17163091968\n");
        t.put("sys/class/drm/card1/device/gpu_busy_percent", "64\n");
        t.put("sys/class/drm/card1/device/hwmon/hwmon3/temp1_input", "55000\n");
        let info = |id: u32, gfx: u64, compute: u64| format!("pos:\t0\ndrm-driver:\tamdgpu\ndrm-client-id:\t{id}\ndrm-engine-gfx:\t{gfx} ns\ndrm-engine-compute:\t{compute} ns\ndrm-engine-capacity-compute:\t4\n");
        let open = |pid: i32, fd: u32, text: &str| {
            t.put(&format!("proc/{pid}/fdinfo/{fd}"), text);
            let dir = t.0.join(format!("proc/{pid}/fd"));
            std::fs::create_dir_all(&dir).unwrap();
            let _ = std::os::unix::fs::symlink("/dev/dri/renderD128", dir.join(fd.to_string()));
        };
        open(10, 5, &info(1, 1_000_000_000, 0));
        open(10, 6, &info(1, 1_000_000_000, 0));
        open(11, 7, &info(2, 0, 5_000_000_000));
        t.put("proc/12/fdinfo/3", "pos:\t0\n");
        let mut card = Card::find(&Roots::at(&t.0));
        card.look(5.0);
        assert_eq!((card.whole(), card.of(10)), ((Some(64.0), Some(55.0)), 0.0));
        for fd in [5, 6] {
            open(10, fd, &info(1, 3_000_000_000, 500_000_000));
        }
        open(11, 7, &info(2, 0, 5_500_000_000));
        card.look(5.0);
        assert_eq!((card.of(10), card.of(11), card.of(12)), (40.0, 10.0, 0.0));
        std::fs::remove_dir_all(t.0.join("proc/10")).unwrap();
        card.look(5.0);
        card.only(|pid| pid != 10);
        assert_eq!((card.of(10), card.of(11)), (0.0, 0.0));
        t.put("sys/class/drm/card1/device/power/runtime_status", "suspended\n");
        assert_eq!(card.whole(), (None, None));
    }

    #[test]
    fn nvidias_tool_goes_on_beside_it_and_is_let_go() {
        use std::os::unix::fs::PermissionsExt;
        let t = Tree::new("nvidia");
        t.put("sys/bus/pci/devices/0000:01:00.0/vendor", "0x10de\n");
        t.put("sys/bus/pci/devices/0000:01:00.0/class", "0x030000\n");
        let roots = Roots::at(&t.0);
        assert!(matches!(Card::find(&roots), Card::None), "without NVIDIA's own driver there is no tool");
        t.put("proc/driver/nvidia/version", "NVRM version: 590\n");
        t.put("tool", "#!/bin/sh\necho \"$@\" >> \"$0.asked\"\nif [ \"$1\" = pmon ]; then echo '# gpu pid type sm mem enc dec command'; echo '    0       4321   C+G     42      7      -      -    oyun'; else echo '57, 66'; fi\nexec sleep 60\n");
        std::fs::set_permissions(t.0.join("tool"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut card = Card::find(&roots);
        let Card::Nvidia(n) = &mut card else { panic!("it is there") };
        n.tool = t.0.join("tool");
        card.look(5.0);
        let until = Instant::now() + Duration::from_secs(5);
        while (card.whole().0.is_none() || card.of(4321) == 0.0) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!((card.whole(), card.of(4321), card.of(1)), ((Some(57.0), Some(66.0)), 42.0, 0.0));
        card.look(5.0);
        let asked = std::fs::read_to_string(t.0.join("tool.asked")).unwrap();
        assert_eq!(asked.lines().count(), 2, "asked once, it goes on by itself: {asked}");
        assert!(asked.contains("-l 5") && asked.contains("pmon -i 0 -s u -d 5"));
        t.put("sys/bus/pci/devices/0000:01:00.0/power/runtime_status", "suspended\n");
        card.look(5.0);
        let Card::Nvidia(n) = &card else { unreachable!() };
        assert!(n.run.is_empty() && n.rest.is_some());
        card.only(|_| false);
        assert_eq!(card.of(4321), 0.0);
    }

    #[test]
    fn what_a_program_does_is_seen_in_the_next_look() {
        let mut quiet = Quiet::new(Roots { sys: "/sys".into(), proc: "/proc".into(), power: "".into(), memory: "".into(), top: "/".into() });
        std::thread::sleep(Duration::from_millis(300));
        let file = std::env::temp_dir().join(format!("adareva-gecmis-yaz-{}", std::process::id()));
        let mut busy = Command::new("bash").args(["-c", &format!("dd if=/dev/zero of={} bs=1M count=8 conv=fsync 2>/dev/null; while :; do :; done", file.display())]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        let s = quiet.look(200);
        let _ = busy.kill();
        let _ = busy.wait();
        let _ = std::fs::remove_file(file);
        let bash = s.apps.iter().find(|a| a.name.eq_ignore_ascii_case("bash")).expect("it was busy");
        let one = 100.0 / quiet.cores;
        assert!(bash.cpu > one * 0.3 && bash.cpu < one * 1.6, "{} of {one}", bash.cpu);
        assert!(s.cpu.is_some_and(|c| c > one * 0.3) && s.memory > s.used && s.used > 0);
        assert!(s.apps.iter().any(|a| a.disk.wrote > 0) || s.disk.all() == 0, "a disk of its own is told of");
        std::thread::sleep(Duration::from_millis(300));
        assert!(quiet.look(200).apps.iter().all(|a| !a.name.eq_ignore_ascii_case("bash") || a.cpu < one * 0.3));
    }
}
