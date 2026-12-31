use std::cell::Cell;
use std::ops::Range;
use std::sync::Mutex;

use crate::config::{Backdrop, Gpu, Rgba, BarApps, BatteryOpens, QuickButton, StartLogo, BarEdge, BarHide, BarMonitors, BarShape, BarSpeed, BarWidth, ClockDate, Config, Dodge, FollowMode, Idle, OpenOn, PANELS, Shape, SortBy, TAB_ICON_MAX, TAB_ICON_MIN, TaskbarCfg, VerticalAlign, with_panel};
use crate::i18n::{Lang, trf};
use crate::layout::{OPEN_WIDTH_MIN, SLIM_H_MAX, SLIM_H_MIN};
use crate::monitors::ScreenName;
use crate::panels::PanelId;
use crate::settings::edit::{toml_array, toml_string};
use crate::tools::filee::packs::ALL;
use crate::update::How;
use crate::window::hotkeys::Hotkey;

fn panel_words(id: PanelId) -> &'static str {
    match id {
        PanelId::ScreenTime => k!("Off: nothing is counted. It never leaves your PC."),
        PanelId::Upkeep => k!("Cleaning, repairs, settings and a virus scan, chosen in a window"),
        _ => "",
    }
}

const SEARCH_KEYS: &[(&str, &str)] = &[("alt+space", k!("Alt+Space")), ("ctrl+space", k!("Ctrl+Space")), ("off", k!("Off"))];
const SHOT_KEYS: &[(&str, &str)] = &[("printscreen", k!("Print Screen")), ("ctrl+printscreen", k!("Ctrl+Print Screen")), ("ctrl+shift+s", k!("Ctrl+Shift+S")), ("off", k!("Off"))];
const ISLAND_KEYS: &[(&str, &str)] = &[("alt+`", k!("Alt+`")), ("ctrl+shift+space", k!("Ctrl+Shift+Space")), ("off", k!("Off"))];

fn chosen_key(options: &'static [(&'static str, &'static str)], key: Hotkey) -> &'static str {
    options.iter().find(|(v, _)| key.is(v)).map_or("", |(v, _)| v)
}

pub enum Control {
    Toggle { table: &'static str, key: &'static str, get: fn(&Config) -> bool },
    Choice { table: &'static str, key: &'static str, options: &'static [(&'static str, &'static str)], get: fn(&Config) -> &'static str },
    Slider { table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32 },
    Panel(&'static str),
    Themes,
    Skipped,
    Muted,
    DataFolder,
    SensorScreen,
    Backup,
    Version,
    Usage,
    Calendars,
    AiAssistants,
    AiAdd,
    Player,
    MusicLines,
    Language,
    PcFound,
    Guests,
    PcNames,
    PcNumbers,
    Report,
    Tip,
    Guide,
    Book,
    OpenTab(PanelId),
    Windows(&'static str),
    TrayIcons,
    Pack(&'static str),
    Notes,
}

pub struct Row {
    pub label: &'static str,
    pub desc: &'static str,
    pub control: Control,
    pub apart: bool,
    pub when: Option<fn(&Config) -> bool>,
}

impl Row {
    fn apart(self) -> Row {
        Row { apart: true, ..self }
    }

    fn when(self, when: fn(&Config) -> bool) -> Row {
        Row { when: Some(when), ..self }
    }
}

thread_local! {
    static SCREENS: Cell<usize> = const { Cell::new(1) };
}

pub fn several(_: &Config) -> bool {
    SCREENS.get() > 1
}

pub fn told(pages: Vec<Page>, cfg: &Config) -> Vec<Page> {
    let all = crate::monitors::in_place();
    let names: Vec<String> = all.iter().enumerate().map(|(i, m)| ScreenName::of(i, m.primary, all.len()).text()).collect();
    told_on(pages, cfg, &names)
}

pub(super) fn told_on(mut pages: Vec<Page>, cfg: &Config, names: &[String]) -> Vec<Page> {
    SCREENS.set(names.len());
    for p in &mut pages {
        if names.len() > 1
            && let Some(at) = p.rows.iter().position(|r| matches!(r.control, Control::Choice { table: "taskbar", key: "hide", .. }))
        {
            let head = Row { label: p.rows[at].label, desc: k!("Pointer gone: until you push the pointer against the edge. Window maximised: while a window fills the screen."), control: Control::Tip, apart: true, when: None };
            let each = names.iter().zip(DOCK_ON).map(|(name, (key, get))| row(kept(name), "", Control::Choice { table: "taskbar", key, options: DOCK_WAYS, get }));
            let rows: Vec<Row> = std::iter::once(head).chain(each).collect();
            p.rows.splice(at..=at, rows);
        }
        p.rows.retain(|r| r.when.is_none_or(|when| when(cfg)));
    }
    pages
}

fn cards_said() -> String {
    let Some((saving, strong)) = crate::render::gpu::two() else { return String::new() };
    trf("Automatic lets the strong one sleep. Saving: {}. Strong: {}.", &[saving, strong])
}

fn kept(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut all = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = all.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.to_string().into_boxed_str());
    all.push(n);
    n
}

const DOCK_WAYS: &[(&str, &str)] = &[("off", k!("Not at all")), ("maximized", k!("Window maximised")), ("always", k!("Pointer gone")), ("none", k!("No dock here"))];

fn dock_on<const N: usize>(c: &Config) -> &'static str {
    match c.taskbar.on_screen(N, SCREENS.get()) {
        None => "none",
        Some(BarHide::Off) => "off",
        Some(BarHide::Maximized) => "maximized",
        Some(BarHide::Always) => "always",
    }
}

fn stays_somewhere(c: &Config) -> bool {
    let n = SCREENS.get().max(1);
    (0..n).any(|i| c.taskbar.on_screen(i, n) == Some(BarHide::Off))
}

const DOCK_ON: [(&str, fn(&Config) -> &'static str); 6] =
    [("screens@0", dock_on::<0>), ("screens@1", dock_on::<1>), ("screens@2", dock_on::<2>), ("screens@3", dock_on::<3>), ("screens@4", dock_on::<4>), ("screens@5", dock_on::<5>)];

pub fn screen_of(key: &str) -> Option<(usize, usize)> {
    Some((key.strip_prefix("screens@")?.parse().ok()?, SCREENS.get()))
}

impl Control {
    pub fn flips(&self) -> bool {
        matches!(self, Control::Toggle { .. } | Control::Panel(_))
    }

    pub fn is_block(&self) -> bool {
        matches!(
            self,
            Control::Themes
                | Control::Muted
                | Control::Skipped
                | Control::DataFolder
                | Control::SensorScreen
                | Control::Backup
                | Control::Version
                | Control::Usage
                | Control::Notes
                | Control::Calendars
                | Control::Language
                | Control::AiAssistants
                | Control::AiAdd
                | Control::Player
                | Control::MusicLines
                | Control::PcFound
                | Control::Guests
                | Control::PcNames
                | Control::PcNumbers
                | Control::Report
                | Control::TrayIcons
        )
    }
}

pub struct Page {
    pub title: &'static str,
    pub glyph: char,
    pub subtitle: &'static str,
    pub colour: Rgba,
    pub rows: Vec<Row>,
}

fn row(label: &'static str, desc: &'static str, control: Control) -> Row {
    Row { label, desc, control, apart: false, when: None }
}

pub fn cards(rows: &[Row]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let joins = i > 0 && {
            let prev = &rows[i - 1];
            let tab = |c: &Control| matches!(c, Control::Panel(_));
            !r.apart && !r.control.is_block() && !prev.control.is_block() && tab(&r.control) == tab(&prev.control)
        };
        match out.last_mut() {
            Some(card) if joins => card.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

fn toggle(table: &'static str, key: &'static str, get: fn(&Config) -> bool) -> Control {
    Control::Toggle { table, key, get }
}

#[allow(clippy::too_many_arguments)]
fn slider(table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32) -> Control {
    Control::Slider { table, key, min, max, step, unit, get }
}

pub const GUIDE_COLOUR: Rgba = Rgba(0x4C, 0x8B, 0xF5, 0xFF);

pub fn pages() -> Vec<Page> {
    [
        Page {
            title: k!("General"),
            glyph: '\u{E713}',
            subtitle: k!("Startup and where the island shows"),
            colour: Rgba(0x8A, 0x8F, 0x98, 0xFF),
            rows: vec![
                row(k!("Start with Windows"), k!("Open Adareva when you sign in"), toggle("general", "start_with_windows", |c| c.general.start_with_windows)),
                row(
                    k!("Show tray icon"),
                    k!("Without it, right-click the island for Settings and Quit"),
                    toggle("general", "show_tray_icon", |c| c.general.show_tray_icon),
                ),
                row(
                    k!("Screen"),
                    k!("Where the island is. On every screen, it opens on the one you point at."),
                    Control::Choice {
                        table: "general",
                        key: "follow",
                        options: &[("all", k!("Every screen")), ("follow", k!("Follow mouse")), ("primary", k!("Main screen"))],
                        get: |c| match c.general.follow {
                            FollowMode::All => "all",
                            FollowMode::Primary => "primary",
                            FollowMode::Follow | FollowMode::Fixed => "follow",
                        },
                    },
                ).apart().when(several),
                row(
                    k!("Clock on the other screens"),
                    k!("While the island is on one screen, the others show the time at the top"),
                    toggle("island", "every_screen", |c| c.island.every_screen),
                ).when(|c| several(c) && c.general.follow != FollowMode::All),
                row(
                    k!("The island in fullscreen"),
                    k!("While a game or a video fills its screen"),
                    Control::Choice {
                        table: "island",
                        key: "fullscreen",
                        options: &[("hide", k!("Hides")), ("clock", k!("Only its clock stays")), ("show", k!("Stays"))],
                        get: |c| match (c.island.fullscreen_clock, c.island.hide_in_fullscreen) {
                            (true, _) => "clock",
                            (_, true) => "hide",
                            _ => "show",
                        },
                    },
                ),
                row(
                    k!("The island over maximised windows"),
                    k!("A thin line never covers their tabs. Or they begin below it, and the strip beside it stays free."),
                    Control::Choice {
                        table: "island",
                        key: "dodge",
                        options: &[("slim", k!("Thin line")), ("off", k!("The island")), ("room", k!("They begin below"))],
                        get: |c| match (c.island.reserve, c.island.dodge) {
                            (true, _) => "room",
                            (_, Dodge::Slim) => "slim",
                            _ => "off",
                        },
                    },
                ),
                row(k!("Thin line thickness"), k!("How thick the line is over maximised windows"), slider("island", "slim_h", SLIM_H_MIN, SLIM_H_MAX, 1.0, "", |c| c.island.slim_h.clamp(SLIM_H_MIN, SLIM_H_MAX)))
                    .when(|c| c.island.music_line || c.island.idle == Idle::Line || (c.island.dodge == Dodge::Slim && !c.island.reserve)),
                row(
                    k!("When nothing is playing"),
                    k!("What the closed island shows"),
                    Control::Choice {
                        table: "island",
                        key: "idle",
                        options: &[("clock", k!("Clock")), ("line", k!("Thin line")), ("pill", k!("Empty pill")), ("hidden", k!("Hidden"))],
                        get: |c| match c.island.idle {
                            Idle::Clock => "clock",
                            Idle::Line => "line",
                            Idle::Pill => "pill",
                            Idle::Hidden => "hidden",
                        },
                    },
                ).apart(),
                row(
                    k!("Date on the island's clock"),
                    k!("Shown beside the time; Windows means your short date"),
                    Control::Choice {
                        table: "island",
                        key: "clock_date",
                        options: &[
                            ("none", k!("Off")),
                            ("weekday", k!("Weekday")),
                            ("day", k!("Day and month")),
                            ("short", k!("Windows")),
                            ("iso", "2026-12-31"),
                        ],
                        get: |c| match c.island.clock_date {
                            ClockDate::None => "none",
                            ClockDate::Weekday => "weekday",
                            ClockDate::Day => "day",
                            ClockDate::Short => "short",
                            ClockDate::Iso => "iso",
                        },
                    },
                ),
                row(
                    k!("While music plays"),
                    k!("What the closed island shows"),
                    Control::Choice {
                        table: "island",
                        key: "playing",
                        options: &[("cover", k!("Cover")), ("title", k!("Cover and title")), ("line", k!("Thin line"))],
                        get: |c| match (c.island.music_line, c.island.music_title) {
                            (true, _) => "line",
                            (_, true) => "title",
                            _ => "cover",
                        },
                    },
                ),
                row(k!("Language"), k!("Of the words in the island, the dock and Settings"), Control::Language),
                row(k!("Graphics card"), kept(&cards_said()), Control::Choice {
                    table: "general",
                    key: "gpu",
                    options: &[("auto", k!("Automatic")), ("saving", k!("The saving one")), ("strong", k!("The strong one"))],
                    get: |c| match c.general.gpu {
                        Gpu::Auto => "auto",
                        Gpu::Saving => "saving",
                        Gpu::Strong => "strong",
                    },
                })
                .apart()
                .when(|_| crate::render::gpu::two().is_some()),
            ],
        },
        Page {
            title: k!("Appearance"),
            glyph: '\u{E790}',
            subtitle: k!("Theme, shape and size of the island"),
            colour: Rgba(0xC9, 0x4F, 0xE0, 0xFF),
            rows: vec![
                row(k!("Theme"), k!("Colours of the island"), Control::Themes),
                row(
                    k!("Windows accent colour"),
                    k!("Themes without an accent of their own use it, and follow when it changes"),
                    toggle("general", "windows_accent", |c| c.general.windows_accent),
                ),
                row(
                    k!("Opacity"),
                    k!("Lower shows more of what is behind the island and the dock"),
                    slider("island", "opacity", crate::config::OPACITY_MIN, 100.0, 5.0, "%", |c| c.active_theme().opacity()),
                ),
                row(k!("Solid when closed"), k!("Windows behind don't show through; music colours still do"), toggle("island", "solid", |c| c.island.solid)),
                row(
                    k!("Shape"),
                    k!("Hanging joins the top edge like a laptop notch"),
                    Control::Choice {
                        table: "island",
                        key: "shape",
                        options: &[("hanging", k!("Hanging")), ("floating", k!("Floating"))],
                        get: |c| if c.island.shape == Shape::Hanging { "hanging" } else { "floating" },
                    },
                ),
                row(k!("Gap from top"), k!("Between the floating island and the screen's edge"), slider("island", "top_offset", 0.0, 24.0, 1.0, "", |c| c.island.top_offset))
                    .when(|c| c.island.shape == Shape::Floating),
                row(k!("Closed width"), k!("The small island, as it rests at the top of the screen while music plays"), slider("island", "collapsed_w", 140.0, 320.0, 2.0, "", |c| c.island.collapsed_w)).apart(),
                row(k!("Closed height"), "", slider("island", "collapsed_h", 26.0, 44.0, 1.0, "", |c| c.island.collapsed_h)),
                row(k!("Closed corners"), k!("How round the small island is"), slider("island", "radius_collapsed", 4.0, 22.0, 1.0, "", |c| c.island.radius_collapsed)),
                row(k!("Clock size"), k!("Of the time on the small island"), slider("island", "clock_size", crate::config::CLOCK_SIZE_MIN, crate::config::CLOCK_SIZE_MAX, 5.0, "%", |c| c.island.clock_size)),
                row(k!("Open width"), k!("The large island that opens under the pointer. It opens as you move this, to show what changes."), slider("island", "expanded_w", OPEN_WIDTH_MIN, 800.0, 10.0, "", |c| c.island.expanded_w)).apart(),
                row(k!("Open height"), "", slider("island", "expanded_h", 200.0, 400.0, 10.0, "", |c| c.island.expanded_h)),
                row(k!("Tab icons"), k!("How large the icons at the top of the open island are. Larger ones make the island larger too."), slider("island", "tab_icon", TAB_ICON_MIN, TAB_ICON_MAX, 1.0, "", |c| c.island.icons())),
                row(k!("Open corners"), k!("How round the corners of the large island are. It opens as you move this."), slider("island", "radius_expanded", 12.0, 40.0, 1.0, "", |c| c.island.radius_expanded)),
            ],
        },
        Page {
            title: k!("Behaviour"),
            glyph: '\u{E916}',
            subtitle: k!("How quickly the island opens and closes"),
            colour: Rgba(0xF5, 0x82, 0x2A, 0xFF),
            rows: vec![
                row(
                    k!("Open island"),
                    k!("Point at the closed island, or click it"),
                    Control::Choice {
                        table: "island",
                        key: "open_on",
                        options: &[("hover", k!("Hover")), ("click", k!("Click"))],
                        get: |c| match c.island.open_on {
                            OpenOn::Hover => "hover",
                            OpenOn::Click => "click",
                        },
                    },
                ),
                row(
                    k!("Open island key"),
                    k!("Opens or closes the island from any app"),
                    Control::Choice {
                        table: "island",
                        key: "key",
                        options: ISLAND_KEYS,
                        get: |c| chosen_key(ISLAND_KEYS, c.island.key),
                    },
                ),
                row(k!("Open after hovering"), k!("How long the pointer rests before it opens"), slider("island", "hover_delay_ms", 0.0, 1000.0, 50.0, " ms", |c| c.island.hover_delay_ms as f32)).when(|c| c.island.open_on == OpenOn::Hover),
                row(k!("Close after leaving"), "", slider("island", "collapse_delay_ms", 100.0, 1500.0, 50.0, " ms", |c| c.island.collapse_delay_ms as f32)),
                row(k!("Popup time"), k!("How long volume, caps lock… popups stay"), slider("popups", "duration_ms", 800.0, 5000.0, 100.0, " ms", |c| c.popups.duration_ms as f32)),
            ],
        },
        Page {
            title: k!("Popups"),
            glyph: '\u{E7E7}',
            subtitle: k!("What drops down from the island"),
            colour: Rgba(0x7C, 0x5C, 0xF5, 0xFF),
            rows: vec![
                row(k!("Volume"), "", toggle("popups", "volume", |c| c.popups.volume)),
                row(k!("Microphone mute"), "", toggle("popups", "mic", |c| c.popups.mic)),
                row(k!("Caps Lock"), "", toggle("popups", "caps_lock", |c| c.popups.caps_lock)),
                row(k!("Brightness"), "", toggle("popups", "brightness", |c| c.popups.brightness)),
                row(k!("Bluetooth devices"), "", toggle("popups", "bluetooth", |c| c.popups.bluetooth)),
                row(k!("Bluetooth devices disconnecting"), "", toggle("popups", "bluetooth_gone", |c| c.popups.bluetooth_gone)),
                row(k!("Wi-Fi"), k!("When a network connects or disconnects"), toggle("popups", "wifi", |c| c.popups.wifi)),
                row(k!("Notifications"), k!("New notifications drop down from the island"), toggle("popups", "notifications", |c| c.popups.notifications)),
                row(k!("Heat warning"), k!("When the processor or the graphics card stays over its red limit for a minute"), toggle("popups", "heat", |c| c.popups.heat)),
            ],
        },
        Page {
            title: k!("Taskbar"),
            glyph: '\u{E75B}',
            subtitle: k!("Adareva's own dock"),
            colour: Rgba(0x2F, 0x7F, 0xEA, 0xFF),
            rows: vec![
                row(
                    k!("Use Adareva's taskbar"),
                    k!("Hides Windows' taskbar while on. Right-click the dock for Show Windows taskbar."),
                    toggle("taskbar", "enabled", |c| c.taskbar.enabled),
                ),
                row(
                    k!("Shape"),
                    k!("Hang from the edge like the notch, or float above it"),
                    Control::Choice {
                        table: "taskbar",
                        key: "shape",
                        options: &[("notch", k!("Notch")), ("island", k!("Island"))],
                        get: |c| match c.taskbar.shape {
                            BarShape::Notch => "notch",
                            BarShape::Island => "island",
                        },
                    },
                ).apart(),
                row(
                    k!("Length"),
                    k!("Fitted to its apps, or along the whole edge like Windows' taskbar"),
                    Control::Choice {
                        table: "taskbar",
                        key: "width",
                        options: &[("fit", k!("Fit")), ("full", k!("Full width")), ("maximized", k!("Full over maximised windows"))],
                        get: |c| match c.taskbar.width {
                            BarWidth::Fit => "fit",
                            BarWidth::Full => "full",
                            BarWidth::Maximized => "maximized",
                        },
                    },
                ),
                row(
                    k!("Side"),
                    k!("The dock sits in the middle of this edge"),
                    Control::Choice {
                        table: "taskbar",
                        key: "edge",
                        options: &[("auto", k!("Same as Windows")), ("bottom", k!("Bottom")), ("left", k!("Left")), ("right", k!("Right")), ("top", k!("Top"))],
                        get: |c| match c.taskbar.edge {
                            BarEdge::Auto => "auto",
                            BarEdge::Bottom => "bottom",
                            BarEdge::Left => "left",
                            BarEdge::Right => "right",
                            BarEdge::Top => "top",
                        },
                    },
                ),
                row(
                    k!("Icons on a side dock"),
                    k!("Start at the top and add below, or centred along the side"),
                    Control::Choice {
                        table: "taskbar",
                        key: "vertical_align",
                        options: &[("centre", k!("Centred")), ("top", k!("From the top"))],
                        get: |c| match c.taskbar.vertical_align {
                            VerticalAlign::Top => "top",
                            VerticalAlign::Centre => "centre",
                        },
                    },
                ),
                row(
                    k!("When the dock hides"),
                    k!("Pointer gone: until you push the pointer against the edge. Window maximised: while a window fills the screen."),
                    Control::Choice {
                        table: "taskbar",
                        key: "hide",
                        options: &[("off", k!("Not at all")), ("maximized", k!("Window maximised")), ("always", k!("Pointer gone"))],
                        get: |c| match c.taskbar.hiding() {
                            BarHide::Off => "off",
                            BarHide::Maximized => "maximized",
                            BarHide::Always => "always",
                        },
                    },
                ).apart(),
                row(k!("Windows go under the dock"), k!("Maximised windows fill the whole screen, and the dock lies over them"), toggle("taskbar", "under", |c| c.taskbar.under))
                    .when(stays_somewhere),
                row(
                    k!("Apps on each screen"),
                    "",
                    Control::Choice {
                        table: "taskbar",
                        key: "apps",
                        options: &[("all", k!("All apps")), ("screen", k!("Only that screen's")), ("open", k!("Only open apps"))],
                        get: |c| match c.taskbar.apps {
                            BarApps::All => "all",
                            BarApps::Screen => "screen",
                            BarApps::Open => "open",
                        },
                    },
                ).apart().when(several),
                row(
                    k!("Tray icons"),
                    "",
                    Control::Choice {
                        table: "taskbar",
                        key: "tray",
                        options: &[("primary", k!("Main screen")), ("all", k!("Every screen"))],
                        get: |c| match c.taskbar.tray {
                            BarMonitors::Primary => "primary",
                            BarMonitors::All => "all",
                        },
                    },
                ).when(several),
                row(k!("Icons by the clock"), k!("Ticked ones stay on the dock, the others go under ^"), Control::TrayIcons),
                row(k!("Unread badges"), k!("Counts an app's new notifications on its icon"), toggle("taskbar", "badges", |c| c.taskbar.badges)).apart(),
                row(
                    k!("Start button"),
                    k!("The Windows logo in your accent colour, or in Windows' blue"),
                    Control::Choice {
                        table: "taskbar",
                        key: "start_logo",
                        options: &[("accent", k!("Accent colour")), ("windows", k!("Windows blue"))],
                        get: |c| if c.taskbar.start_logo == StartLogo::Windows { "windows" } else { "accent" },
                    },
                ),
                row(k!("Start on the dock"), k!("Off: the Windows key still opens Start"), toggle("taskbar", "start", |c| c.taskbar.start)),
                row(k!("Search on the dock"), k!("Opens Windows' search"), toggle("taskbar", "search", |c| c.taskbar.search)),
                row(k!("Microphone on the dock"), k!("Shows when it's muted or in use; a click opens its settings"), toggle("taskbar", "mic", |c| c.taskbar.mic)),
                row(k!("Network on the dock"), k!("Wi-Fi or cable; a click shows how fast it is"), toggle("taskbar", "network", |c| c.taskbar.network)),
                row(k!("Network speed always shown"), k!("Down and up beside the icon, every second"), toggle("taskbar", "net_speed", |c| c.taskbar.net_speed)).when(|c| c.taskbar.network),
                row(k!("Sound on the dock"), k!("Its level; a click opens the volume, the wheel over it turns it"), toggle("taskbar", "sound", |c| c.taskbar.sound)),
                row(k!("Keyboard language"), k!("Shown when you have more than one; a click switches"), toggle("taskbar", "language", |c| c.taskbar.language)),
                row(k!("IME mode"), k!("Whether a Chinese, Japanese or Korean keyboard types its own letters or English"), toggle("taskbar", "ime", |c| c.taskbar.ime)),
                row(
                    k!("Battery opens"),
                    k!("Adareva's controls on the island, or Windows' quick settings"),
                    Control::Choice {
                        table: "taskbar",
                        key: "battery",
                        options: &[("island", k!("Island")), ("windows", k!("Windows"))],
                        get: |c| if c.taskbar.battery == BatteryOpens::Windows { "windows" } else { "island" },
                    },
                ),
                row(
                    k!("Quick settings button"),
                    k!("Volume, Wi-Fi and more in one click"),
                    Control::Choice {
                        table: "taskbar",
                        key: "quick",
                        options: &[("auto", k!("Desktop PCs only")), ("always", k!("Always")), ("never", k!("Never"))],
                        get: |c| match c.taskbar.quick {
                            QuickButton::Auto => "auto",
                            QuickButton::Always => "always",
                            QuickButton::Never => "never",
                        },
                    },
                ),
                row(k!("Clock on the dock"), k!("The notch already shows the time when nothing is playing"), toggle("taskbar", "clock", |c| c.taskbar.clock)),
                row(k!("Volume with the wheel"), k!("Scroll over the dock to turn the volume"), toggle("taskbar", "wheel_volume", |c| c.taskbar.wheel_volume)),
                row(k!("Middle-click closes an app"), k!("Off: it opens a new window, as on Windows' taskbar"), toggle("taskbar", "middle_close", |c| c.taskbar.middle_close)),
                row(k!("Recycle Bin"), k!("Opens with a click; drop files on it to delete them"), toggle("taskbar", "recycle_bin", |c| c.taskbar.recycle_bin)),
                row(k!("Show desktop"), k!("A thin strip at the end of the dock"), toggle("taskbar", "desktop", |c| c.taskbar.desktop)),
                row(k!("Line on Show desktop"), k!("Without it, the strip lights up only under the pointer"), toggle("taskbar", "desktop_line", |c| c.taskbar.desktop && c.taskbar.desktop_line)),
                row(k!("Icon zoom"), k!("Icons grow under the pointer"), toggle("taskbar", "zoom", |c| c.taskbar.zoom)).apart(),
                row(k!("Light under the pointer"), k!("The light square behind the icon you point at"), toggle("taskbar", "highlight", |c| c.taskbar.highlight)),
                row(
                    k!("Animation speed"),
                    k!("How fast the dock moves"),
                    Control::Choice {
                        table: "taskbar",
                        key: "speed",
                        options: &[("calm", k!("Calm")), ("normal", k!("Normal")), ("quick", k!("Quick"))],
                        get: |c| match c.taskbar.speed {
                            BarSpeed::Calm => "calm",
                            BarSpeed::Normal => "normal",
                            BarSpeed::Quick => "quick",
                        },
                    },
                ),
                row(k!("Size"), k!("How thick the dock is"), slider("taskbar", "height", 32.0, 72.0, 2.0, "", |c| c.taskbar.height_dip())),
                row(k!("Icon size"), k!("How large the app icons are"), slider("taskbar", "icons", 100.0, 150.0, 10.0, "%", |c| c.taskbar.icons.clamp(100.0, 150.0))),
                row(k!("Gap from edge"), k!("Space between an island dock and the screen edge"), slider("taskbar", "gap", 0.0, 24.0, 1.0, "", |c| c.taskbar.gap.clamp(0.0, 24.0))).when(|c| c.taskbar.shape == BarShape::Island),
            ],
        },
        Page {
            title: k!("Wallpapers"),
            glyph: '\u{E91B}',
            subtitle: k!("Videos on the desktop, on the lock screen and as the screen saver"),
            colour: Rgba(0x3E, 0x9C, 0x6B, 0xFF),
            rows: vec![
                row(k!("Videos as wallpaper"), k!("In the island's Wallpapers tab, one for each screen"), Control::OpenTab(PanelId::Wallpapers)),
                row(
                    k!("Lock and permission screens"),
                    k!("A frame of the videos, as Windows plays none there. Your own pictures come back when this is off."),
                    toggle("saver", "lock_screen", |c| c.saver.lock_screen),
                ),
                row(k!("Videos on the battery too"), k!("Off: they wait for the charger, and the battery lasts longer"), toggle("wallpapers", "on_battery", |c| c.wallpapers.on_battery)).when(|_| crate::power::portable()),
                row(
                    k!("Play the videos as the screen saver"),
                    k!("Windows starts it when the PC is idle: each screen's video, with the clock on top"),
                    toggle("saver", "enabled", |c| c.saver.enabled),
                )
                .apart(),
                row(
                    k!("Minutes before it starts"),
                    k!("Without the mouse or the keyboard"),
                    slider("saver", "wait_min", crate::config::SAVER_WAIT_MIN as f32, crate::config::SAVER_WAIT_MAX as f32, 1.0, "", |c| {
                        c.saver.wait_min.clamp(crate::config::SAVER_WAIT_MIN, crate::config::SAVER_WAIT_MAX) as f32
                    }),
                )
                .when(|c| c.saver.enabled),
                row(k!("Lock when it ends"), k!("Windows asks for your PIN or password when you come back"), toggle("saver", "lock", |c| c.saver.lock)).when(|c| c.saver.enabled),
            ],
        },
        Page {
            title: k!("Tabs"),
            glyph: '\u{E8A9}',
            subtitle: k!("Which tabs the open island has, and their keys"),
            colour: Rgba(0x13, 0xAF, 0xA8, 0xFF),
            rows: PANELS
                .iter()
                .filter_map(|name| PanelId::from_config_name(name).map(|id| row(id.title(), panel_words(id), Control::Panel(name))))
                .chain([
                    row(
                        k!("Search key"),
                        k!("Opens the Search tab from any app"),
                        Control::Choice {
                            table: "search",
                            key: "key",
                            options: SEARCH_KEYS,
                            get: |c| chosen_key(SEARCH_KEYS, c.search.key),
                        },
                    ).apart(),
                    row(
                        k!("Screenshot key"),
                        k!("Pick an area or a window, from any app"),
                        Control::Choice {
                            table: "screenshots",
                            key: "key",
                            options: SHOT_KEYS,
                            get: |c| chosen_key(SHOT_KEYS, c.screenshots.key),
                        },
                    ),
                    row(k!("Copy screenshots"), k!("Ready to paste; each one is saved in your Screenshots folder too"), toggle("screenshots", "copy", |c| c.screenshots.copy)),
                    row(k!("Preview files with Space"), k!("In Explorer and on the desktop; arrow keys go on, Space or Esc closes"), toggle("preview", "enabled", |c| c.preview.enabled)).apart(),
                    row(k!("New wallpaper every day"), k!("From the section you switch \"Daily\" on for in the Wallpapers tab"), toggle("wallpapers", "daily", |c| c.wallpapers.daily)),
                    row(
                        k!("Temperature"),
                        k!("For the weather in the Widgets tab"),
                        Control::Choice {
                            table: "widgets",
                            key: "units",
                            options: &[("auto", k!("Auto")), ("celsius", "°C"), ("fahrenheit", "°F")],
                            get: |c| c.widgets.units.name(),
                        },
                    ),
                    row(
                        k!("Keep screen time"),
                        k!("Older days go at the next start or the next day"),
                        Control::Choice {
                            table: "screentime",
                            key: "keep",
                            options: &[("2 weeks", k!("2 weeks")), ("3 months", k!("3 months")), ("1 year", k!("1 year")), ("2 years", k!("2 years"))],
                            get: |c| c.screentime.keep.name(),
                        },
                    ),
                    row(
                        k!("Task Manager order"),
                        "",
                        Control::Choice {
                            table: "taskmgr",
                            key: "sort",
                            options: &[("cpu", k!("Processor")), ("memory", k!("Memory"))],
                            get: |c| if c.taskmgr.sort == SortBy::Memory { "memory" } else { "cpu" },
                        },
                    )
                    .apart(),
                    row(
                        k!("Keep what the PC was busy with"),
                        k!("For the Task Manager's History; it stays on this PC. Off: nothing new is noted, and what there is stays."),
                        Control::Choice {
                            table: "taskmgr",
                            key: "history",
                            options: &[("off", k!("Off")), ("1 week", k!("1 week")), ("3 months", k!("3 months")), ("1 year", k!("1 year")), ("2 years", k!("2 years")), ("forever", k!("Forever"))],
                            get: |c| c.taskmgr.history.name(),
                        },
                    )
                    .when(|_| !crate::store::STORE),
                ])
                .collect(),
        },
        Page {
            title: k!("AI"),
            glyph: '\u{E99A}',
            subtitle: k!("Which assistants Search shows above its field"),
            colour: Rgba(0x6E, 0x5B, 0xF0, 0xFF),
            rows: vec![
                row(k!("Assistants"), k!("Click one to show or hide it in Search"), Control::AiAssistants),
                row(k!("Add your own"), k!("AI apps on this PC, a website, or any program"), Control::AiAdd),
            ],
        },
        Page {
            title: k!("Music"),
            glyph: '\u{E8D6}',
            subtitle: k!("Lyrics and colours while something plays"),
            colour: Rgba(0xF0, 0x48, 0x7F, 0xFF),
            rows: vec![
                row(
                    k!("Synced lyrics"),
                    k!("Fetched from LRCLIB using only the song title and artist"),
                    toggle("music", "lyrics", |c| c.music.lyrics),
                ),
                row(
                    k!("Lyrics on closed island"),
                    k!("Show the current line on the closed island while playing"),
                    toggle("music", "closed_lyrics", |c| c.music.closed_lyrics),
                )
                .when(|c| c.music.lyrics),
                row(k!("Island in the music's colour"), k!("While something plays"), toggle("music", "tint", |c| c.music.tint)),
                row(k!("Clock while music plays"), k!("On the closed island, between the cover and the bars"), toggle("music", "clock", |c| c.music.clock)),
                row(
                    k!("App buttons without names"),
                    k!("While nothing plays, the Music tab has buttons that open your players: with this on, only their icons. While something plays they aren't there."),
                    toggle("music", "icons_only", |c| c.music.icons_only),
                ),
                row(k!("Line under the song"), k!("It moves to what the PC plays. Adareva only listens while the Music tab is open, and keeps nothing."), Control::MusicLines),
                row(k!("Player to follow"), k!("When several apps have music, the island shows this one"), Control::Player),
            ],
        },
        Page {
            title: k!("Calendar"),
            glyph: '\u{E787}',
            subtitle: k!("Events from the calendars you use"),
            colour: Rgba(0xE8, 0x45, 0x45, 0xFF),
            rows: vec![
                row(k!("Your calendars"), k!("Google Calendar, Outlook or Todoist, by their secret link"), Control::Calendars),
                row(k!("A note before events"), k!("On the island, 10 minutes before each one starts"), toggle("calendar", "notes", |c| c.calendar.notes)),
            ],
        },
        Page {
            title: k!("Clipboard"),
            glyph: '\u{E77F}',
            subtitle: k!("What you copy, kept for later"),
            colour: Rgba(0xE3, 0x9D, 0x12, 0xFF),
            rows: vec![
                row(k!("Clipboard history"), k!("Keep what you copy"), toggle("clipboard", "enabled", |c| c.clipboard.enabled)),
                row(k!("Paste on click"), k!("Clicking an item also pastes it where you were typing"), toggle("clipboard", "paste_on_click", |c| c.clipboard.paste_on_click)),
                row(k!("Keep password copies"), k!("Hidden on screen and encrypted for your Windows account"), toggle("clipboard", "capture_private", |c| c.clipboard.capture_private)),
                row(k!("Items to keep"), k!("Pinned items are always kept"), slider("clipboard", "max_items", 20.0, 500.0, 10.0, "", |c| c.clipboard.max_items as f32)),
                row(k!("Apps not kept"), k!("Their copies stay out of the history"), Control::Skipped),
            ],
        },
        Page {
            title: k!("Notifications"),
            glyph: '\u{EA8F}',
            subtitle: k!("Windows notifications in the island"),
            colour: Rgba(0x2E, 0xAD, 0x5B, 0xFF),
            rows: vec![
                row(k!("Show notifications"), k!("Mirror Windows notifications in the island"), toggle("notifications", "enabled", |c| c.notifications.enabled)),
                row(
                    k!("Show what Windows doesn't pop up"),
                    k!("Do you see the same notification twice? Turn that app's banners off in Windows and this on: then only the island shows it."),
                    toggle("notifications", "without_banners", |c| c.notifications.without_banners),
                ),
                row(k!("Windows' notification settings"), k!("Pick an app there to turn its banners off: the boxes at the bottom right"), Control::Windows("ms-settings:notifications")),
                row(k!("Muted apps"), k!("These never pop up"), Control::Muted),
            ],
        },
        Page {
            title: k!("Sensor screen"),
            glyph: '\u{E8EA}',
            subtitle: k!("This PC's temperatures, load and fans on a phone or tablet"),
            colour: Rgba(0x1F, 0xA3, 0xC9, 0xFF),
            rows: vec![
                row(k!("Phone sensor screen"), k!("By USB or Wi-Fi, laid out by itself for what this PC has"), toggle("sensors", "enabled", |c| c.sensors.enabled)),
                row(
                    k!("Over Wi-Fi"),
                    k!("In a phone's browser at home, with a code. Windows may ask to let Adareva through."),
                    toggle("sensors", "wifi", |c| c.sensors.wifi),
                ),
                row(k!("Over USB"), k!("With USB debugging on, the panel opens on the phone by itself and its screen stays on"), toggle("sensors", "usb", |c| c.sensors.usb)),
                row(k!("Addresses"), "", Control::SensorScreen),
                row(k!("Devices on Wi-Fi"), k!("Each gives a code once that only this PC shows. All of them can only look."), Control::Guests),
                row(k!("This PC"), k!("Found by itself, now and whenever something changes"), Control::PcFound),
                row(k!("Names and order"), k!("As the panel shows them. An empty field keeps the name that was found."), Control::PcNames),
                row(k!("Limits"), k!("Where the bars are full and the light changes. Grey numbers were found by itself and hold while a field is empty. No program can read the power supply's: it stands on its label."), Control::PcNumbers),
            ],
        },
        Page {
            title: k!("User guide"),
            glyph: '\u{E897}',
            subtitle: k!("How everything is done, step by step"),
            colour: GUIDE_COLOUR,
            rows: vec![
                row(k!("User guide"), k!("Every part of Adareva with pictures and arrows. It opens as a PDF"), Control::Book),
                row(k!("First steps"), k!("The language, the parts, the colours and the keys, one after another"), Control::Guide),
            ],
        },
        extra_page(),
        Page { title: k!("Data & about"), glyph: '\u{E946}', subtitle: k!("Where things are kept, and the version"), colour: Rgba(0xA0, 0x71, 0x4F, 0xFF), rows: about_rows() },
    ]
    .into_iter()
    .chain(report_page())
    .collect()
}

fn extra_page() -> Page {
    let tip = row(k!("Adareva works without these"), k!("They are for turning files into other formats. When something you want needs one, you are asked first, and it is downloaded once. Here you can get them ahead of time, or remove them again. Updates of Adareva leave them as they are."), Control::Tip);
    let each = ALL.iter().map(|p| row(p.name, p.about, Control::Pack(p.id)));
    let mut rows: Vec<Row> = std::iter::once(tip).chain(each).collect();
    rows[1].apart = true;
    Page { title: k!("Extra packages"), glyph: '\u{E7B8}', subtitle: k!("Optional: nothing here is downloaded unless you want it"), colour: Rgba(0x8A, 0x63, 0xD2, 0xFF), rows }
}

fn report_page() -> Option<Page> {
    crate::update::page().map(|_| report_page_as_if())
}

pub fn report_page_as_if() -> Page {
    let rows = vec![row(k!("What goes along"), k!("The form opens with this and the program's latest records."), Control::Report)];
    Page { title: k!("Report a problem"), glyph: '\u{EBE8}', subtitle: k!("Something doesn't work? A form on the project's page takes it"), colour: Rgba(0xD9, 0x5B, 0x43, 0xFF), rows }
}

fn about_rows() -> Vec<Row> {
    let mut rows = vec![row(k!("Data folder"), k!("Settings and clipboard history live here"), Control::DataFolder), row(k!("Backup"), k!("Settings, notes, tasks and reminders in one file"), Control::Backup)];
    if crate::update::has_feed() {
        rows.push(row(
            k!("New versions"),
            k!("Looked for once a day. By itself: goes in when nobody is at the PC. By hand: Adareva tells you, and you press Install."),
            Control::Choice {
                table: "general",
                key: "updates",
                options: &[("itself", k!("By itself")), ("hand", k!("By hand")), ("off", k!("Off"))],
                get: |c| match c.general.updates_how() {
                    How::Itself => "itself",
                    How::ByHand => "hand",
                    How::Off => "off",
                },
            },
        ));
    }
    rows.push(row(k!("Version"), "", Control::Version));
    rows.push(row(k!("What it takes"), k!("Adareva's own share of this PC, as in Task Manager"), Control::Usage));
    rows.push(row(k!("Release notes"), k!("What each version added and mended, the newest first"), Control::Notes));
    rows
}

pub fn toggle_panel(current: &[String], name: &str, on: bool) -> Vec<String> {
    if on { with_panel(current, name) } else { current.iter().filter(|p| p.as_str() != name).cloned().collect() }
}

pub fn slider_value(frac: f32, min: f32, max: f32, step: f32) -> f32 {
    let v = min + frac.clamp(0.0, 1.0) * (max - min);
    ((v - min) / step).round() * step + min
}

pub fn slider_toml(v: f32, step: f32) -> String {
    if step >= 1.0 && v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") }
}

pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once((crate::i18n::SYSTEM, k!("Same as Windows"))).chain(Lang::ALL.into_iter().map(|l| (l.code(), l.native_name()))).collect()
}

pub fn chosen_language(value: &str) -> &'static str {
    Lang::from_code(value).map_or(crate::i18n::SYSTEM, Lang::code)
}

pub fn picked(table: &'static str, key: &'static str, v: &'static str) -> Vec<(&'static str, String)> {
    let is = |b: bool| b.to_string();
    match (table, key) {
        ("island", "fullscreen") => vec![("hide_in_fullscreen", is(v != "show")), ("fullscreen_clock", is(v == "clock"))],
        ("general", "updates") => vec![("updates", is(v != "off")), ("updates_by_hand", is(v == "hand"))],
        ("island", "dodge") if v == "room" => vec![("reserve", is(true))],
        ("island", "dodge") => vec![("reserve", is(false)), ("dodge", toml_string(v))],
        ("island", "playing") => vec![("music_line", is(v == "line")), ("music_title", is(v == "title"))],
        ("taskbar", "hide") if v == "off" => vec![("autohide", is(false))],
        ("taskbar", "hide") => vec![("autohide", is(true)), ("hide", toml_string(v))],
        _ => vec![(key, toml_string(v))],
    }
}

pub fn picked_on(cfg: &TaskbarCfg, at: usize, count: usize, how: &'static str) -> Vec<(&'static str, String)> {
    let mut keys = vec![("screens", toml_array(&cfg.with_screen(at, count, how)))];
    if at == 0 && how != "none" {
        keys.extend(picked("taskbar", "hide", how));
    }
    keys
}

pub fn needs(table: &str, key: &str, on: bool) -> Option<&'static str> {
    (on && (table, key) == ("taskbar", "desktop_line")).then_some("desktop")
}

pub fn is_glass(b: Backdrop) -> bool {
    b == Backdrop::Glass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::edit::set_value;

    #[test]
    fn every_row_writes_a_key_the_config_accepts() {
        let c = Config::default();
        for page in pages() {
            for r in page.rows {
                let (table, key, value) = match r.control {
                    Control::Toggle { table, key, get } => (table, key, vec![(key, get(&c).to_string())]),
                    Control::Choice { table, key, get, .. } => (table, key, picked(table, key, get(&c))),
                    Control::Slider { table, key, step, get, .. } => (table, key, vec![(key, slider_toml(get(&c), step))]),
                    _ => continue,
                };
                let text = value.iter().fold(String::new(), |text, (k, v)| set_value(&text, table, k, v));
                let parsed = crate::config::parse(&text);
                assert!(parsed.is_ok(), "{table}.{key} = {value:?}: {:?}", parsed.err());
                if key == "opacity" {
                    assert_eq!(parsed.unwrap().active_theme().tint, c.active_theme().tint);
                    continue;
                }
                if key == "desktop_line" {
                    continue;
                }
                assert_eq!(parsed.unwrap(), c, "{table}.{key} default must round-trip");
            }
        }
    }

    #[test]
    fn the_line_brings_the_show_desktop_strip_with_it() {
        let line = pages().into_iter().flat_map(|p| p.rows).find_map(|r| match r.control {
            Control::Toggle { key: "desktop_line", get, .. } => Some(get),
            _ => None,
        });
        let line = line.expect("its row");
        let mut c = Config::default();
        assert!(!c.taskbar.desktop && !line(&c), "no strip, no line");
        c.taskbar.desktop = true;
        assert!(line(&c));
        assert_eq!(needs("taskbar", "desktop_line", true), Some("desktop"));
        assert_eq!((needs("taskbar", "desktop_line", false), needs("taskbar", "clock", true)), (None, None));
    }

    #[test]
    fn taskbar_page_edits_the_taskbar_section() {
        let page = pages().into_iter().find(|p| p.title == "Taskbar").expect("Taskbar page");
        let keys: Vec<&str> = page
            .rows
            .iter()
            .filter_map(|r| match r.control {
                Control::Toggle { table: "taskbar", key, .. }
                | Control::Choice { table: "taskbar", key, .. }
                | Control::Slider { table: "taskbar", key, .. } => Some(key),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            ["enabled", "shape", "width", "edge", "vertical_align", "hide", "under", "apps", "tray", "badges", "start_logo", "start", "search", "mic", "network", "net_speed", "sound", "language", "ime", "battery", "quick", "clock", "wheel_volume", "middle_close", "recycle_bin", "desktop", "desktop_line", "zoom", "highlight", "speed", "height", "icons", "gap"]
        );
    }

    #[test]
    fn choice_options_are_valid_values_and_the_last_one_picked_holds() {
        for page in pages() {
            for r in page.rows {
                if let Control::Choice { table, key, options, get } = r.control {
                    for (before, _) in options {
                        for (v, _) in options {
                            let text = [before, v].iter().flat_map(|v| picked(table, key, v)).fold(String::new(), |text, (k, v)| set_value(&text, table, k, &v));
                            let parsed = crate::config::parse(&text).unwrap_or_else(|e| panic!("{table}.{key} = {v}: {e:?}"));
                            assert_eq!(get(&parsed), *v, "{table}.{key} after {before}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn what_an_earlier_version_wrote_still_holds() {
        let number = |v: &toml::Value| v.as_float().or_else(|| v.as_integer().map(|n| n as f64));
        for text in [include_str!("../config/testdata/094-secilen.toml"), include_str!("../config/testdata/094-secilen2.toml"), include_str!("../config/testdata/094-elle.toml")] {
            let cfg = crate::config::parse(text).unwrap();
            assert_eq!(crate::config::parse_most(text).unwrap().1.len(), 0);
            let said: toml::Table = text.parse().unwrap();
            let (mut looked, mut other) = (0, Vec::new());
            for row in pages().into_iter().flat_map(|p| p.rows) {
                let (table, now) = match row.control {
                    Control::Toggle { table, key, get } => (table, vec![(key, get(&cfg).to_string())]),
                    Control::Choice { table, key, get, .. } => (table, picked(table, key, get(&cfg))),
                    Control::Slider { table, key, step, get, .. } => (table, vec![(key, slider_toml(get(&cfg), step))]),
                    _ => continue,
                };
                for (key, v) in now {
                    let Some(was) = said.get(table).and_then(|t| t.get(key)).filter(|v| v.as_str() != Some("fixed")) else { continue };
                    let v = format!("v = {v}").parse::<toml::Table>().unwrap().remove("v").unwrap();
                    let same = match (number(was), number(&v)) {
                        (Some(a), Some(b)) => (a - b).abs() < 0.06,
                        _ => *was == v,
                    };
                    looked += 1;
                    if !same {
                        other.push(format!("{table}.{key} was {was}, and is {v}"));
                    }
                }
            }
            assert!(looked > 10 && other.is_empty(), "{looked}: {other:#?}");
        }
        let own = crate::config::parse(include_str!("../config/testdata/094-elle.toml")).unwrap();
        assert_eq!((own.theme.as_str(), own.panels.len(), own.sensors.pc.names.len(), own.apps.list.len()), ("mine", 5, 2, 1));
        assert_eq!((own.general.follow, own.general.fixed_monitor.as_deref()), (FollowMode::Fixed, Some(r"\\.\DISPLAY2")));
        assert_eq!((own.taskbar.pinned.map_or(0, |p| p.len()), own.clipboard.skip_apps.len(), own.widgets.place.as_str()), (2, 2, "Ankara"));
    }

    #[test]
    fn panels_switch_back_on_in_their_usual_place() {
        let cur = ["music", "clipboard"].map(String::from);
        assert_eq!(toggle_panel(&cur, "taskmgr", true), ["music", "taskmgr", "clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", false), ["clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", true), ["music", "clipboard"]);
    }

    fn cards_of(title: &str) -> Vec<std::ops::Range<usize>> {
        cards(&pages().into_iter().find(|p| p.title == title).expect("page").rows)
    }

    #[test]
    fn rows_are_grouped_into_cards() {
        assert_eq!(cards_of("General"), [0..2, 2..7, 7..10, 10..11, 11..12]);
        assert_eq!(cards_of("Wallpapers"), [0..3, 3..6]);
        let mut c = Config::default();
        let mut with = |change: fn(&mut Config)| {
            change(&mut c);
            told_on(pages(), &c, &two())[0].rows.len()
        };
        let all = with(|c| (c.general.follow, c.island.dodge, c.island.reserve) = (FollowMode::All, Dodge::Off, false));
        assert_eq!(with(|c| c.general.follow = FollowMode::Primary), all + 1, "the clock on the other screens");
        assert_eq!(with(|c| c.island.dodge = Dodge::Slim), all + 2, "how thick the thin line is");
        assert_eq!(with(|c| c.island.reserve = true), all + 1);
        assert_eq!(cards_of("Sensor screen"), [0..3, 3..4, 4..5, 5..6, 6..7, 7..8]);
        assert_eq!(cards_of("Appearance"), [0..1, 1..6, 6..10, 10..14]);
        let behaviour = cards_of("Behaviour");
        assert_eq!((behaviour.len(), behaviour[0].clone()), (1, 0..5));
        let about: &[std::ops::Range<usize>] = if crate::update::has_feed() { &[0..1, 1..2, 2..3, 3..4, 4..5, 5..6] } else { &[0..1, 1..2, 2..3, 3..4, 4..5] };
        assert_eq!(cards_of("Data & about"), about);
        assert_eq!(cards_of("Extra packages"), [0..1, 1..1 + ALL.len()], "what they are for, then they");
        let tabs = cards_of("Tabs");
        assert_eq!(tabs[0], 0..PANELS.len(), "tabs on and off share the first card");
    }

    fn two() -> [String; 2] {
        ["Main", "Other"].map(String::from)
    }

    fn shown(title: &str, c: &Config, screens: &[String]) -> Vec<(&'static str, &'static str)> {
        let page = told_on(pages(), c, screens).into_iter().find(|p| p.title == title).expect("page");
        page.rows
            .iter()
            .map(|r| match r.control {
                Control::Toggle { key, .. } | Control::Choice { key, .. } | Control::Slider { key, .. } => (key, r.label),
                _ => ("", r.label),
            })
            .collect()
    }

    #[test]
    fn with_two_screens_each_ones_dock_has_its_own_row() {
        let mut c = Config::default();
        let has = |c: &Config, screens: &[String], key: &str| shown("Taskbar", c, screens).iter().any(|(k, _)| *k == key);
        let one = [String::from("Main")];
        for key in ["hide", "apps", "tray", "screens@0"] {
            assert_eq!(has(&c, &one, key), key == "hide", "{key} on one screen");
        }
        assert!(shown("General", &c, &two()).iter().any(|(k, _)| *k == "follow"));
        assert!(!shown("General", &c, &one).iter().any(|(k, _)| *k == "follow" || *k == "every_screen"));
        let rows = shown("Taskbar", &c, &two());
        let at = rows.iter().position(|(k, _)| *k == "screens@0").expect("the main screen's row");
        assert_eq!(rows[at - 1], ("", "When the dock hides"));
        assert_eq!(rows[at..at + 2], [("screens@0", "Main"), ("screens@1", "Other")]);
        assert!(!has(&c, &two(), "hide") && !has(&c, &two(), "screens@2") && has(&c, &two(), "apps"));
        let ways = |c: &Config| {
            SCREENS.set(2);
            [dock_on::<0>(c), dock_on::<1>(c)]
        };
        assert_eq!(ways(&c), ["maximized"; 2]);
        assert_eq!((screen_of("screens@1"), screen_of("hide")), (Some((1, 2)), None));
        let pick = |c: &Config, at: usize, way: &'static str| {
            let text = picked_on(&c.taskbar, at, 2, way).iter().fold(String::new(), |text, (k, v)| set_value(&text, "taskbar", k, v));
            crate::config::parse(&text).expect("it parses")
        };
        for (way, _) in DOCK_WAYS {
            assert_eq!(ways(&pick(&c, 1, way)), ["maximized", *way]);
            assert_eq!(ways(&pick(&c, 0, way)), [*way, "maximized"], "the other one stays as it was");
        }
        assert!(!has(&c, &two(), "under") && !has(&c, &one, "under"));
        assert!(has(&pick(&c, 1, "off"), &two(), "under"));
        c = pick(&c, 0, "off");
        assert!(has(&c, &two(), "under"));
        assert!(has(&c, &one, "under"), "the main screen's holds with the other one away, too");
    }

    #[test]
    fn every_row_is_in_exactly_one_card() {
        for page in pages() {
            let all: Vec<usize> = cards(&page.rows).into_iter().flatten().collect();
            assert_eq!(all, (0..page.rows.len()).collect::<Vec<_>>(), "{}", page.title);
        }
    }

    #[test]
    fn each_page_has_its_own_colour_and_a_subtitle() {
        let all = pages();
        for (i, a) in all.iter().enumerate() {
            assert!(!a.subtitle.is_empty(), "{}", a.title);
            assert_eq!(a.colour.3, 0xFF, "{}", a.title);
            for b in &all[i + 1..] {
                assert_ne!(a.colour, b.colour, "{} and {}", a.title, b.title);
            }
        }
    }

    #[test]
    fn every_language_is_offered_after_following_windows() {
        let all = languages();
        assert_eq!(all.len(), 15);
        assert!(all.iter().any(|&(v, name)| v == "he" && name == "עברית"));
        assert_eq!(all[0], ("system", "Same as Windows"));
        assert!(all.iter().any(|&(v, name)| v == "zh-CN" && name == "简体中文"));
        assert!(all.iter().any(|&(v, name)| v == "zh-TW" && name == "繁體中文"));
        for (v, _) in &all {
            let text = set_value("", "general", "language", &toml_string(v));
            assert_eq!(crate::config::parse(&text).expect("language parses").general.language, *v);
            assert_eq!(chosen_language(v), *v);
        }
        assert_eq!(chosen_language("tlh"), "system");
        assert_eq!(chosen_language("PT-br"), "pt-BR");
    }

    #[test]
    fn slider_snaps_to_its_step() {
        assert_eq!(slider_value(0.0, 0.0, 1000.0, 50.0), 0.0);
        assert_eq!(slider_value(0.26, 0.0, 1000.0, 50.0), 250.0);
        assert_eq!(slider_value(2.0, 4.0, 12.0, 1.0), 12.0);
        assert_eq!(slider_toml(250.0, 50.0), "250");
    }
}
