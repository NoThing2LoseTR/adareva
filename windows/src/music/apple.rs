use super::who;
use crate::log;
use crate::taskmgr::sys::exe_path;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationInvokePattern, IUIAutomationRangeValuePattern, TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_InvokePatternId,
    UIA_RangeValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
use windows::core::{BOOL, BSTR, Interface, Result};

const LINE: [&str; 2] = ["LCDScrubber", "Scrubber"];
const BACK: [&str; 1] = ["TransportControl_SkipBack"];
const PATIENCE: u32 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Seek(f32),
    Back,
}

pub fn is(app_id: &str) -> bool {
    app_id.get(..23).is_some_and(|s| s.eq_ignore_ascii_case("AppleInc.AppleMusicWin_"))
}

pub fn act(app_id: &str, what: Do, missed: impl FnOnce() + Send + 'static) {
    let id = app_id.to_string();
    let spawned = std::thread::Builder::new().name("music-apple".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        match in_its_windows(&windows_of(&id), what) {
            Ok(true) => return,
            Ok(false) => log::debug(&format!("Apple Music shows nothing for {what:?}")),
            Err(e) => log::debug(&format!("Apple Music, {what:?}: {e}")),
        }
        missed();
    });
    if let Err(e) = spawned {
        log::debug(&format!("Apple Music: {e}"));
    }
}

fn windows_of(id: &str) -> Vec<HWND> {
    struct Walk<'a> {
        id: &'a str,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> BOOL {
        let walk = unsafe { &mut *(l.0 as *mut Walk) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() && exe_path(pid).is_some_and(|exe| who::of_package(walk.id, &exe)) {
            walk.found.push(hwnd);
        }
        BOOL(1)
    }
    let mut walk = Walk { id, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut walk as *mut Walk as isize));
    }
    walk.found
}

fn in_its_windows(windows: &[HWND], what: Do) -> Result<bool> {
    if windows.is_empty() {
        return Ok(false);
    }
    let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
    if let Ok(u) = uia.cast::<IUIAutomation2>() {
        unsafe {
            let _ = u.SetConnectionTimeout(PATIENCE);
            let _ = u.SetTransactionTimeout(PATIENCE);
        }
    }
    let mut last = Ok(false);
    for w in windows {
        let Ok(window) = (unsafe { uia.ElementFromHandle(*w) }) else { continue };
        let names: &[&str] = match what {
            Do::Seek(_) => &LINE,
            Do::Back => &BACK,
        };
        for name in names {
            let Some(control) = named(&uia, &window, name) else { continue };
            match using(&control, what) {
                Ok(()) => return Ok(true),
                Err(e) => last = Err(e),
            }
        }
    }
    last
}

fn named(uia: &IUIAutomation, window: &IUIAutomationElement, name: &str) -> Option<IUIAutomationElement> {
    unsafe {
        let is = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from(name))).ok()?;
        window.FindFirst(TreeScope_Descendants, &is).ok()
    }
}

fn using(control: &IUIAutomationElement, what: Do) -> Result<()> {
    unsafe {
        match what {
            Do::Seek(part) => {
                let line: IUIAutomationRangeValuePattern = control.GetCurrentPatternAs(UIA_RangeValuePatternId)?;
                line.SetValue(at(line.CurrentMinimum()?, line.CurrentMaximum()?, part))
            }
            Do::Back => control.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke(),
        }
    }
}

fn at(least: f64, most: f64, part: f32) -> f64 {
    least + (most - least).max(0.0) * f64::from(part.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_apple_musics_own_window_is_used() {
        assert!(is("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App") && is("appleinc.applemusicwin_nzyj5cx40ttqa!App"));
        for other in ["", "Spotify.exe", "AppleInc.iTunes_nzyj5cx40ttqa!iTunes", "AppleInc.AppleTVWin_nzyj5cx40ttqa!App", "müzikçalarçoközelbiradı"] {
            assert!(!is(other), "{other}");
        }
    }

    #[test]
    fn the_place_is_counted_the_way_its_line_counts() {
        assert_eq!([at(0.0, 1.0, 0.25), at(0.0, 240.0, 0.25), at(10.0, 20.0, 0.5)], [0.25, 60.0, 15.0]);
        assert_eq!([at(0.0, 240.0, 1.5), at(0.0, 240.0, -1.0), at(0.0, 0.0, 0.5)], [240.0, 0.0, 0.0]);
    }

    #[test]
    fn without_its_window_it_says_so_and_nothing_else_is_touched() {
        let (tx, rx) = std::sync::mpsc::channel();
        act("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", Do::Seek(0.5), move || tx.send(()).unwrap());
        assert!(rx.recv_timeout(std::time::Duration::from_secs(10)).is_ok());
    }
}
