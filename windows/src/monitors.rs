use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

use crate::config::FollowMode;
use crate::i18n::{tr, trf};
use crate::layout::RectI;

pub fn enumerate() -> Vec<MonitorInfo> {
    unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
        list.push(h);
        BOOL(1)
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut _ as isize));
    }
    handles.into_iter().filter_map(info_for).collect()
}

pub fn work_area(screen: RectI) -> Option<RectI> {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect};
    let r = RECT { left: screen.left, top: screen.top, right: screen.right, bottom: screen.bottom };
    unsafe {
        let h = MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
        if h.is_invalid() {
            return None;
        }
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(h, &mut mi).as_bool() {
            return None;
        }
        let w = mi.rcWork;
        Some(RectI { left: w.left, top: w.top, right: w.right, bottom: w.bottom })
    }
}

pub fn info_for(h: HMONITOR) -> Option<MonitorInfo> {
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(h, &mut mi as *mut _ as *mut _).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = mi.monitorInfo.rcMonitor;
        let name_len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
        Some(MonitorInfo {
            id: String::from_utf16_lossy(&mi.szDevice[..name_len]),
            rect: RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
            scale: dx as f32 / 96.0,
            primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    pub id: String,
    pub rect: RectI,
    pub scale: f32,
    pub primary: bool,
}

impl MonitorInfo {
    pub fn place(&self) -> (bool, i32, i32) {
        (!self.primary, self.rect.left, self.rect.top)
    }
}

pub fn in_place() -> Vec<MonitorInfo> {
    let mut all = enumerate();
    all.sort_by_key(MonitorInfo::place);
    all
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenName {
    BuiltIn,
    Main,
    Other,
    Number(usize),
}

impl ScreenName {
    pub fn of(at: usize, main: bool, count: usize) -> ScreenName {
        match count {
            _ if main => ScreenName::Main,
            2 => ScreenName::Other,
            _ => ScreenName::Number(at + 1),
        }
    }

    pub fn text(self) -> String {
        match self {
            ScreenName::BuiltIn => tr("Built-in screen").into(),
            ScreenName::Main => tr("Main screen").into(),
            ScreenName::Other => tr("Other screen").into(),
            ScreenName::Number(n) => trf("Screen {}", &[&n]),
        }
    }
}

pub fn pick_monitor<'a>(
    mode: FollowMode,
    fixed: Option<&str>,
    cursor_monitor: Option<&str>,
    monitors: &'a [MonitorInfo],
) -> Option<&'a MonitorInfo> {
    let by_id = |id: Option<&str>| id.and_then(|id| monitors.iter().find(|m| m.id == id));
    let preferred = match mode {
        FollowMode::All | FollowMode::Follow => by_id(cursor_monitor),
        FollowMode::Fixed => by_id(fixed),
        FollowMode::Primary => None,
    };
    preferred
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filled {
    pub id: String,
    pub full: bool,
    pub video: bool,
}

pub fn beside_video<'a>(picked: &'a MonitorInfo, monitors: &'a [MonitorInfo], filled: &[Filled]) -> (&'a MonitorInfo, bool) {
    let state = |m: &MonitorInfo| filled.iter().find(|f| f.id == m.id);
    if !state(picked).is_some_and(|f| f.video) {
        return (picked, false);
    }
    let free = |m: &&MonitorInfo| m.id != picked.id && !state(m).is_some_and(|f| f.full);
    match monitors.iter().filter(free).find(|m| m.primary).or_else(|| monitors.iter().find(free)) {
        Some(m) => (m, true),
        None => (picked, false),
    }
}

const NEVER_FULLSCREEN: [&str; 6] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "CEF-OSC-WIDGET",
];

pub fn is_desktop(class_name: &str) -> bool {
    matches!(class_name, "Progman" | "WorkerW")
}

pub fn is_fullscreen(window: RectI, monitor: RectI, class_name: &str) -> bool {
    if NEVER_FULLSCREEN.contains(&class_name) {
        return false;
    }
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

pub fn fills_its_screen(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut r = RECT::default();
    let monitor = unsafe {
        if GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
        info_for(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))
    };
    let window = RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    monitor.is_some_and(|m| is_fullscreen(window, m.rect, &crate::taskbar::winwatch::class_of(hwnd)))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Front {
    Desktop,
    Window { class: String, fills: bool },
}

pub fn front() -> Front {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetForegroundWindow, GetWindowLongW, WS_EX_LAYERED, WS_EX_TRANSPARENT};
    use crate::taskbar::winwatch::class_of;
    let (hwnd, more) = unsafe {
        let hwnd = GetForegroundWindow();
        (hwnd, GetWindowLongW(hwnd, GWL_EXSTYLE) as u32)
    };
    let class = class_of(hwnd);
    if hwnd.is_invalid() || is_desktop(&class) || of_the_shell(hwnd) {
        return Front::Desktop;
    }
    let through = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
    Front::Window { fills: class != PICKER && more & through != through && fills_its_screen(hwnd), class }
}

const PICKER: &str = "AdarevaPicker";

fn of_the_shell(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    let process = |of| {
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(of, Some(&mut id)) };
        id
    };
    let shell = process(unsafe { GetShellWindow() });
    shell != 0 && shell == process(hwnd) && !crate::taskbar::tasks::counts_as_task(&crate::taskbar::winwatch::facts(hwnd))
}

pub fn game_holds_screen() -> bool {
    use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

pub fn cursor_monitor() -> Option<MonitorInfo> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        info_for(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FollowMode;
    use crate::layout::RectI;

    #[test]
    fn the_picture_an_area_is_marked_on_is_known() {
        assert_eq!(unsafe { crate::tools::picker::CLASS.to_string() }.unwrap(), PICKER);
    }

    fn mons() -> Vec<MonitorInfo> {
        vec![
            MonitorInfo { id: r"\.\DISPLAY1".into(), rect: RectI { left: 0, top: 0, right: 1920, bottom: 1080 }, scale: 1.0, primary: true },
            MonitorInfo { id: r"\.\DISPLAY2".into(), rect: RectI { left: 1920, top: 0, right: 4480, bottom: 1440 }, scale: 1.25, primary: false },
        ]
    }

    #[test]
    fn what_is_in_front_counts_only_when_it_is_a_program_over_the_whole_screen() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        let of = |more: WINDOW_EX_STYLE, w: i32, h: i32| -> Front {
            unsafe {
                let hwnd: HWND = CreateWindowExW(more, w!("Static"), w!(""), WS_POPUP | WS_VISIBLE, 0, 0, w, h, None, None, None, None).unwrap();
                let _ = SetLayeredWindowAttributes(hwnd, Default::default(), 255, LWA_ALPHA);
                let _ = SetForegroundWindow(hwnd);
                let now = front();
                let _ = DestroyWindow(hwnd);
                now
            }
        };
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let window = |fills| Front::Window { class: "Static".into(), fills };
        assert_eq!(of(Default::default(), w, h), window(true));
        assert_eq!(of(Default::default(), w / 2, h / 2), window(false));
        assert_eq!(of(WS_EX_LAYERED | WS_EX_TRANSPARENT, w, h), window(false), "what clicks go through is only drawn over the screen");
        assert_eq!(front(), Front::Desktop, "nothing is open any more");
    }

    #[test]
    fn the_main_screen_and_the_other_go_by_name_and_more_by_number() {
        let names = |count: usize| (0..count).map(|i| ScreenName::of(i, i == 0, count)).collect::<Vec<_>>();
        assert_eq!(names(1), [ScreenName::Main]);
        assert_eq!(names(2), [ScreenName::Main, ScreenName::Other]);
        assert_eq!(names(3), [ScreenName::Main, ScreenName::Number(2), ScreenName::Number(3)]);
        let side = MonitorInfo { id: r"\\.\DISPLAY1".into(), rect: RectI { left: -1080, top: 0, right: 0, bottom: 1920 }, scale: 1.0, primary: false };
        let main = MonitorInfo { id: r"\\.\DISPLAY2".into(), rect: RectI { left: 0, top: 0, right: 3840, bottom: 2160 }, scale: 1.5, primary: true };
        let mut list = [side.clone(), main.clone()];
        list.sort_by_key(MonitorInfo::place);
        assert_eq!(list, [main, side]);
    }

    fn filled(id: &str, full: bool, video: bool) -> Filled {
        Filled { id: id.into(), full, video }
    }

    #[test]
    fn beside_a_fullscreen_film_the_island_goes_to_the_other_screen() {
        let m = mons();
        let (one, two) = (&m[0], &m[1]);
        assert_eq!(beside_video(two, &m, &[]), (two, false));
        assert_eq!(beside_video(two, &m, &[filled(&two.id, true, true)]), (one, true));
        assert_eq!(beside_video(one, &m, &[filled(&one.id, true, true), filled(&two.id, false, false)]), (two, true));
        assert_eq!(beside_video(one, &m, &[filled(&one.id, true, false)]), (one, false));
        assert_eq!(beside_video(one, &m, &[filled(&one.id, true, true), filled(&two.id, true, false)]), (one, false));
        assert_eq!(beside_video(one, &m, &[filled(&two.id, true, true)]), (one, false));
    }

    #[test]
    fn beside_a_film_the_main_screen_comes_first() {
        let mut m = mons();
        m.push(MonitorInfo { id: r"\.\DISPLAY3".into(), rect: RectI { left: -1080, top: 0, right: 0, bottom: 1920 }, scale: 1.0, primary: false });
        let (one, two, three) = (&m[0], &m[1], &m[2]);
        assert_eq!(beside_video(three, &m, &[filled(&three.id, true, true)]).0, one);
        assert_eq!(beside_video(three, &m, &[filled(&three.id, true, true), filled(&one.id, true, false)]).0, two);
    }

    #[test]
    fn pick_monitor_falls_back_to_primary_when_fixed_missing() {
        let m = mons();
        let p = pick_monitor(FollowMode::Fixed, Some(r"\.\DISPLAY9"), None, &m).unwrap();
        assert_eq!(p.id, r"\.\DISPLAY1");
    }

    #[test]
    fn pick_monitor_fixed_uses_named_monitor() {
        let m = mons();
        assert_eq!(pick_monitor(FollowMode::Fixed, Some(r"\.\DISPLAY2"), None, &m).unwrap().id, r"\.\DISPLAY2");
    }

    #[test]
    fn pick_monitor_follow_uses_cursor_monitor() {
        let m = mons();
        assert_eq!(pick_monitor(FollowMode::Follow, None, Some(r"\.\DISPLAY2"), &m).unwrap().id, r"\.\DISPLAY2");
    }

    #[test]
    fn pick_monitor_primary_ignores_cursor() {
        let m = mons();
        assert_eq!(pick_monitor(FollowMode::Primary, None, Some(r"\.\DISPLAY2"), &m).unwrap().id, r"\.\DISPLAY1");
    }

    #[test]
    fn on_every_screen_it_is_the_one_under_the_pointer_that_opens() {
        let m = mons();
        assert_eq!(pick_monitor(FollowMode::All, None, Some(r"\.\DISPLAY2"), &m).unwrap().id, r"\.\DISPLAY2");
        assert_eq!(pick_monitor(FollowMode::All, None, Some(r"\.\DISPLAY1"), &m).unwrap().id, r"\.\DISPLAY1");
        assert_eq!(pick_monitor(FollowMode::All, None, None, &m).unwrap().id, r"\.\DISPLAY1", "the main one until it is known");
    }

    #[test]
    fn pick_monitor_without_primary_uses_first() {
        let mut m = mons();
        m[0].primary = false;
        assert_eq!(pick_monitor(FollowMode::Primary, None, None, &m).unwrap().id, r"\.\DISPLAY1");
    }

    #[test]
    fn pick_monitor_empty_is_none() {
        assert!(pick_monitor(FollowMode::Follow, None, Some("x"), &[]).is_none());
    }

    #[test]
    fn fullscreen_requires_full_cover_and_ignores_desktop() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert!(is_fullscreen(m, m, "Chrome_WidgetWin_1"));
        assert!(!is_fullscreen(m, m, "WorkerW"));
        assert!(!is_fullscreen(m, m, "Progman"));
        assert!(!is_fullscreen(RectI { bottom: 1040, ..m }, m, "Chrome_WidgetWin_1"));
        let bigger = RectI { left: -8, top: -8, right: 1928, bottom: 1088 };
        assert!(is_fullscreen(bigger, m, "UnrealWindow"));
    }
}
