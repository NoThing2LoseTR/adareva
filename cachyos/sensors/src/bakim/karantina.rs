use std::ffi::CString;
use std::fs::{File, Metadata};
use std::io::{Error, Result};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};

use super::isci::{DIR, Work, write_whole};
use super::{listed, some_of, virus, zaman};
use crate::t;

pub const PLACE: &str = "/var/lib/adareva-bakim/karantina";
const LIST: &str = "karantina.json";

#[cfg(target_arch = "x86_64")]
pub const NOFOLLOW: i32 = 0o400000;
#[cfg(target_arch = "x86_64")]
const DIRECTORY: i32 = 0o200000;
#[cfg(not(target_arch = "x86_64"))]
pub const NOFOLLOW: i32 = 0o100000;
#[cfg(not(target_arch = "x86_64"))]
const DIRECTORY: i32 = 0o40000;
const PATH_ONLY: i32 = 0o10000000;
const CLOEXEC: i32 = 0o2000000;
pub const NONBLOCK: i32 = 0o4000;
const WRITE_NEW: i32 = 0o1 | 0o100 | 0o200;

unsafe extern "C" {
    fn openat(dir: i32, name: *const std::ffi::c_char, flags: i32, ...) -> i32;
    fn unlinkat(dir: i32, name: *const std::ffi::c_char, flags: i32) -> i32;
}

struct Spot {
    dir: OwnedFd,
    name: CString,
}

impl Spot {
    fn of(path: &Path) -> Result<Spot> {
        let odd = || Error::from(std::io::ErrorKind::InvalidInput);
        let name = CString::new(path.file_name().ok_or_else(odd)?.as_bytes())?;
        let mut dir = OwnedFd::from(File::open("/")?);
        for part in path.parent().ok_or_else(odd)?.components() {
            match part {
                Component::RootDir => {}
                Component::Normal(n) => dir = at(&dir, &CString::new(n.as_bytes())?, PATH_ONLY | DIRECTORY | NOFOLLOW | CLOEXEC, 0)?,
                _ => return Err(odd()),
            }
        }
        Ok(Spot { dir, name })
    }

    fn open(&self) -> Result<File> {
        at(&self.dir, &self.name, NOFOLLOW | NONBLOCK | CLOEXEC, 0).map(File::from)
    }

    fn create(&self) -> Result<File> {
        at(&self.dir, &self.name, WRITE_NEW | NOFOLLOW | CLOEXEC, 0o600).map(File::from)
    }

    fn remove(&self) -> Result<()> {
        if unsafe { unlinkat(self.dir.as_raw_fd(), self.name.as_ptr(), 0) } == 0 { Ok(()) } else { Err(Error::last_os_error()) }
    }
}

fn at(dir: &OwnedFd, name: &CString, flags: i32, mode: u32) -> Result<OwnedFd> {
    let fd = unsafe { openat(dir.as_raw_fd(), name.as_ptr(), flags, mode) };
    if fd < 0 { Err(Error::last_os_error()) } else { Ok(unsafe { OwnedFd::from_raw_fd(fd) }) }
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    path: PathBuf,
    name: String,
    id: (u64, u64, u64, i64),
}

fn found(v: &Value) -> Vec<Found> {
    let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
    v.as_array().into_iter().flatten().filter_map(|f| Some(Found { path: f["yol"].as_str()?.into(), name: f["ad"].as_str()?.into(), id: (n(f, "dev"), n(f, "ino"), n(f, "boyut"), f["degisti"].as_i64().unwrap_or(0)) })).collect()
}

fn same(m: &Metadata, id: (u64, u64, u64, i64)) -> bool {
    m.is_file() && (m.dev(), m.ino(), m.len(), m.mtime()) == id
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    file: String,
    path: PathBuf,
    name: String,
    since: i64,
    owner: (u32, u32),
    mode: u32,
    changed: i64,
}

impl Held {
    fn json(&self) -> Value {
        json!({"dosya": self.file, "yol": self.path.to_string_lossy(), "ad": self.name, "zaman": self.since, "uid": self.owner.0, "gid": self.owner.1, "izin": self.mode, "degisti": self.changed})
    }

    fn read(v: &Value) -> Option<Held> {
        let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
        let file = v["dosya"].as_str()?.to_string();
        let path = PathBuf::from(v["yol"].as_str()?);
        (path.is_absolute() && !file.is_empty() && file.bytes().all(|b| b.is_ascii_digit() || b == b'-')).then_some(())?;
        Some(Held { file, path, name: v["ad"].as_str()?.into(), since: v["zaman"].as_i64()?, owner: (n("uid")?, n("gid")?), mode: n("izin")? & 0o777, changed: v["degisti"].as_i64()? })
    }
}

struct Shelf {
    place: PathBuf,
    list: PathBuf,
}

impl Shelf {
    fn here() -> Shelf {
        Shelf { place: PLACE.into(), list: Path::new(DIR).join(LIST) }
    }

    fn held(&self) -> Vec<Held> {
        let v: Value = std::fs::read_to_string(&self.list).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        v.as_array().into_iter().flatten().filter_map(Held::read).collect()
    }

    fn write(&self, all: &[Held]) -> Result<()> {
        write_whole(&self.list, &all.iter().map(Held::json).collect::<Value>().to_string())
    }

    fn take(&self, f: &Found, now: i64) -> Result<Option<Held>> {
        let spot = match Spot::of(&f.path).and_then(|s| Ok((s.open()?, s))) {
            Ok(both) => both,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let (mut from, spot) = spot;
        let m = from.metadata()?;
        if !same(&m, f.id) {
            return Ok(None);
        }
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.place)?;
        std::fs::set_permissions(&self.place, std::fs::Permissions::from_mode(0o700))?;
        let mut all = self.held();
        let file = (1..).map(|n| format!("{now}-{n}")).find(|n| !self.place.join(n).exists()).unwrap_or_default();
        let to = self.place.join(&file);
        let copied = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&to).and_then(|mut out| {
            std::io::copy(&mut from, &mut out)?;
            out.set_permissions(std::fs::Permissions::from_mode(0))?;
            out.sync_all()
        });
        let held = Held { file, path: f.path.clone(), name: f.name.clone(), since: now, owner: (m.uid(), m.gid()), mode: m.mode() & 0o777, changed: m.mtime() };
        all.push(held.clone());
        if let Err(e) = copied.and_then(|_| self.write(&all)).and_then(|_| spot.remove()) {
            all.pop();
            let _ = self.write(&all);
            let _ = std::fs::remove_file(&to);
            return Err(e);
        }
        Ok(Some(held))
    }

    fn give_back(&self, h: &Held) -> Result<()> {
        let from = self.place.join(&h.file);
        std::fs::set_permissions(&from, std::fs::Permissions::from_mode(0o400))?;
        let spot = Spot::of(&h.path)?;
        let mut out = spot.create()?;
        let done = File::open(&from).and_then(|mut f| {
            std::io::copy(&mut f, &mut out)?;
            let _ = std::os::unix::fs::fchown(&out, Some(h.owner.0), Some(h.owner.1));
            let _ = out.set_permissions(std::fs::Permissions::from_mode(h.mode));
            let _ = out.set_modified(UNIX_EPOCH + Duration::from_secs(h.changed.max(0) as u64));
            out.sync_all()
        });
        if let Err(e) = done {
            let _ = spot.remove();
            return Err(e);
        }
        std::fs::remove_file(&from)
    }
}

pub fn names(home: &Path) -> Vec<String> {
    Shelf::here().held().iter().map(|h| virus::short(&h.path, home)).collect()
}

pub fn take(w: &mut Work) -> bool {
    let list = w.base.join(virus::FOUND);
    let all = found(&std::fs::read_to_string(&list).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null));
    if all.is_empty() {
        w.say(t!("Karantinaya alınacak dosya yok."));
        return true;
    }
    let home = w.user.home.clone();
    let (mut done, mut gone, mut left) = (Vec::new(), 0, Vec::new());
    for f in &all {
        let owner = w.run("pacman", &["-Qoq", &f.path.to_string_lossy()]);
        if owner.ok && !owner.out.trim().is_empty() {
            w.warn(t!("{} karantinaya alınmadı: {} paketinin dosyası, yanlış alarm olabilir. Emin olmak için \"Paket dosyalarının denetimi\"ni çalıştır.", virus::short(&f.path, &home), owner.out.trim()));
            left.push(f.clone());
            continue;
        }
        match Shelf::here().take(f, zaman::now()) {
            Ok(Some(_)) => done.push(format!("{} ({})", virus::short(&f.path, &home), f.name)),
            Ok(None) => gone += 1,
            Err(e) => {
                w.warn(t!("{} karantinaya alınamadı: {}", virus::short(&f.path, &home), e));
                left.push(f.clone());
            }
        }
    }
    let rest: Vec<Value> = left.iter().map(|f| json!({"yol": f.path.to_string_lossy(), "ad": f.name, "dev": f.id.0, "ino": f.id.1, "boyut": f.id.2, "degisti": f.id.3})).collect();
    let _ = write_whole(&list, &json!(rest).to_string());
    if !done.is_empty() {
        w.did(t!("Karantinaya alındı: {}. Artık açılamaz ve çalışamaz; yanlış alarmsa Sorun giderme bölümünden geri koyabilirsin.", some_of(&done, 4, t!("dosya"))));
        w.advise(t!("Karantinaya alınan bir program açıksa hâlâ çalışıyor olabilir; bilgisayarı yeniden başlat."));
    }
    if gone > 0 {
        w.say(&t!("{} dosya artık yerinde değil.", gone));
    }
    left.is_empty()
}

pub fn give_back(w: &mut Work) -> bool {
    let shelf = Shelf::here();
    let home = w.user.home.clone();
    let (mut back, mut left) = (Vec::new(), Vec::new());
    for h in shelf.held() {
        match shelf.give_back(&h) {
            Ok(()) => back.push(virus::short(&h.path, &home)),
            Err(e) => {
                let why = match e.kind() {
                    std::io::ErrorKind::AlreadyExists => t!("yerinde başka bir dosya var").to_string(),
                    std::io::ErrorKind::NotFound => t!("klasörü artık yok").to_string(),
                    _ => e.to_string(),
                };
                w.warn(t!("{} geri konamadı, karantinada duruyor: {}.", virus::short(&h.path, &home), why));
                left.push(h);
            }
        }
    }
    let _ = shelf.write(&left);
    if !back.is_empty() {
        w.did(t!("Karantinadan eski yerine döndü: {}.", listed(&back)));
    } else if left.is_empty() {
        w.did(t!("Karantina zaten boş."));
    }
    left.is_empty()
}

pub fn empty(w: &mut Work) -> bool {
    let shelf = Shelf::here();
    let n = shelf.held().len();
    if n == 0 && !shelf.place.exists() {
        w.did(t!("Karantina zaten boş."));
        return true;
    }
    let gone = std::fs::remove_dir_all(&shelf.place);
    if let Err(e) = gone.or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
        w.warn(t!("Karantina boşaltılamadı: {}", e));
        return false;
    }
    let _ = shelf.write(&[]);
    w.did(t!("Karantina boşaltıldı: {} dosya kalıcı olarak silindi.", n));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("adareva-karantina-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ev")).unwrap();
        dir.canonicalize().unwrap()
    }

    fn of(path: &Path) -> Found {
        let m = path.symlink_metadata().unwrap();
        Found { path: path.into(), name: "Win.Test.X".into(), id: (m.dev(), m.ino(), m.len(), m.mtime()) }
    }

    #[test]
    fn a_file_goes_away_and_comes_back_as_it_was() {
        let dir = place("gel-git");
        let shelf = Shelf { place: dir.join("raf"), list: dir.join("karantina.json") };
        let bad = dir.join("ev/kötü dosya.sh");
        std::fs::write(&bad, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
        File::options().write(true).open(&bad).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
        let held = shelf.take(&of(&bad), 1_800_000_000).unwrap().unwrap();
        assert!(!bad.exists());
        let kept = shelf.place.join(&held.file).metadata().unwrap();
        assert_eq!((kept.mode() & 0o777, kept.len()), (0, 10), "nobody can open it");
        assert_eq!(shelf.place.metadata().unwrap().mode() & 0o777, 0o700);
        assert_eq!(shelf.held(), std::slice::from_ref(&held));
        std::fs::write(&bad, "yeni").unwrap();
        assert_eq!(shelf.give_back(&held).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "yeni");
        std::fs::remove_file(&bad).unwrap();
        shelf.give_back(&held).unwrap();
        let m = bad.metadata().unwrap();
        assert_eq!((std::fs::read_to_string(&bad).unwrap().as_str(), m.mode() & 0o777, m.mtime()), ("#!/bin/sh\n", 0o755, 1_700_000_000));
        assert!(!shelf.place.join(&held.file).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_very_file_that_was_found_is_taken() {
        let dir = place("ayni");
        let shelf = Shelf { place: dir.join("raf"), list: dir.join("karantina.json") };
        let bad = dir.join("ev/alt/passwd");
        std::fs::create_dir_all(dir.join("ev/alt")).unwrap();
        std::fs::write(&bad, "x").unwrap();
        let was = of(&bad);
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc/passwd"), "ada").unwrap();
        std::fs::rename(dir.join("ev/alt"), dir.join("ev/eski")).unwrap();
        std::os::unix::fs::symlink(dir.join("etc"), dir.join("ev/alt")).unwrap();
        assert!(shelf.take(&was, 1).is_err(), "no link is followed");
        let mine = Found { path: dir.join("ev/alt/passwd"), ..of(&dir.join("etc/passwd")) };
        assert!(shelf.take(&mine, 1).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("etc/passwd")).unwrap(), "ada");
        std::fs::remove_file(dir.join("ev/alt")).unwrap();
        std::fs::create_dir_all(dir.join("ev/alt")).unwrap();
        assert_eq!(shelf.take(&was, 1).unwrap(), None);
        std::fs::write(&bad, "başka").unwrap();
        assert_eq!(shelf.take(&was, 1).unwrap(), None);
        assert!(bad.exists());
        std::fs::remove_file(&bad).unwrap();
        std::os::unix::fs::symlink(dir.join("etc/passwd"), &bad).unwrap();
        assert!(shelf.take(&was, 1).is_err());
        assert!(shelf.held().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_list_that_isnt_ours_is_refused() {
        let h = Held { file: "1800000000-1".into(), path: "/home/ada/x".into(), name: "A".into(), since: 5, owner: (1000, 1000), mode: 0o755, changed: 7 };
        assert_eq!(Held::read(&h.json()), Some(h.clone()));
        for (key, bad) in [("dosya", json!("../../etc/shadow")), ("dosya", json!("")), ("yol", json!("x")), ("uid", json!(-1))] {
            let mut v = h.json();
            v[key] = bad;
            assert_eq!(Held::read(&v), None, "{key}");
        }
        let mut v = h.json();
        v["izin"] = json!(0o4755);
        assert_eq!(Held::read(&v).unwrap().mode, 0o755, "it doesn't come back with root's rights");
        assert_eq!(found(&json!([{"yol": "/a", "ad": "B", "dev": 1, "ino": 2, "boyut": 3, "degisti": 4}, {"yol": 5}])), [Found { path: "/a".into(), name: "B".into(), id: (1, 2, 3, 4) }]);
    }
}
