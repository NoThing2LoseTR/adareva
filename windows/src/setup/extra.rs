use std::path::Path;

use crate::log;

pub const FILE: &str = "extra-settings.toml";
const WITHIN: Option<&str> = option_env!("ADAREVA_EXTRA");

pub fn take(beside: &Path, config: &Path) {
    let lying = std::fs::read_to_string(beside.join(FILE)).ok();
    let Some(extra) = lying.as_deref().or(WITHIN) else { return };
    let have = std::fs::read_to_string(config).unwrap_or_default();
    let Some(new) = merged(&have, extra) else { return };
    let tmp = config.with_extension("toml.tmp");
    let folder = config.parent().map_or(Ok(()), std::fs::create_dir_all);
    if let Err(e) = folder.and_then(|_| std::fs::write(&tmp, new)).and_then(|_| std::fs::rename(&tmp, config)) {
        log::debug(&format!("{FILE}: {e}"));
    }
}

fn merged(text: &str, extra: &str) -> Option<String> {
    let have: toml::Table = text.parse().ok()?;
    let mut out = text.trim_end().to_string();
    let mut added = false;
    for (name, section) in sections(extra) {
        let there = name.split('.').try_fold(None::<&toml::Value>, |at, key| match at {
            None => have.get(key).map(Some),
            Some(v) => v.get(key).map(Some),
        });
        if there.is_none() && name.contains('.') {
            out.push_str(if out.is_empty() { "" } else { "\n\n" });
            out.push_str(section.trim_end());
            added = true;
        }
    }
    out.push('\n');
    let wrong = |t: &str| crate::config::parse_most(t).map(|(_, left_out)| left_out.len()).ok();
    (added && wrong(&out).is_some_and(|n| wrong(text).is_none_or(|before| n <= before))).then_some(out)
}

fn sections(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let header = line.strip_prefix('[').filter(|l| !l.starts_with('[')).and_then(|l| l.split_once(']'));
        if let Some((name, _)) = header {
            out.push((name.trim().to_string(), String::new()));
        }
        if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTRA: &str = "# My PC\n[sensors.pc]\npsu = 750\nnames = [\n  { of = \"CPU\", name = \"Radiator\" },\n]\n";

    #[test]
    fn only_what_isnt_there_is_added() {
        let mine = "# Mine\r\ntheme = \"glass\"\r\n\r\n[sensors]\r\nport = 9000\r\n";
        let new = merged(mine, EXTRA).unwrap();
        assert!(new.starts_with("# Mine\r\ntheme = \"glass\""), "what is there stays as it is");
        let cfg = crate::config::parse(&new).unwrap();
        assert_eq!((cfg.sensors.port, cfg.sensors.pc.psu, cfg.sensors.pc.names[0].name.as_str()), (9000, 750, "Radiator"));
        assert_eq!(merged(&new, EXTRA), None, "once");
        assert_eq!(merged("[sensors.pc]\npsu = 650\n", EXTRA), None, "one's own stay");
        assert_eq!(crate::config::parse(&merged("", EXTRA).unwrap()).unwrap().sensors.pc.psu, 750);
    }

    #[test]
    fn what_cant_be_read_is_left_alone() {
        assert_eq!(merged("[sensors\n", EXTRA), None);
        assert!(merged("from_2030 = 1\n", EXTRA).unwrap().starts_with("from_2030 = 1\n"), "another version's line doesn't stand in the way");
        assert_eq!(merged("", "[sensors.pc]\npsu = \"a lot\"\n"), None);
        assert_eq!(merged("", "[island]\nidle = \"clock\"\n"), None, "whole tables aren't taken");
    }
}
