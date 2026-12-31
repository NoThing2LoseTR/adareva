use std::cell::Cell;
use std::path::PathBuf;

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_METRICS, IDWriteTextLayout};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect, GetSystemMetrics, GetWindowLongPtrW, HICON, IDC_ARROW, IMAGE_ICON,
    IsIconic, LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, MINMAXINFO, RegisterClassExW, SM_CXSMICON, SM_CYSMICON, SW_RESTORE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCDESTROY, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::disk::page::{self, Disk};
use super::facts::{self, Facts, Now};
use super::history::Last;
use super::mend::{self, What};
use super::run::{self, Line, Run, Stage};
use super::{End, Group, JOBS, Job, Preset, UNDO, estimate, gone, history, size, span};
use crate::config::{Config, Rgba, Theme};
use crate::events::EventSender;
use crate::i18n::{percent, tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::render::device::RenderDevice;
use crate::settings::widgets::{self, INSET, Look, Pointer, R_CONTROL, WHITE, faint, lit};
use crate::settings::window::{glass, nav_item, raise};
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::ui::touch;

const CLASS: PCWSTR = w!("AdarevaUpkeep");
const START_W: f32 = 1040.0;
const START_H: f32 = 720.0;
const MIN_W: f32 = 880.0;
const MIN_H: f32 = 604.0;
const SIDEBAR_W: f32 = 252.0;
const PAD: f32 = 32.0;
const CONTENT_MAX_W: f32 = 1100.0;
const TITLE_Y: f32 = 26.0;
const SUBTITLE_Y: f32 = 64.0;
const TOP: f32 = 100.0;
const BAR_H: f32 = 68.0;
const ROW_H: f32 = 56.0;
const ROW_GAP: f32 = 4.0;
const HEAD_H: f32 = 54.0;
const ABOVE_FIRST: f32 = 10.0;
const STEP_H: f32 = 30.0;
const WHEEL_STEP: f32 = 60.0;
const BOX: f32 = 20.0;
const NAV_TOP: f32 = 104.0;
const NAV_STEP: f32 = 39.0;
fn nav_gap(step: f32) -> f32 {
    if step < 25.0 { 2.0 } else { 4.0 }
}
const NAV_OTHER: f32 = 42.0;
const REMIND_H: f32 = 62.0;

const NAV_LINES: f32 = Preset::ALL.len() as f32 + 4.0;

fn nav_step(h: f32) -> f32 {
    ((h - NAV_TOP - NAV_OTHER - REMIND_H - 1.0) / NAV_LINES).min(NAV_STEP)
}

const INK: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);
const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);
const GOOD: Rgba = Rgba(0x6C, 0xCB, 0x5F, 0xFF);
const MIND: Rgba = Rgba(0xFC, 0xD1, 0x16, 0xFF);
const TROUBLE: Rgba = Rgba(0xFF, 0x8A, 0x8A, 0xFF);

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_TIME: usize = 1;

thread_local! {
    static OPEN: Cell<isize> = const { Cell::new(0) };
}

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub what: &'static str,
    pub args: &'static str,
    pub turkish: &'static str,
}

const fn tool(name: &'static str, about: &'static str, what: &'static str, args: &'static str, turkish: &'static str) -> Tool {
    Tool { name, about, what, args, turkish }
}

pub static TOOLS: [Tool; 12] = [
    tool(k!("Windows troubleshooters"), k!("Step by step, for sound, network, printer and other problems"), "ms-settings:troubleshoot", "", "Windows sorun gidericileri"),
    tool(k!("Reliability history"), k!("Shows crashes and errors day by day"), "perfmon.exe", "/rel", "Güvenilirlik geçmişi"),
    tool(k!("Memory test"), k!("Tests the RAM; runs when the PC restarts"), "mdsched.exe", "", "Bellek testi"),
    tool(k!("Startup apps"), k!("Programs that start with the PC by themselves"), "ms-settings:startupapps", "", "Başlangıç uygulamaları"),
    tool(k!("Driver updates"), k!("Windows Update's optional updates"), "ms-settings:windowsupdate-optionalupdates", "", "Sürücü güncellemeleri"),
    tool(k!("Refresh rate"), k!("How many Hz the screens run at"), "ms-settings:display-advanced", "", "Yenileme hızı"),
    tool(k!("Graphics settings"), k!("A graphics card for each game, Auto HDR"), "ms-settings:display-advancedgraphics", "", "Grafik ayarları"),
    tool(k!("Storage"), k!("What fills the disk, Storage Sense"), "ms-settings:storagesense", "", "Depolama"),
    tool(HVCI, k!("Core isolation; the anti-cheat of games such as Battlefield 6 wants it on"), "windowsdefender://coreisolation", "", "Bellek bütünlüğü"),
    tool(k!("Virus & threat protection"), k!("The offline scan is under Scan options"), "windowsdefender://threat", "", "Virüs ve tehdit koruması"),
    tool(k!("Microsoft Store cache"), k!("Resets it if the Store doesn't open; then the Store opens"), "wsreset.exe", "", "Microsoft Store önbelleği"),
    tool(k!("System Restore"), k!("Takes the PC back to a restore point"), "rstrui.exe", "", "Sistem Geri Yükleme"),
];
const HVCI: &str = k!("Memory integrity");

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Work,
    Disk,
    Tools,
    Undo,
}

#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Preset(Preset),
    Page(Page),
    Job(&'static str),
    End(End),
    Start,
    Stop,
    Seen,
    Folder(PathBuf),
    Copy,
    Mend(Vec<&'static str>),
    Open(&'static str, &'static str),
    Delete(Vec<String>),
    PutBack(bool),
    Restart(bool),
    NoRestart,
    Tool(usize),
    Remind(bool),
    Disk(page::Hit),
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
    finger: Option<((f32, f32), f32, bool)>,
    sliding: bool,
    tracking: bool,
    scale: f32,
    accent: Rgba,
}

struct View {
    page: Page,
    disk: Disk,
    chosen: Vec<&'static str>,
    groups: [Group; 6],
    end: End,
    facts: Facts,
    last: Last,
    remind: bool,
    run: Run,
    deleted: usize,
    scroll: f32,
    all: Cell<f32>,
    to_first: bool,
    first_at: Cell<f32>,
    ptr: Pointer,
    size: (f32, f32),
    sure: bool,
    copied: i64,
    now: i64,
}

pub fn open(dev: &RenderDevice, preset: Option<Preset>, cfg: &Config, tx: &EventSender) {
    if OPEN.get() == 0
        && let Err(e) = create(dev, cfg.active_theme().accent, tx)
    {
        log::debug(&format!("upkeep window failed: {e}"));
    }
    let hwnd = HWND(OPEN.get() as *mut _);
    let Some(w) = state(hwnd) else { return };
    w.view.remind = cfg.upkeep.remind;
    if let Some(p) = preset
        && !w.view.run.active()
    {
        w.view.page = Page::Work;
        w.view.take(p);
    }
    facts::look(true, tx);
    w.redraw();
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
    raise(hwnd);
}

pub fn open_disk(dev: &RenderDevice, cfg: &Config, tx: &EventSender) {
    open(dev, None, cfg, tx);
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.show_disk();
        w.redraw();
    }
}

pub fn refresh_disk() {
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.view.disk.hear();
        if w.view.page == Page::Disk {
            w.redraw();
        }
    }
}

pub fn refresh() {
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.view.hear();
        w.redraw();
    }
}

pub fn set_remind(on: bool) {
    if let Some(w) = state(HWND(OPEN.get() as *mut _))
        && w.view.remind != on
    {
        w.view.remind = on;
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
            &HSTRING::from(tr("Adareva Maintenance")),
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
        SetTimer(Some(hwnd), TIMER_TIME, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        if let Some(w) = state(hwnd) {
            w.layout();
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
            drop(unsafe { Box::from_raw(p) });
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

pub fn shell_open(target: &str, args: &str) {
    let (target, args) = (HSTRING::from(target), HSTRING::from(args));
    unsafe {
        ShellExecuteW(None, w!("open"), &target, &args, None, SW_SHOWNORMAL);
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
        Ok(Win { hwnd, _target: target, content, surface, dev, tx, text: TextCache::default(), view: View::new(), hits: Vec::new(), finger: None, sliding: false, tracking: false, scale, accent })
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
            WM_ACTIVATE => {
                if wparam.0 & 0xFFFF != 0 {
                    facts::look(true, &self.tx);
                }
                return None;
            }
            WM_TIMER if wparam.0 == TIMER_TIME => {
                self.view.now = chrono::Local::now().timestamp();
                let copied = self.view.copied != 0 && self.view.copied <= self.view.now;
                if copied {
                    self.view.copied = 0;
                }
                if copied || (self.view.run.active() && self.view.page == Page::Work) {
                    self.redraw();
                }
            }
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
            WM_MOUSEMOVE if self.finger.is_some() => {
                let (x, y) = self.dip(lparam);
                if let Some(((sx, sy), last, moved)) = self.finger.as_mut() {
                    *moved = *moved || touch::is_drag(x - *sx, y - *sy);
                    if *moved {
                        self.view.to_first = false;
                        self.view.scroll -= y - *last;
                        *last = y;
                        self.view.ptr = Pointer::default();
                        self.redraw();
                    }
                }
            }
            WM_MOUSEMOVE if self.sliding => {
                self.view.ptr.at = Some(self.dip(lparam));
                self.slide();
            }
            WM_LBUTTONUP if self.sliding => {
                self.sliding = false;
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.view.ptr.down = false;
                self.redraw();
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
            WM_CAPTURECHANGED => (self.finger, self.sliding) = (None, false),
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
                self.view.to_first = false;
                self.view.scroll -= delta / 120.0 * WHEEL_STEP;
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
        let was = self.under(self.view.ptr.at);
        self.view.ptr.at = Some(at);
        if self.under(Some(at)) != was {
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
            log::debug(&format!("upkeep resize failed: {e}"));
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
                log::debug(&format!("upkeep draw failed: {e}"));
            }
            if !self.view.clamp_scroll() {
                break;
            }
        }
        self.hits = hits;
    }

    fn show_disk(&mut self) {
        (self.view.page, self.view.scroll, self.view.to_first) = (Page::Disk, 0.0, false);
        self.view.disk.enter(&self.tx);
    }

    fn slide(&mut self) {
        let v = &mut self.view;
        if let Some((_, y)) = v.ptr.at {
            v.scroll = v.disk.slid(y, v.all.get(), v.size.1 - BAR_H);
        }
        self.redraw();
    }

    fn on_down(&mut self, at: (f32, f32)) {
        let Some(hit) = self.under(Some(at)).map(|i| self.hits[i].1.clone()) else { return };
        let v = &mut self.view;
        match hit {
            Hit::Preset(p) => {
                v.page = Page::Work;
                if !v.run.active() {
                    run::dismiss();
                    v.hear();
                    v.take(p);
                }
            }
            Hit::Page(Page::Disk) => self.show_disk(),
            Hit::Disk(page::Hit::Slide) => {
                self.sliding = v.ptr.down;
                if self.sliding {
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                }
                v.ptr.at = Some(at);
                self.slide();
            }
            Hit::Disk(page::Hit::Apps) => shell_open("ms-settings:appsfeatures", ""),
            Hit::Disk(page::Hit::Job(id)) => {
                v.page = Page::Work;
                if !v.run.active() {
                    run::dismiss();
                    v.hear();
                    v.take_job(id);
                }
            }
            Hit::Disk(hit) => {
                if v.disk.press(hit, &self.tx) {
                    v.scroll = 0.0;
                }
            }
            Hit::Page(p) => (v.page, v.scroll, v.to_first) = (p, 0.0, false),
            Hit::Job(id) => v.flip(id),
            Hit::End(e) => v.end = e,
            Hit::Start => {
                let (jobs, slug) = v.order();
                let end = if v.page == Page::Undo { End::On } else { std::mem::take(&mut v.end) };
                (v.page, v.scroll, v.to_first) = (Page::Work, 0.0, false);
                run::start(jobs, end, slug, self.tx.clone());
                v.hear();
            }
            Hit::Stop => {
                run::stop();
                v.hear();
            }
            Hit::Seen => {
                run::dismiss();
                v.hear();
                (v.scroll, v.to_first) = (0.0, true);
                facts::look(true, &self.tx);
            }
            Hit::Folder(dir) => shell_open(&dir.to_string_lossy(), ""),
            Hit::Open(what, args) => shell_open(what, args),
            Hit::Copy => {
                let text = v.run.report().and_then(|p| std::fs::read(p).ok()).map(|b| without_log(&String::from_utf8_lossy(&b)).to_string());
                if let Some(t) = text {
                    match crate::clipboard::watch::write(self.hwnd, crate::clipboard::watch::Payload::Text(&t), false) {
                        Ok(_) => v.copied = chrono::Local::now().timestamp() + 3,
                        Err(e) => log::debug(&format!("upkeep copy: {e}")),
                    }
                }
            }
            Hit::Mend(jobs) => {
                (v.scroll, v.to_first) = (0.0, false);
                run::mend(jobs, self.tx.clone());
                v.hear();
            }
            Hit::Delete(texts) => {
                run::delete(&texts);
                v.hear();
                self.tx.send(crate::events::AppEvent::Upkeep(super::News::Run));
            }
            Hit::PutBack(all) => {
                run::put_back(all);
                v.hear();
                self.tx.send(crate::events::AppEvent::Upkeep(super::News::Run));
            }
            Hit::Restart(false) => v.sure = true,
            Hit::Restart(true) => restart(),
            Hit::NoRestart => v.sure = false,
            Hit::Tool(i) => shell_open(TOOLS[i].what, TOOLS[i].args),
            Hit::Remind(on) => match crate::settings::edit::save_key("upkeep", "remind", if on { "true" } else { "false" }) {
                Ok(_) => v.remind = on,
                Err(e) => log::debug(&format!("upkeep: {e}")),
            },
        }
        self.redraw();
    }
}

fn without_log(text: &str) -> &str {
    let text = text.trim_start_matches('\u{feff}');
    let log = ["İŞLEM GÜNLÜĞÜ", "LOG"].iter().filter_map(|name| text.find(&format!("\r\n\r\n==================== {name} ===================="))).min();
    text[..log.unwrap_or(text.len())].trim_end()
}

fn restart() {
    let Some(exe) = crate::controls::system::system32("shutdown.exe") else { return };
    shell_open(&exe, "/r /t 5");
}

fn theme(accent: Rgba) -> Theme {
    Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
}

fn button_width(p: &Painter, label: &str) -> f32 {
    p.text_width(label, &TextStyle { size: 13.0, ..TextStyle::default() }).ceil() + 32.0
}

fn loud_width(p: &Painter, label: &str) -> f32 {
    p.text_width(label, &TextStyle { size: 13.0, weight: 600, ..TextStyle::default() }).ceil() + 36.0
}

pub fn lines(p: &Painter, s: &str, w: f32, st: &TextStyle) -> (Option<IDWriteTextLayout>, f32) {
    let l = p.lines(s, w, st);
    let mut m = DWRITE_TEXT_METRICS::default();
    let h = l.as_ref().filter(|l| unsafe { l.GetMetrics(&mut m) }.is_ok()).map_or(0.0, |_| m.height);
    (l, h)
}

impl View {
    fn new() -> View {
        let mut v = View { page: Page::Work, disk: Disk::default(), chosen: Vec::new(), groups: Group::ALL, end: End::On, facts: facts::now(), last: history::last(), remind: true, run: run::now(), deleted: gone::now().len(), scroll: 0.0, all: Cell::new(0.0), to_first: false, first_at: Cell::new(0.0), ptr: Pointer::default(), size: (0.0, 0.0), sure: false, copied: 0, now: chrono::Local::now().timestamp() };
        v.take(Preset::Full);
        v
    }

    fn hear(&mut self) {
        let was = std::mem::take(&mut self.run);
        (self.facts, self.run, self.last, self.deleted) = (facts::now(), run::now(), history::last(), gone::now().len());
        if std::mem::discriminant(&was.stage) != std::mem::discriminant(&self.run.stage) {
            (self.scroll, self.sure, self.to_first) = (0.0, false, false);
            if !matches!(self.run.stage, Stage::Idle) {
                self.page = Page::Work;
            }
        }
    }

    fn take(&mut self, p: Preset) {
        self.chosen = JOBS.iter().filter(|j| p.has(j)).map(|j| j.id).collect();
        self.groups = Group::ALL;
        self.groups.sort_by_key(|g| (!JOBS.iter().any(|j| j.group == *g && p.has(j)), p == Preset::Settings && *g != Group::Settings));
        (self.scroll, self.to_first) = (0.0, true);
    }

    fn take_job(&mut self, id: &'static str) {
        self.chosen = vec![id];
        self.groups = Group::ALL;
        self.groups.sort_by_key(|g| !JOBS.iter().any(|j| j.group == *g && j.id == id));
        (self.scroll, self.to_first) = (0.0, true);
    }

    fn flip(&mut self, id: &'static str) {
        self.to_first = false;
        match self.chosen.iter().position(|c| *c == id) {
            Some(i) => _ = self.chosen.remove(i),
            None => self.chosen.push(id),
        }
    }

    fn free(&self, job: &Job) -> bool {
        self.facts.offers(job) && (job.id != "disk-onar" || self.chosen.contains(&"chkdsk"))
    }

    fn ticked(&self, job: &Job) -> bool {
        self.free(job) && self.chosen.contains(&job.id)
    }

    fn jobs(&self) -> Vec<&'static Job> {
        JOBS.iter().filter(|j| self.ticked(j)).collect()
    }

    fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| JOBS.iter().filter(|j| self.free(j)).all(|j| p.has(j) == self.chosen.contains(&j.id)))
    }

    fn order(&self) -> (Vec<&'static str>, &'static str) {
        if self.page == Page::Undo {
            return (vec![UNDO], "geri-alma");
        }
        let jobs = self.jobs();
        let trouble = !jobs.is_empty() && jobs.iter().all(|j| j.group == Group::Trouble);
        let slug = self.preset().map_or(if trouble { "sorun-giderme" } else { "secilen-isler" }, Preset::slug);
        (jobs.iter().map(|j| j.id).collect(), slug)
    }

    fn choosing(&self) -> bool {
        matches!(self.run.stage, Stage::Idle)
    }

    fn bar_h(&self) -> f32 {
        if self.page == Page::Tools { 0.0 } else { BAR_H }
    }

    fn clamp_scroll(&mut self) -> bool {
        let view = if self.page == Page::Disk { self.disk.room(self.size.1 - BAR_H) } else { self.size.1 - TOP - self.bar_h() };
        let want = if self.to_first && self.page == Page::Work && self.choosing() { self.first_at.get() } else { self.scroll };
        let to = want.clamp(0.0, (self.all.get() - view).max(0.0));
        std::mem::replace(&mut self.scroll, to) != to
    }

    fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        self.draw_sidebar(p, hits);
        let x = SIDEBAR_W + PAD;
        let area = RectF { x, y: 0.0, w: (w - x - PAD).min(CONTENT_MAX_W), h };
        match self.page {
            Page::Work if self.choosing() => self.draw_jobs(p, area, hits),
            Page::Work => self.draw_run(p, area, hits),
            Page::Tools => self.draw_tools(p, area, hits),
            Page::Undo => self.draw_undo(p, area, hits),
            Page::Disk => {
                let bar = self.bar(p, area);
                let mut own = Vec::new();
                let frame = page::Frame { ptr: &self.ptr, scroll: self.scroll, now: self.now, size: self.size, bar };
                self.all.set(self.disk.draw(p, area, &frame, &mut own));
                hits.extend(own.into_iter().map(|(r, h)| (r, Hit::Disk(h))));
            }
        }
    }

    fn draw_sidebar(&self, p: &mut Painter, hits: &mut Vec<(RectF, Hit)>) {
        let accent = p.theme.accent;
        p.round_rect(RectF { x: 20.0, y: 32.0, w: 26.0, h: 10.0 }, 5.0, Rgba(0, 0, 0, 0xFF));
        p.circle(41.0, 37.0, 2.0, accent);
        let title = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
        p.text("Adareva", RectF { x: 56.0, y: 22.0, w: 160.0, h: 20.0 }, &title);
        let sub = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
        p.text(tr("Maintenance"), RectF { x: 56.0, y: 41.0, w: 160.0, h: 16.0 }, &sub);

        let small = TextStyle { size: 12.0, weight: 600, color: faint(0x8C), ..TextStyle::default() };
        let step = nav_step(self.size.1);
        let mut y = NAV_TOP;
        p.text(tr("Ready choices"), RectF { x: 22.0, y: y - 25.0, w: 190.0, h: 16.0 }, &small);
        let right = TextStyle { size: 11.5, color: faint(0x82), align: Align::Right, ..TextStyle::default() };
        p.text(tr("Last done"), RectF { x: 120.0, y: y - 25.0, w: SIDEBAR_W - 140.0, h: 16.0 }, &right);
        let item = |y: f32| RectF { x: 8.0, y, w: SIDEBAR_W - 16.0, h: step - nav_gap(step) };
        let on = if self.choosing() { self.preset() } else { Preset::ALL.into_iter().find(|p| p.slug() == self.run.progress.ad) }.filter(|_| self.page == Page::Work);
        for preset in Preset::ALL {
            let r = item(y);
            let last = self.facts.last_done(&self.last, preset);
            let late = preset != Preset::Settings && last.is_some_and(|t| self.now - t >= history::MONTH);
            let st = TextStyle { size: 11.5, color: if late { MIND } else { faint(0x82) }, align: Align::Right, ..TextStyle::default() };
            let words = last.map(|t| history::ago_short(t, self.now)).unwrap_or_default();
            let beside = if words.is_empty() { 0.0 } else { p.text_width(&words, &st).ceil() + 14.0 };
            nav_item(p, r, self.ptr.look(r), on == Some(preset), WHITE, preset.glyph(), preset.name(), beside);
            p.text(&words, RectF { w: r.w - 12.0, ..r }, &st);
            hits.push((r, Hit::Preset(preset)));
            y += step;
        }
        y += NAV_OTHER;
        p.text(tr("Other"), RectF { x: 22.0, y: y - 25.0, w: 190.0, h: 16.0 }, &small);
        for (page, glyph, name) in [(Page::Disk, '\u{EDA2}', tr("Disk space")), (Page::Tools, '\u{EC7A}', tr("Tools")), (Page::Undo, '\u{E7A7}', tr("Put settings back"))] {
            let r = item(y);
            nav_item(p, r, self.ptr.look(r), self.page == page, WHITE, glyph, name, 0.0);
            hits.push((r, Hit::Page(page)));
            y += step;
        }
        let r = item(y);
        nav_item(p, r, self.ptr.look(r), false, WHITE, '\u{E8B7}', tr("Earlier reports"), 0.0);
        hits.push((r, Hit::Folder(history::reports())));
        self.draw_remind(p, hits);
    }

    fn draw_remind(&self, p: &mut Painter, hits: &mut Vec<(RectF, Hit)>) {
        let r = RectF { x: 8.0, y: self.size.1 - REMIND_H, w: SIDEBAR_W - 16.0, h: 50.0 };
        widgets::card_lit(p, r, self.ptr.look(r));
        p.text(tr("Remind me monthly"), RectF { x: 22.0, y: r.y + 7.0, w: 150.0, h: 19.0 }, &TextStyle { size: 13.0, color: WHITE, ..TextStyle::default() });
        let words = match self.last.next(self.now) {
            _ if !self.remind => tr("Off").to_string(),
            Some(day) => trf("Next: {}", &[&day]),
            None => tr("Time for a full maintenance").into(),
        };
        p.text(&words, RectF { x: 22.0, y: r.y + 26.0, w: 160.0, h: 16.0 }, &TextStyle { size: 11.5, color: faint(0x82), ..TextStyle::default() });
        widgets::switch(p, r.x + r.w - 12.0, r.y + r.h / 2.0, self.remind);
        hits.push((r, Hit::Remind(!self.remind)));
    }

    fn draw_head(&self, p: &mut Painter, a: RectF, title: &str, sub: &str, c: Rgba) {
        let st = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
        p.text(title, RectF { y: TITLE_Y, h: 38.0, ..a }, &st);
        p.text(sub, RectF { y: SUBTITLE_Y, h: 20.0, ..a }, &TextStyle { size: 13.0, color: c, ..TextStyle::default() });
    }

    fn scrolled(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>, f: impl FnOnce(&mut Painter, RectF, &mut Vec<(RectF, Hit)>) -> f32) {
        let view = RectF { x: a.x - PAD, y: TOP, w: a.w + 2.0 * PAD, h: a.h - TOP - self.bar_h() };
        let begin = hits.len();
        p.push_clip(view);
        let all = f(p, RectF { y: TOP - self.scroll, ..a }, hits) + 20.0;
        p.pop_clip();
        self.all.set(all);
        if self.scroll > 0.0 {
            widgets::hairline(p, view.x, TOP - 1.0, view.w);
        }
        if all > view.h {
            let h = (view.h * view.h / all).max(28.0);
            let y = view.y + (view.h - h) * (self.scroll / (all - view.h)).clamp(0.0, 1.0);
            p.round_rect(RectF { x: self.size.0 - 9.0, y, w: 4.0, h }, 2.0, faint(0x40));
        }
        for (r, _) in &mut hits[begin..] {
            let bottom = (r.y + r.h).min(view.y + view.h);
            r.y = r.y.max(view.y);
            r.h = (bottom - r.y).max(0.0);
        }
        hits.retain(|(r, _)| r.h > 0.0);
    }

    fn bar(&self, p: &mut Painter, a: RectF) -> RectF {
        widgets::hairline(p, SIDEBAR_W, a.h - BAR_H, self.size.0 - SIDEBAR_W);
        RectF { y: a.h - BAR_H, h: BAR_H, ..a }
    }

    fn main_button(&self, p: &mut Painter, bar: RectF, label: &str, hit: Option<Hit>, hits: &mut Vec<(RectF, Hit)>) -> RectF {
        let st = TextStyle { size: 13.5, weight: 600, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(label, &st).ceil() + 44.0).max(120.0);
        let r = RectF { x: bar.x + bar.w - w, y: bar.y + (bar.h - 34.0) / 2.0, w, h: 34.0 };
        let accent = p.theme.accent;
        let (fill, ink) = match (&hit, self.ptr.look(r)) {
            (None, _) => (faint(0x14), faint(0x60)),
            (Some(Hit::Stop), look) if matches!(self.run.stage, Stage::Running) => (lit(0x14, look), WHITE),
            (_, Look::Idle) => (accent, INK),
            (_, Look::Hover) => (Rgba(accent.0, accent.1, accent.2, 0xE6), INK),
            (_, Look::Pressed) => (Rgba(accent.0, accent.1, accent.2, 0xCC), INK),
        };
        p.round_rect(r, R_CONTROL, fill);
        p.text(label, r, &TextStyle { color: ink, ..st });
        if let Some(h) = hit {
            hits.push((r, h));
        }
        r
    }

    fn draw_jobs(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let jobs = self.jobs();
        let title = self.preset().map_or(tr("My own choice"), Preset::name);
        let sub = match jobs.len() {
            0 => tr("No job is chosen").to_string(),
            n => trf("Jobs: {} · {}", &[&n, &estimate(&jobs)]),
        };
        self.draw_head(p, a, title, &sub, faint(0xA8));
        self.scrolled(p, a, hits, |p, r, hits| {
            let mut y = r.y;
            let mut first = None;
            for g in self.groups {
                let shown: Vec<&Job> = JOBS.iter().filter(|j| j.group == g && self.facts.of(j) != Now::Absent).collect();
                let head = y;
                draw_group(p, RectF { y, h: HEAD_H, ..r }, g);
                y += HEAD_H;
                for (i, j) in shown.into_iter().enumerate() {
                    if first.is_none() && self.ticked(j) {
                        first = Some(if i == 0 || g == Group::Settings { head } else { y - ABOVE_FIRST });
                    }
                    self.draw_job(p, RectF { y, h: ROW_H, ..r }, j, hits);
                    y += ROW_H + ROW_GAP;
                }
                y += 10.0;
            }
            self.first_at.set(first.map_or(0.0, |at| at - r.y));
            y - r.y
        });

        let bar = self.bar(p, a);
        let b = self.main_button(p, bar, tr("Begin"), (!jobs.is_empty()).then_some(Hit::Start), hits);
        let cy = bar.y + bar.h / 2.0;
        let words = TextStyle { size: 13.0, color: faint(0xC8), ..TextStyle::default() };
        let label = tr("Afterwards:");
        let w = p.text_width(label, &words).ceil();
        let names = End::ALL.map(End::name);
        let room = b.x - bar.x - 16.0;
        let seg = widgets::segments_width(p, &names);
        let x = if w + 12.0 + seg <= room {
            p.text(label, RectF { y: cy - 10.0, h: 20.0, w: w + 1.0, ..bar }, &words);
            bar.x + w + 12.0
        } else {
            bar.x
        };
        let segs = widgets::segments(p, &self.ptr, x, cy, &names, End::ALL.iter().position(|e| *e == self.end));
        hits.extend(segs.into_iter().zip(End::ALL).map(|(r, e)| (r, Hit::End(e))));
    }

    fn draw_job(&self, p: &mut Painter, r: RectF, job: &Job, hits: &mut Vec<(RectF, Hit)>) {
        let now = self.facts.of(job);
        let (free, on) = (self.free(job), self.ticked(job));
        let look = if free { self.ptr.look(r) } else { Look::Idle };
        widgets::card(p, r);
        widgets::card_lit(p, r, look);
        let b = RectF { x: r.x + INSET, y: r.y + (r.h - BOX) / 2.0, w: BOX, h: BOX };
        if matches!(now, Now::Already(_)) {
            p.icon('\u{E73E}', b, 14.0, GOOD);
        } else {
            tick_box(p, b, on, free, look);
        }

        let done = self.last.of_job(job.id).map(|t| trf("Last time: {}.", &[&history::inside(&history::ago(t, self.now))])).unwrap_or_default();
        let done = done.trim_end_matches(['.', '。', '।']);
        let (words, c) = match &now {
            Now::Looking => (tr("Looking…"), faint(0x70)),
            Now::Says(s) => (s.as_str(), faint(0xC8)),
            Now::Already(s) => (s.as_str(), GOOD),
            Now::Plain | Now::Absent => (done, faint(0x82)),
        };
        let st = TextStyle { size: 12.5, color: c, align: Align::Right, ..TextStyle::default() };
        let sw = (p.text_width(words, &st).ceil() + 1.0).min(r.w * 0.42);
        p.text(words, RectF { x: r.x + r.w - INSET - sw, w: sw, ..r }, &st);

        let x = b.x + BOX + 14.0;
        let w = r.x + r.w - INSET - sw - 16.0 - x;
        let dim = if free { 0xFF } else { 0xB4 };
        p.text(tr(job.name), RectF { x, y: r.y + 9.0, w, h: 20.0 }, &TextStyle { size: 14.0, color: faint(dim), ..TextStyle::default() });
        let more = self.facts.more(job);
        let about = more.as_deref().unwrap_or(tr(job.about));
        p.text(about, RectF { x, y: r.y + 29.0, w, h: 17.0 }, &TextStyle { size: 12.0, color: faint(0x96), ..TextStyle::default() });
        if free {
            hits.push((r, Hit::Job(job.id)));
        }
    }

    fn draw_run(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        match &self.run.stage {
            Stage::Idle => {}
            Stage::Asking => {
                self.draw_head(p, a, tr("The maintenance is starting"), tr("Windows asks for an administrator's permission. With Yes the maintenance starts; with No nothing is done."), faint(0xA8));
                self.all.set(0.0);
                self.bar(p, a);
            }
            Stage::Running => self.draw_running(p, a, hits),
            Stage::Counting(_) | Stage::Over => self.draw_result(p, a, hits),
            Stage::Refused(why) => self.draw_trouble(p, a, tr("The maintenance didn't start"), why, hits),
            Stage::Broken => {
                let step = self.run.progress.step();
                let why = trf("The PC went off, or the maintenance was ended from outside. Last job: {}. You can start it again; what was done stays done.", &[&if step.is_empty() { tr("none") } else { step }]);
                self.draw_trouble(p, a, tr("The maintenance was broken off"), &why, hits);
            }
        }
    }

    fn draw_trouble(&self, p: &mut Painter, a: RectF, title: &str, why: &str, hits: &mut Vec<(RectF, Hit)>) {
        self.draw_head(p, a, title, "", WHITE);
        let st = TextStyle { size: 13.5, color: faint(0xD8), ..TextStyle::default() };
        let (l, h) = lines(p, why, a.w - 2.0 * INSET, &st);
        let r = RectF { y: SUBTITLE_Y + 12.0, h: h + 32.0, ..a };
        widgets::card(p, r);
        if let Some(l) = l {
            p.draw_lines(&l, r.x + INSET, r.y + 16.0, st.color);
        }
        self.all.set(0.0);
        let bar = self.bar(p, a);
        self.main_button(p, bar, tr("OK"), Some(Hit::Seen), hits);
        self.report_buttons(p, bar, hits);
    }

    fn report_buttons(&self, p: &mut Painter, bar: RectF, hits: &mut Vec<(RectF, Hit)>) {
        if let Some(path) = self.run.report() {
            let y = bar.y + (bar.h - 30.0) / 2.0;
            let r = widgets::button(p, &self.ptr, bar.x, y, tr("Open the report"));
            hits.push((r, Hit::Folder(path)));
            let c = widgets::button(p, &self.ptr, r.x + r.w + 10.0, y, if self.copied > self.now { tr("Copied") } else { tr("Copy") });
            hits.push((c, Hit::Copy));
        }
    }

    fn loud_button(&self, p: &mut Painter, x: f32, y: f32, label: &str) -> RectF {
        let st = TextStyle { size: 13.0, weight: 600, align: Align::Center, color: INK, ..TextStyle::default() };
        let r = RectF { x, y, w: loud_width(p, label), h: 30.0 };
        let a = p.theme.accent;
        let fill = match self.ptr.look(r) {
            Look::Idle => a,
            Look::Hover => Rgba(a.0, a.1, a.2, 0xE6),
            Look::Pressed => Rgba(a.0, a.1, a.2, 0xCC),
        };
        p.round_rect(r, R_CONTROL, fill);
        p.text(label, r, &st);
        r
    }

    fn draw_running(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let g = &self.run.progress;
        let minutes = ((self.now - g.basladi).max(0) / 60) as u64;
        self.draw_head(p, a, &trf("{} is running", &[&g.name()]), &trf("Started at {}, {} so far", &[&history::clock(g.basladi), &span(minutes)]), faint(0xA8));
        self.scrolled(p, a, hits, |p, r, _| {
            let accent = p.theme.accent;
            let c = RectF { h: 104.0, ..r };
            widgets::card(p, c);
            let x = c.x + INSET;
            let w = c.w - 2.0 * INSET;
            let all = g.adimlar.len();
            let count = if all == 0 { String::new() } else { format!("{} / {all}", g.adim) };
            let st = TextStyle { size: 13.0, color: faint(0xA8), align: Align::Right, ..TextStyle::default() };
            p.text(&count, RectF { x, y: c.y + 16.0, w, h: 20.0 }, &st);
            let step = if g.step().is_empty() { tr("Getting ready") } else { g.step() };
            let name = match self.run.percent {
                Some(v) => format!("{step}, {}", percent(v)),
                None => step.to_string(),
            };
            p.text(&name, RectF { x, y: c.y + 14.0, w: w - 70.0, h: 24.0 }, &TextStyle { size: 16.0, weight: 600, color: WHITE, ..TextStyle::default() });
            let track = RectF { x, y: c.y + 50.0, w, h: 6.0 };
            p.round_rect(track, 3.0, faint(0x24));
            let done = (track.w * self.run.fraction()).max(6.0);
            p.round_rect(RectF { w: done, ..track }, 3.0, accent);
            p.text(&g.satir, RectF { x, y: c.y + 68.0, w, h: 20.0 }, &TextStyle { size: 12.0, color: faint(0xA0), ..TextStyle::default() });

            let mut y = c.y + c.h + 14.0;
            let list = RectF { y, h: g.adimlar.len() as f32 * STEP_H + 16.0, ..r };
            if all > 0 {
                widgets::card(p, list);
                y += 8.0;
            }
            for (i, name) in g.adimlar.iter().enumerate() {
                let row = RectF { x, y, w, h: STEP_H };
                let mark = RectF { w: 18.0, ..row };
                let at = i + 1;
                let c = match at.cmp(&g.adim) {
                    std::cmp::Ordering::Less => {
                        p.icon('\u{E73E}', mark, 12.0, GOOD);
                        faint(0xB4)
                    }
                    std::cmp::Ordering::Equal => {
                        p.circle(mark.x + 9.0, row.y + row.h / 2.0, 4.5, accent);
                        let since = ((self.now - g.adim_basi).max(0) / 60) as u64;
                        let st = TextStyle { size: 12.0, color: faint(0x96), align: Align::Right, ..TextStyle::default() };
                        p.text(&span(since), row, &st);
                        WHITE
                    }
                    std::cmp::Ordering::Greater => {
                        p.round_rect_stroke(RectF { x: mark.x + 5.0, y: row.y + row.h / 2.0 - 4.0, w: 8.0, h: 8.0 }, 4.0, 1.0, faint(0x50));
                        faint(0x78)
                    }
                };
                p.text(name, RectF { x: row.x + 30.0, w: row.w - 150.0, ..row }, &TextStyle { size: 13.0, color: c, weight: if at == g.adim { 600 } else { 400 }, ..TextStyle::default() });
                y += STEP_H;
            }
            y + 8.0 - r.y
        });
        let bar = self.bar(p, a);
        let (label, hit) = if self.run.stopping { (tr("Stopping…"), None) } else { (tr("Stop"), Some(Hit::Stop)) };
        let b = self.main_button(p, bar, label, hit, hits);
        let words = if self.run.stopping { tr("It stops when the job it is at is done; the PC stays on.") } else { tr("You can close this window and the maintenance goes on. The island's Maintenance tab shows how it is.") };
        p.text(words, RectF { w: b.x - bar.x - 16.0, ..bar }, &TextStyle { size: 12.5, color: faint(0xA8), ..TextStyle::default() });
    }

    fn draw_result(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let g = &self.run.progress;
        let title = if !g.hata.is_empty() {
            tr("The maintenance ended with an error").to_string()
        } else if g.durduruldu {
            tr("The maintenance was stopped").into()
        } else {
            trf("{} is done", &[&g.name()])
        };
        let mut sub = self.run.counts().words();
        if g.bitti > g.basladi {
            sub += &format!(" · {}", trf("took {}", &[&span(((g.bitti - g.basladi) / 60) as u64)]));
        }
        if g.acilan >= 1 << 20 {
            sub += &format!(" · {}", trf("{} freed", &[&size(g.acilan)]));
        }
        self.draw_head(p, a, &title, &sub, faint(0xA8));
        self.scrolled(p, a, hits, |p, r, hits| {
            let mut y = r.y;
            let counting = if let Stage::Counting(s) = self.run.stage { Some(s) } else { None };
            let accent = p.theme.accent;
            if !self.run.note.is_empty() {
                y += self.notice(p, RectF { y, ..r }, MIND, tr("The fix didn't start"), &self.run.note, Vec::new(), hits);
            }
            let jobs = if counting.is_none() { self.run.mendable() } else { Vec::new() };
            if !jobs.is_empty() {
                let n = self.mendable_lines();
                let title = if n == 1 { tr("Adareva can fix one of them").to_string() } else { trf("Adareva can fix {} of them", &[&n]) };
                let label = if n == 1 { tr("Fix") } else { tr("Fix all") };
                y += self.notice(p, RectF { y, ..r }, accent, &title, tr("What will be done is written under each. Windows asks for an administrator's permission once."), vec![(label, Hit::Mend(jobs), true)], hits);
            }
            if let Some(s) = counting {
                y += self.notice(p, RectF { y, ..r }, MIND, &leaves_in(s, g.bitis == "kapat"), tr("Save your open files, or call it off below."), Vec::new(), hits);
            } else if !g.bitis_notu.is_empty() {
                y += self.notice(p, RectF { y, ..r }, faint(0x96), &g.bitis_notu, "", Vec::new(), hits);
            } else if self.run.wants_restart() && g.bitis != "kapat" {
                let buttons = if self.sure { vec![(tr("Cancel"), Hit::NoRestart, false), (tr("Yes, restart now"), Hit::Restart(true), false)] } else { vec![(tr("Restart…"), Hit::Restart(false), false)] };
                y += self.notice(p, RectF { y, ..r }, MIND, tr("A restart is needed"), tr("Some changes are completed when the PC restarts."), buttons, hits);
            }
            if !g.hata.is_empty() {
                y += self.notice(p, RectF { y, ..r }, TROUBLE, tr("Something unexpected went wrong"), &g.hata, Vec::new(), hits);
            }
            let did: Vec<Line> = g.yapilanlar.iter().map(|s| Line { text: s.clone(), ..Line::default() }).collect();
            let fix = g.ad == mend::SLUG;
            let done = (if fix { tr("Fixed") } else { tr("Done") }, did.iter().collect(), '\u{E73E}', GOOD, false);
            let on = counting.is_none();
            let open = [(tr("Warnings"), self.run.warnings(), '\u{E7BA}', MIND, on), (tr("Advice"), self.run.advice(), '\u{E76C}', accent, on), (tr("Left from the maintenance before"), self.run.rest(), '\u{E7BA}', MIND, on)];
            let lists: Vec<_> = if fix { [done].into_iter().chain(open).collect() } else { open.into_iter().chain([done]).collect() };
            for (name, list, glyph, c, on) in lists {
                if !list.is_empty() {
                    y += self.draw_list(p, RectF { y, ..r }, name, &list, glyph, c, on, hits);
                }
            }
            let n = self.run.deleted.len();
            if n > 0 && on {
                y += 8.0;
                y += self.notice(p, RectF { y, ..r }, faint(0x60), &trf("Lines deleted: {}", &[&n]), tr("If the same happens again, the next maintenance tells it with its date."), vec![(tr("Bring back"), Hit::PutBack(false), false)], hits);
            }
            y - r.y
        });
        let bar = self.bar(p, a);
        if matches!(self.run.stage, Stage::Counting(_)) {
            let hit = (!self.run.stopping).then_some(Hit::Stop);
            self.main_button(p, bar, if self.run.stopping { tr("Calling it off…") } else { tr("Call it off, stay on") }, hit, hits);
        } else {
            self.main_button(p, bar, tr("OK"), Some(Hit::Seen), hits);
        }
        self.report_buttons(p, bar, hits);
    }

    fn mendable_lines(&self) -> usize {
        self.run.found().iter().filter(|l| matches!(mend::of(&l.text, &self.run.progress.adimlar), Some(What::Jobs(..)))).count()
    }

    fn notice(&self, p: &mut Painter, r: RectF, c: Rgba, title: &str, text: &str, all: Vec<(&str, Hit, bool)>, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        let st = TextStyle { size: 12.5, color: faint(0xB4), ..TextStyle::default() };
        let mut bx = r.x + r.w - INSET;
        let mut buttons = Vec::new();
        for (label, hit, loud) in all {
            bx -= if loud { loud_width(p, label) } else { button_width(p, label) };
            buttons.push((bx, label, hit, loud));
            bx -= 10.0;
        }
        let w = bx - r.x - INSET - 16.0;
        let (l, th) = if text.is_empty() { (None, 0.0) } else { lines(p, text, w, &st) };
        let card = RectF { h: 44.0 + th + if text.is_empty() { 0.0 } else { 4.0 }, ..r };
        widgets::card(p, card);
        p.round_rect(RectF { x: card.x, y: card.y + 8.0, w: 3.0, h: card.h - 16.0 }, 1.5, c);
        p.text(title, RectF { x: r.x + INSET, y: r.y + 12.0, w, h: 20.0 }, &TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() });
        if let Some(l) = l {
            p.draw_lines(&l, r.x + INSET, r.y + 34.0, st.color);
        }
        for (x, label, hit, loud) in buttons {
            let by = card.y + (card.h - 30.0) / 2.0;
            let b = if loud { self.loud_button(p, x, by, label) } else { widgets::button(p, &self.ptr, x, by, label) };
            hits.push((b, hit));
        }
        card.h + 10.0
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_list(&self, p: &mut Painter, r: RectF, name: &str, list: &[&Line], glyph: char, c: Rgba, open: bool, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        const STEP: f32 = 9.0;
        const BUTTON: f32 = 30.0;
        const CROSS: f32 = 28.0;
        let head = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
        p.text(&format!("{name} ({})", list.len()), RectF { y: r.y + 8.0, h: 20.0, ..r }, &head);
        let right = r.x + r.w - INSET - if open { CROSS + 2.0 } else { 0.0 };
        if open && list.len() > 1 {
            let w = button_width(p, tr("Delete all"));
            let b = RectF { x: r.x + r.w - w, y: r.y + 3.0, w, h: 28.0 };
            widgets::button_in(p, &self.ptr, b, tr("Delete all"));
            hits.push((b, Hit::Delete(list.iter().map(|l| l.text.clone()).collect())));
        }
        let st = TextStyle { size: 13.0, color: faint(0xD8), ..TextStyle::default() };
        let under = TextStyle { size: 12.0, color: faint(0x96), ..TextStyle::default() };
        let x = r.x + INSET + 26.0;
        let w = right - x;
        let rows: Vec<_> = list
            .iter()
            .map(|line| {
                let s = &line.text;
                let (label, hit, about) = match mend::of(s, &self.run.progress.adimlar).filter(|_| open) {
                    Some(What::Jobs(jobs, about)) => (tr("Fix"), Some(Hit::Mend(jobs.to_vec())), tr(about)),
                    Some(What::IfAsked(jobs, about)) => (tr("Reset"), Some(Hit::Mend(jobs.to_vec())), tr(about)),
                    Some(What::Open(what, args)) => (tr("Open"), Some(Hit::Open(what, args)), ""),
                    None => ("", None, ""),
                };
                let bw = if hit.is_some() { button_width(p, label).max(84.0) } else { 0.0 };
                let w = if hit.is_some() { w - bw - 16.0 } else { w };
                let (l, h) = lines(p, s, w, &st);
                let when = if line.at > 0 { trf("Last time: {}.", &[&history::day_and_time(line.at, self.now)]) } else { String::new() };
                let about = [when.as_str(), about].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
                let (a, ah) = if about.is_empty() { (None, 0.0) } else { lines(p, about.trim_end_matches('.'), w, &under) };
                (l, h, a, ah, label, hit, bw)
            })
            .collect();
        let tall = |h: f32, ah: f32, hit: &Option<Hit>| (h + ah).max(if hit.is_some() { BUTTON } else { 0.0 });
        let inner: f32 = rows.iter().map(|(_, h, _, ah, _, hit, _)| tall(*h, *ah, hit) + STEP).sum::<f32>() - STEP;
        let card = RectF { y: r.y + 36.0, h: inner + 28.0, ..r };
        widgets::card(p, card);
        let mut y = card.y + 14.0;
        for ((l, h, a, ah, label, hit, bw), line) in rows.into_iter().zip(list) {
            let all = tall(h, ah, &hit);
            let ty = y + (all - h - ah) / 2.0;
            p.icon(glyph, RectF { x: r.x + INSET - 2.0, y: ty - 1.0, w: 18.0, h: 20.0 }, 11.0, c);
            if let Some(l) = l {
                p.draw_lines(&l, x, ty, st.color);
            }
            if let Some(a) = a {
                p.draw_lines(&a, x, ty + h, under.color);
            }
            if let Some(hit) = hit {
                let b = RectF { x: right - bw, y: y + (all - BUTTON) / 2.0, w: bw, h: BUTTON };
                widgets::button_in(p, &self.ptr, b, label);
                hits.push((b, hit));
            }
            if open {
                let b = RectF { x: r.x + r.w - INSET - CROSS + 8.0, y: y + (all - CROSS) / 2.0, w: CROSS, h: CROSS };
                widgets::cross(p, &self.ptr, b, 10.0);
                hits.push((b, Hit::Delete(vec![line.text.clone()])));
            }
            y += all + STEP;
        }
        36.0 + card.h + 12.0
    }

    fn draw_tools(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        self.draw_head(p, a, tr("Tools"), tr("Opens Windows' own pages"), faint(0xA8));
        self.scrolled(p, a, hits, |p, r, hits| {
            let mut y = r.y;
            for (i, t) in TOOLS.iter().enumerate() {
                let c = RectF { y, h: ROW_H, ..r };
                widgets::card(p, c);
                widgets::card_lit(p, c, self.ptr.look(c));
                let mut right = c.x + c.w - INSET;
                p.icon('\u{E8A7}', RectF { x: right - 16.0, w: 16.0, ..c }, 13.0, faint(0xA0));
                right -= 30.0;
                if let Some(on) = self.facts.hvci.filter(|_| t.name == HVCI) {
                    let (words, c2) = if on { (tr("On"), GOOD) } else { (tr("Off"), MIND) };
                    let st = TextStyle { size: 12.5, color: c2, align: Align::Right, ..TextStyle::default() };
                    p.text(words, RectF { x: right - 60.0, w: 60.0, ..c }, &st);
                    right -= 72.0;
                }
                let w = right - c.x - INSET;
                p.text(tr(t.name), RectF { x: c.x + INSET, y: c.y + 9.0, w, h: 20.0 }, &TextStyle { size: 14.0, color: WHITE, ..TextStyle::default() });
                p.text(tr(t.about), RectF { x: c.x + INSET, y: c.y + 29.0, w, h: 17.0 }, &TextStyle { size: 12.0, color: faint(0x96), ..TextStyle::default() });
                hits.push((c, Hit::Tool(i)));
                y += ROW_H + ROW_GAP;
            }
            y - r.y
        });
    }

    fn draw_undo(&self, p: &mut Painter, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let n = self.facts.undo;
        let sub = if n == 0 { tr("No setting is saved that the maintenance changed").to_string() } else { trf("Values the maintenance changed that go back to how they were: {}. Cleared files don't come back", &[&n]) };
        self.draw_head(p, a, tr("Put settings back"), &sub, faint(0xA8));
        self.scrolled(p, a, hits, |p, r, hits| {
            let mut y = r.y;
            if self.deleted > 0 {
                let title = trf("Lines deleted from the results: {}", &[&self.deleted]);
                y += self.notice(p, r, faint(0x60), &title, tr("They aren't told again unless they happen again."), vec![(tr("Bring back"), Hit::PutBack(true), false)], hits);
            }
            if n > 0 {
                let names: Vec<Line> = self.facts.undone.iter().map(|n| Line { text: n.to_string(), ..Line::default() }).collect();
                let accent = p.theme.accent;
                y += self.draw_list(p, RectF { y, ..r }, tr("What goes back"), &names.iter().collect::<Vec<_>>(), '\u{E7A7}', accent, false, hits);
            }
            y - r.y
        });
        let bar = self.bar(p, a);
        self.main_button(p, bar, tr("Put back"), (n > 0 && !self.run.active()).then_some(Hit::Start), hits);
        p.text(tr("It is completed by a restart."), bar, &TextStyle { size: 12.5, color: faint(0xA8), ..TextStyle::default() });
    }
}

fn draw_group(p: &mut Painter, r: RectF, g: Group) {
    let st = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text(g.name(), RectF { y: r.y + 8.0, h: 20.0, ..r }, &st);
    p.text(g.about(), RectF { y: r.y + 28.0, h: 17.0, ..r }, &TextStyle { size: 12.0, color: faint(0x8C), ..TextStyle::default() });
}

fn tick_box(p: &mut Painter, b: RectF, on: bool, free: bool, look: Look) {
    let accent = p.theme.accent;
    if on {
        p.round_rect(b, R_CONTROL, if look == Look::Pressed { Rgba(accent.0, accent.1, accent.2, 0xCC) } else { accent });
        p.icon('\u{E73E}', b, 13.0, INK);
    } else {
        p.round_rect(b, R_CONTROL, lit(0x06, look));
        p.round_rect_stroke(b, R_CONTROL, 1.0, faint(if free { 0x9E } else { 0x38 }));
    }
}

pub fn leaves_in(s: i32, off: bool) -> String {
    let time = format!("{}:{:02}", s / 60, s % 60);
    if off { trf("The PC shuts down in {}", &[&time]) } else { trf("The PC restarts in {}", &[&time]) }
}

#[cfg(test)]
mod tests {
    use super::super::facts::{Programs, Scan};
    use super::super::job_of;
    use super::super::run::Progress;
    use super::*;
    use crate::ui::painter::shot;

    fn said<const N: usize>(all: [&str; N]) -> Vec<Line> {
        all.map(|t| Line { text: t.into(), ..Line::default() }).to_vec()
    }

    fn day_ago(days: i64) -> i64 {
        chrono::Local::now().timestamp() - days * 86_400
    }

    fn facts() -> Facts {
        Facts {
            known: true,
            plan: ("Dengeli".into(), false),
            hags: Some(2),
            windowed: None,
            mouse_accel: true,
            hvci: Some(true),
            menu_ms: 400,
            fast_start: false,
            ads: 6,
            ad_id: true,
            telemetry: true,
            dumps: true,
            undo: 11,
            undone: ["Power plan", "Mouse acceleration", "Menu delay", "Ads and suggestions", "Telemetry service"].map(tr).to_vec(),
            drive: Some((120 << 30, 476 << 30)),
            bin: Some((14, 1_300_000_000)),
            cookies: vec!["Chrome", "Zen"],
            browsers: vec!["Zen"],
            launchers: vec!["Steam", "Discord"],
            temp: Some(3_400_000_000),
            programs: Some(Programs::Some(["Git", "7-Zip", "Mozilla Firefox", "OBS Studio"].map(String::from).to_vec())),
            scan: Some(Some(Scan { ended: Some(day_ago(11)), broken: false })),
            ..Facts::default()
        }
    }

    fn view(run: Run) -> View {
        let mut v = View::new();
        (v.facts, v.run, v.size) = (facts(), run, (START_W, START_H));
        v.last = Last::of_presets(&[(Preset::Full, day_ago(11)), (Preset::Quick, day_ago(1)), (Preset::Repair, day_ago(11)), (Preset::Settings, day_ago(75)), (Preset::Reports, day_ago(45))]);
        v.last.did(&["cokme", "internet", "dism", "sfc", "hizmet", "winsxs"], day_ago(11));
        v.take(Preset::Full);
        v
    }

    fn at(stage: Stage) -> Run {
        use crate::i18n::samples::in_english as en;
        let now = chrono::Local::now().timestamp();
        let steps = [en("Geri yükleme noktası", "Restore point"), en("Sağlık raporu (bakım öncesi durum)", "Health report (before the maintenance)"), en("Çökme analizi", "Crash analysis"), en("İnternet bağlantısı denetimi", "Internet connection check"), en("Geçici dosyalar", "Temporary files"), en("Tarayıcı önbellekleri", "Browser caches"), en("Oyun başlatıcı ve Discord önbellekleri", "Game launcher and Discord caches"), en("Windows Update indirme önbelleği", "Windows Update's download cache"), en("Disk Temizleme", "Disk Cleanup"), en("Sistem hizmetleri ve saat", "System services and clock"), en("Windows Update denetimi (sorun varsa onarım)", "Windows Update check (repair if there is a problem)"), en("Windows görüntüsü onarımı (DISM)", "Windows image repair (DISM)"), en("Sistem dosyası onarımı (SFC)", "System file repair (SFC)"), en("Virüs taraması (bütün diskler)", "Virus scan (all disks)")];
        let progress = Progress {
            durum: "calisiyor".into(),
            ad: "tam-bakim".into(),
            basladi: now - 23 * 60,
            bitti: now,
            adimlar: steps.map(String::from).to_vec(),
            adim: 12,
            adim_basi: now - 4 * 60,
            satir: en("Windows görüntüsü denetlenip onarılıyor (10-30 dk). Yüzde göstergesi uzun süre aynı yerde durabilir; bu normaldir.", "The Windows image is being checked and repaired (10-30 min). The percentage may stand still for a long time; that is normal.").into(),
            klasor: r"C:\BakimRaporlari\2026-12-23_19-20-05_tam-bakim".into(),
            rapor: r"C:\BakimRaporlari\Raporlar\2026-12-23 19.20 Tam bakım.txt".into(),
            yeniden_baslat: true,
            acilan: 4_500_000_000,
            yapilanlar: [en("Geri yükleme noktası oluşturuldu.", "A restore point was created."), en("Geçici dosyalar temizlendi: 2310 dosya, 3,2 GB (son 24 saatte kullanılanlara dokunulmadı).", "Temporary files cleared: 2310 files, 3.2 GB (what was used in the last 24 hours was left alone)."), en("Tarayıcı önbellekleri temizlendi: 410 MB (şifreler, geçmiş, çerezler ve açık sekmeler korunur).", "Browser caches cleared: 410 MB (passwords, history, cookies and open tabs are kept)."), en("SFC: sistem dosyalarında bozulma bulunmadı.", "SFC: no damage in the system files.")].map(String::from).to_vec(),
            uyarilar: said([en("Aygıt Yöneticisinde sorunlu bir aygıt var: Bilinmeyen aygıt (kod 28).", "Device Manager lists a device with a problem: Unknown device (code 28).")]),
            oneriler: said([en("Mozilla Firefox güncellenemedi; açıksa kapatıp Bakım penceresinde Programları güncelle işini yeniden çalıştır, olmazsa programın kendi güncelleyicisini kullan.", "Mozilla Firefox couldn't be updated; if it is open, close it and run Update programs again in the Maintenance window, or use the program's own updater."), en("Açılışta 14 program çalışıyor. Gerekmeyenleri Ayarlar > Uygulamalar > Başlangıç'tan kapatmak açılışı hızlandırır (Bakım penceresinde Araçlar > Başlangıç uygulamaları).", "Programs that start with the PC: 14. Turning off those you don't need in Settings > Apps > Startup makes it start faster (in the Maintenance window, Tools > Startup apps).")]),
            ..Progress::default()
        };
        Run { stage, progress, percent: Some(45), ..Run::default() }
    }

    fn drawn(name: &str, v: &mut View) -> Vec<(RectF, Hit)> {
        let (w, h) = v.size;
        let mut hits = Vec::new();
        for _ in 0..2 {
            hits.clear();
            shot::take(name, w as u32, h as u32, |p| {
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
    fn picture_upkeep_window() {
        crate::ui::painter::shot::speak();
        let mut v = view(Run::default());
        let hits = drawn("upkeep-choose", &mut v);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Start));
        (v.scroll, v.to_first) = (620.0, false);
        drawn("upkeep-choose-2", &mut v);
        v.scroll = 9000.0;
        let hits = drawn("upkeep-choose-3", &mut v);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Job("yazici")), "the last job shows at the end");
        v.size = (MIN_W, MIN_H - 44.0);
        v.take(Preset::Quick);
        drawn("upkeep-narrow", &mut v);
        v.size = (MIN_W, 566.0 - 32.0 - 44.0);
        drawn("upkeep-low", &mut v);
        let mut v = view(Run::default());
        for (name, p) in [("upkeep-repair", Preset::Repair), ("upkeep-settings", Preset::Settings)] {
            v.take(p);
            drawn(name, &mut v);
        }
        let mut v = view(Run::default());
        v.facts = Facts::default();
        drawn("upkeep-not-known-yet", &mut v);
        v = view(Run::default());
        v.page = Page::Tools;
        drawn("upkeep-tools", &mut v);
        v.page = Page::Undo;
        drawn("upkeep-undo", &mut v);
        v = view(at(Stage::Asking));
        drawn("upkeep-asking", &mut v);
        v = view(at(Stage::Running));
        let hits = drawn("upkeep-running", &mut v);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Stop) && !hits.iter().any(|(_, h)| matches!(h, Hit::Start | Hit::Job(_))));
        v = view(at(Stage::Over));
        drawn("upkeep-over", &mut v);
        v.sure = true;
        let hits = drawn("upkeep-over-sure", &mut v);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Restart(true)));
        v = view(at(Stage::Over));
        v.run.progress.uyarilar = said(["Çift önyükleme var ama Hızlı Başlangıç açık: Linux ile ortak kullanılan diskte veri bozulması riski var.", "Son 7 günde 2 mavi ekran (sistem çökmesi) yaşanmış."]);
        v.run.progress.uyarilar[1].at = day_ago(3);
        v.run.progress.oneriler = said(["Hızlı Başlangıç'ı kapat (Bakım penceresindeki ayarlarda var).", "Arka planda sürekli oyun kaydı açık ve ekran kartını sürekli meşgul ediyor. Kullanmıyorsan kapat (Bakım penceresindeki ayarlarda var).", "Bellek bütünlüğü kapalı: Battlefield 6 gibi çekirdek seviyesinde hile önleyici kullanan oyunlar için açık olması önerilir (Bakım penceresindeki ayarlardan açılır).", "İnternet sorunu için önce modemi 30 saniye kapatıp aç; düzelmezse Bakım penceresinde Sorun giderme > Ağ ayarlarını sıfırlama işini çalıştır."]);
        let hits = drawn("upkeep-mend", &mut v);
        let mends = |hits: &[(RectF, Hit)]| hits.iter().filter(|(_, h)| matches!(h, Hit::Mend(_))).count();
        assert_eq!(mends(&hits), 5, "all at once, and four lines");
        assert!(hits.iter().any(|(_, h)| *h == Hit::Mend(vec!["hizli-baslangic", "kayit"])) && hits.iter().any(|(_, h)| *h == Hit::Open("windowsdefender://coreisolation", "")));
        v.size = (MIN_W, MIN_H - 44.0);
        drawn("upkeep-mend-narrow", &mut v);
        let was = v.run.clone();
        v = view(at(Stage::Over));
        v.run.progress = Progress { ad: "duzeltme".into(), yapilanlar: vec!["Hızlı Başlangıç kapatıldı: artık 'Kapat' dediğinde Windows tamamen kapanıp temiz açılacak.".into()], rapor: r"C:\BakimRaporlari\Raporlar\x.txt".into(), ..Progress::default() };
        v.run.left = mend::still_open(was.found(), &[], &["hizli-baslangic"]);
        v.run.before = Some(Box::new(was));
        let hits = drawn("upkeep-mended-one", &mut v);
        assert_eq!(mends(&hits), 3);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Restart(false)), "the one before needs it still");
        let deletes = |hits: &[(RectF, Hit)]| hits.iter().filter_map(|(_, h)| if let Hit::Delete(t) = h { Some(t.len()) } else { None }).collect::<Vec<_>>();
        assert_eq!(deletes(&hits), [4, 1, 1, 1, 1]);
        v.run.deleted = v.run.left[..2].iter().map(|l| l.text.clone()).collect();
        let hits = drawn("upkeep-deleted-two", &mut v);
        assert_eq!(deletes(&hits), [2, 1, 1]);
        assert!(hits.iter().any(|(_, h)| *h == Hit::PutBack(false)));
        v.run.deleted = v.run.left.iter().map(|l| l.text.clone()).collect();
        assert!(deletes(&drawn("upkeep-deleted-all", &mut v)).is_empty());
        (v.page, v.deleted) = (Page::Undo, 4);
        assert!(drawn("upkeep-undo-deleted", &mut v).iter().any(|(_, h)| *h == Hit::PutBack(true)));
        v = view(at(Stage::Counting(105)));
        v.run.progress.bitis = "kapat".into();
        let hits = drawn("upkeep-counting", &mut v);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Stop));
        drawn("upkeep-broken", &mut view(at(Stage::Broken)));
        drawn("upkeep-refused", &mut view(Run { stage: Stage::Refused("Yönetici izni verilmedi, hiçbir şey yapılmadı.".into()), ..Run::default() }));
    }

    #[test]
    #[ignore = "draws pictures"]
    fn picture_upkeep_disk() {
        crate::ui::painter::shot::speak();
        let now = chrono::Local::now().timestamp();
        let at = |over: bool| {
            let mut v = view(Run::default());
            v.page = Page::Disk;
            v.now = now;
            v.disk = page::samples::disk(page::samples::tree(now), over, now);
            v
        };
        let mut v = at(true);
        let hits = drawn("disk-files", &mut v);
        assert!(hits.iter().filter(|(_, h)| matches!(h, Hit::Disk(page::Hit::Pick(_)))).count() > 9);
        v.disk.choose("yedek-2026-12.img");
        drawn("disk-file", &mut v);
        v.disk.sure();
        drawn("disk-file-sure", &mut v);
        v.scroll = 9000.0;
        v.disk.choose("sunum.pptx");
        drawn("disk-files-end", &mut v);
        v.scroll = 0.0;
        v.disk.go("C:/Users/ada/AppData").choose("ext4.vhdx");
        drawn("disk-appdata", &mut v);
        v.disk.go("").view(true);
        drawn("disk-folders", &mut v);
        v.disk.go("C:");
        let hits = drawn("disk-folders-c", &mut v);
        assert!(hits.iter().filter(|(_, h)| matches!(h, Hit::Disk(page::Hit::Enter(_)))).count() > 9);
        v.disk.go("C:/Users/ada/AppData/Local/Browser/User Data/Default/Cache");
        drawn("disk-folders-deep", &mut v);
        v.size = (MIN_W, MIN_H - 44.0);
        drawn("disk-narrow-deep", &mut v);
        v.disk.go("D:/SteamLibrary");
        drawn("disk-narrow-game", &mut v);
        v.disk.go("").view(false).choose("sunum.pptx");
        drawn("disk-narrow", &mut v);
        v.size = (MIN_W, 566.0 - 32.0 - 44.0);
        drawn("disk-low", &mut v);
        v.size = (MIN_W, MIN_H - 44.0);
        v.disk.binned(118 << 30).go("");
        let hits = drawn("disk-narrow-binned", &mut v);
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::Disk(page::Hit::Job("cop")))));
        drawn("disk-looking", &mut at(false));
        v = at(false);
        v.disk = page::samples::disk(crate::upkeep::disk::tree::Tree::new(), false, now);
        drawn("disk-begun", &mut v);
        v = at(true);
        v.size = (1500.0, 1000.0);
        v.disk.view(true);
        drawn("disk-wide", &mut v);
    }

    #[test]
    #[ignore = "draws pictures"]
    fn picture_upkeep_words_of_the_disk() {
        crate::ui::painter::shot::speak();
        let now = chrono::Local::now().timestamp();
        let mut v = view(Run::default());
        (v.page, v.now, v.size) = (Page::Disk, now, (MIN_W, MIN_H - 44.0));
        let lang = crate::i18n::current().code();
        for over in [true, false] {
            v.disk = page::samples::disk(page::samples::tree(now), over, now);
            for file in ["film-01.mkv", "sunum.pptx", "data_3", "ext4.vhdx", "pagefile.sys", "engine.dll", "veri.pak", "kurulum.tmp"] {
                v.disk.choose(file);
                drawn(&format!("words-{lang}-{file}"), &mut v);
            }
            v.disk.choose("film-01.mkv").sure();
            drawn(&format!("words-{lang}-sure"), &mut v);
            v.disk.view(true);
            for dir in ["", "C:", "C:/Users/ada/Videos", "D:/SteamLibrary", "D:/Yedekler", "C:/Program Files", "C:/Program Files/WindowsApps/Player"] {
                v.disk.go(&if lang == "en" { dir.replace("Yedekler", "Backups") } else { dir.into() });
                drawn(&format!("words-{lang}-dir{}", dir.len()), &mut v);
            }
            v.disk.view(false);
        }
    }

    #[test]
    fn a_preset_ticks_its_jobs_and_a_change_makes_it_the_users_own() {
        let mut v = view(Run::default());
        assert_eq!(v.preset(), Some(Preset::Full));
        assert_eq!(v.order().1, "tam-bakim");
        for p in Preset::ALL {
            v.take(p);
            assert_eq!(v.preset(), Some(p), "{}", p.name());
        }
        v.take(Preset::Quick);
        v.flip("cop");
        assert_eq!((v.preset(), v.order().1), (None, "secilen-isler"));
        assert!(v.order().0.contains(&"cop"));
        assert_eq!((v.groups[0], v.groups[1]), (Group::Cleaning, Group::Reports));
        v.flip("cop");
        assert_eq!(v.preset(), Some(Preset::Quick));
        v.chosen = vec!["golge"];
        assert_eq!(v.order(), (vec!["golge"], "sorun-giderme"));
        v.page = Page::Undo;
        assert_eq!(v.order(), (vec![UNDO], "geri-alma"));
    }

    #[test]
    fn the_sidebars_lines_have_room_in_a_low_window() {
        assert_eq!(nav_step(START_H - 44.0), NAV_STEP);
        for h in [MIN_H - 44.0, 490.0, 420.0] {
            let step = nav_step(h);
            assert!(step - nav_gap(step) >= 19.0, "{h}: {step}");
            assert!(NAV_TOP + NAV_LINES * step - nav_gap(step) + NAV_OTHER <= h - REMIND_H, "{h}: {step}");
        }
    }

    #[test]
    fn the_list_begins_with_the_first_job_of_the_preset() {
        let mut v = view(Run::default());
        for size in [(MIN_W, MIN_H - 44.0), (1400.0, 1300.0)] {
            v.size = size;
            for p in Preset::ALL {
                v.take(p);
                let hits = drawn("upkeep-first", &mut v);
                let (r, id) = hits.iter().find_map(|(r, h)| if let Hit::Job(id) = h { Some((*r, *id)) } else { None }).unwrap();
                let ticked: Vec<&str> = v.groups.iter().flat_map(|g| JOBS.iter().filter(move |j| j.group == *g)).filter(|j| v.ticked(j)).map(|j| j.id).collect();
                let begins = if p == Preset::Settings { "guc" } else { ticked[0] };
                assert!(!ticked.contains(&"guc"));
                let first = if id == begins { r } else { hits.iter().find(|(_, h)| *h == Hit::Job(begins)).unwrap().0 };
                assert!(first.y >= TOP && first.y <= TOP + HEAD_H + 1.0, "{} at {size:?}: {begins} at {}", p.name(), first.y);
                assert_eq!(first.h, ROW_H, "all of it shows");
            }
        }
        v.size = (START_W, START_H);
        v.take(Preset::Repair);
        drawn("upkeep-first", &mut v);
        let at = v.scroll;
        assert!(at > 0.0, "the jobs above it aren't its own");
        v.flip("gecici");
        drawn("upkeep-first", &mut v);
        assert_eq!(v.scroll, at);
        v.scroll = 0.0;
        drawn("upkeep-first", &mut v);
        assert_eq!(v.scroll, 0.0);
    }

    #[test]
    fn what_is_so_already_isnt_done_again() {
        let mut v = view(Run::default());
        let (jobs, _) = v.order();
        assert!(jobs.contains(&"gecici") && !jobs.contains(&"guc") && !jobs.contains(&"fare"), "a full one leaves the user's own settings");
        v.take(Preset::Settings);
        let (jobs, _) = v.order();
        assert!(!jobs.contains(&"guc") && jobs.contains(&"menu"), "the power plan is for whoever ticks it");
        v.flip("guc");
        assert!(v.order().0.contains(&"guc"));
        v.flip("guc");
        for done in ["kayit", "hags", "hizli-baslangic", "dokum", "windows-old", "gorsel"] {
            assert!(!jobs.contains(&done), "{done}");
        }
        v.take(Preset::Full);
        assert!(v.order().0.contains(&"disk-onar"));
        v.flip("chkdsk");
        assert!(!v.order().0.contains(&"disk-onar"));
        assert!(!v.free(job_of("disk-onar").unwrap()));
    }

    #[test]
    fn the_time_left_reads_well() {
        assert_eq!(leaves_in(118, true), "The PC shuts down in 1:58");
        assert_eq!(leaves_in(9, false), "The PC restarts in 0:09");
    }
}
