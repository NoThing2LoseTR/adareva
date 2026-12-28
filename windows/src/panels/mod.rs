use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use crate::config::{Config, Rgba};
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

pub mod stack;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum PanelId {
    Music,
    Ai,
    Calendar,
    Todo,
    Notes,
    Widgets,
    Wallpapers,
    Search,
    Tools,
    Shelf,
    TaskMgr,
    ScreenTime,
    Clipboard,
    Notifications,
    Controls,
    Apps,
    Upkeep,
}

impl PanelId {
    pub fn config_name(self) -> &'static str {
        match self {
            PanelId::Music => "music",
            PanelId::Ai => "ai",
            PanelId::Calendar => "calendar",
            PanelId::Todo => "todo",
            PanelId::Notes => "notes",
            PanelId::Widgets => "widgets",
            PanelId::Wallpapers => "wallpapers",
            PanelId::Search => "search",
            PanelId::Tools => "tools",
            PanelId::Shelf => "shelf",
            PanelId::TaskMgr => "taskmgr",
            PanelId::ScreenTime => "screentime",
            PanelId::Clipboard => "clipboard",
            PanelId::Notifications => "notifications",
            PanelId::Controls => "controls",
            PanelId::Apps => "apps",
            PanelId::Upkeep => "upkeep",
        }
    }

    pub fn from_config_name(s: &str) -> Option<PanelId> {
        match s.to_ascii_lowercase().as_str() {
            "music" => Some(PanelId::Music),
            "calendar" => Some(PanelId::Calendar),
            "notes" => Some(PanelId::Notes),
            "widgets" => Some(PanelId::Widgets),
            "wallpapers" => Some(PanelId::Wallpapers),
            "search" => Some(PanelId::Search),
            "tools" => Some(PanelId::Tools),
            "taskmgr" => Some(PanelId::TaskMgr),
            "screentime" => Some(PanelId::ScreenTime),
            "clipboard" => Some(PanelId::Clipboard),
            "notifications" => Some(PanelId::Notifications),
            "controls" => Some(PanelId::Controls),
            "apps" => Some(PanelId::Apps),
            "upkeep" => Some(PanelId::Upkeep),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            PanelId::Music => k!("Music"),
            PanelId::Ai => k!("AI"),
            PanelId::Calendar => k!("Calendar"),
            PanelId::Todo => k!("Todo"),
            PanelId::Notes => k!("Notes & tasks"),
            PanelId::Widgets => k!("Widgets"),
            PanelId::Wallpapers => k!("Wallpapers"),
            PanelId::Search => k!("Search & AI"),
            PanelId::Tools => k!("Files"),
            PanelId::Shelf => k!("File shelf"),
            PanelId::TaskMgr => k!("Task Manager"),
            PanelId::ScreenTime => k!("Screen time"),
            PanelId::Clipboard => k!("Clipboard"),
            PanelId::Notifications => k!("Notifications"),
            PanelId::Controls => k!("Quick Controls"),
            PanelId::Apps => k!("Apps"),
            PanelId::Upkeep => k!("Maintenance"),
        }
    }

    pub fn colour(self) -> Rgba {
        match self {
            PanelId::Music => Rgba(0xFE, 0x78, 0xA0, 0xFF),
            PanelId::Search | PanelId::Ai => Rgba(0x5A, 0xAD, 0xFE, 0xFF),
            PanelId::Calendar => Rgba(0xFE, 0x5E, 0x51, 0xFF),
            PanelId::Notes | PanelId::Todo => Rgba(0xFC, 0xD4, 0x2F, 0xFF),
            PanelId::Widgets => Rgba(0x0F, 0xD4, 0xBB, 0xFF),
            PanelId::Wallpapers => Rgba(0xB6, 0x88, 0xFF, 0xFF),
            PanelId::Tools | PanelId::Shelf => Rgba(0xFE, 0x98, 0x23, 0xFF),
            PanelId::Apps => Rgba(0x5A, 0xDA, 0x5F, 0xFF),
            PanelId::TaskMgr => Rgba(0x46, 0xE1, 0xFC, 0xFF),
            PanelId::ScreenTime => Rgba(0x85, 0x93, 0xFF, 0xFF),
            PanelId::Clipboard => Rgba(0xC3, 0xCF, 0xE2, 0xFF),
            PanelId::Notifications => Rgba(0xEC, 0xC1, 0x94, 0xFF),
            PanelId::Controls => Rgba(0xF2, 0x7F, 0xEA, 0xFF),
            PanelId::Upkeep => Rgba(0xBF, 0xE3, 0x36, 0xFF),
        }
    }

    pub fn colour_on(self, theme: &crate::config::Theme) -> Rgba {
        let c = self.colour();
        let deeper = |v: u8| (f32::from(v) * 0.6) as u8;
        if theme.is_light() { Rgba(deeper(c.0), deeper(c.1), deeper(c.2), c.3) } else { c }
    }

    pub fn glyph(self) -> char {
        match self {
            PanelId::Music => '\u{E8D6}',
            PanelId::Ai => '\u{E99A}',
            PanelId::Calendar => '\u{E787}',
            PanelId::Todo => '\u{E73A}',
            PanelId::Notes => '\u{E70B}',
            PanelId::Widgets => '\u{ECA5}',
            PanelId::Wallpapers => '\u{E91B}',
            PanelId::Search => '\u{E721}',
            PanelId::Tools => '\u{E8B7}',
            PanelId::Shelf => '\u{E7B8}',
            PanelId::TaskMgr => '\u{E9D9}',
            PanelId::ScreenTime => '\u{E823}',
            PanelId::Clipboard => '\u{E77F}',
            PanelId::Notifications => '\u{EA8F}',
            PanelId::Controls => '\u{E9E9}',
            PanelId::Apps => '\u{E71D}',
            PanelId::Upkeep => '\u{E90F}',
        }
    }
}

pub fn panel_order(names: &[String]) -> Vec<PanelId> {
    let mut out = Vec::new();
    for id in names.iter().filter_map(|n| PanelId::from_config_name(n)) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn reordered(names: &[String], shown: &[PanelId]) -> Vec<String> {
    let mut next = shown.iter().map(|id| id.config_name().to_string());
    let mut out = Vec::new();
    for name in names {
        match PanelId::from_config_name(name) {
            Some(id) if shown.contains(&id) => out.extend(next.next()),
            _ => out.push(name.clone()),
        }
    }
    out.extend(next);
    out
}

pub struct Ctx<'a> {
    pub cfg: &'a Config,
    pub tx: &'a EventSender,
    pub hwnd: HWND,
    pub dev: &'a RenderDevice,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StripIndicator {
    pub glyph: char,
    pub color: Rgba,
    pub badge: Option<String>,
}

pub trait Panel {
    fn id(&self) -> PanelId;
    fn on_open(&mut self, ctx: &mut Ctx);
    fn on_close(&mut self, ctx: &mut Ctx);
    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>);
    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool;
    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool;
    fn strip_indicator(&self) -> Option<StripIndicator> {
        None
    }
    fn news(&self) -> Option<crate::ui::tabs::TabNews> {
        self.strip_indicator().map(Into::into)
    }
    fn tick_ms(&self) -> Option<u32> {
        None
    }
    fn on_char(&mut self, _c: char, _ctx: &mut Ctx) -> bool {
        false
    }
    fn on_key(&mut self, _key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        false
    }
    fn on_press(&mut self, _x: f32, _y: f32, _ctx: &mut Ctx) -> bool {
        false
    }
    fn on_press_move(&mut self, _x: f32, _y: f32) {}
    fn on_right_click(&mut self, _x: f32, _y: f32, _ctx: &mut Ctx) -> Option<crate::ui::textbox::Clicked> {
        None
    }
    fn field(&mut self) -> Option<&mut crate::ui::field::Field> {
        None
    }
    fn on_press_end(&mut self, _let_go: bool, _ctx: &mut Ctx) -> bool {
        false
    }
    fn on_hover(&mut self, _x: f32, _y: f32) {}
    fn holds_open(&self) -> bool {
        false
    }
    fn smooth_wheel(&self) -> bool {
        false
    }
    fn set_scroll(&mut self, _offset: f32) {}
    fn glide_request(&mut self) -> Option<crate::ui::glide::Request> {
        None
    }
    fn on_wheel(&mut self, _delta: i32) -> bool {
        false
    }
    fn on_visibility(&mut self, _visible: bool) {}
    fn take_popups(&mut self) -> Vec<crate::popups::PopupKind> {
        Vec::new()
    }
    fn countdown(&self) -> Option<String> {
        None
    }
    fn live(&self) -> Option<Live> {
        None
    }
    fn open_extra(&self) -> f32 {
        0.0
    }
    fn holds(&self, id: PanelId) -> bool {
        self.id() == id
    }
    fn part_height(&self) -> Option<f32> {
        None
    }
    fn let_go_keys(&mut self) {}
    fn takes_over(&self) -> bool {
        false
    }
    fn takes_extra(&self) -> f32 {
        0.0
    }
}

pub struct Live {
    pub art: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
    pub color: crate::config::Rgba,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub lyric: Option<String>,
    pub next_lyric_ms: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_order_keeps_config_order_drops_unknown_and_dupes() {
        let names = ["clipboard", "bogus", "music", "clipboard"].map(String::from);
        assert_eq!(panel_order(&names), [PanelId::Clipboard, PanelId::Music]);
    }

    #[test]
    fn neighbouring_tabs_have_colours_of_their_own() {
        let order = panel_order(&crate::config::PANELS.map(String::from));
        let far = |a: Rgba, b: Rgba| [(a.0, b.0), (a.1, b.1), (a.2, b.2)].iter().map(|(x, y)| i32::from(*x).abs_diff(i32::from(*y))).sum::<u32>();
        for (i, a) in order.iter().enumerate() {
            for b in &order[i + 1..] {
                assert!(far(a.colour(), b.colour()) >= 60, "{a:?} and {b:?}");
            }
        }
        for w in order.windows(2) {
            assert!(far(w[0].colour(), w[1].colour()) > 120, "{:?} beside {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn reordering_leaves_tabs_not_shown_in_place() {
        let names = ["music", "controls", "notes"].map(String::from);
        assert_eq!(reordered(&names, &[PanelId::Notes, PanelId::Music]), ["notes", "controls", "music"]);
    }

    #[test]
    fn the_parts_of_a_tab_are_no_tabs_of_their_own() {
        for part in ["ai", "todo", "shelf"] {
            assert_eq!(PanelId::from_config_name(part), None, "{part}");
        }
        assert_eq!(PanelId::from_config_name("apps"), Some(PanelId::Apps));
    }

    #[test]
    fn config_names_round_trip() {
        let names = crate::config::Config::default().panels;
        let order = panel_order(&names);
        assert_eq!(order.len(), names.len());
        assert_eq!(order.iter().map(|id| id.config_name()).collect::<Vec<_>>(), names);
        assert_eq!(PanelId::from_config_name("MUSIC"), Some(PanelId::Music));
    }
}