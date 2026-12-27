use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{FOLDERID_System, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

pub fn as_explorer(exe: &Path) -> io::Result<()> {
    let (file, dir) = (HSTRING::from(exe), HSTRING::from(folder(exe)));
    let opened = std::thread::spawn(move || {
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut info = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: w!("open"),
                lpFile: PCWSTR(file.as_ptr()),
                lpDirectory: PCWSTR(dir.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let done = ShellExecuteExW(&mut info).map_err(|e| io::Error::other(e.to_string()));
            if com.is_ok() {
                CoUninitialize();
            }
            done
        }
    });
    opened.join().unwrap_or_else(|_| Err(io::Error::other("?")))
}

pub fn by_command_line(exe: &Path) -> io::Result<()> {
    let cmd = command_line().ok_or(io::ErrorKind::NotFound)?;
    let done = Command::new(cmd).raw_arg(words(exe)).current_dir(folder(exe)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).status()?;
    if done.success() { Ok(()) } else { Err(io::Error::other(format!("cmd: {done}"))) }
}

fn folder(exe: &Path) -> &Path {
    exe.parent().unwrap_or(exe)
}

pub fn command_line() -> Option<PathBuf> {
    let exe = crate::setup::install::known(&FOLDERID_System)?.join("cmd.exe");
    exe.is_file().then_some(exe)
}

pub fn words(exe: &Path) -> String {
    format!(r#"/d /c start "" "{}""#, exe.to_string_lossy())
}

pub fn only_as_explorer(exe: &Path) -> bool {
    std::fs::read(exe).is_ok_and(|b| asks(&b))
}

fn asks(file: &[u8]) -> bool {
    const WORD: &[u8] = b"uiAccess";
    file.windows(WORD.len()).enumerate().filter(|(_, w)| *w == WORD).any(|(i, _)| {
        let after = &file[i + WORD.len()..file.len().min(i + WORD.len() + 12)];
        after.trim_ascii_start().starts_with(b"=") && after.windows(4).any(|w| w.eq_ignore_ascii_case(b"true"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_asks_for_uiaccess_is_known() {
        assert!(asks(br#"MZ..<requestedExecutionLevel level="requireAdministrator" uiAccess="true"></requestedExecutionLevel>"#));
        assert!(asks(b"MZ uiAccess = 'True'/>") && asks(br#"uiAccess="false" uiAccess="true""#));
        assert!(!asks(br#"MZ..<requestedExecutionLevel level="requireAdministrator" uiAccess="false"/> true"#));
        assert!(!asks(b"MZ") && !asks(b"uiAccess") && !asks(b""));
        assert!(!only_as_explorer(Path::new(r"C:\there is no such file.exe")));
    }

    #[test]
    fn the_command_line_opens_it_by_its_whole_name() {
        assert_eq!(words(Path::new(r"C:\Program Files\HWiNFO64\HWiNFO64.exe")), r#"/d /c start "" "C:\Program Files\HWiNFO64\HWiNFO64.exe""#);
        assert!(command_line().is_some_and(|c| c.is_absolute()));
    }
}
