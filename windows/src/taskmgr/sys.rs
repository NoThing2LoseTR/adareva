use std::collections::HashMap;
use std::ffi::c_void;

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, FILETIME, LUID, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, QueryDosDeviceW, VerQueryValueW};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::calc::{Moved, ProcId, ProcRaw};

#[repr(C)]
struct SpiHead {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: i64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    image_name: UNICODE_STRING,
    base_priority: i32,
    unique_process_id: usize,
}
const _: () = assert!(std::mem::offset_of!(SpiHead, image_name) == 56);
const _: () = assert!(std::mem::offset_of!(SpiHead, unique_process_id) == 80);

const THREADS_AT: usize = 0x100;
const THREAD: usize = 0x50;
const DISK: usize = 0x30;

fn disk_bytes(entry: &[u8], threads: u32, name_at: usize) -> Option<Moved> {
    let at = THREADS_AT + threads as usize * THREAD;
    let block = entry.get(at..at + DISK).filter(|_| name_at >= at + DISK)?;
    let count = |i: usize| u64::from_ne_bytes(block[i..i + 8].try_into().unwrap());
    Some(Moved { read: count(0), wrote: count(8) })
}

#[derive(Default)]
pub struct ProcReader {
    buf: Vec<u64>,
}

impl ProcReader {
    pub fn read(&mut self) -> Vec<ProcRaw> {
        if self.buf.is_empty() {
            self.buf = vec![0; 64 * 1024];
        }
        loop {
            let bytes = (self.buf.len() * 8) as u32;
            let mut needed = 0u32;
            let st = unsafe {
                NtQuerySystemInformation(SystemProcessInformation, self.buf.as_mut_ptr().cast(), bytes, &mut needed)
            };
            if st == STATUS_INFO_LENGTH_MISMATCH {
                self.buf = vec![0; (needed as usize + 64 * 1024) / 8];
                continue;
            }
            if st.is_err() {
                return Vec::new();
            }
            return unsafe { parse_spi(self.buf.as_ptr().cast(), if needed == 0 { bytes } else { needed.min(bytes) } as usize) };
        }
    }
}

unsafe fn parse_spi(base: *const u8, len: usize) -> Vec<ProcRaw> {
    let mut out = Vec::with_capacity(400);
    let mut off = 0usize;
    loop {
        if off + size_of::<SpiHead>() > len {
            break;
        }
        let e = unsafe { base.add(off).cast::<SpiHead>().read_unaligned() };
        let pid = e.unique_process_id as u32;
        if pid != 0 {
            let name = &e.image_name;
            let image = if name.Buffer.is_null() || name.Length == 0 {
                if pid == 4 { "System".to_string() } else { String::new() }
            } else {
                let s = unsafe { std::slice::from_raw_parts(name.Buffer.0, name.Length as usize / 2) };
                String::from_utf16_lossy(s)
            };
            let end = if e.next_entry_offset == 0 { len } else { (off + e.next_entry_offset as usize).min(len) };
            let name_at = (name.Buffer.0 as usize).saturating_sub(base as usize + off);
            let disk = disk_bytes(unsafe { std::slice::from_raw_parts(base.add(off), end - off) }, e.number_of_threads, name_at);
            out.push(ProcRaw {
                disk,
                id: ProcId { pid, create_time: e.create_time as u64 },
                image,
                cpu_100ns: (e.kernel_time + e.user_time) as u64,
                private_ws: e.working_set_private_size.max(0) as u64,
            });
        }
        if e.next_entry_offset == 0 {
            break;
        }
        off += e.next_entry_offset as usize;
    }
    out
}

fn ft(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

pub fn system_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some((ft(idle), ft(kernel) + ft(user)))
}

pub fn system_cpu(prev: (u64, u64), cur: (u64, u64)) -> f32 {
    let idle = cur.0.saturating_sub(prev.0) as f64;
    let total = cur.1.saturating_sub(prev.1) as f64;
    if total <= 0.0 {
        return 0.0;
    }
    ((1.0 - idle / total) * 100.0).clamp(0.0, 100.0) as f32
}

pub fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys),
        Err(_) => (0, 0),
    }
}

pub fn net_octets_each_way() -> (u64, u64) {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const LOOPBACK: u32 = 24;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return (0, 0);
    }
    let total = unsafe {
        let t = &*table;
        std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize)
            .iter()
            .filter(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                r.Type != LOOPBACK && r.OperStatus == IfOperStatusUp && f & HARDWARE != 0 && f & FILTER == 0
            })
            .fold((0, 0), |(down, up), r| (down + r.InOctets, up + r.OutOctets))
    };
    unsafe { FreeMibTable(table as *const c_void) };
    total
}

pub struct Pdh {
    query: PDH_HQUERY,
    gpu: Option<PDH_HCOUNTER>,
    disk: Option<PDH_HCOUNTER>,
    wrote: Option<PDH_HCOUNTER>,
}

impl Pdh {
    pub fn open() -> Option<Pdh> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: PCWSTR| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, path, 0, &mut c) } == 0).then_some(c)
        };
        let gpu = add(w!("\\GPU Engine(*)\\Utilization Percentage"));
        let disk = add(w!("\\PhysicalDisk(_Total)\\Disk Bytes/sec"));
        let wrote = add(w!("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"));
        Some(Pdh { query, gpu, disk, wrote })
    }

    pub fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }

    pub fn disk_bps(&self) -> (u64, Option<u64>) {
        let of = |c: Option<PDH_HCOUNTER>| {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            let told = unsafe { PdhGetFormattedCounterValue(c?, PDH_FMT_DOUBLE, None, &mut v) } == 0;
            told.then(|| unsafe { v.Anonymous.doubleValue }.max(0.0) as u64)
        };
        let all = of(self.disk).unwrap_or(0);
        (all, of(self.wrote).map(|w| w.min(all)))
    }

    pub fn gpu_instances(&self) -> Vec<(String, f64)> {
        self.gpu.map(instances).unwrap_or_default()
    }
}

pub fn instances(c: PDH_HCOUNTER) -> Vec<(String, f64)> {
    const NO_CAP: u32 = 0x8000;
    let format = PDH_FMT(PDH_FMT_DOUBLE.0 | NO_CAP);
    let (mut size, mut count) = (0u32, 0u32);
    let st = unsafe { PdhGetFormattedCounterArrayW(c, format, &mut size, &mut count, None) };
    if st != PDH_MORE_DATA || size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; (size as usize).div_ceil(8)];
    let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
    if unsafe { PdhGetFormattedCounterArrayW(c, format, &mut size, &mut count, Some(items)) } != 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(items, count as usize) }
        .iter()
        .filter(|i| i.FmtValue.CStatus == 0)
        .map(|i| {
            let name = unsafe { i.szName.to_string() }.unwrap_or_default();
            (name, unsafe { i.FmtValue.Anonymous.doubleValue })
        })
        .collect()
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

pub fn nvidia_luid() -> Option<LUID> {
    const NVIDIA: u32 = 0x10DE;
    let f: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    (0..8).find_map(|i| {
        let d = unsafe { f.EnumAdapters1(i).ok()?.GetDesc1().ok()? };
        (d.VendorId == NVIDIA).then_some(d.AdapterLuid)
    })
}

pub fn npu_luids() -> Vec<u32> {
    use windows::Win32::Graphics::DXCore::{DXCoreCreateAdapterFactory, IDXCoreAdapter, IDXCoreAdapterFactory, IDXCoreAdapterList, InstanceLuid};
    const NPU: windows::core::GUID = windows::core::GUID::from_values(0xd46140c4, 0xadd7, 0x451b, [0x9e, 0x56, 0x06, 0xfe, 0x8c, 0x3b, 0x58, 0xed]);
    unsafe {
        let Ok(factory) = DXCoreCreateAdapterFactory::<IDXCoreAdapterFactory>() else { return Vec::new() };
        let Ok(list) = factory.CreateAdapterList::<IDXCoreAdapterList>(&[NPU]) else { return Vec::new() };
        (0..list.GetAdapterCount())
            .filter_map(|i| {
                let adapter = list.GetAdapter::<IDXCoreAdapter>(i).ok()?;
                if !adapter.IsPropertySupported(InstanceLuid) {
                    return None;
                }
                let mut luid = windows::Win32::Foundation::LUID::default();
                adapter.GetProperty(InstanceLuid, size_of_val(&luid), (&mut luid as *mut _) as *mut c_void).ok()?;
                Some(luid.LowPart)
            })
            .collect()
    }
}

pub fn gpu_temperature(luid: LUID) -> Option<u32> {
    gpu_heat(luid).0
}

pub fn gpu_heat(luid: LUID) -> (Option<u32>, Option<u32>) {
    #[repr(C)]
    struct Open {
        luid: LUID,
        adapter: u32,
    }
    #[repr(C)]
    struct Query {
        adapter: u32,
        kind: u32,
        data: *mut c_void,
        size: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Perf {
        index: u32,
        memory: [u64; 5],
        fan_rpm: u32,
        power: u32,
        temperature: u32,
        power_state_override: u8,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Caps {
        index: u32,
        memory: [u64; 2],
        fan_rpm: u32,
        heat: [u32; 2],
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn D3DKMTOpenAdapterFromLuid(open: *mut Open) -> i32;
        fn D3DKMTQueryAdapterInfo(query: *const Query) -> i32;
        fn D3DKMTCloseAdapter(adapter: *const u32) -> i32;
    }
    const ADAPTER_PERF_DATA: u32 = 62;
    const ADAPTER_PERF_DATA_CAPS: u32 = 63;
    let mut open = Open { luid, adapter: 0 };
    let (mut perf, mut caps) = (Perf::default(), Caps::default());
    let (read, most) = unsafe {
        if D3DKMTOpenAdapterFromLuid(&mut open) < 0 {
            return (None, None);
        }
        let ask = |kind: u32, data: *mut c_void, size: usize| D3DKMTQueryAdapterInfo(&Query { adapter: open.adapter, kind, data, size: size as u32 }) >= 0;
        let read = ask(ADAPTER_PERF_DATA, (&raw mut perf).cast(), size_of::<Perf>());
        let most = read && perf.fan_rpm > 0 && ask(ADAPTER_PERF_DATA_CAPS, (&raw mut caps).cast(), size_of::<Caps>());
        D3DKMTCloseAdapter(&open.adapter);
        (read, most)
    };
    ((read && perf.temperature > 0).then_some((perf.temperature + 5) / 10), (most && caps.fan_rpm >= perf.fan_rpm).then(|| perf.fan_rpm * 100 / caps.fan_rpm))
}

pub fn exe_path(pid: u32) -> Option<String> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let r = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
    unsafe {
        let _ = CloseHandle(h);
    }
    r.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

pub fn is_closed_to_us(pid: u32) -> bool {
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => {
            unsafe {
                let _ = CloseHandle(h);
            }
            true
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

pub fn drive_path(device: &str) -> Option<String> {
    ('A'..='Z').find_map(|letter| {
        let mut buf = [0u16; 260];
        let n = unsafe { QueryDosDeviceW(&HSTRING::from(format!("{letter}:")), Some(&mut buf)) } as usize;
        let volume = String::from_utf16_lossy(buf[..n.min(buf.len())].split(|c| *c == 0).next()?);
        with_letter(device, letter, &volume)
    })
}

fn with_letter(device: &str, letter: char, volume: &str) -> Option<String> {
    let rest = device.strip_prefix(volume).filter(|_| !volume.is_empty())?;
    rest.starts_with('\\').then(|| format!("{letter}:{rest}"))
}

pub fn needs_admin(pid: u32) -> bool {
    match unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
        Ok(h) => {
            unsafe {
                let _ = CloseHandle(h);
            }
            false
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

pub fn file_description(path: &str) -> Option<String> {
    file_says(path, "FileDescription")
}

pub fn file_maker(path: &str) -> Option<String> {
    file_says(path, "CompanyName")
}

pub fn file_product(path: &str) -> Option<(String, String)> {
    Some((file_says(path, "ProductName")?, file_says(path, "ProductVersion")?))
}

fn file_says(path: &str, what: &str) -> Option<String> {
    let p = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&p, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(&p, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let block = data.as_ptr() as *const c_void;
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let lang = if unsafe { VerQueryValueW(block, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len) }.as_bool()
        && len >= 4
    {
        let pair = unsafe { std::slice::from_raw_parts(ptr as *const u16, 2) };
        format!("{:04x}{:04x}", pair[0], pair[1])
    } else {
        "040904b0".to_string()
    };
    let sub = HSTRING::from(format!("\\StringFileInfo\\{lang}\\{what}"));
    if !unsafe { VerQueryValueW(block, &sub, &mut ptr, &mut len) }.as_bool() || len == 0 {
        return None;
    }
    let text = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
    first_string(text)
}

fn first_string(text: &[u16]) -> Option<String> {
    let s = String::from_utf16_lossy(text.split(|c| *c == 0).next()?).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[derive(Default)]
pub struct Names {
    by_key: HashMap<String, (Option<String>, Option<String>)>,
    admin: HashMap<ProcId, bool>,
}

impl Names {
    pub fn resolve(&mut self, key: &str, procs: &[ProcId]) -> (Option<String>, Option<String>) {
        if let Some(v) = self.by_key.get(key) {
            return v.clone();
        }
        let path = procs.iter().find_map(|p| exe_path(p.pid));
        let desc = path.as_deref().and_then(file_description);
        self.by_key.insert(key.to_string(), (path.clone(), desc.clone()));
        (path, desc)
    }

    pub fn admin(&mut self, id: ProcId) -> bool {
        *self.admin.entry(id).or_insert_with(|| needs_admin(id.pid))
    }

    pub fn retain(&mut self, alive: &std::collections::HashSet<ProcId>) {
        self.admin.retain(|id, _| alive.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disks_bytes_are_read_only_where_they_are() {
        let threads = 3;
        let at = THREADS_AT + threads * THREAD;
        let mut entry = vec![0u8; at + DISK + 200];
        entry[at..at + 8].copy_from_slice(&5000u64.to_ne_bytes());
        entry[at + 8..at + 16].copy_from_slice(&70u64.to_ne_bytes());
        assert_eq!(disk_bytes(&entry, 3, at + DISK + 100), Some(Moved { read: 5000, wrote: 70 }));
        assert_eq!(disk_bytes(&entry, 3, at), None);
        assert_eq!(disk_bytes(&entry, 40, at + DISK + 100), None);
    }

    #[test]
    fn this_very_program_is_among_the_processes() {
        let me = std::process::id();
        let all = ProcReader::default().read();
        let mine = all.iter().find(|p| p.id.pid == me).expect("we run");
        assert!(mine.private_ws > 0 || cfg!(target_env = "gnu"), "Wine gives no working set");
        assert!(!mine.image.is_empty());
    }

    #[test]
    fn a_path_of_windows_core_gets_its_drive_letter() {
        let path = r"\Device\HarddiskVolume3\Apps\a.exe";
        assert_eq!(with_letter(path, 'C', r"\Device\HarddiskVolume3").as_deref(), Some(r"C:\Apps\a.exe"));
        assert_eq!(with_letter(r"\Device\HarddiskVolume30\a.exe", 'C', r"\Device\HarddiskVolume3"), None);
        assert_eq!(with_letter(path, 'D', ""), None);
    }

    #[test]
    #[ignore]
    fn live_memory_of_the_sources() {
        use crate::render::device::tests::memory;
        fn many(what: &str, job: impl Fn() + Copy + Send + 'static) {
            for round in 1..=3 {
                let t = std::time::Instant::now();
                for _ in 0..20 {
                    std::thread::spawn(job).join().unwrap();
                }
                println!("{what} {}: {} ({} ms each)", round * 20, memory(), t.elapsed().as_millis() / 20);
            }
        }
        println!("at first: {}", memory());
        many("thread", || {});
        many("processes", || drop(ProcReader::default().read()));
        many("graphics card", || { let _ = nvidia_luid(); });
        many("npu", || { let _ = npu_luids(); });
        many("network", || { let _ = net_octets_each_way(); });
        many("counters opened", || { let _ = Pdh::open(); });
        many("counters read", || {
            if let Some(p) = Pdh::open() {
                p.collect();
            }
        });
        many("temperature", || { let _ = nvidia_luid().and_then(gpu_temperature); });
    }

    #[test]
    fn a_name_ends_at_its_first_zero() {
        let name = |t: &str| first_string(&t.encode_utf16().collect::<Vec<u16>>());
        assert_eq!(name("Some App\0\08\u{18}\u{1}FileVer").as_deref(), Some("Some App"));
        assert_eq!((name("Other").as_deref(), name("\0x"), name("")), (Some("Other"), None, None));
    }
}
