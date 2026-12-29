#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Whole,
    Own,
    Video,
    Picture,
    Download,
    Document,
    Cloud,
    Cache,
    Data,
    Program,
    Package,
    Game,
    System,
    Bin,
    Other,
}

impl Kind {
    pub fn free(self) -> bool {
        !matches!(self, Kind::Whole | Kind::System | Kind::Package | Kind::Bin)
    }

    pub fn code(self) -> &'static str {
        match self {
            Kind::Whole => "whole",
            Kind::Own => "own",
            Kind::Video => "video",
            Kind::Picture => "picture",
            Kind::Download => "download",
            Kind::Document => "document",
            Kind::Cloud => "cloud",
            Kind::Cache => "cache",
            Kind::Data => "data",
            Kind::Program => "program",
            Kind::Package => "package",
            Kind::Game => "game",
            Kind::System => "system",
            Kind::Bin => "bin",
            Kind::Other => "other",
        }
    }

    pub fn of_code(code: &str) -> Option<Kind> {
        EVERY.into_iter().find(|k| k.code() == code)
    }

    pub fn colour(self) -> [u8; 3] {
        match self {
            Kind::Whole | Kind::System | Kind::Bin => [0x4B, 0x55, 0x63],
            Kind::Game => [0x1F, 0x6F, 0xA8],
            Kind::Video => [0x7C, 0x4D, 0xB8],
            Kind::Download => [0xA8, 0x56, 0x0F],
            Kind::Program | Kind::Package => [0x0F, 0x76, 0x6E],
            Kind::Picture => [0x9D, 0x3A, 0x6B],
            Kind::Document => [0x6F, 0x61, 0x10],
            Kind::Cache => [0x2F, 0x75, 0x46],
            Kind::Own | Kind::Cloud | Kind::Data | Kind::Other => [0x5B, 0x5B, 0x66],
        }
    }
}

const EVERY: [Kind; 15] = [
    Kind::Whole, Kind::Own, Kind::Video, Kind::Picture, Kind::Download, Kind::Document, Kind::Cloud, Kind::Cache, Kind::Data, Kind::Program, Kind::Package, Kind::Game, Kind::System, Kind::Bin, Kind::Other,
];

const WINDOWS_PROGRAMS: [&str; 17] = [
    "windows defender", "windows defender advanced threat protection", "windows security", "windows nt", "windows mail", "windows media player", "windows multimedia platform", "windows photo viewer", "windows portable devices",
    "windows sidebar", "windowspowershell", "internet explorer", "modifiablewindowsapps", "uninstall information", "microsoft update health tools", "rempl", "reference assemblies",
];
const WINDOWS_DATA: [&str; 7] = ["microsoft", "packages", "usoprivate", "usoshared", "softwaredistribution", "ssh", "regid.1991-06.com.microsoft"];
const WINDOWS_OF_PERSON: [&str; 15] = [
    "windows", "windowsapps", "credentials", "crypto", "protect", "vault", "systemcertificates", "internet explorer", "tokenbroker", "identitycache", "identitycrl", "input", "inputpersonalization", "cryptneturlcache",
    "windows defender",
];
const WINDOWS_PACKAGES: [&str; 14] = [
    "microsoft.windows", "microsoftwindows.", "windows.", "microsoft.aad.", "microsoft.accountscontrol", "microsoft.lockapp", "microsoft.creddialoghost", "microsoft.bioenrollment", "microsoft.ui.", "microsoft.vclibs", "microsoft.net.",
    "microsoft.desktopappinstaller", "microsoft.asynctextservice", "microsoft.win32webviewhost",
];

pub fn of_windows(at: &[&str]) -> Option<(Kind, bool)> {
    let shared = ["program files", "program files (x86)", "programdata", "users"].iter().any(|t| at.first().is_some_and(|a| a.eq_ignore_ascii_case(t)));
    if !shared || !(2..=6).contains(&at.len()) {
        return None;
    }
    let at: Vec<String> = at.iter().map(|a| a.to_lowercase()).collect();
    let at: Vec<&str> = at.iter().map(String::as_str).collect();
    Some(match at[..] {
        ["program files" | "program files (x86)", ref rest @ ..] => match rest[..] {
            ["windowsapps"] => (Kind::Package, true),
            ["common files" | "microsoft"] => (Kind::Program, true),
            ["common files", "microsoft shared" | "system" | "services"] => (Kind::System, true),
            ["microsoft", n] if n.starts_with("edge") => (Kind::System, true),
            [n] if WINDOWS_PROGRAMS.contains(&n) => (Kind::System, true),
            _ => return None,
        },
        ["programdata", n] if WINDOWS_DATA.contains(&n) => (Kind::System, true),
        ["users", "default" | "default user" | "all users"] => (Kind::System, true),
        ["users", _, "appdata"] | ["users", _, "appdata", _] => (Kind::Data, true),
        ["users", _, "appdata", "local", "temp"] => (Kind::Cache, true),
        ["users", _, "appdata", "local", "programs"] => (Kind::Program, true),
        ["users", _, "appdata", _, "microsoft" | "packages"] => (Kind::Data, true),
        ["users", _, "appdata", _, "microsoft", n] if WINDOWS_OF_PERSON.contains(&n) => (Kind::System, true),
        ["users", _, "appdata", _, "packages", n] if WINDOWS_PACKAGES.iter().any(|p| n.starts_with(p)) => (Kind::System, true),
        _ => return None,
    })
}

pub fn of_file(dir: Kind, name: &str) -> Kind {
    if !matches!(dir, Kind::Own | Kind::Other | Kind::Download | Kind::Whole) {
        return dir;
    }
    if dir == Kind::Own && name.to_ascii_lowercase().starts_with("ntuser.") {
        return Kind::System;
    }
    let end = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    match end.as_str() {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" | "flv" | "mp3" | "flac" | "wav" | "m4a" | "ogg" | "opus" => Kind::Video,
        "jpg" | "jpeg" | "png" | "heic" | "webp" | "gif" | "tif" | "tiff" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" => Kind::Picture,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "epub" => Kind::Document,
        "zip" | "7z" | "rar" | "gz" | "xz" | "zst" | "tar" | "iso" | "exe" | "msi" | "msix" | "deb" | "rpm" | "appimage" => Kind::Download,
        "sys" if dir == Kind::Whole => Kind::System,
        _ if dir == Kind::Whole && ["swapfile", "swap.img", "bootmgr", "bootnxt"].iter().any(|n| name.eq_ignore_ascii_case(n)) => Kind::System,
        _ if dir == Kind::Whole => Kind::Other,
        _ => dir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_words_can_be_read_on_every_colour() {
        for k in EVERY {
            let l = k.colour().map(|c| f64::from(c) / 255.0).map(|c| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
            let l = 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2];
            assert!(1.05 / (l + 0.05) >= 4.5, "{k:?}");
            assert_eq!(Kind::of_code(k.code()), Some(k));
        }
    }

    #[test]
    fn a_film_is_a_film_but_a_games_is_the_games() {
        assert_eq!(of_file(Kind::Other, "Tatil.MOV"), Kind::Video);
        assert_eq!(of_file(Kind::Download, "kurulum.iso"), Kind::Download);
        assert_eq!(of_file(Kind::Game, "intro.mp4"), Kind::Game);
        assert_eq!(of_file(Kind::Data, "yedek.zip"), Kind::Data);
        assert_eq!((of_file(Kind::Whole, "pagefile.sys"), of_file(Kind::Whole, "swapfile"), of_file(Kind::Whole, "notlar")), (Kind::System, Kind::System, Kind::Other));
        assert!(!of_file(Kind::Whole, "hiberfil.sys").free() && !of_file(Kind::Whole, "bootmgr").free() && of_file(Kind::Own, "x").free());
        assert_eq!((of_file(Kind::Own, "NTUSER.DAT"), of_file(Kind::Cloud, "a.mp4")), (Kind::System, Kind::Cloud));
    }
}
