use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromRect, MonitorFromWindow};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowArranged, IsWindowVisible, IsZoomed, OBJID_WINDOW, PostMessageW, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_TOPMOST, WS_THICKFRAME,
};
use windows::core::BOOL;

use crate::events::WM_APP_FOREGROUND;
use crate::layout::RectI;
use crate::monitors::{is_desktop, is_fullscreen};
use crate::taskbar::tasks::counts_as_task;
use crate::taskbar::winwatch::{class_of, facts};

thread_local! {
    static TARGET: Cell<isize> = const { Cell::new(0) };
    static FG_HOOK: Cell<isize> = const { Cell::new(0) };
    static MIN_HOOK: Cell<isize> = const { Cell::new(0) };
    static LOC_HOOK: Cell<isize> = const { Cell::new(0) };
    static LOC_PID: Cell<u32> = const { Cell::new(0) };
    static MOVED_AT: Cell<u64> = const { Cell::new(0) };
}

const MOVE_EVERY_MS: u64 = 100;

fn look_at_move(last: u64, now: u64) -> bool {
    now.saturating_sub(last) >= MOVE_EVERY_MS
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppWindow {
    pub rect: RectI,
    pub class: String,
    pub zoomed: bool,
    pub framed: bool,
    pub topmost: bool,
    pub snapped: bool,
    pub exe: String,
}

const VIDEO_APPS: &[&str] = &[
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "browser.exe", "arc.exe", "zen.exe", "librewolf.exe", "waterfox.exe", "floorp.exe",
    "vlc.exe", "mpc-hc64.exe", "mpc-hc.exe", "mpc-be64.exe", "mpc-be.exe", "potplayermini64.exe", "potplayermini.exe", "mpv.exe", "kmplayer64x.exe", "kmplayer.exe", "gom.exe",
    "wmplayer.exe", "microsoft.media.player.exe", "video.ui.exe", "stremio.exe", "plex.exe", "kodi.exe",
    "telegram.exe", "zoom.exe", "ms-teams.exe",
];

pub fn is_video_app(exe: &str) -> bool {
    let exe = exe.to_ascii_lowercase();
    VIDEO_APPS.contains(&exe.as_str())
}

const SNAP_TOP_SLACK: i32 = 16;
const ISLAND_BAND: i32 = 40;

fn snapped_under_island(w: &AppWindow, screen: RectI) -> bool {
    let mid = (screen.left + screen.right) / 2;
    w.snapped && w.rect.top <= screen.top + SNAP_TOP_SLACK && w.rect.left < mid + ISLAND_BAND && w.rect.right > mid - ISLAND_BAND
}

const SAVER_CLASS: &str = "WindowsScreenSaverClass";

pub fn without_savers(mut windows: Vec<AppWindow>) -> Vec<AppWindow> {
    windows.retain(|w| w.class != SAVER_CLASS);
    windows
}

pub fn screen_state(windows: &[AppWindow], screen: RectI) -> (bool, bool) {
    let fills = |w: &AppWindow| fills_screen(w, screen);
    let windows = windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default();
    (front_window(windows, screen).is_some_and(fills), windows.iter().any(|w| w.zoomed || fills(w) || snapped_under_island(w, screen)))
}

fn fills_screen(w: &AppWindow, screen: RectI) -> bool {
    is_fullscreen(w.rect, screen, &w.class) && (!w.zoomed || (!w.framed && w.rect == screen))
}

fn front_window(windows: &[AppWindow], screen: RectI) -> Option<&AppWindow> {
    windows.iter().find(|w| !w.topmost || fills_screen(w, screen))
}

pub fn video_in_front(windows: &[AppWindow], screen: RectI) -> bool {
    let windows = windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default();
    front_window(windows, screen).is_some_and(|w| fills_screen(w, screen) && is_video_app(&w.exe))
}

pub const SNIPPERS: [&str; 2] = ["snippingtool.exe", "screenclippinghost.exe"];

const SNIP_BAR: (i32, i32) = (160, 480);

fn snips(rect: RectI, screen: RectI, zoomed: bool, framed: bool) -> bool {
    let over = |r: RectI| rect.left <= r.left && rect.top <= r.top && rect.right >= r.right && rect.bottom >= r.bottom;
    let mid = (screen.left + screen.right) / 2;
    let touches_bar = rect.left < mid + SNIP_BAR.1 && rect.right > mid - SNIP_BAR.1 && rect.top < screen.top + SNIP_BAR.0 && rect.bottom > screen.top;
    !zoomed && (over(screen) || (!framed && touches_bar))
}

pub fn snipping_on(screen: RectI) -> bool {
    struct Look {
        screen: RectI,
        front: HWND,
        found: bool,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let look = unsafe { &mut *(lp.0 as *mut Look) };
        unsafe {
            let topmost = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            if (!topmost && hwnd != look.front) || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() {
                return BOOL(1);
            }
            let framed = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
            let rect = RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
            if snips(rect, look.screen, IsZoomed(hwnd).as_bool(), framed) && !facts(hwnd).cloaked && SNIPPERS.contains(&exe_of(hwnd).as_str()) {
                look.found = true;
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut look = Look { screen, front: unsafe { GetForegroundWindow() }, found: false };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut Look as isize));
    }
    look.found
}

fn exe_of(hwnd: HWND) -> String {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    crate::taskmgr::sys::exe_path(pid)
        .and_then(|p| p.rsplit(['\\', '/']).next().map(str::to_ascii_lowercase))
        .unwrap_or_default()
}

pub fn app_windows(screen: RectI) -> Vec<AppWindow> {
    struct Walk {
        monitor: HMONITOR,
        screen: RectI,
        found: Vec<AppWindow>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let walk = unsafe { &mut *(lp.0 as *mut Walk) };
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            if MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) != walk.monitor && !is_desktop(&class_of(hwnd)) {
                return BOOL(1);
            }
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() {
                return BOOL(1);
            }
            let rect = RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
            let zoomed = IsZoomed(hwnd).as_bool();
            let snapped = !zoomed && IsWindowArranged(hwnd).as_bool();
            if walk.found.iter().any(|w| !w.topmost) && !zoomed && !snapped && !is_fullscreen(rect, walk.screen, "") {
                return BOOL(1);
            }
            let f = facts(hwnd);
            let desktop = is_desktop(&f.class) && is_fullscreen(rect, walk.screen, "");
            if desktop || counts_as_task(&f) {
                let framed = GetWindowLongW(hwnd, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_CAPTION.0) != 0;
                let topmost = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                let exe = if is_fullscreen(rect, walk.screen, &f.class) { exe_of(hwnd) } else { String::new() };
                walk.found.push(AppWindow { rect, class: f.class, zoomed, framed, topmost, snapped, exe });
            }
        }
        BOOL(1)
    }
    let r = RECT { left: screen.left, top: screen.top, right: screen.right, bottom: screen.bottom };
    let mut walk = Walk { monitor: unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) }, screen, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut walk as *mut Walk as isize));
    }
    walk.found
}

fn post() {
    let h = TARGET.with(|t| t.get());
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APP_FOREGROUND, WPARAM(0), LPARAM(0));
        }
    }
}

fn rehook_location_for(hint: Option<HWND>) {
    unsafe {
        let mut fg = GetForegroundWindow();
        if fg.0.is_null() {
            if let Some(h) = hint {
                fg = h;
            }
        }
        let mut pid = 0u32;
        if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, Some(&mut pid));
        }
        if pid == LOC_PID.with(|p| p.get()) && LOC_HOOK.with(|h| h.get()) != 0 {
            return;
        }
        let old = LOC_HOOK.with(|h| h.replace(0));
        if old != 0 {
            let _ = UnhookWinEvent(HWINEVENTHOOK(old as *mut _));
        }
        LOC_PID.with(|p| p.set(pid));
        if pid == 0 {
            return;
        }
        let h = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_event),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        LOC_HOOK.with(|c| c.set(h.0 as isize));
    }
}

pub fn refresh_hook() {
    if FG_HOOK.with(|h| h.get()) != 0 {
        rehook_location_for(None);
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        rehook_location_for(Some(hwnd));
        post();
        return;
    }
    if event == EVENT_SYSTEM_MINIMIZESTART || event == EVENT_SYSTEM_MINIMIZEEND {
        post();
        return;
    }
    if id_object == OBJID_WINDOW.0 && id_child == 0 && hwnd == unsafe { GetForegroundWindow() } {
        let now = unsafe { GetTickCount64() };
        if look_at_move(MOVED_AT.get(), now) {
            MOVED_AT.set(now);
            post();
        }
    }
}

pub fn start(hwnd: HWND) {
    TARGET.with(|t| t.set(hwnd.0 as isize));
    if FG_HOOK.with(|h| h.get()) != 0 {
        return;
    }
    unsafe {
        let h = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        FG_HOOK.with(|c| c.set(h.0 as isize));
        let h = SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        MIN_HOOK.with(|c| c.set(h.0 as isize));
    }
    rehook_location_for(None);
}

pub fn stop() {
    for hook in [&FG_HOOK, &MIN_HOOK, &LOC_HOOK] {
        let old = hook.with(|h| h.replace(0));
        if old != 0 {
            unsafe {
                let _ = UnhookWinEvent(HWINEVENTHOOK(old as *mut _));
            }
        }
    }
    LOC_PID.with(|p| p.set(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };

    fn app(rect: RectI, zoomed: bool) -> AppWindow {
        AppWindow { rect, class: "App".into(), zoomed, framed: true, topmost: false, snapped: false, exe: "game.exe".into() }
    }

    #[test]
    fn the_island_makes_way_for_windows_snipping_bar() {
        let side = RectI { left: 1920, right: 3840, ..SCREEN };
        let both = RectI { right: 3840, ..SCREEN };
        assert!(snips(both, SCREEN, false, false) && snips(both, side, false, false));
        assert!(snips(SCREEN, SCREEN, false, true), "whatever its frame says");
        assert!(!snips(SCREEN, side, false, false));
        let bar = RectI { left: 760, top: 12, right: 1160, bottom: 72 };
        assert!(snips(bar, SCREEN, false, false));
        assert!(!snips(RectI { left: 1500, right: 1900, ..bar }, SCREEN, false, false), "in a corner it's in nobody's way");
        assert!(!snips(RectI { top: 900, bottom: 960, ..bar }, SCREEN, false, false));
        assert!(!snips(RectI { left: 300, top: 40, right: 1500, bottom: 900 }, SCREEN, false, true));
        assert!(!snips(SCREEN, SCREEN, true, true), "maximised");
        assert!(!snipping_on(SCREEN));
    }

    #[test]
    fn a_fullscreen_browser_or_player_is_a_video_and_a_game_is_not() {
        let browser = AppWindow { exe: "chrome.exe".into(), framed: false, ..app(SCREEN, true) };
        assert_eq!(screen_state(&[browser.clone()], SCREEN), (true, true), "still fullscreen, for the wallpapers");
        assert!(video_in_front(&[browser.clone()], SCREEN));
        assert!(video_in_front(&[AppWindow { exe: "vlc.exe".into(), ..app(SCREEN, false) }], SCREEN));
        assert!(!video_in_front(&[app(SCREEN, false)], SCREEN), "a game");
        let small = AppWindow { exe: "chrome.exe".into(), ..app(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false) };
        assert!(!video_in_front(&[small.clone()], SCREEN));
        assert!(!video_in_front(&[app(SCREEN, false), browser], SCREEN));
        assert!(is_video_app("MsEdge.EXE"));
        assert!(!is_video_app(""));
        for chat in ["Discord.exe", "WhatsApp.exe", "WhatsApp.Root.exe"] {
            assert!(!is_video_app(chat), "{chat}");
        }
    }

    #[test]
    fn a_screen_saver_hides_no_game_and_is_none() {
        let saver = AppWindow { class: SAVER_CLASS.into(), topmost: true, framed: false, ..app(SCREEN, false) };
        assert_eq!(screen_state(&[saver.clone()], SCREEN), (true, true), "it covers the screen like a game");
        assert_eq!(screen_state(&without_savers(vec![saver.clone()]), SCREEN), (false, false));
        assert_eq!(screen_state(&without_savers(vec![saver, app(SCREEN, false)]), SCREEN), (true, true), "the game behind it");
    }

    fn snapped(rect: RectI) -> AppWindow {
        AppWindow { snapped: true, ..app(rect, false) }
    }

    #[test]
    fn windows_snapped_side_by_side_under_the_island_count_as_maximised() {
        let left = snapped(RectI { left: -7, top: 0, right: 967, bottom: 1087 });
        let right = snapped(RectI { left: 953, top: 0, right: 1927, bottom: 1087 });
        assert_eq!(screen_state(&[left.clone(), right.clone()], SCREEN), (false, true));
        assert_eq!(screen_state(&[right], SCREEN), (false, true));
        assert_eq!(screen_state(&[left], SCREEN), (false, true));
    }

    #[test]
    fn a_snapped_window_away_from_the_island_does_not() {
        let bottom = snapped(RectI { left: -7, top: 540, right: 967, bottom: 1087 });
        let third = snapped(RectI { left: -7, top: 0, right: 640, bottom: 1087 });
        assert_eq!(screen_state(&[bottom], SCREEN), (false, false));
        assert_eq!(screen_state(&[third], SCREEN), (false, false));
        let placed = app(RectI { left: 500, top: 0, right: 1400, bottom: 900 }, false);
        assert_eq!(screen_state(&[placed], SCREEN), (false, false));
    }

    #[test]
    fn a_small_window_in_front_does_not_uncover_a_maximised_one() {
        let max = app(RectI { left: -8, top: -8, right: 1928, bottom: 1088 }, true);
        let small = app(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false);
        assert_eq!(screen_state(&[max.clone()], SCREEN), (false, true));
        assert_eq!(screen_state(&[small.clone(), max], SCREEN), (false, true));
        assert_eq!(screen_state(&[small], SCREEN), (false, false));
        assert_eq!(screen_state(&[], SCREEN), (false, false));
    }

    #[test]
    fn a_dragged_window_is_looked_at_ten_times_a_second_at_most() {
        let looks = (1000..2000).scan(0, |last, now| {
            let look = look_at_move(*last, now);
            if look {
                *last = now;
            }
            Some(look)
        });
        assert_eq!(looks.filter(|l| *l).count(), 10);
    }

    #[test]
    fn only_the_app_in_front_is_fullscreen() {
        let full = app(SCREEN, false);
        let small = app(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false);
        assert_eq!(screen_state(&[full.clone(), small.clone()], SCREEN), (true, true));
        assert_eq!(screen_state(&[small, full], SCREEN), (false, true));
    }

    #[test]
    fn a_frameless_maximised_window_covering_the_screen_is_fullscreen() {
        let video = AppWindow { framed: false, ..app(SCREEN, true) };
        assert_eq!(screen_state(&[video], SCREEN), (true, true));
    }

    #[test]
    fn a_floating_window_does_not_end_fullscreen() {
        let pip = AppWindow { topmost: true, ..app(RectI { left: 1400, top: 700, right: 1900, bottom: 1000 }, false) };
        assert_eq!(screen_state(&[pip, app(SCREEN, false)], SCREEN), (true, true));
    }

    #[test]
    fn nothing_behind_the_lifted_desktop_counts() {
        let desktop = AppWindow { class: "Progman".into(), ..app(SCREEN, false) };
        let full = app(SCREEN, false);
        let max = app(SCREEN, true);
        assert_eq!(screen_state(&[desktop.clone(), full.clone(), max.clone()], SCREEN), (false, false));
        assert_eq!(screen_state(&[full, desktop.clone()], SCREEN), (true, true));
        assert_eq!(screen_state(&[max, desktop], SCREEN), (false, true));
    }
}
