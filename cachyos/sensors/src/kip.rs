use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;

use crate::{log, media};

const POWER: &str = "guc";
const QUIET: &str = "rahatsiz_etme";
const ON: &str = "1";
const OFF: &str = "0";

type Changes = Vec<(&'static str, String, String)>;

const EVERY: Duration = Duration::from_secs(4);
const TRIES: u32 = 30;

pub fn end() {
    let file = media::data_dir().join("mod.json");
    if !file.is_file() {
        return;
    }
    let _ = std::thread::Builder::new().name("mod".into()).spawn(move || {
        let mut left = kept(&file);
        for again in 0..TRIES {
            give_back(&mut left, read, write);
            if left.is_empty() {
                break;
            }
            if again == 0 {
                log(&format!("mode: not back yet: {}", left.iter().map(|c| c.0).collect::<Vec<_>>().join(", ")));
            }
            std::thread::sleep(EVERY);
        }
        if let Err(e) = std::fs::remove_file(&file) {
            log(&format!("mode: {e}"));
        }
    });
}

fn kept(file: &Path) -> Changes {
    let v: Value = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let word = |v: &Value| v.as_str().map(String::from);
    [POWER, QUIET].into_iter().filter_map(|k| Some((k, word(&v["degisen"][k][0])?, word(&v["degisen"][k][1])?))).collect()
}

fn give_back(changes: &mut Changes, read: impl Fn(&str) -> Option<String>, write: impl Fn(&str, &str) -> bool) {
    changes.retain(|(what, was, ours)| match read(what) {
        None => true,
        Some(now) => now == *ours && !write(what, was),
    });
}

const UNTIL: [&str; 6] = ["--file", "plasmanotifyrc", "--group", "DoNotDisturb", "--key", "Until"];

fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn read(what: &str) -> Option<String> {
    if what == POWER {
        return said("powerprofilesctl", &["get"]).filter(|p| !p.is_empty());
    }
    let until = said("kreadconfig6", &UNTIL)?;
    Some(if is_after(&until, &said("date", &["+%Y,%-m,%-d,%-H,%-M,%-S"])?) { ON } else { OFF }.into())
}

fn write(what: &str, v: &str) -> bool {
    if what == POWER {
        return said("powerprofilesctl", &["set", v]).is_some();
    }
    v == ON || said("kwriteconfig6", &[&["--notify"], &UNTIL[..], &["--delete"]].concat()).is_some()
}

fn moment(text: &str) -> Option<Vec<u32>> {
    let parts: Vec<u32> = text.trim().split(',').map(|n| n.trim().parse::<f64>().ok().filter(|n| *n >= 0.0).map(|n| n as u32)).collect::<Option<_>>()?;
    (parts.len() >= 5).then_some(parts)
}

fn is_after(until: &str, now: &str) -> bool {
    moment(until).zip(moment(now)).is_some_and(|(until, now)| until > now)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn what_a_mode_left_goes_back_and_what_was_changed_by_hand_stays() {
        let file = std::env::temp_dir().join(format!("adareva-mod-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"mod":"oyun","geri":null,"acilis":"x","degisen":{"guc":["balanced","performance"],"rahatsiz_etme":["0","1"]}}"#).unwrap();
        let all = kept(&file);
        assert_eq!(all, [(POWER, "balanced".to_string(), "performance".to_string()), (QUIET, "0".into(), "1".into())]);
        let ends = |power: Option<&str>, quiet: &str, takes: bool| {
            let pc = RefCell::new(BTreeMap::from([(QUIET.to_string(), quiet.to_string())]));
            pc.borrow_mut().extend(power.map(|p| (POWER.to_string(), p.to_string())));
            let mut left = all.clone();
            give_back(&mut left, |k| pc.borrow().get(k).cloned(), |k, v| takes && pc.borrow_mut().insert(k.into(), v.into()).is_some());
            let now = |k: &str| pc.borrow().get(k).cloned().unwrap_or_default();
            (now(POWER), now(QUIET), left.len())
        };
        let is = |a: &str, b: &str, n| (a.to_string(), b.to_string(), n);
        assert_eq!(ends(Some("performance"), "1", true), is("balanced", "0", 0));
        assert_eq!(ends(Some("power-saver"), "0", true), is("power-saver", "0", 0), "changed by hand");
        assert_eq!(ends(Some("performance"), "1", false), is("performance", "1", 2), "tried again");
        assert_eq!(ends(None, "1", true), is("", "0", 1), "the power service isn't there yet");
        for broken in ["{", "", r#"{"mod":"is","degisen":{}}"#] {
            std::fs::write(&file, broken).unwrap();
            assert!(kept(&file).is_empty());
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn it_is_quiet_until_a_moment_to_come() {
        assert!(is_after("2027,12,30,18,5,0", "2026,12,30,18,5,0"));
        assert!(!is_after("2026,2,3,4,5,6", "2026,12,30,18,5,0"), "numbers, not letters");
        assert!(is_after("2027,12,30,18,5,42.857", "2026,12,30,18,5,0"), "as KDE and the island write it");
        assert!(!is_after("", "2026,12,30,18,5,0") && !is_after("soon", "2026,12,30,18,5,0"));
    }
}
