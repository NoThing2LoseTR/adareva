use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_MAINWINDOW, DWMWA_CAPTION_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, KillTimer, SetTimer, WM_TIMER, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetSystemMetrics, GetWindowLongPtrW, HICON, PostMessageW, IDC_ARROW, IMAGE_ICON, IsIconic, LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, MINMAXINFO,
    SM_CXSMICON, SM_CYSMICON, RegisterClassExW, SW_RESTORE, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR,
    WM_APP, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY,
    WM_SIZE, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

use super::apps::{self, AppsHit};
use super::calendars::{self, CalHit, PROVIDERS};
use super::edit::{SaveError, toml_array, toml_string};
use super::extra::{self, Do};
use super::find::{self, Place};
use super::guide;
use crate::calendar::feeds::{self, Check};
use super::lines;
use super::model::{Control, GUIDE_COLOUR, Page, Row, cards, chosen_language, languages, needs, pages, picked, picked_on, screen_of, slider_toml, slider_value, toggle_panel, told};
use super::notes::Notes;
use super::pc::{self, Entry, PcHit, Step, Typing};
use super::qr;
use super::report::{self, ReportHit};
use super::tray::{self, TrayApp, TrayHit};
use super::widgets::{self, INSET, Look, Pointer, R_CARD, R_CONTROL, faint, ink, lit};
use crate::backup;
use crate::clipboard::watch as clip;
use crate::config::{self, Config, Rgba, Theme};
use crate::events::{AppEvent, EventSender};
use crate::helpers::{self, Getting, Helper};
use crate::sensors::arrange;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::music::ear::Sound;
use crate::music::line::{Moment, Motion};
use crate::render::device::RenderDevice;
use crate::sensors::{Overview, guests};
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::tools::filee::packs;
use crate::ui::touch;
use crate::update::Status;
use crate::update::file::State as FileUpdate;

const CLASS: PCWSTR = w!("AdarevaSettings");
const START_W: f32 = 940.0;
const START_H: f32 = 660.0;
const MIN_W: f32 = 780.0;
const MIN_H: f32 = 520.0;
const SIDEBAR_W: f32 = 236.0;
const PAD: f32 = 32.0;
const TITLE_Y: f32 = 26.0;
const SUBTITLE_Y: f32 = 64.0;
const TROUBLE: Rgba = Rgba(0xFF, 0x8A, 0x8A, 0xFF);
const TOP: f32 = 104.0;
const CONTENT_MAX_W: f32 = 1400.0;
const CARD_GAP: f32 = 18.0;
const BOTTOM_ROOM: f32 = 28.0;
const WHEEL_STEP: f32 = 60.0;
const NAV_TOP: f32 = 82.0;
const NAV_UNDER_SEARCH: f32 = 106.0;
const NAV_UNDER_SEARCH_LOW: f32 = 54.0;
const LOW: f32 = 560.0;
const SEARCH_H: f32 = 32.0;
const FOUND_H: f32 = 60.0;
const FOUND_HEAD_H: f32 = 42.0;
const NOTHING_H: f32 = 108.0;
const LIT_MS: u64 = 1800;
const LIT_FADE_MS: u64 = 700;
const NAV_STEP: f32 = 40.0;
const NAV_GAP: f32 = 3.0;
const FIELD_ROOM: f32 = 24.0;
const NAV_X: f32 = 8.0;
const NAV_ICON: f32 = 16.0;
const NAV_BAR_W: f32 = 3.0;
const NAV_BAR_H: f32 = 16.0;
const PREVIEW_H: f32 = 122.0;
const WM_MOUSELEAVE: u32 = 0x02A3;
const MK_LBUTTON: usize = 0x0001;

thread_local! {
    static OPEN: Cell<isize> = const { Cell::new(0) };
    static GUIDE: Cell<bool> = const { Cell::new(false) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static LATER: RefCell<VecDeque<(u32, WPARAM, LPARAM)>> = const { RefCell::new(VecDeque::new()) };
    static DOOMED: Cell<*mut Win> = const { Cell::new(std::ptr::null_mut()) };
}

const WM_REDRAW_NOW: u32 = WM_APP + 1;
const WM_REREAD_NOW: u32 = WM_APP + 2;
const WM_TRAY_NOW: u32 = WM_APP + 3;
const WM_GUIDE_NOW: u32 = WM_APP + 4;
const MAX_LATER: usize = 64;

#[derive(Clone, Debug)]
enum Hit {
    Nav(usize),
    Search,
    NoSearch,
    Found(Place),
    Toggle(&'static str, &'static str, bool),
    Choice(&'static str, &'static str, &'static str),
    Language(&'static str),
    Slider(usize, RectF),
    Panel(&'static str, bool),
    Pack(&'static str, Do),
    Notes(usize),
    Theme(String),
    Unmute(String),
    Unskip(String),
    OpenData,
    OpenConfig,
    Windows(&'static str),
    OpenPanel,
    OpenMatching,
    CopyAddress,
    ShowPicture,
    HidePicture,
    Export,
    ChooseBackup,
    Restore,
    ForgetBackup,
    CheckUpdate,
    UpdateFile,
    InstallUpdate,
    Project,
    Cal(CalHit),
    Apps(AppsHit),
    Tray(TrayHit),
    Pc(PcHit),
    Report(ReportHit),
    Guide,
    Book,
    OpenTab(crate::panels::PanelId),
    Get(Helper),
    LetIn,
    PhoneHelp,
    Step(Option<usize>),
}

impl Hit {
    fn is_of_sidebar(&self) -> bool {
        matches!(self, Hit::Nav(_) | Hit::Search | Hit::NoSearch)
    }
}

const TIMER_CHECK: usize = 1;
const TIMER_APPS: usize = 2;
const CHECK_MS: u32 = 250;
const TIMER_SLIDE: usize = 3;
const TIMER_BACKUP: usize = 4;
const TIMER_LINES: usize = 5;
const LINES_FRAME_MS: u32 = 33;
const TIMER_PC: usize = 6;
const TIMER_USAGE: usize = 7;
const USAGE_MS: u32 = 3000;
const TIMER_PACKS: usize = 9;
const PACKS_BUSY_MS: u32 = 150;
const PACKS_MS: u32 = 2000;
const TIMER_LIT: usize = 8;
const LIT_FRAME_MS: u32 = 40;
const LOOK_MS: u32 = 2000;
const COPIED_FOR: Duration = Duration::from_secs(3);
const SLIDE_FRAME_MS: u32 = 15;

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    app: EventSender,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    view: View,
    hits: Vec<(RectF, Hit)>,
    finger: Option<((f32, f32), f32, bool)>,
    tracking: bool,
    half: Option<u16>,
    scale: f32,
    light: bool,
}

struct View {
    pages: Vec<Page>,
    page: usize,
    guide: bool,
    cfg: Config,
    scroll: f32,
    drag: Option<(usize, RectF, f32)>,
    provider: usize,
    apps_said: Option<&'static str>,
    unsaved: Option<String>,
    ptr: Pointer,
    size: (f32, f32),
    flip: Option<(&'static str, &'static str, bool, Instant)>,
    tray: Vec<TrayApp>,
    usage: Option<(crate::footprint::Look, Option<f32>)>,
    packs: Vec<extra::Seen>,
    notes: Notes,
    motion: RefCell<Motion>,
    seen: Overview,
    code: Option<(String, u64)>,
    devices: Vec<guests::Device>,
    copied: Option<Instant>,
    helps: [Getting; 2],
    setting: arrange::State,
    picture: Option<qr::Picture>,
    shut: bool,
    typing: Option<Typing>,
    search: Option<Typing>,
    asking: bool,
    found: Vec<Place>,
    chosen: usize,
    lit: Option<(&'static str, Instant, f32)>,
    details: Vec<(&'static str, String)>,
    busy: bool,
    long: RefCell<Long>,
}

#[derive(Default)]
struct Long {
    rows: HashMap<&'static str, (u32, u32)>,
    of: (usize, u32, &'static str),
}

pub fn open_guide(dev: &RenderDevice, app: &EventSender) {
    open(dev, app);
    tell(WM_GUIDE_NOW);
}

pub fn open(dev: &RenderDevice, app: &EventSender) {
    let open = OPEN.with(|o| o.get());
    if open != 0 {
        let h = HWND(open as *mut _);
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            raise(h);
        }
        return;
    }
    if let Err(e) = create(dev, app) {
        log::debug(&format!("settings window failed: {e}"));
    }
}

pub fn is_open() -> bool {
    OPEN.get() != 0
}

pub fn at_work() -> bool {
    let fetches = [Helper::Hwinfo, Helper::Adb].into_iter().any(|h| helpers::state(h) == Getting::Now);
    GUIDE.get() || fetches || matches!(arrange::state(), arrange::State::Now(_)) || backup::state() == backup::State::Choosing
}

pub fn refresh() {
    tell(WM_REDRAW_NOW);
}

pub fn reread() {
    tell(WM_REREAD_NOW);
}

pub fn tray_changed() {
    tell(WM_TRAY_NOW);
}

fn tell(msg: u32) {
    let open = OPEN.get();
    if open != 0 {
        let _ = run(HWND(open as *mut _), msg, WPARAM(0), LPARAM(0));
    }
}

fn create(dev: &RenderDevice, app: &EventSender) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hIconSm: LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR)
                .map(|h| HICON(h.0))
                .unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            &HSTRING::from(tr("Adareva Settings")),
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
        let win = Win::new(hwnd, dev.clone(), app.clone(), scale)?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        OPEN.with(|o| o.set(hwnd.0 as isize));
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        raise(hwnd);
        let _ = run(hwnd, WM_SIZE, WPARAM(0), LPARAM(0));
    }
    Ok(())
}

pub fn raise(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetForegroundWindow(h);
    }
}

const CAPTION: u32 = 0xFFFF_FFFF;
const CAPTION_TEXT: u32 = 0xFFFF_FFFF;

const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);
const SOLID_LIGHT: Rgba = Rgba(0xF3, 0xF3, 0xF3, 0xFF);
const TROUBLE_LIGHT: Rgba = Rgba(0xC4, 0x2B, 0x1C, 0xFF);

pub fn glass(hwnd: HWND, light: bool) {
    unsafe {
        let dark = BOOL::from(!light);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const BOOL).cast(), size_of::<BOOL>() as u32);
        for (attr, color) in [(DWMWA_CAPTION_COLOR, CAPTION), (DWMWA_TEXT_COLOR, CAPTION_TEXT)] {
            let _ = DwmSetWindowAttribute(hwnd, attr, (&color as *const u32).cast(), size_of::<u32>() as u32);
        }
        if !crate::winver::is_11() {
            return;
        }
        let kind = DWMSBT_MAINWINDOW;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &kind as *const _ as *const std::ffi::c_void, size_of_val(&kind) as u32);
        let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
    }
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCDESTROY {
        let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
        if !p.is_null() {
            if BUSY.get() {
                DOOMED.set(p);
            } else {
                drop(unsafe { Box::from_raw(p) });
            }
        }
        OPEN.with(|o| o.set(0));
        GUIDE.set(false);
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if msg == WM_GETMINMAXINFO {
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        (info.ptMinTrackSize.x, info.ptMinTrackSize.y) = crate::window::fit::least(hwnd, (MIN_W, MIN_H), scale);
        return LRESULT(0);
    }
    if msg == WM_CLOSE {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return LRESULT(0);
    }
    run(hwnd, msg, wparam, lparam).unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
}

fn run(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if BUSY.get() {
        if matches!(msg, WM_SIZE | WM_CAPTURECHANGED | WM_ACTIVATE | WM_TIMER | WM_REDRAW_NOW | WM_REREAD_NOW | WM_TRAY_NOW | WM_GUIDE_NOW) {
            LATER.with_borrow_mut(|q| q.push_back((msg, wparam, lparam)));
        }
        return None;
    }
    BUSY.set(true);
    let answer = state(hwnd).and_then(|w| w.handle(msg, wparam, lparam));
    for _ in 0..MAX_LATER {
        let Some((m, w, l)) = LATER.with_borrow_mut(|q| q.pop_front()) else { break };
        if m == WM_CAPTURECHANGED && unsafe { GetCapture() } == hwnd {
            continue;
        }
        if let Some(win) = state(hwnd) {
            let _ = win.handle(m, w, l);
        }
    }
    LATER.with_borrow_mut(|q| q.clear());
    BUSY.set(false);
    let doomed = DOOMED.replace(std::ptr::null_mut());
    if !doomed.is_null() {
        drop(unsafe { Box::from_raw(doomed) });
    }
    answer
}

impl Win {
    fn new(hwnd: HWND, dev: RenderDevice, app: EventSender, scale: f32) -> Result<Win> {
        backup::forget();
        if backup::state() == backup::State::Choosing {
            unsafe {
                SetTimer(Some(hwnd), TIMER_BACKUP, CHECK_MS, None);
            }
        }
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        target.SetRoot(&root)?;
        let content = c.CreateSpriteVisual()?;
        root.Children()?.InsertAtTop(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        Ok(Win {
            hwnd,
            dev,
            app,
            _target: target,
            content,
            surface,
            text: TextCache::default(),
            view: View::new(read_config()),
            hits: Vec::new(),
            finger: None,
            tracking: false,
            half: None,
            scale,
            light: false,
        })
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
                if wparam.0 & 0xFFFF == 0 {
                    self.keep_typed();
                }
                self.view.take(read_config());
                self.redraw();
                return None;
            }
            WM_LBUTTONDOWN => {
                let at = self.dip(lparam);
                self.finger = None;
                self.view.ptr = Pointer { at: Some(at), down: true };
                if touch::from_finger() && !matches!(self.hit_at(at), Some(Hit::Slider(..))) {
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
                        self.view.scroll -= y - *last;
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
            WM_CAPTURECHANGED => {
                self.finger = None;
                if self.view.drag.is_some() {
                    self.on_drag_end();
                }
            }
            WM_MOUSEMOVE if self.view.drag.is_some() => self.on_drag(self.dip(lparam).0),
            WM_LBUTTONUP if self.view.drag.is_some() => self.on_drag_end(),
            WM_MOUSEMOVE => self.on_hover(self.dip(lparam), wparam.0 & MK_LBUTTON != 0),
            WM_LBUTTONUP => {
                if self.view.ptr.down {
                    self.view.ptr.down = false;
                    self.redraw();
                }
            }
            WM_MOUSELEAVE => self.on_leave(),
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
                self.view.scroll -= delta / 120.0 * WHEEL_STEP;
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_APPS => {
                if !apps::looking() {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_APPS);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_SLIDE => {
                let done = self.view.flip.is_none_or(|(.., at)| at.elapsed() >= Duration::from_millis(widgets::SWITCH_MS));
                if done {
                    self.view.flip = None;
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_SLIDE);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_LINES => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_LINES);
                    if !IsIconic(self.hwnd).as_bool() {
                        self.redraw();
                    }
                }
            }
            WM_TIMER if wparam.0 == TIMER_CHECK => {
                if feeds::check() != Check::Checking {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_CHECK);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_BACKUP => {
                if backup::state() != backup::State::Choosing {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_BACKUP);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_PC => self.on_pc_seen(),
            WM_TIMER if wparam.0 == TIMER_LIT => {
                if !self.view.keep_lit() {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_LIT);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_PACKS => {
                let was = std::mem::take(&mut self.view.packs);
                self.look_at_packs();
                if was != self.view.packs {
                    self.redraw();
                }
            }
            WM_TIMER if wparam.0 == TIMER_USAGE => {
                self.look_at_usage();
                self.redraw();
            }
            WM_KEYDOWN if self.view.picture.is_some() && matches!(VIRTUAL_KEY(wparam.0 as u16), VK_ESCAPE | VK_RETURN) => {
                self.hide_picture();
                self.redraw();
            }
            WM_CHAR if self.view.typing.is_some() => {
                if let Some(c) = crate::app::joined(&mut self.half, wparam.0 as u16) {
                    let step = self.view.typing.as_mut().map_or(Step::Nothing, |t| t.char(c));
                    self.on_typed(step);
                }
            }
            WM_CHAR if self.view.can_search() => {
                if let Some(c) = crate::app::joined(&mut self.half, wparam.0 as u16) {
                    self.on_asked_char(c);
                }
            }
            WM_KEYDOWN if self.view.guide && matches!(VIRTUAL_KEY(wparam.0 as u16), VK_RETURN | VK_RIGHT | VK_LEFT) => {
                let (page, last) = (self.view.page, self.view.pages.len() - 1);
                match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_LEFT => self.on_step(Some(page.saturating_sub(1))),
                    VK_RIGHT => self.on_step(Some((page + 1).min(last))),
                    _ => self.on_step((page < last).then_some(page + 1)),
                }
            }
            WM_KEYDOWN if self.view.typing.is_some() => {
                let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
                match self.view.typing.as_mut().map_or(Step::Nothing, |t| t.key(VIRTUAL_KEY(wparam.0 as u16), ctrl, shift)) {
                    Step::Nothing => return None,
                    step => self.on_typed(step),
                }
            }
            WM_KEYDOWN if self.view.can_search() && self.view.asking => {
                let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
                match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_DOWN => self.view.choose(1),
                    VK_UP => self.view.choose(-1),
                    key => match self.view.search.as_mut().map_or(Step::Nothing, |t| t.key(key, ctrl, shift)) {
                        Step::Nothing => return None,
                        _ => {}
                    },
                }
                self.redraw();
            }
            WM_CLOSE => {
                self.hide_picture();
                self.keep_typed();
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
            WM_GUIDE_NOW => self.show(View::guide(read_config())),
            WM_REDRAW_NOW => {
                self.view.hear_guests();
                self.redraw();
            }
            WM_TRAY_NOW => {
                if self.look_at_tray() {
                    self.view.clamp_scroll();
                    self.redraw();
                }
            }
            WM_REREAD_NOW => {
                self.view.take(read_config());
                self.retitle();
                self.redraw();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn show(&mut self, view: View) {
        self.keep_typed();
        self.view = View { size: self.view.size, ptr: self.view.ptr, ..view };
        self.retitle();
        self.redraw();
    }

    fn on_step(&mut self, to: Option<usize>) {
        match to {
            Some(page) => {
                self.view.page = page;
                self.view.scroll = 0.0;
                self.redraw();
            }
            None => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
        }
    }

    fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        let x = x / self.scale;
        (if crate::i18n::rtl() { self.view.size.0 - x } else { x }, y / self.scale)
    }

    fn on_hover(&mut self, at: (f32, f32), down: bool) {
        if touch::from_finger() {
            return;
        }
        self.track_leave();
        let was = (under(&self.hits, self.view.ptr.at), self.view.ptr.down);
        self.view.ptr = Pointer { at: Some(at), down };
        if (under(&self.hits, self.view.ptr.at), down) != was {
            self.redraw();
        }
    }

    fn on_leave(&mut self) {
        self.tracking = false;
        let was = under(&self.hits, self.view.ptr.at);
        self.view.ptr = Pointer::default();
        if was.is_some() {
            self.redraw();
        }
    }

    fn track_leave(&mut self) {
        if self.tracking {
            return;
        }
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
    }

    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let (pw, ph) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if (pw, ph) != (self.view.size.0 * self.scale, self.view.size.1 * self.scale) || self.view.size.0 == 0.0 {
            if let Err(e) = self.resize(pw, ph) {
                log::debug(&format!("settings resize failed: {e}"));
                return;
            }
            self.view.size = (pw / self.scale, ph / self.scale);
        }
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

    fn start_slide(&mut self, table: &'static str, key: &'static str, on: bool) {
        self.view.flip = Some((table, key, on, Instant::now()));
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_SLIDE, SLIDE_FRAME_MS, None);
        }
    }

    fn redraw(&mut self) {
        self.view.notes.keep_up();
        let active = self.view.cfg.active_theme();
        let accent = active.accent;
        let light = is_light_theme(active);
        if light != self.light {
            self.light = light;
            glass(self.hwnd, light);
        }
        widgets::set_light(light);
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: widgets::window_accent(accent), ..Theme::default() };
        let mut hits = Vec::new();
        let surface = self.surface.clone();
        let dwrite = self.dev.dwrite.clone();
        self.view.clamp_scroll();
        let blur = crate::render::blur_behind();
        let view = &self.view;
        let res = draw_on(&surface, &dwrite, &self.text, &theme, self.scale, |p| view.draw(p, !blur, &mut hits));
        if let Err(e) = res {
            log::debug(&format!("settings draw failed: {e}"));
        }
        widgets::set_light(false);
        self.hits = hits;
        if self.view.moves() {
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_LINES, LINES_FRAME_MS, None);
            }
        }
    }

    fn hit_at(&self, (x, y): (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h).map(|(_, h)| h.clone())
    }

    fn on_down(&mut self, (x, y): (f32, f32)) {
        let hit = self.hit_at((x, y));
        if let Some(Hit::Pc(PcHit::Field(entry))) = &hit
            && let Some(t) = self.view.typing.as_mut()
            && t.entry == *entry
        {
            t.point(x, held(VK_SHIFT));
            self.redraw();
            return;
        }
        let typed = self.keep_typed() | std::mem::replace(&mut self.view.asking, matches!(hit, Some(Hit::Search)));
        let Some(hit) = hit else {
            if typed {
                self.redraw();
            }
            return;
        };
        match hit {
            Hit::Nav(i) => self.go_to_page(i),
            Hit::Search => {
                let t = self.view.search.get_or_insert_with(|| Typing::start(Entry::Search, ""));
                t.point(x, typed && held(VK_SHIFT));
            }
            Hit::NoSearch => self.view.look_for(None),
            Hit::Found(place) => self.go_to(place),
            Hit::Toggle(t, k, on) => {
                self.start_slide(t, k, on);
                let value = on.to_string();
                match needs(t, k, on) {
                    Some(other) => self.write_all(t, &[(k, &value), (other, "true")]),
                    None => self.write(t, k, &value),
                }
            }
            Hit::Choice(t, k, v) if let Some((at, count)) = screen_of(k) => {
                let keys = picked_on(&self.view.cfg.taskbar, at, count, v);
                self.write_all(t, &keys.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
            }
            Hit::Choice(t, k, v) => {
                let keys = picked(t, k, v);
                self.write_all(t, &keys.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
            }
            Hit::Panel(name, on) => {
                let list = toggle_panel(&self.view.cfg.panels, name, on);
                if list.is_empty() {
                    self.redraw();
                    return;
                }
                self.start_slide("panels", name, on);
                self.write_all("", &[("panels", &toml_array(&list)), ("panels_version", &config::PANELS_VERSION.to_string())]);
            }
            Hit::Theme(name) => self.write("", "theme", &toml_string(&name)),
            Hit::Language(code) => self.write("general", "language", &toml_string(code)),
            Hit::Unmute(app) => {
                let list: Vec<String> = self.view.cfg.notifications.muted_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("notifications", "muted_apps", &toml_array(&list));
            }
            Hit::Unskip(app) => {
                let list: Vec<String> = self.view.cfg.clipboard.skip_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("clipboard", "skip_apps", &toml_array(&list));
            }
            Hit::OpenData => shell_open(&config::data_dir().to_string_lossy()),
            Hit::OpenPanel => shell_open(&crate::sensors::local_url()),
            Hit::OpenMatching => shell_open(&format!("{}kurulum", crate::sensors::local_url())),
            Hit::ShowPicture => {
                self.view.picture = qr::Picture::new();
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_PC, CHECK_MS, None);
                }
            }
            Hit::HidePicture => self.hide_picture(),
            Hit::CopyAddress => {
                if copy_address(self.hwnd) {
                    self.view.copied = Some(Instant::now());
                }
            }
            Hit::Get(which) => self.get(which),
            Hit::LetIn => crate::setup::wall::ask(),
            Hit::PhoneHelp => shell_open(&format!("{}kurulum#telefon", crate::sensors::local_url())),
            Hit::Windows(page) => shell_open(page),
            Hit::OpenConfig => shell_open(&config::config_path().to_string_lossy()),
            Hit::Export | Hit::ChooseBackup => {
                if matches!(hit, Hit::Export) { backup::export() } else { backup::choose() }
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_BACKUP, CHECK_MS, None);
                }
            }
            Hit::Restore => {
                if backup::restore() {
                    crate::update::ask_restart();
                }
            }
            Hit::ForgetBackup => backup::forget(),
            Hit::CheckUpdate => crate::update::check_now(),
            Hit::UpdateFile => crate::update::from_file(),
            Hit::InstallUpdate => crate::update::ask_install(),
            Hit::Project => {
                if let Some(page) = crate::update::page_to_read() {
                    shell_open(&page);
                }
            }
            Hit::Slider(i, track) => {
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.view.drag = Some((i, track, 0.0));
                self.on_drag(x);
                return;
            }
            Hit::Book => crate::guides::open(),
            Hit::Pack(id, what) => {
                extra::press(id, what, &self.app);
                self.look_at_packs();
            }
            Hit::Notes(i) => self.view.notes.toggle(i),
            Hit::Guide => {
                self.show(View::guide(read_config()));
                return;
            }
            Hit::OpenTab(tab) => {
                let list = &self.view.cfg.panels;
                if !list.iter().any(|p| p == tab.config_name()) {
                    let list = toggle_panel(list, tab.config_name(), true);
                    self.write_all("", &[("panels", &toml_array(&list)), ("panels_version", &config::PANELS_VERSION.to_string())]);
                }
                self.app.send(AppEvent::OpenTab(tab));
            }
            Hit::Step(to) => {
                self.on_step(to);
                return;
            }
            Hit::Cal(h) => self.on_calendar(h),
            Hit::Apps(h) => self.on_apps(h),
            Hit::Tray(h) => {
                let (shown, hidden) = h.lists(&self.view.cfg.taskbar);
                self.write_all("taskbar", &[("tray_shown", &toml_array(&shown)), ("tray_hidden", &toml_array(&hidden))]);
            }
            Hit::Pc(h) => self.on_pc(h),
            Hit::Report(h) => {
                if let Some(page) = report::start(h, &self.view.details) {
                    shell_open(&page);
                }
                self.view.busy = report::busy();
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_PC, CHECK_MS, None);
                }
            }
        }
        self.redraw();
    }

    fn go_to_page(&mut self, i: usize) {
        self.view.look_for(None);
        self.view.lit = None;
        self.view.page = i;
        self.view.scroll = 0.0;
        self.view.apps_said = None;
        self.view.tray.clear();
        self.look_at_tray();
        self.look_at_pc();
        self.view.usage = None;
        self.look_at_usage();
        self.look_at_packs();
        if self.view.pages[i].rows.iter().any(|r| matches!(r.control, Control::AiAdd | Control::Calendars)) {
            apps::look_again();
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_APPS, CHECK_MS, None);
            }
        }
    }

    fn go_to(&mut self, place: Place) {
        match place {
            Place::Page(i) => self.go_to_page(i),
            Place::Row(i, row) => {
                self.go_to_page(i);
                self.view.light(row);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_LIT, LIT_FRAME_MS, None);
                }
            }
            Place::Guide(i) => crate::guides::open_at(find::guide()[i].number),
        }
    }

    fn on_asked_char(&mut self, c: char) {
        const CTRL_F: char = '\u{6}';
        if !self.view.asking {
            if c != CTRL_F && (c.is_control() || c == ' ') {
                return;
            }
            self.view.asking = true;
            let now = self.view.search.take().map(|t| t.text.as_str().to_string()).unwrap_or_default();
            self.view.search = Some(Typing::start(Entry::Search, &now));
        }
        if c == CTRL_F {
            if let Some(t) = self.view.search.as_mut() {
                t.text.select_all();
            }
            self.redraw();
            return;
        }
        let Some(t) = self.view.search.as_mut() else { return };
        match t.char(c) {
            Step::Nothing => return,
            Step::Changed => {}
            Step::Keep => {
                if let Some(place) = self.view.found.get(self.view.chosen).copied() {
                    self.go_to(place);
                }
                self.redraw();
                return;
            }
            Step::Leave => {
                self.view.look_for(None);
                self.redraw();
                return;
            }
            Step::Next => self.view.choose(if held(VK_SHIFT) { -1 } else { 1 }),
            step @ (Step::Copy | Step::Cut) => {
                let chosen = t.text.selected();
                if !chosen.is_empty() && clip::write(self.hwnd, clip::Payload::Text(chosen), false).is_ok() && step == Step::Cut {
                    t.text.backspace(false);
                }
            }
            Step::Paste => t.paste(&clip::read_text(self.hwnd).unwrap_or_default()),
        }
        self.view.look_again();
        self.redraw();
    }

    fn hide_picture(&mut self) {
        if self.view.picture.take().is_some() {
            crate::sensors::guests::drop_ticket();
        }
    }

    fn look_at_pc(&mut self) {
        if self.view.tells_of_pc() {
            self.view.details = report::details(&self.view.cfg, &self.view.seen);
            self.view.hear_guests();
            pc::look(&self.view.cfg.sensors.pc);
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_PC, CHECK_MS, None);
            }
        }
    }

    fn look_at_usage(&mut self) {
        let v = &mut self.view;
        let here = v.pages[v.page].rows.iter().any(|r| matches!(r.control, Control::Usage));
        unsafe {
            if !here {
                let _ = KillTimer(Some(self.hwnd), TIMER_USAGE);
                return;
            }
            SetTimer(Some(self.hwnd), TIMER_USAGE, USAGE_MS, None);
            if IsIconic(self.hwnd).as_bool() {
                return;
            }
        }
        if let Some(now) = crate::footprint::look() {
            let lately = v.usage.as_ref().and_then(|(before, _)| now.since(before));
            v.usage = Some((now, lately));
        }
    }

    fn look_at_packs(&mut self) {
        let v = &mut self.view;
        let here = v.pages[v.page].rows.iter().any(|r| matches!(r.control, Control::Pack(_)));
        unsafe {
            if !here {
                let _ = KillTimer(Some(self.hwnd), TIMER_PACKS);
                return;
            }
            v.packs = extra::look();
            let sight = !IsIconic(self.hwnd).as_bool();
            SetTimer(Some(self.hwnd), TIMER_PACKS, if sight && extra::busy(&v.packs) { PACKS_BUSY_MS } else { PACKS_MS }, None);
        }
    }

    fn on_pc_seen(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_PC);
        }
        let busy = report::busy();
        match report::done() {
            Some(report::Done::Open(file)) => shell_open(&file),
            Some(report::Done::Place(file)) => crate::search::shell::show_in_folder(&file),
            None => {}
        }
        if !self.view.tells_of_pc() {
            if busy {
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_PC, CHECK_MS, None);
                }
            }
            return;
        }
        let own = &self.view.cfg.sensors.pc;
        let news = pc::seen(own).filter(|now| *now != self.view.seen);
        pc::look(own);
        let mut over = self.view.copied.is_some_and(|at| at.elapsed() >= COPIED_FOR);
        if over {
            self.view.copied = None;
        }
        if let Some(picture) = &self.view.picture {
            over = true;
            if !picture.is_good() {
                self.view.picture = None;
            }
        }
        let changed = self.view.hear_guests() | over | news.is_some() | (std::mem::replace(&mut self.view.busy, busy) != busy);
        if let Some(now) = news {
            self.view.seen = now;
            self.view.details = report::details(&self.view.cfg, &self.view.seen);
        }
        unsafe {
            let soon = busy || self.view.picture.is_some() || self.view.seen.hwinfo.is_empty() || self.view.helps.contains(&Getting::Now) || matches!(self.view.setting, arrange::State::Now(_));
            SetTimer(Some(self.hwnd), TIMER_PC, if soon { CHECK_MS } else { LOOK_MS }, None);
            if changed && !IsIconic(self.hwnd).as_bool() {
                self.redraw();
            }
        }
    }

    fn on_pc(&mut self, h: PcHit) {
        match h {
            PcHit::Field(entry) => self.type_into(entry),
            PcHit::Move(of, up) => {
                let things = pc::moved(&self.view.seen.things, &of, up);
                self.write(pc::TABLE, "names", &pc::order_toml(&self.view.cfg.sensors.pc.names, &things));
                if self.view.unsaved.is_none() {
                    self.view.seen.things = things;
                    pc::look(&self.view.cfg.sensors.pc);
                }
            }
            PcHit::Hwinfo => shell_open(Helper::Hwinfo.page()),
            PcHit::GetHwinfo => self.get(Helper::Hwinfo),
            PcHit::StartHwinfo => {
                helpers::start_hwinfo();
            }
            PcHit::SetHwinfo => self.set_hwinfo(arrange::What::Set),
            PcHit::BackHwinfo => self.set_hwinfo(arrange::What::Back),
            PcHit::Guide => crate::guides::open(),
            PcHit::Forget(key) => {
                guests::forget(&key);
                self.view.hear_guests();
            }
        }
    }

    fn set_hwinfo(&mut self, what: arrange::What) {
        arrange::press(what);
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_PC, CHECK_MS, None);
        }
    }

    fn get(&mut self, which: Helper) {
        helpers::get(which, move |r| {
            if r.is_ok() && which == Helper::Hwinfo {
                arrange::press(arrange::What::Set);
            }
        });
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_PC, CHECK_MS, None);
        }
    }

    fn type_into(&mut self, entry: Entry) {
        let now = pc::text_of(&entry, &self.view.seen, &self.view.cfg.sensors.pc);
        self.view.show_field(&entry);
        self.view.typing = Some(Typing::start(entry, &now));
        self.half = None;
    }

    fn keep_typed(&mut self) -> bool {
        let Some(t) = self.view.typing.take() else { return false };
        let typed = t.text.as_str();
        if let Some((key, value)) = pc::change(&t.entry, typed, &self.view.seen, &self.view.cfg.sensors.pc) {
            self.write(pc::TABLE, key, &value);
            if self.view.unsaved.is_none() {
                pc::name_here(&mut self.view.seen, &t.entry, typed);
                pc::look(&self.view.cfg.sensors.pc);
            }
        }
        true
    }

    fn on_typed(&mut self, step: Step) {
        use crate::clipboard::watch;
        let Some(t) = self.view.typing.as_mut() else { return };
        match step {
            Step::Nothing => return,
            Step::Changed => {}
            Step::Keep => {
                self.keep_typed();
            }
            Step::Leave => self.view.typing = None,
            Step::Next => {
                let next = pc::beside(&t.entry, &self.view.seen, held(VK_SHIFT));
                self.keep_typed();
                if let Some(entry) = next {
                    self.type_into(entry);
                }
            }
            Step::Copy | Step::Cut => {
                let chosen = t.text.selected();
                if !chosen.is_empty() && watch::write(self.hwnd, watch::Payload::Text(chosen), false).is_ok() && step == Step::Cut {
                    t.text.backspace(false);
                }
            }
            Step::Paste => t.paste(&watch::read_text(self.hwnd).unwrap_or_default()),
        }
        self.redraw();
    }

    fn on_apps(&mut self, h: AppsHit) {
        let cfg = &self.view.cfg;
        let add = |w: &mut Self, new: config::AiApp| match apps::apps_after_adding(&w.view.cfg, new) {
            Some(list) => {
                w.write("ai", "apps", &crate::ai::apps_toml(&list));
                w.view.apps_said = None;
            }
            None => w.view.apps_said = Some(k!("It is in Search already.")),
        };
        match h {
            AppsHit::Show(id, show) => {
                if let Some(list) = apps::hidden_after(cfg, id, show) {
                    self.write("ai", "hidden", &toml_array(&list));
                }
            }
            AppsHit::Remove(i) => {
                let list: Vec<config::AiApp> = cfg.ai.apps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a.clone()).collect();
                self.write("ai", "apps", &crate::ai::apps_toml(&list));
            }
            AppsHit::Add(new) => add(self, new),
            AppsHit::Paste => {
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                match crate::ai::from_paste(&text) {
                    Some(new) => add(self, new),
                    None => self.view.apps_said = Some(k!("The clipboard has no link or program path.")),
                }
            }
            AppsHit::Player(id) => self.write("music", "player", &toml_string(&id)),
        }
    }

    fn on_calendar(&mut self, h: CalHit) {
        match h {
            CalHit::Provider(i) => self.view.provider = i,
            CalHit::Open(i) => shell_open(PROVIDERS[i.min(PROVIDERS.len() - 1)].page),
            CalHit::Program => {
                if let Some(id) = calendars::program(self.view.provider) {
                    crate::search::running::go_to(&id, PROVIDERS[self.view.provider].name);
                }
            }
            CalHit::Paste => {
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                feeds::add(&text);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_CHECK, CHECK_MS, None);
                }
            }
            CalHit::Remove(i) => feeds::remove(i),
        }
    }

    fn on_drag(&mut self, x: f32) {
        let Some((i, track, _)) = self.view.drag else { return };
        let Some((_, _, min, max, step)) = self.view.slider_of(i) else { return };
        let v = slider_value((x - track.x) / track.w, min, max, step);
        let was = self.view.drag.replace((i, track, v)).map(|d| d.2);
        if was != Some(v) {
            self.try_out(i, v);
        }
        self.redraw();
    }

    fn try_out(&self, i: usize, v: f32) {
        if let Some(("island", key, ..)) = self.view.slider_of(i)
            && let Some(island) = self.view.cfg.island.with(key, v)
        {
            self.app.send(AppEvent::TryIsland(Box::new(island), OF_THE_OPEN.contains(&key)));
        }
    }

    fn on_drag_end(&mut self) {
        let drag = self.view.drag.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        self.view.ptr = if touch::from_finger() { Pointer::default() } else { Pointer { down: false, ..self.view.ptr } };
        let Some((i, _, v)) = drag else { return };
        if let Some((t, k, _, _, step)) = self.view.slider_of(i) {
            self.write(t, k, &slider_toml(v, step));
        }
        self.redraw();
    }

    fn look_at_tray(&mut self) -> bool {
        let v = &mut self.view;
        if !v.pages[v.page].rows.iter().any(|r| matches!(r.control, Control::TrayIcons)) {
            return false;
        }
        let hwnd = self.hwnd.0 as isize;
        let named = move || unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_TRAY_NOW, WPARAM(0), LPARAM(0));
        };
        tray::look(&mut v.tray, &self.dev, self.scale, !self.light, named)
    }

    fn write(&mut self, table: &str, key: &str, value: &str) {
        self.write_all(table, &[(key, value)]);
    }

    fn retitle(&self) {
        unsafe {
            GUIDE.set(self.view.guide);
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(tr(if self.view.guide { k!("Welcome to Adareva") } else { k!("Adareva Settings") })));
        }
    }

    fn write_all(&mut self, table: &str, keys: &[(&str, &str)]) {
        match super::edit::save_keys(table, keys) {
            Ok(c) => {
                if crate::i18n::apply(&c.general.language) {
                    self.retitle();
                }
                self.view.take(c);
                self.view.unsaved = None;
            }
            Err(e) => {
                log::debug(&format!("settings: {e}"));
                self.view.unsaved = Some(why_unsaved(&e));
            }
        }
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0.into()) < 0 }
}

impl View {
    fn new(cfg: Config) -> View {
        View {
            pages: told(pages(), &cfg),
            page: 0,
            guide: false,
            cfg,
            scroll: 0.0,
            drag: None,
            provider: 0,
            apps_said: None,
            unsaved: None,
            ptr: Pointer::default(),
            size: (0.0, 0.0),
            flip: None,
            motion: RefCell::new(Motion::going()),
            tray: Vec::new(),
            usage: None,
            packs: Vec::new(),
            notes: Notes::new(),
            seen: Overview::default(),
            code: None,
            devices: Vec::new(),
            copied: None,
            helps: Default::default(),
            setting: arrange::State::No,
            picture: None,
            shut: false,
            typing: None,
            search: None,
            asking: false,
            found: Vec::new(),
            chosen: 0,
            lit: None,
            details: Vec::new(),
            busy: false,
            long: RefCell::default(),
        }
    }

    fn guide(cfg: Config) -> View {
        View { pages: told(guide::pages(), &cfg), guide: true, ..View::new(cfg) }
    }

    fn take(&mut self, cfg: Config) {
        if self.drag.is_none() {
            self.pages = told(if self.guide { guide::pages() } else { pages() }, &cfg);
        }
        self.cfg = cfg;
        self.look_again();
        self.clamp_scroll();
    }

    fn can_search(&self) -> bool {
        !self.guide && self.typing.is_none() && self.picture.is_none()
    }

    fn look_for(&mut self, t: Option<Typing>) {
        self.asking &= t.is_some();
        self.search = t;
        self.found.clear();
        self.look_again();
    }

    fn asked(&self) -> Option<&str> {
        self.search.as_ref().map(|t| t.text.as_str().trim()).filter(|t| !t.is_empty())
    }

    fn look_again(&mut self) {
        let found = self.asked().map(|q| {
            let mut all = find::settings(&self.pages, q);
            all.extend(find::in_guide(q));
            all
        });
        if let Some(found) = found
            && found != self.found
        {
            (self.found, self.chosen, self.scroll) = (found, 0, 0.0);
        }
    }

    fn choose(&mut self, by: i32) {
        let last = self.found.len().saturating_sub(1) as i32;
        self.chosen = (self.chosen as i32 + by).clamp(0, last) as usize;
        if let Some((y, _)) = self.found_tops().get(self.chosen).copied() {
            let room = self.page_h() - FOUND_H - FIELD_ROOM;
            self.scroll = self.scroll.min(y).max(y - room.max(0.0));
        }
    }

    fn found_tops(&self) -> Vec<(f32, bool)> {
        let mut y = 0.0;
        let mut before = false;
        self.found
            .iter()
            .map(|p| {
                let guide = matches!(p, Place::Guide(_));
                let head = guide && !std::mem::replace(&mut before, guide);
                if head {
                    y += FOUND_HEAD_H;
                }
                let top = y;
                y += FOUND_H;
                (top, head)
            })
            .collect()
    }

    fn found_height(&self) -> f32 {
        self.found_tops().last().map_or(NOTHING_H, |(y, _)| y + FOUND_H)
    }

    fn light(&mut self, i: usize) {
        let Some(label) = self.pages[self.page].rows.get(i).map(|r| r.label) else { return };
        self.show_row(i);
        self.lit = Some((label, Instant::now(), self.scroll));
    }

    fn keep_lit(&mut self) -> bool {
        let Some((label, since, scroll)) = self.lit else { return false };
        if since.elapsed() >= Duration::from_millis(LIT_MS + LIT_FADE_MS) {
            self.lit = None;
            return false;
        }
        if (self.scroll - scroll).abs() < 0.5
            && let Some(i) = self.pages[self.page].rows.iter().position(|r| r.label == label)
        {
            self.show_row(i);
            self.lit = Some((label, since, self.scroll));
        }
        true
    }

    fn show_row(&mut self, i: usize) {
        let page = &self.pages[self.page];
        let (tops, _) = stack(&self.row_heights(), &cards(&page.rows));
        self.scroll = Self::preview_room(page) + tops[i] - self.page_h() / 3.0;
        self.clamp_scroll();
    }

    fn page_h(&self) -> f32 {
        self.size.1 - TOP - if self.guide { guide::BAR_H } else { 0.0 }
    }

    fn tells_of_pc(&self) -> bool {
        self.pages[self.page].rows.iter().any(|r| matches!(r.control, Control::PcFound | Control::Report))
    }

    fn hear_guests(&mut self) -> bool {
        let now = (guests::code(), guests::devices());
        let helps = [Helper::Hwinfo, Helper::Adb].map(helpers::state);
        let (shut, setting) = (crate::setup::wall::shut(), arrange::state());
        let new = (&self.code, &self.devices, &self.helps, self.shut, self.setting) != (&now.0, &now.1, &helps, shut, setting);
        (self.code, self.devices) = now;
        (self.helps, self.shut, self.setting) = (helps, shut, setting);
        new
    }

    fn show_field(&mut self, entry: &Entry) {
        let rows = &self.pages[self.page].rows;
        let Some(i) = rows.iter().position(|r| match entry {
            Entry::Name(_) => matches!(r.control, Control::PcNames),
            Entry::Number(_) => matches!(r.control, Control::PcNumbers),
            Entry::Search => false,
        }) else {
            return;
        };
        let (tops, _) = stack(&self.row_heights(), &cards(rows));
        let top = tops[i] + self.taller(&rows[i]) + pc::field_top(entry, &self.seen, self.content_w());
        let room = self.page_h() - pc::FIELD_H - 2.0 * FIELD_ROOM;
        self.scroll = self.scroll.min(top - FIELD_ROOM).max(top - FIELD_ROOM - room.max(0.0));
        self.clamp_scroll();
    }

    fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        if crate::i18n::rtl() {
            p.mirror(w);
        }
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, if widgets::is_light() { SOLID_LIGHT } else { SOLID });
        }
        self.draw_sidebar(p, hits);
        self.draw_page(p, RectF { x: SIDEBAR_W, y: 0.0, w: w - SIDEBAR_W, h: TOP + self.page_h() }, hits);
        if self.guide {
            let bar = RectF { x: SIDEBAR_W, y: h - guide::BAR_H, w: w - SIDEBAR_W, h: guide::BAR_H };
            let steps = guide::draw_bar(p, &self.ptr, bar, self.page, self.pages.len());
            hits.extend(steps.into_iter().map(|(r, to)| (r, Hit::Step(to))));
        }
        if let Some(picture) = &self.picture {
            hits.clear();
            picture.draw(p, &self.ptr, self.size);
            hits.push((RectF { x: 0.0, y: 0.0, w, h }, Hit::HidePicture));
        }
    }

    fn sidebar(&self) -> (Option<RectF>, f32) {
        let field = |y| Some(RectF { x: NAV_X + 4.0, y, w: SIDEBAR_W - 2.0 * NAV_X - 8.0, h: SEARCH_H });
        match (self.guide, self.size.1 < LOW) {
            (true, _) => (None, NAV_TOP),
            (_, true) => (field(12.0), NAV_UNDER_SEARCH_LOW),
            _ => (field(66.0), NAV_UNDER_SEARCH),
        }
    }

    fn draw_sidebar(&self, p: &mut Painter, hits: &mut Vec<(RectF, Hit)>) {
        let (field, top) = self.sidebar();
        if field.is_none_or(|f| f.y > SEARCH_H) {
            draw_brand(p, tr(if self.guide { k!("First steps") } else { k!("Settings") }));
        }
        if let Some(r) = field {
            hits.push((r, Hit::Search));
            let text = self.search.as_ref().map_or("", |t| t.text.as_str());
            let inner = RectF { x: r.x + 32.0, w: r.w - 32.0 - if text.is_empty() { 8.0 } else { 30.0 }, ..r };
            pc::draw_field_in(p, &self.ptr, r, inner, text, tr("Find a setting"), self.search.as_ref().filter(|_| self.asking));
            p.icon('\u{E721}', RectF { x: r.x + 10.0, w: 14.0, ..r }, 13.0, faint(0xA8));
            if !text.is_empty() {
                let x = RectF { x: r.x + r.w - 28.0, w: 26.0, ..r };
                widgets::cross(p, &self.ptr, x, 9.0);
                hits.push((x, Hit::NoSearch));
            }
        }
        let step = nav_step(self.size.1, top, self.pages.len());
        for (i, page) in self.pages.iter().enumerate() {
            let r = RectF { x: NAV_X, y: top + i as f32 * step, w: SIDEBAR_W - 2.0 * NAV_X, h: step - NAV_GAP };
            self.draw_nav(p, r, page, i == self.page && self.asked().is_none());
            hits.push((r, Hit::Nav(i)));
        }
    }

    fn draw_nav(&self, p: &mut Painter, r: RectF, page: &Page, on: bool) {
        nav_item(p, r, self.ptr.look(r), on, page.colour, page.glyph, tr(page.title), 0.0);
    }

    fn row_height(&self, r: &Row) -> f32 {
        self.taller(r) + match r.control {
            Control::TrayIcons => tray::height(&self.tray, self.content_w()),
            Control::PcFound => pc::found_height(&self.seen),
            Control::PcNames => pc::names_height(&self.seen),
            Control::PcNumbers => pc::numbers_height(self.content_w()),
            Control::Guests => pc::devices_height(&self.devices),
            Control::Report => report::height(&self.details),
            Control::Notes => self.notes.height(),
            _ => row_height(r, self.content_w(), &self.cfg),
        }
    }

    fn lines_of(&self, r: &Row) -> (u32, u32) {
        self.long.borrow().rows.get(r.label).copied().unwrap_or((1, 1))
    }

    fn taller(&self, r: &Row) -> f32 {
        let (name, words) = self.lines_of(r);
        (name - 1) as f32 * NAME_LINE + (words - 1) as f32 * DESC_LINE
    }

    fn measure(&self, p: &Painter) {
        let mut long = self.long.borrow_mut();
        let rows = &self.pages[self.page].rows;
        if rows.iter().any(|r| matches!(r.control, Control::Notes)) {
            self.notes.measure(p, self.content_w());
        }
        let which = rows.iter().fold(rows.len(), |k, r| k.rotate_left(7) ^ r.label.as_ptr() as usize);
        let of = (which, self.content_w().to_bits(), crate::i18n::current().code());
        if long.of == of {
            return;
        }
        long.of = of;
        long.rows.clear();
        for row in rows {
            let w = self.words_w(p, row);
            let lines = |s: &'static str, st: &TextStyle, most: u32| if s.is_empty() { 1 } else { p.lines(tr(s), w, st).map_or(1, |l| line_count(&l)).min(most) };
            let both = (lines(row.label, &NAME, 2), lines(row.desc, &DESC, if matches!(row.control, Control::Pack(_)) { MOST_PACK_LINES } else { MOST_LINES }));
            if both != (1, 1) {
                long.rows.insert(row.label, both);
            }
        }
    }

    fn words_w(&self, p: &Painter, row: &Row) -> f32 {
        let room = self.control_w(p, row);
        self.content_w() - 2.0 * INSET - if room > 0.0 { room + 16.0 } else { 0.0 }
    }

    fn content_w(&self) -> f32 {
        (self.size.0 - SIDEBAR_W - 2.0 * PAD).min(CONTENT_MAX_W)
    }

    fn preview_room(page: &Page) -> f32 {
        if page.rows.iter().any(|r| matches!(r.control, Control::Themes)) { PREVIEW_H + CARD_GAP } else { 0.0 }
    }

    fn moves(&self) -> bool {
        self.asked().is_none() && self.pages[self.page].rows.iter().any(|r| matches!(r.control, Control::MusicLines)) && crate::ui::hover::animations_on()
    }

    fn moment(&self) -> Moment {
        if !self.moves() {
            return Moment::sample();
        }
        let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        self.motion.borrow_mut().step(now, true, Sound::made_up(now))
    }

    fn row_heights(&self) -> Vec<f32> {
        self.pages[self.page].rows.iter().map(|r| self.row_height(r)).collect()
    }

    fn clamp_scroll(&mut self) {
        let view_h = self.page_h();
        let page = &self.pages[self.page];
        let total = if self.asked().is_some() { self.found_height() } else { Self::preview_room(page) + stack(&self.row_heights(), &cards(&page.rows)).1 };
        self.scroll = self.scroll.clamp(0.0, (total - view_h + BOTTOM_ROOM).max(0.0));
    }

    fn draw_found(&self, p: &mut Painter, area: RectF, asked: &str, hits: &mut Vec<(RectF, Hit)>) {
        let (x, w) = (area.x + PAD, self.content_w());
        draw_title(p, tr("Search"), &trf("For “{}”", &[&asked]), None, x, w);
        let view = RectF { x: area.x, y: TOP, w: area.w, h: area.h - TOP };
        if self.scroll > 0.0 {
            widgets::hairline(p, area.x, TOP - 1.0, area.w);
        }
        p.push_clip(view);
        let top = TOP - self.scroll;
        let sub = TextStyle { color: faint(0xA8), ..DESC };
        if self.found.is_empty() {
            let r = RectF { x, y: top, w, h: NOTHING_H };
            widgets::card(p, r);
            p.text(tr("Nothing found"), RectF { x: x + INSET, y: top + 14.0, w: w - 2.0 * INSET, h: 20.0 }, &TextStyle { color: ink(), ..NAME });
            p.text(tr("Try another word. The user guide shows how everything is done."), RectF { x: x + INSET, y: top + 35.0, w: w - 2.0 * INSET, h: 18.0 }, &sub);
            draw_buttons(p, &self.ptr, x + INSET, top + 64.0, [(tr("User guide"), Hit::Book)], hits);
        }
        for (i, (place, (y, head))) in self.found.iter().zip(self.found_tops()).enumerate() {
            if head {
                let st = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
                p.text(tr("In the user guide"), RectF { x: x + 2.0, y: top + y - FOUND_HEAD_H + 14.0, w, h: 20.0 }, &st);
            }
            let r = RectF { x, y: top + y, w, h: FOUND_H - ROW_GAP };
            let (glyph, colour, name, about) = match *place {
                Place::Page(i) => (self.pages[i].glyph, self.pages[i].colour, tr(self.pages[i].title), tr(self.pages[i].subtitle).to_string()),
                Place::Row(i, j) => {
                    let (page, row) = (&self.pages[i], &self.pages[i].rows[j]);
                    let desc = tr(row.desc);
                    let dot = if desc.is_empty() { "" } else { "  ·  " };
                    (page.glyph, page.colour, tr(row.label), format!("{}{dot}{desc}", tr(page.title)))
                }
                Place::Guide(i) => ('\u{E897}', GUIDE_COLOUR, find::guide()[i].title, trf("Page {}", &[&find::guide()[i].number])),
            };
            widgets::card(p, r);
            widgets::card_lit(p, r, self.ptr.look(r));
            if i == self.chosen && self.asking {
                p.round_rect_stroke(r, R_CARD, 1.5, p.theme.accent);
            }
            p.icon(glyph, RectF { x: r.x + INSET, w: 18.0, ..r }, 18.0, colour);
            let words = RectF { x: r.x + 52.0, w: r.w - 52.0 - 40.0, ..r };
            p.text(name, RectF { y: r.y + 9.0, h: 20.0, ..words }, &TextStyle { color: ink(), ..NAME });
            p.text(&about, RectF { y: r.y + 29.0, h: 18.0, ..words }, &sub);
            p.icon('\u{E76C}', RectF { x: r.x + r.w - 32.0, w: 14.0, ..r }, 10.0, faint(0x90));
            hits.push((r, Hit::Found(*place)));
        }
        p.pop_clip();
        hits.retain(|(r, h)| h.is_of_sidebar() || (r.y + r.h > view.y && r.y < view.y + view.h));
    }

    fn lit(&self, row: &Row) -> f32 {
        let Some((_, since, _)) = self.lit.filter(|l| l.0 == row.label) else { return 0.0 };
        let past = (since.elapsed().as_millis() as u64).saturating_sub(LIT_MS);
        1.0 - (past as f32 / LIT_FADE_MS as f32).min(1.0)
    }

    fn draw_page(&self, p: &mut Painter, area: RectF, hits: &mut Vec<(RectF, Hit)>) {
        if let Some(asked) = self.asked() {
            return self.draw_found(p, area, asked, hits);
        }
        self.measure(p);
        let page = &self.pages[self.page];
        let (x, w) = (area.x + PAD, self.content_w());
        draw_head(p, page, self.unsaved.as_deref(), x, w);
        let view = RectF { x: area.x, y: TOP, w: area.w, h: area.h - TOP };
        if self.scroll > 0.0 {
            widgets::hairline(p, area.x, TOP - 1.0, area.w);
        }
        p.push_clip(view);
        let mut y = TOP - self.scroll;
        if Self::preview_room(page) > 0.0 {
            self.draw_preview(p, RectF { x, y, w, h: PREVIEW_H });
            y += Self::preview_room(page);
        }
        let heights = self.row_heights();
        let groups = cards(&page.rows);
        let (ys, _) = stack(&heights, &groups);
        let shows = |r: RectF| r.y + r.h > view.y && r.y < view.y + view.h;
        for g in groups {
            let last = g.end - 1;
            for i in g.clone() {
                let r = RectF { x, y: y + ys[i], w, h: heights[i] };
                if !shows(r) {
                    continue;
                }
                let c = row_card(r, i == g.start, i == last);
                widgets::card(p, c);
                if page.rows[i].control.flips() {
                    widgets::card_lit(p, c, self.ptr.look(r));
                }
                let lit = self.lit(&page.rows[i]);
                if lit > 0.0 {
                    let a = p.theme.accent;
                    p.round_rect(c, R_CARD, Rgba(a.0, a.1, a.2, (0x30 as f32 * lit) as u8));
                    p.round_rect_stroke(c, R_CARD, 2.0, Rgba(a.0, a.1, a.2, (0xFF as f32 * lit) as u8));
                }
                self.draw_row(p, r, i, &page.rows[i], hits);
            }
        }
        p.pop_clip();
        hits.retain(|(r, h)| h.is_of_sidebar() || shows(*r));
    }

    fn draw_preview(&self, p: &mut Painter, r: RectF) {
        widgets::card(p, r);
        let theme = self.cfg.active_theme();
        let isl = &self.cfg.island;
        let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xC0));
        let cw = isl.collapsed_w.min(r.w / 2.0 - 40.0);
        let closed = RectF { x: r.x + r.w * 0.25 - cw / 2.0, y: r.y + r.h / 2.0 - isl.collapsed_h / 2.0, w: cw, h: isl.collapsed_h };
        p.round_rect(closed, isl.radius_collapsed.min(closed.h / 2.0), fill);
        p.circle(closed.x + closed.w - 18.0, closed.y + closed.h / 2.0, 3.5, theme.accent);
        let k = (r.h - 24.0) / isl.expanded_h;
        let open = RectF { w: isl.expanded_w * k, h: isl.expanded_h * k, x: r.x + r.w * 0.72 - isl.expanded_w * k / 2.0, y: r.y + 12.0 };
        p.round_rect(open, isl.radius_expanded * k, fill);
        let st = TextStyle { size: 11.0, align: Align::Center, ..TextStyle::default() };
        p.text(&format!("{} · {} · {}", tr("Music"), tr("Tasks"), tr("Clipboard")), RectF { y: open.y + 8.0, h: 16.0, ..open }, &TextStyle { color: theme.text, ..st });
        p.progress(RectF { x: open.x + 16.0, y: open.y + open.h - 22.0, w: open.w - 32.0, h: 4.0 }, 0.4, theme.accent);
    }

    fn control_w(&self, p: &Painter, row: &Row) -> f32 {
        match &row.control {
            Control::Toggle { .. } | Control::Panel(_) => {
                let st = TextStyle { size: 14.0, ..TextStyle::default() };
                let words = p.text_width(tr("On"), &st).max(p.text_width(tr("Off"), &st)).ceil();
                widgets::SWITCH_W + widgets::SWITCH_WORDS_GAP + words
            }
            Control::Choice { options, .. } => widgets::segments_width(p, &labels(options)),
            Control::Slider { .. } => SLIDER_W + VALUE_W,
            Control::Pack(_) => extra::control_w(p),
            _ => 0.0,
        }
    }

    fn slid(&self, table: &str, key: &str, on: bool) -> f32 {
        let settled = if on { 1.0 } else { 0.0 };
        match self.flip {
            Some((t, k, to, at)) if t == table && k == key && to == on => {
                let s = widgets::slide(at.elapsed().as_millis() as u64);
                if on { s } else { 1.0 - s }
            }
            _ => settled,
        }
    }

    fn draw_row(&self, p: &mut Painter, r: RectF, i: usize, row: &Row, hits: &mut Vec<(RectF, Hit)>) {
        let look = if row.control.flips() { self.ptr.look(r) } else { Look::Idle };
        self.draw_label(p, r, row);
        let cy = r.y + r.h / 2.0;
        let taller = if row.control.is_block() { self.taller(row) } else { 0.0 };
        let r = RectF { y: r.y + taller, h: r.h - taller, ..r };
        let right = r.x + r.w - INSET;
        match &row.control {
            Control::Toggle { table, key, get } => {
                let on = get(&self.cfg);
                widgets::switch_at(p, right, cy, self.slid(table, key, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                hits.push((r, Hit::Toggle(table, key, !on)));
            }
            Control::Panel(name) => {
                let on = self.cfg.panels.iter().any(|p| p == name);
                widgets::switch_at(p, right, cy, self.slid("panels", name, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                hits.push((r, Hit::Panel(name, !on)));
            }
            Control::Choice { table, key, options, get } => {
                let names = labels(options);
                let cur = get(&self.cfg);
                let chosen = options.iter().position(|(v, _)| *v == cur);
                let x = right - widgets::segments_width(p, &names);
                let segs = widgets::segments(p, &self.ptr, x, cy, &names, chosen);
                hits.extend(segs.into_iter().zip(options.iter()).map(|(s, (v, _))| (s, Hit::Choice(table, key, v))));
            }
            Control::Slider { .. } => self.draw_slider(p, right, cy, i, row, hits),
            Control::Themes => self.draw_themes(p, r, hits),
            Control::MusicLines => {
                let cards = lines::draw(p, &self.ptr, r, self.cfg.music.line, &self.moment());
                hits.extend(cards.into_iter().map(|(r, l)| (r, Hit::Choice("music", "line", l.id()))));
            }
            Control::Muted => {
                let hint = tr("None. Use the bell-off button on a notification to mute its app.");
                self.draw_chips(p, r, &self.cfg.notifications.muted_apps, hint, Hit::Unmute, hits);
            }
            Control::Skipped => {
                let hint = tr("None. Use the button on a clipboard item to skip its app.");
                self.draw_chips(p, r, &self.cfg.clipboard.skip_apps, hint, Hit::Unskip, hits);
            }
            Control::DataFolder => draw_data(p, &self.ptr, r, hits),
            Control::Backup => draw_backup(p, &self.ptr, r, &backup::state(), hits),
            Control::SensorScreen => draw_sensors(p, &self.ptr, r, &self.cfg.sensors, self.code.as_ref(), self.copied.is_some(), hits),
            Control::Usage => draw_usage(p, r, &self.usage),
            Control::Version => draw_version(p, &self.ptr, r, &crate::update::status(), hits),
            Control::Language => self.draw_languages(p, r, hits),
            Control::Calendars => {
                let mut cal = Vec::new();
                calendars::draw(p, &self.ptr, r, self.provider, &mut cal);
                hits.extend(cal.into_iter().map(|(r, h)| (r, Hit::Cal(h))));
            }
            Control::TrayIcons => {
                let mut got = Vec::new();
                tray::draw(p, &self.ptr, r, &self.tray, &self.cfg.taskbar, &mut got);
                hits.extend(got.into_iter().map(|(r, h)| (r, Hit::Tray(h))));
            }
            Control::AiAssistants | Control::AiAdd | Control::Player => {
                let mut got = Vec::new();
                match row.control {
                    Control::AiAssistants => apps::draw_assistants(p, &self.ptr, r, &self.cfg, &mut got),
                    Control::AiAdd => apps::draw_add(p, &self.ptr, r, &self.cfg, self.apps_said.map(tr), &mut got),
                    _ => apps::draw_player(p, &self.ptr, r, &self.cfg, &mut got),
                }
                hits.extend(got.into_iter().map(|(r, h)| (r, Hit::Apps(h))));
            }
            Control::PcFound | Control::PcNames | Control::PcNumbers | Control::Guests => {
                let (mut got, typing) = (Vec::new(), self.typing.as_ref());
                match row.control {
                    Control::PcFound => pc::draw_found(p, &self.ptr, r, &self.seen, &mut got),
                    Control::PcNames => pc::draw_names(p, &self.ptr, r, &self.seen, typing, &mut got),
                    Control::Guests => pc::draw_devices(p, &self.ptr, r, &self.devices, &mut got),
                    _ => pc::draw_numbers(p, &self.ptr, r, &self.seen, &self.cfg.sensors.pc, typing, &mut got),
                }
                hits.extend(got.into_iter().map(|(r, h)| (r, Hit::Pc(h))));
            }
            Control::Tip => {}
            Control::Pack(id) => {
                let Some((at, pack)) = packs::ALL.iter().enumerate().find(|(_, p)| p.id == *id) else { return };
                let mut got = Vec::new();
                let trouble = if widgets::is_light() { TROUBLE_LIGHT } else { TROUBLE };
                let name_w = p.text_width(pack.name, &NAME).ceil();
                extra::draw(p, &self.ptr, r, pack, self.packs.get(at), name_w, trouble, &mut got);
                hits.extend(got.into_iter().map(|(r, what)| (r, Hit::Pack(id, what))));
            }
            Control::Notes => {
                let mut got = Vec::new();
                self.notes.draw(p, &self.ptr, r, &mut got);
                hits.extend(got.into_iter().map(|(r, i)| (r, Hit::Notes(i))));
            }
            Control::Windows(page) => {
                let b = widgets::button_at(p, &self.ptr, right, cy, tr("Open"));
                hits.push((b, Hit::Windows(page)));
            }
            Control::Guide => {
                let b = widgets::button_at(p, &self.ptr, right, cy, tr("Open"));
                hits.push((b, Hit::Guide));
            }
            Control::Book => {
                let b = widgets::button_at(p, &self.ptr, right, cy, tr("Open"));
                hits.push((b, Hit::Book));
            }
            Control::OpenTab(tab) => {
                let b = widgets::button_at(p, &self.ptr, right, cy, tr("Open"));
                hits.push((b, Hit::OpenTab(*tab)));
            }
            Control::Report => {
                let mut got = Vec::new();
                report::draw(p, &self.ptr, r, &self.details, &mut got);
                hits.extend(got.into_iter().map(|(r, h)| (r, Hit::Report(h))));
            }
        }
    }

    fn draw_label(&self, p: &mut Painter, r: RectF, row: &Row) {
        let w = self.words_w(p, row);
        let has_desc = !row.desc.is_empty();
        let (name, words) = self.lines_of(row);
        let name_h = 20.0 + (name - 1) as f32 * NAME_LINE;
        let top = if row.control.is_block() || has_desc { r.y + 12.0 } else { r.y + (r.h - name_h) / 2.0 };
        let mut write = |s: &str, n: u32, (y, h): (f32, f32), st: &TextStyle| match p.lines(s, w, st).filter(|_| n > 1) {
            Some(l) => p.draw_lines(&l, r.x + INSET, y + 1.0, st.color),
            None => p.text(s, RectF { x: r.x + INSET, y, w, h }, st),
        };
        write(tr(row.label), name, (top, 20.0), &TextStyle { color: ink(), ..NAME });
        if has_desc {
            write(tr(row.desc), words, (top + 1.0 + name_h, 18.0), &TextStyle { color: faint(0xA8), ..DESC });
        }
    }

    fn draw_slider(&self, p: &mut Painter, right: f32, cy: f32, i: usize, row: &Row, hits: &mut Vec<(RectF, Hit)>) {
        let Control::Slider { min, max, step, unit, get, .. } = &row.control else { return };
        let dragged = matches!(self.drag, Some((di, _, _)) if di == i);
        let v = match self.drag {
            Some((di, _, dv)) if di == i => dv,
            _ => get(&self.cfg),
        };
        let track = RectF { x: right - SLIDER_W, y: cy - 10.0, w: SLIDER_W, h: 20.0 };
        let hit = RectF { x: track.x - 10.0, y: cy - 14.0, w: track.w + 20.0, h: 28.0 };
        let look = if dragged { Look::Pressed } else { self.ptr.look(hit) };
        widgets::slider(p, track, (v - min) / (max - min), look);
        let st = TextStyle { size: 12.0, color: faint(0xC8), align: Align::Right, mono: true, ..TextStyle::default() };
        p.text(&format!("{}{unit}", slider_toml(v, *step)), RectF { x: track.x - VALUE_W, y: cy - 9.0, w: VALUE_W - 16.0, h: 18.0 }, &st);
        hits.push((hit, Hit::Slider(i, track)));
    }

    fn draw_themes(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = themes_in_row(r.w);
        for (i, name) in self.cfg.theme_names().into_iter().enumerate() {
            let Some(t) = self.cfg.themes.get(name) else { continue };
            let x = r.x + INSET + (i % in_row) as f32 * (SWATCH_W + SWATCH_GAP);
            let card = RectF { x, y: r.y + 60.0 + (i / in_row) as f32 * SWATCH_STEP, w: SWATCH_W, h: 62.0 };
            let look = self.ptr.look(card);
            let ring = RectF { x: card.x - 3.5, y: card.y - 3.5, w: card.w + 7.0, h: card.h + 7.0 };
            if *name == self.cfg.theme {
                p.round_rect_stroke(ring, R_CARD + 2.0, 2.0, p.theme.accent);
            } else if look != Look::Idle {
                p.round_rect_stroke(ring, R_CARD + 2.0, 1.5, lit(0x40, look));
            }
            let fill = Rgba(t.tint.0, t.tint.1, t.tint.2, if widgets::is_light() { 0xFF } else { t.tint.3.max(0xD0) });
            p.round_rect(card, R_CARD - 1.0, fill);
            p.sheen(card, R_CARD - 1.0, widgets::WHITE, 0x14);
            p.round_rect_stroke(card, R_CARD - 1.0, 1.0, faint(0x18));
            p.round_rect(RectF { x: card.x + 14.0, y: card.y + 14.0, w: 44.0, h: 10.0 }, 5.0, Rgba(t.text.0, t.text.1, t.text.2, 0xE0));
            p.circle(card.x + card.w - 18.0, card.y + 19.0, 5.0, t.accent);
            let st = TextStyle { size: 12.0, weight: 600, color: t.text, ..TextStyle::default() };
            p.text(&theme_name(name), RectF { x: card.x + 14.0, y: card.y + 34.0, w: card.w - 20.0, h: 18.0 }, &st);
            if look == Look::Pressed {
                p.round_rect(card, R_CARD - 1.0, Rgba(0, 0, 0, 0x30));
            }
            hits.push((card, Hit::Theme(name.to_string())));
        }
    }

    fn draw_languages(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = languages_in_row(r.w);
        let w = (r.w - 2.0 * INSET - (in_row - 1) as f32 * LANG_GAP) / in_row as f32;
        let chosen = chosen_language(&self.cfg.general.language);
        for (i, (code, name)) in languages().into_iter().enumerate() {
            let x = r.x + INSET + (i % in_row) as f32 * (w + LANG_GAP);
            let chip = RectF { x, y: r.y + LANG_TOP + (i / in_row) as f32 * LANG_STEP, w, h: LANG_H };
            let system = code == crate::i18n::SYSTEM;
            let sub = system.then(|| crate::i18n::windows_lang().native_name());
            widgets::chip(p, &self.ptr, chip, if system { tr(name) } else { name }, sub, code == chosen);
            hits.push((chip, Hit::Language(code)));
        }
    }

    fn draw_chips(&self, p: &mut Painter, r: RectF, list: &[String], hint: &str, off: fn(String) -> Hit, hits: &mut Vec<(RectF, Hit)>) {
        let y = r.y + 58.0;
        if list.is_empty() {
            let st = TextStyle { size: 12.0, color: faint(0x80), ..TextStyle::default() };
            p.text(hint, RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 20.0 }, &st);
            return;
        }
        let st = TextStyle { size: 12.0, color: ink(), ..TextStyle::default() };
        let mut x = r.x + INSET;
        for app in list {
            let w = p.text_width(app, &st).ceil() + 40.0;
            let chip = RectF { x, y, w, h: 28.0 };
            p.round_rect(chip, R_CONTROL, faint(0x14));
            p.round_rect_stroke(chip, R_CONTROL, 1.0, faint(0x14));
            p.text(app, RectF { x: chip.x + 12.0, w: chip.w - 34.0, ..chip }, &st);
            let x_btn = RectF { x: chip.x + chip.w - 26.0, w: 24.0, ..chip };
            widgets::cross(p, &self.ptr, x_btn, 9.0);
            hits.push((x_btn, off(app.clone())));
            x += w + 8.0;
        }
    }

    fn slider_of(&self, i: usize) -> Option<(&'static str, &'static str, f32, f32, f32)> {
        match self.pages[self.page].rows.get(i)?.control {
            Control::Slider { table, key, min, max, step, .. } => Some((table, key, min, max, step)),
            _ => None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn nav_item(p: &mut Painter, r: RectF, look: Look, on: bool, colour: Rgba, glyph: char, name: &str, beside: f32) {
    let fill = match (on, look) {
        (true, Look::Pressed) | (false, Look::Hover) => 0x0A,
        (true, _) => 0x0F,
        (false, Look::Pressed) => 0x06,
        (false, Look::Idle) => 0x00,
    };
    if fill > 0 {
        p.round_rect(r, R_CONTROL, faint(fill));
    }
    if on {
        let bar = RectF { x: r.x, y: r.y + (r.h - NAV_BAR_H) / 2.0, w: NAV_BAR_W, h: NAV_BAR_H };
        p.round_rect(bar, NAV_BAR_W / 2.0, p.theme.accent);
    }
    p.icon(glyph, RectF { x: r.x + 14.0, w: NAV_ICON, ..r }, NAV_ICON, colour);
    let st = TextStyle { size: 14.0, color: ink(), ..TextStyle::default() };
    p.text(name, RectF { x: r.x + 44.0, w: r.w - 50.0 - beside, ..r }, &st);
}

pub fn draw_brand(p: &mut Painter, what: &str) {
    let accent = p.theme.accent;
    p.round_rect(RectF { x: 20.0, y: 32.0, w: 26.0, h: 10.0 }, 5.0, Rgba(0, 0, 0, 0xFF));
    p.circle(41.0, 37.0, 2.0, accent);
    let title = TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() };
    p.text("Adareva", RectF { x: 56.0, y: 22.0, w: 160.0, h: 20.0 }, &title);
    let sub = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    p.text(what, RectF { x: 56.0, y: 41.0, w: 160.0, h: 16.0 }, &sub);
}

fn why_unsaved(e: &SaveError) -> String {
    match e {
        SaveError::Disk(_) => trf("Not saved. Adareva can't write to its folder: {}", &[&config::data_dir().display()]),
        SaveError::Refused(_) => tr("Not saved. There is a mistake in config.toml.").into(),
    }
}

fn draw_head(p: &mut Painter, page: &Page, trouble: Option<&str>, x: f32, w: f32) {
    draw_title(p, tr(page.title), tr(page.subtitle), trouble, x, w);
}

fn draw_title(p: &mut Painter, name: &str, about: &str, trouble: Option<&str>, x: f32, w: f32) {
    let title = TextStyle { size: 28.0, weight: 600, color: ink(), ..TextStyle::default() };
    p.text(name, RectF { x, y: TITLE_Y, w, h: 38.0 }, &title);
    let sub = TextStyle { size: 13.0, color: match trouble {
        Some(_) if widgets::is_light() => TROUBLE_LIGHT,
        Some(_) => TROUBLE,
        None => faint(0xA8),
    }, ..TextStyle::default() };
    p.text(trouble.unwrap_or(about), RectF { x, y: SUBTITLE_Y, w, h: 20.0 }, &sub);
}

const ROW_GAP: f32 = 4.0;

fn row_card(r: RectF, first: bool, last: bool) -> RectF {
    let top = if first { 0.0 } else { ROW_GAP / 2.0 };
    let bottom = if last { 0.0 } else { ROW_GAP / 2.0 };
    RectF { y: r.y + top, h: r.h - top - bottom, ..r }
}

fn nav_step(h: f32, top: f32, pages: usize) -> f32 {
    ((h - top - NAV_GAP) / pages.max(1) as f32).min(NAV_STEP)
}

const ROW_H: f32 = 50.0;
const ROW_DESC_H: f32 = 64.0;

const DESC: TextStyle = TextStyle { size: 12.0, weight: 400, color: Rgba(0xFF, 0xFF, 0xFF, 0xA8), align: Align::Left, ellipsis: true, mono: false };
const DESC_LINE: f32 = 16.0;
const NAME: TextStyle = TextStyle { size: 14.0, weight: 400, color: widgets::WHITE, align: Align::Left, ellipsis: true, mono: false };
const NAME_LINE: f32 = 18.0;
const MOST_LINES: u32 = 5;
const MOST_PACK_LINES: u32 = 12;
const OF_THE_OPEN: [&str; 4] = ["expanded_w", "expanded_h", "tab_icon", "radius_expanded"];
const SLIDER_W: f32 = 220.0;
const VALUE_W: f32 = 80.0;

const SWATCH_W: f32 = 104.0;
const SWATCH_GAP: f32 = 14.0;
const SWATCH_STEP: f32 = 76.0;

const LANG_TOP: f32 = 60.0;
const LANG_W: f32 = 130.0;
const LANG_H: f32 = 42.0;
const LANG_GAP: f32 = 10.0;
const LANG_STEP: f32 = LANG_H + LANG_GAP;

fn languages_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + LANG_GAP) / (LANG_W + LANG_GAP)).max(1.0) as usize
}

fn language_height(w: f32) -> f32 {
    LANG_TOP + languages().len().div_ceil(languages_in_row(w)) as f32 * LANG_STEP - LANG_GAP + 20.0
}

fn themes_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + SWATCH_GAP) / (SWATCH_W + SWATCH_GAP)).max(1.0) as usize
}

fn row_height(r: &Row, w: f32, cfg: &Config) -> f32 {
    match r.control {
        Control::Themes => 66.0 + cfg.themes.len().div_ceil(themes_in_row(w)) as f32 * SWATCH_STEP,
        Control::AiAssistants => apps::assistants_height(cfg, w),
        Control::AiAdd => apps::add_height(cfg, w),
        Control::Player => apps::player_height(cfg, w),
        Control::MusicLines => lines::height(w),
        Control::Muted | Control::Skipped => 100.0,
        Control::DataFolder => 124.0,
        Control::Backup => if backup_words(&backup::state()).is_some() { 134.0 } else { 108.0 },
        Control::SensorScreen => SENSORS_H + if sensor_fixes(&cfg.sensors).is_empty() { 0.0 } else { FIX_STEP },
        Control::Usage => 104.0,
        Control::Version => version_height(&crate::update::status()),
        Control::Calendars => calendars::height(feeds::feeds().len()),
        Control::Language => language_height(w),
        Control::Guide | Control::Book | Control::OpenTab(_) | Control::Windows(_) => ROW_DESC_H,
        Control::Pack(_) => ROW_DESC_H + extra::LINE_H,
        _ if r.desc.is_empty() => ROW_H,
        _ => ROW_DESC_H,
    }
}

fn line_count(l: &windows::Win32::Graphics::DirectWrite::IDWriteTextLayout) -> u32 {
    let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    unsafe { l.GetMetrics(&mut m) }.map_or(1, |_| m.lineCount.max(1))
}

fn labels(options: &[(&'static str, &'static str)]) -> Vec<&'static str> {
    options.iter().map(|(_, l)| tr(l)).collect()
}

pub fn aurora(p: &mut Painter, w: f32, h: f32) {
    p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, Rgba(0x0E, 0x0E, 0x14, 0xFF));
    let a = p.theme.accent;
    for (cx, cy, r, c) in [
        (w * 0.85, h * 0.10, h * 0.70, Rgba(a.0, a.1, a.2, 0x40)),
        (w * 0.30, h * 1.00, h * 0.80, Rgba(0x8A, 0x3F, 0xFC, 0x55)),
        (w * 0.02, h * 0.15, h * 0.45, Rgba(0xFF, 0x3D, 0x9A, 0x38)),
    ] {
        p.glow(cx, cy, r, c);
    }
}

fn draw_data(p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
    draw_buttons(p, ptr, r.x + INSET, r.y + 58.0, [(tr("Open data folder"), Hit::OpenData), (tr("Open config file"), Hit::OpenConfig)], hits);
    let ident = if crate::notifications::listener::has_package_identity() { tr("Notifications: set up") } else { tr("Notifications: not set up yet: see the Notifications tab") };
    let st = TextStyle { size: 11.5, color: faint(0x88), ..TextStyle::default() };
    p.text(ident, RectF { x: r.x + INSET, y: r.y + 96.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
}

fn copy_address(hwnd: HWND) -> bool {
    let Some(address) = crate::sensors::wifi_url() else { return false };
    match clip::write(hwnd, clip::Payload::Text(&address), false) {
        Ok(()) => true,
        Err(e) => {
            log::debug(&format!("copying the panel's address: {e}"));
            false
        }
    }
}

fn draw_sensors(p: &mut Painter, ptr: &Pointer, r: RectF, cfg: &crate::config::SensorsCfg, code: Option<&(String, u64)>, copied: bool, hits: &mut Vec<(RectF, Hit)>) {
    use crate::sensors::usb::State;
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let serving = crate::sensors::serving();
    let address = (cfg.enabled && cfg.wifi).then(crate::sensors::wifi_url).flatten();
    let wifi = if !cfg.enabled || !cfg.wifi {
        tr("Off")
    } else if !serving {
        tr("Its port is taken. Looking for a free one…")
    } else {
        address.as_deref().unwrap_or(tr("No network address found"))
    };
    let usb = if !cfg.enabled || !cfg.usb {
        tr("Off").to_string()
    } else {
        match crate::sensors::usb::state() {
            State::Off => tr("Looking…").to_string(),
            State::NoAdb => match helpers::state(Helper::Adb) {
                Getting::No => tr("Google's adb tool is needed for a phone on USB").to_string(),
                Getting::Now => tr("Installing…").to_string(),
                Getting::Done => tr("Installed. Looking for the phone…").to_string(),
                Getting::Failed(why) => why,
            },
            State::NoPhone => tr("No phone. Turn on USB debugging on it and plug it in").to_string(),
            State::Unauthorized => tr("Allow USB debugging on the phone's screen").to_string(),
            State::Showing(models) => trf("Showing on {}", &[&models.join(", ")]),
        }
    };
    let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
    let line = format!("Wi-Fi   {wifi}");
    p.text(&line, RectF { x, y: r.y + 40.0, w, h: 18.0 }, &st);
    if address.is_some() {
        let words = [tr("Copy"), tr("Copied")];
        let small = TextStyle { size: 13.0, ..TextStyle::default() };
        let b = words.map(|l| p.text_width(l, &small)).into_iter().fold(0.0, f32::max).ceil() + 20.0;
        let picture = tr("QR code");
        let q = p.text_width(picture, &small).ceil() + 20.0;
        let b = RectF { x: (x + p.text_width(&line, &st).ceil() + 12.0).min(x + w - b - 8.0 - q), y: r.y + 37.0, w: b, h: 23.0 };
        widgets::button_in(p, ptr, b, words[usize::from(copied)]);
        hits.push((RectF { x, w: b.x + b.w - x, ..b }, Hit::CopyAddress));
        let q = RectF { x: b.x + b.w + 8.0, w: q, ..b };
        widgets::button_in(p, ptr, q, picture);
        hits.push((q, Hit::ShowPicture));
    }
    p.text(&format!("USB     {usb}"), RectF { x, y: r.y + 62.0, w, h: 18.0 }, &st);
    if cfg.enabled && cfg.wifi {
        let line = RectF { x, y: r.y + 86.0, w, h: 22.0 };
        match code {
            Some((digits, secs)) => {
                let label = tr("Code for the new device:");
                p.text(label, line, &st);
                let left = p.text_width(label, &st).ceil() + 10.0;
                let big = TextStyle { size: 17.0, weight: 600, color: p.theme.accent, ..TextStyle::default() };
                p.text(digits, RectF { x: x + left, w: w - left, ..line }, &big);
                let after = left + p.text_width(digits, &big).ceil() + 12.0;
                p.text(&format!("{}:{:02}", secs / 60, secs % 60), RectF { x: x + after, w: w - after, ..line }, &TextStyle { color: faint(0x90), ..st });
            }
            None if crate::setup::wall::shut() => p.text(tr("Windows Firewall keeps other devices out."), line, &st),
            None => p.text(tr("A new device is asked for a code. It then stands here and on the island."), line, &TextStyle { color: faint(0x90), ..st }),
        }
    }
    let mut y = r.y + SENSORS_H - 40.0;
    let fixes = sensor_fixes(cfg);
    if !fixes.is_empty() {
        draw_buttons(p, ptr, x, y, fixes.into_iter().map(|(label, hit)| (tr(label), hit)), hits);
        y += FIX_STEP;
    }
    if cfg.enabled && serving {
        draw_buttons(p, ptr, x, y, [(tr("Open the panel"), Hit::OpenPanel), (tr("HWiNFO matching"), Hit::OpenMatching)], hits);
    }
}

const SENSORS_H: f32 = 158.0;
const FIX_STEP: f32 = 40.0;

fn sensor_fixes(cfg: &crate::config::SensorsCfg) -> Vec<(&'static str, Hit)> {
    let mut out = Vec::new();
    if cfg.enabled && cfg.usb && crate::sensors::usb::state() == crate::sensors::usb::State::NoAdb && matches!(helpers::state(Helper::Adb), Getting::No | Getting::Failed(_)) {
        out.push((k!("Install adb"), Hit::Get(Helper::Adb)));
    }
    if cfg.enabled && cfg.usb && crate::sensors::serving() && crate::sensors::usb::state() == crate::sensors::usb::State::NoPhone {
        out.push((k!("How to plug in a phone"), Hit::PhoneHelp));
    }
    if cfg.enabled && cfg.wifi && crate::setup::wall::shut() {
        out.push((k!("Let devices through the firewall"), Hit::LetIn));
    }
    out
}

fn draw_buttons<'a>(p: &mut Painter, ptr: &Pointer, mut x: f32, y: f32, all: impl IntoIterator<Item = (&'a str, Hit)>, hits: &mut Vec<(RectF, Hit)>) {
    for (label, hit) in all {
        let b = widgets::button(p, ptr, x, y, label);
        hits.push((b, hit));
        x += b.w + 10.0;
    }
}

fn backup_words(s: &backup::State) -> Option<&'static str> {
    use backup::State;
    match s {
        State::Idle | State::Choosing => None,
        State::Saved => Some(tr("Saved. Anyone who has the file can read the notes in it.")),
        State::Ready => Some(tr("This replaces your settings, notes, tasks and reminders.")),
        State::Trouble(t) => Some(tr(t)),
    }
}

fn draw_backup(p: &mut Painter, ptr: &Pointer, r: RectF, s: &backup::State, hits: &mut Vec<(RectF, Hit)>) {
    let buttons = match s {
        backup::State::Ready => [(tr("Restore and restart"), Hit::Restore), (tr("Cancel"), Hit::ForgetBackup)],
        _ => [(tr("Export"), Hit::Export), (tr("Restore"), Hit::ChooseBackup)],
    };
    draw_buttons(p, ptr, r.x + INSET, r.y + 62.0, buttons, hits);
    if let Some(words) = backup_words(s) {
        let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
        p.text(words, RectF { x: r.x + INSET, y: r.y + 104.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    }
}

fn update_words(s: &Status) -> Option<String> {
    match s {
        Status::Unknown => None,
        Status::Looking => Some(tr("Looking…").into()),
        Status::Latest => Some(tr("This is the newest").into()),
        Status::Trouble => Some(tr("GitHub couldn't be asked").into()),
        Status::Ready(o) => Some(trf("{} is ready", &[&o.version])),
    }
}

fn file_words(s: &FileUpdate) -> Option<String> {
    match s {
        FileUpdate::Idle => None,
        FileUpdate::Choosing => Some(tr("Choose the file of the new version").into()),
        FileUpdate::Working => Some(tr("Installing…").into()),
        FileUpdate::Trouble(why) => Some(why.clone()),
    }
}

fn news(s: &Status) -> &[String] {
    if let Status::Ready(o) = s { &o.notes } else { &[] }
}

const NEWS_LINE: f32 = 20.0;

fn version_height(s: &Status) -> f32 {
    if !crate::update::has_feed() {
        return 72.0;
    }
    let news = news(s).len() as f32;
    112.0 + news * NEWS_LINE + if news > 0.0 { 4.0 } else { 0.0 }
}

fn draw_usage(p: &mut Painter, r: RectF, usage: &Option<(crate::footprint::Look, Option<f32>)>) {
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let Some((all, lately)) = usage else { return };
    let part = |v: f32| crate::i18n::percent(crate::i18n::decimal(f64::from(v), 1));
    let work = match lately {
        Some(now) => trf("Processor: {} now, {} on average", &[&part(*now), &part(all.work)]),
        None => trf("Processor: {} on average", &[&part(all.work)]),
    };
    for (i, words) in [trf("Memory: {} MB", &[&(all.memory / (1 << 20))]), work].iter().enumerate() {
        p.text(words, RectF { x: r.x + INSET, y: r.y + 54.0 + i as f32 * 20.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    }
}

fn draw_version(p: &mut Painter, ptr: &Pointer, r: RectF, s: &Status, hits: &mut Vec<(RectF, Hit)>) {
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let version = format!("Adareva {}", env!("ADAREVA_VERSION"));
    if !crate::update::has_feed() {
        p.text(&version, RectF { x: r.x + INSET, y: r.y + 40.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
        return;
    }
    let line = match file_words(&crate::update::file::state()).or_else(|| update_words(s)) {
        Some(w) => format!("{version} · {w}"),
        None => version,
    };
    let mut y = r.y + 40.0;
    p.text(&line, RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    y += 24.0;
    for n in news(s) {
        p.text(&format!("•  {n}"), RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
        y += NEWS_LINE;
    }
    if !news(s).is_empty() {
        y += 4.0;
    }
    let first = if matches!(s, Status::Ready(_)) { (tr("Install and restart"), Hit::InstallUpdate) } else { (tr("Check for updates"), Hit::CheckUpdate) };
    draw_buttons(p, ptr, r.x + INSET, y + 4.0, [first, (tr("Install from a file"), Hit::UpdateFile), (tr("Project page"), Hit::Project)], hits);
}

fn theme_name(name: &str) -> String {
    let builtin = match name {
        config::WALLPAPER_THEME => k!("Wallpaper"),
        "glass" => k!("Glass"),
        "mono" => k!("Mono"),
        "black" => k!("Black"),
        "graphite" => k!("Graphite"),
        "light" => k!("Light"),
        "ocean" => k!("Ocean"),
        "forest" => k!("Forest"),
        "sunset" => k!("Sunset"),
        "rose" => k!("Rose"),
        "violet" => k!("Violet"),
        _ => return capitalise(name),
    };
    tr(builtin).to_string()
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn is_light_theme(t: &Theme) -> bool {
    let Rgba(r, g, b, _) = t.text;
    u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) < 1280
}

fn read_config() -> Config {
    let text = std::fs::read_to_string(config::config_path()).unwrap_or_default();
    config::parse_most(&text).map(|(c, _)| c).unwrap_or_default()
}

fn shell_open(path: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
    }
}

fn stack(heights: &[f32], cards: &[Range<usize>]) -> (Vec<f32>, f32) {
    let mut ys = vec![0.0; heights.len()];
    let mut y = 0.0;
    for (k, card) in cards.iter().enumerate() {
        if k > 0 {
            y += CARD_GAP;
        }
        for i in card.clone() {
            ys[i] = y;
            y += heights[i];
        }
    }
    (ys, y)
}

fn under(hits: &[(RectF, Hit)], at: Option<(f32, f32)>) -> Option<RectF> {
    let (x, y) = at?;
    hits.iter().rev().map(|(r, _)| *r).find(|r| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_would_be_broken_off_holds_an_update_back() {
        OPEN.set(1);
        assert!(is_open() && !at_work(), "merely left open");
        GUIDE.set(true);
        assert!(at_work());
        GUIDE.set(false);
        OPEN.set(0);
    }

    const W: f32 = START_W;
    const H: f32 = START_H - 32.0;

    fn view(title: &str, ptr: Pointer) -> View {
        let pages = told(pages(), &Config::default());
        let page = pages.iter().position(|p| p.title == title).expect("page");
        let mut v = View { pages, page, ptr, size: (W, H), seen: pc::tests::some_pc(), ..View::new(Config::default()) };
        v.usage = Some((crate::footprint::Look::pretend(148, 0.4), Some(0.2)));
        v.details = report::details(&v.cfg, &v.seen);
        v.packs = packs::ALL.iter().map(|_| extra::Seen { state: packs::State::Away, asked: false, trouble: None }).collect();
        v.clamp_scroll();
        v
    }

    fn drawn(name: &str, v: &View) -> Vec<(RectF, Hit)> {
        let mut hits = Vec::new();
        crate::ui::painter::shot::take(name, W as u32, H as u32, |p| v.draw(p, true, &mut hits));
        hits
    }

    #[test]
    fn every_page_draws_inside_the_window() {
        for page in pages() {
            let hits = drawn("settings-any", &view(page.title, Pointer::default()));
            assert!(hits.iter().any(|(_, h)| !h.is_of_sidebar()), "{}", page.title);
            for (r, h) in &hits {
                assert!(r.x >= 0.0 && r.x + r.w <= W && r.y + r.h > 0.0, "{}: {h:?} at {r:?}", page.title);
            }
        }
    }

    fn asking(title: &str, asked: &str) -> View {
        let mut v = view(title, Pointer::default());
        v.asking = true;
        v.look_for(Some(Typing::start(Entry::Search, asked)));
        v
    }

    #[test]
    fn what_is_looked_for_stands_in_the_page_s_place() {
        let mut v = asking("Music", "hide the taskbar");
        let hits = drawn("settings-any", &v);
        let found: Vec<Place> = hits.iter().filter_map(|(_, h)| if let Hit::Found(p) = h { Some(*p) } else { None }).collect();
        assert_eq!(found, v.found[..found.len()], "in their order");
        let Some(Place::Row(page, row)) = found.first().copied() else { panic!("{found:?}") };
        assert_eq!(v.pages[page].rows[row].label, "When the dock hides");
        assert!(v.found.iter().any(|p| matches!(p, Place::Guide(_))), "the guide has it too");
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::NoSearch)) && !hits.iter().any(|(_, h)| matches!(h, Hit::Toggle(..))), "only the page's own rows are gone");
        v.choose(100);
        assert_eq!(v.chosen, v.found.len() - 1);
        let last = v.found[v.chosen];
        let (r, _) = drawn("settings-any", &v).into_iter().find(|(_, h)| matches!(h, Hit::Found(p) if *p == last)).expect("in sight");
        assert!(r.y >= TOP - 0.5 && r.y + r.h <= H + 0.5, "{r:?}");
        v.choose(-100);
        assert_eq!((v.chosen, v.scroll), (0, 0.0));
        v.choose(1);
        v.look_for(Some(Typing::start(Entry::Search, "clipboard")));
        assert_eq!(v.chosen, 0);
        v.look_for(None);
        assert!(v.found.is_empty() && !v.asking && drawn("settings-any", &v).iter().all(|(_, h)| !matches!(h, Hit::Found(_))));
    }

    #[test]
    fn what_nobody_knows_leads_to_the_guide() {
        let hits = drawn("settings-any", &asking("Music", "qwxzv"));
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::Book)));
        assert!(!hits.iter().any(|(_, h)| matches!(h, Hit::Found(_))));
    }

    #[test]
    fn the_first_steps_have_no_search() {
        let mut v = view("General", Pointer::default());
        v.guide = true;
        assert!(!v.can_search() && v.sidebar().0.is_none());
        v.guide = false;
        assert!(v.can_search() && v.sidebar().0.is_some());
        v.typing = Some(Typing::start(Entry::Name("cpu".into()), ""));
        assert!(!v.can_search(), "a field of the page is being typed into");
    }

    #[test]
    fn the_row_that_was_looked_for_comes_into_sight_and_is_lit_for_a_moment() {
        for title in ["Taskbar", "General", "Appearance", "Data & about"] {
            let mut v = view(title, Pointer::default());
            drawn("settings-any", &v);
            for i in 0..v.pages[v.page].rows.len() {
                v.light(i);
                let row = &v.pages[v.page].rows[i];
                assert_eq!(v.lit(row), 1.0);
                let (tops, _) = stack(&v.row_heights(), &cards(&v.pages[v.page].rows));
                let y = TOP - v.scroll + View::preview_room(&v.pages[v.page]) + tops[i];
                assert!(y >= TOP - 0.5 && y < H - 40.0, "{title}/{}: at {y}", row.label);
            }
        }
        let mut v = view("Taskbar", Pointer::default());
        v.light(3);
        assert!(v.keep_lit());
        let old = Instant::now().checked_sub(Duration::from_millis(LIT_MS + LIT_FADE_MS + 1)).expect("a while ago");
        v.lit = v.lit.map(|l| (l.0, old, l.2));
        assert_eq!(v.lit(&v.pages[v.page].rows[3]), 0.0);
        assert!(!v.keep_lit() && v.lit.is_none());
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_find() {
        use crate::i18n::{Lang, set};
        for code in std::env::var("NP_LANG").unwrap_or("tr".into()).split(',') {
            set(Lang::from_code(code).expect("a language"));
            let asked = match code {
                "tr" => "görev çubuğu gizlemesi nasıl kapanıyor",
                "de" => "Taskleiste ausblenden",
                "he" => "להסתיר את שורת המשימות",
                "ja" => "タスクバーを隠す",
                "ru" => "скрыть панель задач",
                _ => "hide the taskbar",
            };
            drawn(&format!("find-{code}"), &asking("General", asked));
            drawn(&format!("find-{code}-empty"), &view("General", Pointer::default()));
            drawn(&format!("find-{code}-none"), &asking("General", "qwxzv"));
            let mut end = asking("General", asked);
            end.choose(100);
            drawn(&format!("find-{code}-end"), &end);
            let mut low = asking("General", asked);
            low.size = (MIN_W, MIN_H - 32.0);
            crate::ui::painter::shot::take(&format!("find-{code}-low"), MIN_W as u32, (MIN_H - 32.0) as u32, |p| low.draw(p, true, &mut Vec::new()));
            let mut there = view("Taskbar", Pointer::default());
            drawn("settings-any", &there);
            let row = there.pages[there.page].rows.iter().position(|r| r.label == "When the dock hides").expect("the row");
            there.light(row);
            drawn(&format!("find-{code}-there"), &there);
            widgets::set_light(true);
            let mut light = asking("General", asked);
            light.cfg = config::parse("theme = \"light\"").expect("config");
            let accent = widgets::window_accent(light.cfg.active_theme().accent);
            crate::ui::painter::shot::take(&format!("find-{code}-light"), W as u32, H as u32, |p| {
                p.theme = Box::leak(Box::new(Theme { text: ink(), subtext: faint(0x9E), accent, ..Theme::default() }));
                light.draw(p, true, &mut Vec::new());
            });
            widgets::set_light(false);
        }
        set(Lang::En);
    }

    #[test]
    fn the_icons_by_the_clock_are_ticked_where_they_stay_on_the_dock() {
        use super::super::tray::tests::app;
        let mut v = view("Taskbar", Pointer::default());
        let tray = |v: &View| {
            let rows = &v.pages[v.page].rows;
            let i = rows.iter().position(|r| matches!(r.control, Control::TrayIcons)).expect("its row");
            let mut hits = Vec::new();
            let h = v.row_height(&rows[i]);
            crate::ui::painter::shot::take("settings-tray", 720, h as u32, |p| v.draw_row(p, RectF { x: 0.0, y: 0.0, w: v.content_w(), h }, i, &rows[i], &mut hits));
            (h, hits)
        };
        let (empty, hits) = tray(&v);
        assert!(hits.is_empty());
        v.tray = vec![
            app("chat.exe|1", "Chat", None, true),
            app("cloud.exe|1", "Cloud Drive with quite a long name", Some("Up to date"), true),
            app("hw.exe|1", "Sensors", Some("CPU 41 °C"), false),
            app("hw.exe|2", "Sensors", Some("GPU 50 °C"), false),
            app("vpn.exe|1", "VPN", None, false),
        ];
        v.cfg.taskbar.tray_hidden = vec!["chat.exe|1".into()];
        v.cfg.taskbar.tray_shown = vec!["vpn.exe|1".into()];
        let (full, hits) = tray(&v);
        assert!(full > empty && hits.len() == 5);
        for (r, _) in &hits {
            assert!(r.x >= 0.0 && r.x + r.w <= v.content_w() && r.y + r.h <= full, "{r:?}");
        }
        let Hit::Tray(h) = &hits[0].1 else { panic!("{:?}", hits[0].1) };
        assert_eq!(h.lists(&v.cfg.taskbar), (vec!["vpn.exe|1".to_string()], vec![]));
    }

    fn extra_page(w: f32) -> View {
        use crate::tools::filee::packs::State;
        let states = [State::Here, State::Getting(crate::tools::filee::Step::Getting("FFmpeg", 30), 0.42), State::Theirs, State::Getting(crate::tools::filee::Step::Unpacking, 0.7), State::Waiting, State::Away, State::Away, State::Leaving];
        let mut v = view("Extra packages", Pointer::default());
        v.packs = states.into_iter().map(|state| extra::Seen { state, asked: true, trouble: None }).collect();
        v.packs[6].trouble = Some(tr("The download didn't work. Check the internet connection and try again.").into());
        v.size.0 = w;
        crate::ui::painter::shot::take("settings-any", w as u32, H as u32, |p| v.draw(p, true, &mut Vec::new()));
        let rows = stack(&v.row_heights(), &cards(&v.pages[v.page].rows)).1;
        v.size.1 = TOP + rows + BOTTOM_ROOM;
        v
    }

    #[test]
    fn an_extra_package_can_be_fetched_stopped_and_removed() {
        let v = extra_page(MIN_W);
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("settings-any", MIN_W as u32, v.size.1 as u32, |p| v.draw(p, true, &mut hits));
        let said: Vec<_> = hits.iter().filter_map(|(r, h)| if let Hit::Pack(id, what) = h { Some((r, *id, *what)) } else { None }).collect();
        let what: Vec<_> = said.iter().map(|(_, id, what)| (*id, *what)).collect();
        assert_eq!(what, [("filee", Do::Remove), ("ffmpeg", Do::Cancel), ("pandoc", Do::Cancel), ("calibre", Do::Cancel), ("tesseract", Do::Get), ("ghostscript", Do::Get), ("weasyprint", Do::Cancel)], "the user's own isn't ours to remove");
        assert!(said.iter().all(|(r, ..)| r.x + r.w <= MIN_W));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_extra() {
        use crate::i18n::{Lang, set};
        for code in std::env::var("NP_LANG").unwrap_or("tr".into()).split(',') {
            set(Lang::from_code(code).expect("a language"));
            for w in [W, MIN_W] {
                let v = extra_page(w);
                crate::ui::painter::shot::take(&format!("extra-{code}-{w}"), w as u32, v.size.1 as u32, |p| v.draw(p, true, &mut Vec::new()));
            }
            widgets::set_light(true);
            let mut v = extra_page(W);
            v.cfg = config::parse("theme = \"light\"").expect("config");
            let accent = widgets::window_accent(v.cfg.active_theme().accent);
            crate::ui::painter::shot::take(&format!("extra-{code}-light"), W as u32, v.size.1 as u32, |p| {
                p.theme = Box::leak(Box::new(Theme { text: ink(), subtext: faint(0x9E), accent, ..Theme::default() }));
                v.draw(p, true, &mut Vec::new());
            });
            widgets::set_light(false);
        }
        set(Lang::En);
    }

    #[test]
    fn a_change_that_was_not_saved_says_why() {
        assert!(why_unsaved(&SaveError::Disk("denied".into())).contains("folder"));
        assert!(why_unsaved(&SaveError::Refused("bad".into())).contains("config.toml"));
        let mut v = view("General", Pointer::default());
        v.unsaved = Some("Not saved. Adareva can't write to its folder: C:\\Program Files\\Adareva\\data".into());
        crate::ui::painter::shot::take("settings-unsaved", 900, 300, |p| v.draw(p, true, &mut Vec::new()));
    }

    #[test]
    fn a_flipped_switch_slides_from_its_old_side() {
        let mut v = view("General", Pointer::default());
        v.flip = Some(("general", "start_with_windows", true, Instant::now()));
        assert!(v.slid("general", "start_with_windows", true) < 0.2, "just flipped: still near off");
        assert_eq!(v.slid("general", "other", true), 1.0, "other switches stay put");
        assert_eq!(v.slid("general", "start_with_windows", false), 0.0, "the change did not take: no slide");
        v.flip = Some(("general", "start_with_windows", false, Instant::now() - Duration::from_secs(1)));
        assert_eq!(v.slid("general", "start_with_windows", false), 0.0, "settled off");
    }

    #[test]
    fn a_switch_flips_from_anywhere_on_its_row() {
        let hits = drawn("settings-general", &view("General", Pointer::default()));
        let (r, _) = hits.iter().find(|(_, h)| matches!(h, Hit::Toggle("general", "start_with_windows", _))).expect("switch row");
        assert!(r.w > W - SIDEBAR_W - 2.0 * PAD - 1.0 && r.h >= ROW_H, "{r:?}");
    }

    #[test]
    #[ignore]
    fn picture_settings_languages() {
        use crate::i18n::{Lang, set};
        for (lang, name) in [(Lang::Ja, "ja"), (Lang::Hi, "hi"), (Lang::De, "de"), (Lang::Ru, "ru"), (Lang::ZhCn, "zh"), (Lang::Ko, "ko"), (Lang::Es, "es"), (Lang::He, "he")] {
            set(lang);
            drawn(&format!("settings-taskbar-{name}"), &view("Taskbar", Pointer::default()));
        }
        set(Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_whole_settings() {
        use crate::i18n::{Lang, set};
        for code in std::env::var("NP_LANG").unwrap_or("tr".into()).split(',') {
            set(Lang::from_code(code).expect("a language"));
            for (i, page) in pages().iter().enumerate() {
                let mut v = view(page.title, Pointer::default());
                (v.pages, v.page) = (pages(), i);
                drawn("settings-any", &v);
                let rows = stack(&v.row_heights(), &cards(&v.pages[i].rows)).1;
                v.size = (W, (TOP + View::preview_room(&v.pages[i]) + rows + BOTTOM_ROOM).max(H));
                v.scroll = 0.0;
                crate::ui::painter::shot::take(&format!("whole-{code}-{i:02}"), W as u32, v.size.1 as u32, |p| v.draw(p, true, &mut Vec::new()));
            }
        }
        set(Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_hebrew() {
        use crate::i18n::{Lang, set};
        set(Lang::He);
        for (theme, light) in [("dark", false), ("light", true)] {
            widgets::set_light(light);
            for (title, name) in [("Appearance", "appearance"), ("General", "general")] {
                let mut v = view(title, Pointer::default());
                if light {
                    v.cfg = config::parse("theme = \"light\"").expect("config");
                }
                let mut hits = Vec::new();
                let accent = widgets::window_accent(v.cfg.active_theme().accent);
                crate::ui::painter::shot::take(&format!("settings-he-{theme}-{name}"), W as u32, H as u32, |p| {
                    let t = Theme { text: ink(), subtext: faint(0x9E), accent, ..Theme::default() };
                    let t: &'static Theme = Box::leak(Box::new(t));
                    p.theme = t;
                    v.draw(p, true, &mut hits);
                });
            }
        }
        widgets::set_light(false);
        set(Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_about() {
        drawn("settings-about", &view("Data & about", Pointer::default()));
        backup::pretend_chosen(&std::env::temp_dir().join("no-such-folder"));
        crate::i18n::set(crate::i18n::Lang::De);
        let mut narrow = view("Data & about", Pointer::default());
        narrow.size = (MIN_W, MIN_H - 32.0);
        crate::ui::painter::shot::take("settings-backup-narrow", MIN_W as u32, (MIN_H - 32.0) as u32, |p| narrow.draw(p, true, &mut Vec::new()));
        crate::i18n::set(crate::i18n::Lang::En);
        backup::forget();
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_ai() {
        let mut v = view("AI", Pointer::default());
        v.cfg.ai.hidden = vec!["poe".into(), "kimi".into()];
        v.cfg.ai.apps = vec![
            config::AiApp { name: "Claude".into(), target: r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude".into(), ..Default::default() },
            config::AiApp { name: "Phind".into(), target: "https://www.phind.com/".into(), ..Default::default() },
        ];
        v.apps_said = Some("The clipboard has no link or program path.");
        drawn("settings-ai", &v);
        v.scroll = f32::MAX;
        v.clamp_scroll();
        drawn("settings-ai-end", &v);
        let mut m = view("Music", Pointer::default());
        m.cfg.music.player = "Spotify.exe".into();
        drawn("settings-music", &m);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings() {
        let at = |x: f32, y: f32| Pointer { at: Some((x, y)), down: false };
        drawn("settings-general", &view("General", at(600.0, 140.0)));
        let mut language = view("General", at(560.0, 560.0));
        language.scroll = f32::MAX;
        language.clamp_scroll();
        drawn("settings-language", &language);
        drawn("settings-appearance", &view("Appearance", at(120.0, 98.0)));
        drawn("settings-taskbar", &view("Taskbar", Pointer { at: Some((697.0, 282.0)), down: true }));
        drawn("settings-tabs", &view("Tabs", at(780.0, 190.0)));
        drawn("settings-data", &view("Data & about", at(330.0, 205.0)));
        drawn("settings-calendar", &view("Calendar", Pointer::default()));
        let mut narrow = view("Taskbar", at(330.0, 210.0));
        narrow.size = (MIN_W, MIN_H - 32.0);
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("settings-narrow", MIN_W as u32, (MIN_H - 32.0) as u32, |p| narrow.draw(p, true, &mut hits));
        let mut two = view("Taskbar", at(330.0, 210.0));
        two.cfg.taskbar.enabled = true;
        two.cfg.taskbar.screens = vec![String::new(), "always".into()];
        let names = [true, false].map(|main| crate::monitors::ScreenName::of(usize::from(!main), main, 2).text());
        two.pages = super::super::model::told_on(pages(), &two.cfg, &names);
        two.scroll = 320.0;
        two.clamp_scroll();
        drawn("settings-two-screens", &two);
        let mut low = view("Wallpapers", at(330.0, 210.0));
        low.size = (780.0, 432.0);
        hits.clear();
        crate::ui::painter::shot::take("settings-low", 780, 432, |p| low.draw(p, true, &mut hits));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_hwinfo() {
        use arrange::{Found, Gap, State as Setting, Step as SetStep, Why};
        for (lang, name) in [(crate::i18n::Lang::En, "en"), (crate::i18n::Lang::Tr, "tr")] {
            crate::i18n::set(lang);
            let mut v = view("Sensor screen", Pointer::default());
            (v.cfg.sensors.enabled, v.cfg.sensors.wifi) = (true, true);
            crate::sensors::pretend(Some(8642));
            let missing = ["gpu.v12", "cpu.vrm"].map(String::from).to_vec();
            for (n, state, gap, count, setting) in [
                ("yok", "none", None, 0, Setting::No),
                ("bekliyor", "waiting", Some(Gap::NoTicks), 0, Setting::No),
                ("suruyor", "waiting", None, 0, Setting::Now(SetStep::Looking)),
                ("tamam", "ok", None, 38, Setting::Done),
                ("olmadi", "waiting", None, 0, Setting::Failed(Why::Silent)),
                ("neden", "closed", None, 0, Setting::Failed(Why::Odd)),
                ("hazir", "ok", None, 0, Setting::No),
            ] {
                (v.seen.hwinfo, v.seen.gap, v.seen.sends) = (state, gap, 38);
                v.seen.set_up = Found { count, missing: if count > 0 { missing.clone() } else { Vec::new() }, before: count > 0, reason: "2/4: The requested operation requires elevation.".into() };
                arrange::pretend(setting);
                v.scroll = 330.0;
                v.clamp_scroll();
                drawn(&format!("settings-hwinfo-{n}-{name}"), &v);
            }
            arrange::pretend(Setting::No);
            v.scroll = 0.0;
            v.picture = qr::Picture::new();
            drawn(&format!("settings-qr-{name}"), &v);
            println!("adres: {}", crate::sensors::ticket_url().unwrap());
            v.picture = None;
            crate::sensors::guests::drop_ticket();
            crate::sensors::pretend(None);
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_sensors() {
        for (lang, name) in [(crate::i18n::Lang::En, "en"), (crate::i18n::Lang::Tr, "tr")] {
            crate::i18n::set(lang);
            let mut v = view("Sensor screen", Pointer::default());
            (v.cfg.sensors.enabled, v.cfg.sensors.wifi) = (true, true);
            v.code = Some(("482 913".into(), 252));
            crate::sensors::pretend(Some(8642));
            v.devices = vec![guests::Device { key: "a".into(), name: "SM-X000F · Chrome".into(), since: 1_766_000_000 }, guests::Device { key: "b".into(), name: "iPad · Safari".into(), since: 1_766_500_000 }];
            drawn(&format!("settings-sensors-{name}"), &v);
            crate::sensors::usb::pretend(crate::sensors::usb::State::NoAdb);
            crate::setup::wall::pretend(true);
            v.code = None;
            v.copied = Some(Instant::now());
            v.seen.hwinfo = "none";
            v.scroll = 180.0;
            drawn(&format!("settings-sensors-missing-{name}"), &v);
            crate::sensors::usb::pretend(crate::sensors::usb::State::Off);
            crate::setup::wall::pretend(false);
            crate::sensors::pretend(None);
            v.scroll = f32::MAX;
            v.clamp_scroll();
            let mut typing = Typing::start(Entry::Number(pc::Number::Psu), "750");
            typing.key(windows::Win32::UI::Input::KeyboardAndMouse::VK_LEFT, false, false);
            v.typing = Some(typing);
            drawn(&format!("settings-sensors-end-{name}"), &v);
            v.show_field(&Entry::Name("CPU".into()));
            v.typing = Some(Typing::start(Entry::Name("CPU".into()), "Radiator"));
            v.seen.hwinfo = "none";
            drawn(&format!("settings-sensors-names-{name}"), &v);
            let page = report_page_for_a_look();
            v.pages.push(page);
            v.page = v.pages.len() - 1;
            v.scroll = 0.0;
            v.details = report::details(&v.cfg, &v.seen);
            drawn(&format!("settings-report-{name}"), &v);
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    fn report_page_for_a_look() -> Page {
        super::super::model::report_page_as_if()
    }

    #[test]
    fn the_panels_address_can_be_copied_where_there_is_one() {
        let mut v = view("Sensor screen", Pointer::default());
        (v.cfg.sensors.enabled, v.cfg.sensors.wifi) = (true, true);
        v.scroll = 180.0;
        let button = |v: &View| drawn("settings-any", v).into_iter().find(|(_, h)| matches!(h, Hit::CopyAddress)).map(|(r, _)| r);
        assert_eq!(button(&v), None);
        crate::sensors::pretend(Some(65000));
        assert_eq!(crate::sensors::wifi_url().as_deref(), Some("http://192.168.1.23:65000/"));
        let r = button(&v).unwrap();
        assert!(r.x > 0.0 && r.x + r.w <= W, "{r:?}");
        v.copied = Some(Instant::now());
        assert_eq!(button(&v), Some(r), "it doesn't move under the pointer");
        v.cfg.sensors.wifi = false;
        assert_eq!(button(&v), None);
        let at = unsafe { CreateWindowExW(Default::default(), w!("Static"), w!("Adareva test"), Default::default(), 0, 0, 1, 1, None, None, None, None) }.unwrap();
        assert!(copy_address(at));
        assert_eq!(clip::read_text(at).as_deref(), Some("http://192.168.1.23:65000/"));
        v.cfg.sensors.wifi = true;
        assert!(drawn("settings-any", &v).iter().any(|(_, h)| matches!(h, Hit::ShowPicture)));
        v.picture = qr::Picture::new();
        assert!(v.picture.as_ref().is_some_and(qr::Picture::is_good));
        let hits = drawn("settings-qr", &v);
        assert!(matches!(hits.as_slice(), [(r, Hit::HidePicture)] if (r.w, r.h) == (W, H)), "a press anywhere takes it away: {hits:?}");
        crate::sensors::guests::drop_ticket();
        assert!(!v.picture.as_ref().is_some_and(qr::Picture::is_good));
        crate::sensors::pretend(None);
        assert!(qr::Picture::new().is_none(), "nowhere to go");
        assert!(!copy_address(at), "without an address nothing is copied");
        assert_eq!(clip::read_text(at).as_deref(), Some("http://192.168.1.23:65000/"));
        let _ = unsafe { DestroyWindow(at) };
    }

    #[test]
    fn the_first_steps_lead_from_one_to_the_next_and_away() {
        let mut v = View { size: (W, H), ..View::guide(Config::default()) };
        let steps = |v: &View| {
            let hits = drawn("settings-any", v);
            for (r, h) in &hits {
                assert!(r.x >= 0.0 && r.x + r.w <= W && r.y + r.h > 0.0 && r.y + r.h <= H + 0.1 || matches!(h, Hit::Toggle(..) | Hit::Choice(..) | Hit::Theme(_)), "{h:?} at {r:?}");
            }
            hits.into_iter().filter_map(|(_, h)| if let Hit::Step(to) = h { Some(to) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(steps(&v), [Some(1)]);
        v.page = 1;
        assert_eq!(steps(&v), [Some(2), Some(0)]);
        v.page = 3;
        assert_eq!(steps(&v), [None, Some(2)]);
        v.page = 2;
        let hits = drawn("settings-any", &v);
        let next = hits.iter().find(|(_, h)| matches!(h, Hit::Step(Some(3)))).unwrap().0;
        assert!(matches!(hits.iter().rev().find(|(r, _)| next.x + 5.0 >= r.x && next.x + 5.0 <= r.x + r.w && next.y + 5.0 >= r.y && next.y + 5.0 <= r.y + r.h), Some((_, Hit::Step(_)))));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_first_steps() {
        for (lang, name) in [(crate::i18n::Lang::En, "en"), (crate::i18n::Lang::Tr, "tr"), (crate::i18n::Lang::De, "de"), (crate::i18n::Lang::Ja, "ja"), (crate::i18n::Lang::Fr, "fr")] {
            crate::i18n::set(lang);
            for page in 0..4 {
                let mut v = View { size: (W, H), page, ptr: Pointer { at: Some((600.0, 300.0)), down: false }, ..View::guide(Config::default()) };
                v.clamp_scroll();
                drawn(&format!("rehber-{name}-{page}"), &v);
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn a_field_is_scrolled_into_sight() {
        let mut v = view("Sensor screen", Pointer::default());
        let in_sight = |v: &View, e: &Entry| {
            let mut hits = Vec::new();
            crate::ui::painter::shot::take("settings-any", W as u32, H as u32, |p| v.draw(p, true, &mut hits));
            let r = hits.iter().find(|(_, h)| matches!(h, Hit::Pc(PcHit::Field(f)) if f == e)).map(|(r, _)| *r);
            r.is_some_and(|r| r.y >= TOP && r.y + r.h <= H)
        };
        for e in [Entry::Number(pc::Number::Red), Entry::Name("Pump".into()), Entry::Name("DIMM [#1]".into()), Entry::Name("CPU".into())] {
            v.show_field(&e);
            assert!(in_sight(&v, &e), "{e:?} at scroll {}", v.scroll);
        }
        let was = v.scroll;
        v.show_field(&Entry::Name("Chassis1".into()));
        assert_eq!(v.scroll, was, "one in sight stays where it is");
    }

    #[test]
    fn all_pages_fit_in_the_sidebar_of_a_low_window() {
        let n = pages().len().max(17);
        for (h, least) in [(H, 26.0), (MIN_H - 32.0, 22.0), (432.0, 18.0)] {
            let v = View { size: (W, h), ..View::new(Config::default()) };
            let (field, top) = v.sidebar();
            let step = nav_step(h, top, n);
            assert!(top + n as f32 * step <= h && step - NAV_GAP >= least, "{h}: {step}");
            assert!(field.is_some_and(|f| f.y + f.h < top), "{h}: the search is over them");
        }
        assert_eq!(nav_step(2000.0, NAV_TOP, n), NAV_STEP);
    }

    #[test]
    fn rows_of_a_card_touch_and_cards_stand_apart() {
        let (ys, total) = stack(&[50.0, 64.0, 50.0, 120.0], &[0..2, 2..3, 3..4]);
        assert_eq!(ys, [0.0, 50.0, 114.0 + CARD_GAP, 164.0 + 2.0 * CARD_GAP]);
        assert_eq!(total, 284.0 + 2.0 * CARD_GAP);
        assert_eq!(stack(&[], &[]), (vec![], 0.0));
    }

    #[test]
    fn the_pointer_is_over_the_topmost_thing() {
        let a = RectF { x: 0.0, y: 0.0, w: 100.0, h: 40.0 };
        let b = RectF { x: 60.0, y: 10.0, w: 20.0, h: 20.0 };
        let hits = [(a, Hit::Nav(0)), (b, Hit::OpenData)];
        assert_eq!(under(&hits, Some((70.0, 20.0))), Some(b));
        assert_eq!(under(&hits, Some((10.0, 20.0))), Some(a));
        assert_eq!(under(&hits, Some((10.0, 50.0))), None);
        assert_eq!(under(&hits, None), None);
    }
}
