use std::path::{Path, PathBuf};

use crate::config::data_dir;
use crate::log;

pub const VERSION: &str = super::table::FROM;
pub(super) const PROGRAM: &str = "filee-cli.exe";

pub fn home() -> PathBuf {
    data_dir().join("filee")
}

pub fn home_in(dir: &Path) -> PathBuf {
    dir.join("data").join("filee")
}

pub fn own_data() -> PathBuf {
    home().join("data")
}

pub fn packs_in(dir: &Path) -> PathBuf {
    home_in(dir).join("data").join("engines")
}

pub fn pack_file(pack: &str, name: &str) -> Option<PathBuf> {
    fn find(dir: &Path, name: &str, deep: u8) -> Option<PathBuf> {
        let here = dir.join(name);
        if here.is_file() {
            return Some(here);
        }
        let inner = std::fs::read_dir(dir).ok().filter(|_| deep > 0)?;
        inner.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find_map(|p| find(&p, name, deep - 1))
    }
    find(&own_data().join("engines").join(pack), name, 4)
}

pub fn program() -> PathBuf {
    home().join(VERSION).join(PROGRAM)
}

pub fn ready() -> bool {
    program().is_file()
}

fn older(home: &Path) -> Vec<PathBuf> {
    let is_version = |n: &str| n.starts_with(|c: char| c.is_ascii_digit()) && n != VERSION;
    let Ok(all) = std::fs::read_dir(home) else { return Vec::new() };
    all.flatten().filter(|e| e.path().is_dir() && is_version(&e.file_name().to_string_lossy())).map(|e| e.path()).collect()
}

pub fn is_old() -> bool {
    !ready() && older(&home()).iter().any(|d| d.join(PROGRAM).is_file())
}

pub(super) fn folders() -> Vec<PathBuf> {
    let mut all = older(&home());
    all.push(home().join(VERSION));
    all
}

pub fn tidy() {
    if !ready() {
        return;
    }
    for old in older(&home()) {
        if let Err(e) = std::fs::remove_dir_all(&old) {
            log::debug(&format!("filee: {} is still there: {e}", old.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_versions_are_found_by_their_folders() {
        let home = std::env::temp_dir().join(format!("np-filee-{}", std::process::id()));
        for d in ["2.6.0", VERSION, "data", "2.8.0.part"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::write(home.join("2.5.txt"), b"").unwrap();
        let mut names: Vec<String> = older(&home).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["2.6.0", "2.8.0.part"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_packs_lie_in_the_apps_own_folder() {
        let dir = Path::new(r"C:\N");
        assert_eq!(packs_in(dir), dir.join(r"data\filee\data\engines"));
    }
}
