use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use crate::dil;
use crate::tn;
use crate::t;

use crate::jobs::{self, Progress};
use crate::media;

pub const VERSION: &str = super::table::FROM;
const SHA256: &str = "9dd25a7445410beafb3291fba0f78d6dbe6a2928bb8ad8e5896aef557c83861c";
const SIZE: u64 = 143_473_904;
pub const MB: u32 = 143;

const PROGRAM: &str = "filee-cli";
const PACKED: &str = "filee.tar.gz";
const LOCK: &str = "indirme.kilit";
const NOT_GOT: &str = tn!("Dönüştürücü indirilemedi. İnternet bağlantısını denetleyip yeniden deneyin.");
const NOT_UNPACKED: &str = tn!("Dönüştürücünün paketi açılamadı (diskte yer olmayabilir).");

pub fn home() -> PathBuf {
    media::data_dir().join("filee")
}

pub fn own_data() -> PathBuf {
    home().join("ayar")
}

pub fn program() -> PathBuf {
    home().join(VERSION).join(PROGRAM)
}

pub fn ready() -> bool {
    program().is_file()
}

pub fn getting_text() -> String {
    t!("Dönüştürücü indiriliyor, yalnız bu seferlik ({} MB)", MB)
}
const UNPACKING_TEXT: &str = tn!("Dönüştürücü hazırlanıyor");

fn older(home: &Path) -> Vec<PathBuf> {
    let is_version = |n: &str| n.starts_with(|c: char| c.is_ascii_digit()) && n != VERSION;
    let Ok(all) = std::fs::read_dir(home) else { return Vec::new() };
    all.flatten().filter(|e| e.path().is_dir() && is_version(&e.file_name().to_string_lossy())).map(|e| e.path()).collect()
}

pub fn due() -> bool {
    !ready() && !older(&home()).is_empty()
}

fn arrived(home: &Path) -> f64 {
    std::fs::metadata(home.join(PACKED)).map(|m| m.len()).unwrap_or(0) as f64 / SIZE as f64
}

fn alone(home: &Path, progress: &Progress) -> Result<File, String> {
    std::fs::create_dir_all(home).map_err(|e| cannot(NOT_UNPACKED, e))?;
    let lock = File::options().create(true).truncate(false).write(true).open(home.join(LOCK)).map_err(|e| cannot(NOT_UNPACKED, e))?;
    while let Err(TryLockError::WouldBlock) = lock.try_lock() {
        if progress.stopped() {
            return Err(t!("Durduruldu").into());
        }
        let part = arrived(home);
        progress.say(if part >= 1.0 { dil::word(UNPACKING_TEXT).into() } else { getting_text() }.as_str());
        progress.set(if part >= 1.0 { 0.0 } else { part });
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(lock)
}

pub fn fetch(progress: &Progress) -> Result<(), String> {
    if ready() {
        return Ok(());
    }
    let home = home();
    let _mine = alone(&home, progress)?;
    if ready() { Ok(()) } else { get(&home, progress) }
}

fn cannot(what: &'static str, e: impl std::fmt::Display) -> String {
    crate::log(&format!("filee: {} {e}", dil::word(what)));
    dil::word(what).to_string()
}

fn get(home: &Path, progress: &Progress) -> Result<(), String> {
    let packed = home.join(PACKED);
    let _ = std::fs::remove_file(&packed);
    progress.say(&getting_text());
    let got = download(&address(), &packed, progress).and_then(|_| check(&packed, SIZE, SHA256, progress));
    let unpacked = got.and_then(|_| {
        progress.say(UNPACKING_TEXT);
        let part = home.join(format!("{VERSION}.yarim"));
        let _ = std::fs::remove_dir_all(&part);
        let done = unpack(&packed, &part, progress).and_then(|_| {
            let place = home.join(VERSION);
            let _ = std::fs::remove_dir_all(&place);
            std::fs::rename(&part, &place).map_err(|e| cannot(NOT_UNPACKED, e))
        });
        if done.is_err() {
            let _ = std::fs::remove_dir_all(&part);
        }
        done
    });
    let _ = std::fs::remove_file(&packed);
    unpacked?;
    for old in older(home) {
        let _ = std::fs::remove_dir_all(&old);
    }
    Ok(())
}

fn address() -> String {
    format!("https://github.com/KnifeLemon/Filee/releases/download/v{VERSION}/Filee-{VERSION}-linux-x64.tar.gz")
}

fn download(from: &str, to: &Path, progress: &Progress) -> Result<(), String> {
    let mut cmd = Command::new(jobs::which("curl").ok_or(t!("curl bulunamadı: sudo pacman -S curl"))?);
    cmd.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "2", "--connect-timeout", "20", "--max-filesize", &SIZE.to_string(), "-o"]).arg(to).arg(from);
    let home = to.parent().unwrap_or(to);
    jobs::run_while(cmd, progress, Duration::from_secs(3 * 3600), &mut || progress.set(arrived(home)))
    .map(|_| ())
    .map_err(|e| if progress.stopped() { e } else { cannot(NOT_GOT, e) })
}

fn check(file: &Path, size: u64, sum: &str, progress: &Progress) -> Result<(), String> {
    let has = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    if has != size {
        return Err(cannot(NOT_GOT, format!("{has} bytes, not {size}")));
    }
    let mut cmd = Command::new("sha256sum");
    cmd.arg("--").arg(file);
    let said = jobs::run(cmd, progress, Duration::from_secs(300)).map_err(|e| if progress.stopped() { e } else { cannot(NOT_GOT, e) })?;
    if said.trim_start_matches('\\').split_whitespace().next() != Some(sum) {
        return Err(cannot(NOT_GOT, "not the file it should be"));
    }
    Ok(())
}

fn unpack(packed: &Path, into: &Path, progress: &Progress) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|e| cannot(NOT_UNPACKED, e))?;
    let mut cmd = Command::new("tar");
    cmd.arg("-xzf").arg(packed).arg("-C").arg(into).args(["--strip-components=1", "--no-same-owner", "--no-same-permissions"]);
    jobs::run(cmd, progress, Duration::from_secs(900)).map_err(|e| if progress.stopped() { e } else { cannot(NOT_UNPACKED, e) })?;
    if into.join(PROGRAM).is_file() { Ok(()) } else { Err(cannot(NOT_UNPACKED, format!("no {PROGRAM} in it"))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("adareva-filee-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_the_published_file_is_taken() {
        let d = folder("sum");
        let f = d.join("bir ğ dosya.tar.gz");
        std::fs::write(&f, b"abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let p = Progress::quiet();
        assert_eq!(check(&f, 3, abc, &p), Ok(()));
        assert!(check(&f, 4, abc, &p).is_err());
        std::fs::write(&f, b"abd").unwrap();
        assert!(check(&f, 3, abc, &p).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_package_is_unpacked_without_its_own_folder() {
        let d = folder("tar");
        let inside = d.join(format!("Filee-{VERSION}-linux-x64"));
        std::fs::create_dir_all(inside.join("engines/7zip")).unwrap();
        std::fs::write(inside.join(PROGRAM), b"#!/bin/sh\n").unwrap();
        std::fs::write(inside.join("engines/7zip/7zz"), b"x").unwrap();
        let packed = d.join("p.tar.gz");
        assert!(Command::new("tar").arg("-C").arg(&d).arg("-czf").arg(&packed).arg(inside.file_name().unwrap()).status().unwrap().success());
        let p = Progress::quiet();
        unpack(&packed, &d.join("yeni"), &p).unwrap();
        assert!(d.join("yeni").join(PROGRAM).is_file() && d.join("yeni/engines/7zip/7zz").is_file());
        std::fs::write(&packed, b"not one").unwrap();
        assert!(unpack(&packed, &d.join("bozuk"), &p).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_waits_while_another_gets_it() {
        let d = folder("kilit");
        let p = Progress::unheard();
        let first = alone(&d, &p).unwrap();
        let there = d.clone();
        let second = std::thread::spawn(move || alone(&there, &Progress::unheard()).map(|_| std::time::Instant::now()));
        std::thread::sleep(Duration::from_millis(400));
        let ended = std::time::Instant::now();
        drop(first);
        assert!(second.join().unwrap().unwrap() >= ended);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[ignore = "needs the internet"]
    fn the_published_package_comes_whole() {
        use std::os::unix::fs::PermissionsExt;
        let d = folder("asil");
        get(&d, &Progress::unheard()).unwrap();
        let program = d.join(VERSION).join(PROGRAM);
        assert!(std::fs::metadata(&program).unwrap().permissions().mode() & 0o100 != 0, "it can be run");
        assert!(!d.join(PACKED).exists() && older(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn older_versions_are_known_and_nothing_else() {
        let d = folder("old");
        for n in ["2.6.0", VERSION, "ayar", &format!("{VERSION}.yarim")] {
            std::fs::create_dir_all(d.join(n)).unwrap();
        }
        let mut o: Vec<String> = older(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        o.sort();
        assert_eq!(o, ["2.6.0".to_string(), format!("{VERSION}.yarim")]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
