use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::config::data_dir;
use crate::controls::system::system32;
use crate::i18n::tr;
use crate::scrub::{self, Who};
use crate::{crash, footprint, log, sensors};

pub type Records = Vec<(String, String)>;

fn who() -> Who {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let home = var("USERPROFILE").unwrap_or_default();
    let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().into_owned())).unwrap_or_default();
    let own = exe.get(home.len()..).filter(|_| !home.is_empty() && exe.to_lowercase().starts_with(&home.to_lowercase())).unwrap_or("").trim_matches('\\').replace('\\', "/");
    let ours: Vec<String> = Some(own).filter(|o| !o.is_empty()).into_iter().collect();
    let theirs = ours.iter().flat_map(|o| ["wallpapers", "clipboard", "screenshots", "work"].map(|f| format!("{o}/data/{f}"))).collect();
    let full = crate::taskbar::lang::reg_text(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI", "LastLoggedOnDisplayName").unwrap_or_default();
    let mut names = vec![full.clone()];
    names.extend(full.split_whitespace().map(str::to_string));
    names.extend(home.rsplit('\\').next().map(str::to_string));
    names.extend(var("USERNAME"));
    names.retain(|n| !n.is_empty());
    Who {
        home,
        places: ('A'..='Z').map(|d| format!("{d}:")).chain([r"\\".to_string()]).collect(),
        open: ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"].into_iter().filter_map(var).collect(),
        ours,
        theirs,
        names,
        pcs: ["COMPUTERNAME", "USERDOMAIN"].into_iter().filter_map(var).collect(),
        keys: Vec::new(),
        plain: vec![env!("ADAREVA_VERSION").into()],
    }
}

fn said(exe: &str, args: &[&str]) -> String {
    let Some(exe) = system32(exe) else { return String::new() };
    let child = Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn();
    let Ok(mut child) = child else { return String::new() };
    let Some(mut out) = child.stdout.take() else { return String::new() };
    let reader = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = out.read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    let since = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if since.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    reader.join().unwrap_or_default()
}

fn from_windows() -> String {
    let ask = "/q:*[System[Provider[@Name='Application Error' or @Name='Application Hang'] and TimeCreated[timediff(@SystemTime) <= 1209600000]]] and *[EventData[Data='adareva.exe']]";
    ended(&said("wevtutil.exe", &["qe", "Application", ask, "/rd:true", "/c:8", "/f:xml"]))
}

fn ended(xml: &str) -> String {
    let between = |s: &str, a: &str, b: &str| s.split_once(a).and_then(|(_, r)| r.split_once(b)).map(|(v, _)| v.to_string());
    let one = |e: &str| {
        let time = between(e, "SystemTime='", "'").or_else(|| between(e, "SystemTime=\"", "\""))?;
        let time = time.get(5..19)?.replace('T', " ");
        let data: Vec<&str> = e.split("<Data").skip(1).filter_map(|d| d.split_once('>')?.1.split_once("</Data>").map(|(v, _)| v.trim())).collect();
        let (name, version) = (data.first()?, data.get(1)?);
        Some(match (e.contains("Application Hang"), &data[2..]) {
            (true, _) => format!("{time} UTC {name} {version}: stopped answering"),
            (_, [_, module, its, _, code, at, ..]) => format!("{time} UTC {name} {version}: {code} in {module} {its} at {at}"),
            _ => return None,
        })
    };
    let mut lines: Vec<String> = xml.split("</Event>").filter_map(one).collect();
    lines.reverse();
    lines.join("\n")
}

fn tail(file: PathBuf, most: usize) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(most)..].join("\n")
}

pub fn all() -> Records {
    let joined = |parts: [String; 2]| parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n");
    let records = [
        (tr("Latest records"), log::last(300)),
        (tr("Closed by mistake"), joined([from_windows(), tail(crash::file(), 6)])),
        (tr("Just before that"), tail(crash::before_file(), 40)),
        (tr("Video wallpapers"), tail(data_dir().join("wallpapers").join("video-gunluk.txt"), 60)),
        (tr("Sensor screen"), joined([tail(data_dir().join("telefon-gunluk.txt"), 40), sensors::records()])),
        (tr("Update"), tail(data_dir().join("update-failed.txt"), 5)),
        (tr("Memory"), footprint::records()),
    ];
    let who = who();
    records.into_iter().map(|(head, text)| (head.to_string(), scrub::clean(&text, &who))).filter(|(_, t)| !t.trim().is_empty()).collect()
}

pub fn text(details: &str, all: &Records) -> String {
    let mut out = format!("Adareva {}\n{}\n\n{details}\n", env!("ADAREVA_VERSION"), tr("Your name, the PC's name, network addresses and the names of your files are left out."));
    for (head, lines) in all {
        out += &format!("\n==== {head} ====\n{lines}\n");
    }
    out.replace("\r\n", "\n").replace('\n', "\r\n")
}

pub fn write(text: &str) -> std::io::Result<PathBuf> {
    let file = data_dir().join("records.txt");
    std::fs::write(&file, format!("\u{feff}{text}"))?;
    Ok(file)
}

pub fn doorway(address: &str) -> std::io::Result<PathBuf> {
    let file = data_dir().join("report.html");
    std::fs::write(&file, page(address))?;
    Ok(file)
}

fn page(address: &str) -> String {
    let to: String = address.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.~:/?&=%+".contains(*c)).collect();
    let words = tr("Write the report");
    let link = to.replace('&', "&amp;");
    format!("<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"no-referrer\"><title>Adareva</title>\n<script>location.replace(\"{to}\")</script></head>\n<body><a href=\"{link}\">{words}</a></body></html>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_own_record_is_told_in_a_line() {
        let crash = "<Event xmlns='http://x'><System><Provider Name='Application Error'/><EventID>1000</EventID><TimeCreated SystemTime='2026-12-24T18:02:11.1234567Z'/><Computer>KULE</Computer></System><EventData><Data>adareva.exe</Data><Data>0.9.1.0</Data><Data>676a0000</Data><Data>nvwgf2umx.dll</Data><Data>32.0.15.9545</Data><Data>66f0</Data><Data>c0000005</Data><Data>00000000001a2b3c</Data><Data>0x1a</Data><Data>0x1db</Data><Data>C:\\Users\\Ada\\AppData\\Local\\Adareva\\adareva.exe</Data></EventData></Event>";
        let hang = "<Event xmlns='http://x'><System><Provider Name='Application Hang'/><TimeCreated SystemTime='2026-12-23T08:00:00.0Z'/></System><EventData><Data Name='Program'>adareva.exe</Data><Data Name='Version'>0.9.1.0</Data><Data>1f4</Data></EventData></Event>";
        assert_eq!(ended(&format!("{crash}\r\n{hang}\r\n")), "12-23 08:00:00 UTC adareva.exe 0.9.1.0: stopped answering\n12-24 18:02:11 UTC adareva.exe 0.9.1.0: c0000005 in nvwgf2umx.dll 32.0.15.9545 at 00000000001a2b3c");
        assert_eq!(ended("no events"), "");
        assert_eq!(ended("<Event><Data>adareva.exe</Data></Event>"), "");
    }

    #[test]
    fn the_records_dont_tell_who_it_is() {
        log::debug(&format!("a test's line of {}", std::env::var("USERPROFILE").unwrap_or_default() + r"\Videos\holiday in Kas.mp4"));
        let all = all();
        let text = text("Version: Adareva", &all);
        assert!(text.contains(".mp4") && !text.contains("holiday"), "{text}");
        assert!(text.contains(&format!("==== {} ====", tr("Latest records"))) && text.contains("\r\n"));
        for private in ["USERNAME", "COMPUTERNAME"] {
            if let Ok(v) = std::env::var(private).map(|v| v.to_lowercase())
                && v.len() > 4
            {
                assert!(!text.to_lowercase().contains(&v), "{private} in {text}");
            }
        }
    }

    #[test]
    fn the_doorway_leads_to_the_form_and_nowhere_else() {
        let p = page("https://example.org/p/issues/new?template=sorun.yml&what=a%22%3Cb+c\"</script><script>alert(1)//");
        assert!(p.contains("location.replace(\"https://example.org/p/issues/new?template=sorun.yml&what=a%22%3Cb+c/scriptscriptalert1//\")"), "{p}");
        assert_eq!(p.matches("<script>").count(), 1);
        assert!(p.contains("href=\"https://example.org/p/issues/new?template=sorun.yml&amp;what="));
    }
}
