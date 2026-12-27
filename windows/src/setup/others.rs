use std::path::{Path, PathBuf};

use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY, RegGetValueW};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{Error, HRESULT, HSTRING, PCWSTR, Result};

use crate::i18n::{tr, trf};
use crate::log;
use crate::tools::filee::engine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Other {
    EarTrumpet,
    Filee,
}

impl Other {
    pub fn name(self) -> &'static str {
        match self {
            Other::EarTrumpet => "EarTrumpet",
            Other::Filee => "Filee",
        }
    }

    pub fn instead(self) -> &'static str {
        match self {
            Other::EarTrumpet => tr("Each app's volume is in Adareva's Quick Controls"),
            Other::Filee => tr("Its converter is inside Adareva: drag files onto the island"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum How {
    Package(String),
    Program { exe: String, with: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub what: Other,
    how: How,
}

#[cfg(test)]
impl Found {
    pub fn made_up(what: Other) -> Found {
        Found { what, how: How::Package(String::new()) }
    }
}

const FILEE_KEYS: [&str; 2] = ["{C8686E06-8327-40A2-B0F7-3DEDD61D9248}_is1", "Filee"];
const LIMIT_MS: u32 = 5 * 60_000;
const DECLINED: u32 = 2;

pub fn find() -> Vec<Found> {
    if !crate::brand::TAKES_OVER {
        return Vec::new();
    }
    let trumpet = ear_trumpet().map(|p| Found { what: Other::EarTrumpet, how: How::Package(p) });
    let filee = filee().map(|(exe, with)| Found { what: Other::Filee, how: How::Program { exe, with } });
    trumpet.into_iter().chain(filee).collect()
}

fn ear_trumpet() -> Option<String> {
    let all = PackageManager::new().and_then(|m| m.FindPackagesByUserSecurityId(&HSTRING::new())).ok()?;
    all.into_iter().filter_map(|p| p.Id().ok()).find(|id| id.Name().is_ok_and(|n| is_trumpet(&n.to_string_lossy()))).and_then(|id| id.FullName().ok()).map(|n| n.to_string_lossy())
}

fn is_trumpet(name: &str) -> bool {
    name.rsplit('.').next().is_some_and(|n| n.eq_ignore_ascii_case("EarTrumpet"))
}

fn text(root: HKEY, key: &str, name: &str, view: REG_ROUTINE_FLAGS) -> Option<String> {
    let path = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{key}");
    let mut buf = [0u16; 2048];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_SZ | view, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    let n = buf.iter().position(|c| *c == 0)?;
    (r.is_ok() && n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

fn filee() -> Option<(String, String)> {
    let places = [(HKEY_CURRENT_USER, REG_ROUTINE_FLAGS(0)), (HKEY_LOCAL_MACHINE, RRF_SUBKEY_WOW6464KEY), (HKEY_LOCAL_MACHINE, RRF_SUBKEY_WOW6432KEY)];
    for (root, view) in places {
        for key in FILEE_KEYS {
            let ours = text(root, key, "DisplayName", view).is_some_and(|n| n.starts_with("Filee"));
            let line = text(root, key, "QuietUninstallString", view).or_else(|| text(root, key, "UninstallString", view)).filter(|_| ours);
            if let Some((exe, with)) = line.as_deref().and_then(parted).filter(|(exe, _)| Path::new(exe).is_file()) {
                return Some((exe, with));
            }
        }
    }
    None
}

fn parted(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let (exe, rest) = match line.strip_prefix('"') {
        Some(l) => l.split_once('"')?,
        None => {
            let end = line.to_ascii_lowercase().find(".exe")? + 4;
            line.split_at(end)
        }
    };
    (!exe.is_empty()).then(|| (exe.to_string(), rest.trim().to_string()))
}

pub fn remove(found: &Found, adareva: &Path) -> std::result::Result<(), String> {
    let name = found.what.name();
    let mut moved = Vec::new();
    let done = match &found.how {
        How::Package(full) => PackageManager::new().and_then(|m| m.RemovePackageAsync(&HSTRING::from(full))?.join()).and_then(|r| {
            let code = r.ExtendedErrorCode().unwrap_or_default();
            code.ok().map_err(|_| Error::new(code, r.ErrorText().unwrap_or_default().to_string_lossy()))
        }),
        How::Program { exe, with } => {
            if found.what == Other::Filee {
                moved = keep_packs(adareva);
            }
            run(exe, with)
        }
    };
    let Err(e) = done else { return Ok(()) };
    log::debug(&format!("setup: {name} not removed: {e}"));
    if !find().iter().any(|f| f.what == found.what) {
        return Ok(());
    }
    for (there, here) in moved {
        let _ = std::fs::rename(here, there);
    }
    Err(match e.code() == ERROR_CANCELLED.to_hresult() {
        true => trf("{} is still there: permission wasn't given.", &[&name]),
        false => trf("{} couldn't be removed; it can be removed in Windows Settings, under Installed apps.", &[&name]),
    })
}

fn run(exe: &str, with: &str) -> Result<()> {
    let (file, args) = (HSTRING::from(exe), HSTRING::from(with));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info)?;
        let ended = WaitForSingleObject(info.hProcess, LIMIT_MS) == WAIT_OBJECT_0;
        let mut code = 1u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        match (ended, code) {
            (true, 0) => Ok(()),
            (true, DECLINED) => Err(Error::from(ERROR_CANCELLED.to_hresult())),
            (true, c) => Err(Error::new(HRESULT(-1), format!("exit code {c}"))),
            (false, _) => Err(Error::new(HRESULT(-1), "still running")),
        }
    }
}

fn its_packs() -> Option<PathBuf> {
    super::install::known(&FOLDERID_LocalAppData).map(|d| d.join("Filee").join("engines")).filter(|d| d.is_dir())
}

fn keep_packs(adareva: &Path) -> Vec<(PathBuf, PathBuf)> {
    its_packs().map(|from| move_packs(&from, &engine::packs_in(adareva))).unwrap_or_default()
}

fn move_packs(from: &Path, to: &Path) -> Vec<(PathBuf, PathBuf)> {
    let _ = std::fs::create_dir_all(to);
    let Ok(all) = std::fs::read_dir(from) else { return Vec::new() };
    let pairs = all.flatten().map(|one| (one.path(), to.join(one.file_name())));
    pairs.filter(|(old, new)| !new.exists() && std::fs::rename(old, new).is_ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ear_trumpet_is_known_by_its_package() {
        assert!(is_trumpet("40459File-New-Project.EarTrumpet") && is_trumpet("EarTrumpet"));
        assert!(!is_trumpet("Microsoft.WindowsTerminal") && !is_trumpet("Someone.EarTrumpetSkins"));
    }

    #[test]
    fn an_uninstall_line_is_a_program_and_its_words() {
        let p = |l: &str| parted(l).map(|(a, b)| format!("{a}|{b}"));
        assert_eq!(p(r#""C:\Program Files\Filee\uninstall.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"#).as_deref(), Some(r"C:\Program Files\Filee\uninstall.exe|/VERYSILENT /SUPPRESSMSGBOXES /NORESTART"));
        assert_eq!(p(r"C:\Users\B\AppData\Local\Filee\Update.exe --uninstall -s").as_deref(), Some(r"C:\Users\B\AppData\Local\Filee\Update.exe|--uninstall -s"));
        assert_eq!(p(r#""C:\x.exe""#).as_deref(), Some(r"C:\x.exe|"));
        assert_eq!((p(""), p("\"\" /S"), p("MsiExec /X{1}")), (None, None, None));
    }

    #[test]
    fn what_filee_fetched_goes_along_and_what_is_there_stays() {
        let root = std::env::temp_dir().join(format!("np-others-{}", std::process::id()));
        let (from, to) = (root.join("Filee").join("engines"), root.join("Adareva").join("engines"));
        for d in [from.join("ffmpeg"), from.join("pandoc"), to.join("pandoc")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(from.join("ffmpeg").join("ffmpeg.exe"), b"x").unwrap();
        assert_eq!(move_packs(&from, &to), [(from.join("ffmpeg"), to.join("ffmpeg"))]);
        assert!(to.join("ffmpeg").join("ffmpeg.exe").is_file() && !from.join("ffmpeg").exists());
        assert!(from.join("pandoc").is_dir(), "there already: not touched");
        assert!(move_packs(&root.join("none"), &to).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
