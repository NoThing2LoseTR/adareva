use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HTTRANSPARENT, LWA_ALPHA, MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
    SetLayeredWindowAttributes, ShowWindow, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::app::{Closed, bars_place, draw_closed};
use crate::config::{Config, FollowMode, IslandCfg, Rgba, Theme};
use crate::layout::{RectF, RectI, SizeClass, island_rect, island_size_dip, shoulder_dip};
use crate::log;
use crate::monitors::MonitorInfo;
use crate::presence::{Presence, presence, rest_size, unseen};
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::{TextCache, draw_on};

pub const CLASS: PCWSTR = w!("AdarevaClock");

const CLOSED: [SizeClass; 4] = [SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed, SizeClass::Music];
const FADE_MS: i64 = 160;
const FADE_AFTER_MS: i64 = 90;

pub fn clock_screens(monitors: Vec<MonitorInfo>, wanted: bool) -> Vec<MonitorInfo> {
    if wanted && monitors.len() > 1 { monitors } else { Vec::new() }
}

fn wanted(cfg: &Config) -> bool {
    cfg.general.follow == FollowMode::All || cfg.island.every_screen
}

fn size_there(cfg: &Config, there: Presence, live: bool) -> Option<SizeClass> {
    let i = &cfg.island;
    if cfg.general.follow != FollowMode::All {
        return matches!(there, Presence::Normal | Presence::FullscreenClock).then_some(SizeClass::Idle);
    }
    let size = rest_size(there, live, i.idle, i.music_line, cfg.wide_music());
    (there != Presence::Hidden && !unseen(size, live, i.idle)).then_some(size)
}

pub fn shown(id: &str, island_on: &str, paused: bool, seen: bool) -> bool {
    id != island_on && !paused && seen
}

fn area_of(mon: &MonitorInfo, work: Option<RectI>) -> RectI {
    let clear = (crate::app::BAR_CLEAR_DIP * mon.scale).round() as i32;
    crate::layout::island_space(mon.rect, work, clear, false)
}

pub fn clock_rect(mon: &MonitorInfo, work: Option<RectI>, island: &IslandCfg) -> RectI {
    island_rect(area_of(mon, work), mon.scale, island, SizeClass::Idle)
}

fn frame_of(area: RectI, scale: f32, island: &IslandCfg) -> RectI {
    CLOSED.iter().map(|s| island_rect(area, scale, island, *s)).reduce(|a, b| a.union(&b)).unwrap_or(area)
}

pub fn closed_theme(cfg: &Config) -> Theme {
    let theme = cfg.closed_theme();
    if cfg.island.solid { crate::app::solid_of(theme) } else { theme }
}

pub struct ScreenClock {
    hwnd: HWND,
    visual: IslandVisual,
    monitor: MonitorInfo,
    shown: bool,
    frame: RectI,
    area: RectI,
    there: Presence,
    want: Option<SizeClass>,
    size: SizeClass,
    drawn: String,
    tint: Option<Rgba>,
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

impl ScreenClock {
    pub fn open(dev: &RenderDevice, theme: &Theme, island: &IslandCfg, mon: &MonitorInfo, work: Option<RectI>, owner: Option<HWND>) -> Result<ScreenClock> {
        register_class();
        let area = area_of(mon, work);
        let r = frame_of(area, mon.scale, island);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let hwnd = unsafe {
            CreateWindowExW(ex, CLASS, w!("Adareva clock"), WS_POPUP, r.left, r.top, r.width().max(1), r.height().max(1), owner, None, Some(GetModuleHandleW(None)?.into()), None)?
        };
        let built = (|| {
            unsafe {
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                let on = BOOL(1);
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
            }
            let mut visual = IslandVisual::new(dev, hwnd)?;
            visual.content_from_island();
            visual.set_theme(theme)?;
            visual.resize_content(dev, r.width() as f32, r.height() as f32)?;
            Ok(visual)
        })();
        let made = built.and_then(|visual| {
            let mut c = ScreenClock { hwnd, visual, monitor: mon.clone(), shown: false, frame: r, area, there: Presence::Hidden, want: None, size: SizeClass::Idle, drawn: String::new(), tint: None };
            c.take_size(island, SizeClass::Idle, false).map(|_| c)
        });
        if made.is_err() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        made
    }

    fn take_size(&mut self, island: &IslandCfg, size: SizeClass, animate: bool) -> Result<()> {
        let s = self.monitor.scale;
        let r = island_rect(self.area, s, island, size);
        let (radius, hang, shoulder) = crate::app::shape_of(island, size, s);
        let at = Vector2 { x: (r.left - self.frame.left) as f32, y: (r.top - self.frame.top) as f32 };
        self.visual.snap_content_next_shape();
        self.visual.set_shape(Vector2 { x: r.width() as f32, y: r.height() as f32 }, at, radius, hang, shoulder, animate)?;
        self.size = size;
        Ok(())
    }

    pub fn draw(&self, dev: &RenderDevice, cache: &TextCache, theme: &Theme, cfg: &Config) -> Result<()> {
        self.paint(dev, cache, theme, cfg, &Closed::default())
    }

    fn paint(&self, dev: &RenderDevice, cache: &TextCache, theme: &Theme, cfg: &Config, face: &Closed) -> Result<()> {
        let (cw, ch) = island_size_dip(&cfg.island, self.size);
        let sh = shoulder_dip(&cfg.island, self.size);
        let full = RectF { x: sh, y: 0.0, w: cw - 2.0 * sh, h: ch };
        draw_on(self.visual.content_surface(), &dev.dwrite, cache, theme, self.monitor.scale, |p| {
            if crate::i18n::rtl() {
                p.mirror(cw);
            }
            draw_closed(p, full, self.size, theme, cfg, face)
        })
    }

    fn follow(&mut self, dev: &RenderDevice, cache: &TextCache, theme: &Theme, cfg: &Config, face: &Closed) {
        let Some(size) = self.want else { return };
        let key = face.key(size, cfg);
        if key == self.drawn {
            return;
        }
        let tint = face.tint(cfg);
        if tint != self.tint {
            self.tint = tint;
            self.set_theme(theme);
        }
        let other = size != self.size;
        let done = (|| {
            if other {
                self.visual.set_bars(None)?;
                self.visual.set_content_opacity(0.0)?;
                self.take_size(&cfg.island, size, self.shown)?;
            }
            self.paint(dev, cache, theme, cfg, face)?;
            self.visual.set_bars(bars_place(&cfg.island, size, self.monitor.scale, face.live.as_ref()))?;
            if other { self.visual.fade_content(1.0, FADE_MS, FADE_AFTER_MS) } else { Ok(()) }
        })();
        match done {
            Ok(()) => self.drawn = key,
            Err(e) => log::debug(&format!("clock draw failed: {e}")),
        }
    }

    pub fn set_theme(&mut self, theme: &Theme) {
        let theme = match self.tint {
            Some(c) => Theme { tint: crate::render::music_tint(theme.tint, c), ..theme.clone() },
            None => theme.clone(),
        };
        if let Err(e) = self.visual.set_theme(&theme) {
            log::debug(&format!("clock theme failed: {e}"));
        }
    }

    pub fn show(&mut self, on: bool) {
        if on == self.shown {
            return;
        }
        self.shown = on;
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    pub fn monitor(&self) -> &MonitorInfo {
        &self.monitor
    }
}

impl Drop for ScreenClock {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[derive(Clone, PartialEq)]
struct Made {
    screens: Vec<(MonitorInfo, Option<RectI>)>,
    island: IslandCfg,
    theme: Theme,
}

#[derive(Default)]
pub struct ScreenClocks {
    clocks: Vec<ScreenClock>,
    made: Option<Made>,
}

impl ScreenClocks {
    pub fn sync(&mut self, dev: &RenderDevice, cfg: &Config) {
        let screens: Vec<(MonitorInfo, Option<RectI>)> = clock_screens(crate::monitors::enumerate(), wanted(cfg))
            .into_iter()
            .map(|m| {
                let work = crate::monitors::work_area(m.rect);
                (m, work)
            })
            .collect();
        let want = Made { screens, island: cfg.island.clone(), theme: closed_theme(cfg) };
        if self.made.as_ref() == Some(&want) {
            return;
        }
        self.clocks.clear();
        for (m, work) in &want.screens {
            match ScreenClock::open(dev, &want.theme, &want.island, m, *work, None) {
                Ok(c) => self.clocks.push(c),
                Err(e) => log::debug(&format!("clock for {} failed: {e}", m.id)),
            }
        }
        self.made = Some(want);
    }

    pub fn show(&mut self, dev: &RenderDevice, cache: &TextCache, cfg: &Config, island_on: &str, paused: bool, face: &Closed) {
        let Some(theme) = self.made.as_ref().map(|m| m.theme.clone()) else { return };
        let alone = Closed::default();
        let face = if cfg.general.follow == FollowMode::All { face } else { &alone };
        for c in &mut self.clocks {
            let here = !paused && c.monitor.id != island_on;
            c.there = if here { presence_on(c.monitor.rect, &cfg.island) } else { Presence::Hidden };
            c.want = size_there(cfg, c.there, face.live.is_some());
            c.follow(dev, cache, &theme, cfg, face);
            c.show(shown(&c.monitor.id, island_on, paused, c.want.is_some()));
        }
    }

    pub fn follow(&mut self, dev: &RenderDevice, cache: &TextCache, cfg: &Config, face: &Closed) {
        let Some(theme) = self.made.as_ref().map(|m| m.theme.clone()) else { return };
        let alone = Closed::default();
        let face = if cfg.general.follow == FollowMode::All { face } else { &alone };
        for c in self.clocks.iter_mut().filter(|c| c.there != Presence::Hidden) {
            c.want = size_there(cfg, c.there, face.live.is_some());
            c.follow(dev, cache, &theme, cfg, face);
            c.show(c.want.is_some());
        }
    }

    pub fn retheme(&mut self) {
        let Some(made) = &self.made else { return };
        let theme = made.theme.clone();
        for c in &mut self.clocks {
            c.set_theme(&theme);
        }
    }

    pub fn any(&self) -> bool {
        !self.clocks.is_empty()
    }
}

fn presence_on(screen: RectI, island: &IslandCfg) -> Presence {
    if crate::wallpaper::video::saver::running() {
        return Presence::Hidden;
    }
    use crate::window::foreground::{app_windows, screen_state, snipping_on};
    if snipping_on(screen) {
        return Presence::Hidden;
    }
    let (fullscreen, maximized) = screen_state(&app_windows(screen), screen);
    presence(fullscreen, maximized, island)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(id: &str, left: i32, w: i32, h: i32, scale: f32, primary: bool) -> MonitorInfo {
        MonitorInfo { id: id.into(), rect: RectI { left, top: 0, right: left + w, bottom: h }, scale, primary }
    }

    #[test]
    fn every_screen_gets_a_clock_only_when_there_are_two_or_more() {
        let two = vec![mon("A", 0, 3840, 2160, 1.5, true), mon("B", -1080, 1080, 1920, 1.0, false)];
        assert_eq!(clock_screens(two.clone(), true).len(), 2);
        assert!(clock_screens(two, false).is_empty(), "the setting off");
        assert!(clock_screens(vec![mon("A", 0, 1920, 1080, 1.0, true)], true).is_empty(), "one screen: the island's own clock is enough");
    }

    #[test]
    fn the_clock_gives_way_to_the_island_and_to_games() {
        assert!(shown("B", "A", false, true));
        assert!(!shown("A", "A", false, true), "the island is there");
        assert!(!shown("B", "A", true, true), "paused");
        assert!(!shown("B", "A", false, false), "something fullscreen there");
    }

    #[test]
    fn on_every_screen_each_is_as_the_island_would_be_there() {
        use crate::config::Idle;
        let mut cfg = Config::default();
        cfg.general.follow = FollowMode::All;
        let there = |cfg: &Config, p, live| size_there(cfg, p, live);
        assert_eq!(there(&cfg, Presence::Normal, false), Some(SizeClass::Idle));
        assert_eq!(there(&cfg, Presence::Normal, true), Some(SizeClass::Collapsed), "the cover and the bars");
        assert_eq!(there(&cfg, Presence::Slim, true), Some(SizeClass::Slim), "over a maximised window");
        assert_eq!(there(&cfg, Presence::Hidden, true), None, "a film or a game there");
        cfg.island.music_title = true;
        cfg.island.idle = Idle::Hidden;
        assert_eq!((there(&cfg, Presence::Normal, true), there(&cfg, Presence::Normal, false)), (Some(SizeClass::Music), None));
        cfg.general.follow = FollowMode::Primary;
        assert_eq!((there(&cfg, Presence::Normal, true), there(&cfg, Presence::Slim, false)), (Some(SizeClass::Idle), None));
    }

    #[test]
    fn a_clock_sits_where_the_closed_island_would_on_its_own_screen() {
        let island = IslandCfg::default();
        let side = mon("B", -1080, 1080, 1920, 1.0, false);
        let r = clock_rect(&side, None, &island);
        let (w, h) = island_size_dip(&island, SizeClass::Idle);
        assert_eq!((r.width(), r.height()), (w.round() as i32, h.round() as i32));
        assert_eq!(r.top, 0, "hanging from the top edge");
        assert_eq!(r.left + r.width() / 2, -1080 + 540, "in the middle");
        let main = mon("A", 0, 3840, 2160, 1.5, true);
        let m = clock_rect(&main, None, &island);
        assert_eq!(m.width(), (w * 1.5).round() as i32);
        let work = RectI { left: -1080, top: 48, right: 0, bottom: 1920 };
        assert!(clock_rect(&side, Some(work), &island).top >= 48);
    }
}
