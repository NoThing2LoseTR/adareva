use std::path::{Path, PathBuf};
use std::process::Command;

use crate::media;

pub const VERSION: &str = super::table::FROM;
const PROGRAM: &str = "filee-cli";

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
    if ready() {
        older(&home()).iter().for_each(|old| drop(std::fs::remove_dir_all(old)));
    }
}

pub fn paid() -> bool {
    let args = ["get-property", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "Metered"];
    Command::new("busctl").args(args).output().is_ok_and(|o| says_paid(&String::from_utf8_lossy(&o.stdout)))
}

fn says_paid(said: &str) -> bool {
    matches!(said.trim(), "u 1" | "u 3")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paid_network_is_known() {
        assert_eq!(["u 1\n", "u 3\n", "u 2\n", "u 0\n", "u 4\n", ""].map(says_paid), [true, true, false, false, false, false]);
    }

    #[test]
    fn older_versions_are_known_and_nothing_else() {
        let d = std::env::temp_dir().join(format!("adareva-filee-old-{}", std::process::id()));
        for n in ["2.6.0", VERSION, "ayar", "acilan"] {
            std::fs::create_dir_all(d.join(n)).unwrap();
        }
        assert_eq!(older(&d), [d.join("2.6.0")]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
