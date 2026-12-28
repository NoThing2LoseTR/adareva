use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage};

use super::geometry::Side;
use super::tray::host::TrayHost;
use super::workarea;
use crate::events::WM_APP_APPBAR;
use crate::layout::RectI;
use crate::log;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Hold { strip: RectI, new: bool },
    Remove,
}

pub fn step(held: Option<RectI>, want: Option<RectI>) -> Step {
    match (held, want) {
        (h, Some(w)) if h == Some(w) => Step::Nothing,
        (h, Some(w)) => Step::Hold { strip: w, new: h.is_none() },
        (Some(_), None) => Step::Remove,
        (None, None) => Step::Nothing,
    }
}

pub fn edge_of(side: Side) -> u32 {
    match side {
        Side::Bottom => ABE_BOTTOM,
        Side::Top => ABE_TOP,
        Side::Left => ABE_LEFT,
        Side::Right => ABE_RIGHT,
    }
}

fn data(hwnd: HWND, side: Side, strip: RectI) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_APP_APPBAR,
        uEdge: edge_of(side),
        rc: RECT { left: strip.left, top: strip.top, right: strip.right, bottom: strip.bottom },
        lParam: LPARAM(0),
    }
}

pub fn apply(hwnd: HWND, side: Side, held: Option<RectI>, want: Option<RectI>) -> Option<RectI> {
    match step(held, want) {
        Step::Nothing => held,
        Step::Remove => {
            remove(hwnd);
            None
        }
        Step::Hold { strip, new } => {
            let mut d = data(hwnd, side, strip);
            if new && unsafe { SHAppBarMessage(ABM_NEW, &mut d) } == 0 {
                log::debug("taskbar: Windows refused the dock as an app bar");
                return None;
            }
            let answer = unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
            log::debug(&format!("taskbar: app bar holds {strip:?} (new {new}, answer {answer}, given {}..{})", d.rc.top, d.rc.bottom));
            Some(strip)
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Heed {
    #[default]
    Yes,
    Since(u64),
    Again(u64),
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Then {
    Nothing,
    Look(u64),
    Tell(u64),
    Take,
}

const FIRST_MS: u64 = 1000;
const ANEW_MS: u64 = 2500;

impl Heed {
    fn next(self, clear: bool, now: u64) -> (Heed, Then) {
        let left = |since: u64, all: u64| (since + all).saturating_sub(now);
        match self {
            Heed::No => (Heed::No, Then::Nothing),
            _ if clear => (Heed::Yes, Then::Nothing),
            Heed::Yes => (Heed::Since(now), Then::Look(FIRST_MS)),
            Heed::Since(t) if left(t, FIRST_MS) > 0 => (self, Then::Look(left(t, FIRST_MS))),
            Heed::Since(_) => (Heed::Again(now), Then::Tell(ANEW_MS)),
            Heed::Again(t) if left(t, ANEW_MS) > 0 => (self, Then::Look(left(t, ANEW_MS))),
            Heed::Again(_) => (Heed::No, Then::Take),
        }
    }
}

#[derive(Debug, Default)]
pub struct Held {
    pub strip: Option<RectI>,
    heed: Heed,
}

impl Held {
    pub fn keep(&mut self, hwnd: HWND, side: Side, want: Option<RectI>, now: u64, tray: Option<&TrayHost>) -> Option<u64> {
        let want = want.filter(|_| self.heed != Heed::No);
        if step(self.strip, want) != Step::Nothing {
            self.strip = asked(tray, || apply(hwnd, side, self.strip, want));
        }
        let clear = self.strip.is_none_or(workarea::clear_of);
        let (heed, then) = self.heed.next(clear, now);
        self.heed = heed;
        match then {
            Then::Nothing => None,
            Then::Look(ms) => Some(ms),
            Then::Tell(ms) => {
                log::debug("taskbar: Windows doesn't keep the dock's strip clear; told anew");
                self.strip = asked(tray, || {
                    remove(hwnd);
                    apply(hwnd, side, None, want)
                });
                Some(ms)
            }
            Then::Take => {
                log::debug("taskbar: Windows doesn't keep the dock's strip clear; the work area is set here");
                self.let_go(hwnd);
                None
            }
        }
    }

    pub fn let_go(&mut self, hwnd: HWND) {
        if self.strip.take().is_some() {
            remove(hwnd);
        }
    }

    pub fn anew(&mut self, hwnd: HWND) {
        self.let_go(hwnd);
        self.heed = Heed::default();
    }
}

fn asked<R>(tray: Option<&TrayHost>, ask: impl FnOnce() -> R) -> R {
    match tray {
        Some(t) => t.aside(ask),
        None => ask(),
    }
}

pub fn remove(hwnd: HWND) {
    let mut d = data(hwnd, Side::Bottom, RectI::default());
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRIP: RectI = RectI { left: 0, top: 1020, right: 1920, bottom: 1080 };

    #[test]
    fn a_new_strip_is_registered_then_held() {
        assert_eq!(step(None, Some(STRIP)), Step::Hold { strip: STRIP, new: true });
    }

    #[test]
    fn an_unchanged_strip_sends_nothing() {
        assert_eq!(step(Some(STRIP), Some(STRIP)), Step::Nothing);
        assert_eq!(step(None, None), Step::Nothing);
    }

    #[test]
    fn a_moved_strip_is_sent_again_without_registering() {
        let moved = RectI { top: 1000, ..STRIP };
        assert_eq!(step(Some(STRIP), Some(moved)), Step::Hold { strip: moved, new: false });
    }

    #[test]
    fn a_dock_that_hides_holds_nothing() {
        assert_eq!(step(Some(STRIP), None), Step::Remove);
    }

    #[test]
    fn windows_is_told_twice_and_then_left_out_of_it() {
        let (h, then) = Heed::Yes.next(false, 50);
        assert_eq!((h, then), (Heed::Since(50), Then::Look(1000)));
        assert_eq!(h.next(true, 400), (Heed::Yes, Then::Nothing));
        assert_eq!(h.next(false, 400), (h, Then::Look(650)), "another look in between changes nothing");
        let (h, then) = h.next(false, 1050);
        assert_eq!((h, then), (Heed::Again(1050), Then::Tell(2500)));
        assert_eq!(h.next(true, 1100).0, Heed::Yes, "that helped");
        assert_eq!(h.next(false, 3000), (h, Then::Look(550)));
        assert_eq!(h.next(false, 3550), (Heed::No, Then::Take));
        assert_eq!(Heed::No.next(true, 9999), (Heed::No, Then::Nothing), "it is clear because of us");
        assert_eq!(Heed::Yes.next(true, 0), (Heed::Yes, Then::Nothing));
    }

    #[test]
    #[ignore = "changes the screen's work area"]
    fn a_dock_gets_its_room_where_windows_gives_it_none() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetWindowRect, SPI_GETWORKAREA, SPI_SETWORKAREA, SW_MAXIMIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ShowWindow, SystemParametersInfoW, WINDOW_EX_STYLE,
            WS_OVERLAPPEDWINDOW, WS_POPUP,
        };
        use windows::core::w;
        let screen = crate::monitors::enumerate()[0].rect;
        let strip = RectI { top: screen.bottom - 60, ..screen };
        let make = |style| unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("dock"), style, 0, 0, 300, 60, None, None, None, None) }.unwrap();
        let (dock, app) = (make(WS_POPUP), make(WS_OVERLAPPEDWINDOW));
        let work = |set: Option<RECT>| {
            let mut r = set.unwrap_or_default();
            let what = if set.is_some() { SPI_SETWORKAREA } else { SPI_GETWORKAREA };
            unsafe { SystemParametersInfoW(what, 0, Some((&mut r as *mut RECT).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.unwrap();
            r
        };
        let was = work(None);
        let _ = unsafe { ShowWindow(app, SW_MAXIMIZE) };
        let mut r = RECT::default();
        unsafe { GetWindowRect(app, &mut r) }.unwrap();
        assert!(r.bottom >= screen.bottom, "it lies under the dock: {r:?}");
        let (mut held, mut guard) = (Held::default(), workarea::Guard::default());
        let mut at = |now: u64| {
            let wait = held.keep(dock, Side::Bottom, Some(strip), now, None);
            let (ours, here): (Vec<RectI>, Vec<RectI>) = if held.strip.is_some() { (vec![strip], vec![]) } else { (vec![], vec![strip]) };
            workarea::keep(&[], &here, &ours, &mut guard, now);
            (wait, held.strip.is_some(), work(None).bottom)
        };
        assert_eq!(at(10), (Some(1000), true, was.bottom));
        assert_eq!(at(1010), (Some(2500), true, was.bottom));
        assert_eq!(at(3510), (None, false, strip.top), "now it is kept clear without Windows");
        assert_eq!(at(9000), (None, false, strip.top), "and stays so");
        unsafe { GetWindowRect(app, &mut r) }.unwrap();
        work(Some(was));
        unsafe {
            let _ = DestroyWindow(app);
            let _ = DestroyWindow(dock);
        }
        assert!(r.bottom <= strip.top + 24, "{r:?} over {}", strip.top);
    }

    #[test]
    fn each_side_has_its_own_edge() {
        let edges = [Side::Bottom, Side::Top, Side::Left, Side::Right].map(edge_of);
        assert_eq!(edges, [ABE_BOTTOM, ABE_TOP, ABE_LEFT, ABE_RIGHT]);
    }
}
