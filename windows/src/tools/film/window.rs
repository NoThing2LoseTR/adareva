use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_S, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, HICON, HTCLIENT, IDC_ARROW, IDC_SIZEALL, IDC_SIZENESW,
    IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IMAGE_ICON, IsIconic, KillTimer, LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, MINMAXINFO, PostMessageW, RegisterClassExW, SIZE_MINIMIZED, SM_CXSMICON, SM_CYSMICON, SW_RESTORE, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOZORDER, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_SETCURSOR, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::plan::Own;
use super::sight::{self, Asked, Frame, Play, Reel, Stills};
use super::view::{Do, Hit, SIDE_W, View};
use super::{Coming, Format, ffmpeg, own, save};
use crate::config::{Rgba, Theme};
use crate::controls::system;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::music::turns::{Say, Turns};
use crate::render::device::RenderDevice;
use crate::render::image::upload_pbgra;
use crate::search::shell::show_in_folder;
use crate::settings::widgets::{Pointer, WHITE, faint};
use crate::settings::window::{glass, raise};
use crate::tools::filee::{Step, formats::Family, packs::Pack};
use crate::tools::{News, convert, edit::No, panel::file_name};
use crate::ui::painter::{TextCache, draw_on};
use crate::ui::touch;
use crate::{log, net};

const CLASS: PCWSTR = w!("AdarevaFilm");
const START_W: f32 = 1200.0;
const START_H: f32 = 780.0;
const MIN_W: f32 = 900.0;
const MIN_H: f32 = 560.0;
const WM_TOLD: u32 = WM_APP + 1;
const WM_HUSH: u32 = WM_APP + 2;
const TIMER_LOOK: usize = 1;
const LOOK_MS: u32 = 170;
const WHEEL_STEP: f32 = 90.0;
const STILL_MOST: f32 = 1920.0;
const PLAY_MOST: f32 = 1280.0;

thread_local! {
    static OPEN: RefCell<Vec<(isize, String)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
pub struct Kinds {
    pub all: Vec<(Family, Vec<&'static Format>)>,
    pub need: Vec<(&'static Format, Vec<&'static Pack>)>,
}

pub enum Told {
    Own(std::result::Result<Own, String>),
    Kinds(Kinds),
    Frame { frame: Frame, at: f64, run: u32 },
    NoPicture,
    Strip(usize, Frame),
    Played(u32),
    Turn(bool),
    Coming(u32, Coming),
    Progress(Step, f32),
    Ended(std::result::Result<(PathBuf, (u64, u64)), No>),
}

#[derive(Clone)]
pub struct Tell {
    to: Sender<Told>,
    hwnd: isize,
}

impl Tell {
    fn give(&self, t: Told) -> std::result::Result<(), Told> {
        self.to.send(t).map_err(|e| e.0)?;
        let _ = unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_TOLD, WPARAM(0), LPARAM(0)) };
        Ok(())
    }

    pub fn say(&self, t: Told) {
        let _ = self.give(t);
    }

    #[cfg(test)]
    pub fn to_test() -> (Tell, Receiver<Told>) {
        let (to, hear) = channel();
        (Tell { to, hwnd: 0 }, hear)
    }
}

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    tx: EventSender,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    file: PathBuf,
    view: View,
    hits: Vec<(RectF, Hit)>,
    tell: Tell,
    hear: Receiver<Told>,
    reel: Option<Arc<Reel>>,
    stills: Option<Stills>,
    play: Option<Play>,
    runs: u32,
    looks: u32,
    muted: Arc<AtomicBool>,
    waiting: Arc<AtomicU32>,
    gone: Arc<AtomicBool>,
    stop: Option<Arc<AtomicBool>>,
    turns: Turns,
    finger: Option<((f32, f32), f32, bool)>,
    tracking: bool,
    scale: f32,
    accent: Rgba,
}

pub fn open(dev: &RenderDevice, file: &str, accent: Rgba, tx: &EventSender) {
    let has = |file: &str| OPEN.with_borrow(|o| o.iter().find(|(_, f)| f.eq_ignore_ascii_case(file)).map(|(h, _)| *h));
    if has(file).is_none()
        && let Err(e) = create(dev, file, accent, tx)
    {
        log::debug(&format!("film window failed: {e}"));
    }
    let Some(h) = has(file) else { return };
    let hwnd = HWND(h as *mut _);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
    raise(hwnd);
}

fn create(dev: &RenderDevice, file: &str, accent: Rgba, tx: &EventSender) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hIconSm: LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let title = format!("{} - {}", file_name(file), tr("Video editor"));
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, &HSTRING::from(title), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, START_W as i32, START_H as i32, None, None, Some(instance.into()), None)?;
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        crate::window::fit::open(hwnd, (START_W, START_H), scale);
        glass(hwnd, false);
        let win = Win::new(hwnd, dev.clone(), scale, file, accent, tx.clone())?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        OPEN.with_borrow_mut(|o| o.push((hwnd.0 as isize, file.to_string())));
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        if let Some(w) = state(hwnd) {
            w.layout();
            w.read();
        }
    }
    Ok(())
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCDESTROY {
        let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
        if !p.is_null() {
            let win = unsafe { Box::from_raw(p) };
            win.gone.store(true, Ordering::Relaxed);
        }
        OPEN.with_borrow_mut(|o| o.retain(|(h, _)| *h != hwnd.0 as isize));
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
    fn new(hwnd: HWND, dev: RenderDevice, scale: f32, file: &str, accent: Rgba, tx: EventSender) -> Result<Win> {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let content = c.CreateSpriteVisual()?;
        target.SetRoot(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        let (to, hear) = channel();
        let tell = Tell { to, hwnd: hwnd.0 as isize };
        let told = tell.clone();
        let turns = Turns::start(tell.hwnd, move |on| told.say(Told::Turn(on)));
        Ok(Win {
            hwnd,
            _target: target,
            content,
            surface,
            dev,
            tx,
            text: TextCache::default(),
            file: PathBuf::from(file),
            view: View::new(file_name(file)),
            hits: Vec::new(),
            tell,
            hear,
            reel: None,
            stills: None,
            play: None,
            runs: 0,
            looks: 0,
            muted: Arc::default(),
            waiting: Arc::default(),
            gone: Arc::default(),
            stop: None,
            turns,
            finger: None,
            tracking: false,
            scale,
            accent,
        })
    }

    fn read(&self) {
        let (file, tell, gone, tx) = (self.file.clone(), self.tell.clone(), self.gone.clone(), self.tx.clone());
        net::spawn("film-open", move || {
            let known = if super::can_edit() { own(&file) } else { Err(trf("{} is needed for it", &[&"FFmpeg"])) };
            let own = known.as_ref().ok().cloned();
            tell.say(Told::Own(known));
            let Some(own) = own else { return };
            tell.say(Told::Kinds(super::kinds(&file, &own)));
            if super::learn(&file, &gone, tx) {
                tell.say(Told::Kinds(super::kinds(&file, &own)));
            }
        });
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_TOLD => self.listen(),
            WM_SIZE if wparam.0 as u32 == SIZE_MINIMIZED => {
                self.pause();
                self.turns.say(Say::Away);
            }
            WM_HUSH => self.pause(),
            WM_SIZE => {
                self.layout();
                self.ask_still();
            }
            WM_DPICHANGED => {
                self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
                let r = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
                let which = match self.view.arrows() {
                    Some((0, 0)) => IDC_SIZEALL,
                    Some((_, 0)) => IDC_SIZEWE,
                    Some((0, _)) => IDC_SIZENS,
                    Some((x, y)) if x == y => IDC_SIZENWSE,
                    Some(_) => IDC_SIZENESW,
                    None => IDC_ARROW,
                };
                unsafe {
                    SetCursor(LoadCursorW(None, which).ok());
                }
                return Some(LRESULT(1));
            }
            WM_KEYDOWN => return self.on_key(VIRTUAL_KEY(wparam.0 as u16)).then_some(LRESULT(0)),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (at, raw) = self.places(lparam);
                self.finger = None;
                (self.view.ptr, self.view.raw) = (Pointer { at: Some(at), down: true }, Some(raw));
                unsafe {
                    SetCapture(self.hwnd);
                }
                if let Some(what) = self.view.press(raw) {
                    self.act(what);
                } else if touch::from_finger() {
                    self.finger = Some((at, at.1, false));
                } else {
                    self.on_down(at);
                }
                self.redraw();
            }
            WM_MOUSEMOVE if self.view.grab.is_some() => {
                let (at, raw) = self.places(lparam);
                (self.view.ptr.at, self.view.raw) = (Some(at), Some(raw));
                let what = self.view.drag(raw);
                self.act(what);
            }
            WM_MOUSEMOVE if self.finger.is_some() => {
                let ((x, y), _) = self.places(lparam);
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
            WM_MOUSEMOVE => {
                let (at, raw) = self.places(lparam);
                self.on_hover(at, raw);
            }
            WM_LBUTTONUP => {
                let finger = self.finger.take();
                let what = self.view.release();
                self.view.ptr.down = false;
                unsafe {
                    let _ = ReleaseCapture();
                }
                if touch::from_finger() {
                    (self.view.ptr, self.view.raw) = (Pointer::default(), None);
                }
                if let Some((at, _, false)) = finger {
                    self.on_down(at);
                }
                self.act(what);
                self.redraw();
            }
            WM_CAPTURECHANGED => {
                self.finger = None;
                self.view.grab = None;
                self.view.ptr.down = false;
                self.redraw();
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                (self.view.ptr, self.view.raw) = (Pointer::default(), None);
                self.redraw();
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
                if self.view.ptr.at.is_some_and(|(x, _)| x > self.view.size.0 - SIDE_W) {
                    self.view.scroll -= delta / 120.0 * WHEEL_STEP;
                    self.redraw();
                } else {
                    self.step(delta < 0.0);
                }
            }
            WM_TIMER if wparam.0 == TIMER_LOOK => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_LOOK);
                }
                self.look();
            }
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn places(&self, lparam: LPARAM) -> ((f32, f32), (f32, f32)) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32 / self.scale;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale;
        ((if crate::i18n::rtl() { self.view.size.0 - x } else { x }, y), (x, y))
    }

    fn under(&self, at: Option<(f32, f32)>) -> Option<usize> {
        let (x, y) = at?;
        self.hits.iter().rposition(|(r, _)| r.contains(x, y))
    }

    fn on_hover(&mut self, at: (f32, f32), raw: (f32, f32)) {
        if touch::from_finger() {
            return;
        }
        if !self.tracking {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
        }
        let was = (self.under(self.view.ptr.at), self.view.arrows());
        (self.view.ptr.at, self.view.raw) = (Some(at), Some(raw));
        if (self.under(Some(at)), self.view.arrows()) != was {
            self.redraw();
        }
    }

    fn on_down(&mut self, at: (f32, f32)) {
        let Some(i) = self.under(Some(at)) else { return };
        let hit = self.hits[i].1;
        let v = &mut self.view;
        match hit {
            Hit::Play => return self.toggle(),
            Hit::Begin => v.begin_here(),
            Hit::End => v.end_here(),
            Hit::Goal(g) => v.set_goal(g),
            Hit::Side(s) => v.set_side(s),
            Hit::Shape(i) => v.set_shape(i),
            Hit::Turn(right) => v.turn_to(right),
            Hit::Mirror => v.flip(),
            Hit::Sound => {
                v.set_silent();
                self.muted.store(v.silent, Ordering::Relaxed);
                self.tell_heard();
            }
            Hit::Exact => v.set_exact(),
            Hit::Into(f) => v.set_into(f),
            Hit::Reset => {
                v.reset();
                self.muted.store(false, Ordering::Relaxed);
                self.tell_heard();
            }
            Hit::Save => return self.save(),
            Hit::Stop => {
                if let Some(s) = &self.stop {
                    s.store(true, Ordering::Relaxed);
                }
            }
            Hit::Folder | Hit::Open => {
                if let Some((file, _)) = &v.made {
                    let file = file.to_string_lossy();
                    if hit == Hit::Open { system::open(&file) } else { show_in_folder(&file) }
                }
                return;
            }
        }
        self.look_soon();
        self.redraw();
        if matches!(hit, Hit::Turn(_)) {
            self.ask_still();
        }
    }

    fn on_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        match key {
            VK_SPACE => self.toggle(),
            VK_LEFT | VK_RIGHT => self.step(key == VK_RIGHT),
            VK_S | VK_RETURN if ctrl => self.save(),
            VK_ESCAPE => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => return false,
        }
        true
    }

    fn act(&mut self, what: Do) {
        match what {
            Do::Nothing => {}
            Do::Show => {
                self.look_soon();
                self.redraw();
            }
            Do::Seek => {
                self.stop_playing();
                self.ask_still();
                self.look_soon();
                self.redraw();
            }
            Do::Toggle => self.toggle(),
        }
    }

    fn listen(&mut self) {
        while let Ok(t) = self.hear.try_recv() {
            match t {
                Told::Own(Ok(own)) => self.begin(own),
                Told::Kinds(kinds) => self.view.kinds = kinds,
                Told::Own(Err(why)) => self.view.trouble = Some(why),
                Told::Frame { frame, at, run } => {
                    if run != 0 {
                        self.waiting.fetch_sub(1, Ordering::Relaxed);
                    }
                    if run != self.play.as_ref().map_or(0, |p| p.run) {
                        continue;
                    }
                    if run != 0 {
                        self.view.at = at;
                    }
                    if let Ok(b) = upload_pbgra(&self.dev, frame.size.0, frame.size.1, &frame.px) {
                        (self.view.frame, self.view.blind) = (Some(b), false);
                    }
                }
                Told::NoPicture => {
                    self.stop_playing();
                    self.view.blind = self.view.frame.is_none();
                }
                Told::Strip(i, frame) => self.view.strip[i] = upload_pbgra(&self.dev, frame.size.0, frame.size.1, &frame.px).ok(),
                Told::Played(run) => {
                    if self.play.as_ref().is_some_and(|p| p.run == run) {
                        self.stop_playing();
                        let to = self.view.to;
                        self.view.go_to(to);
                        self.ask_still();
                    }
                }
                Told::Turn(true) => {
                    if !self.view.playing {
                        self.toggle();
                    }
                }
                Told::Turn(false) => self.rest(),
                Told::Coming(of, coming) => {
                    if of == self.looks {
                        self.view.coming = Some(coming);
                    }
                }
                Told::Progress(step, p) => {
                    if let Some(now) = &mut self.view.job {
                        *now = (step, p);
                    }
                }
                Told::Ended(done) => self.ended(done),
            }
        }
        self.redraw();
    }

    fn begin(&mut self, own: Own) {
        let Some((program, _)) = ffmpeg::programs() else { return };
        self.view.take(own.clone());
        let reel = Arc::new(Reel::new(program, self.file.clone(), own));
        self.stills = Some(Stills::start(reel.clone(), self.tell.clone()));
        self.redraw();
        let h = (54.0 * self.scale).round();
        let k = h / reel.own.h as f32;
        let even = |v: f32| ((v / 2.0).round() as u32 * 2).max(2);
        sight::strip(reel.clone(), (even(reel.own.w as f32 * k), even(h)), self.gone.clone(), self.tell.clone());
        self.reel = Some(reel);
        self.ask_still();
        self.look();
    }

    fn ask_still(&self) {
        if let (Some(s), None) = (&self.stills, &self.play) {
            s.ask(self.view.at, self.view.wanted(self.scale, STILL_MOST));
        }
    }

    fn stop_playing(&mut self) {
        self.turns.say(Say::Still);
        self.hold();
    }

    fn hold(&mut self) {
        self.play = None;
        self.view.playing = false;
    }

    fn pause(&mut self) {
        self.turns.say(Say::Still);
        self.rest();
    }

    fn rest(&mut self) {
        if self.play.is_some() {
            self.hold();
            self.ask_still();
            self.redraw();
        }
    }

    fn tell_heard(&self) {
        if self.play.is_some() {
            let heard = !self.muted.load(Ordering::Relaxed) && self.reel.as_ref().is_some_and(|r| r.own.sound.is_some());
            self.turns.say(Say::Plays { heard });
        }
    }

    fn toggle(&mut self) {
        if self.view.playing {
            return self.pause();
        }
        let Some(reel) = self.reel.clone().filter(|_| self.view.job.is_none()) else { return };
        let v = &mut self.view;
        if v.at < v.from - 0.05 || v.at >= v.to - 0.08 {
            v.at = v.from;
        }
        v.playing = true;
        self.runs += 1;
        let asked = Asked { from: v.at, to: v.to, size: v.wanted(self.scale, PLAY_MOST), muted: self.muted.clone(), waiting: self.waiting.clone() };
        self.play = Some(Play::start(reel, asked, self.runs, self.tell.clone()));
        self.tell_heard();
        let others: Vec<isize> = OPEN.with_borrow(|o| o.iter().map(|(h, _)| *h).filter(|h| *h != self.hwnd.0 as isize).collect());
        for h in others {
            let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_HUSH, WPARAM(0), LPARAM(0)) };
        }
        self.redraw();
    }

    fn step(&mut self, on: bool) {
        let Some(reel) = &self.reel else { return };
        let one = 1.0 / reel.own.fps.clamp(1.0, 240.0);
        self.stop_playing();
        let at = self.view.at + if on { one } else { -one };
        self.view.go_to(at);
        self.ask_still();
        self.redraw();
    }

    fn look_soon(&self) {
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_LOOK, LOOK_MS, None);
        }
    }

    fn look(&mut self) {
        let Some(own) = self.view.own.clone() else { return };
        self.looks += 1;
        let (file, wish, into, no, tell) = (self.file.clone(), self.view.wish(), self.view.into, self.looks, self.tell.clone());
        net::spawn("film-coming", move || tell.say(Told::Coming(no, super::coming_into(&file, &own, &wish, into))));
    }

    fn save(&mut self) {
        if !self.view.can_save() {
            return;
        }
        self.pause();
        (self.view.job, self.view.made, self.view.failed) = (Some((Step::Converting, 0.0)), None, None);
        let stop = convert::begin(false);
        self.stop = Some(stop.clone());
        let (file, wish, to, tell, tx) = (self.file.clone(), self.view.wish(), self.view.save_as(), self.tell.clone(), self.tx.clone());
        net::spawn("film-make", move || {
            let last = Mutex::new((Step::Converting, 0));
            let say = |step: Step, p: f32| {
                let now = (step, (p * 200.0) as u32);
                if std::mem::replace(&mut *last.lock().unwrap_or_else(|e| e.into_inner()), now) != now {
                    tell.say(Told::Progress(step, p));
                }
            };
            let done = save(&file, &wish, to, &stop, &say);
            convert::over(&stop);
            if let Err(Told::Ended(done)) = tell.give(Told::Ended(done)) {
                announce(&done, &tx);
            }
        });
        self.redraw();
    }

    fn ended(&mut self, done: std::result::Result<(PathBuf, (u64, u64)), No>) {
        (self.view.job, self.stop) = (None, None);
        if let Some(own) = self.view.own.clone().filter(|_| !self.view.kinds.need.is_empty()) {
            let (file, tell) = (self.file.clone(), self.tell.clone());
            net::spawn("film-kinds", move || tell.say(Told::Kinds(super::kinds(&file, &own))));
        }
        if unsafe { GetForegroundWindow() } != self.hwnd {
            announce(&done, &self.tx);
        }
        match done {
            Ok(made) => self.view.made = Some(made),
            Err(No::Stopped) => {}
            Err(No::Pointless(why) | No::Cannot(why)) => self.view.failed = Some(why),
        }
    }

    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let (pw, ph) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if let Err(e) = self.resize(pw, ph) {
            log::debug(&format!("film window resize failed: {e}"));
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
                log::debug(&format!("film window draw failed: {e}"));
            }
            if !self.view.clamp_scroll() {
                break;
            }
        }
        self.hits = hits;
    }
}

fn announce(done: &std::result::Result<(PathBuf, (u64, u64)), No>, tx: &EventSender) {
    let news = match done {
        Ok((file, _)) => super::News::Made(file.to_string_lossy().into_owned()),
        Err(No::Pointless(why) | No::Cannot(why)) => super::News::Unmade(why.clone()),
        Err(No::Stopped) => return,
    };
    tx.send(AppEvent::Tool(News::Film(news)));
}

pub fn theme(accent: Rgba) -> Theme {
    Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
}
