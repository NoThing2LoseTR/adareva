use crate::i18n::{tr, trf};
use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromRect};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, LoadIconW,
    MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_NCDESTROY, WM_SIZE, WNDCLASSEXW, WS_CAPTION, WS_EX_NOREDIRECTIONBITMAP,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::identity::Outcome;
use super::install;
use super::others::{self, Found};
use crate::config::{Rgba, Theme};
use crate::layout::RectF;
use crate::log;
use crate::render::device::RenderDevice;
use crate::settings::widgets::{self, switch};
use crate::settings::window::{aurora, glass, raise};
use crate::tools::filee::engine;
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::winver;

const CLASS: PCWSTR = w!("AdarevaSetup");
const W: f32 = 520.0;
const H: f32 = 372.0;
const PAD: f32 = 28.0;
const LINE: f32 = 18.0;
const CARD_STEP: f32 = 72.0;
const USUAL_SCREEN: f32 = 900.0;
const ZOOM_MOST: f32 = 1.35;
const SHARE_MOST: f32 = 0.9;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const WM_DONE: u32 = WM_APP + 1;
const WM_LEAVE: u32 = WM_APP + 2;
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const INK: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

fn faint(a: u8) -> Rgba {
    Rgba(0xFF, 0xFF, 0xFF, a)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Install { dir: PathBuf, notifications: bool, others: Vec<(Found, bool)>, there: Option<String> },
    Remove { dir: PathBuf, data: bool },
    Busy(&'static str),
    Done(String, String),
    Trouble(String),
}

impl Page {
    pub fn install() -> Page {
        Self::install_on(winver::build())
    }

    pub fn install_on(build: u32) -> Page {
        if build < winver::WINDOWS_11 {
            return Page::Trouble(tr("Adareva needs Windows 11.").into());
        }
        let found = std::thread::spawn(others::find).join().unwrap_or_default();
        let others = found.into_iter().map(|f| (f, true)).collect();
        Page::Install { dir: install::default_dir(), notifications: true, others, there: install::version() }
    }

    pub fn remove(dir: PathBuf) -> Page {
        Page::Remove { dir, data: false }
    }

    fn height(&self) -> f32 {
        match self {
            Page::Install { others, .. } => H + others.len() as f32 * CARD_STEP,
            _ => H,
        }
    }

    fn button(&self) -> Option<&'static str> {
        match self {
            Page::Install { there, .. } => Some(match there.as_deref().map(|v| versus(VERSION, v)) {
                None => tr("Install"),
                Some(Ordering::Greater) => tr("Update"),
                Some(Ordering::Equal) => tr("Install again"),
                Some(Ordering::Less) => tr("Install anyway"),
            }),
            Page::Remove { .. } => Some(tr("Remove")),
            Page::Busy(_) => None,
            Page::Done(..) | Page::Trouble(_) => Some(tr("Close")),
        }
    }
}

const VERSION: &str = env!("ADAREVA_VERSION");

fn versus(a: &str, b: &str) -> Ordering {
    if b.starts_with(char::is_alphabetic) {
        return Ordering::Greater;
    }
    if a.starts_with("0.0") && b.starts_with("0.9.") {
        return Ordering::Greater;
    }
    let parts = |v: &str| v.trim().split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a).cmp(&parts(b))
}

fn versions(there: Option<&str>) -> String {
    match there {
        None => trf("Version {}", &[&VERSION]),
        Some(v) => match versus(VERSION, v) {
            Ordering::Greater => trf("Version {}. On this PC: {}", &[&VERSION, &v]),
            Ordering::Equal => trf("Version {}. It is on this PC already", &[&VERSION]),
            Ordering::Less => trf("Version {}. This PC has a newer one: {}", &[&VERSION, &v]),
        },
    }
}

fn install_all(dir: &std::path::Path, notifications: bool, others: &[(Found, bool)], say: &dyn Fn(Page)) -> Page {
    let converter = others.iter().any(|(f, _)| f.what == others::Other::Filee);
    let done = install::install(dir, notifications, converter, &|| say(Page::Busy(tr("Installing. Windows asks for your permission for notifications…"))));
    if done.is_err() {
        return installed_page(done);
    }
    let gone: Vec<std::result::Result<&str, String>> = others.iter().filter(|(_, go)| *go).map(|(f, _)| others::remove(f, dir).map(|_| f.what.name())).collect();
    with_removed(installed_page(done), &gone, converter)
}

fn with_removed(page: Page, gone: &[std::result::Result<&str, String>], converter: bool) -> Page {
    let Page::Done(title, mut text) = page else { return page };
    let names: Vec<&str> = gone.iter().filter_map(|g| g.as_ref().ok().copied()).collect();
    if !names.is_empty() {
        text = format!("{text}\n\n{}", trf("Removed: {}.", &[&names.join(", ")]));
    }
    for why in gone.iter().filter_map(|g| g.as_ref().err()) {
        text = format!("{text}\n\n{why}");
    }
    if converter {
        text = format!("{text}\n\n{}", trf("Adareva is getting its converter in the background, only this once ({} MB).", &[&engine::MB]));
    }
    Page::Done(title, text)
}

fn installed_page(done: std::result::Result<Option<Outcome>, String>) -> Page {
    let how = tr("Rest the pointer on the island at the top of the screen to open it. It starts with Windows; that and everything else is in its Settings.");
    let later = |why: &str| format!("{how}\n\n{}", trf("Notifications aren't set up: {}. You can do it later in the Notifications tab.", &[&why]));
    let running = || trf("Adareva {} is running", &[&VERSION]);
    match done {
        Ok(None | Some(Outcome::Done)) => Page::Done(running(), how.into()),
        Ok(Some(Outcome::Declined)) => Page::Done(running(), later(tr("permission wasn't given"))),
        Ok(Some(Outcome::Failed(e))) => Page::Done(running(), later(e.trim().trim_end_matches('.'))),
        Err(e) => Page::Trouble(e),
    }
}

fn removed_page(done: std::result::Result<(), String>, data: bool) -> Page {
    match done {
        Ok(()) if data => Page::Done(tr("Adareva is removed").into(), tr("Its settings and history are gone too.").into()),
        Ok(()) => Page::Done(tr("Adareva is removed").into(), tr("Its settings are kept for the next time.").into()),
        Err(e) => Page::Trouble(e),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Main,
    Folder,
    Switch,
    Other(usize),
}

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    page: Page,
    height: f32,
    hits: Vec<(RectF, Hit)>,
    scale: f32,
    done: (Sender<Page>, Receiver<Page>),
}

pub fn show(page: Page) -> std::result::Result<(), String> {
    run(page).map_err(|e| {
        let text = HSTRING::from(format!("{}\n{}", tr("The window couldn't be opened."), e.message()));
        unsafe { MessageBoxW(None, &text, w!("Adareva"), MB_OK | MB_ICONERROR) };
        e.to_string()
    })
}

fn run(page: Page) -> Result<()> {
    let _queue = crate::ui_thread()?;
    let hwnd = create(page)?;
    raise(hwnd);
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn create(page: Page) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon,
            hIconSm: icon,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let title = HSTRING::from(if matches!(page, Page::Remove { .. }) { tr("Remove Adareva") } else { tr("Adareva Setup") });
        let work = work_area(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, &title, STYLE, work.left, work.top, W as i32, H as i32, None, None, Some(instance.into()), None)?;
        let dpi = GetDpiForWindow(hwnd);
        let scale = scale(&work, dpi, page.height());
        let (w, h) = outer(scale, dpi, page.height());
        let _ = SetWindowPos(hwnd, None, (work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        glass(hwnd, false);
        let win = Win::new(hwnd, page, scale)?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        if let Some(w) = state(hwnd) {
            w.layout();
        }
        Ok(hwnd)
    }
}

fn work_area(screen: HMONITOR) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(screen, &mut info) };
    info.rcWork
}

fn scale(work: &RECT, dpi: u32, height: f32) -> f32 {
    let windows = dpi.max(96) as f32 / 96.0;
    let tall = (work.bottom - work.top) as f32;
    let zoom = (tall / windows / USUAL_SCREEN).clamp(1.0, ZOOM_MOST);
    (windows * zoom).min((tall * SHARE_MOST / height).max(windows))
}

fn outer(scale: f32, dpi: u32, height: f32) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: (W * scale).round() as i32, bottom: (height * scale).round() as i32 };
    let _ = unsafe { AdjustWindowRectExForDpi(&mut r, STYLE, false, WS_EX_NOREDIRECTIONBITMAP, dpi) };
    (r.right - r.left, r.bottom - r.top)
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let usual = || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_NCDESTROY => {
            let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
            if !p.is_null() {
                drop(unsafe { Box::from_raw(p) });
            }
            usual()
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_LEAVE => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN if state(hwnd).and_then(|w| w.hit_at(lparam)) == Some(Hit::Folder) => {
            let picked = pick_folder(hwnd);
            if let (Some(w), Ok(dir)) = (state(hwnd), picked) {
                w.set_folder(install::folder_in(&dir));
            }
            LRESULT(0)
        }
        _ => state(hwnd).and_then(|w| w.handle(msg, wparam, lparam)).unwrap_or_else(usual),
    }
}

fn pick_folder(owner: HWND) -> Result<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(&HSTRING::from(tr("Where Adareva goes")))?;
        dialog.Show(Some(owner))?;
        let p = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(p.to_string().unwrap_or_default());
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(path)
    }
}

impl Win {
    fn new(hwnd: HWND, page: Page, scale: f32) -> Result<Win> {
        let dev = RenderDevice::new()?;
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let content = c.CreateSpriteVisual()?;
        target.SetRoot(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        let height = page.height();
        Ok(Win { hwnd, _target: target, content, surface, dev, text: TextCache::default(), page, height, hits: Vec::new(), scale, done: channel() })
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE => self.layout(),
            WM_DPICHANGED => {
                let dpi = (wparam.0 & 0xFFFF) as u32;
                let r = unsafe { &*(lparam.0 as *const RECT) };
                self.scale = scale(&work_area(unsafe { MonitorFromRect(r, MONITOR_DEFAULTTONEAREST) }), dpi, self.height);
                let (w, h) = outer(self.scale, dpi, self.height);
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_LBUTTONDOWN => match self.hit_at(lparam) {
                Some(Hit::Main) => self.go(),
                Some(Hit::Switch) => self.flip(),
                Some(Hit::Other(i)) => self.flip_other(i),
                _ => {}
            },
            WM_KEYDOWN => match VIRTUAL_KEY(wparam.0 as u16) {
                VK_RETURN => self.go(),
                VK_ESCAPE => self.close(),
                _ => return None,
            },
            WM_DONE => {
                if let Ok(page) = self.done.1.try_recv() {
                    let working = matches!(page, Page::Busy(_));
                    self.page = page;
                    self.redraw();
                    if !working {
                        raise(self.hwnd);
                    }
                }
            }
            WM_CLOSE => self.close(),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn close(&self) {
        if !matches!(self.page, Page::Busy(_)) {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_LEAVE, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn hit_at(&self, lparam: LPARAM) -> Option<Hit> {
        let x = (lparam.0 & 0xFFFF) as i16 as f32 / self.scale;
        let x = if crate::i18n::rtl() { W - x } else { x };
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale;
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }

    fn set_folder(&mut self, to: PathBuf) {
        if let Page::Install { dir, .. } = &mut self.page {
            *dir = to;
            self.redraw();
        }
    }

    fn flip(&mut self) {
        match &mut self.page {
            Page::Install { notifications: on, .. } | Page::Remove { data: on, .. } => *on = !*on,
            _ => return,
        }
        self.redraw();
    }

    fn flip_other(&mut self, i: usize) {
        if let Page::Install { others, .. } = &mut self.page {
            if let Some((_, go)) = others.get_mut(i) {
                *go = !*go;
            }
            self.redraw();
        }
    }

    fn go(&mut self) {
        match self.page.clone() {
            Page::Install { dir, notifications, others, .. } => {
                let more = others.iter().any(|(_, go)| *go);
                let busy = tr(if more { k!("Installing, then removing the others. Windows may ask for your permission…") } else { k!("Installing…") });
                self.work(busy, move |say| install_all(&dir, notifications, &others, say));
            }
            Page::Remove { dir, data } => self.work(tr("Removing. Windows may ask for your permission…"), move |_| removed_page(install::uninstall(&dir, data), data)),
            Page::Busy(_) => {}
            Page::Done(..) | Page::Trouble(_) => self.close(),
        }
    }

    fn work(&mut self, busy: &'static str, job: impl FnOnce(&dyn Fn(Page)) -> Page + Send + 'static) {
        self.page = Page::Busy(busy);
        self.redraw();
        let (done, to) = (self.done.0.clone(), self.hwnd.0 as isize);
        crate::net::spawn("setup", move || {
            let say = move |page: Page| {
                let _ = done.send(page);
                unsafe {
                    let _ = PostMessageW(Some(HWND(to as *mut _)), WM_DONE, WPARAM(0), LPARAM(0));
                }
            };
            say(job(&say));
        });
    }

    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        if let Err(e) = self.resize(r.right.max(1) as f32, r.bottom.max(1) as f32) {
            log::debug(&format!("setup resize failed: {e}"));
        }
        self.redraw();
    }

    fn resize(&mut self, w: f32, h: f32) -> Result<()> {
        self.surface = self.dev.create_surface(w, h)?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: w, y: h })
    }

    fn redraw(&mut self) {
        let mut hits = Vec::new();
        let blur = crate::render::blur_behind();
        let res = draw_on(&self.surface, &self.dev.dwrite, &self.text, &theme(), self.scale, |p| {
            if crate::i18n::rtl() {
                p.mirror(W);
            }
            if !blur {
                aurora(p, W, self.height);
            }
            draw(p, &self.page, self.height, &mut hits);
        });
        if let Err(e) = res {
            log::debug(&format!("setup draw failed: {e}"));
        }
        self.hits = hits;
    }
}

fn theme() -> Theme {
    let accent = Theme::default().accent;
    Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
}

fn draw(p: &mut Painter, page: &Page, height: f32, hits: &mut Vec<(RectF, Hit)>) {
    let there = if let Page::Install { there, .. } = page { there.as_deref() } else { None };
    let old = there.is_some_and(|v| versus(VERSION, v) != Ordering::Greater);
    draw_head(p, &versions(there), old);
    let body = RectF { x: PAD, y: 100.0, w: W - 2.0 * PAD, h: height - 100.0 - 76.0 };
    match page {
        Page::Install { dir, notifications, others, .. } => {
            draw_folder(p, RectF { h: 64.0, ..body }, &dir.to_string_lossy(), hits);
            let r = RectF { y: body.y + CARD_STEP, h: 64.0, ..body };
            draw_switch(p, r, tr("Notifications in the island"), tr("Windows asks for your permission once"), *notifications, Hit::Switch, hits);
            for (i, (found, go)) in others.iter().enumerate() {
                let r = RectF { y: r.y + (i + 1) as f32 * CARD_STEP, ..r };
                draw_switch(p, r, &trf("Remove {}", &[&found.what.name()]), found.what.instead(), *go, Hit::Other(i), hits);
            }
            note(p, height, if old { tr("If you downloaded a newer one, open that file instead.") } else { tr("It starts with Windows, for this account only.") });
        }
        Page::Remove { dir, data } => {
            draw_text(p, body, tr("Remove Adareva from this PC?"), &trf("It is in {}", &[&dir.display()]));
            let r = RectF { y: body.y + 84.0, h: 64.0, ..body };
            draw_switch(p, r, tr("Delete settings and history too"), tr("Clipboard history, screenshots and wallpapers"), *data, Hit::Switch, hits);
        }
        Page::Busy(what) => draw_text(p, body, tr("One moment"), what),
        Page::Done(title, text) => draw_text(p, body, title, text),
        Page::Trouble(text) => draw_text(p, body, tr("That didn't work"), text),
    }
    if let Some(label) = page.button() {
        let st = TextStyle { size: 13.5, weight: 700, color: INK, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(label, &st).ceil() + 40.0).max(116.0);
        let b = RectF { x: W - PAD - w, y: height - 60.0, w, h: 36.0 };
        let accent = p.theme.accent;
        p.round_rect(b, 18.0, accent);
        p.text(label, b, &st);
        hits.push((b, Hit::Main));
    }
}

fn draw_head(p: &mut Painter, versions: &str, mind: bool) {
    let accent = p.theme.accent;
    p.round_rect(RectF { x: PAD, y: 38.0, w: 46.0, h: 18.0 }, 9.0, Rgba(0, 0, 0, 0xFF));
    p.circle(PAD + 37.0, 47.0, 3.4, accent);
    let title = TextStyle { size: 22.0, weight: 700, color: WHITE, ..TextStyle::default() };
    p.text("Adareva", RectF { x: PAD + 60.0, y: 26.0, w: 240.0, h: 30.0 }, &title);
    let (weight, color) = if mind { (600, WHITE) } else { (400, faint(0x96)) };
    let sub = TextStyle { size: 12.0, weight, color, ..TextStyle::default() };
    p.text(versions, RectF { x: PAD + 60.0, y: 55.0, w: W - 2.0 * PAD - 60.0, h: 18.0 }, &sub);
}

fn draw_text(p: &mut Painter, r: RectF, title: &str, text: &str) {
    let t = TextStyle { size: 16.0, weight: 700, color: WHITE, ..TextStyle::default() };
    p.text(title, RectF { h: 24.0, ..r }, &t);
    let st = TextStyle { size: 13.0, color: faint(0xC0), ellipsis: false, ..TextStyle::default() };
    let mut y = r.y + 30.0;
    for part in text.lines() {
        let lines = (p.text_width(part, &st) * 1.04 / r.w).ceil().max(1.0);
        p.text(part, RectF { y, h: lines * LINE, ..r }, &st);
        y += lines * LINE;
    }
}

fn note(p: &mut Painter, height: f32, text: &str) {
    let st = TextStyle { size: 12.0, color: faint(0x96), ellipsis: false, ..TextStyle::default() };
    let w = W - 2.0 * PAD - 160.0;
    let lines = (p.text_width(text, &st) * 1.04 / w).ceil().clamp(1.0, 2.0);
    p.text(text, RectF { x: PAD, y: height - 42.0 - lines * LINE / 2.0, w, h: lines * LINE }, &st);
}

fn card(p: &mut Painter, r: RectF, label: &str, text: &str, room: f32) {
    widgets::card(p, r);
    let st = TextStyle { size: 13.5, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text(label, RectF { x: r.x + 18.0, y: r.y + 12.0, w: r.w - 36.0 - room, h: 20.0 }, &st);
    let st = TextStyle { size: 11.5, color: faint(0x96), ..TextStyle::default() };
    p.text(text, RectF { x: r.x + 18.0, y: r.y + 33.0, w: r.w - 36.0 - room, h: 18.0 }, &st);
}

fn draw_folder(p: &mut Painter, r: RectF, dir: &str, hits: &mut Vec<(RectF, Hit)>) {
    let st = TextStyle { size: 12.0, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
    let w = (p.text_width(tr("Change"), &st).ceil() + 28.0).max(78.0);
    card(p, r, tr("Folder"), dir, w + 12.0);
    let b = RectF { x: r.x + r.w - 18.0 - w, y: r.y + 17.0, w, h: 30.0 };
    p.round_rect(b, 15.0, faint(0x1C));
    p.text(tr("Change"), b, &st);
    hits.push((b, Hit::Folder));
}

fn draw_switch(p: &mut Painter, r: RectF, label: &str, text: &str, on: bool, hit: Hit, hits: &mut Vec<(RectF, Hit)>) {
    card(p, r, label, text, 60.0);
    switch(p, r.x + r.w - 18.0, r.y + r.h / 2.0, on);
    hits.push((r, hit));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::others::Other;

    fn hits(name: &str, page: &Page) -> Vec<Hit> {
        let mut hits = Vec::new();
        let h = page.height();
        crate::ui::painter::shot::speak();
        crate::ui::painter::shot::take(name, W as u32, h as u32, |p| {
            aurora(p, W, h);
            draw(p, page, h, &mut hits);
        });
        assert!(hits.iter().all(|(r, _)| r.x >= 0.0 && r.x + r.w <= W && r.y + r.h <= h));
        hits.into_iter().map(|(_, h)| h).collect()
    }

    #[test]
    fn it_is_large_enough_to_see_on_a_4k_screen() {
        let on = |w: i32, h: i32, dpi: u32| {
            let work = RECT { left: 0, top: 0, right: w, bottom: h };
            let k = scale(&work, dpi, H);
            (k, W * k / w as f32)
        };
        for h in [2088, 2160] {
            let (k, share) = on(3840, h, 144);
            assert!((k - 1.5 * ZOOM_MOST).abs() < 0.01 && share > 0.25, "{k} {share}");
        }
        assert!(on(3840, 2160, 96).1 > 0.18, "Windows at 100% on 4K");
        assert_eq!(on(1920, 1032, 120).0, 1.25);
        assert_eq!(on(1366, 728, 96).0, 1.0);
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let tall = H + 4.0 * CARD_STEP;
        assert!(tall * scale(&work, 96, tall) <= 1032.0 * SHARE_MOST);
    }

    #[test]
    fn all_that_became_of_it_has_room() {
        crate::ui::painter::shot::speak();
        let gone = [Ok("EarTrumpet"), Err(trf("{} is still there: permission wasn't given.", &[&"Filee"]))];
        let page = with_removed(installed_page(Ok(Some(Outcome::Declined))), &gone, true);
        let h = H + 2.0 * CARD_STEP;
        let Page::Done(_, text) = &page else { panic!() };
        crate::ui::painter::shot::take("setup-done-others", W as u32, h as u32, |p| {
            aurora(p, W, h);
            draw(p, &page, h, &mut Vec::new());
            let st = TextStyle { size: 13.0, ..TextStyle::default() };
            let lines: f32 = text.lines().map(|l| (p.text_width(l, &st) * 1.04 / (W - 2.0 * PAD)).ceil().max(1.0)).sum();
            assert!(100.0 + 30.0 + lines * LINE < h - 60.0, "{lines} lines");
        });
    }

    #[test]
    fn each_page_offers_what_can_be_done() {
        let dir = PathBuf::from(r"C:\Users\You\AppData\Local\Programs\Adareva");
        let install = |others: &[Other]| Page::Install { dir: dir.clone(), notifications: true, others: others.iter().map(|o| (Found::made_up(*o), true)).collect(), there: None };
        assert_eq!(hits("setup-install", &install(&[])), [Hit::Folder, Hit::Switch, Hit::Main]);
        for (name, there) in [("setup-update", "0"), ("setup-again", VERSION), ("setup-old", "99.0.0")] {
            let page = Page::Install { dir: dir.clone(), notifications: true, others: Vec::new(), there: Some(there.into()) };
            assert_eq!(hits(name, &page), [Hit::Folder, Hit::Switch, Hit::Main]);
        }
        let both = [Other::EarTrumpet, Other::Filee];
        assert_eq!(hits("setup-install-others", &install(&both)), [Hit::Folder, Hit::Switch, Hit::Other(0), Hit::Other(1), Hit::Main]);
        assert_eq!(hits("setup-remove", &Page::remove(dir)), [Hit::Switch, Hit::Main]);
        assert_eq!(hits("setup-busy", &Page::Busy("Installing…")), []);
        assert_eq!(hits("setup-done", &installed_page(Ok(Some(Outcome::Declined)))), [Hit::Main]);
        assert_eq!(hits("setup-ready", &installed_page(Ok(None))), [Hit::Main]);
    }

    #[test]
    fn an_old_file_opened_again_says_so() {
        assert_eq!(versus("1.7.2", "1.7.0"), Ordering::Greater);
        assert_eq!(versus("1.10.0", "1.9.9"), Ordering::Greater);
        assert_eq!(versus("1.7.0", "1.7.0"), Ordering::Equal);
        assert_eq!(versus("1.7.0", "1.7.2"), Ordering::Less);
        assert_eq!(versus("1.7.2.1", "1.7.2"), Ordering::Greater);
        assert_eq!(versus("1.7.2.1", "1.7.3"), Ordering::Less);
        assert_eq!(versus("3.0.0", "1.7.2.1"), Ordering::Greater);
        assert_eq!((versus("0.0", "0.9.6.2"), versus("0.0.1", "0.9.6"), versus("0.0.1", "0.0"), versus("0.0", "0.0.1")), (Ordering::Greater, Ordering::Greater, Ordering::Greater, Ordering::Less));
        assert!(VERSION.split('.').all(|n| n.parse::<u16>().is_ok()), "Cargo's + isn't shown: {VERSION}");
        let page = |there: Option<&str>| Page::Install { dir: PathBuf::new(), notifications: true, others: Vec::new(), there: there.map(String::from) };
        assert_eq!((versions(None), page(None).button()), (format!("Version {VERSION}"), Some("Install")));
        assert_eq!((versions(Some("0")), page(Some("0")).button()), (format!("Version {VERSION}. On this PC: 0"), Some("Update")));
        assert_eq!((versions(Some("Other 99.1")), page(Some("Other 99.1")).button()), (format!("Version {VERSION}. On this PC: Other 99.1"), Some("Update")));
        assert_eq!((versions(Some(VERSION)), page(Some(VERSION)).button()), (format!("Version {VERSION}. It is on this PC already"), Some("Install again")));
        assert_eq!((versions(Some("99.1")), page(Some("99.1")).button()), (format!("Version {VERSION}. This PC has a newer one: 99.1"), Some("Install anyway")));
        assert!(matches!(installed_page(Ok(None)), Page::Done(title, _) if title.contains(VERSION)), "which one runs now");
    }

    #[test]
    fn it_says_what_became_of_the_other_programs() {
        let shown = |gone: &[std::result::Result<&str, String>], converter| match with_removed(Page::Done("t".into(), "how".into()), gone, converter) {
            Page::Done(_, text) => text,
            _ => String::new(),
        };
        let page = |gone: &[_]| shown(gone, false);
        assert_eq!(page(&[]), "how");
        assert!(shown(&[Ok("Filee")], true).ends_with("Removed: Filee.\n\nAdareva is getting its converter in the background, only this once (180 MB)."));
        assert_eq!(page(&[Ok("EarTrumpet"), Ok("Filee")]), "how\n\nRemoved: EarTrumpet, Filee.");
        assert_eq!(page(&[Ok("EarTrumpet"), Err("Filee is still there.".into())]), "how\n\nRemoved: EarTrumpet.\n\nFilee is still there.");
        assert_eq!(with_removed(Page::Trouble("x".into()), &[Ok("Filee")], true), Page::Trouble("x".into()));
    }

    #[test]
    fn the_app_runs_even_without_notifications() {
        assert!(matches!(installed_page(Ok(Some(Outcome::Failed("no".into())))), Page::Done(_, t) if t.contains("no. You can do it later")));
        assert!(matches!(installed_page(Err("full".into())), Page::Trouble(t) if t == "full"));
    }

    #[test]
    fn an_older_windows_is_told_what_it_needs() {
        let told = tr("Adareva needs Windows 11.");
        for build in [0, 10240, 17763, 19045, 21999] {
            assert!(matches!(Page::install_on(build), Page::Trouble(t) if t == told), "{build}");
        }
    }

    #[test]
    fn windows_11_and_every_later_windows_can_install() {
        for build in [22000, 22631, 26100] {
            assert!(matches!(Page::install_on(build), Page::Install { notifications: true, .. }), "{build}");
        }
    }
}
