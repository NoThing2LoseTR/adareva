use std::cell::RefCell;
use std::collections::HashMap;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN};
use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES, ID2D1Factory, ID2D1PathGeometry, ID2D1StrokeStyle,
};
use windows::core::Interface;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::ui::painter::Painter;

const SIDE: f32 = 24.0;
const LINE: f32 = 1.75;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum LineIcon {
    Music,
    Search,
    Calendar,
    Tasks,
    Notes,
    Widgets,
    Picture,
    Folder,
    Apps,
    Screenshot,
    Convert,
    Shelf,
    Pulse,
    Hourglass,
    Clipboard,
    Bell,
    Sliders,
    Gear,
    Chip,
    Speaker,
    SpeakerOff,
    Mic,
    MicOff,
    Sun,
    Wifi,
    Bluetooth,
    Plane,
    Moon,
    BellOff,
    Lock,
    Sleep,
    Person,
    Leaf,
    Captions,
    Hotspot,
    Share,
    Cast,
    Screens,
    Screen,
    Globe,
    Printer,
    Power,
    Refresh,
    Plus,
    Close,
    Area,
    Trash,
    Open,
    Check,
    Left,
    Right,
    Down,
    Up,
    Back,
    Pin,
    Pencil,
    Play,
    Pause,
    Download,
    Film,
    Wrench,
    Shrink,
    Half,
    Join,
    TurnLeft,
    TurnRight,
    NoPlace,
    Cut,
    Chat,
    Mail,
    Crop,
    Phone,
    PlayBox,
    Mirror,
    Balance,
    Gamepad,
    Briefcase,
}

impl LineIcon {
    pub fn of(tab: PanelId) -> LineIcon {
        match tab {
            PanelId::Music => LineIcon::Music,
            PanelId::Search | PanelId::Ai => LineIcon::Search,
            PanelId::Calendar => LineIcon::Calendar,
            PanelId::Todo => LineIcon::Tasks,
            PanelId::Notes => LineIcon::Notes,
            PanelId::Widgets => LineIcon::Widgets,
            PanelId::Wallpapers => LineIcon::Picture,
            PanelId::Tools => LineIcon::Folder,
            PanelId::Shelf => LineIcon::Shelf,
            PanelId::TaskMgr => LineIcon::Pulse,
            PanelId::ScreenTime => LineIcon::Hourglass,
            PanelId::Clipboard => LineIcon::Clipboard,
            PanelId::Notifications => LineIcon::Bell,
            PanelId::Controls => LineIcon::Sliders,
            PanelId::Apps => LineIcon::Apps,
            PanelId::Upkeep => LineIcon::Wrench,
        }
    }

    fn path(self) -> &'static str {
        match self {
            LineIcon::Music => "M9 17.5V5.8l11-2.3v11.8 M9 17.5a2.6 2.6 0 1 1-5.2 0a2.6 2.6 0 1 1 5.2 0 M20 15.3a2.6 2.6 0 1 1-5.2 0a2.6 2.6 0 1 1 5.2 0 M9 9.6l11-2.3",
            LineIcon::Search => "M17 10.5a6.5 6.5 0 1 1-13 0a6.5 6.5 0 1 1 13 0 M15.4 15.4L20.5 20.5",
            LineIcon::Calendar => "M6 5h12a2.5 2.5 0 0 1 2.5 2.5v11A2.5 2.5 0 0 1 18 21H6a2.5 2.5 0 0 1-2.5-2.5v-11A2.5 2.5 0 0 1 6 5z M3.5 10h17 M8 3v4 M16 3v4 M8 14h.01 M12 14h.01 M16 14h.01 M8 17.5h.01 M12 17.5h.01",
            LineIcon::Tasks => "M4 7l1.8 1.8L9.2 5.4 M12.5 7.2h7.5 M4 16l1.8 1.8 3.4-3.4 M12.5 16.2h7.5",
            LineIcon::Notes => "M14 3.5H7.5a2.5 2.5 0 0 0-2.5 2.5v12a2.5 2.5 0 0 0 2.5 2.5h9a2.5 2.5 0 0 0 2.5-2.5V8.5z M14 3.5v5h5 M8.5 12.5h7 M8.5 16h4.5",
            LineIcon::Widgets => "M5.5 4h3a1.5 1.5 0 0 1 1.5 1.5v3A1.5 1.5 0 0 1 8.5 10h-3A1.5 1.5 0 0 1 4 8.5v-3A1.5 1.5 0 0 1 5.5 4z M15.5 4h3A1.5 1.5 0 0 1 20 5.5v3a1.5 1.5 0 0 1-1.5 1.5h-3A1.5 1.5 0 0 1 14 8.5v-3A1.5 1.5 0 0 1 15.5 4z M5.5 14h3a1.5 1.5 0 0 1 1.5 1.5v3A1.5 1.5 0 0 1 8.5 20h-3A1.5 1.5 0 0 1 4 18.5v-3A1.5 1.5 0 0 1 5.5 14z M17 14v6 M14 17h6",
            LineIcon::Picture => "M6 4.5h12a2.5 2.5 0 0 1 2.5 2.5v10a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 17V7A2.5 2.5 0 0 1 6 4.5z M4 16.5l4.6-4.8 4.2 4.3 2.4-2.4 5 4.9 M17 9a1.5 1.5 0 1 1-3 0a1.5 1.5 0 1 1 3 0",
            LineIcon::Folder => "M3.5 7.5a2 2 0 0 1 2-2h3.8l2 2.3h7.2a2 2 0 0 1 2 2v8.7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z M3.5 11h17",
            LineIcon::Apps => "M5 4h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M11 4h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M17 4h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M5 10h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M11 10h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M17 10h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M5 16h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M11 16h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z M17 16h2a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z",
            LineIcon::Screenshot => "M4 8.5V6a2 2 0 0 1 2-2h2.5 M15.5 4H18a2 2 0 0 1 2 2v2.5 M20 15.5V18a2 2 0 0 1-2 2h-2.5 M8.5 20H6a2 2 0 0 1-2-2v-2.5 M15.2 12a3.2 3.2 0 1 1-6.4 0a3.2 3.2 0 1 1 6.4 0",
            LineIcon::Convert => "M4 8.5h14.5 M15 5l3.5 3.5L15 12 M20 15.5H5.5 M9 12l-3.5 3.5L9 19",
            LineIcon::Shelf => "M3.5 13.5h5l1.5 2.5h4l1.5-2.5h5 M6.3 5h11.4a1.5 1.5 0 0 1 1.4 1l1.4 7.5v4.5a2 2 0 0 1-2 2H5.5a2 2 0 0 1-2-2v-4.5L4.9 6a1.5 1.5 0 0 1 1.4-1z",
            LineIcon::Pulse => "M3 12.5h4l2.5-6.5 5 13 2.5-6.5h4",
            LineIcon::Hourglass => "M7 3.5h10 M7 20.5h10 M8.5 3.5v2.2a4 4 0 0 0 1.5 3.1l2 1.7 2-1.7a4 4 0 0 0 1.5-3.1V3.5 M8.5 20.5v-2.2a4 4 0 0 1 1.5-3.1l2-1.7 2 1.7a4 4 0 0 1 1.5 3.1v2.2",
            LineIcon::Clipboard => "M9.5 3.5h5a1 1 0 0 1 1 1v1.5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4.5a1 1 0 0 1 1-1z M15.5 5h1.5a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h1.5 M9 12h6 M9 15.5h4",
            LineIcon::Bell => "M6.5 16.5v-5a5.5 5.5 0 0 1 11 0v5l1.5 2h-14z M10 20.5a2 2 0 0 0 4 0",
            LineIcon::Sliders => "M4 7h8 M18 7h2 M18 7a2.3 2.3 0 1 1-4.6 0a2.3 2.3 0 1 1 4.6 0 M4 17h2 M12 17h8 M10.6 17a2.3 2.3 0 1 1-4.6 0a2.3 2.3 0 1 1 4.6 0",
            LineIcon::Gear => "M14.8 12a2.8 2.8 0 1 1-5.6 0a2.8 2.8 0 1 1 5.6 0 M10.3 3.5h3.4l.6 2.3 1.6.9 2.3-.7 1.7 2.9-1.7 1.7v1.8l1.7 1.7-1.7 2.9-2.3-.7-1.6.9-.6 2.3h-3.4l-.6-2.3-1.6-.9-2.3.7-1.7-2.9 1.7-1.7v-1.8L3.9 8.9l1.7-2.9 2.3.7 1.6-.9z",
            LineIcon::Chip => "M8.5 6.5h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z M10.5 10.5h3v3h-3z M10 3.5v3 M14 3.5v3 M10 17.5v3 M14 17.5v3 M3.5 10h3 M3.5 14h3 M17.5 10h3 M17.5 14h3",
            LineIcon::Speaker => "M4 9.5h3.5L12.5 5v14l-5-4.5H4z M15.8 9.2a4 4 0 0 1 0 5.6 M18.4 6.6a7.6 7.6 0 0 1 0 10.8",
            LineIcon::SpeakerOff => "M4 9.5h3.5L12.5 5v14l-5-4.5H4z M16 9.5l5 5 M21 9.5l-5 5",
            LineIcon::Mic => "M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3z M5.8 11.5a6.2 6.2 0 0 0 12.4 0 M12 17.7v2.8 M9 20.5h6",
            LineIcon::MicOff => "M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3z M5.8 11.5a6.2 6.2 0 0 0 12.4 0 M12 17.7v2.8 M9 20.5h6 M4.5 4l15 16",
            LineIcon::Sun => "M15.8 12a3.8 3.8 0 1 1-7.6 0a3.8 3.8 0 1 1 7.6 0 M12 3v2.2 M12 18.8V21 M3 12h2.2 M18.8 12H21 M5.6 5.6l1.6 1.6 M16.8 16.8l1.6 1.6 M5.6 18.4l1.6-1.6 M16.8 7.2l1.6-1.6",
            LineIcon::Wifi => "M3 9.4a13 13 0 0 1 18 0 M6 12.8a8.6 8.6 0 0 1 12 0 M9 16.1a4.3 4.3 0 0 1 6 0 M12 19.2h.01",
            LineIcon::Bluetooth => "M7 7.8l10 8.4-5 4.3V3.5l5 4.3L7 16.2",
            LineIcon::Plane => "M12 3a1.6 1.6 0 0 1 1.6 1.6v4.6l7 4.3v2.1l-7-2.2v4l2.2 1.7v1.6L12 19.6l-3.8 1.1v-1.6l2.2-1.7v-4l-7 2.2v-2.1l7-4.3V4.6A1.6 1.6 0 0 1 12 3z",
            LineIcon::Moon => "M19.5 14.2A8 8 0 1 1 9.8 4.5a6.4 6.4 0 0 0 9.7 9.7z",
            LineIcon::BellOff => "M6.5 16.5v-5a5.5 5.5 0 0 1 11 0v5l1.5 2h-14z M10 20.5a2 2 0 0 0 4 0 M4 4l16 16",
            LineIcon::Lock => "M7.5 10.5h9a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3 M12 14.5v2",
            LineIcon::Sleep => "M17.6 15.6A7.4 7.4 0 1 1 9.2 5.4a5.9 5.9 0 0 0 8.4 10.2z M14.5 4h5l-5 5.5h5",
            LineIcon::Person => "M13.6 4.6a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0 M5 8.4l5 1.4v4l-2 6.4 M19 8.4l-5 1.4v4l2 6.4 M10 9.8h4 M10.4 14.2h3.2",
            LineIcon::Leaf => "M5 19c0-8 4.5-13 14.5-14 .5 9.5-4 14-10.5 14-1.8 0-3-.5-4-1.5 M5 20.5c1-4 4-7.5 8.5-9.5",
            LineIcon::Captions => "M5.5 5.5h13a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z M7 11.5h4 M14 11.5h3 M7 15h2.5 M12.5 15h4.5",
            LineIcon::Hotspot => "M13.5 13a1.5 1.5 0 1 1-3 0a1.5 1.5 0 1 1 3 0 M8.2 16.8a5.3 5.3 0 1 1 7.6 0 M5.3 19.2a9 9 0 1 1 13.4 0",
            LineIcon::Share => "M8.5 12a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0 M20.5 6a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0 M20.5 18a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0 M8.2 10.9l7.5-3.8 M8.2 13.1l7.5 3.8",
            LineIcon::Cast => "M3.5 9V7.5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H14 M3.5 12.5a6 6 0 0 1 6 6 M3.5 16a2.5 2.5 0 0 1 2.5 2.5",
            LineIcon::Screens => "M9.5 4.5h9a2 2 0 0 1 2 2v5.5a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2V6.5a2 2 0 0 1 2-2z M4.5 9a1 1 0 0 0-1 1v7a2 2 0 0 0 2 2h9.5a1.5 1.5 0 0 0 1.5-1.5",
            LineIcon::Screen => "M5.5 4.5h13a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z M12 16.5V20 M8.5 20h7",
            LineIcon::Globe => "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 1 1 17 0 M3.5 12h17 M12 3.5c-5 5-5 12 0 17 M12 3.5c5 5 5 12 0 17",
            LineIcon::Printer => "M7 9V4h10v5 M7 17H5.5a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H17 M7 14h10v6H7z",
            LineIcon::Power => "M13 3.5L5.5 13.5H12l-1 7 7.5-10H12z",
            LineIcon::Refresh => "M19.5 12a7.5 7.5 0 1 1-2.3-5.4 M19.5 4v4h-4",
            LineIcon::Plus => "M12 5v14 M5 12h14",
            LineIcon::Close => "M7 7l10 10 M17 7L7 17",
            LineIcon::Area => "M7 3v14h14 M3 7h14v14",
            LineIcon::Trash => "M4.5 6.5h15 M9.5 6.5V4.5h5v2 M6.5 6.5l.8 12a2 2 0 0 0 2 1.9h5.4a2 2 0 0 0 2-1.9l.8-12 M10 10.5v6 M14 10.5v6",
            LineIcon::Open => "M13.5 4.5h6v6 M19.5 4.5l-8.5 8.5 M10 5.5H6.5a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V14",
            LineIcon::Check => "M5 12.5l4.5 4.5L19 7.5",
            LineIcon::Left => "M14.5 6l-6 6 6 6",
            LineIcon::Right => "M9.5 6l6 6-6 6",
            LineIcon::Down => "M6 9.5l6 6 6-6",
            LineIcon::Up => "M6 15l6-6 6 6",
            LineIcon::Back => "M20 12H5 M11 6l-6 6 6 6",
            LineIcon::Download => "M12 4v11 M7.5 10.8l4.5 4.5 4.5-4.5 M5 19.5h14",
            LineIcon::Film => "M5.5 5h13a1.5 1.5 0 0 1 1.5 1.5v11a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5v-11A1.5 1.5 0 0 1 5.5 5z M8 5v14 M16 5v14 M4 9.7h4 M4 14.3h4 M16 9.7h4 M16 14.3h4 M8 12h8",
            LineIcon::Pencil => "M4.5 19.5l1-4L15.8 5.2a1.9 1.9 0 0 1 2.7 0l.3.3a1.9 1.9 0 0 1 0 2.7L8.5 18.5z M14 7l3 3",
            LineIcon::Play => "M8 5.5v13l10.5-6.5z",
            LineIcon::Pause => "M9 6v12 M15 6v12",
            LineIcon::Wrench => "M19.9 6.2l-3.4 3.4-2.1-2.1 3.4-3.4a5 5 0 0 0-6.3 6.3L4.7 17.2a1.5 1.5 0 0 0 2.1 2.1L13.6 12.5a5 5 0 0 0 6.3-6.3z",
            LineIcon::Shrink => "M20 4l-6 6 M14 5v5h5 M4 20l6-6 M10 19v-5H5",
            LineIcon::Half => "M6 4.5h12a1.5 1.5 0 0 1 1.5 1.5v12a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 18V6A1.5 1.5 0 0 1 6 4.5z M4.5 12h6a1.5 1.5 0 0 1 1.5 1.5v6",
            LineIcon::Join => "M5.5 5h5a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z M13.5 5h5a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z M9 12h6",
            LineIcon::TurnLeft => "M5 8.5h9a5.5 5.5 0 0 1 0 11h-3 M8.5 5L5 8.5 8.5 12",
            LineIcon::TurnRight => "M19 8.5h-9a5.5 5.5 0 0 0 0 11h3 M15.5 5L19 8.5 15.5 12",
            LineIcon::NoPlace => "M12 20.5c3.8-3.9 6-7.2 6-10.3a6 6 0 0 0-12 0c0 3.1 2.2 6.4 6 10.3z M4 4l16 16",
            LineIcon::Cut => "M9 6.8a2.3 2.3 0 1 1-4.6 0a2.3 2.3 0 1 1 4.6 0 M9 17.2a2.3 2.3 0 1 1-4.6 0a2.3 2.3 0 1 1 4.6 0 M8.6 8.2L20 17 M8.6 15.8L20 7",
            LineIcon::Chat => "M6 5h12a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-5.5L8 20v-3.5H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
            LineIcon::Mail => "M5.5 5.5h13a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z M4.2 7.5L12 13.2 19.8 7.5",
            LineIcon::Crop => "M7.5 3.5v11a2 2 0 0 0 2 2h11 M3.5 7.5h11a2 2 0 0 1 2 2v11",
            LineIcon::Phone => "M8.5 3.5h7a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2z M11 17.6h2",
            LineIcon::PlayBox => "M6 5h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z M10.2 9.2l4.8 2.8-4.8 2.8z",
            LineIcon::Mirror => "M12 3.5v17 M9 7L3.5 17H9z M15 7l5.5 10H15z",
            LineIcon::Balance => "M12 4v16 M8 20h8 M5 7h14 M5 7l-2.5 6.5h5z M19 7l-2.5 6.5h5z",
            LineIcon::Gamepad => "M8 7h8a5 5 0 0 1 4.9 4l.9 4.6a2.4 2.4 0 0 1-4.1 2.1L15.5 15.5h-7L6.3 17.7a2.4 2.4 0 0 1-4.1-2.1L3.1 11A5 5 0 0 1 8 7z M8 9.8v3 M6.5 11.3h3 M15 10.3h.01 M17 12.3h.01",
            LineIcon::Briefcase => "M6 7.5h12a2.5 2.5 0 0 1 2.5 2.5v7a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 17v-7A2.5 2.5 0 0 1 6 7.5z M9 7.5V6a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v1.5 M3.5 12.5h17 M12 11.5v2",
            LineIcon::Pin => "M9 4h6 M10 4v5.5L7 13.5h10l-3-4V4 M12 13.5V20",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Line(Vector2),
    Curve(Vector2, Vector2, Vector2),
}

#[derive(Clone, Debug, PartialEq)]
struct Figure {
    from: Vector2,
    steps: Vec<Step>,
    closed: bool,
}

struct Numbers<'a> {
    s: &'a [u8],
    at: usize,
}

impl Numbers<'_> {
    fn skip(&mut self) {
        while self.s.get(self.at).is_some_and(|c| matches!(c, b' ' | b',' | b'\n')) {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.at)?;
        c.is_ascii_alphabetic().then(|| self.at += 1).map(|_| c)
    }

    fn done(&mut self) -> bool {
        self.skip();
        self.at >= self.s.len()
    }

    fn next(&mut self) -> f32 {
        self.skip();
        let from = self.at;
        let mut dot = false;
        while let Some(&c) = self.s.get(self.at) {
            match c {
                b'-' | b'+' if self.at == from => {}
                b'.' if !dot => dot = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            self.at += 1;
        }
        std::str::from_utf8(&self.s[from..self.at]).ok().and_then(|t| t.parse().ok()).unwrap_or(0.0)
    }
}

fn figures(d: &str) -> Vec<Figure> {
    let mut n = Numbers { s: d.as_bytes(), at: 0 };
    let mut out: Vec<Figure> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut cmd = b'M';
    while !n.done() {
        if let Some(c) = n.command() {
            cmd = c;
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                (x, y) = (ox + n.next(), oy + n.next());
                out.push(Figure { from: Vector2 { x, y }, steps: Vec::new(), closed: false });
                cmd = if rel { b'l' } else { b'L' };
                continue;
            }
            b'Z' => {
                if let Some(f) = out.last_mut() {
                    f.closed = true;
                    (x, y) = (f.from.x, f.from.y);
                }
                continue;
            }
            _ => {}
        }
        let Some(f) = out.last_mut() else { return out };
        match cmd.to_ascii_uppercase() {
            b'L' => {
                (x, y) = (ox + n.next(), oy + n.next());
                f.steps.push(Step::Line(Vector2 { x, y }));
            }
            b'H' => {
                x = ox + n.next();
                f.steps.push(Step::Line(Vector2 { x, y }));
            }
            b'V' => {
                y = oy + n.next();
                f.steps.push(Step::Line(Vector2 { x, y }));
            }
            b'C' => {
                let mut pair = || Vector2 { x: ox + n.next(), y: oy + n.next() };
                let (a, b, to) = (pair(), pair(), pair());
                f.steps.push(Step::Curve(a, b, to));
                (x, y) = (to.x, to.y);
            }
            b'A' => {
                let (rx, ry, turn, large, sweep) = (n.next(), n.next(), n.next(), n.next() != 0.0, n.next() != 0.0);
                let to = Vector2 { x: ox + n.next(), y: oy + n.next() };
                debug_assert!(turn == 0.0 && rx == ry, "the icons only have circles");
                f.steps.extend(arc(Vector2 { x, y }, to, rx, large, sweep));
                (x, y) = (to.x, to.y);
            }
            _ => return out,
        }
    }
    out
}

fn arc(a: Vector2, b: Vector2, r: f32, large: bool, sweep: bool) -> Vec<Step> {
    let (hx, hy) = ((a.x - b.x) / 2.0, (a.y - b.y) / 2.0);
    let half = hx.hypot(hy);
    if half < 1e-5 {
        return Vec::new();
    }
    let r = r.max(half);
    let off = ((r * r - half * half).max(0.0)).sqrt() / half * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = ((a.x + b.x) / 2.0 + off * hy, (a.y + b.y) / 2.0 - off * hx);
    let from = (a.y - cy).atan2(a.x - cx);
    let mut turn = (b.y - cy).atan2(b.x - cx) - from;
    let full = 2.0 * std::f32::consts::PI;
    if sweep && turn <= 0.0 {
        turn += full;
    } else if !sweep && turn >= 0.0 {
        turn -= full;
    }
    let parts = (turn.abs() / std::f32::consts::FRAC_PI_2 - 1e-3).ceil().max(1.0) as usize;
    let step = turn / parts as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    (0..parts)
        .map(|i| {
            let (s, e) = (from + step * i as f32, from + step * (i + 1) as f32);
            let on = |t: f32| Vector2 { x: cx + r * t.cos(), y: cy + r * t.sin() };
            let (p, q) = (on(s), on(e));
            let to = if i + 1 == parts { b } else { q };
            Step::Curve(Vector2 { x: p.x - k * s.sin(), y: p.y + k * s.cos() }, Vector2 { x: q.x + k * e.sin(), y: q.y - k * e.cos() }, to)
        })
        .collect()
}

fn geometry(factory: &ID2D1Factory, icon: LineIcon) -> Option<ID2D1PathGeometry> {
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        for f in figures(icon.path()) {
            sink.BeginFigure(f.from, D2D1_FIGURE_BEGIN_HOLLOW);
            for s in &f.steps {
                match *s {
                    Step::Line(to) => sink.AddLine(to),
                    Step::Curve(a, b, to) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: a, point2: b, point3: to }),
                }
            }
            sink.EndFigure(if f.closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        }
        sink.Close().ok()?;
        Some(geo)
    }
}

type Shapes = HashMap<(usize, LineIcon), ID2D1PathGeometry>;

thread_local! {
    static SHAPES: RefCell<(Shapes, HashMap<usize, ID2D1StrokeStyle>)> = RefCell::default();
}

impl Painter<'_> {
    pub fn line_icon(&mut self, icon: LineIcon, r: RectF, size: f32, c: Rgba) {
        let icon = match icon {
            LineIcon::Left if self.mirrored().is_some() => LineIcon::Right,
            LineIcon::Right if self.mirrored().is_some() => LineIcon::Left,
            other => other,
        };
        let Ok(factory) = (unsafe { self.ctx.GetFactory() }) else { return };
        let of = factory.as_raw() as usize;
        let found = SHAPES.with_borrow_mut(|(shapes, ends)| {
            let geo = match shapes.get(&(of, icon)) {
                Some(g) => g.clone(),
                None => shapes.entry((of, icon)).or_insert(geometry(&factory, icon)?).clone(),
            };
            let round = match ends.get(&of) {
                Some(e) => Some(e.clone()),
                None => {
                    let props = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() };
                    unsafe { factory.CreateStrokeStyle(&props, None) }.ok().inspect(|e| drop(ends.insert(of, e.clone())))
                }
            };
            Some((geo, round))
        });
        let Some((geo, round)) = found else { return };
        let k = size / SIDE;
        self.upright(r, |p, r| {
            let (x, y) = (r.x + (r.w - size) / 2.0, r.y + (r.h - size) / 2.0);
            p.stroke_geometry(&geo, Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y }, LINE, round.as_ref(), c);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [LineIcon; 76] = [
        LineIcon::Shrink, LineIcon::Half, LineIcon::Join, LineIcon::TurnLeft, LineIcon::TurnRight, LineIcon::NoPlace, LineIcon::Cut, LineIcon::Chat, LineIcon::Mail,
        LineIcon::Music, LineIcon::Search, LineIcon::Calendar, LineIcon::Tasks, LineIcon::Notes, LineIcon::Widgets, LineIcon::Picture, LineIcon::Folder,
        LineIcon::Apps, LineIcon::Screenshot, LineIcon::Convert, LineIcon::Shelf, LineIcon::Pulse, LineIcon::Hourglass, LineIcon::Clipboard, LineIcon::Bell,
        LineIcon::Sliders, LineIcon::Gear, LineIcon::Chip, LineIcon::Speaker, LineIcon::SpeakerOff, LineIcon::Mic, LineIcon::MicOff, LineIcon::Sun,
        LineIcon::Wifi, LineIcon::Bluetooth, LineIcon::Plane, LineIcon::Moon, LineIcon::BellOff, LineIcon::Lock, LineIcon::Sleep, LineIcon::Person,
        LineIcon::Leaf, LineIcon::Captions, LineIcon::Hotspot, LineIcon::Share, LineIcon::Cast, LineIcon::Screens, LineIcon::Screen, LineIcon::Globe,
        LineIcon::Printer, LineIcon::Power, LineIcon::Refresh, LineIcon::Plus, LineIcon::Close, LineIcon::Area, LineIcon::Trash, LineIcon::Open,
        LineIcon::Check, LineIcon::Left, LineIcon::Right, LineIcon::Down, LineIcon::Up, LineIcon::Back, LineIcon::Pin, LineIcon::Pencil, LineIcon::Play, LineIcon::Pause, LineIcon::Download, LineIcon::Film,
        LineIcon::Crop, LineIcon::Phone, LineIcon::PlayBox, LineIcon::Mirror, LineIcon::Balance, LineIcon::Gamepad, LineIcon::Briefcase,
    ];

    fn ends(f: &Figure) -> impl Iterator<Item = Vector2> + '_ {
        std::iter::once(f.from).chain(f.steps.iter().map(|s| match *s {
            Step::Line(to) | Step::Curve(_, _, to) => to,
        }))
    }

    #[test]
    fn every_icon_reads_whole_and_stays_in_its_square() {
        for icon in ALL {
            let all = figures(icon.path());
            assert_eq!(all.len(), icon.path().matches(['M']).count(), "{icon:?}");
            for f in &all {
                assert!(!f.steps.is_empty(), "{icon:?}");
                for p in ends(f) {
                    assert!((1.5..=22.5).contains(&p.x) && (1.5..=22.5).contains(&p.y), "{icon:?}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn numbers_may_run_together_as_svg_writes_them() {
        let f = figures("M9 17.5V5.8l11-2.3v.01z");
        assert_eq!(f.len(), 1);
        assert!(f[0].closed);
        for (step, (x, y)) in f[0].steps.iter().zip([(9.0, 5.8), (20.0, 3.5)]) {
            assert!(matches!(step, Step::Line(to) if (to.x - x).abs() < 1e-3 && (to.y - y).abs() < 1e-3), "{step:?}");
        }
    }

    #[test]
    fn two_halves_make_a_circle_round_its_centre() {
        let f = figures("M12 10a2 2 0 1 1-4 0a2 2 0 1 1 4 0");
        let last = ends(&f[0]).last().unwrap();
        assert!((last.x - 12.0).abs() < 1e-3 && (last.y - 10.0).abs() < 1e-3);
        for p in ends(&f[0]) {
            assert!(((p.x - 10.0).hypot(p.y - 10.0) - 2.0).abs() < 1e-3, "{p:?}");
        }
        assert_eq!(f[0].steps.len(), 4, "a quarter each");
        let quarter = |sweep: &str| match figures(&format!("M12 10a2 2 0 0 {sweep} -2 {}2", if sweep == "0" { "-" } else { "" }))[0].steps[0] {
            Step::Curve(a, ..) => a,
            _ => unreachable!(),
        };
        assert!(quarter("0").y < 10.0 && quarter("1").y > 10.0);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_line_icons() {
        crate::ui::painter::shot::take("line-icons", 660, 260, |p| {
            let c = p.theme.text;
            for (i, icon) in ALL.into_iter().enumerate() {
                let r = RectF { x: 10.0 + (i % 14) as f32 * 46.0, y: 12.0 + (i / 14) as f32 * 58.0, w: 44.0, h: 44.0 };
                p.line_icon(icon, r, 32.0, c);
            }
        });
    }
}
