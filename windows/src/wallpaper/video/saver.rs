use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use windows::Foundation::Numerics::Vector2;
use windows::Foundation::Size;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlayer, MediaPlayerSurface};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionStretch, ContainerVisual};
use windows::Win32::Foundation::{E_FAIL, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::SC_SCREENSAVE;
use windows::Win32::Storage::FileSystem::{GetLongPathNameW, GetShortPathNameW};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification, UnregisterPowerSettingNotification};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, KillTimer, MB_ICONINFORMATION, MB_OK,
    MSG, MessageBoxW, PBT_POWERSETTINGCHANGE, PostQuitMessage, RegisterClassExW, SC_CLOSE, SPI_GETSCREENSAVERRUNNING, SPI_SETSCREENSAVEACTIVE,
    SPI_SETSCREENSAVESECURE, SPI_SETSCREENSAVETIMEOUT, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SW_SHOW, SetCursor, SetForegroundWindow, SetTimer, ShowWindow,
    SystemParametersInfoW, TranslateMessage, WM_ACTIVATEAPP, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_POWERBROADCAST, WM_RBUTTONDOWN, WM_SETCURSOR, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONDOWN, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

use super::{Film, Saved};
use crate::brand::before;
use crate::clocks::{ScreenClock, closed_theme};
use crate::config::{Config, SaverCfg, Theme};
use crate::i18n::tr;
use crate::log;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::taskbar::clock;
use crate::ui::painter::TextCache;

pub const SCR_NAME: &str = "Adareva.scr";
const SCR_OLD: &str = "Adareva.scr.old";
const CLASS: PCWSTR = w!("AdarevaSaver");
const DESKTOP_KEY: PCWSTR = w!(r"Control Panel\Desktop");
const FAR_PX: i32 = 10;
const GRACE_MS: u64 = 1000;
const TIMER_INPUT: usize = 1;
const INPUT_MS: u32 = 250;
const TIMER_MINUTE: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Show,
    Preview,
    Configure,
}

pub fn mode(exe: &Path, args: &[String]) -> Option<Mode> {
    if !exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("scr")) {
        return None;
    }
    let first = args.first().map(|a| a.trim().to_ascii_lowercase()).unwrap_or_default();
    Some(match first.trim_start_matches(['/', '-']).chars().next() {
        Some('s') => Mode::Show,
        Some('p' | 'l') => Mode::Preview,
        _ => Mode::Configure,
    })
}

pub fn run(mode: Mode) -> i32 {
    match mode {
        Mode::Preview => 0,
        Mode::Configure => {
            let text = HSTRING::from(tr("Adareva plays your video wallpapers here. Choose them on the island, in Wallpapers › Video; the rest is in Adareva's Settings › General."));
            unsafe {
                MessageBoxW(None, &text, w!("Adareva"), MB_OK | MB_ICONINFORMATION);
            }
            0
        }
        Mode::Show => match show() {
            Ok(()) => 0,
            Err(e) => {
                super::last_note(&format!("{}: {e}", crate::i18n::either("ekran koruyucu açılamadı", "the screen saver couldn't open")));
                1
            }
        },
    }
}

pub fn running() -> bool {
    let mut on = BOOL(0);
    let ok = unsafe { SystemParametersInfoW(SPI_GETSCREENSAVERRUNNING, 0, Some((&mut on as *mut BOOL).cast()), Default::default()) };
    ok.is_ok() && on.as_bool()
}

pub fn ends(start: (i32, i32), was: (u32, (i32, i32)), now: (u32, (i32, i32)), far: i32) -> bool {
    let apart = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs().max((a.1 - b.1).abs());
    apart(now.1, start) > far || (now.0 != was.0 && now.1 == was.1)
}

struct Screenful {
    hwnd: HWND,
    monitor: MonitorInfo,
    _target: DesktopWindowTarget,
    _root: ContainerVisual,
    player: Option<MediaPlayer>,
    _surface: Option<MediaPlayerSurface>,
    clock: Option<ScreenClock>,
}

struct Running {
    screens: Vec<Screenful>,
    dev: RenderDevice,
    cache: TextCache,
    theme: Theme,
    cfg: Config,
}

thread_local! {
    static RUN: RefCell<Option<Running>> = const { RefCell::new(None) };
    static ENDING: Cell<bool> = const { Cell::new(false) };
    static START: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static WAS: Cell<(u32, (i32, i32))> = const { Cell::new((0, (0, 0))) };
    static SINCE: Cell<u64> = const { Cell::new(0) };
}

fn end() {
    if !ENDING.with(|e| e.replace(true)) {
        unsafe { PostQuitMessage(0) };
    }
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

fn last_input() -> u32 {
    let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut li) };
    li.dwTime
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn show() -> Result<()> {
    let _queue = crate::ui_thread()?;
    let dev = RenderDevice::new()?;
    let (cfg, _) = crate::app::load_startup_config();
    let saved: Saved = crate::kept::load(&super::kept_file());
    register_class();
    let theme = closed_theme(&cfg);
    let cache = TextCache::default();
    let start = cursor();
    START.with(|s| s.set(start));
    WAS.with(|w| w.set((last_input(), start)));
    SINCE.with(|s| s.set(now_ms()));
    let mut screens = Vec::new();
    for m in crate::monitors::enumerate() {
        let id = super::device_path(&m.id).unwrap_or_else(|| m.id.clone());
        let film = saved.films.iter().find(|f| f.screen == id);
        match screenful(&dev, &m, film) {
            Ok(s) => screens.push(s),
            Err(e) => log::debug(&format!("screen saver on {}: {e}", m.id)),
        }
    }
    let Some(first) = screens.first().map(|s| s.hwnd) else {
        return Err(E_FAIL.into());
    };
    for s in &screens {
        unsafe {
            let _ = ShowWindow(s.hwnd, SW_SHOW);
        }
    }
    for s in screens.iter_mut() {
        let m = s.monitor.clone();
        match ScreenClock::open(&dev, &theme, &cfg.island, &m, None, Some(s.hwnd)) {
            Ok(mut c) => {
                if let Err(e) = c.draw(&dev, &cache, &theme, &cfg) {
                    log::debug(&format!("screen saver clock: {e}"));
                }
                c.show(true);
                s.clock = Some(c);
            }
            Err(e) => log::debug(&format!("screen saver clock: {e}")),
        }
    }
    let power: Option<HPOWERNOTIFY> = unsafe {
        let _ = SetForegroundWindow(first);
        SetTimer(Some(first), TIMER_INPUT, INPUT_MS, None);
        SetTimer(Some(first), TIMER_MINUTE, clock::delay_now(), None);
        RegisterPowerSettingNotification(HANDLE(first.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE).ok()
    };
    RUN.with_borrow_mut(|r| *r = Some(Running { screens, dev, cache, theme, cfg }));
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if let Some(p) = power {
            let _ = UnregisterPowerSettingNotification(p);
        }
        let _ = KillTimer(Some(first), TIMER_INPUT);
        let _ = KillTimer(Some(first), TIMER_MINUTE);
    }
    let run = RUN.with_borrow_mut(|r| r.take());
    if let Some(run) = run {
        for s in run.screens {
            if let Some(p) = &s.player {
                let _ = p.Pause();
                let _ = p.Close();
            }
            unsafe {
                let _ = DestroyWindow(s.hwnd);
            }
        }
    }
    Ok(())
}

fn screenful(dev: &RenderDevice, m: &MonitorInfo, film: Option<&Film>) -> Result<Screenful> {
    let r = m.rect;
    let hwnd = unsafe {
        CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("Adareva"), WS_POPUP, r.left, r.top, r.width(), r.height(), None, None, Some(GetModuleHandleW(None)?.into()), None)?
    };
    let built = (|| {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        let black = c.CreateSpriteVisual()?;
        black.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        black.SetBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
        root.Children()?.InsertAtTop(&black)?;
        target.SetRoot(&root)?;
        let played = match film {
            Some(f) => match play(dev, &root, f, m) {
                Ok(p) => Some(p),
                Err(e) => {
                    log::debug(&format!("screen saver film: {e}"));
                    None
                }
            },
            None => None,
        };
        let (player, surface) = played.map_or((None, None), |(p, s)| (Some(p), Some(s)));
        Ok(Screenful { hwnd, monitor: m.clone(), _target: target, _root: root, player, _surface: surface, clock: None })
    })();
    if built.is_err() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
    built
}

fn play(dev: &RenderDevice, root: &ContainerVisual, film: &Film, m: &MonitorInfo) -> Result<(MediaPlayer, MediaPlayerSurface)> {
    let path = if Path::new(&film.file).is_file() { &film.file } else { &film.source };
    let file = super::engine::open_file(path).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    let player = MediaPlayer::new()?;
    player.SetAutoPlay(true)?;
    player.SetIsMuted(true)?;
    player.SetIsLoopingEnabled(true)?;
    if let Ok(cm) = player.CommandManager() {
        let _ = cm.SetIsEnabled(false);
    }
    let (w, h) = if film.w > 0 && film.h > 0 { (film.w, film.h) } else { (m.rect.width().max(1) as u32, m.rect.height().max(1) as u32) };
    player.SetSurfaceSize(Size { Width: w as f32, Height: h as f32 })?;
    let surface = player.GetSurface(&dev.compositor)?;
    let brush = dev.compositor.CreateSurfaceBrushWithSurface(&surface.CompositionSurface()?)?;
    brush.SetStretch(CompositionStretch::UniformToFill)?;
    let visual = dev.compositor.CreateSpriteVisual()?;
    visual.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
    visual.SetBrush(&brush)?;
    root.Children()?.InsertAtTop(&visual)?;
    player.SetSource(&MediaSource::CreateFromStorageFile(&file)?)?;
    Ok((player, surface))
}

fn register_class() {
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassExW(&wc);
    }
}

fn set_playing(on: bool) {
    RUN.with(|r| {
        let Ok(r) = r.try_borrow() else { return };
        for s in r.iter().flat_map(|r| r.screens.iter()) {
            if let Some(p) = &s.player {
                let _ = if on { p.Play() } else { p.Pause() };
            }
        }
    });
}

fn redraw_clocks() {
    RUN.with(|r| {
        let Ok(r) = r.try_borrow() else { return };
        let Some(run) = r.as_ref() else { return };
        for c in run.screens.iter().filter_map(|s| s.clock.as_ref()) {
            let _ = c.draw(&run.dev, &run.cache, &run.theme, &run.cfg);
        }
    });
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            unsafe { SetCursor(None) };
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            let start = START.with(|s| s.get());
            let now = cursor();
            if (now.0 - start.0).abs().max((now.1 - start.1).abs()) > FAR_PX {
                end();
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            end();
            return LRESULT(0);
        }
        WM_ACTIVATEAPP if wp.0 == 0 => end(),
        WM_SYSCOMMAND => match wp.0 as u32 & 0xFFF0 {
            SC_SCREENSAVE => return LRESULT(0),
            SC_CLOSE => {
                end();
                return LRESULT(0);
            }
            _ => {}
        },
        WM_CLOSE => {
            end();
            return LRESULT(0);
        }
        WM_POWERBROADCAST => {
            if wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 {
                let s = unsafe { &*(lp.0 as *const POWERBROADCAST_SETTING) };
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && s.DataLength >= 1 {
                    set_playing(s.Data[0] != 0);
                }
            }
            return LRESULT(1);
        }
        WM_TIMER if wp.0 == TIMER_INPUT => {
            let now = (last_input(), cursor());
            if now_ms().saturating_sub(SINCE.with(|s| s.get())) < GRACE_MS {
                WAS.with(|w| w.set(now));
            } else if ends(START.with(|s| s.get()), WAS.with(|w| w.get()), now, FAR_PX) {
                end();
            } else {
                WAS.with(|w| w.set(now));
            }
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == TIMER_MINUTE => {
            redraw_clocks();
            unsafe {
                SetTimer(Some(hwnd), TIMER_MINUTE, clock::delay_now(), None);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    scrnsave: String,
    active: String,
    secure: String,
    timeout: String,
}

fn before_file(dir: &Path) -> PathBuf {
    dir.join("data").join("wallpapers").join("saver-before.json")
}

fn own_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf))
}

pub fn is_ours(setting: &str) -> bool {
    let long = long_path(setting);
    let path = long.trim().trim_matches('"');
    Path::new(path).file_name().is_some_and(|n| n.eq_ignore_ascii_case(SCR_NAME)) || crate::setup::old::was_its_saver(path)
}

pub fn told_path(long: &str, short: Option<&str>) -> String {
    match short {
        Some(s) if long.contains(' ') && !s.is_empty() && !s.contains(' ') => s.to_string(),
        _ => long.to_string(),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn short_path(p: &Path) -> Option<String> {
    let w = wide(&p.to_string_lossy());
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetShortPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
}

fn long_path(p: &str) -> String {
    let w = wide(p.trim().trim_matches('"'));
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetLongPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { p.to_string() }
}

fn reg_get(name: &str) -> String {
    let name = wide(name);
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, DESKTOP_KEY, PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    if r.is_err() {
        return String::new();
    }
    let n = (len as usize / 2).saturating_sub(1);
    String::from_utf16_lossy(&buf[..n])
}

fn reg_set(name: &str, value: &str) -> std::result::Result<(), String> {
    let name = wide(name);
    let data = wide(value);
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, DESKTOP_KEY, PCWSTR(name.as_ptr()), REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) };
    r.ok().map_err(|e| e.to_string())
}

fn reg_delete(name: &str) {
    let name = wide(name);
    let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, DESKTOP_KEY, PCWSTR(name.as_ptr())) };
}

fn tell(what: windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_ACTION, value: u32) {
    if let Err(e) = unsafe { SystemParametersInfoW(what, value, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) } {
        log::debug(&format!("screen saver setting {}: {e}", what.0));
    }
}

pub fn sync(cfg: &SaverCfg) {
    let cfg = cfg.clone();
    let _ = std::thread::Builder::new().name("saver-sync".into()).spawn(move || {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock();
        let Some(dir) = own_dir() else { return };
        let result = if cfg.enabled { take_over(&cfg, &dir) } else { give_back(&dir) };
        if let Err(e) = result {
            log::debug(&format!("screen saver: {e}"));
        }
    });
}

pub fn forget(dir: &Path) {
    if let Err(e) = give_back(dir) {
        log::debug(&format!("screen saver: {e}"));
    }
}

fn take_over(cfg: &SaverCfg, dir: &Path) -> std::result::Result<(), String> {
    let scr = dir.join(SCR_NAME);
    let _ = std::fs::remove_file(dir.join(SCR_OLD));
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if !same_file(&exe, &scr) {
        copy_over(&exe, &scr)?;
    }
    let now = reg_get("SCRNSAVE.EXE");
    if !is_ours(&now) {
        let before = Before { scrnsave: now, active: reg_get("ScreenSaveActive"), secure: reg_get("ScreenSaverIsSecure"), timeout: reg_get("ScreenSaveTimeOut") };
        let file = before_file(dir);
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        crate::kept::save(&file, &before).map_err(|e| e.to_string())?;
    }
    let long = scr.to_string_lossy().into_owned();
    reg_set("SCRNSAVE.EXE", &told_path(&long, short_path(&scr).as_deref()))?;
    let _ = std::fs::remove_file(dir.join(before::SCREEN_SAVER));
    tell(SPI_SETSCREENSAVETIMEOUT, cfg.wait_secs());
    tell(SPI_SETSCREENSAVESECURE, u32::from(cfg.lock));
    tell(SPI_SETSCREENSAVEACTIVE, 1);
    Ok(())
}

fn give_back(dir: &Path) -> std::result::Result<(), String> {
    let scr = dir.join(SCR_NAME);
    let _ = std::fs::remove_file(dir.join(SCR_OLD));
    if !is_ours(&reg_get("SCRNSAVE.EXE")) {
        let _ = std::fs::remove_file(&scr);
        let _ = std::fs::remove_file(dir.join(before::SCREEN_SAVER));
        return Ok(());
    }
    let before: Before = crate::kept::load(&before_file(dir));
    if before.scrnsave.is_empty() {
        reg_delete("SCRNSAVE.EXE");
    } else {
        reg_set("SCRNSAVE.EXE", &before.scrnsave)?;
    }
    if let Ok(t) = before.timeout.trim().parse::<u32>() {
        tell(SPI_SETSCREENSAVETIMEOUT, t);
    }
    tell(SPI_SETSCREENSAVESECURE, u32::from(before.secure.trim() == "1"));
    tell(SPI_SETSCREENSAVEACTIVE, u32::from(before.active.trim() == "1" && !before.scrnsave.is_empty()));
    let _ = std::fs::remove_file(&scr);
    let _ = std::fs::remove_file(dir.join(before::SCREEN_SAVER));
    let _ = std::fs::remove_file(before_file(dir));
    Ok(())
}

fn same_file(exe: &Path, copy: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::metadata(exe), std::fs::metadata(copy)) else { return false };
    let newer = match (a.modified(), b.modified()) {
        (Ok(ta), Ok(tb)) => ta > tb,
        _ => true,
    };
    a.len() == b.len() && !newer
}

fn copy_over(exe: &Path, scr: &Path) -> std::result::Result<(), String> {
    let part = scr.with_extension("scr.part");
    std::fs::copy(exe, &part).map_err(|e| format!("copy: {e}"))?;
    if std::fs::rename(&part, scr).is_ok() {
        return Ok(());
    }
    let old = scr.with_file_name(SCR_OLD);
    let moved = std::fs::rename(scr, &old);
    std::fs::rename(&part, scr).map_err(|e| {
        if moved.is_ok() {
            let _ = std::fs::rename(&old, scr);
        }
        let _ = std::fs::remove_file(&part);
        format!("in place: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_the_scr_copy_is_a_screen_saver() {
        assert_eq!(mode(Path::new(r"C:\x\adareva.exe"), &args(&["/s"])), None, "the program itself");
        let scr = Path::new(r"C:\x\Adareva.scr");
        assert_eq!(mode(scr, &args(&["/s"])), Some(Mode::Show));
        assert_eq!(mode(scr, &args(&["/S"])), Some(Mode::Show));
        assert_eq!(mode(scr, &args(&["-s"])), Some(Mode::Show));
        assert_eq!(mode(scr, &args(&["/p", "1234"])), Some(Mode::Preview));
        assert_eq!(mode(scr, &args(&["/c:1234"])), Some(Mode::Configure));
        assert_eq!(mode(scr, &args(&[])), Some(Mode::Configure), "a double-click");
        assert_eq!(mode(Path::new(r"C:\X\ADAREVA.SCR"), &args(&["/s"])), Some(Mode::Show));
    }

    #[test]
    fn it_ends_on_a_key_or_a_real_move_but_not_on_a_shake() {
        let start = (500, 500);
        let was = (1000, start);
        assert!(!ends(start, was, (1000, start), FAR_PX));
        assert!(!ends(start, was, (1010, (503, 498)), FAR_PX));
        assert!(ends(start, was, (1020, start), FAR_PX));
        assert!(ends(start, was, (1030, (540, 500)), FAR_PX));
        assert!(ends(start, (1040, (509, 500)), (1050, (512, 500)), FAR_PX));
    }

    #[test]
    fn windows_is_told_a_path_without_spaces() {
        let long = r"C:\Users\Ali Veli\AppData\Local\Programs\Adareva\Adareva.scr";
        assert_eq!(told_path(long, Some(r"C:\Users\ALIVEL~1\AppData\Local\Programs\Adareva\Adareva.scr")), r"C:\Users\ALIVEL~1\AppData\Local\Programs\Adareva\Adareva.scr");
        let plain = r"C:\Users\me\AppData\Local\Programs\Adareva\Adareva.scr";
        assert_eq!(told_path(plain, Some(r"C:\Users\me\AppData\Local\PROGRA~1\Adareva\Adareva.scr")), plain);
        assert_eq!(told_path(long, None), long);
    }

    #[test]
    fn a_copy_that_runs_makes_way_for_the_new_one() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = windows::Win32::System::Threading::CREATE_NO_WINDOW.0;
        let dir = std::env::temp_dir().join(format!("np-saver-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, scr) = (dir.join("new.exe"), dir.join(SCR_NAME));
        std::fs::write(&exe, b"new").unwrap();
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &scr).unwrap();
        let mut on = std::process::Command::new(&scr).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn().unwrap();
        let busy = std::fs::OpenOptions::new().write(true).open(&scr).is_err();
        let done = copy_over(&exe, &scr);
        let still = on.try_wait().unwrap().is_none();
        let _ = on.kill();
        let _ = on.wait();
        done.unwrap();
        assert!(busy && still, "it ran all the while");
        assert_eq!(std::fs::read(&scr).unwrap(), b"new");
        assert!(!scr.with_extension("scr.part").exists());
        std::fs::write(&exe, b"newer").unwrap();
        copy_over(&exe, &scr).unwrap();
        assert_eq!(std::fs::read(&scr).unwrap(), b"newer");
        std::fs::remove_file(&scr).unwrap();
        copy_over(&exe, &scr).unwrap();
        assert!(scr.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn our_copy_is_known_by_its_name() {
        assert!(is_ours(r"C:\Users\me\AppData\Local\Programs\Adareva\Adareva.scr"));
        assert!(is_ours(r#""C:\Users\me\AppData\Local\Programs\Adareva\adareva.scr""#));
        assert!(is_ours(r"C:\Users\me\AppData\Local\Programs\Before\Adareva.scr"));
        for old in [before::SCREEN_SAVER.to_string(), before::SCREEN_SAVER.to_lowercase()] {
            assert!(is_ours(&format!(r"C:\Users\me\AppData\Local\Programs\{}\{old}", before::NAME)));
            assert!(is_ours(&format!(r#""C:\Users\me\AppData\Local\Programs\{}\{old}""#, before::NAME)));
        }
        assert!(!is_ours(r"C:\Windows\system32\Mystify.scr"));
        assert!(!is_ours(""));
    }
}
