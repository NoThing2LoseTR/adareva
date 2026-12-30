use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect, GetSystemMetrics, GetWindowLongPtrW, HICON, IDC_ARROW, IMAGE_ICON, KillTimer, SetTimer, WM_TIMER,
    IsIconic, LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, MINMAXINFO, RegisterClassExW, SIZE_MINIMIZED, SM_CXSMICON, SM_CYSMICON, SW_RESTORE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_SIZE, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::apps::{Column, Kind, Part, Use, arrange};
use super::calc::AppRow;
use super::endtask::{self, EndState, Ending};
use super::look::{self, Priority};
use super::past::page::{self, Past};
use super::panel::{HISTORY, Histories, History, MIB, fmt_mem, fmt_rate, measured, tint};
use super::sampler::{Picked, Sampler, SystemSample};
use crate::config::{Config, Rgba, Theme};
use crate::events::EventSender;
use crate::i18n::{decimal, percent, tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::render::device::RenderDevice;
use crate::settings::widgets::{self, Look, Pointer, R_CONTROL, WHITE, faint, lit};
use crate::settings::window::{draw_brand, glass, nav_item, raise};
use crate::store::STORE;
use crate::ui::app_icons;
use crate::ui::field::Field;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::ui::touch;

const CLASS: PCWSTR = w!("AdarevaTasks");
const START_W: f32 = 1220.0;
const START_H: f32 = 760.0;
const MIN_W: f32 = 940.0;
const MIN_H: f32 = 560.0;
const SIDEBAR_W: f32 = 220.0;
const PAD: f32 = 22.0;
const TITLE_Y: f32 = 20.0;
const FIND_W: f32 = 280.0;
const FIND_H: f32 = 34.0;
const CARDS_Y: f32 = 74.0;
const CARD_H: f32 = 88.0;
const GAP: f32 = 10.0;
const HEAD_H: f32 = 36.0;
const ROW_H: f32 = 32.0;
const MORE_W: f32 = 258.0;
const ICON: f32 = 20.0;
const NAME_X: f32 = 58.0;
pub const NAME_LEAST: f32 = 200.0;
const WHEEL_STEP: f32 = ROW_H * 3.0;

const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);
const MIND: Rgba = Rgba(0xF7, 0xC9, 0x66, 0xFF);
const DANGER: Rgba = Rgba(0xC4, 0x2B, 0x1C, 0xFF);
const TROUBLE: Rgba = Rgba(0xFF, 0x9A, 0x92, 0xFF);

pub const CPU: Rgba = Rgba(0x3D, 0xAE, 0xE9, 0xFF);
pub const MEMORY: Rgba = Rgba(0xA7, 0x8B, 0xFA, 0xFF);
pub const GRAPHICS: Rgba = Rgba(0xF4, 0x72, 0xB6, 0xFF);
pub const DISK: Rgba = Rgba(0xF5, 0xB9, 0x42, 0xFF);
pub const NETWORK: Rgba = Rgba(0x4A, 0xDE, 0x80, 0xFF);
pub const NPU: Rgba = Rgba(0x2D, 0xD4, 0xBF, 0xFF);
pub const DISK_FULL: f32 = 100.0 * MIB as f32;
const RATE_FLOOR: f32 = MIB as f32;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_PAST: usize = 1;
const TIMER_ASKED: usize = 2;
const ASKED_MS: u32 = 3_100;

thread_local! {
    static OPEN: Cell<isize> = const { Cell::new(0) };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Apps,
    Past,
}

#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Page(Page),
    Past(page::Hit),
    Sort(Column),
    Row(String),
    Arrow(String),
    Group(usize),
    Find,
    End,
    Confirm,
    Force,
    Cancel,
    Folder(String),
    Saving(bool),
    Priority(Priority),
    Pause,
    Own,
}

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    tx: EventSender,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    view: View,
    hits: Vec<(RectF, Hit)>,
    sampler: Option<Sampler>,
    finger: Option<((f32, f32), f32, bool)>,
    half: Option<u16>,
    dragging: bool,
    tracking: bool,
    scale: f32,
    accent: Rgba,
}

#[derive(Default)]
struct Minutes {
    all: Histories,
    apps: HashMap<String, (History, History)>,
}

impl Minutes {
    fn record(&mut self, s: &SystemSample) {
        if !s.reading {
            return;
        }
        self.all.record(s);
        self.apps.retain(|key, _| s.apps.iter().any(|a| a.key == *key));
        for a in &s.apps {
            let (cpu, mem) = self.apps.entry(a.key.clone()).or_default();
            cpu.push(a.cpu / 100.0);
            mem.push(a.mem as f32);
        }
    }
}

struct View {
    page: Page,
    past: Past,
    sample: Option<SystemSample>,
    minutes: Minutes,
    find: Field,
    sort: Column,
    open: HashSet<String>,
    shut: [bool; 3],
    picked: Option<String>,
    more: Option<Picked>,
    ending: Ending,
    refused: bool,
    paused: bool,
    scroll: f32,
    order: RefCell<[Vec<String>; 3]>,
    list: Cell<RectF>,
    all: Cell<f32>,
    ptr: Pointer,
    size: (f32, f32),
}

pub fn open(dev: &RenderDevice, cfg: &Config, tx: &EventSender) {
    app_icons::start(tx.clone());
    if OPEN.get() == 0
        && let Err(e) = create(dev, cfg.active_theme().accent, tx)
    {
        log::debug(&format!("task window failed: {e}"));
    }
    let hwnd = HWND(OPEN.get() as *mut _);
    let Some(w) = state(hwnd) else { return };
    w.redraw();
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
    raise(hwnd);
}

pub fn hear(s: &SystemSample) {
    if let Some(w) = state(HWND(OPEN.get() as *mut _))
        && w.sampler.is_some()
    {
        if w.view.take(s) && w.view.paused {
            w.hold(false);
        }
        w.redraw();
    }
}

pub fn hear_past(told: super::past::watch::Told) {
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.view.past.hear(told);
        w.redraw();
    }
}

pub fn refresh() {
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.redraw();
    }
}

fn create(dev: &RenderDevice, accent: Rgba, tx: &EventSender) -> Result<()> {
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
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            &HSTRING::from(tr("Task Manager")),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            START_W as i32,
            START_H as i32,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        crate::window::fit::open(hwnd, (START_W, START_H), scale);
        glass(hwnd, false);
        let win = Win::new(hwnd, dev.clone(), scale, accent, tx.clone())?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        OPEN.with(|o| o.set(hwnd.0 as isize));
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        if let Some(w) = state(hwnd) {
            w.layout();
            w.watch(true);
        }
    }
    Ok(())
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    if hwnd.0.is_null() {
        return None;
    }
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCDESTROY {
        let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
        if !p.is_null() {
            let mut win = unsafe { Box::from_raw(p) };
            win.watch(false);
        }
        OPEN.with(|o| o.set(0));
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if msg == WM_GETMINMAXINFO {
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        (info.ptMinTrackSize.x, info.ptMinTrackSize.y) = crate::window::fit::least(hwnd, (MIN_W, MIN_H), scale);
        return LRESULT(0);
    }
    match state(hwnd) {
        Some(w) => w.handle(msg, wparam, lparam).unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }),
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

impl Win {
    fn new(hwnd: HWND, dev: RenderDevice, scale: f32, accent: Rgba, tx: EventSender) -> Result<Win> {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let content = c.CreateSpriteVisual()?;
        target.SetRoot(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        Ok(Win { hwnd, _target: target, content, surface, dev, tx, text: TextCache::default(), view: View::new(), hits: Vec::new(), sampler: None, finger: None, half: None, dragging: false, tracking: false, scale, accent })
    }

    fn watch(&mut self, on: bool) {
        self.watch_past(on && self.view.page == Page::Past);
        self.watch_apps(on && self.view.page == Page::Apps);
    }

    fn watch_past(&mut self, on: bool) {
        unsafe {
            if on {
                SetTimer(Some(self.hwnd), TIMER_PAST, self.view.past.every(), None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_PAST);
            }
        }
        if on != self.view.past.reads() {
            self.view.past.show(on.then_some(&self.tx));
        }
    }

    fn watch_apps(&mut self, on: bool) {
        match (on, self.sampler.is_some()) {
            (true, false) => self.sampler = Some(Sampler::start_wide(self.tx.clone(), self.view.open.clone(), self.view.picked.clone())),
            (false, true) => {
                self.view.paused = false;
                if let Some(s) = self.sampler.take() {
                    s.stop();
                }
            }
            _ => {}
        }
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE if wparam.0 as u32 == SIZE_MINIMIZED => self.watch(false),
            WM_SIZE => {
                self.layout();
                self.watch(true);
            }
            WM_DPICHANGED => {
                self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
                let r = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_ACTIVATE => {
                if wparam.0 as u32 & 0xFFFF == WA_INACTIVE {
                    self.view.find.let_go();
                    self.redraw();
                }
                return None;
            }
            WM_CHAR => {
                if let Some(c) = crate::app::joined(&mut self.half, wparam.0 as u16) {
                    self.on_char(c);
                }
            }
            WM_KEYDOWN => return self.on_key(VIRTUAL_KEY(wparam.0 as u16)).then_some(LRESULT(0)),
            WM_LBUTTONDOWN => {
                let at = self.dip(lparam);
                self.finger = None;
                self.view.ptr = Pointer { at: Some(at), down: true };
                if touch::from_finger() {
                    self.finger = Some((at, at.1, false));
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    self.redraw();
                } else {
                    self.on_down(at);
                }
            }
            WM_MOUSEMOVE if self.dragging => {
                let (x, _) = self.dip(lparam);
                if self.view.past.drag(x) {
                    self.redraw();
                }
            }
            WM_MOUSEMOVE if self.finger.is_some() => {
                let (x, y) = self.dip(lparam);
                if let Some(((sx, sy), last, moved)) = self.finger.as_mut() {
                    *moved = *moved || touch::is_drag(x - *sx, y - *sy);
                    if *moved {
                        match self.view.page {
                            Page::Past if self.view.past.in_plot((*sx, *sy)) => {
                                self.view.past.drag(x);
                            }
                            Page::Past => self.view.past.slide(*last - y, Some((*sx, *sy))),
                            Page::Apps => self.view.scroll -= y - *last,
                        }
                        *last = y;
                        self.view.ptr = Pointer::default();
                        self.redraw();
                    }
                }
            }
            WM_LBUTTONUP if self.finger.is_some() => {
                let finger = self.finger.take();
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.view.ptr = Pointer::default();
                match finger {
                    Some((at, _, false)) => self.on_down(at),
                    _ => self.redraw(),
                }
            }
            WM_LBUTTONUP if self.dragging => {
                self.view.ptr.down = false;
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.redraw();
            }
            WM_CAPTURECHANGED => (self.finger, self.dragging) = (None, false),
            WM_TIMER if wparam.0 == TIMER_PAST => {
                if self.view.past.follows() {
                    self.view.past.ask(chrono::Utc::now().timestamp());
                }
            }
            WM_TIMER if wparam.0 == TIMER_ASKED => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_ASKED);
                }
                self.redraw();
            }
            WM_MOUSEMOVE => self.on_hover(self.dip(lparam)),
            WM_LBUTTONUP => {
                if self.view.ptr.down {
                    self.view.ptr.down = false;
                    self.redraw();
                }
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.view.ptr = Pointer::default();
                self.redraw();
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
                match self.view.page {
                    Page::Past => self.view.past.wheel(delta / 120.0, self.view.ptr.at),
                    Page::Apps => self.view.scroll -= delta / 120.0 * WHEEL_STEP,
                }
                self.redraw();
            }
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        let x = x / self.scale;
        (if crate::i18n::rtl() { self.view.size.0 - x } else { x }, y / self.scale)
    }

    fn under(&self, at: Option<(f32, f32)>) -> Option<usize> {
        let (x, y) = at?;
        self.hits.iter().rposition(|(r, _)| r.contains(x, y))
    }

    fn on_hover(&mut self, at: (f32, f32)) {
        if touch::from_finger() {
            return;
        }
        if !self.tracking {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
        }
        let was = (self.under(self.view.ptr.at), self.view.stands_still());
        self.view.ptr.at = Some(at);
        if (self.under(Some(at)), self.view.stands_still()) != was {
            self.redraw();
        }
    }

    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let (pw, ph) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if let Err(e) = self.resize(pw, ph) {
            log::debug(&format!("task window resize failed: {e}"));
            return;
        }
        self.view.size = (pw / self.scale, ph / self.scale);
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
        let theme = theme(self.accent);
        let mut hits = Vec::new();
        let blur = crate::render::blur_behind();
        for _ in 0..2 {
            hits.clear();
            let view = &self.view;
            let done = draw_on(&self.surface, &self.dev.dwrite, &self.text, &theme, self.scale, |p| {
                if crate::i18n::rtl() {
                    p.mirror(view.size.0);
                }
                view.draw(p, !blur, &mut hits);
            });
            if let Err(e) = done {
                log::debug(&format!("task window draw failed: {e}"));
            }
            if !self.view.clamp_scroll() {
                break;
            }
        }
        self.hits = hits;
    }

    fn on_char(&mut self, c: char) {
        if self.view.page != Page::Apps {
            return;
        }
        let v = &mut self.view;
        if !v.find.active() {
            if c.is_control() || c.is_whitespace() {
                return;
            }
            v.find.focus(self.hwnd);
        }
        match c {
            '\r' | '\t' => {}
            '\u{1b}' => return,
            c => v.find.on_char(c, self.hwnd),
        }
        v.scroll = 0.0;
        self.redraw();
    }

    fn on_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let v = &mut self.view;
        if v.page == Page::Past {
            match key {
                VK_LEFT | VK_RIGHT => v.past.step(key == VK_RIGHT),
                VK_PRIOR | VK_NEXT => v.past.page(key == VK_NEXT),
                VK_HOME | VK_END => v.past.end(key == VK_END),
                VK_ESCAPE => return v.past.back() && self.redrawn(),
                _ => return false,
            }
            self.redraw();
            return true;
        }
        match key {
            VK_ESCAPE if endtask::target(&v.ending.state).is_some() => v.ending.cancel(),
            VK_ESCAPE if !v.find.text.is_empty() => v.find.text.clear(),
            VK_ESCAPE if v.find.active() => v.find.let_go(),
            VK_UP | VK_DOWN => {
                v.step(key == VK_DOWN);
                self.show();
            }
            VK_LEFT | VK_RIGHT if !v.find.active() => {
                let Some(k) = v.picked.clone() else { return false };
                if v.open.contains(&k) != (key == VK_RIGHT) {
                    v.flip(&k);
                    self.show();
                }
            }
            VK_DELETE if !v.find.active() => v.ask_end(),
            _ => return false,
        }
        self.redraw();
        true
    }

    fn redrawn(&mut self) -> bool {
        self.redraw();
        true
    }

    fn hold(&mut self, on: bool) {
        self.view.paused = on;
        if let Some(s) = &self.sampler {
            s.hold(on);
        }
    }

    fn show(&self) {
        if let Some(s) = &self.sampler {
            s.show(&self.view.open, self.view.picked.as_deref());
        }
    }

    fn on_down(&mut self, at: (f32, f32)) {
        let hit = self.under(Some(at)).map(|i| self.hits[i].1.clone());
        let v = &mut self.view;
        if hit != Some(Hit::Find) && v.find.active() {
            v.find.let_go();
        }
        let Some(hit) = hit else {
            self.redraw();
            return;
        };
        match hit {
            Hit::Page(to) => {
                v.page = to;
                v.find.let_go();
                self.watch(true);
            }
            Hit::Past(hit) => {
                let (plot, other) = (hit == page::Hit::Plot, matches!(hit, page::Hit::Long(_) | page::Hit::Closer));
                let asks = v.past.press(hit, at.0);
                unsafe {
                    if asks {
                        SetTimer(Some(self.hwnd), TIMER_ASKED, ASKED_MS, None);
                    }
                    if other {
                        SetTimer(Some(self.hwnd), TIMER_PAST, v.past.every(), None);
                    }
                    if plot && self.finger.is_none() && !touch::from_finger() {
                        SetCapture(self.hwnd);
                        self.dragging = true;
                    }
                }
            }
            Hit::Sort(c) => (v.sort, v.scroll) = (c, 0.0),
            Hit::Row(key) => {
                v.pick(&key);
                self.show();
            }
            Hit::Arrow(key) => {
                v.flip(&key);
                self.show();
            }
            Hit::Group(i) => v.shut[i] = !v.shut[i],
            Hit::Find => v.find.focus(self.hwnd),
            Hit::End => v.ask_end(),
            Hit::Confirm => v.ending.confirm(now_ms()),
            Hit::Force => v.ending.force(now_ms()),
            Hit::Cancel => v.ending.cancel(),
            Hit::Folder(path) => crate::search::shell::show_in_folder(&path),
            Hit::Saving(on) => {
                v.refused = !look::set_saving(&v.chosen_procs(), on);
                self.show();
            }
            Hit::Priority(to) => {
                v.refused = !look::set_priority(&v.chosen_procs(), to);
                self.show();
            }
            Hit::Pause => {
                let on = !v.paused;
                self.hold(on);
            }
            Hit::Own => endtask::open_task_manager(),
        }
        self.redraw();
    }
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn theme(accent: Rgba) -> Theme {
    Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
}

fn minutes_since(since: u64, now_unix: i64) -> u64 {
    const TO_1970: i64 = 11_644_473_600;
    (now_unix + TO_1970 - (since / 10_000_000) as i64).max(0) as u64 / 60
}

pub struct Figure {
    pub column: Column,
    pub name: &'static str,
    pub w: f32,
}

pub fn figures(w: f32, apart: bool) -> Vec<Figure> {
    let mut all = vec![
        Figure { column: Column::Cpu, name: k!("Processor"), w: 84.0 },
        Figure { column: Column::Memory, name: k!("Memory"), w: 84.0 },
        Figure { column: Column::Gpu, name: k!("Graphics card"), w: 104.0 },
    ];
    let two = [Figure { column: Column::Read, name: k!("Read"), w: 90.0 }, Figure { column: Column::Written, name: k!("Written"), w: 90.0 }];
    if apart && NAME_LEAST + all.iter().chain(&two).map(|f| f.w).sum::<f32>() <= w {
        all.extend(two);
    } else {
        all.push(Figure { column: Column::Disk, name: k!("Disk"), w: 94.0 });
    }
    let mut room = w - NAME_LEAST;
    all.into_iter()
        .take_while(|f| {
            room -= f.w;
            room >= 0.0
        })
        .collect()
}

enum Line<'a> {
    Group(usize, usize, Use),
    App(&'a AppRow),
    Part(&'a Part),
}

impl View {
    fn new() -> View {
        View {
            page: Page::Apps,
            past: Past::default(),
            sample: None,
            minutes: Minutes::default(),
            find: Field::default(),
            sort: Column::Cpu,
            open: HashSet::new(),
            shut: [false, false, true],
            picked: None,
            more: None,
            ending: Ending::default(),
            refused: false,
            paused: false,
            scroll: 0.0,
            order: RefCell::default(),
            list: Cell::new(RectF { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }),
            all: Cell::new(0.0),
            ptr: Pointer::default(),
            size: (0.0, 0.0),
        }
    }

    fn take(&mut self, s: &SystemSample) -> bool {
        let gone = self.ending.tick(now_ms());
        self.minutes.record(s);
        if self.picked.as_ref().is_some_and(|k| !s.apps.iter().any(|a| a.key == *k)) {
            self.picked = None;
        }
        self.more = s.picked.clone();
        self.sample = Some(s.clone());
        gone
    }

    fn row(&self, key: &str) -> Option<&AppRow> {
        self.sample.as_ref()?.apps.iter().find(|r| r.key == key)
    }

    fn chosen(&self) -> Option<&AppRow> {
        self.row(self.picked.as_deref()?)
    }

    fn chosen_procs(&self) -> Vec<super::calc::ProcId> {
        self.chosen().map(|r| r.procs.clone()).unwrap_or_default()
    }

    fn pick(&mut self, key: &str) {
        if self.picked.as_deref() == Some(key) {
            self.flip(key);
            return;
        }
        self.picked = Some(key.into());
        self.more = None;
        self.refused = false;
        if !matches!(self.ending.state, EndState::Closing { .. }) {
            self.ending.cancel();
        }
    }

    fn flip(&mut self, key: &str) {
        if self.row(key).is_some_and(|r| r.procs.len() > 1) && !self.open.remove(key) {
            self.open.insert(key.into());
        }
    }

    fn ask_end(&mut self) {
        if let Some(r) = self.chosen().filter(|r| !r.protected && !r.admin) {
            let (key, procs) = (r.key.clone(), r.procs.clone());
            self.ending.ask(&key, procs);
        }
    }

    fn stands_still(&self) -> bool {
        let over = self.ptr.at.is_some_and(|(x, y)| self.list.get().contains(x, y));
        over || endtask::target(&self.ending.state).is_some()
    }

    fn lines(&self) -> Vec<Line<'_>> {
        let Some(s) = &self.sample else { return Vec::new() };
        let still = self.stands_still();
        let typed = self.find.text.trim();
        let mut order = self.order.borrow_mut();
        let mut out = Vec::new();
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            let rows = arrange(&s.apps, kind, typed, self.sort, still.then_some(order[i].as_slice()));
            order[i] = rows.iter().map(|r| s.apps[*r].key.clone()).collect();
            if rows.is_empty() {
                continue;
            }
            out.push(Line::Group(i, rows.len(), Use::sum(rows.iter().map(|r| Use::of(&s.apps[*r])))));
            if self.shut[i] && typed.is_empty() {
                continue;
            }
            for r in rows {
                let app = &s.apps[r];
                out.push(Line::App(app));
                if self.open.contains(&app.key) {
                    out.extend(app.parts.iter().map(Line::Part));
                }
            }
        }
        out
    }

    fn step(&mut self, down: bool) {
        let keys: Vec<(usize, String)> = self.lines().iter().enumerate().filter_map(|(i, l)| if let Line::App(a) = l { Some((i, a.key.clone())) } else { None }).collect();
        let at = self.picked.as_ref().and_then(|p| keys.iter().position(|(_, k)| k == p));
        let to = match (at, down) {
            (None, _) => 0,
            (Some(i), true) => (i + 1).min(keys.len().saturating_sub(1)),
            (Some(i), false) => i.saturating_sub(1),
        };
        let Some((line, key)) = keys.get(to).cloned() else { return };
        if at != Some(to) {
            self.pick(&key);
        }
        let (y, view) = (line as f32 * ROW_H, self.list.get().h);
        self.scroll = self.scroll.min(y).max(y + ROW_H - view);
    }

    fn clamp_scroll(&mut self) -> bool {
        if self.page == Page::Past {
            return self.past.clamp_scroll();
        }
        let to = self.scroll.clamp(0.0, (self.all.get() - self.list.get().h).max(0.0));
        std::mem::replace(&mut self.scroll, to) != to
    }

    fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        self.draw_sidebar(p, hits);
        let area = RectF { x: SIDEBAR_W + PAD, y: 0.0, w: w - SIDEBAR_W - 2.0 * PAD, h };
        if self.page == Page::Past {
            let mut own = Vec::new();
            self.past.draw(p, &self.ptr, area, &mut own);
            self.past.draw_side(p, &self.ptr, RectF { x: 14.0, y: 0.0, w: SIDEBAR_W - 28.0, h: h - 16.0 }, &mut own);
            hits.extend(own.into_iter().map(|(r, hit)| (r, Hit::Past(hit))));
            return;
        }
        let title = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
        p.text(tr("Apps"), RectF { y: TITLE_Y, h: 38.0, w: area.w - FIND_W - 16.0, ..area }, &title);
        self.draw_find(p, RectF { x: area.x + area.w - FIND_W, y: TITLE_Y + 2.0, w: FIND_W, h: FIND_H }, hits);
        let Some(s) = &self.sample else {
            let st = TextStyle { size: 14.0, color: faint(0xA0), align: Align::Center, ..TextStyle::default() };
            p.text(tr("Measuring…"), RectF { y: CARDS_Y, h: h - CARDS_Y, ..area }, &st);
            self.list.set(RectF { h: 0.0, ..area });
            return;
        };
        self.draw_cards(p, RectF { y: CARDS_Y, h: CARD_H, ..area }, s);
        let top = CARDS_Y + CARD_H + GAP;
        let below = RectF { y: top, h: h - top - 16.0, ..area };
        self.draw_list(p, RectF { w: area.w - MORE_W - GAP, ..below }, s, hits);
        self.draw_more(p, RectF { x: area.x + area.w - MORE_W, w: MORE_W, ..below }, hits);
    }

    fn draw_sidebar(&self, p: &mut Painter, hits: &mut Vec<(RectF, Hit)>) {
        draw_brand(p, tr("Task Manager"));
        let item = RectF { x: 8.0, y: CARDS_Y, w: SIDEBAR_W - 16.0, h: 36.0 };
        let mut pages = vec![(Page::Apps, NPU, '\u{E9D9}', tr("Apps"))];
        if !STORE {
            pages.push((Page::Past, DISK, '\u{E81C}', tr("History")));
        }
        for (i, (page, colour, glyph, name)) in pages.into_iter().enumerate() {
            let r = RectF { y: item.y + i as f32 * 40.0, ..item };
            nav_item(p, r, self.ptr.look(r), self.page == page, colour, glyph, name, 0.0);
            hits.push((r, Hit::Page(page)));
        }
        if self.page != Page::Apps {
            return;
        }

        let small = TextStyle { size: 12.0, color: faint(0x9A), ..TextStyle::default() };
        let up = trf("The PC is on for {}", &[&crate::upkeep::span(now_ms() / 60_000)]);
        let b = RectF { x: 14.0, y: self.size.1 - 46.0, w: SIDEBAR_W - 28.0, h: 30.0 };
        widgets::button_in(p, &self.ptr, b, tr("Windows' Task Manager"));
        hits.push((b, Hit::Own));
        let b = RectF { y: b.y - 38.0, ..b };
        widgets::button_in(p, &self.ptr, b, if self.paused { tr("Go on measuring") } else { tr("Hold the figures") });
        hits.push((b, Hit::Pause));
        p.text(&up, RectF { x: 16.0, y: b.y - 26.0, w: SIDEBAR_W - 28.0, h: 18.0 }, &small);
    }

    fn draw_find(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let active = self.find.active();
        let look = self.ptr.look(r);
        p.round_rect(r, r.h / 2.0, lit(if active { 0x14 } else { 0x0F }, look));
        if active {
            let a = p.theme.accent;
            p.round_rect_stroke(r, r.h / 2.0, 1.5, a);
        }
        p.line_icon(LineIcon::Search, RectF { x: r.x + 10.0, w: 18.0, ..r }, 15.0, faint(0xA8));
        self.find.draw(p, RectF { x: r.x + 36.0, w: r.w - 52.0, ..r }, tr("Find an app"), 13.5);
        hits.push((r, Hit::Find));
    }

    fn draw_cards(&self, p: &mut Painter, a: RectF, s: &SystemSample) {
        let (m, x) = (&self.minutes.all, &s.sensors);
        let whole = |v: f32| percent(format!("{v:.0}"));
        let gib = (1024 * MIB) as f64;
        let heat = measured(&[(x.gpu_temp.or(s.gpu_temp_c.map(f64::from)), "°C"), (x.gpu_power, "W")]);
        let disks = x.disks.iter().map(|(n, t)| format!("{n}: {}", measured(&[(Some(*t), "°C")]))).collect::<Vec<_>>().join(" \u{00B7} ");
        let mut cards = vec![
            (k!("Processor"), whole(s.cpu), measured(&[(x.cpu_temp, "°C"), (x.cpu_power, "W"), (x.cpu_clock, "GHz")]), CPU, m.cpu.parts(1.0)),
            (k!("Memory"), whole(s.mem_part() * 100.0), trf("{} of {} GB", &[&decimal(s.mem_used as f64 / gib, 1), &decimal((s.mem_total as f64 / gib).ceil(), 0)]), MEMORY, m.mem.parts(1.0)),
            (k!("Graphics card"), s.gpu.map_or("\u{2013}".into(), whole), heat, GRAPHICS, m.gpu.parts(1.0)),
        ];
        if let Some(npu) = s.npu {
            cards.push((k!("NPU"), whole(npu), String::new(), NPU, m.npu.parts(1.0)));
        }
        cards.push((k!("Disk"), fmt_rate(s.disk_bps), disks, DISK, m.disk.parts(RATE_FLOOR)));
        cards.push((k!("Network"), format!("\u{2193} {}", fmt_rate(s.down_bps)), format!("\u{2191} {}", fmt_rate(s.up_bps)), NETWORK, m.net.parts(RATE_FLOOR)));
        let n = cards.len() as f32;
        let w = (a.w - GAP * (n - 1.0)) / n;
        let name = TextStyle { size: 12.5, color: faint(0xC0), ..TextStyle::default() };
        let small = TextStyle { size: 12.0, color: faint(0xAA), ..TextStyle::default() };
        let strong = |size| TextStyle { size, weight: 600, color: WHITE, align: Align::Right, ..TextStyle::default() };
        let beside = [16.0, 14.5].into_iter().find(|size| cards.iter().all(|c| p.text_width(tr(c.0), &name) + p.text_width(&c.1, &strong(*size)) + 8.0 <= w - 24.0));
        for (i, (label, value, mut note, colour, values)) in cards.into_iter().enumerate() {
            let r = RectF { x: a.x + i as f32 * (w + GAP), w, ..a };
            widgets::card(p, r);
            let from = if beside.is_some() { 48.0 } else { 58.0 };
            let chart = RectF { x: r.x + 1.0, y: r.y + from, w: r.w - 2.0, h: r.h - from - 2.0 };
            p.push_clip(chart);
            p.area_chart(&values, HISTORY, RectF { x: chart.x, y: chart.y + 3.0, w: chart.w, h: chart.h - 3.0 }, colour);
            p.pop_clip();
            while p.text_width(&note, &small) > w - 24.0 {
                let Some(at) = note.rfind(" \u{00B7} ") else { break };
                note.truncate(at);
            }
            let line = RectF { x: r.x + 12.0, y: r.y + 8.0, w: r.w - 24.0, h: 20.0 };
            match beside {
                Some(size) => {
                    let vw = p.text_width(&value, &strong(size)).ceil() + 1.0;
                    p.text(&value, line, &strong(size));
                    p.text(tr(label), RectF { w: line.w - vw - 6.0, ..line }, &name);
                    p.text(&note, RectF { y: r.y + 28.0, h: 17.0, ..line }, &small);
                }
                None => {
                    p.text(tr(label), RectF { y: r.y + 5.0, h: 17.0, ..line }, &name);
                    p.text(&value, RectF { y: r.y + 21.0, h: 19.0, ..line }, &TextStyle { align: Align::Left, ..strong(15.0) });
                    p.text(&note, RectF { y: r.y + 40.0, h: 16.0, ..line }, &small);
                }
            }
        }
    }

    fn draw_list(&self, p: &mut Painter, a: RectF, s: &SystemSample, hits: &mut Vec<(RectF, Hit)>) {
        widgets::card(p, a);
        let figures = figures(a.w, false);
        let lines = self.lines();
        let still = self.stands_still();
        let accent = p.theme.accent;
        let head = |on: bool, align| TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color: if on { accent } else { faint(0xB0) }, align, ..TextStyle::default() };
        let mut right = a.x + a.w;
        for f in figures.iter().rev() {
            let r = RectF { x: right - f.w, y: a.y, w: f.w, h: HEAD_H };
            let on = self.sort == f.column;
            let st = head(on, Align::Right);
            let words = RectF { w: r.w - 12.0, ..r };
            p.text(tr(f.name), words, &st);
            if on {
                let w = p.text_width(tr(f.name), &st).ceil();
                let at = RectF { x: words.x + words.w - w - 16.0, w: 13.0, ..r };
                if at.x >= r.x - 8.0 {
                    p.icon(if still { '\u{E769}' } else { '\u{E70D}' }, at, 9.0, p.theme.accent);
                }
            }
            hits.push((r, Hit::Sort(f.column)));
            right -= f.w;
        }
        let r = RectF { x: a.x, y: a.y, w: right - a.x, h: HEAD_H };
        p.text(tr("Name"), RectF { x: r.x + 16.0, w: r.w - 20.0, ..r }, &head(self.sort == Column::Name, Align::Left));
        hits.push((r, Hit::Sort(Column::Name)));

        let view = RectF { y: a.y + HEAD_H, h: a.h - HEAD_H - 4.0, ..a };
        self.list.set(view);
        self.all.set(lines.len() as f32 * ROW_H);
        if lines.is_empty() {
            let st = TextStyle { size: 13.5, color: faint(0xA0), align: Align::Center, ..TextStyle::default() };
            p.text(tr("No app matches"), RectF { h: 80.0, ..view }, &st);
        }
        p.push_clip(view);
        let first = (self.scroll / ROW_H).max(0.0) as usize;
        let begin = hits.len();
        for (i, line) in lines.iter().enumerate().skip(first).take((view.h / ROW_H) as usize + 2) {
            let r = RectF { y: view.y + i as f32 * ROW_H - self.scroll, h: ROW_H, ..view };
            self.draw_line(p, r, line, &figures, s, hits);
        }
        p.pop_clip();
        for (r, _) in &mut hits[begin..] {
            let bottom = (r.y + r.h).min(view.y + view.h);
            r.y = r.y.max(view.y);
            r.h = (bottom - r.y).max(0.0);
        }
        hits.retain(|(r, _)| r.h > 0.0);
        let all = self.all.get();
        if all > view.h {
            let h = (view.h * view.h / all).max(28.0);
            let y = view.y + (view.h - h) * (self.scroll / (all - view.h)).clamp(0.0, 1.0);
            p.round_rect(RectF { x: a.x + a.w - 5.0, y, w: 3.0, h }, 1.5, faint(0x50));
        }
    }

    fn draw_line(&self, p: &mut Painter, r: RectF, line: &Line, figures: &[Figure], s: &SystemSample, hits: &mut Vec<(RectF, Hit)>) {
        let uses = match line {
            Line::Group(_, _, u) => *u,
            Line::App(a) => Use::of(a),
            Line::Part(part) => part.uses,
        };
        let group = matches!(line, Line::Group(..));
        let (mut on, mut name) = (false, String::new());
        let mut x = r.x + NAME_X;
        let count;
        match line {
            Line::Group(i, n, _) => {
                name = Kind::ALL[*i].name().into();
                count = *n;
                x = r.x + 34.0;
                p.round_rect(r, 0.0, lit(0x0A, self.ptr.look(r)));
                let shut = self.shut[*i] && self.find.text.trim().is_empty();
                self.arrow(p, r, !shut);
                hits.push((r, Hit::Group(*i)));
            }
            Line::App(a) => {
                on = self.picked.as_deref() == Some(a.key.as_str());
                name.clone_from(&a.display);
                count = a.procs.len();
                hits.push((r, Hit::Row(a.key.clone())));
            }
            Line::Part(part) => {
                name.clone_from(&part.name);
                count = part.count;
            }
        }
        let look = if matches!(line, Line::Part(_)) { Look::Idle } else { self.ptr.look(r) };
        if on {
            let a = p.theme.accent;
            p.round_rect(r, 0.0, Rgba(a.0, a.1, a.2, 0x30));
            p.round_rect(RectF { w: 3.0, ..r }, 0.0, a);
        } else if look != Look::Idle && !group {
            p.round_rect(r, 0.0, faint(0x08));
        }

        let mut right = r.x + r.w;
        for f in figures.iter().rev() {
            let cell = RectF { x: right - f.w, w: f.w, ..r };
            let mem = uses.mem as f32 / s.mem_total.max(1) as f32;
            let (words, part, colour) = match f.column {
                Column::Cpu => (percent(decimal(f64::from(uses.cpu), 1)), uses.cpu / 100.0, CPU),
                Column::Memory => (fmt_mem(uses.mem), mem, MEMORY),
                Column::Gpu => (uses.gpu.map_or("\u{2013}".into(), |g| percent(format!("{g:.0}"))), uses.gpu.unwrap_or(0.0) / 100.0, GRAPHICS),
                _ => (uses.disk.map_or("\u{2013}".into(), fmt_rate), uses.disk.unwrap_or(0) as f32 / DISK_FULL, DISK),
            };
            if !group {
                p.round_rect(cell, 0.0, tint(colour, part));
            }
            let quiet = group || part < 0.0005;
            p.text(&words, RectF { w: cell.w - 12.0, ..cell }, &TextStyle { size: 13.0, color: faint(if quiet { 0x9C } else { 0xFF }), align: Align::Right, ..TextStyle::default() });
            right -= f.w;
        }

        if let Line::App(a) = line {
            let icon = RectF { x: r.x + 30.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON };
            match a.exe_path.as_deref().and_then(app_icons::get) {
                Some(bmp) => p.image(&bmp, icon, 4.0),
                None => p.line_icon(LineIcon::Apps, icon, 16.0, faint(0x90)),
            }
            if count > 1 {
                let at = RectF { x: r.x + 6.0, w: 24.0, ..r };
                self.arrow(p, r, self.open.contains(&a.key));
                hits.push((at, Hit::Arrow(a.key.clone())));
            }
        }
        let room = right - x - 8.0;
        let st = TextStyle { size: 13.5, weight: if group { 600 } else { 400 }, color: faint(if matches!(line, Line::Part(_)) { 0xCC } else { 0xFF }), ..TextStyle::default() };
        let small = TextStyle { size: 12.5, color: faint(0x94), ..TextStyle::default() };
        let many = if count > 1 || group { count.to_string() } else { String::new() };
        let many_w = if many.is_empty() { 0.0 } else { p.text_width(&many, &small).ceil() + 9.0 };
        let mark = match line {
            Line::App(a) if a.hung => Some((tr("Doesn't answer"), MIND)),
            Line::App(a) if a.admin => Some((tr("Administrator"), faint(0xC0))),
            _ => None,
        };
        let mark_st = |c| TextStyle { size: 11.5, color: c, align: Align::Center, ..TextStyle::default() };
        let mark_w = mark.map_or(0.0, |(m, c)| p.text_width(m, &mark_st(c)).ceil() + 25.0);
        let mark_w = if room - many_w - mark_w < 70.0 { 0.0 } else { mark_w };
        let w = (p.text_width(&name, &st).ceil() + 1.0).min(room - many_w - mark_w).max(0.0);
        p.text(&name, RectF { x, w, ..r }, &st);
        p.text(&many, RectF { x: x + w + 8.0, w: many_w, ..r }, &small);
        if let Some((m, c)) = mark.filter(|_| mark_w > 0.0) {
            let pill = RectF { x: x + w + many_w + 9.0, y: r.y + 7.0, w: mark_w - 11.0, h: r.h - 14.0 };
            p.round_rect(pill, pill.h / 2.0, Rgba(c.0, c.1, c.2, 0x24));
            p.text(m, pill, &mark_st(c));
        }
    }

    fn arrow(&self, p: &mut Painter, r: RectF, open: bool) {
        p.icon(if open { '\u{E70D}' } else { '\u{E76C}' }, RectF { x: r.x + 8.0, w: 18.0, ..r }, 9.0, faint(0xA8));
    }

    fn draw_more(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        widgets::card(p, a);
        let inner = RectF { x: a.x + 16.0, y: a.y + 16.0, w: a.w - 32.0, h: a.h - 32.0 };
        let Some(app) = self.chosen() else {
            let st = TextStyle { size: 13.0, color: faint(0xA0), align: Align::Center, ..TextStyle::default() };
            p.text(tr("Choose an app"), RectF { h: 60.0, y: a.y + (a.h - 60.0) / 2.0, ..inner }, &st);
            return;
        };
        let icon = RectF { w: 38.0, h: 38.0, ..inner };
        match app.exe_path.as_deref().and_then(app_icons::get) {
            Some(bmp) => p.scaled_image(&bmp, icon),
            None => p.line_icon(LineIcon::Apps, icon, 30.0, faint(0x90)),
        }
        let name = RectF { x: inner.x + 50.0, w: inner.w - 50.0, ..inner };
        p.text(&app.display, RectF { h: 21.0, ..name }, &TextStyle { size: 15.5, weight: 600, color: WHITE, ..TextStyle::default() });
        p.text(&app.key, RectF { y: inner.y + 21.0, h: 17.0, ..name }, &TextStyle { size: 12.0, color: faint(0xA0), ..TextStyle::default() });

        let bottom = self.draw_end(p, inner, app, hits);
        let words = TextStyle { size: 12.5, color: faint(0xB4), ..TextStyle::default() };
        let value = TextStyle { size: 12.5, color: WHITE, align: Align::Right, ..TextStyle::default() };
        let mut y = inner.y + 52.0;
        let rest = 3.0 * 22.0 + 34.0 + 62.0 + 16.0;
        let charts = [(k!("Processor"), percent(decimal(f64::from(app.cpu), 1)), CPU), (k!("Memory"), fmt_mem(app.mem), MEMORY)];
        for (i, (label, now, colour)) in charts.into_iter().enumerate() {
            if y + 72.0 + rest > bottom {
                break;
            }
            let line = RectF { y, h: 18.0, ..inner };
            p.text(&trf("{}, last minute", &[&tr(label)]), line, &words);
            p.text(&now, line, &value);
            let r = RectF { y: y + 21.0, h: 42.0, ..inner };
            p.round_rect(r, R_CONTROL, faint(0x07));
            if let Some((cpu, mem)) = self.minutes.apps.get(&app.key) {
                let values = if i == 0 { cpu.parts(0.1) } else { mem.parts(0.0) };
                p.push_clip(r);
                p.area_chart(&values, HISTORY, RectF { y: r.y + 4.0, h: r.h - 4.0, ..r }, colour);
                p.pop_clip();
            }
            y += 72.0;
        }
        let more = self.more.as_ref().filter(|m| m.key == app.key);
        let since = more.filter(|m| m.since > 0).map(|m| crate::upkeep::span(minutes_since(m.since, chrono::Local::now().timestamp())));
        for (label, v) in [(k!("Processes"), Some(app.procs.len().to_string())), (k!("Open for"), since), (k!("Made by"), more.and_then(|m| m.maker.clone()))] {
            let line = RectF { y, h: 20.0, ..inner };
            let w = p.text_width(tr(label), &words).ceil() + 10.0;
            p.text(tr(label), line, &words);
            p.text(v.as_deref().unwrap_or("\u{2013}"), RectF { x: line.x + w, w: line.w - w, ..line }, &value);
            y += 22.0;
        }
        y += 6.0;
        let set = more.map(|m| m.set).unwrap_or_default();
        if y + 96.0 > bottom || app.kind == Kind::Windows || app.protected || app.admin {
            return;
        }
        let closed = more.is_some() && set == look::Set::default();
        let r = RectF { y, h: 28.0, ..inner };
        let on = set.saving.unwrap_or(false);
        let can = set.saving.is_some();
        p.text(tr("Efficiency mode"), RectF { w: r.w - 50.0, ..r }, &TextStyle { size: 13.0, color: faint(if can { 0xFF } else { 0x70 }), ..TextStyle::default() });
        if can {
            widgets::switch_as(p, r.x + r.w, r.y + r.h / 2.0, on, self.ptr.look(r));
            hits.push((r, Hit::Saving(!on)));
        }
        y += 34.0;
        let can = set.priority.is_some();
        p.text(tr("Priority"), RectF { y, h: 18.0, ..inner }, &TextStyle { size: 13.0, color: faint(if can { 0xFF } else { 0x70 }), ..TextStyle::default() });
        if can {
            self.draw_priority(p, RectF { y: y + 22.0, h: 32.0, ..inner }, set.priority, hits);
        }
        let at = if closed { y + 22.0 } else { y + 58.0 };
        if (self.refused || closed) && at + 20.0 < bottom {
            p.text(tr("Windows doesn't let it be changed"), RectF { y: at, h: 18.0, ..inner }, &TextStyle { size: 12.0, color: TROUBLE, ..TextStyle::default() });
        }
    }

    fn draw_priority(&self, p: &mut Painter, r: RectF, now: Option<Priority>, hits: &mut Vec<(RectF, Hit)>) {
        p.round_rect(r, R_CONTROL, faint(0x0B));
        let w = (r.w - 6.0) / 3.0;
        for (i, to) in Priority::ALL.into_iter().enumerate() {
            let s = RectF { x: r.x + 3.0 + i as f32 * w, y: r.y + 3.0, w, h: r.h - 6.0 };
            let on = now == Some(to);
            if on {
                p.round_rect(s, 3.0, faint(0x18));
                p.round_rect(RectF { x: s.x + s.w / 2.0 - 8.0, y: s.y + s.h - 4.0, w: 16.0, h: 3.0 }, 1.5, p.theme.accent);
            } else if self.ptr.look(s) != Look::Idle {
                p.round_rect(s, 3.0, faint(0x0A));
            }
            let name = tr(match to {
                Priority::Low => k!("Low"),
                Priority::Normal => k!("Normal"),
                Priority::High => k!("High"),
            });
            p.text(name, RectF { y: s.y - 1.0, ..s }, &TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color: faint(if on { 0xFF } else { 0xC8 }), align: Align::Center, ..TextStyle::default() });
            hits.push((s, Hit::Priority(to)));
        }
    }

    fn draw_end(&self, p: &mut Painter, a: RectF, app: &AppRow, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        const H: f32 = 34.0;
        let mut y = a.y + a.h - H;
        let button = |p: &mut Painter, r: RectF, label: &str, fill: Rgba, ink: Rgba| {
            p.round_rect(r, R_CONTROL, fill);
            p.text(label, r, &TextStyle { size: 13.0, weight: 600, color: ink, align: Align::Center, ..TextStyle::default() });
        };
        let ours = endtask::target(&self.ending.state) == Some(app.key.as_str());
        let row = RectF { y, h: H, ..a };
        let half = RectF { w: (a.w - 8.0) / 2.0, ..row };
        let other = RectF { x: half.x + half.w + 8.0, ..half };
        let red = |look| Rgba(DANGER.0, DANGER.1, DANGER.2, if look == Look::Idle { 0xD8 } else { 0xFF });
        let mut say = None;
        match &self.ending.state {
            EndState::Closing { .. } if ours => {
                button(p, row, tr("Closing…"), faint(0x0F), faint(0xA0));
            }
            EndState::Confirm { .. } if ours => {
                say = Some(tr("Unsaved work in it may be lost"));
                button(p, half, tr("End"), red(self.ptr.look(half)), WHITE);
                hits.push((half, Hit::Confirm));
                widgets::button_in(p, &self.ptr, other, tr("Cancel"));
                hits.push((other, Hit::Cancel));
            }
            EndState::OfferForce { .. } if ours => {
                say = Some(tr("It doesn't close by itself"));
                button(p, half, tr("Force end"), red(self.ptr.look(half)), WHITE);
                hits.push((half, Hit::Force));
                widgets::button_in(p, &self.ptr, other, tr("Cancel"));
                hits.push((other, Hit::Cancel));
            }
            _ if app.protected => say = Some(tr("The PC needs it: it can't be ended")),
            _ if app.admin => say = Some(tr("Only an administrator may end it")),
            _ => {
                button(p, row, tr("End"), red(self.ptr.look(row)), WHITE);
                hits.push((row, Hit::End));
            }
        }
        if (app.protected || app.admin) && !ours {
            y += H;
        }
        if let Some(s) = say {
            y -= 22.0;
            p.text(s, RectF { y, h: 18.0, ..a }, &TextStyle { size: 12.0, color: if ours { TROUBLE } else { faint(0xA8) }, ..TextStyle::default() });
        }
        if let Some(path) = &app.exe_path {
            y -= H + 4.0;
            let r = RectF { y, h: H - 2.0, ..a };
            widgets::button_in(p, &self.ptr, r, tr("Show its file"));
            hits.push((r, Hit::Folder(path.clone())));
        }
        y - 8.0
    }
}

#[cfg(test)]
mod tests {
    use super::super::calc::{Moved, ProcId};
    use super::super::look::Set;
    use super::super::sampler::Sensors;
    use super::*;
    use crate::i18n::samples::made_up;
    use crate::ui::painter::shot;

    fn row(i: u32, name: &str, kind: Kind, n: u32, cpu: f32, mem: u64, gpu: f32, disk: f32) -> AppRow {
        AppRow {
            key: format!("{}.exe", name.to_lowercase()),
            display: name.into(),
            exe_path: Some(name.into()),
            procs: (0..n).map(|k| ProcId { pid: i * 100 + k, create_time: 1 }).collect(),
            cpu,
            mem: mem * MIB,
            gpu: Some(gpu),
            disk: Some(Moved { read: (disk * MIB as f32) as u64, wrote: 0 }),
            kind,
            ..AppRow::default()
        }
    }

    fn sample() -> SystemSample {
        use Kind::{App, Background};
        let mut apps = vec![
            row(1, made_up("Game"), App, 1, 31.4, 6480, 88.0, 2.1),
            row(2, made_up("Browser"), App, 14, 6.2, 2560, 3.0, 0.6),
            row(3, made_up("Photo editor"), App, 4, 3.8, 1890, 4.0, 0.0),
            row(4, made_up("Mail"), App, 6, 1.9, 612, 1.0, 0.1),
            row(5, made_up("Music"), App, 2, 0.9, 318, 0.0, 0.0),
            row(6, made_up("Notes"), App, 1, 0.3, 84, 0.0, 0.0),
            row(7, "HWiNFO", Background, 1, 0.2, 36, 0.0, 0.0),
            row(8, "Adareva", Background, 1, 0.1, 46, 1.0, 0.0),
        ];
        (apps[2].hung, apps[6].admin, apps[7].protected) = (true, true, true);
        let part = |name: &str, count, cpu, mem: u64, gpu| Part { name: tr(name).into(), count, uses: Use { cpu, mem: mem * MIB, gpu: Some(gpu), disk: Some(0) } };
        apps[1].parts = vec![part("Pages", 10, 3.9, 1810, 0.0), part("Graphics helper", 1, 1.4, 290, 3.0), part("The app itself", 1, 0.6, 280, 0.0), part("Extensions", 2, 0.3, 180, 0.0)];
        apps.extend((0..62).map(|i| row(100 + i, &format!("{} {i}", made_up("App")), Kind::Windows, 1, 0.0, 18, 0.0, 0.0)));
        SystemSample {
            cpu: 48.0,
            mem_used: 15_974 * MIB,
            mem_total: 32_600 * MIB,
            gpu: Some(97.0),
            disk_bps: 16 * MIB,
            down_bps: 15 * MIB,
            up_bps: 400 * 1024,
            sensors: Sensors { cpu_temp: Some(62.0), cpu_power: Some(118.0), cpu_clock: Some(5.2), gpu_temp: Some(71.0), gpu_power: Some(288.0), gpu_memory: Some(11.2), disks: vec![("C".into(), 41.0), ("D".into(), 44.0)] },
            apps,
            reading: true,
            wide: true,
            ..SystemSample::default()
        }
    }

    fn view() -> View {
        let mut v = View::new();
        v.size = (START_W, START_H);
        let game = format!("{}.exe", made_up("Game").to_lowercase());
        for i in 0..HISTORY {
            let mut s = sample();
            let w = |k: f32, base: f32, swing: f32| (base + swing * ((i as f32 * k).sin() + (i as f32 * k * 2.3).sin()) / 2.0).max(0.0);
            (s.cpu, s.gpu) = (w(0.35, 48.0, 14.0), Some(w(0.5, 90.0, 7.0)));
            (s.disk_bps, s.down_bps) = (w(0.6, 7e6, 7e6) as u64, w(0.4, 12e6, 4e6) as u64);
            s.apps[0].cpu = w(0.4, 28.0, 6.0);
            v.take(&s);
        }
        v.pick(&game);
        let since = ((chrono::Local::now().timestamp() + 11_644_473_600 - 125 * 60) as u64) * 10_000_000;
        v.open.insert(format!("{}.exe", made_up("Browser").to_lowercase()));
        v.take(&SystemSample { picked: Some(Picked { key: game, maker: Some(made_up("Studio").into()), since, set: Set { priority: Some(Priority::Normal), saving: Some(false) } }), ..sample() });
        v
    }

    fn drawn(name: &str, v: &mut View) -> Vec<(RectF, Hit)> {
        let (w, h) = v.size;
        let mut hits = Vec::new();
        for _ in 0..2 {
            hits.clear();
            shot::take(name, w as u32, h as u32, |p| {
                for (name, glyph, c) in [
                    ("Game", '\u{E7FC}', Rgba(0xE5, 0x48, 0x4D, 0xFF)),
                    ("Browser", '\u{E774}', Rgba(0x3B, 0x82, 0xF6, 0xFF)),
                    ("Photo editor", '\u{E91B}', Rgba(0xA8, 0x55, 0xF7, 0xFF)),
                    ("Music", '\u{E8D6}', Rgba(0xF9, 0x73, 0x55, 0xFF)),
                    ("Mail", '\u{E715}', Rgba(0x0E, 0xA5, 0xA5, 0xFF)),
                    ("Notes", '\u{E70B}', Rgba(0xEA, 0xB3, 0x08, 0xFF)),
                ] {
                    app_icons::put(made_up(name), shot::app_icon(p, 64, glyph, c));
                }
                v.draw(p, true, &mut hits);
            });
            if !v.clamp_scroll() {
                break;
            }
        }
        for (r, hit) in &hits {
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w + 0.5 && r.y + r.h <= h + 0.5, "{hit:?} is out of the window: {r:?}");
        }
        hits
    }

    #[test]
    #[ignore = "draws pictures"]
    fn picture_task_window() {
        shot::speak();
        let mut v = view();
        let hits = drawn("tasks-window", &mut v);
        for wanted in [Hit::End, Hit::Saving(true), Hit::Priority(Priority::High), Hit::Own, Hit::Pause, Hit::Find] {
            assert!(hits.iter().any(|(_, h)| *h == wanted), "{wanted:?} can be pressed");
        }
        v.ask_end();
        let hits = drawn("tasks-window-end", &mut v);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Confirm) && !hits.iter().any(|(_, h)| *h == Hit::End));
        v.ending.cancel();
        v.pick("hwinfo.exe");
        v.scroll = 9000.0;
        v.shut[2] = false;
        drawn("tasks-window-scrolled", &mut v);
        v.find = Field::typed("zzz");
        drawn("tasks-window-none", &mut v);
        let mut v = view();
        v.size = (MIN_W, MIN_H - 40.0);
        drawn("tasks-window-small", &mut v);
        drawn("tasks-window-first", &mut View { size: (START_W, START_H), ..View::new() });
    }

    #[test]
    #[ignore = "draws pictures"]
    fn picture_task_history() {
        use crate::taskmgr::past::page::tests::{empty, lived};
        shot::speak();
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 29).unwrap().and_hms_opt(22, 0, 0).unwrap().and_local_timezone(chrono::Local).unwrap().timestamp();
        let past = |past| View { page: Page::Past, past, size: (START_W, START_H), ..View::new() };
        for (name, long) in [("tasks-history-day", Some(1)), ("tasks-history-hours", Some(0)), ("tasks-history-week", Some(2)), ("tasks-history-month", Some(3))] {
            let hits = drawn(name, &mut past(lived(now, long, None)));
            assert!(hits.iter().any(|(_, h)| *h == Hit::Past(page::Hit::Plot)) && hits.iter().any(|(_, h)| matches!(h, Hit::Past(page::Hit::Moment(_)))));
            assert_eq!(hits.iter().any(|(_, h)| *h == Hit::Past(page::Hit::Closer)), long != Some(0));
        }
        for (name, app) in [("tasks-history", None), ("tasks-history-app", Some("Browser"))] {
            let mut v = past(lived(now, None, app));
            if app.is_none() {
                v.past.back();
            }
            let hits = drawn(name, &mut v);
            assert!(hits.iter().filter(|(_, h)| matches!(h, Hit::Past(page::Hit::App(_)))).count() >= 6);
        }
        let mut v = past(lived(now, Some(1), None));
        v.size = (MIN_W, MIN_H - 40.0);
        drawn("tasks-history-small", &mut v);
        let hits = drawn("tasks-history-off", &mut past(empty(false)));
        assert!(hits.iter().any(|(_, h)| *h == Hit::Past(page::Hit::TurnOn)));
        let hits = drawn("tasks-history-new", &mut past(empty(true)));
        assert!(!hits.iter().any(|(_, h)| *h == Hit::Past(page::Hit::TurnOn)));
    }

    #[test]
    fn only_the_columns_there_is_room_for_show() {
        let names = |w: f32| figures(w, false).iter().map(|f| f.column).collect::<Vec<_>>();
        assert_eq!(names(700.0), [Column::Cpu, Column::Memory, Column::Gpu, Column::Disk]);
        assert_eq!(names(520.0), [Column::Cpu, Column::Memory, Column::Gpu]);
        assert_eq!(names(420.0), [Column::Cpu, Column::Memory]);
        assert_eq!(names(200.0), []);
        let apart = |w: f32| figures(w, true).iter().skip(3).map(|f| f.column).collect::<Vec<_>>();
        assert_eq!((apart(700.0), apart(610.0)), (vec![Column::Read, Column::Written], vec![Column::Disk]));
    }

    #[test]
    fn a_click_chooses_an_app_and_another_opens_it() {
        let mut v = view();
        let browser = format!("{}.exe", made_up("Browser").to_lowercase());
        v.open.clear();
        v.pick(&browser);
        assert!(v.picked.as_deref() == Some(browser.as_str()) && v.open.is_empty());
        v.pick(&browser);
        assert!(v.open.contains(&browser));
        v.pick(&browser);
        assert!(v.open.is_empty());
        let notes = format!("{}.exe", made_up("Notes").to_lowercase());
        v.pick(&notes);
        v.pick(&notes);
        assert!(v.open.is_empty());
    }

    #[test]
    fn what_the_pc_needs_is_never_ended() {
        let mut v = view();
        for key in ["adareva.exe", "hwinfo.exe"] {
            v.pick(key);
            v.ask_end();
            assert_eq!(v.ending.state, EndState::Idle, "{key}");
        }
        v.pick(&format!("{}.exe", made_up("Notes").to_lowercase()));
        v.ask_end();
        assert!(matches!(v.ending.state, EndState::Confirm { .. }));
        v.pick("adareva.exe");
        assert_eq!(v.ending.state, EndState::Idle);
    }

    #[test]
    fn windows_own_are_folded_up_until_one_is_looked_for() {
        let mut v = view();
        let count = |v: &View| v.lines().iter().filter(|l| matches!(l, Line::App(_))).count();
        assert_eq!(count(&v), 8);
        v.find.text = format!("{} 41", made_up("App"));
        assert!(v.lines().iter().any(|l| matches!(l, Line::App(a) if a.kind == Kind::Windows)));
        v.find.text = "zzzz".into();
        assert!(v.lines().is_empty());
    }

    #[test]
    fn the_arrow_keys_go_from_app_to_app_and_stop_at_the_ends() {
        let mut v = view();
        v.list.set(RectF { x: 0.0, y: 0.0, w: 100.0, h: 100.0 });
        v.picked = None;
        v.step(true);
        let first = v.picked.clone().unwrap();
        v.step(false);
        assert_eq!(v.picked.as_ref(), Some(&first), "already at the top");
        (0..30).for_each(|_| v.step(true));
        let last = v.picked.clone().unwrap();
        v.step(true);
        assert_eq!(v.picked, Some(last));
        assert!(v.scroll > 0.0, "it came into sight");
    }

    #[test]
    fn an_app_that_has_gone_is_let_go_of() {
        let mut v = view();
        let mut s = sample();
        s.cpu = 3.0;
        s.apps.remove(0);
        v.take(&s);
        assert!(v.sample.as_ref().unwrap().cpu == 3.0 && v.picked.is_none() && v.minutes.apps.len() == s.apps.len());
    }

    #[test]
    fn a_start_time_becomes_minutes() {
        let start = (1_700_000_000u64 + 11_644_473_600) * 10_000_000;
        assert_eq!(minutes_since(start, 1_700_000_000 + 125 * 60 + 5), 125);
        assert_eq!(minutes_since(start, 1_600_000_000), 0, "the clock was put back");
    }
}
