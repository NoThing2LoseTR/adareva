use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_EVENT: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 2;
pub const FIRST_STEPS: isize = 1;
pub const WM_APP_TRAY: u32 = WM_APP + 3;
pub const WM_APP_ANIM_DONE: u32 = WM_APP + 4;
pub const WM_APP_FOREGROUND: u32 = WM_APP + 5;
pub const WM_APP_TASKS: u32 = WM_APP + 7;

pub const WM_APP_NUMBER: u32 = WM_APP + 8;

pub const WM_APP_PREVIEW: u32 = WM_APP + 9;

pub const WM_APP_PICKER: u32 = WM_APP + 10;

pub const WM_APP_QUIT: u32 = WM_APP + 11;
pub const WM_APP_APPBAR: u32 = WM_APP + 12;
pub const WM_APP_PINS: u32 = WM_APP + 13;
pub const WM_APP_NET: u32 = WM_APP + 14;
pub const WM_APP_FRAME: u32 = WM_APP + 15;
pub const WM_APP_GPU_LOST: u32 = WM_APP + 16;
pub const WM_APP_BIN: u32 = WM_APP + 17;
pub const WM_APP_BIN_FULL: u32 = WM_APP + 18;

#[derive(Debug)]
pub enum AppEvent {
    ConfigChanged,
    TryIsland(Box<crate::config::IslandCfg>, bool),
    WorkArea,
    ShowRequested,
    ConfigError(crate::config::ConfigError),
    Volume { level: f32, muted: bool, popup: bool },
    MicMuted(bool),
    CapsLock(bool),
    Brightness(u8),
    BluetoothConnected { name: String, battery: Option<u8> },
    BluetoothDisconnected { name: String },
    WifiChanged { name: String, connected: bool },
    AudioDeviceChanged,
    Media(Option<crate::music::MediaSnapshot>),
    Lyrics { key: (String, String), lines: Vec<crate::music::lyrics::LyricLine> },
    Weather { place: String, answer: Result<crate::widgets::weather::Report, crate::widgets::weather::Trouble> },
    Places { asked: String, names: Vec<String> },
    TimerEnded(u64),
    ReminderDue,
    CalendarsChanged,
    EventSoon { what: String, at: i64 },
    Wallpaper(crate::wallpaper::News),
    Video(crate::wallpaper::video::News),
    WallpaperColours,
    DailyWallpaper,
    TaskSample(crate::taskmgr::sampler::SystemSample),
    Past(crate::taskmgr::past::watch::Told),
    ScreenTime(crate::screentime::News),
    ClipboardChanged,
    Notifications(Vec<crate::notifications::store::NotifItem>),
    NotificationAccess(bool),
    AppIcon { aumid: String, size: (u32, u32), pixels: Vec<u8> },
    Controls(crate::controls::service::ControlsState),
    Update(crate::update::Status),
    QuietUpdate,
    FileUpdate,
    UpdateFailed,
    Run(crate::window::tray::TrayCommand),
    OpenControls,
    OpenTab(crate::panels::PanelId),
    Search(crate::search::News),
    Preview(crate::preview::News),
    Tool(crate::tools::News),
    Apps(crate::apps::News),
    Upkeep(crate::upkeep::News),
    SensorsQuiet,
    Heat { card: bool, most: u32, red: u32 },
    SensorsCode(Option<String>, String),
    Shelf(crate::shelf::News),
    Screenshot { whole: bool },
    CloseIsland,
    Identity(crate::setup::identity::Outcome),
    TrayChanged,
}

#[derive(Clone)]
pub struct EventSender {
    tx: Sender<AppEvent>,
    hwnd: isize,
}

impl EventSender {
    pub fn new(hwnd: HWND) -> (EventSender, Receiver<AppEvent>) {
        let (tx, rx) = channel();
        (EventSender { tx, hwnd: hwnd.0 as isize }, rx)
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    pub fn send(&self, e: AppEvent) {
        if self.tx.send(e).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd()), WM_APP_EVENT, WPARAM(0), LPARAM(0));
            }
        }
    }
}
