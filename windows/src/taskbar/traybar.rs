use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowRect, KillTimer, SetTimer, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP};

use super::bar::{BarHit, GLYPH_APP, TRAY_ICON, centred};
use super::buttons::OpenFlyout;
use super::flyout::{self, Flyout, FlyoutKind, RowHit};
use super::tray::click::{TrayClick, post_click};
use super::tray::host::{Icon, OwnedIcon};
use super::tray::parse::TrayId;
use super::tray::settings::{self, IconSetting};
use super::tray::{choice_key, in_order, is_mic_sign, on_dock, order_key, sign_page, split_icons};
use super::tuck::{menu_against, rect_of};
use super::{Host, TIMER_TRAY_BLANK, TIMER_TRAY_MENU, clock, icons};
use crate::config::{BarMonitors, Theme};
use crate::layout::{RectF, RectI};
use crate::log;
use crate::render::device::RenderDevice;
use crate::render::image::sign_bitmap;
use crate::ui::painter::Painter;
use crate::window::tray::wants_dark_menu;
use crate::i18n::{percent, tr};

#[derive(Default)]
pub(super) struct TrayView {
    pub shown: Vec<Icon>,
    pub more: Vec<Icon>,
    pub mic_use: Option<String>,
    settings: Option<Vec<IconSetting>>,
    ids: Vec<TrayId>,
    bitmaps: HashMap<(TrayId, isize, i32, bool), Option<ID2D1Bitmap1>>,
    blank: HashMap<TrayId, Instant>,
    swallow_up: bool,
}

#[derive(Clone)]
pub enum TrayPic {
    Image(ID2D1Bitmap1),
    Waiting,
    Plain,
}

impl TrayPic {
    pub(super) fn draw(&self, p: &mut Painter, cell: RectF, size: f32, theme: &Theme) {
        match self {
            TrayPic::Image(b) => p.crisp_image(b, centred(cell, size)),
            TrayPic::Plain => p.icon(GLYPH_APP, cell, size * 0.8, theme.subtext),
            TrayPic::Waiting => {}
        }
    }
}

const BLANK_FOR: Duration = Duration::from_millis(1500);

pub fn program_picture(dev: &RenderDevice, exe: &str, px: i32) -> Option<ID2D1Bitmap1> {
    has_own_picture(exe).then(|| icons::shell_icon(dev, exe, px).ok())?
}

fn has_own_picture(exe: &str) -> bool {
    !exe.is_empty() && !same_program(exe, "explorer.exe")
}

fn guid_of(id: TrayId) -> Option<u128> {
    match id {
        TrayId::Guid(g) => Some(g),
        TrayId::Window(..) => None,
    }
}

pub struct TrayApps(Vec<Icon>);

impl TrayApps {
    pub(super) fn new(all: Vec<Icon>) -> TrayApps {
        TrayApps(all.into_iter().filter(|i| i.callback != 0 && !i.hidden && !i.exe.is_empty()).collect())
    }

    pub fn click(&self, exe: &str, double: bool) -> bool {
        let kind = if double { TrayClick::Double } else { TrayClick::Left };
        let exact = self.0.iter().filter(|i| i.exe.eq_ignore_ascii_case(exe));
        let named = self.0.iter().filter(|i| !i.exe.eq_ignore_ascii_case(exe) && same_program(&i.exe, exe));
        exact.chain(named).any(|i| post_click(i, kind, cursor()))
    }
}

pub struct TrayChoice {
    pub key: String,
    pub exe: String,
    pub tip: String,
    pub windows: bool,
    pub picture: Option<Arc<OwnedIcon>>,
}

pub fn same_program(a: &str, b: &str) -> bool {
    let name = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
    !name(a).is_empty() && name(a) == name(b)
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

fn point(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32)
}

impl Host {
    pub(super) fn move_tray_icon(&mut self, in_more: bool, from: usize, to: usize) {
        let keys = |v: &[Icon]| v.iter().map(order_key).collect::<Vec<String>>();
        let (dock, more) = (keys(&self.tray_view.shown), keys(&self.tray_view.more));
        let len = if in_more { more.len() } else { dock.len() };
        if from == to || from >= len || to >= len {
            return;
        }
        self.cfg.tray_order = super::drag::tray_order_after(&dock, &more, &self.cfg.tray_order, in_more, from, to);
        self.refresh_tray();
        self.refresh_overflow();
    }

    pub(super) fn recheck_tray_settings(&mut self) {
        if self.tray.is_none() {
            return;
        }
        let before: Vec<TrayId> = self.tray_view.shown.iter().map(|i| i.id).collect();
        self.tray_view.ids.clear();
        self.refresh_tray();
        let after: Vec<TrayId> = self.tray_view.shown.iter().map(|i| i.id).collect();
        if before != after {
            self.refresh_overflow();
            self.redraw_tray_bars();
        }
    }

    pub(super) fn tray_choices(&self) -> Vec<TrayChoice> {
        let view = &self.tray_view;
        let s = view.settings.as_deref();
        let apps = view.shown.iter().chain(&view.more).filter(|i| sign_page(i.id).is_none());
        apps.map(|i| TrayChoice { key: choice_key(i), exe: i.exe.clone(), tip: i.tip.clone(), windows: settings::is_promoted(s, guid_of(i.id), i.uid, &i.exe), picture: i.icon.clone() }).collect()
    }

    pub(super) fn sweep_tray(&mut self) {
        if self.tray.as_ref().is_some_and(|t| t.remove_dead()) {
            self.on_tray_changed();
        }
    }

    pub(super) fn refresh_tray(&mut self) {
        let Some(t) = &self.tray else {
            self.tray_view = TrayView::default();
            return;
        };
        let all = t.snapshot();
        let view = &mut self.tray_view;
        let ids: Vec<TrayId> = all.iter().map(|i| i.id).collect();
        if ids != view.ids {
            view.settings = settings::read_settings();
            view.ids = ids;
        }
        let s = view.settings.as_deref();
        let cfg = &self.cfg;
        let (shown, more) = split_icons(&all, |i| on_dock(&choice_key(i), &cfg.tray_shown, &cfg.tray_hidden, settings::is_promoted(s, guid_of(i.id), i.uid, &i.exe)));
        let shown = in_order(shown, &self.cfg.tray_order);
        let more = in_order(more, &self.cfg.tray_order);
        view.mic_use = shown.iter().find(|i| is_mic_sign(i.id)).map(|i| i.tip.clone());
        view.shown = shown;
        view.more = more;
        if hides_windows_mic(self.cfg.mic, self.mic_button().is_some()) {
            self.tray_view.shown.retain(|i| !is_mic_sign(i.id));
        }
        let view = &mut self.tray_view;
        let live: HashSet<(TrayId, isize)> = all.iter().filter_map(|i| Some((i.id, i.icon.as_ref()?.handle().0 as isize))).collect();
        view.bitmaps.retain(|(id, h, ..), _| live.contains(&(*id, *h)));
        let ids = &view.ids;
        view.blank.retain(|id, _| ids.contains(id));
    }

    fn tray_picture(&mut self, icon: &Icon, scale: f32) -> TrayPic {
        let px = icons::native_icon_px(TRAY_ICON, scale);
        if let Some(b) = self.own_picture(icon, px) {
            self.tray_view.blank.remove(&icon.id);
            return TrayPic::Image(b);
        }
        let since = self.tray_view.blank.entry(icon.id).or_insert_with(Instant::now).elapsed();
        if since < BLANK_FOR {
            self.look_at_blanks(BLANK_FOR - since);
            return TrayPic::Waiting;
        }
        let exe = std::slice::from_ref(&icon.exe);
        let program = if has_own_picture(&icon.exe) { self.icons.get(&self.dev, &format!("tray:{}", icon.exe), exe, px) } else { None };
        program.map_or(TrayPic::Plain, TrayPic::Image)
    }

    fn own_picture(&mut self, icon: &Icon, px: i32) -> Option<ID2D1Bitmap1> {
        let h = icon.icon.as_ref()?.handle();
        let dark = wants_dark_menu(&self.theme);
        let key = (icon.id, h.0 as isize, px, dark);
        if let Some(b) = self.tray_view.bitmaps.get(&key) {
            return b.clone();
        }
        let b = sign_bitmap(&self.dev, h, px.max(1) as u32, dark).map_err(|e| log::debug(&format!("tray icon picture failed: {e}"))).ok()?;
        self.tray_view.bitmaps.insert(key, b.clone());
        b
    }

    fn look_at_blanks(&self, after: Duration) {
        if let Some(b) = self.main_bar().and_then(|i| self.bars.get(i)) {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_TRAY_BLANK, after.as_millis() as u32 + 20, None);
            }
        }
    }

    pub(super) fn on_blank_timer(&mut self, hwnd: HWND) {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_TRAY_BLANK);
        }
        self.redraw_tray_bars();
        self.refresh_overflow();
    }

    pub(super) fn main_bar(&self) -> Option<usize> {
        self.bars.iter().position(|b| b.monitor.primary).or((!self.bars.is_empty()).then_some(0))
    }

    pub(super) fn bar_has_tray(&self, i: usize) -> bool {
        bar_shows_tray(self.cfg.tray, self.main_bar(), i)
    }

    pub(super) fn redraw_tray_bars(&mut self) {
        for i in 0..self.bars.len() {
            if self.bar_has_tray(i) {
                self.redraw(i);
            }
        }
    }

    pub(super) fn tray_scene(&mut self, i: usize) -> (Vec<TrayPic>, Option<bool>) {
        if !self.bar_has_tray(i) {
            return (Vec::new(), None);
        }
        let scale = self.bars[i].monitor.scale;
        let shown = self.tray_view.shown.clone();
        let cells = shown.iter().map(|ic| self.tray_picture(ic, scale)).collect();
        let open = self.flyout.as_ref().is_some_and(|f| f.flyout.kind == FlyoutKind::TrayOverflow && f.bar == i);
        (cells, (!self.tray_view.more.is_empty()).then_some(open))
    }

    pub(super) fn publish_tray_rects_for(&self, bar: Option<usize>) {
        let Some(t) = &self.tray else { return };
        let mut rects = Vec::new();
        let target = bar.filter(|&i| i < self.bars.len() && self.bar_has_tray(i)).or_else(|| self.main_bar());
        if let Some(i) = target {
            for (k, ic) in self.tray_view.shown.iter().enumerate() {
                rects.extend(self.bars[i].part_on_screen(BarHit::Tray(k)).map(|r| (ic.id, r)));
            }
        }
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == FlyoutKind::TrayOverflow) {
            rects.extend(f.tray.iter().map(|ic| ic.id).zip(overflow_on_screen(f)));
        }
        t.set_rects(rects);
    }

    pub(super) fn click_tray(&mut self, i: usize, k: usize, msg: u32) {
        if let Some(icon) = self.tray_view.shown.get(k).cloned() {
            self.tray_click(i, &icon, msg);
        }
    }

    fn tray_click(&mut self, i: usize, icon: &Icon, msg: u32) {
        let click = match msg {
            WM_LBUTTONDBLCLK => {
                self.tray_view.swallow_up = true;
                TrayClick::Double
            }
            WM_LBUTTONUP if std::mem::take(&mut self.tray_view.swallow_up) => return,
            WM_LBUTTONUP => TrayClick::Left,
            WM_RBUTTONUP => TrayClick::Right,
            _ => return,
        };
        self.tip.hide();
        if let Some(page) = sign_page(icon.id) {
            if click != TrayClick::Double {
                crate::controls::system::open(page);
            }
            return;
        }
        self.publish_tray_rects_for(Some(i));
        let silent = self.tray.as_ref().is_some_and(|t| t.is_silent(icon.id));
        if !post_click(icon, click, cursor()) {
            if let Some(t) = &self.tray {
                t.remove_window(icon.hwnd);
            }
            self.on_tray_changed();
        } else if silent {
            self.click_silent(i, icon, click);
        }
    }

    fn click_silent(&mut self, bar: usize, icon: &Icon, click: TrayClick) {
        if let Some(t) = &self.tray {
            t.ask_silent();
        }
        let Some(i) = (bar < self.bars.len()).then_some(bar).or_else(|| self.main_bar()) else { return };
        if click == TrayClick::Right {
            let on_dock = self.tray_view.shown.iter().position(|s| s.id == icon.id);
            let anchor = self.bars[i].part_on_screen(on_dock.map_or(BarHit::Chevron, BarHit::Tray));
            self.silent_menu(i, icon, anchor);
        } else if click == TrayClick::Left {
            crate::controls::system::open(&icon.exe);
        }
    }

    pub(super) fn toggle_overflow(&mut self, i: usize) {
        let kind = FlyoutKind::TrayOverflow;
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        self.sweep_tray();
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, super::buttons::now_ms()) || self.tray_view.more.is_empty() {
            return;
        }
        let Some(anchor) = self.bars[i].part_on_screen(BarHit::Chevron) else { return };
        self.tip.hide();
        let icons = self.tray_view.more.clone();
        let size = flyout::overflow_size(icons.len());
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.side, size) {
            Ok(f) => {
                let open = OpenFlyout::tray(f, i, anchor, icons);
                self.draw_overflow(&open);
                open.flyout.show();
                self.replace_flyout(open);
                self.redraw(i);
                self.publish_tray_rects_for(Some(i));
            }
            Err(e) => log::debug(&format!("taskbar tray flyout failed: {e}")),
        }
    }

    fn draw_overflow(&mut self, f: &OpenFlyout) {
        let scale = f.flyout.scale();
        let pictures: Vec<TrayPic> = f.tray.iter().map(|ic| self.tray_picture(ic, scale)).collect();
        let theme = self.theme.clone();
        let cells = flyout::overflow_cells(f.tray.len());
        let res = f.flyout.draw(&self.dev, &self.text, &self.theme, |p| {
            for (c, picture) in cells.iter().zip(&pictures) {
                picture.draw(p, *c, TRAY_ICON, &theme);
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar tray flyout draw failed: {e}"));
        }
    }

    pub(super) fn refresh_overflow(&mut self) {
        let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == FlyoutKind::TrayOverflow) else { return };
        let ids = |v: &[Icon]| v.iter().map(|i| i.id).collect::<HashSet<_>>();
        if self.tray_view.more.is_empty() {
            self.close_flyout();
        } else if f.tray.len() == self.tray_view.more.len() && ids(&f.tray) == ids(&self.tray_view.more) {
            let mut open = self.flyout.take();
            if let Some(o) = open.as_mut() {
                o.tray = self.tray_view.more.clone();
                self.draw_overflow(o);
            }
            self.flyout = open;
        } else {
            let bar = f.bar;
            self.close_flyout();
            self.last_close = None;
            self.toggle_overflow(bar);
        }
    }

    pub(super) fn on_flyout_left(&mut self) {
        let Some(f) = self.flyout.as_ref() else { return };
        let hwnd = f.flyout.hwnd;
        if self.tray_menu_open() && unsafe { SetTimer(Some(hwnd), TIMER_TRAY_MENU, TRAY_MENU_MS, None) } != 0 {
            return;
        }
        self.close_flyout();
    }

    pub(super) fn on_tray_menu_timer(&mut self) {
        let Some(hwnd) = self.flyout.as_ref().map(|f| f.flyout.hwnd) else { return };
        let focused = unsafe { GetForegroundWindow() } == hwnd;
        if !focused && self.tray_menu_open() {
            return;
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_TRAY_MENU);
        }
        if !focused {
            self.close_flyout();
        }
    }

    fn tray_menu_open(&self) -> bool {
        let Some(f) = self.flyout.as_ref().filter(|f| f.is_overflow()) else { return false };
        let (Some(at), Some(b), Some(r)) = (self.tray_menu, self.bars.get(f.bar), rect_of(f.flyout.hwnd)) else { return false };
        waits_for_menu(super::buttons::now_ms().saturating_sub(at), || menu_against(r, b.monitor.rect))
    }

    pub(super) fn overflow_click(&mut self, msg: u32, lp: windows::Win32::Foundation::LPARAM) {
        let Some(f) = self.flyout.as_ref() else { return };
        let bar = f.bar;
        let (px, py) = point(lp);
        let (x, y) = f.flyout.to_dip(px, py);
        let cells = flyout::overflow_cells(f.tray.len());
        if let Some(icon) = flyout::menu_hit(&cells, x, y).and_then(|k| f.tray.get(k).cloned()) {
            self.tray_menu = (msg == WM_RBUTTONUP).then(super::buttons::now_ms);
            self.tray_click(bar, &icon, msg);
        }
    }

    pub(super) fn on_overflow_hover(&mut self) {
        let Some(f) = self.flyout.as_ref().filter(|f| f.is_overflow()) else { return };
        let Some(RowHit::Open(k)) = f.hover else { return };
        let (Some(icon), Some(anchor)) = (f.tray.get(k).cloned(), overflow_on_screen(f).get(k).copied()) else { return };
        let bar = f.bar;
        let Some(mon) = self.bars.get(bar).map(|b| b.monitor.clone()) else { return };
        self.publish_tray_rects_for(Some(bar));
        post_click(&icon, TrayClick::Hover, cursor());
        self.tip.show(&self.dev, &self.text, &self.theme, &icon.tip, anchor, &mon, self.side);
    }

    pub(super) fn update_sound_tip(&mut self, volume: Option<(f32, bool)>) {
        let Some((key, BarHit::Sound)) = self.hover else { return };
        if !self.tip.is_shown() {
            return;
        }
        let Some(i) = self.bars.iter().position(|b| b.hwnd.0 as isize == key) else { return };
        let Some(anchor) = self.bars[i].part_on_screen(BarHit::Sound) else { return };
        let mon = self.bars[i].monitor.clone();
        let words = if volume.is_some() { sound_words(volume) } else { sound_tip() };
        self.tip.update(&self.dev, &self.text, &self.theme, &words, anchor, &mon, self.side);
    }

    pub(super) fn on_bar_hover(&mut self, i: usize) {
        let key = self.bars[i].hwnd.0 as isize;
        let Some(part) = self.hover.filter(|(h, _)| *h == key).map(|(_, p)| p) else { return };
        if self.flyout.is_some() || self.press.is_some() {
            return;
        }
        if let BarHit::Task(g) = part
            && self.show_peek(i, g)
        {
            return;
        }
        let text = match part {
            BarHit::Tray(k) => match self.tray_view.shown.get(k).cloned() {
                Some(ic) => {
                    self.publish_tray_rects_for(Some(i));
                    post_click(&ic, TrayClick::Hover, cursor());
                    ic.tip
                }
                None => String::new(),
            },
            BarHit::Task(g) => self.task_tip(i, g),
            BarHit::Clock => clock::long_date(),
            BarHit::Start => tr("Start").into(),
            BarHit::Search => tr("Search").into(),
            BarHit::Chevron => tr("Show hidden icons").into(),
            BarHit::More => tr("More apps").into(),
            BarHit::Bin => tr("Recycle Bin").into(),
            BarHit::Mic => match (&self.tray_view.mic_use, self.mic) {
                (_, Some(true)) => tr("Microphone is muted").into(),
                (Some(who), _) if !who.is_empty() => who.clone(),
                (Some(_), _) => tr("Microphone in use").into(),
                _ => tr("Microphone").into(),
            },
            BarHit::Lang => tr("Keyboard language").into(),
            BarHit::Battery => String::new(),
            BarHit::Net if self.speed.is_some() => return,
            BarHit::Net => self.speed_tip(None),
            BarHit::Sound => sound_tip(),
            BarHit::Quick => tr("Quick settings").into(),
            BarHit::Desktop => tr("Show desktop").into(),
        };
        let Some(anchor) = self.bars[i].part_on_screen(part) else { return };
        let mon = self.bars[i].monitor.clone();
        self.tip.show(&self.dev, &self.text, &self.theme, &text, anchor, &mon, self.side);
    }
}

fn overflow_on_screen(f: &OpenFlyout) -> Vec<RectI> {
    let mut win = RECT::default();
    if unsafe { GetWindowRect(f.flyout.hwnd, &mut win) }.is_err() {
        return Vec::new();
    }
    let px = |v: f32| (v * f.flyout.scale()).round() as i32;
    let cells = flyout::overflow_cells(f.tray.len());
    cells.iter().map(|c| f.flyout.shown_at(*c)).map(|c| RectI { left: win.left + px(c.x), top: win.top + px(c.y), right: win.left + px(c.x + c.w), bottom: win.top + px(c.y + c.h) }).collect()
}

fn sound_tip() -> String {
    sound_words(crate::controls::audio::Audio::new().ok().and_then(|a| a.volume()))
}

fn sound_words(volume: Option<(f32, bool)>) -> String {
    match volume {
        Some((_, true)) => tr("Muted").into(),
        Some((level, false)) => format!("{} {}", tr("Volume"), percent((level * 100.0).round() as u8)),
        None => tr("Sound").into(),
    }
}

const TRAY_MENU_MS: u32 = 150;
const MENU_COMES_MS: u64 = 700;

fn waits_for_menu(since: u64, open: impl FnOnce() -> bool) -> bool {
    since < MENU_COMES_MS || open()
}

pub(super) fn bar_shows_tray(mode: BarMonitors, main: Option<usize>, i: usize) -> bool {
    match mode {
        BarMonitors::All => true,
        BarMonitors::Primary => main == Some(i),
    }
}

fn hides_windows_mic(dock_mic: bool, own_button: bool) -> bool {
    !dock_mic || own_button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_stands_in_for_its_icon_but_explorer_does_not() {
        assert!(has_own_picture(r"C:\Games\Launcher.exe"));
        assert!(!has_own_picture(r"C:\Windows\explorer.exe") && !has_own_picture(""));
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_tray_places() {
        use crate::ui::painter::shot;
        let theme = Theme::default();
        shot::clear("tray-places", 160, 48, |p| {
            let own = TrayPic::Image(shot::app_icon(p, 40, '\u{E7FC}', crate::config::Rgba(0x22, 0xC5, 0x5E, 0xFF)));
            for (k, pic) in [own, TrayPic::Waiting, TrayPic::Plain].iter().enumerate() {
                pic.draw(p, RectF { x: 8.0 + 48.0 * k as f32, y: 4.0, w: 40.0, h: 40.0 }, TRAY_ICON, &theme);
            }
        });
    }

    #[test]
    fn the_speaker_tip_says_the_level_or_muted() {
        assert_eq!(sound_words(Some((0.45, false))), "Volume 45%");
        assert_eq!(sound_words(Some((0.45, true))), "Muted");
        assert_eq!(sound_words(None), "Sound");
    }

    #[test]
    fn windows_mic_icon_is_hidden_when_the_dock_mic_is_off() {
        assert!(hides_windows_mic(false, false));
        assert!(hides_windows_mic(true, true));
        assert!(!hides_windows_mic(true, false));
    }

    #[test]
    fn the_flyout_stays_while_an_icons_menu_comes_and_is_open() {
        assert!(waits_for_menu(50, || false), "the menu is on its way");
        assert!(waits_for_menu(60_000, || true), "as long as it is open");
        assert!(!waits_for_menu(MENU_COMES_MS, || false), "none came, or it has gone");
    }

    #[test]
    fn tray_shows_only_on_main_screen_or_on_every_screen() {
        assert!(bar_shows_tray(BarMonitors::Primary, Some(0), 0));
        assert!(!bar_shows_tray(BarMonitors::Primary, Some(0), 1));
        assert!(bar_shows_tray(BarMonitors::Primary, Some(1), 1));
        assert!(!bar_shows_tray(BarMonitors::Primary, Some(1), 0));
        assert!(!bar_shows_tray(BarMonitors::Primary, None, 0));
        assert!(bar_shows_tray(BarMonitors::All, Some(0), 0));
        assert!(bar_shows_tray(BarMonitors::All, Some(0), 1));
        assert!(bar_shows_tray(BarMonitors::All, Some(1), 0));
    }
}
