use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    DWMWA_USE_HOSTBACKDROPBRUSH, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::geometry::{self, Side};
use crate::config::{Rgba, Theme};
use crate::layout::{RectF, RectI};
use crate::log;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::{Align, TextCache, TextStyle, draw_on};
use crate::i18n::tr;

pub const CLASS: PCWSTR = w!("AdarevaPeek");

const PAD: f32 = 6.0;
const CARD_PAD: f32 = 8.0;
const TITLE_H: f32 = 28.0;
const PIC_W: f32 = 200.0;
const PIC_H: f32 = 112.0;
const GAP: f32 = 2.0;
const DOCK_GAP: f32 = 8.0;
const RADIUS: f32 = 12.0;
const CARD_RADIUS: f32 = 8.0;
const CLOSE: f32 = 24.0;
const CLOSE_GLYPH: char = '\u{E8BB}';
const APP_GLYPH: char = '\u{ECAA}';
const TITLE: f32 = 12.0;
const HOVER_ALPHA: u8 = 0x24;

const CARD_W: f32 = PIC_W + 2.0 * CARD_PAD;
const CARD_H: f32 = TITLE_H + PIC_H + CARD_PAD;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub rect: RectF,
    pub title: RectF,
    pub close: RectF,
    pub picture: RectF,
}

pub fn cards(n: usize, vertical: bool) -> (Vec<Card>, (f32, f32)) {
    let card = |i: usize| {
        let at = i as f32;
        let (x, y) = if vertical { (PAD, PAD + at * (CARD_H + GAP)) } else { (PAD + at * (CARD_W + GAP), PAD) };
        let close = RectF { x: x + CARD_W - CLOSE - 4.0, y: y + (TITLE_H - CLOSE) / 2.0, w: CLOSE, h: CLOSE };
        Card {
            rect: RectF { x, y, w: CARD_W, h: CARD_H },
            title: RectF { x: x + CARD_PAD, y, w: close.x - x - CARD_PAD - 4.0, h: TITLE_H },
            close,
            picture: RectF { x: x + CARD_PAD, y: y + TITLE_H, w: PIC_W, h: PIC_H },
        }
    };
    let long = |size: f32| 2.0 * PAD + n as f32 * size + n.saturating_sub(1) as f32 * GAP;
    let size = if vertical { (2.0 * PAD + CARD_W, long(CARD_H)) } else { (long(CARD_W), 2.0 * PAD + CARD_H) };
    ((0..n).map(card).collect(), size)
}

pub fn fits(n: usize, vertical: bool, room: f32) -> bool {
    let (_, (w, h)) = cards(n, vertical);
    n > 0 && (if vertical { h } else { w }) + 2.0 * DOCK_GAP <= room
}

pub fn fitted(src: (f32, f32), area: RectF) -> RectF {
    let k = (area.w / src.0.max(1.0)).min(area.h / src.1.max(1.0)).min(1.0);
    let (w, h) = (src.0 * k, src.1 * k);
    RectF { x: area.x + (area.w - w) / 2.0, y: area.y + (area.h - h) / 2.0, w, h }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeekHit {
    Open(usize),
    Close(usize),
}

pub fn hit(cards: &[Card], x: f32, y: f32) -> Option<PeekHit> {
    let i = cards.iter().position(|c| c.rect.contains(x, y))?;
    Some(if cards[i].close.contains(x, y) { PeekHit::Close(i) } else { PeekHit::Open(i) })
}

struct Thumb(isize);

impl Thumb {
    fn new(dest: HWND, source: HWND) -> Option<Thumb> {
        unsafe { DwmRegisterThumbnail(dest, source) }.ok().map(Thumb)
    }

    fn source_size(&self) -> Option<(f32, f32)> {
        let s = unsafe { DwmQueryThumbnailSourceSize(self.0) }.ok()?;
        (s.cx > 0 && s.cy > 0).then_some((s.cx as f32, s.cy as f32))
    }

    fn place(&self, r: RECT) -> Result<()> {
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: r,
            opacity: 255,
            fVisible: BOOL(1),
            fSourceClientAreaOnly: BOOL(0),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.0, &p) }
    }
}

impl Drop for Thumb {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if super::BUSY.get() && matches!(msg, WM_LBUTTONUP | WM_MBUTTONUP | WM_LBUTTONDOWN | WM_MBUTTONDOWN) {
        super::run(super::Deferred::PeekClick(hwnd.0 as isize, msg, lp.0));
        return LRESULT(0);
    }
    if let Some(r) = super::route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub struct Peek {
    pub hwnd: HWND,
    pub key: String,
    pub bar: usize,
    pub anchor: RectI,
    pub rect: RectI,
    pub windows: Vec<isize>,
    pub hover: Option<PeekHit>,
    pub pressed: Option<(PeekHit, bool)>,
    pub failed_close: Option<usize>,
    pub tracking: bool,
    pub away: u32,
    cards: Vec<Card>,
    visual: IslandVisual,
    scale: f32,
    thumbs: Vec<Option<Thumb>>,
}

pub struct PeekOf<'a> {
    pub key: &'a str,
    pub bar: usize,
    pub anchor: RectI,
    pub monitor: &'a MonitorInfo,
    pub side: Side,
    pub windows: Vec<isize>,
}

impl Peek {
    pub fn open(dev: &RenderDevice, theme: &Theme, of: PeekOf) -> Result<Peek> {
        register_class();
        let s = of.monitor.scale;
        let (cards, size) = cards(of.windows.len(), of.side.is_vertical());
        let (w, h) = ((size.0 * s).round() as i32, (size.1 * s).round() as i32);
        let rect = geometry::beside(of.anchor, w, h, of.monitor.rect, (DOCK_GAP * s).round() as i32, of.side);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(ex, CLASS, w!("Adareva previews"), WS_POPUP, rect.left, rect.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?
        };
        let built = (|| {
            let on = BOOL(1);
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
            }
            let mut visual = IslandVisual::beneath(dev, hwnd)?;
            visual.set_pace(super::pace());
            visual.set_theme(theme)?;
            visual.resize_content(dev, w as f32, h as f32)?;
            visual.set_shape(Vector2 { x: w as f32, y: h as f32 }, Vector2 { x: 0.0, y: 0.0 }, RADIUS * s, None, 0.0, false)?;
            Ok(visual)
        })();
        let visual = match built {
            Ok(v) => v,
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };
        let mut peek = Peek {
            hwnd,
            key: of.key.to_string(),
            bar: of.bar,
            anchor: of.anchor,
            rect,
            windows: of.windows,
            hover: None,
            pressed: None,
            failed_close: None,
            tracking: false,
            away: 0,
            cards,
            visual,
            scale: s,
            thumbs: Vec::new(),
        };
        peek.add_pictures();
        Ok(peek)
    }

    fn add_pictures(&mut self) {
        let px = |v: f32| (v * self.scale).round() as i32;
        let one = |(h, c): (&isize, &Card)| {
            let t = Thumb::new(self.hwnd, HWND(*h as *mut _))?;
            let src = t.source_size()?;
            let r = fitted((src.0 / self.scale, src.1 / self.scale), c.picture);
            let r = RECT { left: px(r.x), top: px(r.y), right: px(r.x + r.w), bottom: px(r.y + r.h) };
            t.place(r).map_err(|e| log::debug(&format!("taskbar preview failed: {e}"))).ok()?;
            Some(t)
        };
        self.thumbs = self.windows.iter().zip(&self.cards).map(one).collect();
    }

    pub fn draw(&self, dev: &RenderDevice, text: &TextCache, theme: &Theme, titles: &[(String, bool)]) {
        let res = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, self.scale, |p| {
            for (i, ((c, (title, front)), thumb)) in self.cards.iter().zip(titles).zip(&self.thumbs).enumerate() {
                let st = TextStyle { size: TITLE, weight: if *front { 600 } else { 400 }, color: theme.text, align: Align::Left, ellipsis: true, ..TextStyle::default() };
                p.text(if self.failed_close == Some(i) { tr("Windows refused the change") } else if title.is_empty() { tr("Untitled window") } else { title }, c.title, &st);
                p.icon(CLOSE_GLYPH, c.close, 10.0, if self.hover == Some(PeekHit::Close(i)) { Rgba(255, 255, 255, 255) } else { theme.text });
                if thumb.is_none() {
                    p.icon(APP_GLYPH, c.picture, 32.0, theme.subtext);
                }
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar preview draw failed: {e}"));
        }
    }

    pub fn show(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<PeekHit> {
        hit(&self.cards, x as f32 / self.scale, y as f32 / self.scale)
    }

    pub fn show_hover(&mut self, theme: &Theme) {
        let r = match self.hover {
            Some(PeekHit::Open(i)) => self.cards.get(i).map(|c| c.rect),
            Some(PeekHit::Close(i)) => self.cards.get(i).map(|c| c.close),
            None => None,
        };
        let s = self.scale;
        let px = r.map(|r| RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s });
        let c = if matches!(self.hover, Some(PeekHit::Close(_))) { Rgba(208, 42, 52, 240) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, HOVER_ALPHA) };
        if let Err(e) = self.visual.set_highlight_now(px, CARD_RADIUS * s, c) {
            log::debug(&format!("taskbar preview hover failed: {e}"));
        }
    }
}

impl Drop for Peek {
    fn drop(&mut self) {
        self.thumbs.clear();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn cards_run_along_the_dock_without_touching() {
        let (v, (w, h)) = cards(3, true);
        assert!(v[0].rect.x == v[2].rect.x && v[1].rect.y >= v[0].rect.y + v[0].rect.h);
        assert_eq!(h, v[2].rect.y + v[2].rect.h + PAD);
        assert_eq!(w, CARD_W + 2.0 * PAD);
        let (row, (w, _)) = cards(3, false);
        assert!(row[0].rect.y == row[2].rect.y && w == row[2].rect.x + CARD_W + PAD);
    }

    #[test]
    fn too_many_previews_do_not_fit() {
        assert!(fits(5, true, 864.0));
        assert!(!fits(6, true, 864.0));
        assert!(fits(6, false, 1536.0));
        assert!(!fits(0, false, 1536.0));
    }

    #[test]
    fn a_picture_keeps_its_shape_and_is_never_enlarged() {
        let area = RectF { x: 10.0, y: 20.0, w: 200.0, h: 100.0 };
        assert_eq!(fitted((1600.0, 800.0), area), area);
        assert_eq!(fitted((800.0, 800.0), area), RectF { x: 60.0, y: 20.0, w: 100.0, h: 100.0 });
        assert_eq!(fitted((50.0, 20.0), area), RectF { x: 85.0, y: 60.0, w: 50.0, h: 20.0 });
    }

    #[test]
    fn the_close_button_is_its_own_part_of_a_card() {
        let (c, _) = cards(2, true);
        let mid = |r: RectF| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (x, y) = mid(c[1].close);
        assert_eq!(hit(&c, x, y), Some(PeekHit::Close(1)));
        let (x, y) = mid(c[0].picture);
        assert_eq!(hit(&c, x, y), Some(PeekHit::Open(0)));
        assert_eq!(hit(&c, 1.0, 1.0), None);
    }
}
