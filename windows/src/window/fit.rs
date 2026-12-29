use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

use crate::layout::RectI;

fn room(hwnd: HWND) -> Option<RectI> {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let w = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() }.then_some(mi.rcWork)?;
    let r = RectI { left: w.left, top: w.top, right: w.right, bottom: w.bottom };
    (r.width() > 0 && r.height() > 0).then_some(r)
}

fn pixels(size: (f32, f32), scale: f32) -> (i32, i32) {
    ((size.0 * scale) as i32, (size.1 * scale) as i32)
}

pub fn open(hwnd: HWND, size: (f32, f32), scale: f32) {
    let mut at = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut at) };
    let size = pixels(size, scale);
    let r = match room(hwnd) {
        Some(room) => within((at.left, at.top), size, room),
        None => RectI { left: at.left, top: at.top, right: at.left + size.0, bottom: at.top + size.1 },
    };
    let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.width(), r.height(), SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub fn middle(hwnd: HWND, size: (i32, i32)) {
    let Some(room) = room(hwnd) else { return };
    let r = within((room.left + (room.width() - size.0) / 2, room.top + (room.height() - size.1) / 2), size, room);
    let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.width(), r.height(), SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub fn least(hwnd: HWND, size: (f32, f32), scale: f32) -> (i32, i32) {
    let (w, h) = pixels(size, scale);
    room(hwnd).map_or((w, h), |r| (w.min(r.width()), h.min(r.height())))
}

fn within(at: (i32, i32), size: (i32, i32), room: RectI) -> RectI {
    let (w, h) = (size.0.min(room.width()), size.1.min(room.height()));
    let left = at.0.clamp(room.left, room.right - w);
    let top = at.1.clamp(room.top, room.bottom - h);
    RectI { left, top, right: left + w, bottom: top + h }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_window_is_wholly_on_the_screen_however_small_that_is() {
        let r = |left, top, right, bottom| RectI { left, top, right, bottom };
        assert_eq!(within((52, 52), (1410, 990), r(0, 0, 3840, 2088)), r(52, 52, 1462, 1042));
        assert_eq!(within((78, 78), (1410, 990), r(0, 0, 1920, 1008)), r(78, 18, 1488, 1008));
        assert_eq!(within((39, 39), (1410, 990), r(0, 0, 1366, 696)), r(0, 0, 1366, 696));
        assert_eq!(within((-10, 700), (940, 660), r(-1080, 0, 0, 1080)), r(-940, 420, 0, 1080));
    }
}
