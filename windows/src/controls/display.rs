use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR, SetMonitorBrightness, SetVCPFeature,
};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
    WbemLocator,
};
use windows::core::{BOOL, BSTR, PCWSTR, Result, w};

use crate::monitors::{ScreenName, info_for};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    BuiltIn,
    External(usize),
}

pub fn screens(built_in: bool, externals: usize) -> Vec<Screen> {
    built_in.then_some(Screen::BuiltIn).into_iter().chain((0..externals).map(Screen::External)).collect()
}

#[derive(Default)]
pub struct Told(AtomicU64);

impl Told {
    pub fn tell(&self, pct: u8) {
        self.0.store((self.times() + 1) << 8 | u64::from(pct), Ordering::Release);
    }

    pub fn times(&self) -> u64 {
        self.0.load(Ordering::Acquire) >> 8
    }

    pub fn after(&self, heard: u64) -> Option<f32> {
        let told = self.0.load(Ordering::Acquire);
        (told >> 8 > heard).then_some((told & 0xFF) as f32 / 100.0)
    }
}

const UNKNOWN_LEVEL: f32 = 0.5;

pub struct Display {
    wmi: Option<IWbemServices>,
    built_in: bool,
    ddc: Vec<Ddc>,
    levels: Vec<f32>,
    turn: usize,
    told: Arc<Told>,
    pub heard: u64,
    most: usize,
    monitors: Vec<MonitorKey>,
    looked: Option<std::time::Instant>,
}

impl Display {
    pub fn new(told: Arc<Told>) -> Display {
        let wmi = connect().ok();
        let mut d = Display { wmi, built_in: false, ddc: Vec::new(), levels: Vec::new(), turn: 0, told, heard: 0, most: 0, monitors: Vec::new(), looked: None };
        d.find_screens();
        d
    }

    fn find_screens(&mut self) {
        self.built_in = self.wmi.as_ref().is_some_and(|s| wmi_brightness(s).is_ok());
        let list = connected_monitors();
        self.ddc = ddc_screens(&list);
        self.monitors = list.into_iter().map(|c| c.key).collect();
        self.heard = self.told.times();
        self.levels = self.screens().into_iter().map(|s| self.ask(s).unwrap_or(UNKNOWN_LEVEL)).collect();
        self.most = self.most.max(self.levels.len());
        self.turn = 0;
    }

    pub fn follow_monitors(&mut self) {
        let now: Vec<MonitorKey> = connected_monitors().into_iter().map(|c| c.key).collect();
        if now != self.monitors {
            self.most = 0;
            self.find_screens();
        }
    }

    fn look_again(&mut self) -> bool {
        let now = std::time::Instant::now();
        if !should_look_again(self.most > 0, self.looked, now) {
            return false;
        }
        self.looked = Some(now);
        self.find_screens();
        true
    }

    pub fn refresh(&mut self) {
        let all = self.screens();
        if all.len() < self.most && self.look_again() {
            return;
        }
        if all.is_empty() {
            return;
        }
        let at = self.turn % all.len();
        self.turn = at + 1;
        let told = self.told.times();
        match self.ask(all[at]) {
            Some(v) => self.took(at, v, told),
            None => {
                self.look_again();
            }
        }
    }

    pub fn screens(&self) -> Vec<Screen> {
        screens(self.built_in, self.ddc.len())
    }

    pub fn levels(&self) -> Vec<(ScreenName, f32)> {
        self.screens().into_iter().zip(&self.levels).filter_map(|(s, v)| Some((self.name(s)?, *v))).collect()
    }

    fn name(&self, s: Screen) -> Option<ScreenName> {
        match s {
            Screen::BuiltIn => Some(ScreenName::BuiltIn),
            Screen::External(i) => self.ddc.get(i).map(|m| m.name),
        }
    }

    fn ask(&self, s: Screen) -> Option<f32> {
        match s {
            Screen::BuiltIn => self.wmi.as_ref().and_then(|s| wmi_brightness(s).ok()).map(|v| f32::from(v) / 100.0),
            Screen::External(i) => self.ddc.get(i)?.get(),
        }
    }

    pub fn own(&self) -> Option<(usize, f32)> {
        let at = self.screens().iter().position(|s| *s == Screen::BuiltIn)?;
        Some((at, self.told.after(self.heard).unwrap_or(*self.levels.get(at)?)))
    }

    pub fn set(&mut self, at: usize, v: f32) -> bool {
        let told = self.told.times();
        if self.tell(at, v) {
            self.took(at, v, told);
            return true;
        }
        let Some(meant) = self.target(at) else { return false };
        if !self.look_again() {
            return false;
        }
        let Some(at) = (0..self.levels.len()).find(|i| self.target(*i).as_ref() == Some(&meant)) else { return false };
        let told = self.told.times();
        let done = self.tell(at, v);
        if done {
            self.took(at, v, told);
        }
        done
    }

    fn took(&mut self, at: usize, v: f32, told: u64) {
        self.levels[at] = v;
        if self.screens().get(at) == Some(&Screen::BuiltIn) {
            self.heard = told;
        }
    }

    fn target(&self, at: usize) -> Option<Option<DdcTarget>> {
        match self.screens().get(at)? {
            Screen::BuiltIn => Some(None),
            Screen::External(i) => Some(Some(self.ddc.get(*i)?.target.clone())),
        }
    }

    fn tell(&self, at: usize, v: f32) -> bool {
        let pct = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
        match self.screens().get(at) {
            Some(Screen::BuiltIn) => self.wmi.as_ref().is_some_and(|s| wmi_set(s, pct).is_ok()),
            Some(Screen::External(i)) => self.ddc.get(*i).is_some_and(|m| m.set(v)),
            None => false,
        }
    }
}

fn connect() -> Result<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let svc = loc.ConnectServer(&BSTR::from(r"root\wmi"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(svc)
    }
}

fn first(svc: &IWbemServices, query: &str) -> Result<IWbemClassObject> {
    unsafe {
        let it = svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let mut row = [None];
        let mut got = 0u32;
        it.Next(WBEM_INFINITE, &mut row, &mut got).ok()?;
        row[0].take().ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
    }
}

fn wmi_brightness(svc: &IWbemServices) -> Result<u8> {
    let obj = first(svc, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    let mut v = VARIANT::default();
    unsafe { obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None)? };
    u32::try_from(&v).map(|x| x.min(100) as u8)
}

fn int_variant(v: i32) -> VARIANT {
    let inner = VARIANT_0_0 { vt: VT_I4, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: VARIANT_0_0_0 { lVal: v } };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(inner) } }
}

fn wmi_set(svc: &IWbemServices, pct: u8) -> Result<()> {
    unsafe {
        let inst = first(svc, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        let mut path = VARIANT::default();
        inst.Get(w!("__PATH"), 0, &mut path, None, None)?;
        let path = BSTR::try_from(&path)?;
        let mut class = None;
        svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, Some(&mut class), None)?;
        let class = class.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        let mut def = None;
        class.GetMethod(w!("WmiSetBrightness"), 0, &mut def, std::ptr::null_mut())?;
        let def = def.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        let args = def.SpawnInstance(0)?;
        args.Put(w!("Timeout"), 0, &int_variant(0), 0)?;
        args.Put(w!("Brightness"), 0, &int_variant(i32::from(pct)), 0)?;
        svc.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &args, None, None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DdcWay {
    HighLevel,
    Vcp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeReply {
    NoReply,
    Unusable,
    Usable(u32, u32, u32),
}

impl ProbeReply {
    fn usable(self) -> Option<(u32, u32, u32)> {
        match self {
            ProbeReply::Usable(min, cur, max) => Some((min, cur, max)),
            ProbeReply::NoReply | ProbeReply::Unusable => None,
        }
    }

    fn answered(self) -> bool {
        !matches!(self, ProbeReply::NoReply)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DdcTarget {
    key: MonitorKey,
    physical_index: usize,
}

struct Ddc {
    target: DdcTarget,
    monitor: PHYSICAL_MONITOR,
    way: Cell<DdcWay>,
    min: Cell<u32>,
    max: Cell<u32>,
    said: Cell<Option<f32>>,
    name: ScreenName,
}

const VCP_LUMINANCE: u8 = 0x10;

const DDC_PAUSE: std::time::Duration = std::time::Duration::from_millis(60);

fn retry_ddc<T>(mut ask: impl FnMut() -> Option<T>, mut pause: impl FnMut()) -> Option<T> {
    ask().or_else(|| {
        pause();
        ask()
    })
}

fn choose_ddc<T>(high: impl FnOnce() -> Option<T>, vcp: impl FnOnce() -> Option<T>) -> Option<(DdcWay, T)> {
    high().map(|v| (DdcWay::HighLevel, v)).or_else(|| vcp().map(|v| (DdcWay::Vcp, v)))
}

fn target_level(min: u32, max: u32, v: f32) -> u32 {
    min + ((max - min) as f32 * v.clamp(0.0, 1.0)).round() as u32
}

fn same_target(before: (Option<bool>, Option<DdcTarget>), after: (Option<bool>, Option<DdcTarget>)) -> bool {
    before.0.is_some() && before == after
}

fn level(min: u32, cur: u32, max: u32) -> Option<f32> {
    (max > min).then(|| (cur.clamp(min, max) - min) as f32 / (max - min) as f32)
}

fn read_high_level(monitor: &PHYSICAL_MONITOR) -> ProbeReply {
    let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
    let ok = unsafe { GetMonitorBrightness(monitor.hPhysicalMonitor, &mut min, &mut cur, &mut max) } != 0;
    if !ok {
        ProbeReply::NoReply
    } else if level(min, cur, max).is_some() {
        ProbeReply::Usable(min, cur, max)
    } else {
        ProbeReply::Unusable
    }
}

fn read_vcp(monitor: &PHYSICAL_MONITOR) -> ProbeReply {
    let (mut cur, mut max) = (0u32, 0u32);
    let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(monitor.hPhysicalMonitor, VCP_LUMINANCE, None, &mut cur, Some(&mut max)) } != 0;
    if !ok {
        ProbeReply::NoReply
    } else if level(0, cur, max).is_some() {
        ProbeReply::Usable(0, cur, max)
    } else {
        ProbeReply::Unusable
    }
}

impl Ddc {
    fn get(&self) -> Option<f32> {
        self.said.take().or_else(|| {
            let (min, cur, max) = match self.way.get() {
                DdcWay::HighLevel => read_high_level(&self.monitor).usable()?,
                DdcWay::Vcp => read_vcp(&self.monitor).usable()?,
            };
            self.min.set(min);
            self.max.set(max);
            level(min, cur, max)
        })
    }

    fn set(&self, v: f32) -> bool {
        let pause = || std::thread::sleep(DDC_PAUSE);
        let set_high = || {
            let target = target_level(self.min.get(), self.max.get(), v);
            unsafe { SetMonitorBrightness(self.monitor.hPhysicalMonitor, target) != 0 }.then_some(())
        };
        let set_vcp_with_range = |min: u32, max: u32| {
            let target = target_level(min, max, v);
            unsafe { SetVCPFeature(self.monitor.hPhysicalMonitor, VCP_LUMINANCE, target) != 0 }.then_some(())
        };
        self.said.set(None);
        match self.way.get() {
            DdcWay::HighLevel => {
                if retry_ddc(set_high, pause).is_some() {
                    return true;
                }
                let Some((min, _, max)) = retry_ddc(|| read_vcp(&self.monitor).usable(), pause) else {
                    return false;
                };
                if retry_ddc(|| set_vcp_with_range(min, max), pause).is_some() {
                    self.way.set(DdcWay::Vcp);
                    self.min.set(min);
                    self.max.set(max);
                    true
                } else {
                    false
                }
            }
            DdcWay::Vcp => retry_ddc(|| set_vcp_with_range(self.min.get(), self.max.get()), pause).is_some(),
        }
    }
}

impl Drop for Ddc {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyPhysicalMonitors(&[self.monitor]);
        }
    }
}

fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let list = unsafe { &mut *(out.0 as *mut Vec<HMONITOR>) };
        list.push(h);
        BOOL(1)
    }
    let mut mons: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut mons as *mut _ as isize));
    }
    mons
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MonitorKey {
    handle: isize,
    device: String,
}

fn monitor_device_id(h: HMONITOR) -> String {
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(h, &mut mi as *mut _ as *mut _).as_bool() {
            return String::new();
        }
        let mut dev = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !EnumDisplayDevicesW(PCWSTR(mi.szDevice.as_ptr()), 0, &mut dev, 0).as_bool() {
            return String::new();
        }
        let len = dev.DeviceID.iter().position(|&c| c == 0).unwrap_or(dev.DeviceID.len());
        String::from_utf16_lossy(&dev.DeviceID[..len])
    }
}

struct Connected {
    handle: HMONITOR,
    key: MonitorKey,
    name: ScreenName,
}

fn connected_monitors() -> Vec<Connected> {
    let mut found: Vec<_> = monitors().into_iter().map(|h| (h, info_for(h))).collect();
    found.sort_by_key(|(_, m)| m.as_ref().map_or((true, i32::MAX, i32::MAX), |m| m.place()));
    let count = found.len();
    let named = |(i, (handle, m)): (usize, (HMONITOR, Option<crate::monitors::MonitorInfo>))| Connected {
        handle,
        key: MonitorKey { handle: handle.0 as isize, device: monitor_device_id(handle) },
        name: ScreenName::of(i, m.is_some_and(|m| m.primary), count),
    };
    found.into_iter().enumerate().map(named).collect()
}

const LOOK_AGAIN_SECS: u64 = 30;

fn should_look_again(worked: bool, looked: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    worked && looked.is_none_or(|t| now.saturating_duration_since(t) >= std::time::Duration::from_secs(LOOK_AGAIN_SECS))
}

const SECOND_CHANCE_MS: u64 = 60_000;

struct Failed<K> {
    key: K,
    at: u64,
    done: bool,
}

struct DdcMemory<K> {
    worked: Vec<K>,
    failed: Vec<Failed<K>>,
}

impl<K> DdcMemory<K> {
    const fn new() -> DdcMemory<K> {
        DdcMemory { worked: Vec::new(), failed: Vec::new() }
    }
}

impl<K: Clone + PartialEq> DdcMemory<K> {
    fn probe<T>(&mut self, current: &[K], now_ms: u64, mut query: impl FnMut(&K) -> (Vec<T>, bool)) -> Vec<T> {
        self.worked.retain(|k| current.contains(k));
        self.failed.retain(|f| current.contains(&f.key));
        let mut out = Vec::new();
        for key in current {
            let before = self.failed.iter().position(|f| f.key == *key);
            if before.is_some_and(|i| self.failed[i].done || now_ms.saturating_sub(self.failed[i].at) < SECOND_CHANCE_MS) {
                continue;
            }
            let (found, answered) = query(key);
            if let Some(i) = before {
                self.failed.remove(i);
            }
            if found.is_empty() {
                if !self.worked.contains(key) {
                    self.failed.push(Failed { key: key.clone(), at: now_ms, done: answered || before.is_some() });
                }
            } else {
                if !self.worked.contains(key) {
                    self.worked.push(key.clone());
                }
                out.extend(found);
            }
        }
        out
    }
}

#[derive(Default)]
struct DdcFailures {
    counts: BTreeMap<String, u8>,
    seen: HashSet<String>,
}

fn parse_ddc_failures(text: &str, version: &str) -> Option<BTreeMap<String, u8>> {
    let mut counts = BTreeMap::new();
    let mut lines = text.lines().peekable();
    let retry = lines.next_if(|line| !line.contains('\t')) != Some(version);
    for line in lines {
        let (count, device) = line.split_once('\t')?;
        let count = match count {
            "1" => 1,
            "2" => 2,
            _ => return None,
        };
        let count = if retry { 1 } else { count };
        if device.is_empty() || device.contains(char::is_control) || counts.insert(device.to_owned(), count).is_some() {
            return None;
        }
    }
    Some(counts)
}

fn should_skip_ddc(failures: &DdcFailures, device: &str) -> bool {
    failures.counts.get(device) == Some(&2) && !failures.seen.contains(device)
}

fn remember_ddc_result(failures: &mut DdcFailures, device: &str, answered: bool) -> bool {
    if device.is_empty() {
        return false;
    }
    let first = failures.seen.insert(device.to_owned());
    if answered {
        return failures.counts.remove(device).is_some();
    }
    if first {
        let count = failures.counts.entry(device.to_owned()).or_default();
        *count = (*count + 1).min(2);
    }
    first
}

fn ddc_skip_path() -> std::path::PathBuf {
    crate::config::data_dir().join("ddc-skip.txt")
}

fn read_ddc_failures() -> DdcFailures {
    let counts = std::fs::read_to_string(ddc_skip_path()).ok().and_then(|text| parse_ddc_failures(&text, env!("ADAREVA_VERSION")));
    DdcFailures { counts: counts.unwrap_or_default(), seen: HashSet::new() }
}

fn write_ddc_failures(failures: &DdcFailures) -> std::io::Result<()> {
    use std::fmt::Write;

    let path = ddc_skip_path();
    let tmp = path.with_extension("tmp");
    let mut text = String::new();
    let _ = writeln!(text, "{}", env!("ADAREVA_VERSION"));
    for (device, count) in &failures.counts {
        let _ = writeln!(text, "{count}\t{device}");
    }
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

static DDC_MEMORY: Mutex<Option<(DdcMemory<MonitorKey>, DdcFailures)>> = Mutex::new(None);

fn probe_ddc_monitor(h: HMONITOR, key: &MonitorKey, name: ScreenName) -> (Vec<Ddc>, Option<bool>) {
    let mut n = 0u32;
    if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n) }.is_err() || n == 0 {
        return (Vec::new(), None);
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
    if unsafe { GetPhysicalMonitorsFromHMONITOR(h, &mut list) }.is_err() {
        return (Vec::new(), None);
    }
    let mut out = Vec::new();
    let mut answered = false;
    for (idx, monitor) in list.into_iter().enumerate() {
        if idx > 0 {
            std::thread::sleep(DDC_PAUSE);
        }
        let pause = || std::thread::sleep(DDC_PAUSE);
        let high = read_high_level(&monitor);
        answered |= high.answered();
        let found = choose_ddc(
            || high.usable(),
            || {
                pause();
                retry_ddc(
                    || {
                        let reply = read_vcp(&monitor);
                        answered |= reply.usable().is_some();
                        reply.usable()
                    },
                    pause,
                )
            },
        );
        if let Some((way, (min, cur, max))) = found
            && let Some(v) = level(min, cur, max)
        {
            out.push(Ddc {
                target: DdcTarget { key: key.clone(), physical_index: idx },
                monitor,
                way: Cell::new(way),
                min: Cell::new(min),
                max: Cell::new(max),
                said: Cell::new(Some(v)),
                name,
            });
        } else {
            unsafe {
                let _ = DestroyPhysicalMonitors(&[monitor]);
            }
        }
    }
    (out, Some(answered))
}

fn ddc_screens(connected: &[Connected]) -> Vec<Ddc> {
    let keys: Vec<MonitorKey> = connected.iter().map(|c| c.key.clone()).collect();
    let mut state = DDC_MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    let (mem, failures) = state.get_or_insert_with(|| (DdcMemory::new(), read_ddc_failures()));
    let mut changed = false;
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let found = mem.probe(&keys, now, |key| {
        if should_skip_ddc(failures, &key.device) {
            return (Vec::new(), true);
        }
        let (found, answered) = connected.iter().find(|c| c.key == *key).map(|c| probe_ddc_monitor(c.handle, &c.key, c.name)).unwrap_or_default();
        if let Some(answered) = answered {
            changed |= remember_ddc_result(failures, &key.device, answered);
        }
        (found, answered.unwrap_or(false))
    });
    if changed {
        let _ = write_ddc_failures(failures);
    }
    told_apart(found)
}

fn told_apart(mut found: Vec<Ddc>) -> Vec<Ddc> {
    let twice = found.iter().enumerate().any(|(i, m)| found[..i].iter().any(|o| o.name == m.name));
    if twice {
        found.iter_mut().enumerate().for_each(|(i, m)| m.name = ScreenName::Number(i + 1));
    }
    found
}

#[cfg(test)]
mod screen_tests {
    use super::*;
    use windows::Win32::Foundation::HANDLE;

    #[test]
    fn the_built_in_screen_is_listed_first() {
        assert_eq!(screens(true, 2), [Screen::BuiltIn, Screen::External(0), Screen::External(1)]);
        assert_eq!(screens(false, 1), [Screen::External(0)]);
        assert!(screens(false, 0).is_empty());
    }

    #[test]
    fn a_monitor_that_fails_ddc_is_skipped_until_disconnected() {
        let mut mem = DdcMemory::new();
        let (hdmi, vga) = (1, 2);
        let mut queried = Vec::new();
        let found = mem.probe(&[hdmi, vga], 0, |&m| {
            queried.push(m);
            (if m == hdmi { vec!["hdmi"] } else { vec![] }, true)
        });
        assert_eq!(found, ["hdmi"]);
        assert_eq!(queried, [hdmi, vga]);

        queried.clear();
        let found = mem.probe(&[hdmi, vga], 10 * SECOND_CHANCE_MS, |&m| {
            queried.push(m);
            (if m == hdmi { vec!["hdmi"] } else { vec![] }, true)
        });
        assert_eq!(found, ["hdmi"]);
        assert_eq!(queried, [hdmi]);

        queried.clear();
        let _ = mem.probe(&[hdmi], 0, |&m| {
            queried.push(m);
            (vec!["hdmi"], true)
        });
        queried.clear();
        let found = mem.probe(&[hdmi, vga], 0, |&m| {
            queried.push(m);
            (vec![m], true)
        });
        assert_eq!(found, [hdmi, vga]);
        assert_eq!(queried, [hdmi, vga]);
    }

    #[test]
    fn a_swapped_monitor_with_the_same_handle_is_probed_again() {
        let mut mem = DdcMemory::new();
        let old = MonitorKey { handle: 2, device: "MONITOR\\OLD".into() };
        let new = MonitorKey { handle: 2, device: "MONITOR\\NEW".into() };
        assert!(mem.probe(std::slice::from_ref(&old), 0, |_| (Vec::<&str>::new(), true)).is_empty());
        let mut probed = false;
        let found = mem.probe(std::slice::from_ref(&new), 0, |_| {
            probed = true;
            (vec!["ddc"], true)
        });
        assert!(probed);
        assert_eq!(found, ["ddc"]);
    }

    #[test]
    fn a_previously_working_monitor_is_not_permanently_skipped_after_a_miss() {
        let mut mem = DdcMemory::new();
        assert_eq!(mem.probe(&[1], 0, |_| (vec!["ok"], true)), ["ok"]);
        assert!(mem.probe(&[1], 0, |_| (Vec::<&str>::new(), false)).is_empty());
        let mut retried = false;
        let found = mem.probe(&[1], 0, |_| {
            retried = true;
            (vec!["back"], true)
        });
        assert!(retried);
        assert_eq!(found, ["back"]);
    }

    #[test]
    fn a_monitor_that_gave_no_answer_gets_one_more_chance_a_minute_later() {
        let asked = |times: &[u64], answers: &[(bool, bool)]| {
            let (mut mem, mut n) = (DdcMemory::new(), 0);
            let found: Vec<bool> = times
                .iter()
                .map(|s| {
                    !mem.probe(&[1], s * 1000, |_| {
                        let (works, answered) = answers[n];
                        n += 1;
                        (if works { vec!["it"] } else { vec![] }, answered)
                    })
                    .is_empty()
                })
                .collect();
            (n, found)
        };
        let (no, yes, useless) = ((false, false), (true, true), (false, true));
        assert_eq!(asked(&[0, 30, 61, 62], &[no, yes, yes]), (3, vec![false, false, true, true]));
        assert_eq!(asked(&[0, 61, 200, 9000], &[no, no]), (2, vec![false; 4]));
        assert_eq!(asked(&[0, 61, 9000], &[useless]), (1, vec![false; 3]));
    }

    #[test]
    fn ddc_failure_file_requires_valid_unique_entries() {
        let counts = parse_ddc_failures("1.0\r\n1\tMONITOR\\ONE\r\n2\tMONITOR\\TWO\n", "1.0").unwrap();
        assert_eq!(counts, BTreeMap::from([("MONITOR\\ONE".into(), 1), ("MONITOR\\TWO".into(), 2)]));
        assert_eq!(parse_ddc_failures("", "1.0"), Some(BTreeMap::new()));
        for bad in ["1.0\ngarbled", "1.0\n2\t", "1.0\n3\tMONITOR\\ONE", "1.0\n1\tMONITOR\\ONE\tbad", "1.0\n2\tA\n1\tA"] {
            assert_eq!(parse_ddc_failures(bad, "1.0"), None);
        }
    }

    #[test]
    fn ddc_update_gives_skipped_monitors_one_more_try() {
        let text = "1.0\n2\tMONITOR\\ONE\n1\tMONITOR\\TWO\n";
        let same = parse_ddc_failures(text, "1.0").unwrap();
        assert_eq!(same, BTreeMap::from([("MONITOR\\ONE".into(), 2), ("MONITOR\\TWO".into(), 1)]));
        let device = "MONITOR\\ONE";
        assert!(should_skip_ddc(&DdcFailures { counts: same, seen: HashSet::new() }, device));

        let newer = parse_ddc_failures(text, "1.1").unwrap();
        assert_eq!(newer, BTreeMap::from([("MONITOR\\ONE".into(), 1), ("MONITOR\\TWO".into(), 1)]));
        let mut run = DdcFailures { counts: newer, seen: HashSet::new() };
        assert!(!should_skip_ddc(&run, device));
        assert!(remember_ddc_result(&mut run, device, false));
        assert!(should_skip_ddc(&DdcFailures { counts: run.counts, seen: HashSet::new() }, device));

        assert_eq!(parse_ddc_failures("2\tMONITOR\\ONE\n", "1.0"), Some(BTreeMap::from([(device.into(), 1)])));
    }

    #[test]
    fn ddc_skips_only_after_two_separate_failed_runs() {
        let device = "MONITOR\\TEST";
        let mut run = DdcFailures::default();
        assert!(!should_skip_ddc(&run, device));
        assert!(remember_ddc_result(&mut run, device, false));
        assert!(!remember_ddc_result(&mut run, device, false));
        assert_eq!(run.counts.get(device), Some(&1));

        let mut run = DdcFailures { counts: run.counts, seen: HashSet::new() };
        assert!(!should_skip_ddc(&run, device));
        assert!(remember_ddc_result(&mut run, device, false));
        assert!(!should_skip_ddc(&run, device));

        let run = DdcFailures { counts: run.counts, seen: HashSet::new() };
        assert!(should_skip_ddc(&run, device));
        assert!(!should_skip_ddc(&run, "MONITOR\\OTHER"));
        assert!(!should_skip_ddc(&run, ""));
    }

    #[test]
    fn ddc_answers_clear_failures_and_empty_ids_are_ignored() {
        let device = "MONITOR\\TEST";
        let mut run = DdcFailures { counts: BTreeMap::from([(device.into(), 1)]), seen: HashSet::new() };
        assert!(remember_ddc_result(&mut run, device, false));
        assert!(remember_ddc_result(&mut run, device, true));
        assert!(!remember_ddc_result(&mut run, device, false));
        assert!(!remember_ddc_result(&mut run, "", false));
        assert!(run.counts.is_empty());
    }

    #[test]
    fn a_monitor_is_not_asked_again_right_after_it_was_found() {
        let d = two_screens();
        assert_eq!(d.ask(Screen::External(1)), Some(0.7));
        assert_eq!(d.ask(Screen::External(1)), None);
    }

    #[test]
    fn an_unusable_reply_still_counts_as_an_answer() {
        assert!(!ProbeReply::NoReply.answered());
        assert!(ProbeReply::Unusable.answered());
        assert_eq!(ProbeReply::Unusable.usable(), None);
        assert!(ProbeReply::Usable(0, 50, 100).answered());
        assert_eq!(ProbeReply::Usable(0, 50, 100).usable(), Some((0, 50, 100)));
    }

    #[test]
    fn recovery_refuses_to_replay_a_write_onto_another_monitor() {
        let a = DdcTarget { key: MonitorKey { handle: 1, device: "MONITOR\\A".into() }, physical_index: 0 };
        let a_sibling = DdcTarget { key: MonitorKey { handle: 1, device: "MONITOR\\A".into() }, physical_index: 1 };
        let b = DdcTarget { key: MonitorKey { handle: 2, device: "MONITOR\\B".into() }, physical_index: 0 };
        assert!(same_target((Some(false), Some(a.clone())), (Some(false), Some(a.clone()))));
        assert!(!same_target((Some(false), Some(a.clone())), (Some(false), Some(a_sibling))));
        assert!(!same_target((Some(false), Some(a)), (Some(false), Some(b))));
        assert!(same_target((Some(true), None), (Some(true), None)));
        assert!(!same_target((Some(true), None), (Some(false), None)));
        assert!(!same_target((None, None), (None, None)));
    }

    #[test]
    fn target_level_scales_against_the_active_range() {
        assert_eq!(target_level(0, 100, 0.5), 50);
        assert_eq!(target_level(0, 200, 0.5), 100);
        assert_eq!(target_level(20, 120, 0.25), 45);
    }

    #[test]
    fn a_ddc_query_retries_once_after_a_pause() {
        let mut tries = 0;
        let mut pauses = 0;
        let got = retry_ddc(
            || {
                tries += 1;
                (tries == 2).then_some(42)
            },
            || pauses += 1,
        );
        assert_eq!((got, tries, pauses), (Some(42), 2, 1));
    }

    #[test]
    fn vcp_luminance_is_used_when_high_level_brightness_fails() {
        let got = choose_ddc(|| Some((0, 50, 100)), || panic!("vcp should not run"));
        assert_eq!(got, Some((DdcWay::HighLevel, (0, 50, 100))));
        let got = choose_ddc(|| None, || Some((0, 75, 100)));
        assert_eq!(got, Some((DdcWay::Vcp, (0, 75, 100))));
        let got = choose_ddc(|| None::<(u32, u32, u32)>, || None);
        assert_eq!(got, None);
    }

    #[test]
    fn each_screen_goes_by_its_own_name_and_level() {
        let mut d = two_screens();
        assert_eq!(d.levels(), [(ScreenName::Main, 0.3), (ScreenName::Other, 0.7)]);
        d.looked = Some(std::time::Instant::now());
        d.ddc[0].said.set(Some(0.4));
        d.ddc[1].said.set(Some(0.9));
        d.refresh();
        assert_eq!(d.levels(), [(ScreenName::Main, 0.4), (ScreenName::Other, 0.7)]);
        d.refresh();
        assert_eq!(d.levels(), [(ScreenName::Main, 0.4), (ScreenName::Other, 0.9)]);
        d.refresh();
        assert_eq!(d.levels(), [(ScreenName::Main, 0.4), (ScreenName::Other, 0.9)]);
        assert!(!d.set(1, 0.1) && !d.set(7, 0.1));
        assert_eq!(d.levels()[1].1, 0.9);
    }

    #[test]
    fn what_windows_says_of_the_laptops_screen_counts_until_it_is_asked_again() {
        let told = Told::default();
        assert_eq!((told.times(), told.after(0)), (0, None));
        told.tell(70);
        assert_eq!((told.times(), told.after(0), told.after(1)), (1, Some(0.7), None));
        told.tell(100);
        assert_eq!((told.times(), told.after(1), told.after(2)), (2, Some(1.0), None));

        let mut d = Display { built_in: true, ddc: vec![ddc(0.3, ScreenName::Other)], levels: vec![1.0, 0.3], ..two_screens() };
        d.told.tell(70);
        d.took(1, 0.2, d.told.times());
        assert_eq!((d.levels.clone(), d.heard, d.own()), (vec![1.0, 0.2], 0, Some((0, 0.7))));
        d.took(0, 0.7, d.told.times());
        d.took(0, 0.6, d.told.times());
        assert_eq!((d.levels.clone(), d.heard, d.own()), (vec![0.6, 0.2], 1, Some((0, 0.6))));
        assert_eq!(two_screens().own(), None);
    }

    fn two_screens() -> Display {
        Display { wmi: None, built_in: false, ddc: vec![ddc(0.3, ScreenName::Main), ddc(0.7, ScreenName::Other)], levels: vec![0.3, 0.7], turn: 0, told: Arc::default(), heard: 0, most: 2, monitors: Vec::new(), looked: None }
    }

    fn ddc(v: f32, name: ScreenName) -> Ddc {
        Ddc { target: DdcTarget { key: MonitorKey { handle: 1, device: format!("{name:?}") }, physical_index: 0 }, monitor: PHYSICAL_MONITOR { hPhysicalMonitor: HANDLE(0xFFFF as *mut _), ..Default::default() }, way: Cell::new(DdcWay::HighLevel), min: Cell::new(0), max: Cell::new(100), said: Cell::new(Some(v)), name }
    }

    #[test]
    fn screens_that_show_the_same_picture_are_numbered() {
        let names = |list: Vec<Ddc>| told_apart(list).iter().map(|m| m.name).collect::<Vec<_>>();
        assert_eq!(names(vec![ddc(0.1, ScreenName::Main), ddc(0.2, ScreenName::Other)]), [ScreenName::Main, ScreenName::Other]);
        assert_eq!(names(vec![ddc(0.1, ScreenName::Main), ddc(0.2, ScreenName::Main)]), [ScreenName::Number(1), ScreenName::Number(2)]);
    }

    #[test]
    fn look_again_waits_for_a_screen_that_worked_and_its_cooldown() {
        let now = std::time::Instant::now();
        let old = now - std::time::Duration::from_secs(LOOK_AGAIN_SECS);
        let recent = now - std::time::Duration::from_secs(LOOK_AGAIN_SECS - 1);
        assert!(!should_look_again(false, None, now));
        assert!(!should_look_again(false, Some(old), now));
        assert!(should_look_again(true, None, now));
        assert!(!should_look_again(true, Some(recent), now));
        assert!(should_look_again(true, Some(old), now));
    }

    #[test]
    #[ignore = "reads this PC's screens"]
    fn live_the_screens_say_their_brightness() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let mut d = Display::new(Arc::default());
        println!("{:?}: {:?}", d.screens(), d.levels());
        let first = d.levels();
        assert!(first.iter().all(|(_, v)| (0.0..=1.0).contains(v)));
        assert!(d.look_again() && d.levels() == first);
    }
}
