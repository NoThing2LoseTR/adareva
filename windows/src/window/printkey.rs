use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SNAPSHOT};
use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_UP, PostMessageW, WM_HOTKEY};

use super::keyhook::KeyHook;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static JOB: AtomicUsize = AtomicUsize::new(0);
static HELD: AtomicBool = AtomicBool::new(false);

pub struct PrintKey {
    _hook: KeyHook,
}

impl PrintKey {
    pub fn start(target: HWND, job: usize) -> Result<PrintKey, String> {
        TARGET.store(target.0 as isize, Ordering::Relaxed);
        JOB.store(job, Ordering::Relaxed);
        HELD.store(false, Ordering::Relaxed);
        Ok(PrintKey { _hook: KeyHook::start("print-key", hook_proc)? })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Turn {
    Pass,
    Take,
    Keep,
}

fn turn(up: bool, held: bool, modified: bool) -> Turn {
    match (up, held) {
        (_, true) => Turn::Keep,
        (false, false) if !modified => Turn::Take,
        _ => Turn::Pass,
    }
}

fn modified() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0)
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if k.vkCode == u32::from(VK_SNAPSHOT.0) {
            let up = k.flags.0 & LLKHF_UP.0 != 0;
            match turn(up, HELD.load(Ordering::Relaxed), modified()) {
                Turn::Pass => {}
                Turn::Take => {
                    HELD.store(true, Ordering::Relaxed);
                    unsafe {
                        let to = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
                        let _ = PostMessageW(Some(to), WM_HOTKEY, WPARAM(JOB.load(Ordering::Relaxed)), LPARAM(0));
                    }
                    return LRESULT(1);
                }
                Turn::Keep => {
                    HELD.store(!up, Ordering::Relaxed);
                    return LRESULT(1);
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_print_screen_by_itself_is_taken_and_once_a_press() {
        assert_eq!(turn(false, false, false), Turn::Take);
        assert_eq!(turn(false, true, false), Turn::Keep);
        assert_eq!(turn(true, true, false), Turn::Keep);
        assert_eq!(turn(true, true, true), Turn::Keep);
        assert_eq!(turn(false, false, true), Turn::Pass);
        assert_eq!(turn(true, false, false), Turn::Pass);
    }

    #[test]
    fn the_hook_starts_and_ends() {
        let key = PrintKey::start(HWND::default(), 2).unwrap();
        drop(key);
        assert!(PrintKey::start(HWND::default(), 2).is_ok());
    }
}
