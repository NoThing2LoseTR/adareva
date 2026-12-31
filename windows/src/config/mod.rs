pub mod accent;
pub mod look;
pub mod watch;

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Deserializer};

use crate::brand::{self, before};
use crate::wallpaper::sources::Section;
use crate::window::hotkeys::Hotkey;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn parse(s: &str) -> Option<Rgba> {
        let hex = s.strip_prefix('#')?;
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        match hex.len() {
            6 => Some(Rgba(byte(0)?, byte(2)?, byte(4)?, 0xFF)),
            8 => Some(Rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgba::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!("invalid colour {s:?}, expected \"#RRGGBB\" or \"#RRGGBBAA\""))
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FollowMode {
    #[default]
    #[serde(alias = "other")]
    All,
    Follow,
    Primary,
    Fixed,
}

impl FollowMode {
    pub fn moves(self) -> bool {
        matches!(self, FollowMode::All | FollowMode::Follow)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Gpu {
    #[default]
    Auto,
    Saving,
    Strong,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Floating,
    #[default]
    Hanging,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OpenOn {
    #[default]
    Hover,
    Click,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Idle {
    #[default]
    Clock,
    Line,
    Pill,
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClockDate {
    None,
    Weekday,
    #[default]
    Day,
    Short,
    Iso,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Dodge {
    #[default]
    Slim,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    #[default]
    Glass,
    Solid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    #[default]
    Cpu,
    Memory,
    Gpu,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub start_with_windows: bool,
    pub updates: bool,
    pub updates_by_hand: bool,
    pub show_tray_icon: bool,
    pub follow: FollowMode,
    pub fixed_monitor: Option<String>,
    pub language: String,
    pub windows_accent: bool,
    pub gpu: Gpu,
}

impl General {
    pub fn updates_how(&self) -> crate::update::How {
        use crate::update::How;
        match (self.updates, self.updates_by_hand) {
            (false, _) => How::Off,
            (true, true) => How::ByHand,
            (true, false) => How::Itself,
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self { start_with_windows: true, updates: true, updates_by_hand: false, show_tray_icon: true, follow: FollowMode::default(), fixed_monitor: None, language: crate::i18n::SYSTEM.to_string(), windows_accent: false, gpu: Gpu::Auto }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IslandCfg {
    pub shape: Shape,
    pub collapsed_w: f32,
    pub collapsed_h: f32,
    pub expanded_w: f32,
    pub expanded_h: f32,
    pub radius_collapsed: f32,
    pub radius_expanded: f32,
    pub top_offset: f32,
    pub collapse_delay_ms: u32,
    pub open_on: OpenOn,
    pub key: Hotkey,
    pub hover_delay_ms: u32,
    pub hide_in_fullscreen: bool,
    pub fullscreen_clock: bool,
    pub dodge: Dodge,
    pub idle: Idle,
    pub clock_date: ClockDate,
    pub slim_w: f32,
    pub slim_h: f32,
    pub solid: bool,
    pub opacity: Option<f32>,
    pub music_line: bool,
    pub music_title: bool,
    pub reserve: bool,
    pub clock_size: f32,
    pub tab_icon: f32,
    pub every_screen: bool,
    #[serde(skip)]
    pub music_clock: bool,
    #[serde(skip)]
    pub tabs: usize,
}

pub const CLOCK_SIZE_MIN: f32 = 100.0;
pub const CLOCK_SIZE_MAX: f32 = 150.0;
pub const TAB_ICON: f32 = 21.0;
pub const TAB_ICON_MIN: f32 = 16.0;
pub const TAB_ICON_MAX: f32 = 32.0;

impl IslandCfg {
    pub fn with(&self, key: &str, v: f32) -> Option<IslandCfg> {
        let mut i = self.clone();
        let size = match key {
            "collapsed_w" => &mut i.collapsed_w,
            "collapsed_h" => &mut i.collapsed_h,
            "expanded_w" => &mut i.expanded_w,
            "expanded_h" => &mut i.expanded_h,
            "radius_collapsed" => &mut i.radius_collapsed,
            "radius_expanded" => &mut i.radius_expanded,
            "top_offset" => &mut i.top_offset,
            "clock_size" => &mut i.clock_size,
            "tab_icon" => &mut i.tab_icon,
            "slim_h" => &mut i.slim_h,
            _ => return None,
        };
        *size = v;
        Some(i)
    }

    pub fn clock_scale(&self) -> f32 {
        self.clock_size.clamp(CLOCK_SIZE_MIN, CLOCK_SIZE_MAX) / 100.0
    }

    pub fn icons(&self) -> f32 {
        self.tab_icon.clamp(TAB_ICON_MIN, TAB_ICON_MAX)
    }
}

impl Default for IslandCfg {
    fn default() -> Self {
        Self {
            shape: Shape::Hanging,
            collapsed_w: 200.0,
            collapsed_h: 34.0,
            expanded_w: 640.0,
            expanded_h: 270.0,
            radius_collapsed: 17.0,
            radius_expanded: 14.0,
            top_offset: 8.0,
            collapse_delay_ms: 350,
            open_on: OpenOn::Hover,
            key: Hotkey::default(),
            hover_delay_ms: 250,
            hide_in_fullscreen: true,
            fullscreen_clock: false,
            dodge: Dodge::Off,
            idle: Idle::Clock,
            clock_date: ClockDate::Day,
            slim_w: 120.0,
            slim_h: 6.0,
            solid: false,
            opacity: None,
            music_line: false,
            music_title: false,
            reserve: false,
            clock_size: CLOCK_SIZE_MIN,
            tab_icon: TAB_ICON,
            every_screen: true,
            music_clock: MusicCfg::default().clock,
            tabs: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub backdrop: Backdrop,
    pub tint: Rgba,
    pub text: Rgba,
    pub subtext: Rgba,
    pub accent: Rgba,
    #[serde(skip)]
    pub chosen: bool,
}

const ACCENT: Rgba = Rgba(0x2B, 0xE4, 0xEA, 0xFF);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const WHITE_DIM: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x99);
const INK: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0xFF);
const INK_DIM: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0x99);

impl Default for Theme {
    fn default() -> Self {
        Self {
            backdrop: Backdrop::Glass,
            tint: Rgba(0x1C, 0x1C, 0x1E, 0x80),
            text: WHITE,
            subtext: WHITE_DIM,
            accent: ACCENT,
            chosen: false,
        }
    }
}

pub const OPACITY_MIN: f32 = 20.0;

impl Theme {
    pub fn opacity(&self) -> f32 {
        (f32::from(self.tint.3) / 2.55).round()
    }

    pub fn is_light(&self) -> bool {
        u32::from(self.text.0) + u32::from(self.text.1) + u32::from(self.text.2) < 384
    }

    pub fn face(&self) -> Rgba {
        match self.tint {
            _ if self.is_light() => Rgba(0xFF, 0xFF, 0xFF, 0xB0),
            Rgba(0x14, 0x14, 0x14, _) => Rgba(0x2A, 0x2E, 0x32, 0xFF),
            _ => Rgba(self.text.0, self.text.1, self.text.2, 0x18),
        }
    }

    pub fn edge(&self) -> Rgba {
        Rgba(self.text.0, self.text.1, self.text.2, 0x2E)
    }

    pub fn knob(&self) -> Rgba {
        if self.is_light() { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { Rgba(0x2A, 0x2E, 0x32, 0xFF) }
    }

    fn with_opacity(&self, percent: f32) -> Theme {
        let a = (percent.clamp(OPACITY_MIN, 100.0) * 2.55).round() as u8;
        let backdrop = if a == 0xFF { Backdrop::Solid } else { Backdrop::Glass };
        Theme { backdrop, tint: Rgba(self.tint.0, self.tint.1, self.tint.2, a), chosen: true, ..self.clone() }
    }
}

pub const PANELS: [&str; 14] = [
    "music", "search", "calendar", "notes", "widgets", "wallpapers", "tools", "apps", "taskmgr", "screentime", "clipboard", "notifications", "controls", "upkeep",
];

pub const PANELS_VERSION: u32 = 5;

const LATER_PANELS: [(&str, u32); 5] = [("notes", 1), ("screentime", 1), ("apps", 3), ("controls", 4), ("upkeep", 5)];

const MERGED_PANELS: [(&str, &str); 3] = [("ai", "search"), ("todo", "notes"), ("shelf", "tools")];

fn merged_panels(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in list {
        let name = MERGED_PANELS.iter().find(|(part, _)| name.eq_ignore_ascii_case(part)).map_or(name.as_str(), |(_, tab)| tab);
        if !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    out
}

pub fn with_panel(list: &[String], name: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|p| p.as_str() != name).cloned().collect();
    let before = PANELS.iter().position(|p| *p == name).unwrap_or(PANELS.len());
    let at = PANELS[..before].iter().rev().find_map(|b| out.iter().position(|p| p == b)).map_or(0, |i| i + 1);
    out.insert(at, name.to_string());
    out
}

pub const WALLPAPER_THEME: &str = "wallpaper";

static FROM_WALLPAPER: Mutex<Option<Theme>> = Mutex::new(None);

pub fn set_wallpaper_theme(t: Theme) -> bool {
    let mut kept = FROM_WALLPAPER.lock().unwrap_or_else(|e| e.into_inner());
    let new = kept.as_ref() != Some(&t);
    *kept = Some(t);
    new
}

fn wallpaper_theme() -> Theme {
    FROM_WALLPAPER.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

fn builtin_themes() -> [(&'static str, Theme); 12] {
    let solid = |tint| Theme { backdrop: Backdrop::Solid, tint, ..Theme::default() };
    let glass = |(r, g, b), accent| Theme { tint: Rgba(r, g, b, 0xB8), accent, ..Theme::default() };
    [
        (
            look::ADAREVA_THEME,
            Theme { text: Rgba(0xFC, 0xFC, 0xFC, 0xFF), subtext: Rgba(0xFC, 0xFC, 0xFC, 0xA8), accent: Rgba(0x3D, 0xAE, 0xE9, 0xFF), ..solid(Rgba(0x14, 0x14, 0x14, 0xFF)) },
        ),
        (WALLPAPER_THEME, wallpaper_theme()),
        ("glass", Theme::default()),
        ("mono", Theme { tint: Rgba(0x1C, 0x1C, 0x1E, 0xB8), accent: Rgba(0xE5, 0xE5, 0xEA, 0xFF), ..Theme::default() }),
        ("black", solid(Rgba(0x00, 0x00, 0x00, 0xFF))),
        ("graphite", solid(Rgba(0x2B, 0x2B, 0x2E, 0xFF))),
        (
            "light",
            Theme {
                backdrop: Backdrop::Glass,
                tint: Rgba(0xF2, 0xF2, 0xF7, 0xB3),
                text: INK,
                subtext: INK_DIM,
                accent: ACCENT,
                chosen: false,
            },
        ),
        ("ocean", glass((0x0B, 0x25, 0x3B), Rgba(0x66, 0xCC, 0xFF, 0xFF))),
        ("forest", glass((0x0F, 0x29, 0x1C), Rgba(0x83, 0xE3, 0xA2, 0xFF))),
        ("sunset", glass((0x35, 0x18, 0x14), Rgba(0xFF, 0xA5, 0x6E, 0xFF))),
        ("rose", glass((0x34, 0x13, 0x28), Rgba(0xFF, 0x98, 0xC8, 0xFF))),
        ("violet", glass((0x22, 0x18, 0x3A), Rgba(0xBE, 0xA6, 0xFF, 0xFF))),
    ]
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PopupsCfg {
    pub volume: bool,
    pub mic: bool,
    pub caps_lock: bool,
    pub brightness: bool,
    pub bluetooth: bool,
    pub bluetooth_gone: bool,
    pub notifications: bool,
    pub wifi: bool,
    pub heat: bool,
    pub saver: bool,
    pub duration_ms: u32,
}

impl Default for PopupsCfg {
    fn default() -> Self {
        Self { volume: true, mic: true, caps_lock: true, brightness: true, bluetooth: true, bluetooth_gone: false, notifications: true, wifi: false, heat: true, saver: true, duration_ms: 1500 }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MusicCfg {
    pub lyrics: bool,
    pub closed_lyrics: bool,
    pub tint: bool,
    pub player: String,
    pub icons_only: bool,
    pub clock: bool,
    pub line: MusicLine,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicLine {
    #[default]
    Bars,
    Wave,
    Equaliser,
    Ribbon,
    Pulse,
    Dots,
    Plain,
}

impl MusicLine {
    pub const ALL: [MusicLine; 7] = [MusicLine::Bars, MusicLine::Wave, MusicLine::Equaliser, MusicLine::Ribbon, MusicLine::Pulse, MusicLine::Dots, MusicLine::Plain];

    pub fn id(self) -> &'static str {
        match self {
            MusicLine::Bars => "bars",
            MusicLine::Wave => "wave",
            MusicLine::Equaliser => "equaliser",
            MusicLine::Ribbon => "ribbon",
            MusicLine::Pulse => "pulse",
            MusicLine::Dots => "dots",
            MusicLine::Plain => "plain",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            MusicLine::Bars => k!("Sound wave"),
            MusicLine::Wave => k!("Wavy line"),
            MusicLine::Equaliser => k!("Equaliser"),
            MusicLine::Ribbon => k!("Ribbon of light"),
            MusicLine::Pulse => k!("Heartbeat"),
            MusicLine::Dots => k!("Hopping dots"),
            MusicLine::Plain => k!("Plain line"),
        }
    }

    pub fn next(self) -> MusicLine {
        let at = Self::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

impl Default for MusicCfg {
    fn default() -> Self {
        Self { lyrics: false, closed_lyrics: false, tint: false, player: String::new(), icons_only: false, clock: true, line: MusicLine::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AiCfg {
    pub hidden: Vec<String>,
    pub order: Vec<String>,
    pub apps: Vec<AiApp>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AiApp {
    pub name: String,
    pub target: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AppsCfg {
    pub list: Vec<AiApp>,
    pub suggested: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CalendarCfg {
    pub notes: bool,
}

impl Default for CalendarCfg {
    fn default() -> Self {
        Self { notes: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClipboardCfg {
    pub enabled: bool,
    pub max_items: usize,
    pub capture_private: bool,
    pub paste_on_click: bool,
    pub skip_apps: Vec<String>,
}

impl Default for ClipboardCfg {
    fn default() -> Self {
        Self { enabled: true, max_items: 200, capture_private: brand::ALL_ON && !crate::store::STORE, paste_on_click: true, skip_apps: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NotificationsCfg {
    pub enabled: bool,
    pub muted_apps: Vec<String>,
    pub without_banners: bool,
}

impl Default for NotificationsCfg {
    fn default() -> Self {
        Self { enabled: true, muted_apps: Vec::new(), without_banners: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VerticalAlign {
    #[default]
    Centre,
    Top,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarMonitors {
    #[default]
    All,
    Primary,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarEdge {
    #[default]
    Auto,
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarHide {
    Off,
    #[default]
    Maximized,
    Always,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BatteryOpens {
    #[default]
    Island,
    Windows,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarWidth {
    #[default]
    Fit,
    Full,
    Maximized,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum QuickButton {
    #[default]
    Auto,
    Always,
    Never,
}

impl QuickButton {
    pub fn shows(self, has_battery: bool) -> bool {
        match self {
            QuickButton::Auto => !has_battery,
            QuickButton::Always => true,
            QuickButton::Never => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartLogo {
    #[default]
    Accent,
    Windows,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarSpeed {
    Calm,
    #[default]
    Normal,
    Quick,
}

impl BarSpeed {
    pub fn pace(self) -> f32 {
        match self {
            BarSpeed::Calm => 1.5,
            BarSpeed::Normal => 1.0,
            BarSpeed::Quick => 0.6,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarApps {
    #[default]
    All,
    Screen,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarShape {
    #[default]
    Notch,
    Island,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusItem {
    Tray,
    Mic,
    Network,
    Sound,
    Language,
    Battery,
    Quick,
    Clock,
}

pub const DEFAULT_STATUS_ORDER: [StatusItem; 8] = [
    StatusItem::Tray, StatusItem::Mic, StatusItem::Language, StatusItem::Network,
    StatusItem::Sound, StatusItem::Quick, StatusItem::Battery, StatusItem::Clock,
];

pub fn normalize_status_order(configured: &[StatusItem]) -> Vec<StatusItem> {
    let mut order = Vec::with_capacity(DEFAULT_STATUS_ORDER.len());
    for &item in configured.iter().chain(&DEFAULT_STATUS_ORDER) {
        if !order.contains(&item) {
            order.push(item);
        }
    }
    order
}

pub fn resolved_status_order(configured: &[StatusItem]) -> [StatusItem; 8] {
    normalize_status_order(configured).try_into().expect("each status item appears once")
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskbarCfg {
    pub enabled: bool,
    pub preview: bool,
    pub monitors: BarMonitors,
    pub shape: BarShape,
    pub edge: BarEdge,
    pub autohide: bool,
    pub under: bool,
    pub hide: BarHide,
    pub screens: Vec<String>,
    pub apps: BarApps,
    pub tray: BarMonitors,
    pub badges: bool,
    pub zoom: bool,
    pub highlight: bool,
    pub speed: BarSpeed,
    pub vertical_align: VerticalAlign,
    pub recycle_bin: bool,
    pub desktop: bool,
    pub desktop_line: bool,
    pub search: bool,
    pub mic: bool,
    pub network: bool,
    pub net_speed: bool,
    pub sound: bool,
    pub quick: QuickButton,
    pub battery: BatteryOpens,
    pub language: bool,
    pub ime: bool,
    pub start_logo: StartLogo,
    pub start: bool,
    pub width: BarWidth,
    pub clock: bool,
    pub wheel_volume: bool,
    pub middle_close: bool,
    pub height: f32,
    pub gap: f32,
    pub icons: f32,
    pub pinned: Option<Vec<String>>,
    pub windows_pins: Option<Vec<String>>,
    pub tray_order: Vec<String>,
    pub tray_shown: Vec<String>,
    pub tray_hidden: Vec<String>,
    pub status_order: Vec<StatusItem>,
}

impl Default for TaskbarCfg {
    fn default() -> Self {
        Self {
            enabled: false,
            preview: false,
            monitors: BarMonitors::All,
            shape: BarShape::Notch,
            edge: BarEdge::Auto,
            autohide: true,
            under: false,
            hide: BarHide::Maximized,
            screens: Vec::new(),
            apps: BarApps::All,
            tray: BarMonitors::Primary,
            badges: true,
            zoom: true,
            highlight: true,
            speed: BarSpeed::Normal,
            vertical_align: VerticalAlign::Centre,
            recycle_bin: false,
            desktop: false,
            desktop_line: true,
            search: true,
            mic: true,
            network: true,
            net_speed: false,
            sound: true,
            quick: QuickButton::Auto,
            battery: BatteryOpens::Island,
            language: true,
            ime: false,
            start_logo: StartLogo::Accent,
            start: true,
            width: BarWidth::Fit,
            clock: false,
            wheel_volume: false,
            middle_close: false,
            height: 48.0,
            gap: 8.0,
            icons: 100.0,
            pinned: None,
            windows_pins: None,
            tray_order: Vec::new(),
            tray_shown: Vec::new(),
            tray_hidden: Vec::new(),
            status_order: Vec::new(),
        }
    }
}

impl TaskbarCfg {
    pub fn keeps_room(&self, hide: BarHide) -> bool {
        hide == BarHide::Off && !self.under
    }

    pub fn hiding(&self) -> BarHide {
        if self.autohide { self.hide } else { BarHide::Off }
    }

    pub fn on_screen(&self, at: usize, count: usize) -> Option<BarHide> {
        let own = self.screens.get(at).filter(|_| count > 1).map_or("", String::as_str);
        match (own, at) {
            ("none", _) => None,
            (_, 0) => Some(self.hiding()),
            ("off", _) => Some(BarHide::Off),
            ("maximized", _) => Some(BarHide::Maximized),
            ("always", _) => Some(BarHide::Always),
            _ if self.monitors == BarMonitors::Primary => None,
            _ => Some(self.hiding()),
        }
    }

    pub fn with_screen(&self, at: usize, count: usize, how: &str) -> Vec<String> {
        let mut all: Vec<String> = (0..count)
            .map(|i| match self.on_screen(i, count) {
                None => "none",
                Some(_) if i == 0 => "",
                Some(BarHide::Off) => "off",
                Some(BarHide::Maximized) => "maximized",
                Some(BarHide::Always) => "always",
            })
            .map(String::from)
            .collect();
        all.extend(self.screens.iter().skip(count).cloned());
        if let Some(own) = all.get_mut(at) {
            *own = if at == 0 && how != "none" { "" } else { how }.to_string();
        }
        all
    }

    pub fn height_dip(&self) -> f32 {
        self.height.clamp(32.0, 72.0)
    }

    pub fn icon_scale(&self) -> f32 {
        self.icons.clamp(100.0, 150.0) / 100.0
    }

    pub fn gap_dip(&self) -> f32 {
        match self.shape {
            BarShape::Notch => 0.0,
            BarShape::Island => self.gap.clamp(0.0, 24.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskMgrCfg {
    pub rows: usize,
    pub sort: SortBy,
    pub history: PastTime,
}

impl Default for TaskMgrCfg {
    fn default() -> Self {
        Self { rows: 8, sort: SortBy::Cpu, history: PastTime::OneYear }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum PastTime {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "1 week")]
    OneWeek,
    #[serde(rename = "3 months")]
    ThreeMonths,
    #[serde(rename = "1 year")]
    OneYear,
    #[serde(rename = "2 years")]
    TwoYears,
    #[serde(rename = "forever")]
    Forever,
}

impl PastTime {
    pub const ALL: [PastTime; 6] = [PastTime::Off, PastTime::OneWeek, PastTime::ThreeMonths, PastTime::OneYear, PastTime::TwoYears, PastTime::Forever];

    pub fn name(self) -> &'static str {
        match self {
            PastTime::Off => "off",
            PastTime::OneWeek => "1 week",
            PastTime::ThreeMonths => "3 months",
            PastTime::OneYear => "1 year",
            PastTime::TwoYears => "2 years",
            PastTime::Forever => "forever",
        }
    }

    pub const fn days(self) -> Option<i64> {
        match self {
            PastTime::Off => None,
            PastTime::OneWeek => Some(7),
            PastTime::ThreeMonths => Some(92),
            PastTime::OneYear => Some(366),
            PastTime::TwoYears => Some(731),
            PastTime::Forever => Some(i64::MAX),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    #[default]
    Auto,
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    pub fn name(self) -> &'static str {
        match self {
            TempUnit::Auto => "auto",
            TempUnit::Celsius => "celsius",
            TempUnit::Fahrenheit => "fahrenheit",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
pub enum KeepTime {
    #[default]
    #[serde(rename = "2 weeks")]
    TwoWeeks,
    #[serde(rename = "3 months")]
    ThreeMonths,
    #[serde(rename = "1 year")]
    OneYear,
    #[serde(rename = "2 years")]
    TwoYears,
}

impl KeepTime {
    pub fn name(self) -> &'static str {
        match self {
            KeepTime::TwoWeeks => "2 weeks",
            KeepTime::ThreeMonths => "3 months",
            KeepTime::OneYear => "1 year",
            KeepTime::TwoYears => "2 years",
        }
    }

    pub const fn days(self) -> i64 {
        match self {
            KeepTime::TwoWeeks => 14,
            KeepTime::ThreeMonths => 92,
            KeepTime::OneYear => 366,
            KeepTime::TwoYears => 731,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ScreenTimeCfg {
    pub keep: KeepTime,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct WidgetsCfg {
    pub place: String,
    pub units: TempUnit,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpkeepCfg {
    pub remind: bool,
}

impl Default for UpkeepCfg {
    fn default() -> Self {
        Self { remind: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct WallpapersCfg {
    pub daily: bool,
    pub from: Section,
    pub on_battery: bool,
}

impl WallpapersCfg {
    pub fn section(&self) -> Option<Section> {
        self.daily.then_some(self.from)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SaverCfg {
    pub enabled: bool,
    pub wait_min: u32,
    pub lock: bool,
    pub lock_screen: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SensorsCfg {
    pub enabled: bool,
    pub wifi: bool,
    pub usb: bool,
    pub port: u16,
    pub pc: PcCfg,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PcCfg {
    pub psu: u32,
    pub cpu_max: u32,
    pub gpu_max: u32,
    pub light: Vec<u32>,
    pub ram: String,
    pub names: Vec<OwnName>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OwnName {
    pub of: String,
    pub name: String,
}

impl Default for SensorsCfg {
    fn default() -> Self {
        Self { enabled: brand::ALL_ON, wifi: brand::ALL_ON, usb: true, port: 8642, pc: PcCfg::default() }
    }
}

pub const SAVER_WAIT_MIN: u32 = 1;
pub const SAVER_WAIT_MAX: u32 = 60;

impl SaverCfg {
    pub fn wait_secs(&self) -> u32 {
        self.wait_min.clamp(SAVER_WAIT_MIN, SAVER_WAIT_MAX) * 60
    }
}

impl Default for SaverCfg {
    fn default() -> Self {
        Self { enabled: brand::ALL_ON, wait_min: 5, lock: true, lock_screen: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PreviewCfg {
    pub enabled: bool,
}

impl Default for PreviewCfg {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchCfg {
    pub key: Hotkey,
    pub ask: String,
    pub new_window: Vec<String>,
}

impl Default for SearchCfg {
    fn default() -> Self {
        Self { key: Hotkey::parse("alt+space").unwrap_or_default(), ask: String::new(), new_window: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScreenshotsCfg {
    pub key: Hotkey,
    pub copy: bool,
}

impl Default for ScreenshotsCfg {
    fn default() -> Self {
        Self { key: Hotkey::parse(if brand::ALL_ON { "printscreen" } else { "ctrl+printscreen" }).unwrap_or_default(), copy: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub island: IslandCfg,
    pub theme: String,
    pub look_version: u32,
    pub themes: BTreeMap<String, Theme>,
    pub panels: Vec<String>,
    pub panels_version: u32,
    pub popups: PopupsCfg,
    pub music: MusicCfg,
    pub calendar: CalendarCfg,
    pub clipboard: ClipboardCfg,
    pub notifications: NotificationsCfg,
    pub taskmgr: TaskMgrCfg,
    pub screentime: ScreenTimeCfg,
    pub taskbar: TaskbarCfg,
    pub widgets: WidgetsCfg,
    pub wallpapers: WallpapersCfg,
    pub search: SearchCfg,
    pub preview: PreviewCfg,
    pub screenshots: ScreenshotsCfg,
    pub ai: AiCfg,
    pub apps: AppsCfg,
    pub saver: SaverCfg,
    pub sensors: SensorsCfg,
    pub upkeep: UpkeepCfg,
}

impl Default for Config {
    fn default() -> Self {
        let mut c = Self {
            general: General::default(),
            island: IslandCfg::default(),
            theme: look::ADAREVA_THEME.into(),
            look_version: 0,
            themes: BTreeMap::new(),
            panels: PANELS.map(String::from).to_vec(),
            panels_version: 0,
            popups: PopupsCfg::default(),
            music: MusicCfg::default(),
            calendar: CalendarCfg::default(),
            clipboard: ClipboardCfg::default(),
            notifications: NotificationsCfg::default(),
            taskmgr: TaskMgrCfg::default(),
            screentime: ScreenTimeCfg::default(),
            taskbar: TaskbarCfg::default(),
            widgets: WidgetsCfg::default(),
            wallpapers: WallpapersCfg::default(),
            search: SearchCfg::default(),
            preview: PreviewCfg::default(),
            screenshots: ScreenshotsCfg::default(),
            ai: AiCfg::default(),
            apps: AppsCfg::default(),
            saver: SaverCfg::default(),
            sensors: SensorsCfg::default(),
            upkeep: UpkeepCfg::default(),
        };
        c.island.tabs = crate::panels::panel_order(&c.panels).len();
        c.add_builtin_themes();
        c
    }
}

impl Config {
    fn add_builtin_themes(&mut self) {
        for (name, theme) in builtin_themes() {
            self.themes.entry(name.to_string()).or_insert(theme);
        }
    }

    pub fn theme_names(&self) -> Vec<&str> {
        let built_in = builtin_themes().map(|(n, _)| n);
        let own = self.themes.keys().map(String::as_str).filter(|n| !built_in.contains(n));
        built_in.into_iter().chain(own).collect()
    }

    fn add_later_panels(&mut self) {
        if self.panels.is_empty() {
            return;
        }
        self.panels = merged_panels(&self.panels);
        for (name, since) in LATER_PANELS {
            if since > self.panels_version && !self.panels.iter().any(|p| p.eq_ignore_ascii_case(name)) {
                self.panels = with_panel(&self.panels, name);
            }
        }
    }

    pub fn wide_music(&self) -> bool {
        self.island.music_title || (self.music.lyrics && self.music.closed_lyrics)
    }

    pub fn closed_theme(&self) -> Theme {
        let theme = self.active_theme().clone();
        match theme.tint {
            Rgba(_, _, _, 0xFF) if self.theme == look::ADAREVA_THEME => Theme { tint: Rgba(0, 0, 0, 0xFF), ..theme },
            _ => theme,
        }
    }

    pub fn active_theme(&self) -> &Theme {
        self.themes
            .get(&self.theme)
            .or_else(|| self.themes.get("glass"))
            .expect("built-in glass theme is always present")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(l) => write!(f, "config.toml line {l}: {}", self.message),
            None => write!(f, "config.toml: {}", self.message),
        }
    }
}

pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let mut cfg: Config = toml::from_str(text).map_err(|e| ConfigError {
        line: e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1),
        message: e.message().to_string(),
    })?;
    if before::THEME == Some(cfg.theme.as_str()) {
        cfg.theme = look::ADAREVA_THEME.into();
    }
    cfg.add_builtin_themes();
    accent::apply(&mut cfg, text);
    if let Some(percent) = cfg.island.opacity {
        cfg.themes = cfg.themes.iter().map(|(name, t)| (name.clone(), t.with_opacity(percent))).collect();
    }
    cfg.add_later_panels();
    cfg.island.music_clock = cfg.music.clock;
    cfg.island.tabs = crate::panels::panel_order(&cfg.panels).len();
    if !cfg.island.every_screen && cfg.general.follow == FollowMode::All && !says(text, "general", "follow") {
        cfg.general.follow = FollowMode::Follow;
    }
    Ok(cfg)
}

const MOST_LEFT_OUT: usize = 60;

pub fn parse_most(text: &str) -> Result<(Config, Vec<ConfigError>), ConfigError> {
    let mut lines: Vec<&str> = text.lines().collect();
    let mut left_out: Vec<ConfigError> = Vec::new();
    loop {
        let e = match parse(&lines.join("\n")) {
            Ok(c) => {
                let says = |l: &&str| !l.trim().is_empty() && !l.trim_start().starts_with('#');
                return if left_out.is_empty() || lines.iter().any(says) { Ok((c, left_out)) } else { Err(left_out.swap_remove(0)) };
            }
            Err(e) => e,
        };
        let at = e.line.map(|l| l.wrapping_sub(1)).filter(|at| lines.get(*at).is_some_and(|l| !l.is_empty()));
        let (Some(at), true) = (at, left_out.len() < MOST_LEFT_OUT) else { return Err(e) };
        let header = |l: &str| l.trim_start().starts_with('[');
        if header(lines[at]) {
            let end = lines[at + 1..].iter().position(|l| header(l)).map_or(lines.len(), |n| at + 1 + n);
            lines[at..end].fill("");
        } else {
            lines[at] = "";
        }
        left_out.push(e);
    }
}

impl ConfigError {
    pub fn is_slip(&self) -> bool {
        !self.message.starts_with("unknown")
    }
}

fn slips_of(left_out: &[ConfigError]) -> Vec<String> {
    left_out.iter().filter(|e| e.is_slip()).map(|e| e.message.clone()).collect()
}

impl Config {
    pub fn let_nothing_go(&mut self, text: &str) {
        let chosen = |table: &str, key: &str, now: &str| {
            text.parse::<toml::Table>().is_ok_and(|t| t.get(table).and_then(|t| t.get(key)).and_then(|v| v.as_str()) == Some(now))
        };
        if self.screentime.keep == KeepTime::TwoWeeks && !chosen("screentime", "keep", self.screentime.keep.name()) {
            self.screentime.keep = KeepTime::TwoYears;
        }
        if self.taskmgr.history == PastTime::OneYear && !chosen("taskmgr", "history", self.taskmgr.history.name()) {
            let off = text.lines().filter_map(|l| l.split_once('=')).any(|(k, v)| k.trim() == "history" && v.trim().starts_with("\"off\""));
            self.taskmgr.history = if off { PastTime::Off } else { PastTime::Forever };
        }
    }
}

fn says(text: &str, table: &str, key: &str) -> bool {
    text.parse::<toml::Table>().is_ok_and(|t| t.get(table).is_some_and(|t| t.get(key).is_some()))
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = crate::store::folder() {
        return dir;
    }
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("data")));
    let dir = beside.unwrap_or_else(|| PathBuf::from("data"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.toml")
}

pub struct ConfigHolder {
    pub current: Config,
    slips: Vec<String>,
}

impl ConfigHolder {
    pub fn reload(&mut self, text: &str) -> Result<(), ConfigError> {
        let (mut cfg, left_out) = parse_most(text)?;
        if !left_out.is_empty() {
            cfg.let_nothing_go(text);
        }
        let slips = slips_of(&left_out);
        if let Some(e) = left_out.into_iter().find(|e| slips.contains(&e.message) && !self.slips.contains(&e.message)) {
            return Err(e);
        }
        *self = ConfigHolder { current: cfg, slips };
        Ok(())
    }

    pub fn new(current: Config, text: &str) -> ConfigHolder {
        let slips = parse_most(text).map(|(_, left_out)| slips_of(&left_out)).unwrap_or_default();
        ConfigHolder { current, slips }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_opacity_goes_for_every_theme_and_keeps_its_colours() {
        let plain = parse("theme = \"black\"").unwrap();
        assert_eq!((plain.active_theme().opacity(), plain.active_theme().chosen), (100.0, false));
        let c = parse("theme = \"black\"\n[island]\nopacity = 60").unwrap();
        assert_eq!((c.active_theme().backdrop, c.active_theme().tint), (Backdrop::Glass, Rgba(0, 0, 0, 153)));
        assert!(c.themes.values().all(|t| t.opacity() == 60.0 && t.chosen));
        assert_eq!(parse("[island]\nopacity = 100").unwrap().active_theme().backdrop, Backdrop::Solid);
        assert_eq!(parse("[island]\nopacity = 0").unwrap().active_theme().opacity(), OPACITY_MIN);
    }

    #[test]
    fn taskbar_defaults_off_48_all_monitors_not_imported() {
        let t = Config::default().taskbar;
        assert!(!t.enabled && !t.preview);
        assert_eq!((t.monitors, t.edge, t.height, t.pinned.clone()), (BarMonitors::All, BarEdge::Auto, 48.0, None));
    }

    #[test]
    fn an_empty_status_order_keeps_the_usual_dock_order() {
        for text in ["", "[taskbar]\nstatus_order = []"] {
            let order = parse(text).unwrap().taskbar.status_order;
            assert!(order.is_empty());
            assert_eq!(resolved_status_order(&order), DEFAULT_STATUS_ORDER);
        }
    }

    #[test]
    fn the_dock_accepts_a_new_order_for_all_its_status_items() {
        use StatusItem::*;
        let t = parse("[taskbar]\nstatus_order = ['clock', 'sound', 'network', 'battery', 'mic', 'tray', 'quick', 'language']").unwrap().taskbar;
        let order = [Clock, Sound, Network, Battery, Mic, Tray, Quick, Language];
        assert_eq!(t.status_order, order);
        assert_eq!(resolved_status_order(&t.status_order), order);
    }

    #[test]
    fn a_repeated_status_item_keeps_its_first_place() {
        use StatusItem::*;
        let t = parse("[taskbar]\nstatus_order = ['sound', 'clock', 'sound', 'tray', 'clock']").unwrap().taskbar;
        assert_eq!(normalize_status_order(&t.status_order), [Sound, Clock, Tray, Mic, Language, Network, Quick, Battery]);
    }

    #[test]
    fn missing_status_items_follow_in_their_usual_order() {
        use StatusItem::*;
        let t = parse("[taskbar]\nstatus_order = ['battery', 'network']").unwrap().taskbar;
        assert_eq!(normalize_status_order(&t.status_order), [Battery, Network, Tray, Mic, Language, Sound, Quick, Clock]);
    }

    #[test]
    fn an_unknown_status_item_is_rejected() {
        assert!(parse("[taskbar]\nstatus_order = ['clock', 'unknown']").is_err());
    }

    #[test]
    fn an_island_dock_gap_defaults_to_8_and_is_clamped() {
        let island = TaskbarCfg { shape: BarShape::Island, ..TaskbarCfg::default() };
        assert_eq!(island.gap_dip(), 8.0);
        assert_eq!(TaskbarCfg { gap: 99.0, ..island }.gap_dip(), 24.0);
    }

    #[test]
    fn the_dock_hangs_flush_from_its_edge_by_default() {
        let t = TaskbarCfg::default();
        assert_eq!((t.shape, t.gap_dip()), (BarShape::Notch, 0.0));
        assert_eq!(parse("[taskbar]\nshape = \"island\"\n").unwrap().taskbar.shape, BarShape::Island);
    }

    #[test]
    fn the_dock_hides_over_maximised_windows_by_default() {
        assert_eq!(TaskbarCfg::default().hiding(), BarHide::Maximized);
        let hiding = |text: &str| parse(text).unwrap().taskbar.hiding();
        assert_eq!(hiding("[taskbar]\nhide = \"always\"\n"), BarHide::Always);
        assert_eq!(hiding("[taskbar]\nautohide = false\nhide = \"always\"\n"), BarHide::Off);
    }

    #[test]
    fn edge_parses_and_defaults_to_auto() {
        assert_eq!(TaskbarCfg::default().edge, BarEdge::Auto);
        assert_eq!(parse("[taskbar]\nedge = \"left\"\n").unwrap().taskbar.edge, BarEdge::Left);
    }

    #[test]
    fn the_dock_fits_its_apps_until_chosen_otherwise() {
        assert_eq!(TaskbarCfg::default().width, BarWidth::Fit);
        for (text, w) in [("fit", BarWidth::Fit), ("full", BarWidth::Full), ("maximized", BarWidth::Maximized)] {
            assert_eq!(parse(&format!("[taskbar]\nwidth = \"{text}\"\n")).unwrap().taskbar.width, w);
        }
    }

    #[test]
    fn the_keyboard_language_shows_and_start_keeps_the_accent_until_chosen() {
        let t = TaskbarCfg::default();
        assert!(t.language);
        assert_eq!(t.start_logo, StartLogo::Accent);
        let c = parse("[taskbar]\nlanguage = false\nstart_logo = \"windows\"\n").unwrap();
        assert!(!c.taskbar.language);
        assert_eq!(c.taskbar.start_logo, StartLogo::Windows);
    }

    #[test]
    fn what_the_pc_did_is_kept_for_a_year_until_chosen() {
        assert_eq!(parse("").unwrap().taskmgr.history, PastTime::OneYear);
        assert_eq!(parse("[taskmgr]\nrows = 9").unwrap().taskmgr.history, PastTime::OneYear);
        for k in [PastTime::Off, PastTime::OneWeek, PastTime::ThreeMonths, PastTime::OneYear, PastTime::TwoYears, PastTime::Forever] {
            assert_eq!(parse(&format!("[taskmgr]\nhistory = \"{}\"", k.name())).unwrap().taskmgr.history, k);
        }
    }

    #[test]
    fn screen_time_is_kept_for_two_weeks_until_chosen() {
        assert_eq!(parse("").unwrap().screentime.keep, KeepTime::TwoWeeks);
        assert_eq!(parse("[screentime]").unwrap().screentime.keep, KeepTime::TwoWeeks);
        for k in [KeepTime::TwoWeeks, KeepTime::ThreeMonths, KeepTime::OneYear, KeepTime::TwoYears] {
            assert_eq!(parse(&format!("[screentime]\nkeep = \"{}\"", k.name())).unwrap().screentime.keep, k);
        }
        assert_eq!(KeepTime::TwoWeeks.days(), crate::screentime::RECENT);
    }

    #[test]
    fn wifi_popups_are_off_until_chosen() {
        assert!(!PopupsCfg::default().wifi);
        assert!(PopupsCfg::default().bluetooth);
        assert!(!PopupsCfg::default().bluetooth_gone);
    }

    #[test]
    fn the_clock_stays_beside_the_music_until_turned_off() {
        assert!(MusicCfg::default().clock);
        assert!(IslandCfg::default().music_clock);
        let off = parse("[music]
clock = false
").unwrap();
        assert!(!off.music.clock);
        assert!(!off.island.music_clock, "the island makes no room for it");
    }

    #[test]
    fn the_music_colour_on_the_island_is_off_until_chosen() {
        assert!(!MusicCfg::default().tint);
        assert!(parse("[music]
tint = true
").unwrap().music.tint);
    }

    #[test]
    fn the_recycle_bin_is_on_the_dock_only_when_asked_for() {
        assert!(!TaskbarCfg::default().recycle_bin);
        assert!(parse("[taskbar]\nrecycle_bin = true").unwrap().taskbar.recycle_bin);
    }

    #[test]
    fn the_docks_speed_and_show_desktop_are_read() {
        let d = TaskbarCfg::default();
        assert_eq!((d.speed, d.desktop), (BarSpeed::Normal, false));
        let c = parse("[taskbar]
speed = \"calm\"
desktop = true
").unwrap();
        assert_eq!((c.taskbar.speed, c.taskbar.desktop), (BarSpeed::Calm, true));
        assert_eq!(parse("[taskbar]
speed = \"quick\"
").unwrap().taskbar.speed, BarSpeed::Quick);
        assert!(BarSpeed::Calm.pace() > BarSpeed::Normal.pace() && BarSpeed::Normal.pace() > BarSpeed::Quick.pace());
        assert_eq!(BarSpeed::Normal.pace(), 1.0);
    }

    #[test]
    fn the_quick_settings_button_takes_the_place_of_a_missing_battery_unless_told() {
        let t = parse("").unwrap().taskbar;
        assert_eq!(t.quick, QuickButton::Auto);
        assert_eq!((QuickButton::Auto.shows(true), QuickButton::Auto.shows(false)), (false, true));
        assert_eq!((QuickButton::Always.shows(true), QuickButton::Never.shows(false)), (true, false));
        let always = parse("[taskbar]\nquick = \"always\"\n").unwrap().taskbar;
        assert_eq!(always.quick, QuickButton::Always);
    }

    #[test]
    fn taskbar_section_parses() {
        let c = parse("[taskbar]\nenabled = true\nmonitors = \"primary\"\ngap = 4\nheight = 100\npinned = ['C:\\x.exe']\n").unwrap();
        assert!(c.taskbar.enabled);
        assert_eq!((c.taskbar.monitors, c.taskbar.gap), (BarMonitors::Primary, 4.0));
        assert_eq!(c.taskbar.height_dip(), 72.0);
        assert_eq!(c.taskbar.pinned, Some(vec!["C:\\x.exe".to_string()]));
    }

    #[test]
    fn the_new_dock_and_island_options_default_to_todays_look() {
        let d = parse("").unwrap();
        assert!(d.taskbar.desktop_line, "Show desktop keeps its line");
        assert!(!d.taskbar.under, "maximised windows stop beside a dock that stays");
        assert!(!d.taskbar.wheel_volume, "the wheel over the dock does nothing");
        assert!(!d.taskbar.middle_close, "the middle button opens another window");
        assert!(parse("[taskbar]\nmiddle_close = true").unwrap().taskbar.middle_close);
        assert!(!d.island.music_line, "music shows on the closed island");
        let c = parse("[taskbar]\ndesktop_line = false\nunder = true\nwheel_volume = true\n[island]\nmusic_line = true").unwrap();
        assert!(!c.taskbar.desktop_line && c.taskbar.under && c.taskbar.wheel_volume && c.island.music_line);
    }

    #[test]
    fn only_a_dock_that_stays_and_is_not_floated_over_keeps_room() {
        let room = |toml: &str| {
            let t = parse(toml).unwrap().taskbar;
            t.keeps_room(t.hiding())
        };
        assert!(!room(""), "auto-hide gives windows the whole screen");
        assert!(room("[taskbar]\nautohide = false"));
        assert!(!room("[taskbar]\nautohide = false\nunder = true"));
    }

    #[test]
    fn each_screens_dock_hides_in_its_own_way() {
        let t = |toml: &str| parse(toml).unwrap().taskbar;
        let all = |t: &TaskbarCfg, n: usize| (0..n).map(|i| t.on_screen(i, n)).collect::<Vec<_>>();
        use BarHide::*;
        assert_eq!(all(&t(""), 2), [Some(Maximized); 2], "as before, where nothing is said");
        assert_eq!(all(&t("[taskbar]\nmonitors = \"primary\"\nautohide = false"), 3), [Some(Off), None, None]);
        let one = t("[taskbar]\nautohide = false\nscreens = [\"\", \"always\"]");
        assert_eq!(all(&one, 2), [Some(Off), Some(Always)]);
        assert_eq!(all(&one, 1), [Some(Off)], "a laptop taken from its desk");
        assert_eq!(all(&t("[taskbar]\nmonitors = \"primary\"\nscreens = [\"none\", \"off\", \"what\"]"), 3), [None, Some(Off), None]);
        assert_eq!(all(&t("[taskbar]\nscreens = [\"none\"]"), 1), [Some(Maximized)], "the last screen has its dock");
        assert_eq!(one.with_screen(0, 2, "maximized"), ["", "always"]);
        assert_eq!(TaskbarCfg::default().with_screen(2, 3, "none"), ["", "maximized", "none"]);
        assert_eq!(t("[taskbar]\nscreens = [\"none\", \"off\", \"always\"]").with_screen(1, 2, "maximized"), ["none", "maximized", "always"]);
    }

    #[test]
    fn the_battery_opens_the_island_unless_windows_is_chosen() {
        assert_eq!(parse("").unwrap().taskbar.battery, BatteryOpens::Island);
        assert_eq!(parse("[taskbar]\nbattery = \"windows\"").unwrap().taskbar.battery, BatteryOpens::Windows);
    }

    #[test]
    fn the_tray_icon_shows_until_it_is_turned_off() {
        assert!(parse("").unwrap().general.show_tray_icon);
        assert!(!parse("[general]\nshow_tray_icon = false\n").unwrap().general.show_tray_icon);
    }

    #[test]
    fn taskbar_vertical_align_defaults_to_centre_and_parses_top() {
        assert_eq!(parse("").unwrap().taskbar.vertical_align, VerticalAlign::Centre);
        assert_eq!(parse("[taskbar]\nvertical_align = \"top\"\n").unwrap().taskbar.vertical_align, VerticalAlign::Top);
    }

    #[test]
    fn taskbar_tray_defaults_to_primary_and_parses_all() {
        assert_eq!(parse("").unwrap().taskbar.tray, BarMonitors::Primary);
        assert_eq!(parse("[taskbar]\ntray = \"all\"\n").unwrap().taskbar.tray, BarMonitors::All);
        assert_eq!(parse("[taskbar]\ntray = \"primary\"\n").unwrap().taskbar.tray, BarMonitors::Primary);
    }

    #[test]
    fn the_language_follows_windows_unless_chosen() {
        assert_eq!(parse("").unwrap().general.language, "system");
        assert_eq!(parse("[general]\nlanguage = \"pt-BR\"").unwrap().general.language, "pt-BR");
        let odd = parse("[general]\nlanguage = \"tlh\"").expect("unknown language still loads");
        assert_eq!(crate::i18n::resolve(&odd.general.language, "ja-JP"), crate::i18n::Lang::Ja);
        assert!(parse("[general]\nlanguage = 3").is_err());
    }

    #[test]
    fn empty_text_gives_defaults() {
        let c = parse("").unwrap();
        assert_eq!(c.panels, PANELS);
        assert_eq!(c.theme, look::ADAREVA_THEME);
        assert_eq!(c.closed_theme().tint, Rgba(0, 0, 0, 0xFF));
        assert!(!c.music.lyrics);
        assert_eq!(c.clipboard.max_items, 200);
        assert_eq!(c.island.collapsed_w, 200.0);
        assert_eq!(c.island.shape, Shape::Hanging);
    }

    #[test]
    fn new_tabs_join_an_older_list_once() {
        let panels = |text: &str| parse(text).unwrap().panels;
        assert_eq!(panels("panels = [\"controls\", \"calendar\", \"clipboard\"]"), ["controls", "upkeep", "calendar", "notes", "apps", "screentime", "clipboard"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]"), ["music", "notes", "tools", "apps", "screentime", "controls", "upkeep"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 1"), ["music", "tools", "apps", "controls", "upkeep"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 2"), ["music", "tools", "apps", "controls", "upkeep"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 3"), ["music", "tools", "controls", "upkeep"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 4"), ["music", "tools", "upkeep"], "turned off since: it stays off");
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 5"), ["music", "tools"]);
    }

    #[test]
    fn the_tabs_that_became_parts_go_into_their_tabs() {
        let panels = |text: &str| parse(text).unwrap().panels;
        let old = "panels = [\"music\", \"search\", \"ai\", \"calendar\", \"todo\", \"notes\", \"tools\", \"shelf\", \"controls\"]\npanels_version = 2";
        assert_eq!(panels(old), ["music", "search", "calendar", "notes", "tools", "apps", "controls", "upkeep"]);
        assert_eq!(panels("panels = [\"AI\", \"music\", \"todo\", \"shelf\"]\npanels_version = 5"), ["search", "music", "notes", "tools"]);
        assert_eq!(merged_panels(&["shelf", "tools", "todo"].map(String::from)), ["tools", "notes"]);
    }

    #[test]
    fn the_apps_tab_keeps_its_list_in_order() {
        let c = parse("[apps]\nlist = [{ name = \"Calculator\", target = \"shell:AppsFolder\\\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App\" }, { name = \"Vesktop\", target = \"shell:AppsFolder\\\\dev.vencord.vesktop\" }]\nsuggested = true").unwrap();
        assert_eq!(c.apps.list.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Calculator", "Vesktop"]);
        assert_eq!(c.apps.list[0].target, "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
        assert!(c.apps.suggested);
        assert!(!parse("").unwrap().apps.suggested);
        let mine = AiApp { name: "Vesktop".into(), target: r"C:\Betikler\vesktop.vbs".into(), icon: r"shell:AppsFolder\dev.vencord.vesktop".into() };
        let c = parse(&format!("[apps]\nlist = {}", crate::ai::apps_toml(&[mine.clone(), c.apps.list[0].clone()]))).unwrap();
        assert_eq!(c.apps.list[0], mine);
        assert_eq!(c.apps.list[1].icon, "");
    }

    #[test]
    fn user_theme_overrides_builtin_and_builtins_remain() {
        let c = parse("[themes.black]\nbackdrop=\"solid\"\ntint=\"#101010\"").unwrap();
        assert_eq!(c.themes["black"].tint, Rgba(0x10, 0x10, 0x10, 0xFF));
        assert!(c.themes.contains_key("glass"));
    }

    #[test]
    fn themes_are_listed_built_in_ones_first() {
        let c = parse("[themes.aqua]\ntint=\"#101010\"").unwrap();
        let names = c.theme_names();
        assert_eq!((names[0], names[1], *names.last().unwrap()), ("adareva", "wallpaper", "aqua"));
        assert_eq!(names.len(), c.themes.len());
        assert_eq!(parse("theme = \"ocean\"").unwrap().active_theme().accent, Rgba(0x66, 0xCC, 0xFF, 0xFF));
    }

    #[test]
    fn unknown_key_is_error_with_line() {
        let e = parse("theme = \"glass\"\ntheem = \"x\"").unwrap_err();
        assert_eq!(e.line, Some(2));
    }

    #[test]
    fn bad_color_is_error() {
        assert!(parse("[themes.x]\ntint=\"blue\"").is_err());
    }

    #[test]
    fn reload_keeps_last_good_on_error() {
        let mut h = ConfigHolder::new(parse("theme=\"black\"").unwrap(), "theme=\"black\"");
        assert!(h.reload("theme = ").is_err());
        assert_eq!(h.current.theme, "black");
    }

    #[test]
    fn a_line_not_understood_takes_no_other_setting_with_it() {
        let text = "theme = \"black\"\nsecret_of_2030 = 1\n[taskbar]\nenabled = true\nheight = \"tall\"\nedge = \"middle\"\ngap = 4\n[holograms]\nenabled = false\ngap = 9\n[general]\nfollow = \"primary\"";
        let (c, left_out) = parse_most(text).unwrap();
        assert_eq!((c.theme.as_str(), c.taskbar.enabled, c.taskbar.gap, c.general.follow), ("black", true, 4.0, FollowMode::Primary));
        assert_eq!((c.taskbar.height, c.taskbar.edge), (48.0, BarEdge::Auto), "as if they weren't there");
        let mut lines: Vec<usize> = left_out.iter().filter_map(|e| e.line).collect();
        lines.sort();
        assert_eq!(lines, [2, 5, 6, 8], "each with its line; what stood under a section goes with it");
        assert_eq!(slips_of(&left_out).len(), 1, "only the height is a slip: {left_out:?}");
        assert!(parse_most("theme = \"black\"").unwrap().1.is_empty());
        assert!(parse_most("").is_ok() && parse_most("# nothing yet\n").is_ok());
        assert!(parse_most("# mine\ntheme = \nwhat is this\n").is_err(), "nothing of it is understood");
        let mut h = ConfigHolder::new(c, text);
        assert!(h.reload(&text.replace("gap = 4", "gap = 5")).is_ok());
        assert_eq!(h.current.taskbar.gap, 5.0);
        assert_eq!((h.current.screentime.keep, h.current.taskmgr.history), (KeepTime::TwoYears, PastTime::Forever), "nothing goes at a change either");
        assert!(h.reload(&text.replace("gap = 4", "gap = \"wide\"")).is_err());
        assert_eq!(h.current.taskbar.gap, 5.0, "a new one: the last good value stays");
    }

    #[test]
    fn the_island_opens_on_hover_without_a_key_by_default() {
        let island = parse("").unwrap().island;
        assert_eq!(island.open_on, OpenOn::Hover);
        assert!(island.key.is("off"));
        assert_eq!(parse("[island]\nopen_on = \"hover\"\nkey = \"off\"").unwrap().island, island);
    }

    #[test]
    fn the_island_can_open_with_a_click_or_a_key() {
        let island = parse("[island]\nopen_on = \"click\"\nkey = \"alt+`\"").unwrap().island;
        assert_eq!(island.open_on, OpenOn::Click);
        assert!(island.key.is("alt+`"));
    }

    #[test]
    fn the_island_rejects_unknown_ways_to_open() {
        for value in ["double", "Click", ""] {
            assert!(parse(&format!("[island]\nopen_on = \"{value}\"")).is_err());
        }
    }

    #[test]
    fn island_defaults_include_hover_dwell_and_no_dodge() {
        let i = parse("").unwrap().island;
        assert_eq!(i.hover_delay_ms, 250);
        assert_eq!(i.dodge, Dodge::Off, "Adareva stays whole over maximised windows");
        assert_eq!((i.slim_w, i.slim_h), (120.0, 6.0));
        assert_eq!(parse("[island]
dodge = \"slim\"").unwrap().island.dodge, Dodge::Slim);
    }

    #[test]
    fn parse_accepts_utf8_bom_from_editors() {
        assert_eq!(parse("\u{FEFF}theme = \"black\"").unwrap().theme, "black");
    }

    #[test]
    fn unknown_theme_name_falls_back_to_glass() {
        let c = parse("theme=\"nope\"").unwrap();
        assert_eq!(c.active_theme().backdrop, Backdrop::Glass);
    }

    #[test]
    fn clock_size_defaults_to_100_and_clamps_to_100_150() {
        let def = parse("").unwrap().island;
        assert_eq!(def.clock_size, 100.0);
        assert_eq!(def.clock_scale(), 1.0);
        assert_eq!(parse("[island]\nclock_size = 135").unwrap().island.clock_scale(), 1.35);
        assert_eq!(parse("[island]\nclock_size = 50").unwrap().island.clock_scale(), 1.0);
        assert_eq!(parse("[island]\nclock_size = 250").unwrap().island.clock_scale(), 1.5);
    }

    #[test]
    fn closed_lyrics_defaults_off_and_parses() {
        assert!(!parse("").unwrap().music.closed_lyrics);
        assert!(parse("[music]\nclosed_lyrics = true\n").unwrap().music.closed_lyrics);
    }
}
