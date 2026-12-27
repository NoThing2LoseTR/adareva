use std::path::PathBuf;

use crate::{config, diary, log};

const MOST: usize = 20;

pub fn file() -> PathBuf {
    config::data_dir().join("crashes.txt")
}

pub fn before_file() -> PathBuf {
    config::data_dir().join("before-crash.txt")
}

pub fn watch() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(at) = info.location() {
            note(&format!("{}:{}", place(at.file()), at.line()));
        }
        usual(info);
    }));
}

pub fn note(at: &str) {
    diary::add(&file(), &line(&diary::stamp(), at), MOST);
    let _ = std::fs::write(before_file(), log::last(40));
}

fn line(when: &str, at: &str) -> String {
    format!("{when}  {}  {at}", env!("ADAREVA_VERSION"))
}

fn place(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

pub fn last() -> Option<String> {
    newest(&std::fs::read_to_string(file()).ok()?)
}

fn newest(text: &str) -> Option<String> {
    text.lines().rev().map(str::trim).find(|l| !l.is_empty()).map(|l| l.split("  ").collect::<Vec<_>>().join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_is_told_by_its_place_alone() {
        assert_eq!(place(r"C:\Users\someone\adareva\src\app\music.rs"), "app/music.rs");
        assert_eq!(place("src/app.rs"), "src/app.rs");
        assert_eq!(place("app.rs"), "app.rs");
        let l = line("2026-12-24 19:02:11", "src/app.rs:120");
        assert_eq!(newest(&format!("old\r\n{l}\r\n\r\n")), Some(format!("2026-12-24 19:02:11 · {} · src/app.rs:120", env!("ADAREVA_VERSION"))));
        assert_eq!(newest(""), None);
    }
}
