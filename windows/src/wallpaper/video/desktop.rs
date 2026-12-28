use std::sync::Once;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RedrawWindow, ScreenToClient};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EVENT_OBJECT_CREATE, EVENT_OBJECT_REORDER, EnumWindows, FindWindowExW, FindWindowW, GW_CHILD, GW_HWNDLAST,
    GW_HWNDNEXT, GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA, GetParent, GetWindow, GetWindowLongPtrW, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    HTTRANSPARENT, HWND_BOTTOM, IsWindow, IsWindowVisible, LWA_ALPHA, MA_NOACTIVATE, OBJID_WINDOW, PostMessageW, RegisterClassExW, SMTO_NORMAL, SW_HIDE, SW_SHOWNA,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW, SetLayeredWindowAttributes, SetParent, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WINEVENT_OUTOFCONTEXT, WM_DESTROY, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::i18n::either;
use crate::layout::RectI;
use crate::log;
use crate::taskbar::winwatch::class_of;

const CLASS: PCWSTR = w!("AdarevaVideo");
const ENDING: isize = 1;
const SPAWN_LAYER: u32 = 0x052C;

static ENGINE: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Raised { progman: HWND, icons: HWND, picture: HWND },
    Classic { picture: HWND },
}

impl Layer {
    fn parent(self) -> HWND {
        match self {
            Layer::Raised { progman, .. } => progman,
            Layer::Classic { picture } => picture,
        }
    }

    pub fn is_hidden(self) -> bool {
        matches!(self, Layer::Classic { picture } if !is_on(picture))
    }
}

fn is_on(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) }.as_bool()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Right(Layer),
    Covered(Layer),
    Making,
    Gone,
}

pub fn tell_to(engine: HWND) {
    ENGINE.store(engine.0 as isize, Ordering::Release);
}

pub fn forget(engine: HWND) {
    let _ = ENGINE.compare_exchange(engine.0 as isize, 0, Ordering::AcqRel, Ordering::Acquire);
}

pub fn is_there() -> bool {
    unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) }.is_ok_and(|progman| layer(progman).is_some())
}

pub fn find(into_worker: bool) -> Option<Layer> {
    let progman = unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) }.ok()?;
    let mut answer = 0usize;
    unsafe {
        let _ = SendMessageTimeoutW(progman, SPAWN_LAYER, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, Some(&mut answer));
    }
    let mut hidden = None;
    for _ in 0..20 {
        let there = layer(progman).map(|l| match l {
            Layer::Raised { picture, .. } if into_worker => Layer::Classic { picture },
            l => l,
        });
        if there.is_some_and(|l| !l.is_hidden()) {
            return there;
        }
        hidden = there;
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Some(l) = hidden {
        super::note(either("Windows videoların katmanını gizli bıraktı, açıldı", "Windows left the layer for the videos hidden, it was switched on"));
        show(l.parent());
        return hidden;
    }
    log::debug("video: no layer under the desktop icons");
    None
}

fn is_raised(progman: HWND) -> bool {
    unsafe { GetWindowLongW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 }
}

fn layer(progman: HWND) -> Option<Layer> {
    unsafe {
        if is_raised(progman) {
            let icons = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok()?;
            let picture = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).ok()?;
            return Some(Layer::Raised { progman, icons, picture });
        }
    }
    classic_picture().map(|picture| Layer::Classic { picture })
}

fn classic_picture() -> Option<HWND> {
    unsafe extern "system" fn each(top: HWND, lp: LPARAM) -> BOOL {
        let found = unsafe { &mut *(lp.0 as *mut Option<HWND>) };
        unsafe {
            if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
                *found = picture_behind(top);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut found: Option<HWND> = None;
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut Option<HWND> as isize));
    }
    found
}

fn picture_behind(top: HWND) -> Option<HWND> {
    let next = |after: HWND| {
        let mut at = after;
        for _ in 0..5000 {
            at = unsafe { GetWindow(at, GW_HWNDNEXT) }.ok()?;
            if class_of(at) == "WorkerW" {
                return Some(at);
            }
        }
        None
    };
    let size = |of: HWND| {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(of, &mut r) };
        i64::from(r.right - r.left) * i64::from(r.bottom - r.top)
    };
    let first = next(top)?;
    let least = size(top) / 2;
    let mut at = Some(first);
    for _ in 0..100 {
        let Some(h) = at else { break };
        if is_on(h) && size(h) >= least {
            return Some(h);
        }
        at = next(h);
    }
    Some(first)
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else { return };
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: module.into(),
                lpszClassName: CLASS,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                log::debug("video: window class not registered");
            }
        }
    });
}

pub fn host(layer: Layer, rect: RectI) -> Result<HWND> {
    register();
    let raised = matches!(layer, Layer::Raised { .. });
    let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
    if raised {
        ex |= WS_EX_LAYERED;
    }
    let hwnd = unsafe {
        let module = GetModuleHandleW(None)?;
        CreateWindowExW(ex, CLASS, PCWSTR::null(), WS_POPUP, rect.left, rect.top, rect.width(), rect.height(), None, None, Some(module.into()), None)?
    };
    if let Err(e) = place(hwnd, layer, rect) {
        destroy(hwnd);
        return Err(e);
    }
    Ok(hwnd)
}

pub fn look(layer: Layer, ours: &[(HWND, RectI)]) -> Place {
    let Ok(progman) = (unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) }) else { return Place::Gone };
    look_in(progman, layer, ours)
}

fn look_in(progman: HWND, layer: Layer, ours: &[(HWND, RectI)]) -> Place {
    let now = self::layer(progman);
    let in_place = ours.iter().all(|(h, _)| unsafe { IsWindow(Some(*h)).as_bool() && GetParent(*h).ok() == Some(layer.parent()) });
    if !in_place {
        return Place::Gone;
    }
    match (layer, now) {
        (Layer::Raised { progman: was, .. }, Some(now @ Layer::Raised { progman, icons, .. })) if was == progman => {
            let order = children(progman);
            let ours: Vec<HWND> = ours.iter().map(|(h, _)| *h).collect();
            if in_front(&order, icons, &ours, |h| class_of(h) == "WorkerW") { Place::Right(now) } else { Place::Covered(now) }
        }
        (Layer::Raised { progman: was, .. }, None) if was == progman && is_raised(progman) => Place::Making,
        (Layer::Classic { picture }, Some(Layer::Classic { picture: now } | Layer::Raised { picture: now, .. })) if picture == now && !layer.is_hidden() => Place::Right(layer),
        _ => Place::Gone,
    }
}

fn children(parent: HWND) -> Vec<HWND> {
    let mut out = Vec::new();
    unsafe {
        let mut next = GetWindow(parent, GW_CHILD).ok();
        while let Some(h) = next {
            if out.len() >= 200 || out.contains(&h) {
                break;
            }
            out.push(h);
            next = GetWindow(h, GW_HWNDNEXT).ok();
        }
    }
    out
}

fn in_front(order: &[HWND], icons: HWND, ours: &[HWND], picture: impl Fn(HWND) -> bool) -> bool {
    let at = |h: HWND| order.iter().position(|o| *o == h);
    let Some(icons) = at(icons) else { return false };
    let first_picture = order.iter().position(|o| picture(*o)).unwrap_or(order.len());
    ours.iter().all(|h| at(*h).is_some_and(|i| icons < i && i < first_picture))
}

pub fn lies_over(hwnd: HWND, rect: RectI) -> bool {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() && (r.left, r.top, r.right, r.bottom) == (rect.left, rect.top, rect.right, rect.bottom)
}

pub fn is_shown(hwnd: HWND) -> bool {
    unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 }
}

pub fn move_to(hwnd: HWND, layer: Layer, rect: RectI) {
    let mut at = POINT { x: rect.left, y: rect.top };
    unsafe {
        let _ = ScreenToClient(layer.parent(), &mut at);
        let _ = SetWindowPos(hwnd, None, at.x, at.y, rect.width(), rect.height(), SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

pub struct ShellWatch(HWINEVENTHOOK);

impl Drop for ShellWatch {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

pub fn watch_shell(layer: Layer) -> Option<ShellWatch> {
    unsafe {
        let mut pid = 0u32;
        let thread = GetWindowThreadProcessId(layer.parent(), Some(&mut pid));
        if thread == 0 || pid == 0 {
            return None;
        }
        let hook = SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_REORDER, None, Some(on_shell), pid, thread, WINEVENT_OUTOFCONTEXT);
        (!hook.is_invalid()).then_some(ShellWatch(hook))
    }
}

unsafe extern "system" fn on_shell(_: HWINEVENTHOOK, event: u32, _: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 && event != EVENT_OBJECT_REORDER {
        return;
    }
    let engine = ENGINE.load(Ordering::Acquire);
    if engine != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(engine as *mut _)), super::engine::WM_SHELL, WPARAM(0), LPARAM(0));
        }
    }
}

fn place(hwnd: HWND, layer: Layer, rect: RectI) -> Result<()> {
    let parent = layer.parent();
    unsafe {
        if let Layer::Raised { .. } = layer {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        }
        SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS).0 as isize);
        SetParent(hwnd, Some(parent))?;
        let mut at = POINT { x: rect.left, y: rect.top };
        let _ = ScreenToClient(parent, &mut at);
        match layer {
            Layer::Raised { icons, .. } => SetWindowPos(hwnd, Some(icons), at.x, at.y, rect.width(), rect.height(), SWP_NOACTIVATE | SWP_FRAMECHANGED)?,
            Layer::Classic { .. } => SetWindowPos(hwnd, None, at.x, at.y, rect.width(), rect.height(), SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED)?,
        }
    }
    Ok(())
}

pub fn show(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNA);
    }
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

pub fn keep_order(layer: Layer, ours: &[HWND]) {
    let Layer::Raised { progman, icons, picture } = layer else { return };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe {
        if let Ok(first) = GetWindow(progman, GW_CHILD) {
            let last = GetWindow(first, GW_HWNDLAST).unwrap_or(first);
            if last != picture {
                log::debug("video: the desktop's picture wasn't at the bottom");
                let _ = SetWindowPos(picture, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
            }
        }
        for h in ours {
            let _ = SetWindowPos(*h, Some(icons), 0, 0, 0, 0, flags);
        }
    }
}

pub fn destroy(hwnd: HWND) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ENDING);
        let _ = DestroyWindow(hwnd);
    }
}

pub fn refresh(layer: Layer) {
    if let Layer::Classic { picture } = layer {
        unsafe {
            let _ = RedrawWindow(Some(picture), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_DESTROY => {
            let ours = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } == ENDING;
            let engine = ENGINE.load(Ordering::Acquire);
            if !ours && engine != 0 {
                unsafe {
                    let _ = PostMessageW(Some(HWND(engine as *mut _)), super::engine::WM_LOST, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{HWND_TOP, SWP_SHOWWINDOW};

    fn h(n: isize) -> HWND {
        HWND(n as *mut _)
    }

    #[test]
    fn films_belong_behind_the_icons_and_in_front_of_every_picture() {
        let picture = |w: HWND| w.0 as isize >= 100;
        let (icons, a, b) = (h(1), h(2), h(3));
        let right = |order: &[isize]| in_front(&order.iter().map(|n| h(*n)).collect::<Vec<_>>(), icons, &[a, b], picture);
        assert!(right(&[1, 2, 3, 100]));
        assert!(right(&[1, 3, 2, 100, 101]));
        assert!(right(&[1, 50, 2, 3, 100]), "windows of others don't matter");
        assert!(right(&[1, 2, 3]), "no picture at all");
        assert!(!right(&[1, 101, 2, 3, 100]), "a new picture in front");
        assert!(!right(&[1, 2, 101, 3]), "in front of one of them");
        assert!(!right(&[2, 1, 3, 100]), "over the icons");
        assert!(!right(&[1, 2, 100]), "one is gone");
        assert!(!right(&[2, 3, 100]), "the icons are gone");
    }

    struct Desk {
        progman: HWND,
        icons: HWND,
        picture: HWND,
    }

    fn class(name: PCWSTR) {
        unsafe extern "system" fn plain(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(w, m, wp, lp) }
        }
        unsafe {
            let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(plain), hInstance: GetModuleHandleW(None).unwrap().into(), lpszClassName: name, ..Default::default() };
            RegisterClassExW(&wc);
        }
    }

    fn child(parent: HWND, name: PCWSTR, r: RectI) -> HWND {
        class(name);
        unsafe { CreateWindowExW(Default::default(), name, PCWSTR::null(), WS_CHILD | WS_CLIPSIBLINGS | WS_VISIBLE, 0, 0, r.width(), r.height(), Some(parent), None, None, None).unwrap() }
    }

    const ALL: RectI = RectI { left: 40, top: 30, right: 640, bottom: 430 };
    const LEFT: RectI = RectI { left: 40, top: 30, right: 240, bottom: 430 };
    const REST: RectI = RectI { left: 240, top: 30, right: 640, bottom: 430 };

    fn desk() -> Desk {
        let name = w!("AdarevaTestProgman");
        class(name);
        let progman = unsafe {
            CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW, name, PCWSTR::null(), WS_POPUP | WS_VISIBLE, ALL.left, ALL.top, ALL.width(), ALL.height(), None, None, None, None).unwrap()
        };
        let picture = child(progman, w!("WorkerW"), ALL);
        let icons = child(progman, w!("SHELLDLL_DefView"), ALL);
        unsafe { SetWindowPos(icons, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap() };
        Desk { progman, icons, picture }
    }

    #[test]
    fn films_come_back_in_front_when_explorer_makes_its_picture_anew() {
        let d = desk();
        let was = layer(d.progman).expect("a raised desktop");
        assert_eq!(was, Layer::Raised { progman: d.progman, icons: d.icons, picture: d.picture });
        let films = [(host(was, LEFT).unwrap(), LEFT), (host(was, REST).unwrap(), REST)];
        for (w, r) in films {
            assert!(!is_shown(w));
            show(w);
            assert!(is_shown(w) && lies_over(w, r));
        }
        assert_eq!(look_in(d.progman, was, &films), Place::Right(was));

        unsafe { DestroyWindow(d.picture).unwrap() };
        let new = child(d.progman, w!("WorkerW"), ALL);
        unsafe { SetWindowPos(new, Some(d.icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW).unwrap() };
        let now = Layer::Raised { progman: d.progman, icons: d.icons, picture: new };
        assert_eq!(look_in(d.progman, was, &films), Place::Covered(now));
        keep_order(now, &films.map(|f| f.0));
        assert_eq!(look_in(d.progman, now, &films), Place::Right(now));
        assert!(films.iter().all(|(w, r)| lies_over(*w, *r)), "only the order changed");

        unsafe { SetWindowPos(d.progman, None, ALL.left + 100, ALL.top, ALL.width(), ALL.height(), SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
        assert!(!lies_over(films[0].0, LEFT));
        move_to(films[0].0, now, LEFT);
        assert!(lies_over(films[0].0, LEFT));

        unsafe { DestroyWindow(new).unwrap() };
        assert_eq!(look_in(d.progman, now, &films), Place::Making);
        let third = child(d.progman, w!("WorkerW"), ALL);
        assert!(matches!(look_in(d.progman, now, &films), Place::Right(_) | Place::Covered(_)));
        destroy(films[1].0);
        assert_eq!(look_in(d.progman, Layer::Raised { progman: d.progman, icons: d.icons, picture: third }, &films), Place::Gone);

        let other = desk();
        assert_eq!(look_in(other.progman, now, &films[..1]), Place::Gone);
        unsafe {
            DestroyWindow(d.progman).unwrap();
            DestroyWindow(other.progman).unwrap();
        }
    }

    #[test]
    fn a_film_in_a_layer_that_explorer_hid_is_as_good_as_gone() {
        let top = |name: PCWSTR, r: RectI, on: bool| {
            class(name);
            let style = if on { WS_POPUP | WS_VISIBLE } else { WS_POPUP };
            unsafe {
                let w = CreateWindowExW(WS_EX_TOOLWINDOW, name, PCWSTR::null(), style, r.left, r.top, r.width(), r.height(), None, None, None, None).unwrap();
                SetWindowPos(w, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap();
                w
            }
        };
        let old = top(w!("WorkerW"), ALL, true);
        let fade = top(w!("WorkerW"), ALL, true);
        let helper = top(w!("WorkerW"), RectI { left: 0, top: 0, right: 8, bottom: 8 }, true);
        let icons = top(w!("AdarevaTestIcons"), ALL, true);
        assert_eq!(picture_behind(icons), Some(fade), "not the helper");
        let layer = Layer::Classic { picture: fade };
        let film = host(layer, LEFT).unwrap();
        show(film);
        assert!(is_shown(film) && is_on(film) && !layer.is_hidden());
        hide(fade);
        assert!(is_shown(film) && !is_on(film), "the film itself is as it was, but nobody sees it");
        assert!(layer.is_hidden());
        assert_eq!(picture_behind(icons), Some(old), "the one that is seen now");
        hide(old);
        assert_eq!(picture_behind(icons), Some(helper), "none is: the first, whatever it is");
        assert!(!Layer::Raised { progman: old, icons, picture: fade }.is_hidden());
        for w in [old, fade, helper, icons] {
            unsafe { DestroyWindow(w).unwrap() };
        }
    }

    #[test]
    fn the_engine_hears_of_a_new_picture() {
        use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
        let d = desk();
        let layer = layer(d.progman).unwrap();
        class(w!("AdarevaTestEngine"));
        let engine = unsafe { CreateWindowExW(Default::default(), w!("AdarevaTestEngine"), PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap() };
        tell_to(engine);
        let heard = |ms: u64| {
            let end = std::time::Instant::now() + Duration::from_millis(ms);
            let mut n = 0;
            while std::time::Instant::now() < end {
                let mut m = MSG::default();
                unsafe {
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        n += u32::from(m.hwnd == engine && m.message == super::super::engine::WM_SHELL);
                        DispatchMessageW(&m);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            n
        };
        let watch = watch_shell(layer).expect("Windows listens for us");
        heard(100);
        let new = child(d.progman, w!("WorkerW"), ALL);
        assert!(heard(400) > 0, "it came");
        drop(watch);
        heard(50);
        let another = child(d.progman, w!("WorkerW"), ALL);
        assert_eq!(heard(200), 0, "not listened to any more");
        forget(engine);
        unsafe {
            let _ = DestroyWindow(new);
            let _ = DestroyWindow(another);
            let _ = DestroyWindow(engine);
            let _ = DestroyWindow(d.progman);
        }
    }
}
