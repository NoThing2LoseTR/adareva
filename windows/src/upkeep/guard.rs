use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::ShutdownBlockReasonCreate;
use windows::Win32::System::Threading::{GetCurrentThreadId, SetProcessShutdownParameters};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, LoadIconW, MSG, PostThreadMessageW, RegisterClassExW, SetWindowLongPtrW,
    WINDOW_EX_STYLE, WM_QUERYENDSESSION, WM_QUIT, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::i18n::tr;
use crate::log;

const CLASS: PCWSTR = w!("AdarevaUpkeepGuard");
const FIRST: u32 = 0x3FF;

pub struct Guard {
    thread: Option<(u32, JoinHandle<()>)>,
}

impl Guard {
    pub fn new(working: fn() -> bool) -> Guard {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("upkeep-guard".into()).spawn(move || {
            let hwnd = window(working).inspect_err(|e| log::debug(&format!("upkeep guard: {e}")));
            let _ = tx.send(unsafe { GetCurrentThreadId() });
            let Ok(hwnd) = hwnd else { return };
            let mut msg = MSG::default();
            unsafe {
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    DispatchMessageW(&msg);
                }
                let _ = DestroyWindow(hwnd);
            }
        });
        Guard { thread: thread.ok().and_then(|t| Some((rx.recv().ok()?, t))) }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some((id, thread)) = self.thread.take() {
            let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
            let _ = thread.join();
        }
    }
}

fn window(working: fn() -> bool) -> Result<HWND> {
    unsafe {
        SetProcessShutdownParameters(FIRST, 0)?;
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(tr("Adareva Maintenance")), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, working as usize as isize);
        if let Err(e) = ShutdownBlockReasonCreate(hwnd, &HSTRING::from(tr("A maintenance is running. With Cancel it goes on; you can restart when it is done."))) {
            log::debug(&format!("upkeep guard's reason: {e}"));
        }
        Ok(hwnd)
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_QUERYENDSESSION {
        let f = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
        let working = f != 0 && unsafe { std::mem::transmute::<isize, fn() -> bool>(f) }();
        return LRESULT(!working as isize);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, SendMessageW};

    #[test]
    fn windows_is_told_no_only_while_it_works() {
        const NONE: u32 = 0;
        let asked = || unsafe { SendMessageW(FindWindowW(CLASS, None).unwrap(), WM_QUERYENDSESSION, None, None).0 };
        let guard = Guard::new(|| true);
        assert!(guard.thread.is_some());
        assert_eq!(asked(), 0);
        let there = unsafe { FindWindowW(CLASS, w!("Adareva Maintenance")) }.unwrap();
        assert_ne!(unsafe { GetWindowThreadProcessId(there, None) }, NONE, "it stays, whatever was asked");
        drop(guard);
        assert!(unsafe { FindWindowW(CLASS, None) }.is_err(), "it goes with the maintenance");
        let _guard = Guard::new(|| false);
        assert_eq!(asked(), 1);
    }
}
