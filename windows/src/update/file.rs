use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use super::{AT_WORK, SETUP, begin, feed, not_done, zip};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::log;
use crate::setup::install;
use crate::taskmgr::sys::file_product;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Choosing,
    Working,
    Trouble(String),
}

static NOW: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(s: State, app: &EventSender) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = s;
    app.send(AppEvent::FileUpdate);
}

pub fn choose(app: EventSender) {
    if matches!(state(), State::Choosing | State::Working) {
        return;
    }
    set(State::Choosing, &app);
    let to = app.clone();
    let begun = std::thread::Builder::new().name("update-file".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let end = match crate::backup::pick_one("*.zip;*.exe") {
            None => State::Idle,
            Some(file) => put(&file, &to).map_or_else(State::Trouble, |_| State::Idle),
        };
        set(end, &to);
    });
    if let Err(e) = begun {
        log::debug(&format!("update: {e}"));
        set(State::Idle, &app);
    }
}

fn setup_of(file: &Path) -> Result<(PathBuf, std::fs::File, String), String> {
    let none = || tr("There is no Adareva setup in this file").to_string();
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if size > u64::from(feed::MAX_SIZE) {
        return Err(none());
    }
    let program = zip::program(std::fs::read(file).map_err(|e| e.to_string())?, feed::MAX_SIZE as usize).ok_or_else(none)?;
    let (setup, held) = install::stage_temp(SETUP, &program).map_err(|e| e.to_string())?;
    let version = file_product(&setup.to_string_lossy()).filter(|(name, _)| name == "Adareva").ok_or_else(none)?.1;
    match feed::compare(&version, env!("ADAREVA_VERSION")) {
        None => Err(none()),
        Some(std::cmp::Ordering::Greater) => Ok((setup, held, version)),
        Some(_) => Err(trf("The version in this file ({}) isn't newer", &[&version])),
    }
}

fn zone(file: &Path) -> PathBuf {
    let mut name: OsString = file.into();
    name.push(":Zone.Identifier");
    name.into()
}

fn put(file: &Path, app: &EventSender) -> Result<(), String> {
    let (setup, _held, version) = setup_of(file)?;
    if let Ok(from) = std::fs::read(zone(file)) {
        std::fs::write(zone(&setup), from).map_err(|e| e.to_string())?;
    }
    if AT_WORK.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let done = begin(&version).and_then(|dir| start(&setup, &dir));
    match done {
        Ok(Some(running)) => {
            log::debug(&format!("update: {version} from a file"));
            set(State::Working, app);
            unsafe {
                WaitForSingleObject(running, INFINITE);
                let _ = CloseHandle(running);
            }
            not_done(&version, true);
            Err(tr("The update couldn't be put in place. Nothing has changed.").into())
        }
        Ok(None) => {
            not_done(&version, false);
            Ok(())
        }
        Err(e) => {
            not_done(&version, false);
            Err(e)
        }
    }
}

fn start(setup: &Path, dir: &Path) -> Result<Option<HANDLE>, String> {
    let dir = dir.to_string_lossy();
    let words = HSTRING::from(format!("{} \"{dir}{}\"", crate::setup::UPDATE, if dir.ends_with('\\') { "\\" } else { "" }));
    let (file, home) = (HSTRING::from(setup), HSTRING::from(setup.parent().ok_or("no folder")?));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(words.as_ptr()),
        lpDirectory: PCWSTR(home.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) if !info.hProcess.is_invalid() => Ok(Some(info.hProcess)),
        Ok(()) => Ok(None),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
        Err(e) => Err(e.message()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_adareva_is_taken() {
        let file = |name: &str, bytes: &[u8]| {
            let f = std::env::temp_dir().join(format!("adareva-file-{}-{name}", std::process::id()));
            std::fs::write(&f, bytes).unwrap();
            f
        };
        let says = |f: &Path| setup_of(f).map(|(_, _, v)| v).unwrap_err();
        let none = "There is no Adareva setup in this file";
        for (name, bytes) in [("a.zip", &b"PK\x05\x06"[..]), ("b.zip", b""), ("c.exe", b"MZ and nothing else")] {
            let f = file(name, bytes);
            assert_eq!(says(&f), none, "{name}");
            let _ = std::fs::remove_file(f);
        }
        assert!(!says(Path::new(r"C:\no such file.zip")).is_empty());
        install::clear_staged();
    }

    #[test]
    #[ignore = "needs a setup"]
    fn a_real_setup_is_known_by_its_name_and_version() {
        let file = std::env::var_os("NP_SETUP").expect("NP_SETUP");
        let why = setup_of(Path::new(&file)).map(|(_, _, v)| v).unwrap_err();
        assert!(why.starts_with("The version in this file ("), "{why}");
        println!("{why}");
        install::clear_staged();
    }

    #[test]
    fn the_mark_of_the_internet_belongs_to_the_file() {
        assert_eq!(zone(Path::new(r"C:\D\a b.zip")), Path::new(r"C:\D\a b.zip:Zone.Identifier"));
    }
}
