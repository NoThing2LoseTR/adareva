use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use crate::t;

#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: *const std::ffi::c_char,
}

unsafe extern "C" {
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}

pub fn now_local() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 1, mon: 0, year: 70, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    let ok = unsafe { !localtime_r(&secs, &mut tm).is_null() };
    if !ok {
        return "1970-01-01T00:00:00".into();
    }
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec)
}

pub fn encode(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn trash_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| crate::media::home().join(".local/share")).join("Trash")
}

fn trash_on(top: &Path, uid: u32) -> PathBuf {
    let shared = top.join(".Trash");
    let safe = std::fs::symlink_metadata(&shared).is_ok_and(|m| m.is_dir() && m.mode() & 0o1000 != 0);
    if safe { shared.join(uid.to_string()) } else { top.join(format!(".Trash-{uid}")) }
}

fn own(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.uid() == crate::anahtar::uid())
}

pub fn all() -> Vec<PathBuf> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let others = crate::drives::list(&mounts).into_iter().map(|(_, at, _)| trash_on(Path::new(&at), crate::anahtar::uid())).filter(|d| own(d) && own(&d.join("files")) && own(&d.join("info")));
    std::iter::once(trash_dir()).chain(others).collect()
}

fn disk_of(path: &Path) -> Option<u64> {
    path.ancestors().find_map(|p| std::fs::symlink_metadata(p).ok()).map(|m| m.dev())
}

pub fn put(path: &Path) -> Result<PathBuf, String> {
    let (home, on) = (trash_dir(), path.parent().and_then(disk_of));
    if on == disk_of(&home) {
        return put_in(path, &home, path);
    }
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let top = mounts.lines().filter_map(crate::drives::parse_mount).map(|(_, at, _)| PathBuf::from(at)).filter(|at| path.starts_with(at)).max_by_key(|at| at.as_os_str().len()).unwrap_or_else(|| "/".into());
    let dir = trash_on(&top, crate::anahtar::uid());
    if !dir.exists() {
        std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| t!("Bu diskte çöp kutusu açılamadı: {}", e))?;
    }
    for d in [dir.clone(), dir.join("files"), dir.join("info")] {
        if d.symlink_metadata().is_ok() && !own(&d) {
            return Err(t!("Bu diskteki çöp kutusu kullanılamıyor").into());
        }
    }
    put_in(path, &dir, path.strip_prefix(&top).unwrap_or(path))
}

fn put_in(path: &Path, dir: &Path, shown: &Path) -> Result<PathBuf, String> {
    let (files, info) = (dir.join("files"), dir.join("info"));
    std::fs::create_dir_all(&files).and_then(|_| std::fs::create_dir_all(&info)).map_err(|e| t!("Çöp klasörü: {}", e))?;
    let name = path.file_name().ok_or(t!("dosya adı yok"))?.to_string_lossy().into_owned();
    let (stem, ending) = match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.clone(), String::new()),
    };
    for n in 1..1000 {
        let candidate = if n == 1 { name.clone() } else { format!("{stem} ({n}){ending}") };
        let info_file = info.join(format!("{candidate}.trashinfo"));
        let target = files.join(&candidate);
        if target.exists() {
            continue;
        }
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&info_file) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(t!("Çöp: {}", e)),
        };
        let text = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encode(shown), now_local());
        if let Err(e) = f.write_all(text.as_bytes()) {
            let _ = std::fs::remove_file(&info_file);
            return Err(t!("Çöp: {}", e));
        }
        return match std::fs::rename(path, &target) {
            Ok(()) => Ok(target),
            Err(e) => {
                let _ = std::fs::remove_file(&info_file);
                Err(t!("Çöpe taşınamadı: {}", e))
            }
        };
    }
    Err(t!("Çöpte bu adla çok dosya var").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_written_as_the_trash_spec_wants() {
        assert_eq!(encode(Path::new("/home/b/Videolar/Deniz Kenarı.mp4")), "/home/b/Videolar/Deniz%20Kenar%C4%B1.mp4");
    }

    #[test]
    fn another_disk_has_a_trash_of_its_own() {
        let top = std::env::temp_dir().join(format!("adareva-trash-on-{}", std::process::id()));
        std::fs::create_dir_all(top.join(".Trash")).unwrap();
        assert_eq!(trash_on(&top, 1000), top.join(".Trash-1000"), "anybody could look into the shared one");
        std::fs::set_permissions(top.join(".Trash"), std::os::unix::fs::PermissionsExt::from_mode(0o1777)).unwrap();
        assert_eq!(trash_on(&top, 1000), top.join(".Trash/1000"));
        std::fs::remove_dir_all(&top).unwrap();
        let shm = Path::new("/dev/shm");
        let f = shm.join(format!("adareva çöp {}", std::process::id()));
        if std::fs::write(&f, b"x").is_err() || disk_of(shm) == disk_of(&trash_dir()) {
            return;
        }
        let went = put(&f).unwrap();
        assert!(!f.exists() && went.starts_with(trash_on(shm, crate::anahtar::uid())), "{went:?}");
        let info = went.parent().unwrap().with_file_name("info").join(format!("{}.trashinfo", went.file_name().unwrap().to_string_lossy()));
        assert!(std::fs::read_to_string(&info).unwrap().contains("\nPath=adareva%20"), "from the top of its disk");
        std::fs::remove_file(went).unwrap();
        std::fs::remove_file(info).unwrap();
    }

    #[test]
    fn a_file_goes_to_the_trash_with_its_info_and_a_free_name() {
        let root = std::env::temp_dir().join(format!("adareva-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("v")).unwrap();
        for _ in 0..2 {
            let f = root.join("v/a b.mp4");
            std::fs::write(&f, b"film").unwrap();
            put_in(&f, &root.join("Trash"), &f).unwrap();
            assert!(!f.exists());
        }
        assert!(root.join("Trash/files/a b.mp4").is_file());
        assert!(root.join("Trash/files/a b (2).mp4").is_file());
        let info = std::fs::read_to_string(root.join("Trash/info/a b (2).mp4.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=") && info.contains("/v/a%20b.mp4\nDeletionDate=20"), "{info}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
