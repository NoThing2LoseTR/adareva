use std::collections::HashSet;
use std::ffi::CString;
use std::path::Path;

use serde_json::{Value, json};

use crate::t;

#[repr(C)]
#[derive(Default)]
struct StatVfs {
    f_bsize: u64,
    f_frsize: u64,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    f_files: u64,
    f_ffree: u64,
    f_favail: u64,
    f_fsid: u64,
    f_flag: u64,
    f_namemax: u64,
    f_spare: [i32; 6],
}

unsafe extern "C" {
    fn statvfs(path: *const std::ffi::c_char, buf: *mut StatVfs) -> i32;
}

pub fn space(path: &Path) -> Option<(u64, u64)> {
    room(path).map(|(s, unit)| (s.f_blocks * unit, s.f_bavail * unit))
}

pub fn used(path: &Path) -> Option<u64> {
    room(path).map(|(s, unit)| s.f_blocks.saturating_sub(s.f_bfree) * unit)
}

fn room(path: &Path) -> Option<(StatVfs, u64)> {
    let c = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut s = StatVfs::default();
    if unsafe { statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let unit = if s.f_frsize > 0 { s.f_frsize } else { s.f_bsize };
    Some((s, unit))
}

pub fn parse_mount(line: &str) -> Option<(String, String, String)> {
    let mut parts = line.split_whitespace();
    let unescape = |s: &str| -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && i + 4 <= b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
                out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
                i += 4;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    Some((unescape(parts.next()?), unescape(parts.next()?), parts.next()?.to_string()))
}

const DISK_KINDS: [&str; 10] = ["btrfs", "ext4", "ext3", "xfs", "f2fs", "ntfs3", "ntfs", "fuseblk", "exfat", "vfat"];

pub fn name_for(at: &str, kind: &str) -> String {
    match at {
        "/" => "CachyOS".into(),
        "/home" => t!("Ev klasörü").into(),
        _ => {
            let base = Path::new(at).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| at.to_string());
            if kind == "vfat" { format!("{base} (EFI)") } else { base }
        }
    }
}

pub fn list(mounts: &str) -> Vec<(String, String, String)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (dev, at, kind) in mounts.lines().filter_map(parse_mount) {
        if !dev.starts_with("/dev/") || !DISK_KINDS.contains(&kind.as_str()) || dev.starts_with("/dev/loop") {
            continue;
        }
        if matches!(at.as_str(), "/boot" | "/efi" | "/boot/efi") || at.starts_with("/var/") || at.starts_with("/snap") {
            continue;
        }
        if !seen.insert(dev.clone()) {
            continue;
        }
        out.push((dev, at, kind));
    }
    out.sort_by_key(|(_, at, _)| (at != "/", at != "/home", at.clone()));
    out
}

pub fn list_json() -> Value {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let all: Vec<Value> = list(&mounts)
        .into_iter()
        .filter_map(|(dev, at, kind)| {
            let (total, free) = space(Path::new(&at))?;
            (total > 0).then(|| json!({"ad": name_for(&at, &kind), "yol": at, "aygit": dev, "toplam": total, "bos": free}))
        })
        .collect();
    json!({"diskler": all})
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTS: &str = "/dev/sda2 / btrfs rw,subvol=/@ 0 0
proc /proc proc rw 0 0
/dev/sda2 /home btrfs rw,subvol=/@home 0 0
/dev/sda2 /var/cache btrfs rw,subvol=/@cache 0 0
/dev/sdc1 /boot vfat rw 0 0
/dev/sdb2 /run/media/ada/Depo\\040Disk ntfs3 rw 0 0
/dev/loop3 /snap/x squashfs ro 0 0
/dev/nvme0n1p2 /run/media/ada/Oyunlar ntfs3 rw 0 0
tmpfs /tmp tmpfs rw 0 0";

    #[test]
    fn each_disk_is_listed_once_with_the_system_first() {
        let l = list(MOUNTS);
        let at: Vec<&str> = l.iter().map(|(_, a, _)| a.as_str()).collect();
        assert_eq!(at, ["/", "/run/media/ada/Depo Disk", "/run/media/ada/Oyunlar"]);
        assert_eq!(name_for("/", "btrfs"), "CachyOS");
        assert_eq!(name_for("/run/media/ada/Depo Disk", "ntfs3"), "Depo Disk");
    }

    #[test]
    fn the_root_has_room() {
        let (total, free) = space(Path::new("/")).unwrap();
        assert!(total > 0 && free <= total);
        assert!(space(Path::new("/yok/boyle/bir/yer")).is_none());
    }
}
