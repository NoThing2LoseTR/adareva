pub mod extra;
pub mod identity;
pub mod install;
pub mod old;
pub mod others;
pub mod wall;
pub mod window;

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};

use crate::log;

pub const UPDATE: &str = "--update";
pub const INSTALL_TO: &str = "--install-to";
pub const UNINSTALL: &str = "--uninstall";
pub const UNINSTALL_FROM: &str = "--uninstall-from";
pub const TRUST: &str = "--trust";
pub const UNTRUST: &str = "--untrust";
pub const LET_IN: &str = "--let-in";

#[derive(Debug, PartialEq)]
pub enum Job {
    Install,
    InstallTo(PathBuf),
    Update(PathBuf),
    Uninstall,
    UninstallFrom(PathBuf),
    Trust(bool),
    LetIn,
}

pub fn job(exe: &Path, args: &[String]) -> Option<Job> {
    if crate::store::STORE {
        return None;
    }
    let folder = || args.get(1).map(PathBuf::from).filter(|p| p.is_absolute());
    match args.first().map(String::as_str) {
        Some(UPDATE) => folder().map(Job::Update),
        Some(INSTALL_TO) => folder().map(Job::InstallTo),
        Some(UNINSTALL) => Some(Job::Uninstall),
        Some(UNINSTALL_FROM) => folder().map(Job::UninstallFrom),
        Some(TRUST) => Some(Job::Trust(true)),
        Some(UNTRUST) => Some(Job::Trust(false)),
        Some(LET_IN) => Some(Job::LetIn),
        Some(_) => None,
        None => exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup")).then_some(Job::Install),
    }
}

pub fn run(job: Job) -> i32 {
    if let Err(e) = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } {
        log::debug(&format!("setup: {e}"));
        return 1;
    }
    if !matches!(job, Job::Install | Job::UninstallFrom(_)) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }
    let done = match job {
        Job::Install => window::show(window::Page::install()),
        Job::UninstallFrom(dir) => window::show(window::Page::remove(dir)),
        Job::InstallTo(dir) => install::install(&dir, false, false, &|| ()).map(|_| ()),
        Job::Update(dir) => install::update(&dir),
        Job::Uninstall => install::leave_and_uninstall(),
        Job::Trust(on) => {
            let done = identity::trust(on).map_err(|e| e.to_string());
            old::firewall(!on);
            if !on {
                crate::sensors::arrange::forget_task();
            }
            done
        }
        Job::LetIn => wall::let_in().map_err(|e| e.to_string()),
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            log::debug(&format!("setup: {e}"));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(exe: &str, args: &[&str]) -> Option<Job> {
        job(Path::new(exe), &args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    #[cfg_attr(feature = "store", ignore = "the Store sets it up")]
    fn the_download_installs_and_the_copy_is_the_app() {
        assert_eq!(asked(r"C:\D\Adareva-Setup.exe", &[]), Some(Job::Install));
        assert_eq!(asked(r"C:\D\adareva-setup (2).exe", &[]), Some(Job::Install));
        assert_eq!(asked(r"C:\Setup\adareva.exe", &[]), None);
        assert_eq!(asked(r"C:\P\adareva.exe", &["--settings"]), None);
    }

    #[test]
    #[cfg_attr(feature = "store", ignore = "the Store sets it up")]
    fn folders_must_be_whole_paths() {
        assert_eq!(asked(r"C:\T\Adareva-Setup.exe", &[UPDATE, r"D:\P"]), Some(Job::Update(r"D:\P".into())));
        assert_eq!(asked(r"C:\T\Adareva-Setup.exe", &[UPDATE]), None);
        assert_eq!(asked(r"C:\T\Adareva-Setup.exe", &[UNINSTALL_FROM, "P"]), None);
        assert_eq!(asked(r"C:\T\Adareva-Setup.exe", &[TRUST]), Some(Job::Trust(true)));
        assert_eq!(asked(r"C:\P\adareva.exe", &[LET_IN]), Some(Job::LetIn));
    }
}
