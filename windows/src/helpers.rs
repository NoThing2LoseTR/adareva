use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::i18n::{tr, trf};
use crate::log;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    Hwinfo,
    Adb,
    Ffmpeg,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Getting {
    #[default]
    No,
    Now,
    Done,
    Failed(String),
}

const MOST: Duration = Duration::from_secs(20 * 60);
const THERE_ALREADY: [i32; 2] = [0x8A15_002B_u32 as i32, 0x8A15_0061_u32 as i32];
const REFUSED: [i32; 3] = [0x8A15_010C_u32 as i32, 1223, 1602];

static STATES: Mutex<[Getting; 3]> = Mutex::new([Getting::No, Getting::No, Getting::No]);

impl Helper {
    fn id(self) -> &'static str {
        match self {
            Helper::Hwinfo => "REALiX.HWiNFO",
            Helper::Adb => "Google.PlatformTools",
            Helper::Ffmpeg => "Gyan.FFmpeg",
        }
    }

    pub fn page(self) -> &'static str {
        match self {
            Helper::Hwinfo => "https://www.hwinfo.com/download/",
            Helper::Adb => "https://developer.android.com/tools/releases/platform-tools",
            Helper::Ffmpeg => "https://www.gyan.dev/ffmpeg/builds/",
        }
    }

    pub fn is_here(self) -> bool {
        match self {
            Helper::Hwinfo => hwinfo().is_some(),
            Helper::Adb => crate::sensors::usb::find_adb().is_some(),
            Helper::Ffmpeg => crate::wallpaper::video::optimize::ffmpeg().is_some(),
        }
    }
}

pub fn state(h: Helper) -> Getting {
    STATES.lock().map(|s| s[h as usize].clone()).unwrap_or_default()
}

fn note(h: Helper, now: Getting) {
    if let Ok(mut s) = STATES.lock() {
        s[h as usize] = now;
    }
}

pub fn get(h: Helper, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    if state(h) == Getting::Now {
        return;
    }
    let Some(winget) = winget() else {
        crate::controls::system::open(h.page());
        return;
    };
    note(h, Getting::Now);
    let started = std::thread::Builder::new().name("helper".into()).spawn(move || {
        let r = match run(&winget, h) {
            _ if h.is_here() => Ok(()),
            Ok(code) => Err(why(code)),
            Err(e) => Err(e.to_string()),
        };
        log::debug(&format!("{}: {r:?}", h.id()));
        note(h, r.as_ref().map_or_else(|e| Getting::Failed(e.clone()), |()| Getting::Done));
        done(r);
    });
    if let Err(e) = started {
        note(h, Getting::Failed(e.to_string()));
    }
}

fn winget() -> Option<PathBuf> {
    let exe = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\WindowsApps\winget.exe");
    exe.symlink_metadata().is_ok().then_some(exe)
}

fn words(h: Helper) -> [&'static str; 10] {
    ["install", "--id", h.id(), "--exact", "--source", "winget", "--silent", "--disable-interactivity", "--accept-source-agreements", "--accept-package-agreements"]
}

fn run(winget: &Path, h: Helper) -> io::Result<Option<i32>> {
    let mut child = Command::new(winget).args(words(h)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn()?;
    let until = Instant::now() + MOST;
    loop {
        match child.try_wait()? {
            Some(status) => return Ok(status.code()),
            None if Instant::now() < until => std::thread::sleep(Duration::from_millis(250)),
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
        }
    }
}

fn why(code: Option<i32>) -> String {
    match code {
        Some(c) if REFUSED.contains(&c) => tr("Permission wasn't given").into(),
        Some(c) if c == 0 || THERE_ALREADY.contains(&c) => tr("It was installed, but isn't found. Restart Adareva.").into(),
        Some(c) => trf("winget couldn't install it ({}). Is there an internet connection?", &[&format!("{:#x}", c as u32)]),
        None => tr("It took too long").into(),
    }
}

pub fn hwinfo() -> Option<PathBuf> {
    crate::sensors::arrange::program()
}

pub fn start_hwinfo() -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    if crate::sensors::arrange::start_by_task() {
        return true;
    }
    let Some(exe) = hwinfo() else { return false };
    let dir = exe.parent().map(HSTRING::from).unwrap_or_default();
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(exe.as_path()), None, &dir, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_asked_for_by_its_own_name_and_nothing_waits_for_an_answer() {
        for (h, id) in [(Helper::Hwinfo, "REALiX.HWiNFO"), (Helper::Adb, "Google.PlatformTools"), (Helper::Ffmpeg, "Gyan.FFmpeg")] {
            let w = words(h);
            assert_eq!(w[1..4], ["--id", id, "--exact"]);
            assert!(w.contains(&"--disable-interactivity") && w.contains(&"--accept-package-agreements"));
            assert!(h.page().starts_with("https://"));
            assert_eq!(state(h), Getting::No);
        }
    }

    #[test]
    fn why_it_failed_is_said_in_plain_words() {
        assert_eq!(why(Some(1602)), "Permission wasn't given");
        assert!(why(Some(-1_978_335_189)).starts_with("It was installed"), "{}", why(Some(-1_978_335_189)));
        assert!(why(Some(-2_147_012_867)).contains("0x80072efd"));
        assert_eq!(why(None), "It took too long");
    }
}
