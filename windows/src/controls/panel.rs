use windows::Win32::System::SystemInformation::GetTickCount64;

use super::access::AccessItem;
use super::audio::{AppVolume, SYSTEM_SOUNDS};
use super::bluetooth;
use super::project::{self, ProjectMode};
use super::service::{ControlAction, ControlsState, DetailKind, Service};
use super::system::KEYS_CAST;
use super::wifi::LOCATION_OFF;
use crate::config::{IslandCfg, Rgba, Theme};
use crate::events::AppEvent;
use crate::i18n::{percent, tr, trf};
use crate::layout::{OPEN_EXTRA_MOST, RectF};
use crate::monitors::ScreenName;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::app_icons;
use crate::ui::hit::{Action, HitRegion, clip_hits};
use crate::ui::kit::{self, CAPTION_H, fade};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::tabs::content_height;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slider {
    Volume,
    Brightness(usize),
    App(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileId {
    Wifi,
    Bluetooth,
    NightLight,
    Quiet,
    Lock,
    Sleep,
    Airplane,
    EnergySaver,
    Hotspot,
    Nearby,
    Project,
    Cast,
    LiveCaptions,
    Accessibility,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CtlAction {
    Slider(Slider),
    Slide(Slider, f32, bool),
    SpeakerMute,
    MicMute,
    Outputs(Option<usize>),
    CloseOutputs,
    PickOutput(Option<usize>),
    AppMute(usize),
    Toggle(TileId),
    More(TileId),
    Page(&'static str),
    Back,
    Rescan,
    MoreSettings,
    Help,
    WifiRow(usize),
    BtRow(usize),
    AccessRow(AccessItem),
    ProjectRow(ProjectMode),
    CastRow,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowControl {
    None,
    Switch(bool),
    Button(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Line(LineIcon),
    Glyph(char),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    pub sign: Sign,
    pub title: String,
    pub sub: Option<String>,
    pub selected: bool,
    pub control: RowControl,
    pub action: Option<CtlAction>,
}

const WIFI_BARS: [char; 5] = ['\u{E871}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];

fn row(sign: Sign, title: &str, sub: Option<String>, selected: bool, control: RowControl, action: Option<CtlAction>) -> DetailRow {
    DetailRow { sign, title: title.to_string(), sub, selected, control, action }
}

fn wifi_rows(st: &ControlsState, pending: Option<&str>) -> Vec<DetailRow> {
    st.networks
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let sub = match (pending == Some(n.ssid.as_str()), n.connected, n.secure) {
                (true, _, _) => tr("Working on it…"),
                (_, true, true) => tr("Connected, secured"),
                (_, true, false) => tr("Connected"),
                (_, false, true) => tr("Secured"),
                (_, false, false) => tr("Open network"),
            };
            let button = if n.connected { tr("Disconnect") } else { tr("Connect") };
            let sign = Sign::Glyph(WIFI_BARS[usize::from(n.bars.min(4))]);
            row(sign, &n.ssid, Some(sub.into()), n.connected, RowControl::Button(button), Some(CtlAction::WifiRow(i)))
        })
        .collect()
}

fn bt_rows(st: &ControlsState, pending: Option<&str>) -> Vec<DetailRow> {
    st.bt_devices
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let battery = st.bt_connected.as_ref().filter(|(name, _)| d.connected && *name == d.name).and_then(|(_, pct)| *pct);
            let sub = if pending == Some(d.address.as_str()) {
                tr("Working on it…").to_string()
            } else if let Some(pct) = battery {
                format!("{} \u{00B7} {}", tr("Connected"), percent(pct))
            } else if d.connected {
                tr("Connected").to_string()
            } else {
                tr("Paired").to_string()
            };
            let sign = Sign::Line(if d.audio { LineIcon::Speaker } else { LineIcon::Bluetooth });
            let (control, action) = if d.audio {
                (RowControl::Button(if d.connected { tr("Disconnect") } else { tr("Connect") }), Some(CtlAction::BtRow(i)))
            } else {
                (RowControl::None, None)
            };
            row(sign, &d.name, Some(sub), d.connected, control, action)
        })
        .collect()
}

fn access_rows(st: &ControlsState) -> Vec<DetailRow> {
    let a = &st.access;
    [
        (AccessItem::Magnifier, LineIcon::Search, tr("Magnifier"), a.magnifier),
        (AccessItem::ColorFilters, LineIcon::Sun, tr("Color filters"), a.color_filters),
        (AccessItem::Narrator, LineIcon::Person, tr("Narrator"), a.narrator),
        (AccessItem::MonoAudio, LineIcon::Speaker, tr("Mono audio"), a.mono_audio),
        (AccessItem::LiveCaptions, LineIcon::Captions, tr("Live captions"), a.live_captions),
        (AccessItem::StickyKeys, LineIcon::Pin, tr("Sticky keys"), a.sticky_keys),
        (AccessItem::VoiceAccess, LineIcon::Mic, tr("Voice access"), a.voice_access),
    ]
    .into_iter()
    .filter_map(|(item, icon, title, on)| {
        let on = on?;
        Some(row(Sign::Line(icon), title, None, false, RowControl::Switch(on), Some(CtlAction::AccessRow(item))))
    })
    .collect()
}

fn project_rows(st: &ControlsState) -> Vec<DetailRow> {
    project::ALL
        .into_iter()
        .map(|m| {
            let icon = match m {
                ProjectMode::PcOnly | ProjectMode::SecondOnly => LineIcon::Screen,
                ProjectMode::Duplicate | ProjectMode::Extend => LineIcon::Screens,
            };
            row(Sign::Line(icon), project::label(m), None, st.project == Some(m), RowControl::None, Some(CtlAction::ProjectRow(m)))
        })
        .collect()
}

fn cast_rows(st: &ControlsState) -> Vec<DetailRow> {
    st.cast_targets.iter().map(|n| row(Sign::Line(LineIcon::Cast), n, None, false, RowControl::None, Some(CtlAction::CastRow))).collect()
}

pub fn detail_rows(kind: DetailKind, st: &ControlsState, pending: Option<&str>) -> Vec<DetailRow> {
    match kind {
        DetailKind::Wifi => wifi_rows(st, pending),
        DetailKind::Bluetooth => bt_rows(st, pending),
        DetailKind::Accessibility => access_rows(st),
        DetailKind::Project => project_rows(st),
        DetailKind::Cast => cast_rows(st),
    }
}

fn detail_title(kind: DetailKind) -> &'static str {
    match kind {
        DetailKind::Wifi => tr("Wi-Fi"),
        DetailKind::Bluetooth => tr("Bluetooth"),
        DetailKind::Accessibility => tr("Accessibility"),
        DetailKind::Project => tr("Project"),
        DetailKind::Cast => tr("Cast"),
    }
}

fn detail_link(kind: DetailKind) -> (&'static str, &'static str) {
    match kind {
        DetailKind::Wifi => (tr("More Wi-Fi settings"), "ms-settings:network-wifi"),
        DetailKind::Bluetooth => (tr("More Bluetooth settings"), "ms-settings:bluetooth"),
        DetailKind::Accessibility => (tr("More accessibility settings"), "ms-settings:easeofaccess"),
        DetailKind::Project | DetailKind::Cast => (tr("More display settings"), "ms-settings:display"),
    }
}

fn detail_empty(kind: DetailKind, st: &ControlsState) -> &'static str {
    match kind {
        DetailKind::Bluetooth if !st.list_ready && st.list_slow => {
            tr("Windows hasn't found your Bluetooth devices. If its own Bluetooth page keeps searching too, Windows can look for the problem.")
        }
        DetailKind::Wifi if !st.list_ready => tr("Looking… Windows may ask for your location first"),
        _ if !st.list_ready => tr("Looking…"),
        DetailKind::Wifi if st.wifi == Some(false) => tr("Wi-Fi is off"),
        DetailKind::Wifi if location_off(kind, st) => tr(LOCATION_OFF),
        DetailKind::Wifi => tr("No networks found"),
        DetailKind::Bluetooth if st.bluetooth == Some(false) => tr("Bluetooth is off"),
        DetailKind::Bluetooth => tr("No paired devices"),
        DetailKind::Cast => tr("No wireless displays found"),
        DetailKind::Accessibility | DetailKind::Project => tr("Not available"),
    }
}

fn location_off(kind: DetailKind, st: &ControlsState) -> bool {
    let empty = st.list_ready && st.wifi != Some(false) && st.networks.is_empty();
    kind == DetailKind::Wifi && empty && st.error.as_deref() == Some(LOCATION_OFF)
}

const LOCATION_PAGE: &str = "ms-settings:privacy-location";

const TROUBLESHOOT: &str = "ms-settings:troubleshoot";

fn detail_help(kind: DetailKind, st: &ControlsState) -> Option<(&'static str, &'static str)> {
    if location_off(kind, st) {
        return Some((tr("Location"), LOCATION_PAGE));
    }
    (kind == DetailKind::Bluetooth && !st.list_ready && st.list_slow).then_some((tr("Troubleshoot"), TROUBLESHOOT))
}

fn detail_kind_of(id: TileId) -> Option<DetailKind> {
    Some(match id {
        TileId::Wifi => DetailKind::Wifi,
        TileId::Bluetooth => DetailKind::Bluetooth,
        TileId::Accessibility => DetailKind::Accessibility,
        TileId::Project => DetailKind::Project,
        TileId::Cast => DetailKind::Cast,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileState {
    On,
    Off,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileKind {
    Switch,
    Split,
    Open,
    Press,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileSpec {
    pub id: TileId,
    pub icon: LineIcon,
    pub title: &'static str,
    pub note: String,
    pub suffix: Option<String>,
    pub state: TileState,
    pub kind: TileKind,
}

const PAGES: [(LineIcon, &str, &str); 9] = [
    (LineIcon::Screen, k!("Screen layout"), "ms-settings:display"),
    (LineIcon::Globe, k!("Network"), "ms-settings:network-status"),
    (LineIcon::Speaker, k!("Sound"), "ms-settings:sound"),
    (LineIcon::Bluetooth, k!("Bluetooth"), "ms-settings:bluetooth"),
    (LineIcon::Printer, k!("Printers"), "ms-settings:printers"),
    (LineIcon::Power, k!("Power"), "ms-settings:powersleep"),
    (LineIcon::Refresh, k!("Updates"), "ms-settings:windowsupdate"),
    (LineIcon::Chip, k!("Device Manager"), "devmgmt.msc"),
    (LineIcon::Gear, k!("Windows settings"), "ms-settings:"),
];

const SEND_EVERY_MS: u64 = 33;
const COLUMN_GAP: f32 = 16.0;
const BLOCK_GAP: f32 = 10.0;
const UNDER_CAPTION: f32 = 4.0;
const HEAD_LINE_H: f32 = 22.0;
const LINE_H: f32 = 28.0;
const APP_H: f32 = 27.0;
const APPS_SHOWN: usize = 5;
const WHEEL_LEVEL: f32 = 0.02;
const SCREEN_H: f32 = 25.0;
const SIGN_W: f32 = 26.0;
const SIGN: f32 = 19.0;
const APP_ICON: f32 = 18.0;
const BAR_H: f32 = 16.0;
const NAMES_PART: f32 = 0.32;
const NAMES_GAP: f32 = 8.0;
const PERCENT_W: f32 = 36.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_ROWS: usize = 4;
const ERROR_H: f32 = 16.0;
const TILE_H: f32 = 45.0;
const TILE_GAP: f32 = 6.0;
const TILE_ROWS: usize = 7;
const TILE_R: f32 = 10.0;
const ARROW_W: f32 = 24.0;
const BAR_ROOM: f32 = 9.0;
const OUTPUT_ROW_H: f32 = 28.0;
const OUTPUT_GAP: f32 = 2.0;
const DETAIL_ROW_H: f32 = 42.0;
const HEAD_H: f32 = 30.0;
const HELP_W: f32 = 120.0;
const WHEEL_STEP: f32 = 42.0;
const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const GLYPH_MUTE: char = '\u{E74F}';
const GLYPH_VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
const GLYPH_BATTERY_FULL: char = '\u{E83F}';
const GLYPH_BATTERY_0: u32 = 0xE850;
const GLYPH_CHARGING_0: u32 = 0xE85A;
const GLYPH_CHARGING_9: char = '\u{E83E}';
const GLYPH_CHARGING_FULL: char = '\u{EA93}';
const CHARGING: Rgba = Rgba(0x34, 0xC7, 0x59, 0xFF);
const CHARGING_ON_LIGHT: Rgba = Rgba(0x24, 0x8A, 0x3D, 0xFF);

pub fn should_send(last: Option<u64>, now: u64, done: bool) -> bool {
    done || last.is_none_or(|t| now.saturating_sub(t) >= SEND_EVERY_MS)
}

pub fn merged(mut incoming: ControlsState, dragging: Option<(Slider, f32)>) -> ControlsState {
    match dragging {
        Some((Slider::Volume, v)) => incoming.volume = incoming.volume.map(|(_, m)| (v, m)),
        Some((Slider::Brightness(i), v)) => {
            if let Some((_, level)) = incoming.screens.get_mut(i) {
                *level = v;
            }
        }
        Some((Slider::App(i), v)) => {
            if let Some(a) = incoming.apps.get_mut(i) {
                a.level = v;
            }
        }
        None => {}
    }
    incoming
}

fn switch(v: Option<bool>) -> TileState {
    match v {
        Some(true) => TileState::On,
        Some(false) => TileState::Off,
        None => TileState::Missing,
    }
}

fn stands(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => tr("On"),
        Some(false) => tr("Off"),
        None => tr("Not available"),
    }
}

pub fn tiles(st: &ControlsState) -> Vec<TileSpec> {
    let says = |id, icon, title, v: Option<bool>, note: String, kind| TileSpec { id, icon, title, note, suffix: None, state: switch(v), kind };
    let t = |id, icon, title, v: Option<bool>| says(id, icon, title, v, stands(v).into(), TileKind::Switch);
    let does = |id, icon, title, note: &str, kind| says(id, icon, title, Some(false), note.into(), kind);
    let network = st.wifi_name.clone().filter(|n| st.wifi == Some(true) && !n.is_empty()).unwrap_or(stands(st.wifi).into());
    let (device, battery) = bluetooth::tile_label(st.bluetooth, st.bt_connected.as_ref(), stands(st.bluetooth));
    let help = format!("{}, {}", tr("Magnifier"), tr("Narrator"));
    let mut all = vec![
        says(TileId::Wifi, LineIcon::Wifi, tr("Wi-Fi"), st.wifi, network, TileKind::Split),
        TileSpec { suffix: battery, ..says(TileId::Bluetooth, LineIcon::Bluetooth, tr("Bluetooth"), st.bluetooth, device, TileKind::Split) },
        t(TileId::NightLight, LineIcon::Moon, tr("Night light"), st.night_light),
        t(TileId::Quiet, if st.quiet == Some(true) { LineIcon::BellOff } else { LineIcon::Bell }, tr("Do not disturb"), st.quiet),
        t(TileId::EnergySaver, LineIcon::Leaf, tr("Energy saver"), st.energy_saver),
        does(TileId::Lock, LineIcon::Lock, tr("Lock the screen"), "Win + L", TileKind::Press),
        does(TileId::Sleep, LineIcon::Sleep, tr("Sleep"), tr("Puts the PC to sleep"), TileKind::Press),
        t(TileId::Airplane, LineIcon::Plane, tr("Airplane mode"), st.airplane),
        t(TileId::Hotspot, LineIcon::Hotspot, tr("Mobile hotspot"), st.hotspot),
        t(TileId::Nearby, LineIcon::Share, tr("Nearby sharing"), st.nearby),
        does(TileId::Project, LineIcon::Screens, tr("Project"), st.project.map_or("Win + P", project::label), TileKind::Open),
        does(TileId::Cast, LineIcon::Cast, tr("Cast"), tr("To a wireless screen"), TileKind::Open),
        t(TileId::LiveCaptions, LineIcon::Captions, tr("Live captions"), Some(st.live_captions)),
        does(TileId::Accessibility, LineIcon::Person, tr("Accessibility"), &help, TileKind::Open),
    ];
    all.retain(|t| t.id != TileId::EnergySaver || t.state != TileState::Missing);
    all
}

fn present_first(mut all: Vec<TileSpec>) -> Vec<TileSpec> {
    all.sort_by_key(|t| t.state == TileState::Missing);
    all
}

fn flip(st: &mut ControlsState, id: TileId) -> Option<ControlAction> {
    fn toggle(v: &mut Option<bool>) -> Option<bool> {
        let on = !(*v)?;
        *v = Some(on);
        Some(on)
    }
    Some(match id {
        TileId::Wifi => ControlAction::Wifi(toggle(&mut st.wifi)?),
        TileId::Bluetooth => ControlAction::Bluetooth(toggle(&mut st.bluetooth)?),
        TileId::Airplane => ControlAction::Airplane(toggle(&mut st.airplane)?),
        TileId::NightLight => ControlAction::NightLight(toggle(&mut st.night_light)?),
        TileId::Quiet => ControlAction::Quiet(toggle(&mut st.quiet)?),
        TileId::Hotspot => ControlAction::Hotspot(toggle(&mut st.hotspot)?),
        TileId::Nearby => ControlAction::Nearby(toggle(&mut st.nearby)?),
        TileId::EnergySaver => {
            let on = toggle(&mut st.energy_saver)?;
            if let Some(there) = &mut st.across
                && let Some((_, level)) = st.screens.iter_mut().find(|(name, _)| *name == ScreenName::BuiltIn)
            {
                std::mem::swap(there, level);
            }
            ControlAction::EnergySaver(on)
        }
        TileId::LiveCaptions => {
            st.live_captions = !st.live_captions;
            ControlAction::LiveCaptions(st.live_captions)
        }
        TileId::Lock => ControlAction::Lock,
        TileId::Sleep => ControlAction::Sleep,
        TileId::Accessibility | TileId::Cast | TileId::Project => return None,
    })
}

fn share(v: f32) -> String {
    percent((v.clamp(0.0, 1.0) * 100.0).round() as i32)
}

pub(crate) fn volume_glyph(level: f32, muted: bool) -> char {
    if muted || level <= 0.0 {
        return GLYPH_MUTE;
    }
    GLYPH_VOLUME[((level * 3.0).ceil() as usize).min(3)]
}

pub(crate) fn volume_icon(level: f32, muted: bool) -> LineIcon {
    if muted || level <= 0.0 { LineIcon::SpeakerOff } else { LineIcon::Speaker }
}

pub(crate) fn battery_glyph(pct: u8, charging: bool) -> char {
    let tenth = ((f32::from(pct) / 10.0).round() as u32).min(10);
    let pick = |base: u32| char::from_u32(base + tenth).unwrap_or(GLYPH_BATTERY_FULL);
    match (charging, tenth) {
        (false, 10) => GLYPH_BATTERY_FULL,
        (false, _) => pick(GLYPH_BATTERY_0),
        (true, 10) => GLYPH_CHARGING_FULL,
        (true, 9) => GLYPH_CHARGING_9,
        (true, _) => pick(GLYPH_CHARGING_0),
    }
}

pub(crate) fn battery_color(charging: bool, theme: &Theme) -> Rgba {
    match (charging, theme.is_light()) {
        (false, _) => theme.text,
        (true, false) => CHARGING,
        (true, true) => CHARGING_ON_LIGHT,
    }
}

fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn left_height(apps: usize, screens: usize, chip_rows: usize) -> f32 {
    let caption = CAPTION_H + UNDER_CAPTION;
    let sound = HEAD_LINE_H + LINE_H + apps.min(APPS_SHOWN) as f32 * APP_H;
    let light = if screens > 0 { BLOCK_GAP + caption + screens as f32 * SCREEN_H } else { 0.0 };
    sound + light + BLOCK_GAP + caption + chips_height(chip_rows)
}

fn tiles_height(rows: usize) -> f32 {
    rows as f32 * (TILE_H + TILE_GAP) - TILE_GAP
}

fn chips_height(rows: usize) -> f32 {
    (rows as f32 * (kit::CHIP_H + CHIP_GAP) - CHIP_GAP).max(0.0)
}

#[derive(Clone, Debug, PartialEq)]
enum Pick {
    Windows,
    App(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Detail,
    Outputs,
    Apps,
    Tiles,
}

pub struct ControlsPanel {
    service: Option<Service>,
    state: Option<ControlsState>,
    dragging: Option<(Slider, f32)>,
    last_send: Option<u64>,
    picking: Option<Pick>,
    outputs_scroll: f32,
    apps_scroll: f32,
    tiles_scroll: f32,
    at: (f32, f32),
    left_end_x: f32,
    apps_view: RectF,
    bars: Vec<(RectF, Slider)>,
    tall: f32,
    usual: f32,
    measured: bool,
    fresh: bool,
    crossing: bool,
    detail: Option<DetailKind>,
    detail_scroll: f32,
    pending: Option<String>,
}

impl ControlsPanel {
    pub fn new() -> Self {
        ControlsPanel {
            service: None,
            state: None,
            dragging: None,
            last_send: None,
            picking: None,
            outputs_scroll: 0.0,
            apps_scroll: 0.0,
            tiles_scroll: 0.0,
            at: (0.0, 0.0),
            left_end_x: 0.0,
            apps_view: RectF::default(),
            bars: Vec::new(),
            tall: left_height(1, 1, CHIP_ROWS),
            usual: content_height(IslandCfg::default().expanded_h),
            measured: false,
            fresh: false,
            crossing: false,
            detail: None,
            detail_scroll: 0.0,
            pending: None,
        }
    }

    fn act(&self, a: ControlAction) {
        if let Some(s) = &self.service {
            s.act(a);
        }
    }

    fn slide(&mut self, s: Slider, f: f32, done: bool) -> bool {
        let Some(st) = &mut self.state else { return false };
        let action = match s {
            Slider::Volume => match st.volume {
                Some((_, muted)) => {
                    st.volume = Some((f, muted && f <= 0.0));
                    ControlAction::Volume(f)
                }
                None => return false,
            },
            Slider::Brightness(i) => {
                let Some((_, level)) = st.screens.get_mut(i) else { return false };
                *level = f;
                ControlAction::Brightness(i, f)
            }
            Slider::App(i) => {
                let Some(a) = st.apps.get_mut(i) else { return false };
                (a.level, a.muted) = (f, a.muted && f <= 0.0);
                ControlAction::AppVolume(a.key.clone(), f)
            }
        };
        self.dragging = (!done).then_some((s, f));
        let now = tick_ms();
        if should_send(self.last_send, now, done) {
            self.act(action);
            self.last_send = if done { None } else { Some(now) };
        }
        true
    }

    fn list_outputs(&mut self, app: Option<usize>) -> bool {
        let Some(st) = &self.state else { return false };
        let (pick, chosen) = match app {
            None => (Pick::Windows, st.outputs.iter().position(|o| o.default)),
            Some(i) => {
                let Some(a) = st.apps.get(i) else { return false };
                (Pick::App(a.key.clone()), a.output.as_ref().and_then(|id| st.outputs.iter().position(|o| o.id == *id)).map(|i| i + 1))
            }
        };
        self.picking = Some(pick);
        let step = OUTPUT_ROW_H + OUTPUT_GAP;
        self.outputs_scroll = chosen.filter(|i| *i >= 5).map_or(0.0, |i| (i - 3) as f32 * step);
        true
    }

    fn pick_output(&mut self, i: Option<usize>) -> bool {
        let Some(pick) = self.picking.take() else { return false };
        let Some(st) = &mut self.state else { return true };
        let id = i.and_then(|i| st.outputs.get(i)).map(|o| o.id.clone());
        let action = match pick {
            Pick::Windows => {
                let Some(id) = id else { return true };
                for o in &mut st.outputs {
                    o.default = o.id == id;
                }
                ControlAction::OutputDevice(id)
            }
            Pick::App(key) => {
                if let Some(a) = st.apps.iter_mut().find(|a| a.key == key) {
                    a.output = id.clone();
                }
                ControlAction::AppOutput(key, id)
            }
        };
        self.act(action);
        true
    }

    fn open_detail(&mut self, kind: DetailKind) -> bool {
        self.detail = Some(kind);
        self.detail_scroll = 0.0;
        self.pending = None;
        self.act(ControlAction::Detail(Some(kind)));
        true
    }

    fn close_detail(&mut self) -> bool {
        self.detail = None;
        self.pending = None;
        self.act(ControlAction::Detail(None));
        true
    }

    fn toggle_app_mute(&mut self, i: usize) -> bool {
        let Some(st) = &mut self.state else { return false };
        let Some(app) = st.apps.get_mut(i) else { return false };
        app.muted = !app.muted;
        let a = ControlAction::AppMute(app.key.clone(), app.muted);
        self.act(a);
        true
    }

    fn row_action(&mut self, a: &CtlAction) -> bool {
        let Some(st) = &mut self.state else { return false };
        let out = match a {
            CtlAction::WifiRow(i) => st.networks.get(*i).map(|n| {
                self.pending = Some(n.ssid.clone());
                if n.connected { ControlAction::WifiDisconnect } else { ControlAction::WifiConnect(n.clone()) }
            }),
            CtlAction::BtRow(i) => st.bt_devices.get(*i).filter(|d| d.audio).map(|d| {
                self.pending = Some(d.address.clone());
                ControlAction::BtConnect(d.address.clone(), !d.connected)
            }),
            CtlAction::AccessRow(item) => {
                let a = &mut st.access;
                let slot = match item {
                    AccessItem::Magnifier => &mut a.magnifier,
                    AccessItem::ColorFilters => &mut a.color_filters,
                    AccessItem::Narrator => &mut a.narrator,
                    AccessItem::MonoAudio => &mut a.mono_audio,
                    AccessItem::LiveCaptions => &mut a.live_captions,
                    AccessItem::StickyKeys => &mut a.sticky_keys,
                    AccessItem::VoiceAccess => &mut a.voice_access,
                };
                slot.map(|on| {
                    *slot = Some(!on);
                    ControlAction::Access(*item, !on)
                })
            }
            CtlAction::ProjectRow(m) => {
                st.project = Some(*m);
                Some(ControlAction::Project(*m))
            }
            CtlAction::CastRow => Some(ControlAction::Keys(KEYS_CAST)),
            _ => None,
        };
        match out {
            Some(c) => {
                self.act(c);
                true
            }
            None => false,
        }
    }

    fn draw_left(&mut self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) -> f32 {
        let line = |y: f32, h: f32| RectF { y, h, ..r };
        let names = names_w(p, r.w, st);
        let mut y = r.y;
        draw_output(p, line(y, HEAD_LINE_H), st, hits);
        y += HEAD_LINE_H;
        draw_volume(p, line(y, LINE_H), st, hits);
        y += LINE_H;
        let pages = place_pages(p, r.w);
        let shown = self.apps_shown(st, pages.last().map_or(0, |(_, _, row)| row + 1));
        y += self.draw_mixer(p, line(y, APP_H), st, shown, names, hits);
        if !st.screens.is_empty() {
            y += BLOCK_GAP;
            kit::caption(p, line(y, CAPTION_H), tr("Brightness"));
            y += CAPTION_H + UNDER_CAPTION;
            draw_screens(p, line(y, SCREEN_H), &st.screens, names, hits);
            y += st.screens.len() as f32 * SCREEN_H;
        }
        y += BLOCK_GAP;
        kit::caption(p, line(y, CAPTION_H), tr("Settings"));
        if let Some((pct, charging)) = st.battery {
            draw_battery(p, line(y, CAPTION_H), pct, charging);
        }
        y += CAPTION_H + UNDER_CAPTION;
        y += draw_pages(p, line(y, kit::CHIP_H), &pages, hits);
        if let Some(e) = &st.error {
            y += UNDER_CAPTION;
            let t = TextStyle { size: 11.0, color: DANGER, ..TextStyle::default() };
            p.text(tr(e), line(y, ERROR_H), &t);
            y += ERROR_H;
        }
        y - r.y
    }

    fn apps_shown(&self, st: &ControlsState, chip_rows: usize) -> usize {
        let error = if st.error.is_some() { UNDER_CAPTION + ERROR_H } else { 0.0 };
        let room = self.usual + OPEN_EXTRA_MOST - error;
        let most = st.apps.len().min(APPS_SHOWN);
        (1..=most).rev().find(|n| left_height(*n, st.screens.len(), chip_rows).ceil() <= room).unwrap_or(most.min(1))
    }

    fn draw_mixer(&mut self, p: &mut Painter, first: RectF, st: &ControlsState, shown: usize, names: f32, hits: &mut Vec<HitRegion>) -> f32 {
        let all = st.apps.len();
        let view = RectF { h: shown as f32 * APP_H, ..first };
        let total = all as f32 * APP_H;
        self.apps_scroll = self.apps_scroll.clamp(0.0, total - view.h);
        self.apps_view = if all > shown { view } else { RectF::default() };
        if self.zone() == Zone::Apps {
            crate::ui::scroll::report(RectF { w: view.w + BAR_ROOM, ..view }, self.apps_scroll, total, false, WHEEL_STEP);
        }
        let first_hit = hits.len();
        p.push_clip(view);
        for (i, a) in st.apps.iter().enumerate() {
            let r = RectF { y: first.y - self.apps_scroll + i as f32 * APP_H, ..first };
            if r.y + r.h >= view.y && r.y <= view.y + view.h {
                draw_app(p, r, a, i, names, st.outputs.len() > 1, hits);
            }
        }
        p.pop_clip();
        clip_hits(hits, first_hit, view);
        view.h
    }

    fn draw_outputs(&mut self, p: &mut Painter, r: RectF, pick: &Pick, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let app = match pick {
            Pick::Windows => None,
            Pick::App(key) => st.apps.iter().find(|a| a.key == *key),
        };
        let title = app.map_or(tr("Sound output").to_string(), |a| format!("{} \u{00B7} {}", a.name, tr("Sound output")));
        let list = list_head(p, r, &title, CtlAction::CloseOutputs, hits);
        let mut rows: Vec<(String, bool, Option<usize>)> = Vec::new();
        if *pick != Pick::Windows {
            let windows = st.outputs.iter().find(|o| o.default).map_or("\u{2013}", |o| o.name.as_str());
            rows.push((trf("As Windows ({})", &[&windows]), app.is_none_or(|a| a.output.is_none()), None));
        }
        let chosen = |o: &super::audio::Output| if *pick == Pick::Windows { o.default } else { app.is_some_and(|a| a.output.as_deref() == Some(o.id.as_str())) };
        rows.extend(st.outputs.iter().enumerate().map(|(i, o)| (o.name.clone(), chosen(o), Some(i))));
        let step = OUTPUT_ROW_H + OUTPUT_GAP;
        let total = (rows.len() as f32 * step - OUTPUT_GAP).max(0.0);
        self.outputs_scroll = self.outputs_scroll.clamp(0.0, (total - list.h).max(0.0));
        if self.zone() == Zone::Outputs {
            crate::ui::scroll::report(list, self.outputs_scroll, total, false, WHEEL_STEP);
        }
        let theme = p.theme.clone();
        let first_hit = hits.len();
        p.push_clip(list);
        let mut y = list.y - self.outputs_scroll;
        for (name, on, i) in &rows {
            let row = RectF { x: list.x, y, w: list.w, h: OUTPUT_ROW_H };
            if row.y + row.h >= list.y && row.y <= list.y + list.h {
                if *on {
                    p.round_rect(row, kit::ROW_R, fade(theme.accent, 0x2E));
                    p.line_icon(LineIcon::Check, RectF { x: row.x + row.w - 30.0, w: 24.0, ..row }, 15.0, theme.accent);
                }
                let s = TextStyle { size: 12.0, weight: if *on { 600 } else { 400 }, color: if *on { theme.accent } else { theme.text }, ..TextStyle::default() };
                p.text(name, RectF { x: row.x + 10.0, w: row.w - 44.0, ..row }, &s);
                hits.push(HitRegion { rect: row, action: Action::Ctl(CtlAction::PickOutput(*i)), drag: false });
            }
            y += step;
        }
        p.pop_clip();
        clip_hits(hits, first_hit, list);
    }

    fn draw_tiles(&mut self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let all = present_first(tiles(st));
        let w = ((r.w - TILE_GAP) / 2.0).floor();
        let step = TILE_H + TILE_GAP;
        let total = tiles_height(all.len().div_ceil(2));
        self.tiles_scroll = self.tiles_scroll.clamp(0.0, (total - r.h).max(0.0));
        let view = RectF { w: r.w + BAR_ROOM, ..r };
        if self.zone() == Zone::Tiles {
            crate::ui::scroll::report(view, self.tiles_scroll, total, false, WHEEL_STEP);
        }
        let first_hit = hits.len();
        p.push_clip(view);
        for (i, t) in all.iter().enumerate() {
            let cell = RectF { x: r.x + (i % 2) as f32 * (w + TILE_GAP), y: r.y - self.tiles_scroll + (i / 2) as f32 * step, w, h: TILE_H };
            if cell.y + cell.h >= r.y && cell.y <= r.y + r.h {
                draw_tile(p, cell, t, hits);
            }
        }
        p.pop_clip();
        clip_hits(hits, first_hit, r);
    }

    fn draw_detail(&mut self, p: &mut Painter, area: RectF, kind: DetailKind, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { h: HEAD_H, ..area };
        let back = RectF { w: HEAD_H, ..head };
        kit::icon_button(p, back, LineIcon::Back, 18.0, theme.text);
        hits.push(HitRegion { rect: back, action: Action::Ctl(CtlAction::Back), drag: false });
        let t = TextStyle { size: 13.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(detail_title(kind), RectF { x: head.x + HEAD_H + 8.0, w: head.w - HEAD_H - 60.0, ..head }, &t);
        let radio = match kind {
            DetailKind::Wifi => Some((TileId::Wifi, st.wifi)),
            DetailKind::Bluetooth => Some((TileId::Bluetooth, st.bluetooth)),
            _ => None,
        };
        if let Some((id, Some(on))) = radio {
            let sw = RectF { x: head.x + head.w - kit::SWITCH_W, y: head.y + (HEAD_H - kit::SWITCH_H) / 2.0, w: kit::SWITCH_W, h: kit::SWITCH_H };
            kit::switch(p, sw, on);
            hits.push(HitRegion { rect: sw, action: Action::Ctl(CtlAction::Toggle(id)), drag: false });
        }

        let foot = RectF { y: area.y + area.h - kit::CHIP_H, h: kit::CHIP_H, ..area };
        let (link, _) = detail_link(kind);
        let lr = RectF { w: kit::chip_w(p, true, link).min(foot.w * 0.6), ..foot };
        kit::chip(p, lr, Some(LineIcon::Gear), link, false);
        hits.push(HitRegion { rect: lr, action: Action::Ctl(CtlAction::MoreSettings), drag: false });
        if let Some(e) = st.error.as_ref().filter(|_| !location_off(kind, st)) {
            let et = TextStyle { size: 11.0, color: DANGER, align: Align::Right, ..TextStyle::default() };
            let x = lr.x + lr.w + 12.0;
            p.text(tr(e), RectF { x, w: foot.x + foot.w - 36.0 - x, ..foot }, &et);
        }
        if matches!(kind, DetailKind::Wifi | DetailKind::Bluetooth | DetailKind::Cast) {
            let rr = RectF { x: foot.x + foot.w - kit::CHIP_H, w: kit::CHIP_H, ..foot };
            kit::icon_button(p, rr, LineIcon::Refresh, 16.0, theme.text);
            hits.push(HitRegion { rect: rr, action: Action::Ctl(CtlAction::Rescan), drag: false });
        }

        let list = RectF { y: head.y + head.h + 8.0, h: foot.y - head.y - head.h - 16.0, ..area };
        let rows = detail_rows(kind, st, self.pending.as_deref());
        if rows.is_empty() {
            let et = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ellipsis: false, ..TextStyle::default() };
            let Some((label, _)) = detail_help(kind, st) else { return p.text(detail_empty(kind, st), list, &et) };
            let words = RectF { x: list.x + 24.0, w: list.w - 48.0, h: list.h - kit::BUTTON_H - 8.0, ..list };
            p.text(detail_empty(kind, st), words, &et);
            let w = kit::button_w(p, false, label).clamp(HELP_W, list.w);
            let b = RectF { x: list.x + (list.w - w) / 2.0, y: words.y + words.h, w, h: kit::BUTTON_H };
            kit::button(p, b, None, label);
            hits.push(HitRegion { rect: b, action: Action::Ctl(CtlAction::Help), drag: false });
            return;
        }
        let total = rows.len() as f32 * (DETAIL_ROW_H + 4.0) - 4.0;
        self.detail_scroll = self.detail_scroll.clamp(0.0, (total - list.h).max(0.0));
        crate::ui::scroll::report(RectF { w: list.w + BAR_ROOM, ..list }, self.detail_scroll, total, false, WHEEL_STEP);
        let first_hit = hits.len();
        p.push_clip(list);
        let mut y = list.y - self.detail_scroll;
        for r in &rows {
            let rr = RectF { x: list.x, y, w: list.w, h: DETAIL_ROW_H };
            if rr.y + rr.h >= list.y && rr.y <= list.y + list.h {
                draw_row(p, rr, r, hits);
            }
            y += DETAIL_ROW_H + 4.0;
        }
        p.pop_clip();
        clip_hits(hits, first_hit, list);
    }
}

fn names_w(p: &Painter, column: f32, st: &ControlsState) -> f32 {
    let screens: Vec<String> = st.screens.iter().map(|(n, _)| n.text()).collect();
    let all = st.apps.iter().map(|a| a.name.as_str()).chain(screens.iter().map(String::as_str));
    let st = name_style(p.theme);
    all.map(|n| p.text_width(n, &st).ceil() + 1.0).fold(0.0, f32::max).min((column * NAMES_PART).floor())
}

fn name_style(theme: &Theme) -> TextStyle {
    TextStyle { size: 12.0, color: theme.text, ..TextStyle::default() }
}

fn draw_app(p: &mut Painter, r: RectF, a: &AppVolume, i: usize, names: f32, choice: bool, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let sign = RectF { w: SIGN_W, ..r };
    let own = a.key == SYSTEM_SOUNDS;
    let picture = if own || a.muted { None } else { app_icons::get(&a.key) };
    match picture {
        Some(bmp) => p.image(&bmp, RectF { x: r.x + (SIGN_W - APP_ICON) / 2.0, y: r.y + (r.h - APP_ICON) / 2.0, w: APP_ICON, h: APP_ICON }, 3.0),
        None if a.muted => p.line_icon(LineIcon::SpeakerOff, sign, SIGN - 1.0, theme.subtext),
        None => p.line_icon(if own { LineIcon::Screen } else { LineIcon::Apps }, sign, SIGN - 2.0, theme.text),
    }
    p.light_as(sign, kit::ROW_R);
    hits.push(HitRegion { rect: sign, action: Action::Ctl(CtlAction::AppMute(i)), drag: false });
    let name = RectF { x: r.x + SIGN_W + 4.0, w: names, ..r };
    let st = TextStyle { color: if a.output.is_some() { theme.accent } else { theme.text }, ..name_style(&theme) };
    p.text(&a.name, name, &st);
    if choice && !own {
        let b = RectF { x: name.x - 4.0, y: r.y + 2.0, w: name.w + 8.0, h: r.h - 4.0 };
        p.light_as(b, kit::BUTTON_R);
        hits.push(HitRegion { rect: b, action: Action::Ctl(CtlAction::Outputs(Some(i))), drag: false });
    }
    let from = name.x + names + NAMES_GAP;
    level_line(p, RectF { x: from, w: r.x + r.w - from, ..r }, a.level, &share(a.level), !a.muted, Slider::App(i), true, hits);
}

fn draw_volume(p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let (level, muted) = st.volume.unwrap_or((0.0, false));
    let has = st.volume.is_some();
    let sign = RectF { w: SIGN_W, ..r };
    p.line_icon(volume_icon(level, muted || !has), sign, SIGN + 2.0, if muted || !has { theme.subtext } else { theme.text });
    if has {
        p.light_as(sign, kit::ROW_R);
        hits.push(HitRegion { rect: sign, action: Action::Ctl(CtlAction::SpeakerMute), drag: false });
    }
    let mut end = r.x + r.w;
    if let Some(off) = st.mic_muted {
        end -= SIGN_W + 4.0;
        let b = RectF { x: end + 4.0, w: SIGN_W, ..r };
        let (icon, c) = if off { (LineIcon::MicOff, theme.subtext) } else { (LineIcon::Mic, theme.text) };
        kit::icon_button(p, b, icon, SIGN, c);
        hits.push(HitRegion { rect: b, action: Action::Ctl(CtlAction::MicMute), drag: false });
    }
    let words = if has { share(level) } else { "\u{2013}".into() };
    let from = r.x + SIGN_W + 4.0;
    level_line(p, RectF { x: from, w: end - from, ..r }, level, &words, has && !muted, Slider::Volume, has, hits);
}

#[allow(clippy::too_many_arguments)]
fn level_line(p: &mut Painter, r: RectF, value: f32, words: &str, live: bool, which: Slider, enabled: bool, hits: &mut Vec<HitRegion>) {
    let bar = RectF { x: r.x, y: r.y + (r.h - BAR_H) / 2.0, w: (r.w - PERCENT_W - 2.0).max(0.0), h: BAR_H };
    draw_slider(p, bar, value, live, which, enabled, hits);
    let t = TextStyle { size: 12.0, color: p.theme.text, align: Align::Right, ..TextStyle::default() };
    p.text(words, RectF { x: r.x + r.w - PERCENT_W, w: PERCENT_W, ..r }, &t);
}

fn draw_output(p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let caption = RectF { h: CAPTION_H, ..r };
    kit::caption(p, caption, tr("Sound"));
    let name = st.outputs.iter().find(|o| o.default).map_or(tr("No output device"), |o| o.name.as_str());
    let arrow = if st.outputs.len() > 1 { 18.0 } else { 0.0 };
    let from = r.x + kit::caption_w(p, tr("Sound")) + 14.0;
    let t = TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() };
    let w = (p.text_width(name, &t).ceil() + 1.0).min(r.x + r.w - from - arrow - 6.0);
    let b = RectF { x: r.x + r.w - arrow - w - 10.0, y: r.y - 3.0, w: w + arrow + 10.0, h: HEAD_LINE_H };
    p.text(name, RectF { x: b.x + 6.0, w, ..b }, &t);
    if arrow > 0.0 {
        p.line_icon(LineIcon::Down, RectF { x: b.x + b.w - arrow - 2.0, w: arrow, ..b }, 13.0, theme.subtext);
        p.light_as(b, kit::BUTTON_R);
        hits.push(HitRegion { rect: b, action: Action::Ctl(CtlAction::Outputs(None)), drag: false });
    }
}

fn draw_screens(p: &mut Painter, first: RectF, screens: &[(ScreenName, f32)], names: f32, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    for (i, (screen, level)) in screens.iter().enumerate() {
        let r = RectF { y: first.y + i as f32 * first.h, ..first };
        p.line_icon(LineIcon::Sun, RectF { w: SIGN_W, ..r }, SIGN - 2.0, theme.text);
        let x = r.x + SIGN_W + 4.0;
        p.text(&screen.text(), RectF { x, w: names, ..r }, &name_style(&theme));
        let from = x + names + NAMES_GAP;
        level_line(p, RectF { x: from, w: r.x + r.w - from, ..r }, *level, &share(*level), true, Slider::Brightness(i), true, hits);
    }
}

fn draw_battery(p: &mut Painter, r: RectF, pct: u8, charging: bool) {
    let theme = p.theme.clone();
    let words = percent(pct);
    let t = TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Right, ..TextStyle::default() };
    let w = p.text_width(&words, &t).ceil() + 1.0;
    p.text(&words, RectF { x: r.x + r.w - w, w, ..r }, &t);
    p.icon(battery_glyph(pct, charging), RectF { x: r.x + r.w - w - 24.0, w: 20.0, ..r }, 14.0, battery_color(charging, &theme));
}

fn place_pages(p: &Painter, w: f32) -> Vec<(f32, f32, usize)> {
    let widths: Vec<f32> = PAGES.iter().map(|(_, name, _)| kit::chip_w(p, true, tr(name)).min(w)).collect();
    let places = kit::flow(&widths, w, CHIP_GAP);
    widths.into_iter().zip(places).map(|(w, (x, row))| (w, x, row)).collect()
}

fn draw_pages(p: &mut Painter, first: RectF, places: &[(f32, f32, usize)], hits: &mut Vec<HitRegion>) -> f32 {
    for ((icon, name, page), (w, x, row)) in PAGES.iter().zip(places) {
        let r = RectF { x: first.x + x, y: first.y + *row as f32 * (kit::CHIP_H + CHIP_GAP), w: *w, h: kit::CHIP_H };
        kit::chip(p, r, Some(*icon), tr(name), false);
        hits.push(HitRegion { rect: r, action: Action::Ctl(CtlAction::Page(page)), drag: false });
    }
    chips_height(places.last().map_or(0, |(_, _, row)| row + 1))
}

fn list_head(p: &mut Painter, r: RectF, words: &str, close: CtlAction, hits: &mut Vec<HitRegion>) -> RectF {
    kit::card(p, r);
    let head = RectF { x: r.x + 6.0, y: r.y + 6.0, w: r.w - 12.0, h: 26.0 };
    let c = p.theme.text;
    p.line_icon(LineIcon::Back, RectF { w: 28.0, ..head }, 16.0, c);
    let t = TextStyle { size: 12.5, weight: 700, color: c, ..TextStyle::default() };
    p.text(words, RectF { x: head.x + 32.0, w: head.w - 36.0, ..head }, &t);
    p.light_as(head, kit::ROW_R);
    hits.push(HitRegion { rect: head, action: Action::Ctl(close), drag: false });
    let y = head.y + head.h + 4.0;
    RectF { x: head.x, y, w: head.w, h: (r.y + r.h - 6.0 - y).max(0.0) }
}

fn draw_row(p: &mut Painter, r: RectF, row: &DetailRow, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let (ground, ink) = if row.selected { (fade(theme.accent, 0x2E), theme.accent) } else { (fade(theme.text, kit::CARD_FILL), theme.text) };
    p.round_rect(r, kit::ROW_R, ground);
    let sign = RectF { x: r.x + 6.0, w: 32.0, ..r };
    match row.sign {
        Sign::Line(icon) => p.line_icon(icon, sign, 19.0, ink),
        Sign::Glyph(glyph) => p.icon(glyph, sign, 15.0, ink),
    }
    let button = |p: &Painter, label: &str| kit::button_w(p, false, label).clamp(88.0, (r.w * 0.4).max(88.0));
    let right_w = match row.control {
        RowControl::None => 0.0,
        RowControl::Switch(_) => kit::SWITCH_W + 10.0,
        RowControl::Button(label) => button(p, label) + 8.0,
    };
    let text_x = r.x + 46.0;
    let text_w = r.w - 46.0 - right_w - 8.0;
    let title = TextStyle { size: 12.5, weight: if row.selected { 700 } else { 600 }, color: theme.text, ..TextStyle::default() };
    match &row.sub {
        Some(sub) => {
            p.text(&row.title, RectF { x: text_x, y: r.y + 4.0, w: text_w, h: 18.0 }, &title);
            let st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            p.text(sub, RectF { x: text_x, y: r.y + 21.0, w: text_w, h: 16.0 }, &st);
        }
        None => p.text(&row.title, RectF { x: text_x, w: text_w, ..r }, &title),
    }
    if row.selected && row.control == RowControl::None {
        p.line_icon(LineIcon::Check, RectF { x: r.x + r.w - 32.0, w: 24.0, ..r }, 16.0, theme.accent);
    }
    let Some(action) = &row.action else { return };
    let hit = match row.control {
        RowControl::None => r,
        RowControl::Switch(on) => {
            let sw = RectF { x: r.x + r.w - kit::SWITCH_W - 10.0, y: r.y + (r.h - kit::SWITCH_H) / 2.0, w: kit::SWITCH_W, h: kit::SWITCH_H };
            kit::switch(p, sw, on);
            r
        }
        RowControl::Button(label) => {
            let w = button(p, label);
            let b = RectF { x: r.x + r.w - w - 8.0, y: r.y + (r.h - 28.0) / 2.0, w, h: 28.0 };
            kit::button(p, b, None, label);
            b
        }
    };
    hits.push(HitRegion { rect: hit, action: Action::Ctl(action.clone()), drag: false });
}

fn draw_slider(p: &mut Painter, bar: RectF, value: f32, live: bool, which: Slider, enabled: bool, hits: &mut Vec<HitRegion>) {
    let c = if live { p.theme.accent } else { p.theme.subtext };
    p.slider(bar, value, c);
    if enabled {
        let grab = RectF { y: bar.y - 4.0, h: bar.h + 8.0, ..bar };
        hits.push(HitRegion { rect: grab, action: Action::Ctl(CtlAction::Slider(which)), drag: true });
    }
}

fn tile_label_rects(r: RectF, name_w: f32, suffix_w: f32) -> Option<(RectF, RectF)> {
    if name_w + suffix_w <= r.w {
        return None;
    }
    let sw = suffix_w.min(r.w);
    Some((RectF { w: (r.w - sw).max(0.0), ..r }, RectF { x: r.x + r.w - sw, w: sw, ..r }))
}

fn draw_tile(p: &mut Painter, r: RectF, t: &TileSpec, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let (on, live) = (t.state == TileState::On, t.state != TileState::Missing);
    let ink = |c: Rgba| if live { c } else { fade(c, 0x58) };
    p.round_rect(r, TILE_R, if on { fade(theme.accent, 0x2E) } else { fade(theme.text, if live { kit::CARD_FILL } else { 0x0A }) });
    if on {
        p.round_rect_stroke(r, TILE_R, 1.0, fade(theme.accent, 0xB0));
    }
    p.line_icon(t.icon, RectF { x: r.x + 6.0, w: 32.0, ..r }, 22.0, ink(if on { theme.accent } else { theme.text }));
    let arrow = live && matches!(t.kind, TileKind::Split | TileKind::Open);
    let x = r.x + 43.0;
    let w = r.x + r.w - x - if arrow { ARROW_W } else { 8.0 };
    let title = kit::fitting(p, t.title, TextStyle { size: 12.5, weight: 700, color: ink(theme.text), ..TextStyle::default() }, w, 10.0);
    p.text(t.title, RectF { x, y: r.y + 6.0, w, h: 17.0 }, &title);
    let line = RectF { x, y: r.y + 23.0, w, h: 15.0 };
    let whole = format!("{}{}", t.note, t.suffix.as_deref().unwrap_or(""));
    let note = kit::fitting(p, &whole, TextStyle { size: 11.0, color: ink(theme.subtext), ..TextStyle::default() }, w, 10.0);
    let wide = |p: &Painter, s: &str| p.text_width(s, &note).ceil();
    match t.suffix.as_deref().and_then(|s| Some((s, tile_label_rects(line, wide(p, &t.note), wide(p, s))?))) {
        Some((suffix, (name, end))) => {
            if name.w > 0.0 {
                p.text(&t.note, name, &note);
            }
            p.text(suffix, end, &TextStyle { align: Align::Right, ..note });
        }
        None => p.text(&whole, line, &note),
    }
    if !live {
        return;
    }
    let (rest, end) = (RectF { w: r.w - ARROW_W, ..r }, RectF { x: r.x + r.w - ARROW_W, w: ARROW_W, ..r });
    if arrow {
        p.line_icon(LineIcon::Right, end, 14.0, theme.subtext);
    }
    let mut hit = |rect, a| hits.push(HitRegion { rect, action: Action::Ctl(a), drag: false });
    match t.kind {
        TileKind::Split => {
            hit(rest, CtlAction::Toggle(t.id));
            hit(end, CtlAction::More(t.id));
            p.light_as(rest, TILE_R);
            p.light_as(end, kit::ROW_R);
        }
        TileKind::Open => hit(r, CtlAction::More(t.id)),
        TileKind::Switch | TileKind::Press => hit(r, CtlAction::Toggle(t.id)),
    }
}

impl Panel for ControlsPanel {
    fn id(&self) -> PanelId {
        PanelId::Controls
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        app_icons::start(ctx.tx.clone());
        self.usual = content_height(ctx.cfg.island.expanded_h);
        if self.state.is_none() {
            self.tall = left_height(2, crate::monitors::enumerate().len().max(1), CHIP_ROWS);
        }
        (self.measured, self.fresh) = (false, false);
        if self.service.is_none() {
            self.service = Some(Service::start(ctx.tx.clone()));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.service = None;
        self.dragging = None;
        self.crossing = false;
        self.last_send = None;
        self.picking = None;
        self.outputs_scroll = 0.0;
        self.apps_scroll = 0.0;
        self.tiles_scroll = 0.0;
        self.detail = None;
        self.pending = None;
        if let Some(st) = &mut self.state {
            st.error = None;
        }
    }

    fn open_extra(&self) -> f32 {
        (self.tall.max(tiles_height(TILE_ROWS)) - self.usual).clamp(0.0, OPEN_EXTRA_MOST)
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let Some(st) = self.state.clone() else {
            let t = TextStyle { size: 12.5, color: p.theme.subtext, align: Align::Center, ..TextStyle::default() };
            return p.text(tr("Loading controls…"), area, &t);
        };
        self.bars.clear();
        if let Some(kind) = self.detail {
            return self.draw_detail(p, area, kind, &st, hits);
        }
        let half = ((area.w - COLUMN_GAP) / 2.0).floor();
        let left = RectF { w: half, ..area };
        let right = RectF { x: area.x + half + COLUMN_GAP, w: area.w - half - COLUMN_GAP, ..area };
        self.left_end_x = left.x + left.w + COLUMN_GAP / 2.0;
        if let Some(pick) = self.picking.clone() {
            self.apps_view = RectF::default();
            self.draw_outputs(p, left, &pick, &st, hits);
        } else {
            let first_hit = hits.len();
            p.push_clip(left);
            let tall = self.draw_left(p, left, &st, hits).ceil();
            p.pop_clip();
            clip_hits(hits, first_hit, left);
            self.tall = if self.measured { self.tall.max(tall) } else { tall };
            self.measured = true;
            self.bars.extend(hits[first_hit..].iter().filter_map(|h| match &h.action {
                Action::Ctl(CtlAction::Slider(s)) => Some((h.rect, *s)),
                _ => None,
            }));
        }
        self.draw_tiles(p, right, &st, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Ctl(a) = a else { return false };
        match a {
            CtlAction::Slider(_) => false,
            CtlAction::Slide(s, f, done) => self.slide(*s, *f, *done),
            CtlAction::Outputs(app) => self.list_outputs(*app),
            CtlAction::CloseOutputs => {
                self.picking = None;
                true
            }
            CtlAction::AppMute(i) => self.toggle_app_mute(*i),
            CtlAction::PickOutput(i) => self.pick_output(*i),
            CtlAction::SpeakerMute => {
                let Some(st) = &mut self.state else { return false };
                let Some(v) = st.volume.as_mut() else { return false };
                v.1 = !v.1;
                let a = ControlAction::SpeakerMute(v.1);
                self.act(a);
                true
            }
            CtlAction::MicMute => {
                let Some(m) = self.state.as_mut().and_then(|st| st.mic_muted.as_mut()) else { return false };
                *m = !*m;
                let a = ControlAction::MicMute(*m);
                self.act(a);
                true
            }
            CtlAction::Toggle(id) => {
                let Some(a) = self.toggle(*id) else { return false };
                self.act(a);
                if matches!(id, TileId::Lock | TileId::Sleep) {
                    ctx.tx.send(AppEvent::CloseIsland);
                }
                true
            }
            CtlAction::More(id) => match detail_kind_of(*id) {
                Some(kind) => self.open_detail(kind),
                None => false,
            },
            CtlAction::Back => self.close_detail(),
            CtlAction::Rescan => {
                self.act(ControlAction::Rescan);
                false
            }
            CtlAction::MoreSettings => {
                if let Some(kind) = self.detail {
                    self.act(ControlAction::Open(detail_link(kind).1));
                }
                false
            }
            CtlAction::Help => {
                let help = self.detail.zip(self.state.as_ref()).and_then(|(kind, st)| detail_help(kind, st));
                if let Some((_, page)) = help {
                    self.act(ControlAction::Open(page));
                }
                false
            }
            CtlAction::WifiRow(_) | CtlAction::BtRow(_) | CtlAction::AccessRow(_) | CtlAction::ProjectRow(_) | CtlAction::CastRow => {
                self.row_action(a)
            }
            CtlAction::Page(page) => {
                self.act(ControlAction::Open(page));
                false
            }
        }
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.at = (x, y);
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        *self.scrolled() = offset;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        let notches = delta as f32 / 120.0;
        if self.zone() == Zone::Tiles
            && let Some(s) = self.bars.iter().find(|(r, _)| r.contains(self.at.0, self.at.1)).map(|(_, s)| *s)
        {
            return self.nudge(s, notches * WHEEL_LEVEL);
        }
        let at = self.scrolled();
        *at = (*at - notches * WHEEL_STEP).max(0.0);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Controls(s) => self.answered(s.clone()),
            AppEvent::Volume { level, muted, .. } => {
                let Some(st) = &mut self.state else { return false };
                if !matches!(self.dragging, Some((Slider::Volume, _))) {
                    st.volume = Some((*level, *muted));
                }
                true
            }
            AppEvent::MicMuted(m) => {
                let Some(st) = &mut self.state else { return false };
                st.mic_muted = Some(*m);
                true
            }
            AppEvent::Brightness(b) => self.screen_told(*b),
            _ => false,
        }
    }
}

impl ControlsPanel {
    fn toggle(&mut self, id: TileId) -> Option<ControlAction> {
        let st = self.state.as_mut()?;
        let a = flip(st, id)?;
        self.crossing |= id == TileId::EnergySaver && st.across.is_some();
        Some(a)
    }

    fn answered(&mut self, s: ControlsState) -> bool {
        let s = match &self.service {
            Some(v) if v.is_old(&s) => return false,
            Some(v) => v.latest(s),
            None => s,
        };
        self.pending = None;
        self.crossing = false;
        self.state = Some(merged(s, self.dragging));
        if !std::mem::replace(&mut self.fresh, true) {
            self.measured = false;
        }
        true
    }

    fn screen_told(&mut self, pct: u8) -> bool {
        if let Some(s) = &self.service {
            s.screen_told(pct);
        }
        if self.crossing {
            return false;
        }
        let Some(st) = &mut self.state else { return false };
        let Some(i) = st.screens.iter().position(|(name, _)| *name == ScreenName::BuiltIn) else { return false };
        if !matches!(self.dragging, Some((Slider::Brightness(d), _)) if d == i) {
            st.screens[i].1 = f32::from(pct) / 100.0;
        }
        true
    }

    fn zone(&self) -> Zone {
        if self.detail.is_some() {
            Zone::Detail
        } else if self.picking.is_some() && self.at.0 <= self.left_end_x {
            Zone::Outputs
        } else if self.apps_view.contains(self.at.0, self.at.1) {
            Zone::Apps
        } else {
            Zone::Tiles
        }
    }

    fn scrolled(&mut self) -> &mut f32 {
        match self.zone() {
            Zone::Detail => &mut self.detail_scroll,
            Zone::Outputs => &mut self.outputs_scroll,
            Zone::Apps => &mut self.apps_scroll,
            Zone::Tiles => &mut self.tiles_scroll,
        }
    }

    fn nudge(&mut self, s: Slider, by: f32) -> bool {
        let Some(st) = &self.state else { return false };
        let now = match s {
            Slider::Volume => st.volume.map(|(v, _)| v),
            Slider::Brightness(i) => st.screens.get(i).map(|(_, v)| *v),
            Slider::App(i) => st.apps.get(i).map(|a| a.level),
        };
        now.is_some_and(|v| self.slide(s, ((v + by) * 100.0).round().clamp(0.0, 100.0) / 100.0, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::audio::Output;
    use crate::ui::painter::shot;

    const AREA: RectF = RectF { x: 0.0, y: 0.0, w: 588.0, h: 284.0 };

    fn drawn(name: &str, c: &mut ControlsPanel, area: RectF) -> Vec<HitRegion> {
        let mut hits = Vec::new();
        shot::take(name, area.w as u32, area.h as u32, |p| c.draw(p, area, &mut hits));
        hits
    }

    fn has(hits: &[HitRegion], a: &CtlAction) -> bool {
        hits.iter().any(|h| matches!(&h.action, Action::Ctl(b) if b == a))
    }

    fn state() -> ControlsState {
        ControlsState {
            volume: Some((0.2, false)),
            mic_muted: Some(false),
            screens: vec![(ScreenName::Main, 0.5), (ScreenName::Other, 0.9)],
            wifi: Some(true),
            wifi_name: Some("Home".into()),
            bluetooth: Some(false),
            ..ControlsState::default()
        }
    }

    fn output(i: usize, default: bool) -> Output {
        Output { id: format!("id-{i}"), name: format!("Device {i}"), default }
    }

    fn app(name: &str, level: f32) -> AppVolume {
        AppVolume { key: name.into(), name: name.into(), level, active: true, ..AppVolume::default() }
    }

    #[test]
    fn the_energy_saver_dims_the_slider_at_once_and_it_doesnt_jump_back() {
        let at = |level, heard, answered| ControlsState { screens: vec![(ScreenName::BuiltIn, level), (ScreenName::Other, 0.9)], energy_saver: Some(answered > 0), heard, answered, ..state() };
        let own = |c: &ControlsPanel| c.state.as_ref().unwrap().screens[0].1;
        let mut c = ControlsPanel::new();
        let (service, asked) = Service::still();
        c.service = Some(service);
        assert!(c.answered(at(1.0, 0, 0)));
        let click = c.toggle(TileId::EnergySaver).unwrap();
        c.act(click);
        assert_eq!(asked.try_recv(), Ok(ControlAction::EnergySaver(true)));
        assert!(!c.answered(at(1.0, 0, 0)), "from before the click");
        assert!(c.screen_told(70));
        assert_eq!(own(&c), 0.7);
        assert!(c.answered(at(1.0, 0, 1)));
        assert_eq!(own(&c), 0.7, "the service had asked before Windows said it");
        assert_eq!(c.state.as_ref().unwrap().screens[1].1, 0.9, "only the laptop's own");
        assert!(c.answered(at(0.4, 1, 1)));
        assert_eq!(own(&c), 0.4);
        assert!(c.slide(Slider::Brightness(0), 0.2, false));
        assert!(c.screen_told(35));
        assert_eq!(own(&c), 0.2);
        assert!(c.answered(at(0.4, 1, 2)));
        assert_eq!(own(&c), 0.2);
    }

    #[test]
    fn the_energy_savers_click_puts_the_slider_where_it_was_left() {
        let at = |level, saver, across, heard, answered| ControlsState { screens: vec![(ScreenName::BuiltIn, level), (ScreenName::Other, 0.9)], energy_saver: Some(saver), across, heard, answered, ..state() };
        let own = |c: &ControlsPanel| c.state.as_ref().unwrap().screens[0].1;
        let mut c = ControlsPanel::new();
        let (service, asked) = Service::still();
        c.service = Some(service);
        assert!(c.answered(at(0.3, true, Some(1.0), 0, 0)));
        let click = c.toggle(TileId::EnergySaver).unwrap();
        c.act(click);
        assert_eq!((own(&c), asked.try_recv()), (1.0, Ok(ControlAction::EnergySaver(false))));
        assert!(!c.screen_told(43));
        assert_eq!(own(&c), 1.0);
        let click = c.toggle(TileId::EnergySaver).unwrap();
        c.act(click);
        assert_eq!(own(&c), 0.3);
        assert!(!c.screen_told(100) && !c.screen_told(70));
        assert!(!c.answered(at(1.0, false, Some(0.3), 2, 1)), "the first click's");
        assert_eq!(own(&c), 0.3);
        assert!(c.screen_told(30) == false && c.answered(at(0.3, true, Some(1.0), 3, 2)));
        assert_eq!(own(&c), 0.3);
        assert!(c.screen_told(55));
        assert_eq!(own(&c), 0.55);
        assert!(c.answered(at(1.0, false, None, 5, 2)));
        assert!(c.toggle(TileId::EnergySaver).is_some());
        assert_eq!(own(&c), 1.0);
        assert!(c.screen_told(70));
        assert_eq!(own(&c), 0.7);
    }

    #[test]
    fn a_bluetooth_list_windows_never_gives_offers_its_troubleshooter() {
        let asked = ControlsState { list_ready: false, ..state() };
        assert_eq!(detail_empty(DetailKind::Bluetooth, &asked), "Looking…");
        assert_eq!(detail_help(DetailKind::Bluetooth, &asked), None);
        let slow = ControlsState { list_slow: true, ..asked.clone() };
        assert!(detail_empty(DetailKind::Bluetooth, &slow).starts_with("Windows hasn't found"));
        assert_eq!(detail_help(DetailKind::Bluetooth, &slow), Some(("Troubleshoot", "ms-settings:troubleshoot")));
        assert_eq!(detail_help(DetailKind::Wifi, &slow), None);
        let late = ControlsState { list_ready: true, ..slow };
        assert_eq!(detail_help(DetailKind::Bluetooth, &late), None);
    }

    #[test]
    fn with_location_off_the_wifi_page_says_so_and_opens_its_settings() {
        let off = ControlsState { list_ready: true, error: Some(LOCATION_OFF.into()), ..state() };
        assert_eq!(detail_empty(DetailKind::Wifi, &off), LOCATION_OFF);
        assert_eq!(detail_help(DetailKind::Wifi, &off), Some(("Location", "ms-settings:privacy-location")));
        assert_eq!(detail_help(DetailKind::Bluetooth, &off), None);
        for error in [None, Some("Windows couldn't list Wi-Fi networks".to_string())] {
            let st = ControlsState { error, ..off.clone() };
            assert_eq!(detail_empty(DetailKind::Wifi, &st), "No networks found");
            assert_eq!(detail_help(DetailKind::Wifi, &st), None);
        }
        let net = super::super::wifi::WifiNet { ssid: "Home".into(), bars: 4, secure: true, connected: false };
        assert!(!location_off(DetailKind::Wifi, &ControlsState { networks: vec![net], ..off.clone() }));
        assert!(!location_off(DetailKind::Wifi, &ControlsState { wifi: Some(false), ..off.clone() }));
        assert!(!location_off(DetailKind::Wifi, &ControlsState { list_ready: false, ..off.clone() }));
        let mut c = ControlsPanel::new();
        (c.state, c.detail) = (Some(off), Some(DetailKind::Wifi));
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("controls-wifi-location-off", 528, 202, |p| c.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 }, &mut hits));
        assert!(hits.iter().any(|h| matches!(&h.action, Action::Ctl(CtlAction::Help))), "the button can be clicked");
    }

    #[test]
    fn slider_values_go_out_at_most_every_33ms_but_always_on_release() {
        assert!(should_send(None, 1000, false));
        assert!(!should_send(Some(1000), 1020, false));
        assert!(should_send(Some(1000), 1033, false));
        assert!(should_send(Some(1000), 1001, true));
    }

    #[test]
    fn incoming_state_keeps_the_value_being_dragged() {
        let got = merged(state(), Some((Slider::Volume, 0.8)));
        assert_eq!(got.volume, Some((0.8, false)));
        assert_eq!(got.screens, state().screens);
        let got = merged(state(), Some((Slider::Brightness(1), 0.1)));
        assert_eq!(got.screens, [(ScreenName::Main, 0.5), (ScreenName::Other, 0.1)], "only the screen being dragged");
        assert_eq!(merged(state(), Some((Slider::Brightness(5), 0.1))), state());
        assert_eq!(merged(state(), None), state());
    }

    #[test]
    fn volume_icon_follows_level_and_mute() {
        assert_eq!(volume_glyph(0.5, true), GLYPH_MUTE);
        assert_eq!(volume_glyph(0.0, false), GLYPH_MUTE);
        assert_eq!(volume_glyph(0.1, false), GLYPH_VOLUME[1]);
        assert_eq!(volume_glyph(1.0, false), GLYPH_VOLUME[3]);
        assert_eq!((volume_icon(0.5, true), volume_icon(0.5, false)), (LineIcon::SpeakerOff, LineIcon::Speaker));
    }

    fn tile(st: &ControlsState, id: TileId) -> TileSpec {
        tiles(st).into_iter().find(|t| t.id == id).unwrap()
    }

    #[test]
    fn the_first_tiles_are_those_of_the_kde_island() {
        let ids = |saver| tiles(&ControlsState { energy_saver: saver, ..state() }).iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(ids(Some(false))[..7], [TileId::Wifi, TileId::Bluetooth, TileId::NightLight, TileId::Quiet, TileId::EnergySaver, TileId::Lock, TileId::Sleep]);
        let desktop = ids(None);
        assert_eq!(desktop[..6], [TileId::Wifi, TileId::Bluetooth, TileId::NightLight, TileId::Quiet, TileId::Lock, TileId::Sleep]);
        assert!(!desktop.contains(&TileId::EnergySaver));
    }

    #[test]
    fn a_tile_says_how_it_stands() {
        assert_eq!(tile(&state(), TileId::Wifi).note, "Home");
        let off = ControlsState { wifi: Some(false), ..state() };
        assert_eq!((tile(&off, TileId::Wifi).title, tile(&off, TileId::Wifi).note.as_str()), ("Wi-Fi", "Off"));
        assert_eq!(tile(&off, TileId::Wifi).state, TileState::Off);
        let buds = ControlsState { bluetooth: Some(true), bt_connected: Some(("Buds".into(), Some(80))), ..state() };
        let t = tile(&buds, TileId::Bluetooth);
        assert_eq!((t.note.as_str(), t.suffix.as_deref()), ("Buds", Some(" \u{00B7} 80%")));
        assert_eq!(tile(&state(), TileId::Hotspot).note, "Not available");
        let extended = ControlsState { project: Some(ProjectMode::Extend), ..state() };
        assert_eq!(tile(&extended, TileId::Project).note, "Extend");
    }

    #[test]
    fn missing_hardware_is_greyed_and_a_flip_does_nothing() {
        let mut st = state();
        assert_eq!(tile(&st, TileId::Hotspot).state, TileState::Missing);
        assert_eq!(flip(&mut st, TileId::Hotspot), None);
        assert_eq!(flip(&mut st, TileId::Quiet), None);
        assert_eq!(flip(&mut st, TileId::Bluetooth), Some(ControlAction::Bluetooth(true)));
        assert_eq!(st.bluetooth, Some(true));
        st.quiet = Some(false);
        assert_eq!(flip(&mut st, TileId::Quiet), Some(ControlAction::Quiet(true)));
        assert_eq!(tile(&st, TileId::Quiet).icon, LineIcon::BellOff);
    }

    #[test]
    fn wifi_page_puts_the_connected_network_first_with_disconnect() {
        use super::super::wifi::WifiNet;
        let st = ControlsState {
            networks: vec![
                WifiNet { ssid: "Home".into(), bars: 4, secure: true, connected: true },
                WifiNet { ssid: "Cafe".into(), bars: 2, secure: false, connected: false },
            ],
            ..state()
        };
        let rows = detail_rows(DetailKind::Wifi, &st, Some("Cafe"));
        assert_eq!(rows[0].control, RowControl::Button("Disconnect"));
        assert_eq!(rows[0].sub.as_deref(), Some("Connected, secured"));
        assert!(rows[0].selected);
        assert_eq!(rows[1].control, RowControl::Button("Connect"));
        assert_eq!(rows[1].sub.as_deref(), Some("Working on it…"));
        assert_eq!(rows[1].action, Some(CtlAction::WifiRow(1)));
    }

    #[test]
    fn a_connected_bluetooth_device_shows_its_battery_beside_connected() {
        use super::super::bluetooth::BtDevice;
        let dev = |name: &str, connected| BtDevice { address: name.into(), name: name.into(), connected, audio: true };
        let st = ControlsState { bt_devices: vec![dev("Buds", true), dev("Speaker", false)], bt_connected: Some(("Buds".into(), Some(80))), ..state() };
        let rows = detail_rows(DetailKind::Bluetooth, &st, None);
        assert_eq!(rows[0].sub.as_deref(), Some("Connected \u{00B7} 80%"));
        assert_eq!(rows[1].sub.as_deref(), Some("Paired"));
        let unknown = ControlsState { bt_connected: Some(("Buds".into(), None)), ..st };
        assert_eq!(detail_rows(DetailKind::Bluetooth, &unknown, None)[0].sub.as_deref(), Some("Connected"));
    }

    #[test]
    fn project_page_lists_four_modes_and_marks_the_current_one() {
        let st = ControlsState { project: Some(ProjectMode::Extend), ..state() };
        let rows = detail_rows(DetailKind::Project, &st, None);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows.iter().filter(|r| r.selected).map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Extend"]);
    }

    #[test]
    fn accessibility_page_has_switches_and_skips_missing_items() {
        let mut st = state();
        st.access.magnifier = Some(true);
        st.access.sticky_keys = Some(false);
        let rows = detail_rows(DetailKind::Accessibility, &st, None);
        let got: Vec<(&str, RowControl)> = rows.iter().map(|r| (r.title.as_str(), r.control.clone())).collect();
        assert_eq!(got, [("Magnifier", RowControl::Switch(true)), ("Sticky keys", RowControl::Switch(false))]);
    }

    #[test]
    fn every_tile_with_an_arrow_opens_a_page() {
        for t in tiles(&state()) {
            let opens = matches!(t.kind, TileKind::Split | TileKind::Open);
            assert_eq!(detail_kind_of(t.id).is_some(), opens, "{:?}", t.id);
        }
    }

    #[test]
    fn energy_saver_is_a_switch_that_flips_in_place_not_a_settings_link() {
        let mut st = ControlsState { energy_saver: Some(false), ..state() };
        assert_eq!(tile(&st, TileId::EnergySaver).kind, TileKind::Switch);
        assert_eq!(flip(&mut st, TileId::EnergySaver), Some(ControlAction::EnergySaver(true)));
        assert_eq!(st.energy_saver, Some(true));
    }

    #[test]
    fn battery_icon_tracks_level_and_charging() {
        assert_eq!(battery_glyph(100, false), GLYPH_BATTERY_FULL);
        assert_eq!(battery_glyph(83, true), char::from_u32(GLYPH_CHARGING_0 + 8).unwrap());
        assert_eq!(battery_glyph(4, false), char::from_u32(GLYPH_BATTERY_0).unwrap());
    }

    #[test]
    fn a_charging_battery_is_green_on_every_theme() {
        let cfg = crate::config::Config::default();
        for (name, theme) in &cfg.themes {
            assert_eq!(battery_color(false, theme), theme.text, "{name}");
            let want = if name == "light" { CHARGING_ON_LIGHT } else { CHARGING };
            assert_eq!(battery_color(true, theme), want, "{name}");
        }
    }

    fn full() -> ControlsState {
        ControlsState {
            volume: Some((0.62, false)),
            screens: vec![(ScreenName::Main, 0.8), (ScreenName::Other, 0.55)],
            bluetooth: Some(true),
            airplane: Some(false),
            energy_saver: Some(false),
            night_light: Some(false),
            quiet: Some(false),
            hotspot: Some(false),
            nearby: Some(false),
            project: Some(ProjectMode::Extend),
            outputs: vec![Output { id: String::new(), name: crate::i18n::samples::made_up("Headphones").into(), default: true }, output(2, false)],
            apps: vec![AppVolume { key: SYSTEM_SOUNDS.into(), ..app(tr("System sounds"), 1.0) }, app("Discord", 0.45), app("Spotify", 0.8), app("Zen", 1.0)],
            ..state()
        }
    }

    fn put_icons(p: &mut Painter) {
        for (name, glyph, c) in [("Discord", '\u{E8BD}', Rgba(0x58, 0x65, 0xF2, 0xFF)), ("Spotify", '\u{E8D6}', Rgba(0x1E, 0xB9, 0x54, 0xFF)), ("Zen", '\u{E774}', Rgba(0x50, 0x50, 0x54, 0xFF))] {
            app_icons::put(name, shot::app_icon(p, 40, glyph, c));
        }
    }

    fn pictured(name: &str, c: &mut ControlsPanel) {
        shot::tab_tall(name, PanelId::Controls, c.open_extra(), |p, area, hits| {
            put_icons(p);
            c.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_controls() {
        shot::speak();
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { wifi_name: Some(crate::i18n::samples::made_up("Home").into()), ..full() });
        drawn("controls-measured", &mut c, AREA);
        pictured("tab-controls", &mut c);
        let mut st = ControlsState { battery: Some((84, false)), ..full() };
        st.apps[1].muted = true;
        st.apps[2].output = Some("id-2".into());
        c.state = Some(st);
        pictured("tab-controls-muted", &mut c);
        c.list_outputs(Some(2));
        pictured("tab-controls-outputs", &mut c);
        c.picking = None;
        use super::super::bluetooth::BtDevice;
        let dev = |name: &str, connected, audio| BtDevice { address: name.into(), name: name.into(), connected, audio };
        c.state = Some(ControlsState {
            bt_devices: vec![dev("Headphones", true, true), dev("Travel mouse", false, false), dev("Soundbar", false, true)],
            bt_connected: Some(("Headphones".into(), Some(70))),
            list_ready: true,
            ..full()
        });
        c.detail = Some(DetailKind::Bluetooth);
        pictured("tab-controls-bluetooth", &mut c);
    }

    #[test]
    fn a_pc_without_any_of_it_shows_grey_tiles_that_do_nothing() {
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { volume: Some((0.4, false)), ..ControlsState::default() });
        let hits = drawn("controls-bare", &mut c, RectF { h: 400.0, ..AREA });
        for id in [TileId::Wifi, TileId::Bluetooth, TileId::Airplane, TileId::EnergySaver, TileId::Quiet] {
            assert!(!has(&hits, &CtlAction::Toggle(id)) && !has(&hits, &CtlAction::More(id)), "{id:?}");
        }
        assert!(has(&hits, &CtlAction::Toggle(TileId::LiveCaptions)) && has(&hits, &CtlAction::Toggle(TileId::Lock)));
        assert!(!has(&hits, &CtlAction::MicMute) && !has(&hits, &CtlAction::Outputs(None)));
        assert!(!hits.iter().any(|h| matches!(&h.action, Action::Ctl(CtlAction::Slider(Slider::Brightness(_))))));
        let order = present_first(tiles(c.state.as_ref().unwrap()));
        let ids: Vec<TileId> = order.iter().take(6).map(|t| t.id).collect();
        assert_eq!(ids, [TileId::Lock, TileId::Sleep, TileId::Project, TileId::Cast, TileId::LiveCaptions, TileId::Accessibility]);
    }

    #[test]
    fn every_screen_has_a_slider_of_its_own() {
        let mut c = ControlsPanel::new();
        c.state = Some(state());
        let hits = drawn("controls-two-screens", &mut c, AREA);
        let sliders: Vec<RectF> = (0..3).filter_map(|i| hits.iter().find(|h| h.drag && matches!(&h.action, Action::Ctl(CtlAction::Slider(Slider::Brightness(n))) if *n == i))).map(|h| h.rect).collect();
        assert_eq!(sliders.len(), 2);
        assert!(sliders[0].w > 90.0 && sliders[0].x == sliders[1].x && sliders[0].w == sliders[1].w, "{sliders:?}");
        assert!(sliders[1].y >= sliders[0].y + sliders[0].h, "one below the other");
        assert!(c.slide(Slider::Brightness(1), 0.2, true));
        assert_eq!(c.state.as_ref().unwrap().screens, [(ScreenName::Main, 0.5), (ScreenName::Other, 0.2)]);
        assert!(!c.slide(Slider::Brightness(2), 0.2, true));
    }

    #[test]
    fn every_shortcut_opens_a_page_or_a_tool_of_windows() {
        for (_, name, target) in PAGES {
            assert!(target.starts_with("ms-settings:") || crate::search::pages::at(target).is_some_and(|p| p.name == name), "{name}: {target}");
        }
        let mut c = ControlsPanel::new();
        c.state = Some(state());
        assert!(has(&drawn("controls-shortcuts", &mut c, RectF { h: 400.0, ..AREA }), &CtlAction::Page("devmgmt.msc")));
    }

    #[test]
    fn the_last_shortcut_is_in_sight_in_every_language() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let mut c = ControlsPanel::new();
            let apps: Vec<AppVolume> = (0..9).map(|i| app(&format!("App {i}"), 0.5)).collect();
            c.state = Some(ControlsState { apps, screens: vec![(ScreenName::Main, 0.5), (ScreenName::Other, 0.9), (ScreenName::Other, 0.4)], ..state() });
            let most = RectF { h: c.usual + OPEN_EXTRA_MOST, ..AREA };
            let hits = drawn("controls-shortcuts-last", &mut c, most);
            let last = hits.iter().filter(|h| matches!(h.action, Action::Ctl(CtlAction::Page(_)))).map(|h| h.rect).collect::<Vec<_>>();
            assert_eq!(last.len(), PAGES.len(), "{lang:?}");
            assert!(last.iter().all(|r| (r.h - kit::CHIP_H).abs() < 0.01), "{lang:?}: none is cut");
            assert!(c.apps_view.h >= APP_H, "{lang:?}: an app is there, the others scroll");
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn the_island_opens_as_tall_as_the_left_column() {
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { apps: vec![app("Alpha", 0.5), app("Beta", 0.5)], ..state() });
        let hits = drawn("controls-tall", &mut c, RectF { h: 400.0, ..AREA });
        let rows = hits.iter().filter(|h| matches!(h.action, Action::Ctl(CtlAction::Page(_)))).map(|h| h.rect.y as i32).collect::<std::collections::BTreeSet<_>>().len();
        assert_eq!(c.tall, left_height(2, 2, rows).ceil());
        assert_eq!(c.open_extra(), tiles_height(TILE_ROWS).max(c.tall) - c.usual);
        assert!(tiles_height(TILE_ROWS) - c.usual <= OPEN_EXTRA_MOST);
        let all = tiles(&state());
        assert!(all.len() >= 2 * TILE_ROWS - 1, "no empty rows");
        assert!(all.iter().take(2 * TILE_ROWS).any(|t| t.id == TileId::Accessibility), "it is in sight");
        let before = c.tall;
        c.state = Some(ControlsState { apps: vec![app("Alpha", 0.5)], ..state() });
        drawn("controls-tall", &mut c, AREA);
        assert_eq!(c.tall, before);
        c.state = Some(ControlsState { apps: (0..9).map(|i| app(&format!("App {i}"), 0.5)).collect(), ..state() });
        drawn("controls-tall", &mut c, AREA);
        let shown = c.apps_shown(c.state.as_ref().unwrap(), rows);
        assert!(shown > 2 && shown <= APPS_SHOWN);
        assert_eq!(c.tall, before + (shown - 2) as f32 * APP_H, "more than fit scroll");
        assert!(c.tall - c.usual <= OPEN_EXTRA_MOST);
        let one = ControlsState { screens: vec![(ScreenName::Main, 0.5)], ..c.state.clone().unwrap() };
        assert_eq!(c.apps_shown(&one, rows), APPS_SHOWN);
    }

    #[test]
    fn tiles_out_of_sight_scroll_into_reach() {
        let mut c = ControlsPanel::new();
        c.state = Some(state());
        let low = RectF { h: 140.0, ..AREA };
        let hits = drawn("controls-low", &mut c, low);
        assert!(has(&hits, &CtlAction::Toggle(TileId::Lock)) && !has(&hits, &CtlAction::More(TileId::Accessibility)));
        assert!(hits.iter().all(|h| h.rect.y + h.rect.h <= low.h + 0.01));
        c.on_hover(500.0, 80.0);
        assert!(c.on_wheel(-120));
        assert_eq!(c.zone(), Zone::Tiles);
        assert!(has(&drawn("controls-low-scrolled", &mut c, low), &CtlAction::More(TileId::Accessibility)));
    }

    #[test]
    fn an_app_slider_being_dragged_keeps_its_place() {
        let incoming = ControlsState { apps: vec![app("App", 0.1)], ..state() };
        assert_eq!(merged(incoming, Some((Slider::App(0), 0.7))).apps[0].level, 0.7);
    }

    #[test]
    fn five_outputs_fit_at_once_and_more_scroll_into_reach() {
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { outputs: (0..9).map(|i| output(i, i == 0)).collect(), ..state() });
        assert!(c.list_outputs(None));
        let area = RectF { h: 200.0, ..AREA };
        let hits = drawn("controls-outputs-top", &mut c, area);
        for i in 0..5 {
            assert!(has(&hits, &CtlAction::PickOutput(Some(i))), "output {i} should be clickable without scrolling");
        }
        c.on_hover(50.0, 80.0);
        assert!(c.smooth_wheel());
        assert!(c.on_wheel(-480));
        assert!(has(&drawn("controls-outputs-scrolled", &mut c, area), &CtlAction::PickOutput(Some(8))), "output 8 should be clickable after scrolling");
        c.state.as_mut().unwrap().outputs.iter_mut().enumerate().for_each(|(i, o)| o.default = i == 8);
        assert!(c.list_outputs(None));
        assert!(has(&drawn("controls-outputs-scrolled", &mut c, area), &CtlAction::PickOutput(Some(8))));
        assert!(c.pick_output(Some(2)) && c.picking.is_none());
        assert_eq!(c.state.as_ref().unwrap().outputs.iter().position(|o| o.default), Some(2));
    }

    #[test]
    fn an_app_can_have_an_output_of_its_own_and_windows_own_sounds_cannot() {
        let system = AppVolume { key: SYSTEM_SOUNDS.into(), ..app("System sounds", 1.0) };
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { outputs: vec![output(0, true), output(1, false)], apps: vec![system, app("Alpha", 0.5)], ..state() });
        let hits = drawn("controls-mixer", &mut c, AREA);
        assert!(has(&hits, &CtlAction::Outputs(Some(1))) && !has(&hits, &CtlAction::Outputs(Some(0))));
        assert!(c.list_outputs(Some(1)));
        let hits = drawn("controls-mixer-outputs", &mut c, AREA);
        for i in [None, Some(0), Some(1)] {
            assert!(has(&hits, &CtlAction::PickOutput(i)), "{i:?}");
        }
        assert!(c.pick_output(Some(1)));
        assert_eq!(c.state.as_ref().unwrap().apps[1].output.as_deref(), Some("id-1"));
        assert!(c.list_outputs(Some(1)) && c.pick_output(None));
        assert_eq!(c.state.as_ref().unwrap().apps[1].output, None);
        c.state.as_mut().unwrap().outputs.truncate(1);
        let hits = drawn("controls-mixer", &mut c, AREA);
        assert!(!has(&hits, &CtlAction::Outputs(None)) && !has(&hits, &CtlAction::Outputs(Some(1))));
    }

    #[test]
    fn the_wheel_over_a_slider_turns_it_and_over_many_apps_scrolls_them() {
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { apps: vec![app("Alpha", 0.5)], ..state() });
        let middle = |hits: &[HitRegion], s: Slider| hits.iter().find(|h| h.drag && matches!(&h.action, Action::Ctl(CtlAction::Slider(x)) if *x == s)).map(|h| (h.rect.x + h.rect.w / 2.0, h.rect.y + h.rect.h / 2.0)).unwrap();
        let hits = drawn("controls-wheel", &mut c, AREA);
        let (x, y) = middle(&hits, Slider::App(0));
        c.on_hover(x, y);
        assert!(c.on_wheel(120));
        assert_eq!(c.state.as_ref().unwrap().apps[0].level, 0.52);
        let (x, y) = middle(&hits, Slider::Volume);
        c.on_hover(x, y);
        assert!(c.on_wheel(-120 * 20));
        assert_eq!(c.state.as_ref().unwrap().volume, Some((0.0, false)));
        c.state = Some(ControlsState { apps: (0..8).map(|i| app(&format!("App {i}"), 0.5)).collect(), ..state() });
        let hits = drawn("controls-wheel", &mut c, AREA);
        assert!(!has(&hits, &CtlAction::AppMute(7)));
        let (x, y) = middle(&hits, Slider::App(1));
        c.on_hover(x, y);
        assert!(c.on_wheel(-120 * 5));
        assert!(has(&drawn("controls-wheel", &mut c, AREA), &CtlAction::AppMute(7)));
        assert_eq!(c.state.as_ref().unwrap().apps[1].level, 0.5);
    }

    #[test]
    fn an_apps_icon_name_and_slider_stand_side_by_side_and_mute_safely() {
        let mut c = ControlsPanel::new();
        c.state = Some(ControlsState { apps: vec![app("Alpha", 0.6), AppVolume { muted: true, ..app("A name far too long for its place", 0.6) }], outputs: vec![output(0, true), output(1, false)], ..state() });
        let hits = drawn("controls-apps-mute", &mut c, RectF { w: crate::layout::OPEN_WIDTH_MIN - 52.0, h: 284.0, ..AREA });
        for i in 0..2 {
            let of = |a: CtlAction| hits.iter().find(|h| matches!(&h.action, Action::Ctl(b) if *b == a)).map(|h| h.rect).unwrap();
            let (icon, name, bar) = (of(CtlAction::AppMute(i)), of(CtlAction::Outputs(Some(i))), of(CtlAction::Slider(Slider::App(i))));
            assert!(icon.x + icon.w <= name.x + 0.5 && name.x + name.w <= bar.x + 0.5, "{icon:?} {name:?} {bar:?}");
            assert!(bar.w > 60.0, "{bar:?}");
        }

        assert!(c.toggle_app_mute(0));
        assert!(c.state.as_ref().unwrap().apps[0].muted);
        assert!(c.toggle_app_mute(1));
        assert!(!c.state.as_ref().unwrap().apps[1].muted);
        assert!(!c.toggle_app_mute(99));
    }

    #[test]
    fn long_tile_labels_keep_their_battery_suffix_visible() {
        let r = RectF { x: 10.0, y: 20.0, w: 88.0, h: 18.0 };
        assert_eq!(tile_label_rects(r, 30.0, 32.0), None);
        let (left, right) = tile_label_rects(r, 140.0, 32.0).unwrap();
        assert_eq!((left.x, left.w), (10.0, 56.0));
        assert_eq!((right.x, right.w), (66.0, 32.0));
        let (left, right) = tile_label_rects(r, 50.0, 120.0).unwrap();
        assert_eq!(left.w, 0.0);
        assert_eq!((right.x, right.w), (10.0, 88.0));
    }
}
