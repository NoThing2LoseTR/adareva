use std::collections::{HashMap, HashSet};
use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, UNICODE_STRING};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass, GetProcessInformation, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    ProcessPowerThrottling, REALTIME_PRIORITY_CLASS, SetPriorityClass, SetProcessInformation,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsHungAppWindow};

use super::apps::{Role, role_of};
use super::calc::ProcId;
use super::endtask::open_same;
use crate::taskbar::winwatch;

#[derive(Default)]
pub struct Windows {
    whose: HashMap<(isize, u32), u32>,
}

impl Windows {
    pub fn look(&mut self) -> (HashSet<u32>, HashSet<u32>) {
        let (mut open, mut hung) = (HashSet::new(), HashSet::new());
        let mut whose = HashMap::new();
        for h in winwatch::task_handles() {
            let hwnd = HWND(h as *mut _);
            let mut made_by = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut made_by)) };
            let pid = self.whose.get(&(h, made_by)).copied().unwrap_or_else(|| winwatch::process_of(hwnd).0);
            whose.insert((h, made_by), pid);
            open.insert(pid);
            if unsafe { IsHungAppWindow(hwnd) }.as_bool() {
                hung.insert(pid);
            }
        }
        self.whose = whose;
        (open, hung)
    }
}

#[derive(Default)]
pub struct Roles(HashMap<ProcId, Option<Role>>);

impl Roles {
    pub fn of(&mut self, id: ProcId) -> Option<Role> {
        *self.0.entry(id).or_insert_with(|| command_line(id.pid).as_deref().and_then(role_of))
    }

    pub fn retain(&mut self, alive: &HashSet<ProcId>) {
        self.0.retain(|id, _| alive.contains(id));
    }
}

fn command_line(pid: u32) -> Option<String> {
    const COMMAND_LINE: i32 = 60;
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(process: HANDLE, class: i32, to: *mut c_void, size: u32, needed: *mut u32) -> i32;
    }
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut needed = 0u32;
    let mut buf: Vec<u64> = Vec::new();
    let done = unsafe {
        NtQueryInformationProcess(h, COMMAND_LINE, std::ptr::null_mut(), 0, &mut needed);
        if needed as usize >= size_of::<UNICODE_STRING>() && needed < 128 * 1024 {
            buf = vec![0; (needed as usize).div_ceil(8)];
            NtQueryInformationProcess(h, COMMAND_LINE, buf.as_mut_ptr().cast(), needed, &mut needed) >= 0
        } else {
            false
        }
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    if !done {
        return None;
    }
    let bytes = buf.len() * 8;
    let s = unsafe { &*buf.as_ptr().cast::<UNICODE_STRING>() };
    let from = (s.Buffer.0 as usize).checked_sub(buf.as_ptr() as usize)?;
    let len = s.Length as usize;
    if from + len > bytes || !from.is_multiple_of(2) {
        return None;
    }
    Some(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s.Buffer.0, len / 2) }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Low,
    Normal,
    High,
}

impl Priority {
    pub const ALL: [Priority; 3] = [Priority::Low, Priority::Normal, Priority::High];

    fn of(class: u32) -> Option<Priority> {
        Some(match class {
            0 => return None,
            c if c == IDLE_PRIORITY_CLASS.0 || c == BELOW_NORMAL_PRIORITY_CLASS.0 => Priority::Low,
            c if c == HIGH_PRIORITY_CLASS.0 || c == ABOVE_NORMAL_PRIORITY_CLASS.0 || c == REALTIME_PRIORITY_CLASS.0 => Priority::High,
            _ => Priority::Normal,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Set {
    pub priority: Option<Priority>,
    pub saving: Option<bool>,
}

pub fn set_of(procs: &[ProcId]) -> Set {
    let Some(h) = procs.iter().find_map(|id| open_same(*id, PROCESS_QUERY_LIMITED_INFORMATION)) else { return Set::default() };
    let mut state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
    let slow = unsafe { GetProcessInformation(h, ProcessPowerThrottling, (&raw mut state).cast(), size_of_val(&state) as u32) }.is_ok();
    let class = unsafe { GetPriorityClass(h) };
    let saving = if slow { state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0 } else { class == IDLE_PRIORITY_CLASS.0 };
    let set = Set { priority: Priority::of(class), saving: (class != 0).then_some(saving) };
    unsafe {
        let _ = CloseHandle(h);
    }
    set
}

fn change(procs: &[ProcId], change: impl Fn(HANDLE) -> bool) -> usize {
    procs
        .iter()
        .filter_map(|id| open_same(*id, PROCESS_SET_INFORMATION))
        .filter(|h| {
            let done = change(*h);
            unsafe {
                let _ = CloseHandle(*h);
            }
            done
        })
        .count()
}

pub fn set_priority(procs: &[ProcId], to: Priority) -> bool {
    let class = match to {
        Priority::Low => BELOW_NORMAL_PRIORITY_CLASS,
        Priority::Normal => NORMAL_PRIORITY_CLASS,
        Priority::High => HIGH_PRIORITY_CLASS,
    };
    change(procs, |h| unsafe { SetPriorityClass(h, class) }.is_ok()) > 0
}

pub fn set_saving(procs: &[ProcId], on: bool) -> bool {
    let mask = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
    let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: mask, StateMask: mask };
    let class = if on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
    change(procs, |h| unsafe { SetProcessInformation(h, ProcessPowerThrottling, (&raw const state).cast(), size_of_val(&state) as u32).is_ok() && SetPriorityClass(h, class).is_ok() }) > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskmgr::endtask::proc_id;
    use std::os::windows::process::CommandExt;

    struct Waiting(std::process::Child);

    impl Drop for Waiting {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn waiting(arg: &str) -> Waiting {
        let exe = std::env::current_exe().unwrap();
        let args = ["taskmgr::look::tests::only_waits", "--exact", "--ignored", "--nocapture", "--", arg];
        Waiting(std::process::Command::new(exe).args(args).creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap())
    }

    #[test]
    #[ignore = "the other tests start it"]
    fn only_waits() {
        std::thread::sleep(std::time::Duration::from_secs(20));
    }

    #[test]
    fn an_apps_priority_can_be_changed_and_changed_back() {
        let child = waiting("x");
        let procs = [proc_id(child.0.id()).unwrap()];
        assert_eq!(set_of(&procs).priority, Some(Priority::Normal));
        for to in [Priority::High, Priority::Low, Priority::Normal] {
            assert!(set_priority(&procs, to));
            assert_eq!(set_of(&procs).priority, Some(to));
        }
        let other = [ProcId { create_time: 1, ..procs[0] }];
        assert!(!set_priority(&other, Priority::High) && !set_saving(&other, true));
        assert_eq!((set_of(&procs).priority, set_of(&other)), (Some(Priority::Normal), Set::default()));
    }

    #[test]
    fn efficiency_mode_goes_on_and_off_again() {
        let child = waiting("x");
        let procs = [proc_id(child.0.id()).unwrap()];
        assert!(set_saving(&procs, true));
        assert_eq!(set_of(&procs), Set { priority: Some(Priority::Low), saving: Some(true) });
        assert!(set_saving(&procs, false));
        assert_eq!(set_of(&procs), Set { priority: Some(Priority::Normal), saving: Some(false) });
    }

    #[test]
    fn a_process_says_what_it_was_started_with() {
        let child = waiting("--type=gpu-process");
        assert!(command_line(child.0.id()).unwrap().contains("--type=gpu-process"));
        let id = proc_id(child.0.id()).unwrap();
        let mut roles = Roles::default();
        assert_eq!(roles.of(id), Some(Role::Graphics));
        roles.retain(&HashSet::new());
        assert!(roles.0.is_empty());
        assert!(command_line(0).is_none());
    }
}
