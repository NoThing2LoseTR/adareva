use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC, SRCCOPY,
    SelectObject, SetStretchBltMode, StretchBlt,
};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};

use crate::layout::RectI;
use crate::monitors::is_desktop;
use crate::taskbar::winwatch::class_of;

const PITCH: i32 = 12;
const CELL: usize = 16;
const ENOUGH: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Look(Vec<Option<u32>>);

pub fn look(screen: RectI) -> Option<Look> {
    let mut known: HashMap<isize, bool> = HashMap::new();
    look_where(screen, |hwnd| {
        *known.entry(hwnd.0 as isize).or_insert_with(|| is_desktop(&class_of(unsafe { GetAncestor(hwnd, GA_ROOT) })))
    })
}

fn look_where(screen: RectI, mut desktop: impl FnMut(HWND) -> bool) -> Option<Look> {
    let (w, h) = ((screen.width() / PITCH) as usize, (screen.height() / PITCH) as usize);
    if w == 0 || h == 0 {
        return None;
    }
    let mut dots: Vec<Option<u32>> = grab(screen, w as i32, h as i32)?.into_iter().map(Some).collect();
    for top in (0..h).step_by(CELL) {
        for left in (0..w).step_by(CELL) {
            let (right, bottom) = ((left + CELL).min(w), (top + CELL).min(h));
            let mut seen = |x: usize, y: usize| {
                let at = POINT { x: screen.left + (x as i32 * PITCH) + PITCH / 2, y: screen.top + (y as i32 * PITCH) + PITCH / 2 };
                desktop(unsafe { WindowFromPoint(at) })
            };
            let all = seen((left + right) / 2, (top + bottom) / 2) && seen(left, top) && seen(right - 1, top) && seen(left, bottom - 1) && seen(right - 1, bottom - 1);
            if !all {
                for y in top..bottom {
                    dots[y * w + left..y * w + right].fill(None);
                }
            }
        }
    }
    Some(Look(dots))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    None,
    Little,
    Much,
}

impl Look {
    fn change_since(&self, before: &Look) -> Option<Change> {
        if self.0.len() != before.0.len() {
            return None;
        }
        let both = || self.0.iter().zip(&before.0).filter_map(|(a, b)| Some(((*a)?, (*b)?)));
        let seen = both().count();
        let first = both().next()?;
        if seen * 100 < self.0.len() * ENOUGH || both().all(|p| p == first && p.0 == p.1) {
            return None;
        }
        let changed = both().filter(|(a, b)| a != b).count();
        Some(match changed {
            0 => Change::None,
            n if n * 100 < seen => Change::Little,
            _ => Change::Much,
        })
    }
}

fn grab(at: RectI, w: i32, h: i32) -> Option<Vec<u32>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let dots = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|bmp| {
            let old = SelectObject(dc, bmp.into());
            SetStretchBltMode(dc, COLORONCOLOR);
            let done = StretchBlt(dc, 0, 0, w, h, Some(screen), at.left, at.top, at.width(), at.height(), SRCCOPY).as_bool();
            let _ = GdiFlush();
            let dots = done.then(|| std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize).iter().map(|c| c & 0x00FF_FFFF).collect());
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            dots
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        dots
    }
}

const STILL: u32 = 4;
const LITTLE: u32 = 3;

#[derive(Debug)]
pub struct Proof {
    last: Option<Look>,
    same: u32,
    little: u32,
    done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Nothing,
    Moves,
    Stuck,
}

impl Proof {
    pub fn new(wanted: bool) -> Proof {
        Proof { last: None, same: 0, little: 0, done: !wanted }
    }

    pub fn is_wanted(&self) -> bool {
        !self.done
    }

    pub fn add(&mut self, now: Look) -> Seen {
        let change = self.last.as_ref().and_then(|b| now.change_since(b));
        self.last = Some(now);
        match change {
            None => return Seen::Nothing,
            Some(Change::None) => (self.same, self.little) = (self.same + 1, 0),
            Some(Change::Little) => self.little += 1,
            Some(Change::Much) => self.little = LITTLE,
        }
        let seen = match () {
            _ if self.little >= LITTLE => Seen::Moves,
            _ if self.same >= STILL => Seen::Stuck,
            _ => return Seen::Nothing,
        };
        (self.done, self.last) = (true, None);
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{COLORREF, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    fn picture(n: usize, step: u32) -> Look {
        Look((0..1000).map(|i| Some(if i < n { 5000 + step } else { i as u32 })).collect())
    }

    #[test]
    fn a_film_moves_and_a_picture_does_not() {
        assert_eq!(picture(0, 1).change_since(&picture(0, 0)), Some(Change::None));
        assert_eq!(picture(300, 1).change_since(&picture(300, 0)), Some(Change::Much));
        assert_eq!(picture(3, 1).change_since(&picture(3, 0)), Some(Change::Little), "a clock's minute");
        let mut behind = picture(300, 1);
        behind.0.iter_mut().skip(30).for_each(|d| *d = None);
        assert_eq!(behind.change_since(&picture(300, 0)), None);
        assert_eq!(Look(vec![Some(0); 1000]).change_since(&Look(vec![Some(0); 1000])), None, "all black: nothing was given");
        assert_eq!(Look(vec![None; 1000]).change_since(&picture(0, 0)), None);
        assert_eq!(Look(vec![Some(1); 10]).change_since(&picture(0, 0)), None, "the screen is another size now");
    }

    #[test]
    fn a_film_is_stuck_only_after_some_looks() {
        let mut p = Proof::new(true);
        let all: Vec<Seen> = (0..=STILL).map(|_| p.add(picture(0, 0))).collect();
        assert_eq!(all[..STILL as usize], vec![Seen::Nothing; STILL as usize]);
        assert!(all[STILL as usize] == Seen::Stuck && !p.is_wanted());
        let mut p = Proof::new(true);
        for _ in 0..3 {
            assert_eq!(p.add(picture(0, 0)), Seen::Nothing);
        }
        assert!(p.add(picture(400, 7)) == Seen::Moves && !p.is_wanted());
        let mut p = Proof::new(true);
        let all: Vec<Seen> = (0..=LITTLE).map(|i| p.add(picture(4, i))).collect();
        assert!(all[LITTLE as usize] == Seen::Moves && all[..LITTLE as usize].iter().all(|s| *s == Seen::Nothing));
        let mut p = Proof::new(true);
        let all: Vec<Seen> = [0, 0, 1, 1, 0, 0, 0].map(|i| p.add(picture(4, i))).into();
        assert_eq!(all.iter().filter(|s| **s != Seen::Nothing).collect::<Vec<_>>(), [&Seen::Stuck]);
        let mut p = Proof::new(true);
        for _ in 0..20 {
            assert_eq!(p.add(Look(vec![None; 1000])), Seen::Nothing);
        }
        assert!(p.is_wanted() && !Proof::new(false).is_wanted());
    }

    #[test]
    fn the_screen_itself_is_looked_at() {
        const AT: RectI = RectI { left: 96, top: 60, right: 96 + 960, bottom: 60 + 480 };
        unsafe extern "system" fn plain(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(w, m, wp, lp) }
        }
        unsafe {
            let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(plain), hInstance: GetModuleHandleW(None).unwrap().into(), lpszClassName: w!("AdarevaTestEyes"), ..Default::default() };
            RegisterClassExW(&wc);
        }
        let window = |r: RectI| {
            unsafe {
                let w = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("AdarevaTestEyes"), w!(""), WS_POPUP | WS_VISIBLE, r.left, r.top, r.width(), r.height(), None, None, None, None).unwrap();
                let _ = SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                w
            }
        };
        let paint = |w: HWND, r: RectI, colour: u32| {
            unsafe {
                let dc = GetDC(Some(w));
                let brush = CreateSolidBrush(COLORREF(colour));
                FillRect(dc, &RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, brush);
                let _ = DeleteObject(brush.into());
                let _ = GdiFlush();
                ReleaseDC(Some(w), dc);
            }
            for _ in 0..12 {
                let mut m = MSG::default();
                unsafe {
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        };
        let film = window(AT);
        let mine = |h: HWND| h == film;
        let half = RectI { left: 0, top: 0, right: 480, bottom: 480 };
        let spot = RectI { left: 600, top: 100, right: 760, bottom: 260 };
        paint(film, RectI { left: 0, top: 0, right: 960, bottom: 480 }, 0x0020_4060);
        paint(film, half, 0x0060_4020);
        let first = look_where(AT, mine).unwrap();
        assert_eq!(first.0.len(), 80 * 40);
        assert!(first.0.iter().all(Option::is_some), "nothing is before it");
        assert_eq!(look_where(AT, mine).unwrap().change_since(&first), Some(Change::None));
        paint(film, spot, 0x00F0_F0F0);
        let second = look_where(AT, mine).unwrap();
        assert_eq!(second.change_since(&first), Some(Change::Much));
        let over = window(RectI { left: AT.left, top: AT.top, right: AT.left + 480, bottom: AT.bottom });
        paint(over, half, 0x0000_FF00);
        let third = look_where(AT, mine).unwrap();
        assert!(third.0.chunks(80).all(|row| row[..32].iter().all(Option::is_none) && row[48..].iter().all(Option::is_some)));
        assert_eq!(third.change_since(&second), Some(Change::None));
        unsafe {
            DestroyWindow(over).unwrap();
            DestroyWindow(film).unwrap();
        }
    }
}
