use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::bakim::{isler, kos};
use crate::t;
use crate::log;

const KNOWN: [&str; 10] =
    ["android-tools", "android-udev", "ffmpeg", "imagemagick", "libreoffice-fresh", "ghostscript", "tesseract", "tesseract-data-eng", "tesseract-data-tur", "spectacle"];

#[derive(Clone, Default, PartialEq, Debug)]
enum State {
    #[default]
    Idle,
    Installing(Vec<String>),
    Done(Vec<String>),
    Failed(Vec<String>, String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

fn set(s: State) {
    if let Ok(mut now) = STATE.lock() {
        *now = s;
    }
}

pub fn json() -> Value {
    let now = STATE.lock().map(|s| s.clone()).unwrap_or_default();
    let (state, names, why) = match now {
        State::Idle => ("bos", Vec::new(), String::new()),
        State::Installing(n) => ("kuruyor", n, String::new()),
        State::Done(n) => ("tamam", n, String::new()),
        State::Failed(n, why) => ("hata", n, why),
    };
    json!({"durum": state, "paketler": names, "neden": why})
}

pub fn installs(names: &[&str]) -> bool {
    STATE.lock().is_ok_and(|s| matches!(&*s, State::Installing(n) if n == names))
}

pub fn why_not(names: &[&str]) -> Option<String> {
    STATE.lock().ok().and_then(|s| if let State::Failed(n, why) = &*s && n == names { Some(why.clone()) } else { None })
}

pub fn install(names: &[String]) -> Result<(), String> {
    if names.is_empty() || !names.iter().all(|n| KNOWN.contains(&n.as_str())) {
        return Err(t!("Bilinmeyen paket").into());
    }
    let names = names.to_vec();
    start(names.clone(), move || run(&names))
}

pub fn start(names: Vec<String>, work: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    let mut now = STATE.lock().map_err(|_| t!("Zaten bir şey kuruluyor"))?;
    if matches!(*now, State::Installing(_)) {
        return Err(t!("Zaten bir şey kuruluyor").into());
    }
    *now = State::Installing(names.clone());
    drop(now);
    let _ = std::thread::Builder::new().name("paket".into()).spawn(move || match work() {
        Ok(()) => set(State::Done(names)),
        Err(why) => {
            log(&format!("paket: {names:?}: {why}"));
            set(State::Failed(names, why));
        }
    });
    Ok(())
}

fn words(names: &[String]) -> Vec<String> {
    let mut all: Vec<String> = ["/usr/bin/pacman", "-S", "--needed", "--noconfirm", "--noprogressbar", "--"].map(String::from).to_vec();
    all.extend(names.iter().cloned());
    all
}

fn run(names: &[String]) -> Result<(), String> {
    match as_root("adareva-paket", &t!("Adareva: program kurar ({})", names.join(", ")), &words(names)) {
        Ok((true, _)) => Ok(()),
        Ok((false, told)) => Err(why(&told)),
        Err(e) => Err(t!("Kurulamadı: systemd-run çalışmadı ({}).", e)),
    }
}

pub fn as_root(unit: &str, about: &str, command: &[String]) -> std::io::Result<(bool, String)> {
    let out = Command::new("systemd-run")
        .args(["--quiet", "--wait", "--pipe", "--collect", "--setenv=LC_ALL=C.UTF-8"])
        .args([format!("--unit={unit}"), format!("--description={about}"), "--".into()])
        .args(command)
        .env("SYSTEMD_BUS_TIMEOUT", "300")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned()))
}

fn why(told: &str) -> String {
    let error = told.lines().find_map(|l| l.trim().strip_prefix("error: "));
    let Some(error) = error else { return kos::refusal(told) };
    let low = told.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|s| low.contains(s));
    if has(&["unable to lock database"]) {
        t!("Başka bir paket işi sürüyor; o bitince yeniden dene.").into()
    } else if has(&["no servers configured", "could not find or read", "target not found", "404"]) {
        t!("Paket listesi eski ya da sunucusu yok. Önce Bakım'dan sistemi güncelle, sonra yeniden dene.").into()
    } else if has(&["failed retrieving file", "failed to retrieve", "could not resolve host", "download library error", "signature", "not enough free disk space"]) {
        isler::upgrade_advice(told).0.into()
    } else {
        t!("Kurulamadı: {}", error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(all: &[&str]) -> Vec<String> {
        all.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn only_what_adareva_can_use_is_installed_and_nothing_is_brought_up_to_date() {
        assert!(install(&[]).is_err());
        assert!(install(&s(&["android-tools", "linux"])).is_err());
        assert!(install(&s(&["--sync"])).is_err());
        let w = words(&s(&["android-tools", "android-udev"]));
        assert_eq!(w, s(&["/usr/bin/pacman", "-S", "--needed", "--noconfirm", "--noprogressbar", "--", "android-tools", "android-udev"]));
        assert_eq!(json()["durum"], "bos");
    }

    #[test]
    fn every_package_the_converter_asks_for_can_be_installed() {
        for p in crate::filee::packs::ALL.iter().flat_map(|p| p.packages()) {
            assert!(KNOWN.contains(&p), "{p}");
        }
    }

    #[test]
    fn what_went_wrong_is_said_in_plain_words() {
        assert!(why("Failed to start transient service unit: Access denied\n").contains("şifresi verilmedi"));
        assert!(why("error: failed to init transaction (unable to lock database)\n").contains("Başka bir paket işi"));
        assert!(why("hint\nerror: failed to prepare transaction (no servers configured for repository)\n").contains("Bakım"));
        assert!(why("error: target not found: spectacle\n").contains("Paket listesi eski"));
        assert!(why("error: failed retrieving file 'x' from y : Could not resolve host: y\n").contains("İnternet"));
        assert_eq!(why("error: something new\n"), "Kurulamadı: something new");
    }
}
