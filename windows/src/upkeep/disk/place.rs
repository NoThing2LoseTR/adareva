use std::fs::{DirEntry, Metadata};
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_SPARSE_FILE, GetCompressedFileSizeW,
};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::core::HSTRING;

use super::kind::{Kind, of_windows};
use super::scan::{Worth, changed};
use super::tree::SMALL;

const GAMES: [&str; 11] = ["steamapps", "epic games", "ea games", "origin games", "xboxgames", "gog games", "gog galaxy", "ubisoft game launcher", "riot games", "battle.net", "rockstar games"];
const CACHES: [&str; 18] = [
    "cache", "caches", "cache2", "cache_data", "code cache", "gpucache", "shadercache", "grshadercache", "graphitedawncache", "dawncache", "dawngraphitecache", "dawnwebgpucache", "dxcache", "dxccache",
    "glcache", "d3dscache", "crashdumps", "inetcache",
];
const PERSONS: [(&str, Kind); 11] = [
    ("desktop", Kind::Own), ("documents", Kind::Document), ("downloads", Kind::Download), ("music", Kind::Video), ("pictures", Kind::Picture), ("videos", Kind::Video), ("contacts", Kind::Own),
    ("favorites", Kind::Own), ("links", Kind::Own), ("saved games", Kind::Data), ("searches", Kind::Own),
];

pub fn of_dir(way: &[&str], up: Kind, name: &str) -> (Kind, bool) {
    let name = name.to_lowercase();
    let is = |n: usize, s: &str| way.get(n).is_some_and(|w| w.eq_ignore_ascii_case(s));
    let users = is(1, "users");
    match way.len() {
        0 => return (Kind::Whole, true),
        1 => match name.as_str() {
            "windows" | "windows.old" | "system volume information" | "recovery" | "boot" | "efi" | "perflogs" | "documents and settings" | "$windows.~bt" | "$windows.~ws" | "$winreagent" | "$sysreset" | "msocache" | "config.msi" => return (Kind::System, true),
            "$recycle.bin" => return (Kind::Bin, true),
            "program files" | "program files (x86)" => return (Kind::Program, true),
            "windowsapps" => return (Kind::Package, true),
            "programdata" | "wpsystem" => return (Kind::Data, true),
            "users" => return (Kind::Own, true),
            _ => {}
        },
        _ if up == Kind::System => return (Kind::System, false),
        _ => {}
    }
    let at: Vec<&str> = way.iter().skip(1).copied().chain([name.as_str()]).collect();
    if let Some(known) = of_windows(&at) {
        return known;
    }
    match way.len() {
        2 if users => return (Kind::Own, true),
        3 if users => {
            if name.starts_with('.') || name == "ntuser" {
                return (Kind::Data, false);
            }
            if let Some((_, kind)) = PERSONS.iter().find(|(n, _)| *n == name) {
                return (*kind, true);
            }
            if name == "onedrive" || name.starts_with("onedrive - ") {
                return (Kind::Cloud, true);
            }
        }
        _ => {}
    }
    if GAMES.contains(&name.as_str()) && matches!(up, Kind::Whole | Kind::Program | Kind::Other | Kind::Own) {
        return (Kind::Game, false);
    }
    let kind = match up {
        Kind::Data if CACHES.contains(&name.as_str()) => Kind::Cache,
        Kind::Whole => Kind::Other,
        k => k,
    };
    (kind, false)
}

pub fn job(way: &[&str]) -> Option<&'static str> {
    let way: Vec<String> = way.iter().skip(1).map(|w| w.to_lowercase()).collect();
    let way: Vec<&str> = way.iter().map(String::as_str).collect();
    match way[..] {
        ["$recycle.bin", ..] => Some("cop"),
        ["windows.old", ..] => Some("windows-old"),
        ["windows", "temp", ..] | ["users", _, "appdata", "local", "temp", ..] => Some("gecici"),
        ["windows", "softwaredistribution", ..] => Some("update-onbellek"),
        _ => None,
    }
}

pub struct Seen;

impl Seen {
    pub fn new(_disks: &[(PathBuf, String)]) -> Seen {
        Seen
    }

    pub fn worth(&self, entry: &DirEntry) -> Worth {
        entry.metadata().map_or(Worth::Nothing, |meta| worth(entry, &meta))
    }
}

fn worth(entry: &DirEntry, meta: &Metadata) -> Worth {
    let has = |flag: windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES| meta.file_attributes() & flag.0 != 0;
    if meta.file_type().is_symlink() {
        return Worth::Nothing;
    }
    if meta.is_dir() {
        return if has(FILE_ATTRIBUTE_RECALL_ON_OPEN) { Worth::Nothing } else { Worth::Dir };
    }
    if has(FILE_ATTRIBUTE_OFFLINE) || has(FILE_ATTRIBUTE_RECALL_ON_OPEN) || has(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) {
        return Worth::File(0, 0);
    }
    if meta.len() >= SMALL && (has(FILE_ATTRIBUTE_SPARSE_FILE) || has(FILE_ATTRIBUTE_COMPRESSED)) {
        let mut high = 0u32;
        let low = unsafe { GetCompressedFileSizeW(&HSTRING::from(entry.path().as_path()), Some(&mut high)) };
        let real = u64::from(high) << 32 | u64::from(low);
        return Worth::File(if low == u32::MAX { meta.len() } else { real.min(meta.len()) }, changed(meta));
    }
    Worth::File(meta.len(), changed(meta))
}

pub fn quietly() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

pub fn disks() -> Vec<(PathBuf, String)> {
    crate::widgets::drives::read().into_iter().map(|d| (PathBuf::from(format!(r"\\?\{}:\", d.letter)), format!("{}:", d.letter))).collect()
}

pub fn path(way: &[&str]) -> String {
    match way {
        [] => String::new(),
        [disk] => format!(r"{disk}\"),
        _ => way.join(r"\"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upkeep::disk::tree::{ALL, Tree};

    fn kind(path: &str) -> (Kind, bool) {
        let mut t = Tree::new();
        let last = path.split('\\').fold(ALL, |up, name| t.dir(up, name));
        let d = t.a_dir(last).unwrap();
        (d.kind, d.fixed)
    }

    #[test]
    fn what_windows_needs_is_never_deleted_here_and_all_else_may_be() {
        for path in [
            "C:", r"C:\Windows", r"C:\Windows\System32\drivers", r"C:\Program Files", r"C:\ProgramData", r"C:\Users", r"C:\Users\ada", r"C:\Users\ada\Videos", r"C:\Users\ada\AppData", r"C:\Users\ada\AppData\Local",
            r"C:\Users\ada\AppData\Local\Temp", r"C:\$Recycle.Bin\S-1", r"C:\Users\ada\OneDrive", r"C:\Windows.old\Users\ada\Videos", r"C:\Windows.old\Program Files\Editor",
            r"C:\Program Files\Windows Defender", r"C:\Program Files\WindowsApps\Player_1", r"D:\WindowsApps\Game_1", r"C:\Program Files\Common Files", r"C:\Program Files\Common Files\Microsoft Shared\Ink",
            r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application", r"C:\ProgramData\Microsoft\Windows Defender", r"C:\Users\Default\AppData\Local", r"C:\Users\Default\Desktop",
            r"C:\Users\ada\AppData\Local\Microsoft", r"C:\Users\ada\AppData\Local\Microsoft\Windows\Explorer", r"C:\Users\ada\AppData\Local\Microsoft\Windows\INetCache", r"C:\Users\ada\AppData\Roaming\Microsoft\Protect\S-1",
            r"C:\Users\ada\AppData\Roaming\Microsoft\Credentials", r"C:\Users\ada\AppData\Local\Packages", r"C:\Users\ada\AppData\Local\Packages\Microsoft.Windows.Search_x\LocalState", r"C:\Users\ada\AppData\Local\Programs",
        ] {
            let (kind, fixed) = kind(path);
            assert!(fixed || !kind.free(), "{path}: {kind:?}");
        }
        for path in [
            r"D:\Backups", r"D:\Films\Old", r"C:\Users\ada\Videos\Recordings", r"C:\Users\ada\Downloads\Archives", r"C:\Users\ada\Desktop\Work", r"C:\Users\ada\AppData\Local\Browser\User Data\Default\Cache",
            r"C:\Users\ada\AppData\Local\Browser\Default\Code Cache\js", r"C:\Users\ada\AppData\Local\CrashDumps", r"C:\Users\ada\Projects", r"C:\Tools",
            r"D:\SteamLibrary\steamapps\common\Game", r"C:\Program Files (x86)\Steam\steamapps\common", r"D:\XboxGames\Game", r"C:\Program Files (x86)\Editor", r"C:\Program Files\Common Files\Editor", r"C:\ProgramData\Editor",
            r"C:\Users\ada\AppData\Local\Mail\Store", r"C:\Users\ada\AppData\Local\Microsoft\Outlook", r"C:\Users\ada\AppData\Local\Packages\Linux_x\LocalState", r"C:\Users\ada\AppData\Local\Programs\Editor", r"C:\Users\ada\.gradle",
        ] {
            let (kind, fixed) = kind(path);
            assert!(!fixed && kind.free(), "{path}: {kind:?}");
        }
    }

    #[test]
    fn a_folder_has_the_kind_of_what_it_is_in() {
        assert_eq!(kind(r"C:\Users\ada\Videos\2024\Yaz").0, Kind::Video);
        assert_eq!(kind(r"D:\SteamLibrary\steamapps\common\Game\Cache").0, Kind::Game);
        assert_eq!(kind(r"C:\Users\ada\AppData\Local\Player\ShaderCache").0, Kind::Cache);
        assert_eq!(kind(r"C:\Windows\Temp").0, Kind::System);
        assert_eq!(kind(r"D:\Users2\appdata"), (Kind::Other, false));
        assert_eq!(kind(r"D:\Cache"), (Kind::Other, false));
    }

    #[test]
    fn a_library_goes_as_a_whole_but_not_what_holds_windows_own() {
        let mut t = Tree::new();
        let disk = t.dir(ALL, "D:");
        let library = t.dir(disk, "Library");
        let games = t.dir(library, "steamapps");
        assert!(t.whole_may_go(library) && t.whole_may_go(games) && !t.whole_may_go(disk) && !t.whole_may_go(ALL));
        let programs = t.dir(disk, "Program Files");
        let editor = t.dir(programs, "Editor");
        let common = t.dir(programs, "Common Files");
        t.dir(common, "Microsoft Shared");
        assert!(t.whole_may_go(editor) && !t.whole_may_go(common) && !t.whole_may_go(programs));
    }

    #[test]
    fn the_places_the_maintenance_clears_itself_are_left_to_it() {
        for id in ["cop", "windows-old", "gecici", "update-onbellek"] {
            assert!(crate::upkeep::job_of(id).is_some(), "{id}");
        }
        let of = |path: &str| job(&path.split('\\').collect::<Vec<_>>());
        assert_eq!((of(r"C:\Users\a\AppData\Local\Temp\x"), of(r"C:\$Recycle.Bin"), of(r"C:\Users\a\Temp"), of("C:")), (Some("gecici"), Some("cop"), None, None));
    }

    #[test]
    fn a_way_becomes_a_path_windows_knows() {
        assert_eq!((path(&["C:"]), path(&["C:", "Users", "a b"])), (r"C:\".into(), r"C:\Users\a b".into()));
        assert!(disks().iter().all(|(at, name)| at.to_string_lossy() == format!(r"\\?\{name}\") && name.len() == 2));
    }
}
