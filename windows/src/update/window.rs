use std::cell::Cell;

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_ESCAPE, VK_RETURN, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect, GetSystemMetrics, GetWindowLongPtrW, HICON, IDC_ARROW, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, PostMessageW, RegisterClassExW, SM_CXSMICON, SM_CYSMICON, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WM_CLOSE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_SIZE, WNDCLASSEXW, WS_CAPTION, WS_EX_NOREDIRECTIONBITMAP,
    WS_SYSMENU,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::news::News;
use crate::config::{Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::log;
use crate::render::device::RenderDevice;
use crate::settings::widgets::{self, Pointer, WHITE, faint};
use crate::settings::window::{glass, raise};
use crate::ui::painter::{Painter, TextCache, TextStyle, draw_on};
use crate::upkeep::window::lines;

const CLASS: PCWSTR = w!("AdarevaNews");
const WIDTH: f32 = 500.0;
const PAD: f32 = 28.0;
const TOP: f32 = 84.0;
const BAR_H: f32 = 64.0;
const MOST: f32 = 460.0;
const WHEEL_STEP: f32 = 60.0;
const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);
const WM_MOUSELEAVE: u32 = 0x02A3;

thread_local! {
    static OPEN: Cell<isize> = const { Cell::new(0) };
}

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    view: View,
    tracking: bool,
    scale: f32,
    accent: Rgba,
}

struct View {
    news: Vec<News>,
    size: (f32, f32),
    scroll: f32,
    ptr: Pointer,
    all: Cell<f32>,
    ok: Cell<RectF>,
}

pub fn open(dev: &RenderDevice, news: Vec<News>, accent: Rgba) {
    if OPEN.get() == 0
        && let Err(e) = create(dev, news, accent)
    {
        log::debug(&format!("news window failed: {e}"));
    }
}

pub fn front() {
    if OPEN.get() != 0 {
        raise(HWND(OPEN.get() as *mut _));
    }
}

fn create(dev: &RenderDevice, news: Vec<News>, accent: Rgba) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hIconSm: LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let style = WS_CAPTION | WS_SYSMENU;
        let title = HSTRING::from(tr("What's new"));
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, &title, style, CW_USEDEFAULT, CW_USEDEFAULT, WIDTH as i32, MOST as i32, None, None, Some(instance.into()), None)?;
        let dpi = GetDpiForWindow(hwnd);
        let scale = dpi as f32 / 96.0;
        glass(hwnd, false);
        let mut win = Win::new(hwnd, dev.clone(), news, scale, accent)?;
        win.redraw();
        let mut r = RECT { left: 0, top: 0, right: (WIDTH * scale) as i32, bottom: (win.view.height() * scale).ceil() as i32 };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, WS_EX_NOREDIRECTIONBITMAP, dpi);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        OPEN.set(hwnd.0 as isize);
        crate::window::fit::middle(hwnd, (r.right - r.left, r.bottom - r.top));
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        raise(hwnd);
        if let Some(w) = state(hwnd) {
            w.layout();
        }
    }
    Ok(())
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCDESTROY => {
            let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
            if !p.is_null() {
                drop(unsafe { Box::from_raw(p) });
            }
            OPEN.set(0);
        }
        WM_CLOSE => {
            super::told();
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return LRESULT(0);
        }
        _ => {
            if let Some(done) = state(hwnd).and_then(|w| w.handle(msg, wparam, lparam)) {
                return done;
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl Win {
    fn new(hwnd: HWND, dev: RenderDevice, news: Vec<News>, scale: f32, accent: Rgba) -> Result<Win> {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let content = c.CreateSpriteVisual()?;
        target.SetRoot(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        Ok(Win { hwnd, _target: target, content, surface, dev, text: TextCache::default(), view: View::new(news), tracking: false, scale, accent })
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE => self.layout(),
            WM_DPICHANGED => {
                self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
                let r = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_KEYDOWN if matches!(VIRTUAL_KEY(wparam.0 as u16), VK_RETURN | VK_ESCAPE | VK_SPACE) => self.close(),
            WM_LBUTTONDOWN => {
                self.view.ptr = Pointer { at: Some(self.dip(lparam)), down: true };
                self.redraw();
            }
            WM_LBUTTONUP => {
                let pressed = std::mem::take(&mut self.view.ptr.down);
                let (x, y) = self.dip(lparam);
                if pressed && self.view.ok.get().contains(x, y) {
                    self.close();
                }
                self.redraw();
            }
            WM_MOUSEMOVE => {
                if !self.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                    self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
                }
                let over = |at: Option<(f32, f32)>| at.is_some_and(|(x, y)| self.view.ok.get().contains(x, y));
                let at = Some(self.dip(lparam));
                let changed = over(self.view.ptr.at) != over(at);
                self.view.ptr.at = at;
                if changed {
                    self.redraw();
                }
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.view.ptr = Pointer::default();
                self.redraw();
            }
            WM_MOUSEWHEEL => {
                self.view.scroll -= ((wparam.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0 * WHEEL_STEP;
                self.view.clamp_scroll();
                self.redraw();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn close(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32 / self.scale;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale;
        (if crate::i18n::rtl() { self.view.size.0 - x } else { x }, y)
    }

    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let (pw, ph) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if let Err(e) = self.resize(pw, ph) {
            log::debug(&format!("news resize failed: {e}"));
            return;
        }
        self.view.size = (pw / self.scale, ph / self.scale);
        self.view.clamp_scroll();
        self.redraw();
    }

    fn resize(&mut self, pw: f32, ph: f32) -> Result<()> {
        self.surface = self.dev.create_surface(pw, ph)?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: pw, y: ph })
    }

    fn redraw(&mut self) {
        let theme = Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(self.accent.0, self.accent.1, self.accent.2, 0xFF), ..Theme::default() };
        let (view, blur) = (&self.view, crate::render::blur_behind());
        let done = draw_on(&self.surface, &self.dev.dwrite, &self.text, &theme, self.scale, |p| {
            if crate::i18n::rtl() {
                p.mirror(view.size.0);
            }
            view.draw(p, !blur);
        });
        if let Err(e) = done {
            log::debug(&format!("news draw failed: {e}"));
        }
    }
}

impl View {
    fn new(news: Vec<News>) -> View {
        View { news, size: (WIDTH, TOP + MOST + BAR_H), scroll: 0.0, ptr: Pointer::default(), all: Cell::new(0.0), ok: Cell::new(RectF::default()) }
    }

    fn height(&self) -> f32 {
        TOP + self.all.get().clamp(60.0, MOST) + BAR_H
    }

    fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.clamp(0.0, (self.all.get() - (self.size.1 - TOP - BAR_H)).max(0.0));
    }

    fn draw(&self, p: &mut Painter, backdrop: bool) {
        let (w, h) = self.size;
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        let a = RectF { x: PAD, y: 0.0, w: w - 2.0 * PAD, h };
        p.text(concat!("Adareva ", env!("ADAREVA_VERSION")), RectF { y: 14.0, h: 36.0, ..a }, &TextStyle { size: 26.0, weight: 600, color: WHITE, ..TextStyle::default() });
        p.text(tr("Updated. Here is what changed:"), RectF { y: 52.0, h: 20.0, ..a }, &TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() });

        let view = RectF { x: 0.0, y: TOP, w, h: h - TOP - BAR_H };
        p.push_clip(view);
        let from = TOP - self.scroll;
        let mut y = from;
        for n in &self.news {
            if self.news.len() > 1 {
                p.text(&n.version, RectF { y: y + 4.0, h: 24.0, ..a }, &TextStyle { size: 16.0, weight: 600, color: WHITE, ..TextStyle::default() });
                y += 32.0;
            }
            for (name, said) in [(tr("New"), &n.new), (tr("Fixed"), &n.fixed)] {
                if !said.is_empty() {
                    y = self.draw_part(p, RectF { y, ..a }, name, said);
                }
            }
        }
        p.pop_clip();
        let all = y - from;
        self.all.set(all);
        if self.scroll > 0.0 {
            widgets::hairline(p, 0.0, TOP - 1.0, w);
        }
        if all > view.h + 1.0 {
            let bar = (view.h * view.h / all).max(28.0);
            let at = view.y + (view.h - bar) * (self.scroll / (all - view.h)).clamp(0.0, 1.0);
            p.round_rect(RectF { x: w - 9.0, y: at, w: 4.0, h: bar }, 2.0, faint(0x40));
        }

        widgets::hairline(p, 0.0, h - BAR_H, w);
        let label = tr("OK");
        let bw = (p.text_width(label, &TextStyle { size: 13.0, weight: 600, ..TextStyle::default() }).ceil() + 44.0).max(110.0);
        let ok = RectF { x: w - PAD - bw, y: h - BAR_H + (BAR_H - 32.0) / 2.0, w: bw, h: 32.0 };
        widgets::main_button(p, &self.ptr, ok, label);
        self.ok.set(ok);
    }

    fn draw_part(&self, p: &mut Painter, a: RectF, name: &str, said: &[String]) -> f32 {
        let accent = p.theme.accent;
        p.text(name, RectF { h: 22.0, ..a }, &TextStyle { size: 13.0, weight: 600, color: accent, ..TextStyle::default() });
        let mut y = a.y + 28.0;
        let st = TextStyle { size: 13.5, color: faint(0xE6), ..TextStyle::default() };
        for line in said {
            let (l, h) = lines(p, line, a.w - 18.0, &st);
            p.circle(a.x + 4.0, y + 9.5, 2.5, accent);
            if let Some(l) = l {
                p.draw_lines(&l, a.x + 18.0, y, st.color);
            }
            y += h + 9.0;
        }
        y + 9.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    fn some(lines: usize) -> Vec<News> {
        let said = |n: usize, s: &str| vec![s.to_string(); n];
        vec![News {
            version: "0.0.2".into(),
            new: said(lines, "Güncellemeden sonra küçük bir pencere, yeni sürümle nelerin geldiğini ve neyin düzeldiğini söyler."),
            fixed: said(lines, "Ayarlar penceresi açık kalınca, kimse yokken gelen güncelleme kurulmuyordu."),
        }]
    }

    fn drawn(name: &str, news: Vec<News>) -> View {
        let mut v = View::new(news);
        let paint = |v: &View| {
            shot::take(name, v.size.0 as u32, v.size.1 as u32, |p| {
                if crate::i18n::rtl() {
                    p.mirror(v.size.0);
                }
                v.draw(p, true);
            });
        };
        paint(&v);
        v.size.1 = v.height().ceil();
        paint(&v);
        v
    }

    #[test]
    fn it_is_as_tall_as_its_lines_and_scrolls_when_they_are_too_many() {
        let mut few = drawn("news-few", some(1));
        assert!(few.all.get() > 100.0 && few.size.1 < TOP + MOST + BAR_H, "{:?}", few.size);
        few.scroll = 500.0;
        few.clamp_scroll();
        assert!(few.scroll < 1.0, "nothing to scroll: {}", few.scroll);
        let mut many = drawn("news-many", some(8));
        assert_eq!(many.size.1, TOP + MOST + BAR_H);
        many.scroll = 9999.0;
        many.clamp_scroll();
        assert_eq!(many.scroll, many.all.get() - MOST, "to the last line");
        let (ok, (w, h)) = (many.ok.get(), many.size);
        assert!(ok.w > 60.0 && ok.x + ok.w <= w && ok.y >= h - BAR_H && ok.y + ok.h <= h, "{ok:?}");
    }

    #[test]
    #[ignore = "draws pictures"]
    fn picture_news() {
        shot::speak();
        drawn("news", crate::update::news::since("0.0", "0.0.2", crate::i18n::is_turkish(), crate::update::feed::compare));
        drawn("news-one", crate::update::news::since("", "0.0.2", crate::i18n::is_turkish(), crate::update::feed::compare));
    }
}
