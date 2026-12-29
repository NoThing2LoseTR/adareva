use std::collections::HashSet;
use std::fs::DirEntry;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::kind::{Kind, of_windows};
use super::scan::{Worth, changed, lock};
use crate::drives;
use crate::media::home;

const GAMES: [&str; 11] = ["steamapps", "heroic", "epic games", "ea games", "origin games", "xboxgames", "gog games", "ubisoft game launcher", "riot games", "battle.net", "rockstar games"];
const CACHES: [&str; 16] = [
    "cache", "caches", "cache2", "cache_data", "code cache", "gpucache", "shadercache", "grshadercache", "graphitedawncache", "dawncache", "dawngraphitecache", "dawnwebgpucache", "glcache", "crashdumps",
    "crash reports", "cacheddata",
];
const CLOUDS: [&str; 7] = ["onedrive", "dropbox", "nextcloud", "owncloud", "mega", "megasync", "google drive"];
const SYSTEM: [&str; 32] = [
    "bin", "boot", "dev", "efi", "etc", "lib", "lib32", "lib64", "lost+found", "proc", "root", "run", "sbin", "swap", "sys", "tmp", "var", "windows", "windows.old", "system volume information", "recovery",
    "perflogs", "documents and settings", "$windows.~bt", "$windows.~ws", "$winreagent", "$sysreset", "msocache", "config.msi", "programdata", "limine", "loader",
];
const PACKAGES: [&str; 5] = ["usr", "opt", "nix", "snap", "windowsapps"];
const DESKTOP: [&str; 12] = ["kdedefaults", "plasma-workspace", "plasma", "plasmashell", "systemd", "kwalletd", "keyrings", "kactivitymanagerd", "kscreen", "kwin", "kded6", "dbus-1"];
const SNAPSHOTS: [&str; 2] = [".snapshots", "timeshift-btrfs"];

const PERSONS: [(&str, &str, Kind); 8] = [
    ("XDG_DESKTOP_DIR", "Desktop", Kind::Own),
    ("XDG_DOCUMENTS_DIR", "Documents", Kind::Document),
    ("XDG_DOWNLOAD_DIR", "Downloads", Kind::Download),
    ("XDG_MUSIC_DIR", "Music", Kind::Video),
    ("XDG_PICTURES_DIR", "Pictures", Kind::Picture),
    ("XDG_VIDEOS_DIR", "Videos", Kind::Video),
    ("XDG_TEMPLATES_DIR", "Templates", Kind::Own),
    ("XDG_PUBLICSHARE_DIR", "Public", Kind::Own),
];

fn persons() -> &'static [(String, Kind)] {
    static ALL: OnceLock<Vec<(String, Kind)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let own = |(key, plain, kind): &(&str, &str, Kind)| {
            let at = crate::api::user_dir(key, plain);
            (at.parent() == Some(home().as_path())).then(|| Some((at.file_name()?.to_string_lossy().into_owned(), *kind))).flatten()
        };
        PERSONS.iter().filter_map(own).chain(PERSONS.iter().map(|(_, plain, kind)| (plain.to_string(), *kind))).collect()
    })
}

fn beside(disk: &str) -> bool {
    ["/run/media/", "/mnt", "/media"].iter().any(|p| disk.starts_with(p))
}

fn whole<'a>(way: &[&'a str]) -> Vec<&'a str> {
    let Some((disk, rest)) = way.split_first() else { return Vec::new() };
    let top = if beside(disk) { "" } else { disk };
    top.split('/').filter(|p| !p.is_empty()).chain(rest.iter().copied()).collect()
}

fn of_person<'a, 'b>(at: &'b [&'a str]) -> Option<&'b [&'a str]> {
    static OWN: OnceLock<Vec<String>> = OnceLock::new();
    let own = OWN.get_or_init(|| home().to_string_lossy().split('/').filter(|p| !p.is_empty()).map(str::to_string).collect());
    match at {
        ["home", _, rest @ ..] => Some(rest),
        _ if !own.is_empty() && at.len() >= own.len() && at.iter().zip(own).all(|(a, o)| a == o) => Some(&at[own.len()..]),
        _ => None,
    }
}

pub fn of_dir(way: &[&str], up: Kind, name: &str) -> (Kind, bool) {
    if way.is_empty() {
        return (if name == "/home" { Kind::Own } else { Kind::Whole }, true);
    }
    let mut at = whole(way);
    at.push(name);
    let low = name.to_lowercase();
    if name.starts_with(".Trash") || low == "$recycle.bin" {
        return (Kind::Bin, true);
    }
    if let [_] = at[..] {
        match low.as_str() {
            "home" | "users" => return (Kind::Own, true),
            "mnt" | "media" | "srv" => return (Kind::Other, true),
            "program files" | "program files (x86)" => return (Kind::Program, true),
            n if PACKAGES.contains(&n) => return (Kind::Package, true),
            n if SYSTEM.contains(&n) => return (Kind::System, true),
            _ => {}
        }
    }
    if let ["var", "lib", "flatpak"] = at[..] {
        return (Kind::Package, true);
    }
    if up != Kind::System
        && let Some(known) = of_windows(&at)
    {
        return known;
    }
    match of_person(&at) {
        Some([]) => return (Kind::Own, true),
        Some([".cache"]) => return (Kind::Cache, true),
        Some([".var", "app", _, "cache"]) => return (Kind::Cache, false),
        Some([".local", "share", "Trash"]) => return (Kind::Bin, true),
        Some([".local", "share", "flatpak"]) => return (Kind::Package, true),
        Some([".config" | ".local" | ".var"] | [".local", "share" | "state"] | [".var", "app"]) => return (Kind::Data, true),
        Some([".config", n] | [".local", "share" | "state", n]) if DESKTOP.contains(n) => return (Kind::System, true),
        Some([one]) => {
            if one.starts_with('.') {
                return (Kind::Data, false);
            }
            if let Some((_, kind)) = persons().iter().find(|(n, _)| n == one) {
                return (*kind, true);
            }
            if CLOUDS.iter().any(|c| low == *c || low.starts_with(&format!("{c} - "))) {
                return (Kind::Cloud, true);
            }
        }
        _ => {}
    }
    if matches!(at[..], [users, _] if users.eq_ignore_ascii_case("users")) {
        return (Kind::Own, true);
    }
    if GAMES.contains(&low.as_str()) && matches!(up, Kind::Whole | Kind::Program | Kind::Other | Kind::Own | Kind::Data) {
        return (Kind::Game, false);
    }
    let kind = match up {
        Kind::Data if CACHES.contains(&low.as_str()) => Kind::Cache,
        Kind::Whole => Kind::Other,
        k => k,
    };
    (kind, false)
}

pub fn job(way: &[&str]) -> Option<&'static str> {
    let at = whole(way);
    match of_person(&at) {
        Some([".local", "share", "Trash", ..]) => return Some("cop"),
        Some([".cache", "paru" | "yay", ..]) => return Some("aur"),
        Some([".cache", "thumbnails", ..]) => return Some("kucuk"),
        _ => {}
    }
    match at[..] {
        [bin, ..] if bin.starts_with(".Trash") => Some("cop"),
        ["var", "cache", "pacman", ..] => Some("paket"),
        ["var", "log", "journal", ..] | ["var", "lib", "systemd", "coredump", ..] => Some("gunluk"),
        _ => None,
    }
}

struct Mount {
    root: PathBuf,
    at: PathBuf,
    from: String,
}

fn mount(line: &str) -> Option<Mount> {
    let (head, tail) = line.split_once(" - ")?;
    let head: Vec<&str> = head.split_whitespace().collect();
    let (from, at, _) = drives::parse_mount(&format!("{} {} x", tail.split_whitespace().nth(1)?, head.get(4)?))?;
    let (_, root, _) = drives::parse_mount(&format!("x {} x", head.get(3)?))?;
    Some(Mount { root: root.into(), at: at.into(), from })
}

fn elsewhere(mounts: &str, disks: &[PathBuf]) -> HashSet<PathBuf> {
    let all: Vec<Mount> = mounts.lines().filter_map(mount).collect();
    let seen_at = |at: &Path| all.iter().rfind(|m| m.at == at);
    let mut walked: Vec<(&str, &Path)> = disks.iter().filter_map(|d| seen_at(d)).map(|m| (m.from.as_str(), m.root.as_path())).collect();
    let mut out: HashSet<PathBuf> = disks.iter().cloned().collect();
    for m in &all {
        if disks.contains(&m.at) {
            continue;
        }
        let of = disks.iter().filter(|d| m.at.starts_with(d)).max_by_key(|d| d.as_os_str().len()).and_then(|d| seen_at(d));
        let own = of.is_some_and(|d| d.from == m.from) && !walked.iter().any(|(from, root)| *from == m.from && (m.root.starts_with(root) || root.starts_with(&m.root)));
        if own {
            walked.push((&m.from, &m.root));
        } else {
            out.insert(m.at.clone());
        }
    }
    out
}

pub struct Seen {
    elsewhere: HashSet<PathBuf>,
    twice: Mutex<HashSet<(u64, u64)>>,
}

impl Seen {
    pub fn new(disks: &[(PathBuf, String)]) -> Seen {
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        Seen { elsewhere: elsewhere(&mounts, &disks.iter().map(|(at, _)| at.clone()).collect::<Vec<_>>()), twice: Mutex::default() }
    }

    pub fn worth(&self, entry: &DirEntry) -> Worth {
        let Ok(kind) = entry.file_type() else { return Worth::Nothing };
        if kind.is_dir() {
            let skip = SNAPSHOTS.iter().any(|s| entry.file_name() == *s) || self.elsewhere.contains(&entry.path());
            return if skip { Worth::Nothing } else { Worth::Dir };
        }
        if !kind.is_file() {
            return Worth::Nothing;
        }
        let Ok(meta) = entry.metadata() else { return Worth::Nothing };
        if meta.nlink() > 1 && !lock(&self.twice).insert((meta.dev(), meta.ino())) {
            return Worth::File(0, 0);
        }
        Worth::File(meta.blocks() * 512, changed(&meta))
    }
}

unsafe extern "C" {
    fn setpriority(which: i32, who: u32, nice: i32) -> i32;
    fn syscall(number: i64, ...) -> i64;
}
#[cfg(target_arch = "x86_64")]
const IOPRIO_SET: i64 = 251;
#[cfg(not(target_arch = "x86_64"))]
const IOPRIO_SET: i64 = 30;
const IDLE: i32 = 3 << 13;

pub fn quietly() {
    unsafe {
        setpriority(0, 0, 15);
        syscall(IOPRIO_SET, 1i32, 0i32, IDLE);
    }
}

pub fn disks() -> Vec<(PathBuf, String)> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    drives::list(&mounts).into_iter().map(|(_, at, _)| (PathBuf::from(&at), at)).collect()
}

pub fn path(way: &[&str]) -> String {
    way.iter().collect::<PathBuf>().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::super::tree::{ALL, Tree};
    use super::*;

    fn kind(disk: &str, path: &str) -> (Kind, bool) {
        let mut t = Tree::new();
        let last = std::iter::once(disk).chain(path.split('/').filter(|p| !p.is_empty())).fold(ALL, |up, name| t.dir(up, name));
        let d = t.a_dir(last).unwrap();
        (d.kind, d.fixed)
    }

    const OTHER: &str = "/run/media/ada/Depo";

    #[test]
    fn what_the_system_needs_is_never_deleted_here_and_all_else_may_be() {
        for (disk, path) in [
            ("/", ""), ("/", "usr/lib/modules"), ("/", "etc"), ("/", "var/lib/docker"), ("/", "var/lib/flatpak/app"), ("/", "opt/editor"), ("/", "home"), ("/", "home/ada"), ("/", "home/ada/Videos"), ("/", "home/ada/.config"),
            ("/", "home/ada/.config/kdedefaults"), ("/", "home/ada/.local/share"), ("/", "home/ada/.local/share/kwalletd"), ("/", "home/ada/.local/share/flatpak/app"), ("/", "home/ada/.var/app"), ("/", "home/ada/.cache"),
            ("/", "home/ada/.local/share/Trash/files"), ("/", "home/ada/OneDrive"), ("/home", ""), ("/home", "ada"), ("/home", "ada/Downloads"), (OTHER, ""), (OTHER, "Windows/System32"), (OTHER, "ProgramData/Editor"),
            (OTHER, "Program Files"), (OTHER, "Program Files/WindowsApps/x"), (OTHER, "Program Files/Windows Defender"), (OTHER, "Users/ada/AppData/Local"), (OTHER, "Users/ada/AppData/Roaming/Microsoft/Protect"), (OTHER, ".Trash-1000/files"),
            (OTHER, "$RECYCLE.BIN"), (OTHER, "usr/bin"),
        ] {
            let (kind, fixed) = kind(disk, path);
            assert!(fixed || !kind.free(), "{disk} {path}: {kind:?}");
        }
        for (disk, path) in [
            ("/", "home/ada/Videos/2024"), ("/", "home/ada/Projects"), ("/", "home/ada/.cache/zen"), ("/", "home/ada/.config/app/GPUCache"), ("/", "home/ada/.var/app/org.x/cache/x"), ("/home", "ada/Downloads/iso"), (OTHER, "Backups"),
            (OTHER, "Users/ada/Videos/old"), ("/mnt/depo", "Films"),
            ("/", "home/ada/.local/share/Steam/steamapps/common/Game"), ("/", "home/ada/Games/Heroic/Game"), (OTHER, "SteamLibrary/steamapps"), ("/", "home/ada/.var/app/org.x"), ("/home", "ada/.mozilla"), ("/", "home/ada/.config/editor"),
            (OTHER, "Program Files/App"), (OTHER, "Users/ada/AppData/Local/Mail"),
        ] {
            let (kind, fixed) = kind(disk, path);
            assert!(!fixed && kind.free(), "{disk} {path}: {kind:?}");
        }
    }

    #[test]
    fn a_home_on_its_own_disk_is_the_same_home() {
        for (whole, own) in [("home/ada/.cache/x", "ada/.cache/x"), ("home/ada/Pictures/a", "ada/Pictures/a"), ("home/ada/.local/share/flatpak", "ada/.local/share/flatpak"), ("home/ada/.var/app/org.x/cache", "ada/.var/app/org.x/cache")] {
            assert_eq!(kind("/", whole), kind("/home", own), "{whole}");
        }
        assert_eq!((kind("/", "home/ada/Downloads/x").0, kind("/", "home/ada/Music/x").0), (Kind::Download, Kind::Video));
        assert_eq!(kind(OTHER, "Downloads"), (Kind::Other, false));
    }

    #[test]
    fn the_places_the_maintenance_clears_itself_are_left_to_it() {
        let of = |disk: &str, path: &str| job(&std::iter::once(disk).chain(path.split('/')).collect::<Vec<_>>());
        for (disk, path, id) in [("/", "home/ada/.local/share/Trash/files", "cop"), (OTHER, ".Trash-1000", "cop"), ("/home", "ada/.cache/paru/clone/x", "aur"), ("/", "var/cache/pacman/pkg", "paket"), ("/", "var/log/journal", "gunluk"), ("/", "home/ada/.cache/thumbnails", "kucuk")] {
            assert_eq!(of(disk, path), Some(id), "{path}");
            assert!(crate::bakim::job_of(id).is_some(), "{id}");
        }
        assert_eq!((of("/", "home/ada/.cache/zen"), of("/", "var/log"), of(OTHER, "var2")), (None, None, None));
    }

    const MOUNTS: &str = "22 1 0:25 /@ / rw shared:1 - btrfs /dev/nvme0n1p2 rw,subvol=/@
23 22 0:21 / /proc rw shared:2 - proc proc rw
24 22 0:25 /@home /home rw shared:3 - btrfs /dev/nvme0n1p2 rw,subvol=/@home
25 22 0:25 /@log /var/log rw shared:4 - btrfs /dev/nvme0n1p2 rw,subvol=/@log
26 22 0:25 / /mnt/hepsi rw shared:5 - btrfs /dev/nvme0n1p2 rw
27 22 259:1 / /boot rw shared:6 - vfat /dev/nvme0n1p1 rw
28 24 0:60 / /home/ada/Sunucu rw shared:7 - nfs4 sunucu:/a rw
29 24 0:25 /@home/ada/Filmler /home/ada/Masa\\040filmleri rw - btrfs /dev/nvme0n1p2 rw
30 22 8:1 / /run/media/ada/Depo rw shared:8 - ntfs3 /dev/sda1 rw
31 30 8:1 /ic /run/media/ada/Depo/bir rw shared:9 - ntfs3 /dev/sda1 rw";

    #[test]
    fn a_walk_stays_on_its_disk_and_counts_nothing_twice() {
        let not = elsewhere(MOUNTS, &["/".into(), OTHER.into()]);
        let mut not: Vec<&str> = not.iter().map(|p| p.to_str().unwrap()).collect();
        not.sort();
        assert_eq!(not, ["/", "/boot", "/home/ada/Masa filmleri", "/home/ada/Sunucu", "/mnt/hepsi", "/proc", OTHER, "/run/media/ada/Depo/bir"]);
        assert!(elsewhere("", &["/tmp/x".into()]).contains(Path::new("/tmp/x")));
    }

    #[test]
    fn a_file_with_two_names_counts_once_and_snapshots_never() {
        use std::sync::atomic::AtomicBool;
        let root = std::env::temp_dir().join(format!("adareva-place-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".snapshots/1")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        for f in ["a.bin", ".snapshots/1/a.bin"] {
            std::fs::write(root.join(f), vec![7u8; 3 << 20]).unwrap();
        }
        std::fs::hard_link(root.join("a.bin"), root.join("b/a.bin")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("b/geri")).unwrap();
        std::fs::File::create(root.join("boş.img")).unwrap().set_len(1 << 40).unwrap();
        let tree = Mutex::new(Tree::new());
        super::super::scan::run(&tree, &AtomicBool::new(false), vec![(root.clone(), "/x".into())], || std::time::Duration::ZERO);
        let t = lock(&tree);
        assert_eq!((t.a_dir(ALL).unwrap().size >> 20, t.count, t.closed), (3, 3, 0));
        drop(t);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "measures"]
    fn measures_a_walk() {
        use std::sync::atomic::AtomicBool;
        let held = || std::fs::read_to_string("/proc/self/status").unwrap().lines().find_map(|l| l.strip_prefix("RssAnon:").map(|v| v.trim().trim_end_matches(" kB").parse::<u64>().unwrap())).unwrap() / 1024;
        let at = std::env::var("DISK").unwrap_or("/".into());
        let (before, begun) = (held(), std::time::Instant::now());
        let tree = Mutex::new(Tree::new());
        super::super::scan::run(&tree, &AtomicBool::new(false), vec![(at.clone().into(), at)], || std::time::Duration::ZERO);
        let (took, t) = (begun.elapsed(), lock(&tree));
        println!("{} files, {} folders closed, {} MB in {took:?}, {} MB held", t.count, t.closed, t.a_dir(ALL).unwrap().size >> 20, held() - before);
        let begun = std::time::Instant::now();
        let (files, _) = t.largest(ALL, 20_000);
        println!("{} rows in {:?}", files.len(), begun.elapsed());
        let begun = std::time::Instant::now();
        let parts = t.parts(&[t.find(&[std::env::var("DISK").unwrap_or("/".into())]).unwrap()], 300).remove(0);
        println!("{} boxes in {:?}", super::super::map::tiles(&t, &parts, [0.0, 0.0, 600.0, 500.0]).len(), begun.elapsed());
        for f in files.iter().take(8) {
            println!("{:>6} MB {:?} {}", t.a_file(*f).unwrap().size >> 20, t.kind_of(*f), t.file_name(*f));
        }
    }

    #[test]
    fn a_way_becomes_a_path() {
        assert_eq!((path(&["/"]), path(&["/", "home", "a b"]), path(&["/home", "ada"])), ("/".into(), "/home/a b".into(), "/home/ada".into()));
    }
}
