use crate::{apps, dil, notify, t};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn open(page: Option<u32>) {
    let file = format!("/usr/local/share/adareva/rehber/kullanim-{}.pdf", if dil::turkish() { "tr" } else { "en" });
    let there = Path::new(&file).is_file();
    if there && page.is_some_and(|p| open_at(&file, p)) {
        return;
    }
    let opened = there && ["xdg-open", "kde-open"].iter().any(|with| Command::new(with).arg(&file).status().is_ok_and(|s| s.success()));
    if !opened {
        eprintln!("{file}");
        notify("help-contents", &t!("{} açılamadı", t!("Kullanım kılavuzu")), &file);
        std::process::exit(1);
    }
}

fn open_at(file: &str, page: u32) -> bool {
    let Some(program) = Command::new("xdg-mime").args(["query", "default", "application/pdf"]).output().ok().and_then(|o| program(String::from_utf8_lossy(&o.stdout).trim(), &apps::dirs())) else { return false };
    let Some(args) = at_page(&program, file, page) else { return false };
    Command::new(&program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

fn program(id: &str, dirs: &[PathBuf]) -> Option<String> {
    if id.is_empty() || id.contains('/') {
        return None;
    }
    let text = dirs.iter().find_map(|d| std::fs::read_to_string(d.join(id)).ok())?;
    let line = text.lines().find_map(|l| l.trim().strip_prefix("Exec="))?;
    let word = line.split_whitespace().map(|w| w.trim_matches('"')).find(|w| *w != "env" && !w.contains('='))?;
    Some(word.to_string())
}

fn at_page(program: &str, file: &str, page: u32) -> Option<Vec<String>> {
    let name = program.rsplit('/').next()?;
    const BROWSERS: &[&str] = &["firefox", "zen", "librewolf", "waterfox", "floorp", "cachy-browser", "chromium", "google-chrome", "brave", "vivaldi", "opera", "microsoft-edge"];
    match name {
        "okular" | "evince" | "atril" | "xreader" => Some(vec!["-p".into(), page.to_string(), file.into()]),
        _ if BROWSERS.iter().any(|b| name.strip_prefix(b).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))) => Some(vec![format!("file://{file}#page={page}")]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_opens_pdfs_is_told_the_page_in_its_own_way() {
        let file = "/usr/local/share/adareva/rehber/kullanim-tr.pdf";
        assert_eq!(at_page("okular", file, 20).unwrap(), ["-p", "20", file]);
        for browser in ["/usr/lib/firefox/firefox", "zen-browser", "google-chrome-stable", "/usr/bin/brave"] {
            assert_eq!(at_page(browser, file, 3).unwrap(), [format!("file://{file}#page=3")]);
        }
        assert!(at_page("/usr/bin/flatpak", file, 3).is_none() && at_page("operator", file, 3).is_none());
    }

    #[test]
    fn the_program_is_read_from_its_launcher() {
        let d = std::env::temp_dir().join(format!("adareva-kilavuz-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("org.kde.okular.desktop"), "[Desktop Entry]\nName=Okular\nExec=okular %U\n").unwrap();
        std::fs::write(d.join("a.desktop"), "[Desktop Entry]\nExec=env MOZ=1 \"/opt/zen/zen\" %u\n").unwrap();
        let dirs = [PathBuf::from("/yok"), d.clone()];
        assert_eq!(program("org.kde.okular.desktop", &dirs).as_deref(), Some("okular"));
        assert_eq!(program("a.desktop", &dirs).as_deref(), Some("/opt/zen/zen"));
        assert!(program("", &dirs).is_none() && program("yok.desktop", &dirs).is_none() && program("../a.desktop", &dirs).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
}
