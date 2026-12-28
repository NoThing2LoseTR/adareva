use std::collections::BTreeMap;
use std::path::Path;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Graphics::Dxgi::{DXGI_MEMORY_SEGMENT_GROUP, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{MEM_COMMIT, MEM_IMAGE, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetCurrentProcessId, GetGuiResources, GetProcessHandleCount};
use windows::core::{Interface, s, w};

use crate::taskmgr::sys::ProcReader;

const MB: f64 = 1_048_576.0;
const BIG: usize = 1 << 20;
const SIZES: usize = 14;

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub memory: u64,
    pub work: f32,
    worked: u64,
    at: std::time::Instant,
}

impl Look {
    #[cfg(test)]
    pub fn pretend(mb: u64, work: f32) -> Look {
        Look { memory: mb << 20, work, worked: 0, at: std::time::Instant::now() }
    }

    pub fn since(&self, before: &Look) -> Option<f32> {
        let seconds = self.at.checked_duration_since(before.at)?.as_secs_f64();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        (seconds > 0.5).then(|| part(self.worked.saturating_sub(before.worked), seconds, cores))
    }
}

pub fn look() -> Option<Look> {
    let me = unsafe { GetCurrentProcessId() };
    let all = ProcReader::default().read();
    let mine = all.iter().find(|p| p.id.pid == me)?;
    let ours = || all.iter().filter(|p| p.image.eq_ignore_ascii_case(&mine.image));
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let now = unsafe { GetSystemTimeAsFileTime() };
    let now = u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime);
    let up = now.saturating_sub(mine.id.create_time) as f64 / 1e7;
    let worked = ours().map(|p| p.cpu_100ns).sum();
    Some(Look { memory: ours().map(|p| p.private_ws).sum(), work: part(worked, up, cores), worked, at: std::time::Instant::now() })
}

fn part(worked: u64, seconds: f64, cores: f64) -> f32 {
    if seconds <= 0.0 { 0.0 } else { (worked as f64 / 1e7 / seconds / cores * 100.0).clamp(0.0, 100.0) as f32 }
}

pub fn memory() -> (usize, usize, usize) {
    #[repr(C)]
    #[derive(Default)]
    struct Counters([u32; 2], [usize; 9]);
    #[repr(C)]
    #[derive(Default)]
    struct Summary(u32, usize, usize, usize, usize);
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(p: isize, c: *mut Counters, n: u32) -> i32;
        fn GetProcessHeaps(n: u32, h: *mut isize) -> u32;
    }
    let summary: Option<unsafe extern "system" fn(isize, u32, *mut Summary) -> i32> = unsafe {
        let of = |dll, name| GetModuleHandleW(dll).ok().and_then(|m| GetProcAddress(m, name));
        of(w!("kernel32.dll"), s!("HeapSummary")).filter(|_| of(w!("ntdll.dll"), s!("wine_get_version")).is_none()).map(|f| std::mem::transmute(f))
    };
    let (mut c, mut heaps) = (Counters::default(), [0isize; 64]);
    c.0[0] = size_of::<Counters>() as u32;
    let (mut used, mut held) = (0, 0);
    unsafe {
        K32GetProcessMemoryInfo(-1, &mut c, size_of::<Counters>() as u32);
        let n = GetProcessHeaps(64, heaps.as_mut_ptr()).min(64);
        for h in &heaps[..n as usize] {
            let Some(summary) = summary else { break };
            let mut s = Summary(size_of::<Summary>() as u32, 0, 0, 0, 0);
            summary(*h, 0, &mut s);
            used += s.1;
            held += s.2;
        }
    }
    (c.1[8], used, held)
}

fn blocks() -> (Vec<usize>, usize) {
    let (mut own, mut files) = (BTreeMap::<usize, usize>::new(), 0);
    let mut at = 0usize;
    let mut m = MEMORY_BASIC_INFORMATION::default();
    while unsafe { VirtualQuery(Some(at as *const _), &mut m, size_of_val(&m)) } != 0 {
        if m.State == MEM_COMMIT && m.Type == MEM_PRIVATE {
            *own.entry(m.AllocationBase as usize).or_default() += m.RegionSize;
        } else if m.State == MEM_COMMIT && m.Type == MEM_IMAGE {
            files += m.RegionSize;
        }
        let next = m.BaseAddress as usize + m.RegionSize;
        if next <= at {
            break;
        }
        at = next;
    }
    (own.into_values().collect(), files)
}

fn sizes(blocks: &[usize]) -> String {
    let mut by_size: BTreeMap<usize, usize> = BTreeMap::new();
    for b in blocks.iter().filter(|b| **b >= BIG) {
        *by_size.entry((*b as f64 / MB * 10.0).round() as usize).or_default() += 1;
    }
    let mut all: Vec<(usize, usize)> = by_size.into_iter().collect();
    all.sort_by_key(|(size, n)| std::cmp::Reverse(size * n));
    let small: usize = blocks.iter().filter(|b| **b < BIG).sum();
    let mut out: Vec<String> = all.iter().take(SIZES).map(|(size, n)| format!("{n} × {:.1}", *size as f64 / 10.0)).collect();
    if all.len() > SIZES {
        out.push(format!("… ({} more sizes)", all.len() - SIZES));
    }
    out.push(format!("small ones {:.1}", small as f64 / MB));
    out.join(", ")
}

fn on_the_card() -> Option<(f64, f64)> {
    let card: IDXGIAdapter3 = crate::render::gpu::adapter().ok()?.cast().ok()?;
    let used = |group: DXGI_MEMORY_SEGMENT_GROUP| {
        let mut i = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        unsafe { card.QueryVideoMemoryInfo(0, group, &mut i) }.ok()?;
        Some(i.CurrentUsage as f64 / MB)
    };
    Some((used(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?, used(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?))
}

fn guests() -> Vec<String> {
    let mut out = Vec::new();
    let windows = std::env::var("SystemRoot").unwrap_or_default().to_lowercase();
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().to_lowercase())).unwrap_or_default();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0) else { return out };
        let mut m = MODULEENTRY32W { dwSize: size_of::<MODULEENTRY32W>() as u32, ..Default::default() };
        let mut more = Module32FirstW(all, &mut m).is_ok();
        while more {
            let end = m.szExePath.iter().position(|c| *c == 0).unwrap_or(m.szExePath.len());
            let path = String::from_utf16_lossy(&m.szExePath[..end]);
            if is_guest(&path, &windows, &here) {
                out.push(path.rsplit('\\').next().unwrap_or_default().to_string());
            }
            more = Module32NextW(all, &mut m).is_ok();
        }
        let _ = CloseHandle(all);
    }
    out.sort_by_key(|n| n.to_lowercase());
    out
}

fn is_guest(path: &str, windows: &str, here: &str) -> bool {
    let path = path.to_lowercase();
    let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let in_windows = !windows.is_empty() && path.starts_with(windows);
    let card = path.contains(r"\driverstore\") || ["nv", "amd", "ati", "igd", "igc"].iter().any(|b| name.starts_with(b));
    if in_windows { card } else { here.is_empty() || !path.starts_with(here) }
}

pub fn records() -> String {
    let (private, used, held) = memory();
    let (own, files) = blocks();
    let mb = |b: usize| b as f64 / MB;
    let (mut handles, me) = (0u32, unsafe { GetCurrentProcess() });
    let (gdi, user) = unsafe {
        let _ = GetProcessHandleCount(me, &mut handles);
        (GetGuiResources(me, GR_GDIOBJECTS), GetGuiResources(me, GR_USEROBJECTS))
    };
    let (memory, work) = look().map_or((0.0, 0.0), |l| (l.memory as f64 / MB, l.work));
    let mut out = vec![format!("memory {memory:.0} MB (as in Task Manager), processor {work:.2} % on average since the start")];
    out.push(format!("private {:.0} MB, heaps {:.0} of {:.0} MB, files {:.0} MB", mb(private), mb(used), mb(held), mb(files)));
    out.push(format!("blocks (MB): {}", sizes(&own)));
    if let Some((card, pc)) = on_the_card() {
        out.push(format!("graphics card's memory {card:.0} MB, the PC's for it {pc:.0} MB"));
    }
    out.push(format!("handles {handles}, GDI {gdi}, windows {user}"));
    let guests = guests();
    if !guests.is_empty() {
        out.push(format!("loaded into it: {}", guests.join(", ")));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_is_a_part_of_all_cores() {
        assert!((part(10_000_000, 10.0, 10.0) - 1.0).abs() < 1e-4);
        assert_eq!(part(10_000_000, 0.0, 10.0), 0.0);
        assert_eq!(part(u64::MAX, 1.0, 1.0), 100.0);
    }

    #[test]
    fn the_biggest_blocks_come_first() {
        const FRAME: usize = 3840 * 2160 * 4;
        assert_eq!(sizes(&[FRAME, 4096, FRAME, BIG, 4096 * 255]), "2 × 31.6, 1 × 1.0, small ones 1.0");
        let many: Vec<usize> = (1..=20).map(|i| i * BIG).collect();
        assert!(sizes(&many).starts_with("1 × 20.0, 1 × 19.0") && sizes(&many).contains("(6 more sizes)"));
    }

    #[test]
    fn the_drivers_parts_and_other_programs_are_told_of() {
        let guest = |p: &str| is_guest(p, r"c:\windows", r"c:\users\ada\appdata\local\programs\adareva");
        assert!(guest(r"C:\Windows\System32\DriverStore\FileRepository\nv_dispi.inf_amd64_1\nvwgf2umx.dll"));
        assert!(guest(r"C:\Windows\System32\nvspcap64.dll") && guest(r"C:\Program Files (x86)\RivaTuner Statistics Server\RTSSHooks64.dll"));
        assert!(!guest(r"C:\Windows\System32\d3d11.dll") && !guest(r"C:\Users\Ada\AppData\Local\Programs\Adareva\adareva.exe"));
    }

    #[test]
    fn it_finds_itself() {
        let (_, used, held) = memory();
        assert!(used <= held);
        let picture = std::hint::black_box(vec![1u8; 3840 * 2160 * 4]);
        let (own, files) = blocks();
        assert!(own.iter().any(|b| (picture.len()..picture.len() + BIG).contains(b)) && files > 0, "{} {files}", sizes(&own));
        let all = records();
        assert!(all.contains("blocks (MB): ") && all.contains("1 × 31."), "{all}");
    }
}
