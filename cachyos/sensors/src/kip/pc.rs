use std::process::{Command, Stdio};

use super::Knob;
use super::settle::{OFF, ON, Settings};

const QUIET: [&str; 6] = ["--file", "plasmanotifyrc", "--group", "DoNotDisturb", "--key", "Until"];

pub struct Pc;

fn said(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()) } else { Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("").trim().to_string()) }
}

fn moment(text: &str) -> Option<Vec<u32>> {
    let parts: Vec<u32> = text.trim().split(',').map(|n| n.trim().parse::<f64>().ok().filter(|n| *n >= 0.0).map(|n| n as u32)).collect::<Option<_>>()?;
    (parts.len() >= 5).then_some(parts)
}

fn is_after(until: &str, now: &str) -> bool {
    moment(until).zip(moment(now)).is_some_and(|(until, now)| until > now)
}

const FORM: &str = "+%Y,%-m,%-d,%-H,%-M,%-S";

impl Settings<Knob> for Pc {
    fn read(&mut self, knob: Knob) -> Option<String> {
        match knob {
            Knob::Power => said("powerprofilesctl", &["get"]).ok().filter(|p| !p.is_empty()),
            Knob::Quiet => {
                let until = said("kreadconfig6", &QUIET).ok()?;
                Some(if is_after(&until, &said("date", &[FORM]).ok()?) { ON } else { OFF }.into())
            }
        }
    }

    fn write(&mut self, knob: Knob, v: &str) -> Result<(), String> {
        match knob {
            Knob::Power => said("powerprofilesctl", &["set", v]).map(drop),
            Knob::Quiet => {
                let until = if v == ON { said("date", &["-d", "+1 year", FORM])? } else { String::new() };
                let last = if v == ON { until.as_str() } else { "--delete" };
                let args: Vec<&str> = std::iter::once("--notify").chain(QUIET).chain([last]).collect();
                said("kwriteconfig6", &args).map(drop)
            }
        }
    }
}

pub fn rest_videos(rest: bool) -> bool {
    let args = ["--user", "--json=short", "--", "call", "org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", "s"];
    let script = script(rest);
    said("busctl", &args.into_iter().chain([script.as_str()]).collect::<Vec<_>>()).is_ok_and(|out| out.contains("tamam"))
}

fn script(rest: bool) -> String {
    let (only, as_it_is, to) = if rest { ("if (d.wallpaperPlugin != 'org.adareva.video') continue; ", "===", "String(Date.now())") } else { ("", "!==", "''") };
    format!(
        "var ds = desktops(); for (var i = 0; i < ds.length; i++) {{ var d = ds[i]; {only}d.currentConfigGroup = ['Wallpaper', 'org.adareva.video', 'General']; if (String(d.readConfig('Dinlen', '')) {as_it_is} '') d.writeConfig('Dinlen', {to}); }} if (ds.length) print('tamam');"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_quiet_until_a_moment_to_come() {
        assert!(is_after("2027,12,30,18,5,0", "2026,12,30,18,5,0"));
        assert!(is_after("2026,12,30,18,5,1", "2026,12,30,18,5,0"));
        assert!(!is_after("2026,2,3,4,5,6", "2026,12,30,18,5,0"), "numbers, not letters");
        assert!(is_after("2027,12,30,18,5,42.857", "2026,12,30,18,5,0"), "as KDE and the island write it");
        assert!(!is_after("", "2026,12,30,18,5,0") && !is_after("soon", "2026,12,30,18,5,0"));
    }

    #[test]
    fn the_videos_are_told_once() {
        assert!(script(true).contains("=== '') d.writeConfig('Dinlen', String(Date.now()))"), "a second mode doesn't stop what was asked for meanwhile");
        assert!(script(false).contains("!== '') d.writeConfig('Dinlen', '')"));
        assert!(script(true).contains("wallpaperPlugin") && !script(false).contains("wallpaperPlugin"));
    }
}
