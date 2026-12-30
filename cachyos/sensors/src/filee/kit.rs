use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::engine;
use super::kits::KITS;
use crate::brand;
use crate::dil;
use crate::jobs::{self, Progress};
use crate::t;
use crate::tn;

#[derive(Debug, PartialEq)]
pub struct Kit {
    pub id: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub open: u64,
    pub folders: &'static [&'static str],
}

const PACKED: &str = "inen.tar.xz";
const PART: &str = "acilan";
const SPARE: u64 = 1024 * 1024 * 1024;
const NO_ROOM: &str = tn!("İndirmek için diskte yer yok");
const NOT_GOT: &str = tn!("İndirilemedi. İnternet bağlantısını denetleyip yeniden deneyin.");
const NOT_UNPACKED: &str = tn!("İndirilen dosya açılamadı");

pub fn of(id: &str) -> Option<&'static Kit> {
    KITS.iter().find(|k| k.id == id)
}

pub fn getting_text(name: &str, mb: u32) -> String {
    t!("{} indiriliyor, yalnız bu seferlik ({} MB)", name, mb)
}

fn cannot(what: &'static str, e: impl std::fmt::Display) -> String {
    crate::log(&format!("kit: {} {e}", dil::word(what)));
    dil::word(what).to_string()
}

impl Kit {
    pub fn mb(&self) -> u32 {
        (self.size as f64 / 1e6).round() as u32
    }

    pub fn open_mb(&self) -> u32 {
        (self.open as f64 / 1e6).round() as u32
    }
}

pub fn get(kit: &Kit, progress: &Progress) -> Result<(), String> {
    get_from(&engine::home(), kit, None, progress)
}

fn get_from(home: &Path, kit: &Kit, there: Option<&Path>, progress: &Progress) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| cannot(NOT_UNPACKED, e))?;
    if crate::drives::space(home).is_some_and(|(_, free)| free < kit.size + kit.open + SPARE) {
        return Err(cannot(NO_ROOM, kit.name));
    }
    let (packed, part) = (home.join(PACKED), home.join(PART));
    let clear = || {
        let _ = std::fs::remove_file(&packed);
        let _ = std::fs::remove_dir_all(&part);
    };
    clear();
    progress.say(&getting_text(kit.name, kit.mb()));
    let done = match there {
        Some(p) => std::fs::copy(p, &packed).map(|_| ()).map_err(|e| cannot(NOT_UNPACKED, e)),
        None => download(kit, &packed, progress),
    }
    .and_then(|()| check(&packed, kit.size, kit.sha256, progress))
    .and_then(|()| {
        progress.say(&t!("{} hazırlanıyor", kit.name));
        unpack(&packed, &part, progress)
    })
    .and_then(|()| place(kit, &part, home).map_err(|e| cannot(NOT_UNPACKED, e)));
    clear();
    done
}

fn download(kit: &Kit, to: &Path, progress: &Progress) -> Result<(), String> {
    let mut cmd = Command::new(jobs::which("curl").ok_or(t!("curl bulunamadı: sudo pacman -S curl"))?);
    cmd.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "2", "--connect-timeout", "20", "--max-filesize", &kit.size.to_string(), "-o"]);
    cmd.arg(to).arg(format!("{}{}", brand::KITS, kit.file));
    let arrived = || std::fs::metadata(to).map(|m| m.len()).unwrap_or(0) as f64 / kit.size as f64;
    jobs::run_while(cmd, progress, Duration::from_secs(3 * 3600), &mut || progress.set(arrived()))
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
    cmd.arg("-xf").arg(packed).arg("-C").arg(into).args(["--no-same-owner", "--no-same-permissions"]);
    jobs::run(cmd, progress, Duration::from_secs(900)).map(|_| ()).map_err(|e| if progress.stopped() { e } else { cannot(NOT_UNPACKED, e) })
}

fn place(kit: &Kit, part: &Path, home: &Path) -> std::io::Result<()> {
    let all: Vec<(PathBuf, PathBuf)> = kit.folders.iter().map(|f| (part.join(f), home.join(f))).collect();
    if let Some((from, _)) = all.iter().find(|(from, _)| !from.is_dir()) {
        return Err(std::io::Error::other(format!("no {} in it", from.display())));
    }
    for (from, to) in all {
        let _ = std::fs::remove_dir_all(&to);
        if let Some(above) = to.parent() {
            std::fs::create_dir_all(above)?;
        }
        std::fs::rename(from, to)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("adareva-kit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn only_the_published_file_is_taken() {
        let d = folder("sum");
        let f = d.join("bir ğ dosya.tar.gz");
        std::fs::write(&f, b"abc").unwrap();
        let p = Progress::quiet();
        assert_eq!(check(&f, 3, ABC, &p), Ok(()));
        assert!(check(&f, 4, ABC, &p).is_err());
        std::fs::write(&f, b"abd").unwrap();
        assert!(check(&f, 3, ABC, &p).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_takes_the_place_of_the_one_before_and_leaves_the_rest() {
        let d = folder("yer");
        let (home, src) = (d.join("ev"), d.join("kaynak"));
        std::fs::create_dir_all(src.join("ayar/engines/pandoc")).unwrap();
        std::fs::write(src.join("ayar/engines/pandoc/pandoc"), b"new").unwrap();
        std::fs::create_dir_all(home.join("ayar/engines/pandoc")).unwrap();
        std::fs::write(home.join("ayar/engines/pandoc/eski"), b"x").unwrap();
        std::fs::write(home.join("ayar/ayar.json"), b"{}").unwrap();
        let tar = d.join("p.tar.xz");
        assert!(Command::new("tar").arg("-C").arg(&src).arg("-cJf").arg(&tar).arg("ayar").status().unwrap().success());
        let sum = String::from_utf8(Command::new("sha256sum").arg(&tar).output().unwrap().stdout).unwrap();
        let sum: &'static str = Box::leak(sum.split_whitespace().next().unwrap().to_string().into_boxed_str());
        let kit = Kit { id: "pandoc", name: "Pandoc", file: "p.tar.xz", size: tar.metadata().unwrap().len(), sha256: sum, open: 3, folders: &["ayar/engines/pandoc"] };
        let p = Progress::unheard();
        get_from(&home, &kit, Some(&tar), &p).unwrap();
        assert_eq!(std::fs::read(home.join("ayar/engines/pandoc/pandoc")).unwrap(), b"new");
        assert!(!home.join("ayar/engines/pandoc/eski").exists() && home.join("ayar/ayar.json").is_file());
        assert!(!home.join(PACKED).exists() && !home.join(PART).exists());
        let mut bytes = std::fs::read(&tar).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        let bad = d.join("bozuk.tar.xz");
        std::fs::write(&bad, bytes).unwrap();
        assert!(get_from(&home, &kit, Some(&bad), &p).is_err());
        assert_eq!(std::fs::read(home.join("ayar/engines/pandoc/pandoc")).unwrap(), b"new");
        assert!(!home.join(PACKED).exists() && !home.join(PART).exists());
        let away = d.join("baska");
        std::fs::create_dir_all(&away).unwrap();
        std::fs::write(away.join("dosya"), b"x").unwrap();
        std::fs::remove_dir_all(home.join("ayar/engines/pandoc")).unwrap();
        std::os::unix::fs::symlink(&away, home.join("ayar/engines/pandoc")).unwrap();
        get_from(&home, &kit, Some(&tar), &p).unwrap();
        assert!(away.join("dosya").is_file() && !home.join("ayar/engines/pandoc").is_symlink());
        let other = Kit { folders: &["ayar/engines/baska"], ..kit };
        assert!(get_from(&home, &other, Some(&tar), &p).is_err());
        assert!(home.join("ayar/engines/pandoc/pandoc").is_file() && !home.join(PART).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn every_kit_is_described_whole() {
        assert_eq!(KITS.iter().map(|k| k.id).collect::<Vec<_>>(), ["filee", "pandoc"]);
        for k in KITS {
            assert!(k.sha256.len() == 64 && k.file.ends_with(&format!("-{}.tar.xz", &k.sha256[..8])) && k.open > k.size && !k.folders.is_empty(), "{}", k.id);
        }
        assert_eq!(of("filee").unwrap().folders, [engine::VERSION]);
        assert!(engine::own_data().join("engines/pandoc").ends_with(of("pandoc").unwrap().folders[0]));
    }

    #[test]
    #[ignore = "needs the kits"]
    fn the_published_ones_come_whole() {
        use std::os::unix::fs::PermissionsExt;
        let d = folder("asil");
        let given = std::env::var_os("ADAREVA_PARCALAR").map(PathBuf::from);
        for k in KITS {
            get_from(&d, k, given.as_ref().map(|g| g.join(k.file)).as_deref(), &Progress::unheard()).unwrap();
        }
        for f in [format!("{}/filee-cli", engine::VERSION), "ayar/engines/pandoc/pandoc".into()] {
            assert!(std::fs::metadata(d.join(&f)).unwrap().permissions().mode() & 0o100 != 0, "{f} can be run");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
