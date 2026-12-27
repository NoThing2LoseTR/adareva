use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::{dil, t, tn};

pub const PREFIX: &str = "net.local.adareva-ada-";

#[derive(Debug, Clone, PartialEq)]
pub struct Want {
    pub tab: String,
    pub title: String,
    pub keys: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub tab: String,
    pub keys: String,
    pub state: &'static str,
    pub note: String,
}

pub fn encode(text: &str) -> Option<i32> {
    let parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let (key, mods) = parts.split_last()?;
    let mut code: i64 = 0;
    for m in mods {
        code |= match m.to_ascii_lowercase().as_str() {
            "meta" | "super" | "win" => 0x1000_0000,
            "ctrl" | "control" => 0x0400_0000,
            "alt" => 0x0800_0000,
            "shift" => 0x0200_0000,
            _ => return None,
        };
    }
    let k = key.to_ascii_uppercase();
    code |= match k.as_str() {
        _ if k.len() == 1 && (k.as_bytes()[0].is_ascii_uppercase() || k.as_bytes()[0].is_ascii_digit()) => i64::from(k.as_bytes()[0]),
        "SPACE" => 0x20,
        _ => match k.strip_prefix('F').and_then(|n| n.parse::<i64>().ok()) {
            Some(n @ 1..=24) => 0x0100_0030 + n - 1,
            _ => return None,
        },
    };
    if mods.is_empty() && !(0x0100_0030..=0x0100_0047).contains(&code) {
        return None;
    }
    i32::try_from(code).ok()
}

pub fn file_name(tab: &str) -> String {
    format!("{PREFIX}{tab}.desktop")
}

pub fn desktop_entry(tab: &str, title: &str, exe: &Path) -> String {
    let title = title.replace(['\n', '\r'], " ");
    format!(
        "[Desktop Entry]\nType=Application\nName={}: {title}\nComment={}\nExec={} --ada {tab}\nIcon=configure-shortcuts\nNoDisplay=true\nStartupNotify=false\nX-KDE-GlobalAccel-CommandShortcut=true\n",
        t!("Adareva"),
        t!("Adareva'da {} sekmesini açar", title),
        exe.display()
    )
}

pub fn apps_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".local/share")).join("applications")
}

fn action_id(component: &str, action: &str, title: &str, action_title: &str) -> Vec<String> {
    vec!["as".into(), "4".into(), component.into(), action.into(), title.into(), action_title.into()]
}

pub fn register_args(component: &str, title: &str) -> Vec<String> {
    action_id(component, "", title, "")
}
pub fn set_keys_args(component: &str, title: &str, code: Option<i32>) -> Vec<String> {
    let mut a = action_id(component, "_launch", title, title);
    a[0] = "asa(ai)".into();
    match code {
        Some(c) => a.extend(["1", "4", &c.to_string(), "0", "0", "0"].map(String::from)),
        None => a.push("0".into()),
    }
    a
}
pub fn available_args(component: &str, code: i32) -> Vec<String> {
    ["(ai)s", "4", &code.to_string(), "0", "0", "0", component].map(String::from).to_vec()
}

fn kglobalaccel(method: &str, args: &[String]) -> Result<Value, String> {
    let out = Command::new("busctl")
        .args(["--user", "--json=short", "call", "org.kde.kglobalaccel", "/kglobalaccel", "org.kde.KGlobalAccel", method])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(serde_json::from_slice(&out.stdout).unwrap_or(Value::Null))
}

fn is_kept(answer: &Result<Value, String>, code: i32) -> bool {
    let Some(keys) = answer.as_ref().ok().and_then(|v| v["data"][0].as_array()) else { return true };
    keys.iter().any(|k| k.as_i64() == Some(i64::from(code)))
}

fn forget(component: &str, title: &str) {
    let _ = kglobalaccel("setForeignShortcutKeys", &set_keys_args(component, title, None));
    let _ = kglobalaccel("unregister", &["ss".into(), component.into(), "_launch".into()]);
}

fn existing(dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let tab = name.strip_prefix(PREFIX)?.strip_suffix(".desktop")?.to_string();
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let title = text.lines().find_map(|l| dil::both(tn!("Adareva")).into_iter().find_map(|name| l.strip_prefix("Name=")?.strip_prefix(name)?.strip_prefix(": "))).unwrap_or(&tab).to_string();
            Some((tab, title))
        })
        .collect()
}

const LOOKS_AGAIN: Duration = Duration::from_millis(1700);

fn register(w: &Want, code: i32) -> (&'static str, String) {
    let component = file_name(&w.tab);
    let _ = kglobalaccel("doRegister", &register_args(&component, &w.title));
    let _ = kglobalaccel("unregister", &["ss".into(), component.clone(), String::new()]);
    let _ = kglobalaccel("setForeignShortcutKeys", &set_keys_args(&component, &w.title, None));
    let free = kglobalaccel("isGlobalShortcutAvailable", &available_args(&component, code)).ok().and_then(|v| v["data"][0].as_bool());
    if free == Some(false) {
        return ("kullanımda", t!("{} başka bir kısayolda", w.keys));
    }
    if let Err(e) = kglobalaccel("setForeignShortcutKeys", &set_keys_args(&component, &w.title, Some(code))) {
        return ("olmadı", e);
    }
    if is_kept(&kglobalaccel("shortcut", &action_id(&component, "_launch", &w.title, &w.title)), code) {
        ("tamam", String::new())
    } else {
        ("olmadı", t!("KDE kısayolu kaydetmedi").into())
    }
}

pub fn apply(wants: &[Want], exe: &Path) -> Vec<Done> {
    let dir = apps_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut changed = false;
    for (tab, title) in existing(&dir) {
        if !wants.iter().any(|w| w.tab == tab) {
            forget(&file_name(&tab), &title);
            let _ = std::fs::remove_file(dir.join(file_name(&tab)));
            changed = true;
        }
    }
    let mut done = Vec::new();
    let mut ready = Vec::new();
    for w in wants {
        let Some(code) = encode(&w.keys) else {
            done.push(Done { tab: w.tab.clone(), keys: w.keys.clone(), state: "olmadı", note: t!("Tuş anlaşılmadı").into() });
            continue;
        };
        let path = dir.join(file_name(&w.tab));
        let text = desktop_entry(&w.tab, &w.title, exe);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            if let Err(e) = std::fs::write(&path, &text) {
                done.push(Done { tab: w.tab.clone(), keys: w.keys.clone(), state: "olmadı", note: e.to_string() });
                continue;
            }
            changed = true;
        }
        ready.push((w, code));
    }
    if changed {
        let _ = Command::new("kbuildsycoca6").output();
    }
    for (w, code) in ready {
        let mut state = ("olmadı", t!("KDE kısayolu kaydetmedi").to_string());
        for again in 0..4 {
            if again > 0 {
                std::thread::sleep(LOOKS_AGAIN);
            }
            state = register(w, code);
            if state.0 != "olmadı" {
                break;
            }
        }
        done.push(Done { tab: w.tab.clone(), keys: w.keys.clone(), state: state.0, note: state.1 });
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_numbered_as_qt_numbers_them() {
        assert_eq!(encode("Meta+F"), Some(0x1000_0046));
        assert_eq!(encode("Meta+Shift+F"), Some(0x1200_0046));
        assert_eq!(encode("Ctrl+Alt+T"), Some(0x0C00_0054));
        assert_eq!(encode("Meta+1"), Some(0x1000_0031));
        assert_eq!(encode("Meta+F5"), Some(0x1100_0034));
        assert_eq!(encode("F12"), Some(0x0100_003B), "an F key alone is fine");
        assert_eq!(encode("Meta+f"), encode("Meta+F"));
        assert_eq!(encode("F"), None, "a letter alone is not a shortcut");
        assert_eq!(encode("Hyper+F"), None);
        assert_eq!(encode(""), None);
    }

    #[test]
    fn the_entry_runs_adareva_with_the_tab_and_stays_out_of_menus() {
        let e = desktop_entry("ara", "Ara", Path::new("/usr/local/bin/adareva-sensors"));
        assert!(e.contains("\nExec=/usr/local/bin/adareva-sensors --ada ara\n"));
        assert!(e.contains("\nNoDisplay=true\n"));
        assert!(e.contains("\nX-KDE-GlobalAccel-CommandShortcut=true\n"));
        assert!(e.contains("\nName=Adareva: Ara\n"));
        assert_eq!(file_name("ara"), "net.local.adareva-ada-ara.desktop");
    }

    #[test]
    fn calls_carry_the_action_and_the_keys_as_kglobalaccel_reads_them() {
        let c = "net.local.adareva-ada-ara.desktop";
        assert_eq!(set_keys_args(c, "Ara", Some(0x1000_0046)), ["asa(ai)", "4", c, "_launch", "Ara", "Ara", "1", "4", "268435526", "0", "0", "0"]);
        assert_eq!(set_keys_args(c, "Ara", None), ["asa(ai)", "4", c, "_launch", "Ara", "Ara", "0"]);
        assert_eq!(register_args(c, "Ara"), ["as", "4", c, "", "Ara", ""]);
        assert_eq!(available_args(c, 268435526), ["(ai)s", "4", "268435526", "0", "0", "0", c]);
        let says = |a: &str| is_kept(&Ok(serde_json::from_str(a).unwrap()), 268435526);
        assert!(says(r#"{"type":"ai","data":[[268435526]]}"#));
        assert!(!says(r#"{"type":"ai","data":[[]]}"#), "it didn't know the entry");
        assert!(!says(r#"{"type":"ai","data":[[5]]}"#));
        assert!(is_kept(&Err("no such method".into()), 5) && says("null"));
    }
}
