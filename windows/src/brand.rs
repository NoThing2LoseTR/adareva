pub const FEED: Option<&str> = Some("https://raw.githubusercontent.com/NoThing2LoseTR/adareva/main/guncelleme.json");
pub const PAGE: &str = "https://github.com/NoThing2LoseTR/adareva";
pub const KITS: &str = "https://github.com/NoThing2LoseTR/adareva/raw/indir/parcalar/";
pub const ALL_ON: bool = false;
pub const TAKES_OVER: bool = false;

pub mod before {
    use windows::core::{PCWSTR, w};

    pub const NAME: &str = "Nova";
    pub const EXE: &str = "nova.exe";
    pub const FILES: [&str; 3] = [EXE, "nova.new", "nova.old"];
    pub const MARK: &[u8] = b"packageName=\"Nova.";
    pub const SHORTCUT: &str = "Nova.lnk";
    pub const APPS_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Nova");
    pub const CLASS: PCWSTR = w!("NovaOverlay");
    pub const RUN: PCWSTR = w!("Nova");
    pub const SCREEN_SAVER: &str = "Nova.scr";
    pub const PACKAGE: &str = "Nova.Personal";
    pub const PUBLISHER: &str = "CN=Nova Personal";
    pub const SUBJECT: PCWSTR = w!("Nova Personal");
    pub const HEADER: &str = "# Nova";
    pub const TEMP: &[&str] = &["nova-setup", "nova-uninstall"];
    pub const THEME: Option<&str> = Some("nova");
    pub const BACKUP: Option<&str> = Some("nova");
    pub const HISTORY: Option<&str> = Some("nova-gecmis.jsonl");
    pub const DEFAULTS: &[(&str, &str, &str)] = &[
        ("clipboard", "capture_private", "true"),
        ("screenshots", "key", "\"printscreen\""),
        ("sensors", "enabled", "true"),
        ("sensors", "wifi", "true"),
        ("saver", "enabled", "true"),
        ("saver", "lock_screen", "true"),
    ];
}
