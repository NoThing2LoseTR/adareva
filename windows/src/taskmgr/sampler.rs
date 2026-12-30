use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use super::apps::{self, Role, Use};
use super::calc::{AppRow, Moved, ProcId, ProcRaw, cpu_percent, display_fallback, find_rows, group, top_n};
use super::look::{self, Roles, Windows};
use super::sys::{self, Names, Pdh, ProcReader};
use crate::config::SortBy;
use crate::events::{AppEvent, EventSender};

const SAMPLE_MS: u64 = 1000;
const FIRST_SAMPLE_MS: u64 = 300;
const SETTLE: Duration = Duration::from_millis(150);

#[derive(Clone, Debug, Default)]
pub struct SystemSample {
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpu: Option<f32>,
    pub gpu_temp_c: Option<u32>,
    pub npu: Option<f32>,
    pub disk_bps: u64,
    pub wrote_bps: Option<u64>,
    pub down_bps: u64,
    pub up_bps: u64,
    pub sensors: Sensors,
    pub apps: Vec<AppRow>,
    pub reading: bool,
    pub wide: bool,
    pub picked: Option<Picked>,
}

impl SystemSample {
    pub fn mem_part(&self) -> f32 {
        if self.mem_total > 0 { (self.mem_used as f64 / self.mem_total as f64) as f32 } else { 0.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picked {
    pub key: String,
    pub maker: Option<String>,
    pub since: u64,
    pub set: look::Set,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sensors {
    pub cpu_temp: Option<f64>,
    pub cpu_power: Option<f64>,
    pub cpu_clock: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_power: Option<f64>,
    pub gpu_memory: Option<f64>,
    pub disks: Vec<(String, f64)>,
}

impl Sensors {
    fn read() -> Sensors {
        let [cpu_temp, cpu_power, cpu_clock, gpu_temp, gpu_power, gpu_memory] = crate::sensors::values(["cpu.temp", "cpu.power", "cpu.clock", "gpu.temp", "gpu.power", "gpu.vram"]);
        Sensors { cpu_temp, cpu_power, cpu_clock, gpu_temp, gpu_power, gpu_memory, disks: crate::sensors::disk_heat() }
    }

    fn aside() -> Sensors {
        let [cpu_temp, gpu_temp] = crate::sensors::aside(["cpu.temp", "gpu.temp"]);
        Sensors { cpu_temp, gpu_temp, ..Sensors::default() }
    }
}

enum Cmd {
    Sort(SortBy),
    Find(String),
    Show(HashSet<String>, Option<String>),
    Hold(bool),
    Stop,
}

pub struct Sampler {
    cmd: Sender<Cmd>,
}

impl Sampler {
    pub fn start(tx: EventSender, rows: usize, sort: SortBy) -> Sampler {
        Self::begin(tx, rows, sort, None)
    }

    pub fn start_wide(tx: EventSender, open: HashSet<String>, picked: Option<String>) -> Sampler {
        Self::begin(tx, usize::MAX, SortBy::Cpu, Some(Wide { open, picked, ..Wide::default() }))
    }

    fn begin(tx: EventSender, rows: usize, sort: SortBy, wide: Option<Wide>) -> Sampler {
        let (cmd, rx) = channel();
        let spawned = std::thread::Builder::new().name("taskmgr-sampler".into()).spawn(move || {
            let settle = if wide.is_some() { Duration::ZERO } else { SETTLE };
            let Some((sort, query)) = settled(&rx, settle, sort) else { return };
            let mut st = State { query, wide, ..State::new(rows, sort) };
            st.prime();
            let mut wait = FIRST_SAMPLE_MS;
            let mut held = false;
            loop {
                match rx.recv_timeout(Duration::from_millis(wait)) {
                    Ok(Cmd::Sort(s)) => {
                        st.sort = s;
                        tx.send(AppEvent::TaskSample(st.resend()));
                        continue;
                    }
                    Ok(Cmd::Find(q)) => {
                        st.query = q;
                        tx.send(AppEvent::TaskSample(st.resend()));
                        continue;
                    }
                    Ok(Cmd::Show(open, picked)) => {
                        if let Some(w) = &mut st.wide {
                            (w.open, w.picked) = (open, picked);
                        }
                        tx.send(AppEvent::TaskSample(st.resend()));
                        continue;
                    }
                    Ok(Cmd::Hold(on)) => {
                        if held && !on {
                            st.prime();
                            wait = FIRST_SAMPLE_MS;
                        }
                        held = on;
                        continue;
                    }
                    Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) if held => {
                        tx.send(AppEvent::TaskSample(st.resend()));
                        continue;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
                tx.send(AppEvent::TaskSample(st.sample()));
                wait = SAMPLE_MS;
            }
        });
        if let Err(e) = spawned {
            crate::log::debug(&format!("task manager sampler failed to start: {e}"));
        }
        Sampler { cmd }
    }

    pub fn set_sort(&self, s: SortBy) {
        let _ = self.cmd.send(Cmd::Sort(s));
    }

    pub fn find(&self, typed: &str) {
        let _ = self.cmd.send(Cmd::Find(typed.to_string()));
    }

    pub fn show(&self, open: &HashSet<String>, picked: Option<&str>) {
        let _ = self.cmd.send(Cmd::Show(open.clone(), picked.map(Into::into)));
    }

    pub fn hold(&self, on: bool) {
        let _ = self.cmd.send(Cmd::Hold(on));
    }

    pub fn stop(self) {
        let _ = self.cmd.send(Cmd::Stop);
    }
}

fn settled(rx: &Receiver<Cmd>, time: Duration, mut sort: SortBy) -> Option<(SortBy, String)> {
    let until = Instant::now() + time;
    let mut query = String::new();
    loop {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(Cmd::Sort(s)) => sort = s,
            Ok(Cmd::Find(q)) => query = q,
            Ok(Cmd::Show(..) | Cmd::Hold(_)) => {}
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => return Some((sort, query)),
        }
    }
}

#[derive(Default)]
struct Wide {
    open: HashSet<String>,
    picked: Option<String>,
    windows: Windows,
    roles: Roles,
    makers: HashMap<String, Option<String>>,
    folder: String,
    uses: HashMap<ProcId, Use>,
}

pub struct Quiet(State);

impl Quiet {
    pub fn new() -> Quiet {
        let mut st = State { aside: true, ..State::new(0, SortBy::Cpu) };
        st.prime();
        Quiet(st)
    }

    pub fn again(&mut self) {
        self.0.prime();
    }

    pub fn look(&mut self, n: usize, strain: impl Fn(&AppRow, &SystemSample) -> f32) -> SystemSample {
        let st = &mut self.0;
        st.measure();
        let mut rows = std::mem::take(&mut st.all_rows);
        rows.sort_by(|a, b| strain(b, &st.last).total_cmp(&strain(a, &st.last)));
        rows.truncate(n);
        for row in &mut rows {
            let (path, desc) = st.names.resolve(&row.key, &row.procs);
            row.display = desc.unwrap_or_else(|| display_fallback(&row.display));
            row.exe_path = path;
        }
        SystemSample { apps: rows, ..st.last.clone() }
    }
}

struct State {
    wide: Option<Wide>,
    aside: bool,
    rows: usize,
    sort: SortBy,
    query: String,
    procs: ProcReader,
    names: Names,
    pdh: Option<Pdh>,
    npu_luids: Vec<u32>,
    nvidia: Option<windows::Win32::Foundation::LUID>,
    prev_cpu: HashMap<ProcId, u64>,
    prev_disk: HashMap<ProcId, Moved>,
    prev_sys: Option<(u64, u64)>,
    prev_net: (u64, u64),
    prev_at: Instant,
    cpus: u32,
    last: SystemSample,
    all_rows: Vec<AppRow>,
}

impl State {
    fn new(rows: usize, sort: SortBy) -> State {
        State {
            wide: None,
            aside: false,
            rows,
            sort,
            query: String::new(),
            procs: ProcReader::default(),
            names: Names::default(),
            pdh: Pdh::open(),
            npu_luids: sys::npu_luids(),
            nvidia: sys::nvidia_luid(),
            prev_cpu: HashMap::new(),
            prev_disk: HashMap::new(),
            prev_sys: None,
            prev_net: (0, 0),
            prev_at: Instant::now(),
            cpus: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
            last: SystemSample::default(),
            all_rows: Vec::new(),
        }
    }

    fn prime(&mut self) {
        let raw = self.procs.read();
        self.prev_cpu = raw.iter().map(|p| (p.id, p.cpu_100ns)).collect();
        self.prev_disk = disk_counts(&raw);
        if let Some(w) = &mut self.wide {
            w.folder = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase();
        }
        self.prev_sys = sys::system_times();
        self.prev_net = sys::net_octets_each_way();
        if let Some(p) = &self.pdh {
            p.collect();
        }
        self.prev_at = Instant::now();
    }

    fn sample(&mut self) -> SystemSample {
        self.measure();
        SystemSample { reading: true, ..self.resend() }
    }

    fn measure(&mut self) {
        let now = Instant::now();
        let elapsed_100ns = (now - self.prev_at).as_nanos() as u64 / 100;
        let secs = (now - self.prev_at).as_secs_f64().max(0.001);
        self.prev_at = now;

        let raw = self.procs.read();
        let (inst, gpu, gpu_temp_c, npu, (disk_bps, wrote_bps)) = self.gpu_and_disk();
        self.share_out(&raw, &inst, gpu.is_some(), elapsed_100ns, secs);

        let sys_now = sys::system_times();
        let cpu = match (self.prev_sys, sys_now) {
            (Some(a), Some(b)) => sys::system_cpu(a, b),
            _ => 0.0,
        };
        self.prev_sys = sys_now;

        let net = sys::net_octets_each_way();
        let rate = |now: u64, before: u64| (now.saturating_sub(before) as f64 / secs) as u64;
        let (down_bps, up_bps) = (rate(net.0, self.prev_net.0), rate(net.1, self.prev_net.1));
        self.prev_net = net;

        let (mem_used, mem_total) = sys::memory();
        self.last = SystemSample { cpu, mem_used, mem_total, gpu, gpu_temp_c, npu, disk_bps, wrote_bps, down_bps, up_bps, sensors: if self.aside { Sensors::aside() } else { Sensors::read() }, wide: self.wide.is_some(), ..SystemSample::default() };
    }

    fn share_out(&mut self, raw: &[ProcRaw], inst: &[(String, f64)], counted: bool, elapsed_100ns: u64, secs: f64) {
        self.all_rows = group(&self.prev_cpu, raw, elapsed_100ns, self.cpus);
        let disks = disk_counts(raw);
        let engines = apps::engines_by_process(inst, |low| low.is_none_or(|l| !self.npu_luids.contains(&l)));
        for row in &mut self.all_rows {
            row.gpu = counted.then(|| apps::gpu_of(&row.procs, &engines));
            row.disk = apps::disk_of(&row.procs, &self.prev_disk, &disks, secs);
        }
        if let Some(w) = &mut self.wide {
            w.uses = raw
                .iter()
                .map(|p| {
                    let one = [p.id];
                    let cpu = self.prev_cpu.get(&p.id).map_or(0.0, |before| cpu_percent(*before, p.cpu_100ns, elapsed_100ns, self.cpus));
                    let uses = Use { cpu, mem: p.private_ws, gpu: counted.then(|| apps::gpu_of(&one, &engines)), disk: apps::disk_of(&one, &self.prev_disk, &disks, secs).map(Moved::all) };
                    (p.id, uses)
                })
                .collect();
        }
        self.prev_disk = disks;
        self.prev_cpu = raw.iter().map(|p| (p.id, p.cpu_100ns)).collect();
        let alive: HashSet<ProcId> = self.prev_cpu.keys().copied().collect();
        self.names.retain(&alive);
        if let Some(w) = &mut self.wide {
            w.roles.retain(&alive);
        }
    }

    fn resend(&mut self) -> SystemSample {
        let searching = !self.query.trim().is_empty();
        let mut rows = if searching { self.all_rows.clone() } else { top_n(self.all_rows.clone(), self.sort, self.rows) };
        for row in &mut rows {
            let (path, desc) = self.names.resolve(&row.key, &row.procs);
            row.display = desc.unwrap_or_else(|| display_fallback(&row.display));
            row.exe_path = path;
            row.admin = !row.protected && row.procs.iter().any(|&id| self.names.admin(id));
        }
        if searching {
            rows = find_rows(rows, &self.query, self.rows);
        }
        let picked = self.look_wider(&mut rows);
        SystemSample { apps: rows, picked, ..self.last.clone() }
    }

    fn look_wider(&mut self, rows: &mut [AppRow]) -> Option<Picked> {
        let w = self.wide.as_mut()?;
        let (open, hung) = w.windows.look();
        for row in rows.iter_mut() {
            let any = |of: &HashSet<u32>| row.procs.iter().any(|p| of.contains(&p.pid));
            row.hung = any(&hung);
            row.kind = apps::kind_of(&row.key, row.exe_path.as_deref(), any(&open), &w.folder);
            if row.procs.len() > 1 && w.open.contains(&row.key) {
                let procs: Vec<(ProcId, Option<Role>, Use)> = row.procs.iter().map(|id| (*id, w.roles.of(*id), w.uses.get(id).copied().unwrap_or_default())).collect();
                row.parts = apps::parts(&procs);
            }
        }
        let row = rows.iter().find(|r| Some(&r.key) == w.picked.as_ref())?;
        let maker = w.makers.entry(row.key.clone()).or_insert_with(|| row.exe_path.as_deref().and_then(sys::file_maker)).clone();
        let since = row.procs.iter().map(|p| p.create_time).filter(|t| *t > 0).min().unwrap_or(0);
        Some(Picked { key: row.key.clone(), maker, since, set: look::set_of(&row.procs) })
    }

    #[allow(clippy::type_complexity)]
    fn gpu_and_disk(&mut self) -> (Vec<(String, f64)>, Option<f32>, Option<u32>, Option<f32>, (u64, Option<u64>)) {
        let Some(pdh) = &self.pdh else { return (Vec::new(), None, None, None, (0, None)) };
        pdh.collect();
        let inst = pdh.gpu_instances();
        let disk = pdh.disk_bps();
        let npu = super::calc::engines_percent(&inst, |low| low.is_some_and(|l| self.npu_luids.contains(&l)));
        let gpu = super::calc::engines_percent(&inst, |low| low.is_none_or(|l| !self.npu_luids.contains(&l)));
        let awake = self.nvidia.filter(|luid| super::calc::luid_busy(&inst, luid.LowPart));
        let temp = awake.and_then(sys::gpu_temperature);
        (inst, gpu, temp, npu, disk)
    }
}

fn disk_counts(raw: &[ProcRaw]) -> HashMap<ProcId, Moved> {
    raw.iter().filter_map(|p| Some((p.id, p.disk?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_only_turned_past_reads_nothing() {
        let (tx, rx) = channel();
        tx.send(Cmd::Stop).unwrap();
        assert!(settled(&rx, Duration::from_secs(5), SortBy::Cpu).is_none());
        let (tx, rx) = channel();
        drop(tx);
        assert!(settled(&rx, Duration::from_secs(5), SortBy::Cpu).is_none());
    }

    #[test]
    fn what_was_asked_for_meanwhile_is_kept() {
        let (tx, rx) = channel();
        tx.send(Cmd::Sort(SortBy::Memory)).unwrap();
        tx.send(Cmd::Find("note".into())).unwrap();
        let (sort, query) = settled(&rx, Duration::from_millis(20), SortBy::Cpu).unwrap();
        assert!(sort == SortBy::Memory && query == "note");
    }

    fn next(rx: &Receiver<AppEvent>) -> Option<SystemSample> {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(AppEvent::TaskSample(s)) => Some(s),
            _ => None,
        }
    }

    #[test]
    fn the_window_reads_all_until_it_is_held_or_closed() {
        let (tx, rx) = EventSender::new(windows::Win32::Foundation::HWND::default());
        let s = Sampler::start_wide(tx, HashSet::new(), None);
        let first = next(&rx).expect("a reading");
        assert!(first.reading && first.wide && !first.apps.is_empty());
        s.hold(true);
        let held = (0..3).filter_map(|_| next(&rx)).collect::<Vec<_>>();
        assert!(held.len() == 3 && held[1..].iter().all(|h| !h.reading && h.cpu == held[0].cpu));
        s.hold(false);
        assert!((0..3).filter_map(|_| next(&rx)).any(|h| h.reading), "it goes on");
        s.stop();
        while next(&rx).is_some() {}
        assert!(matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)));
    }

    fn full(n: u32, at: u64) -> (Vec<ProcRaw>, Vec<(String, f64)>) {
        let raw = (0..n).map(|i| ProcRaw { id: ProcId { pid: i + 1, create_time: 1 }, image: format!("app{}.exe", i % 160), cpu_100ns: at * u64::from(i), private_ws: 1 << 20, disk: Some(Moved { read: at * 500, wrote: at * 12 }) }).collect();
        let inst = (0..n * 5).map(|i| (format!("pid_{}_luid_0x00000000_0x0000C0DE_phys_0_eng_{}_engtype_3D", i / 5 + 1, i % 5), f64::from(i % 7))).collect();
        (raw, inst)
    }

    #[test]
    fn what_each_app_takes_comes_from_two_readings() {
        let mut st = State { wide: Some(Wide::default()), cpus: 4, ..State::new(usize::MAX, SortBy::Cpu) };
        for at in [1000, 3000] {
            let (raw, inst) = full(400, at);
            st.share_out(&raw, &inst, true, 10_000_000, 2.0);
        }
        let row = st.all_rows.iter().find(|r| r.key == "app7.exe").unwrap();
        assert_eq!((row.procs.len(), row.disk, row.gpu.is_some()), (3, Some(Moved { read: 3 * 2000 * 500 / 2, wrote: 3 * 2000 * 12 / 2 }), true));
        let own: f32 = row.procs.iter().map(|p| st.wide.as_ref().unwrap().uses[p].cpu).sum();
        assert!((own - row.cpu).abs() < 0.001 && row.cpu > 0.0);
    }

    #[test]
    #[ignore = "measures"]
    fn measure_a_full_pcs_reading() {
        let mut st = State { wide: Some(Wide::default()), ..State::new(usize::MAX, SortBy::Cpu) };
        let (raw, inst) = full(400, 1000);
        let begin = Instant::now();
        (0..100).for_each(|_| st.share_out(&raw, &inst, true, 10_000_000, 1.0));
        println!("shared out: {:.2} ms", begin.elapsed().as_secs_f64() * 10.0);
        st.resend();
        let begin = Instant::now();
        (0..100).for_each(|_| drop(st.resend()));
        println!("told: {:.2} ms", begin.elapsed().as_secs_f64() * 10.0);
    }
}
