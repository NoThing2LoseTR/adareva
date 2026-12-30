#![windows_subsystem = "windows"]
#![allow(dead_code)]

#[macro_use]
mod i18n;
mod ai;
mod app;
mod apps;
mod autostart;
mod backup;
#[cfg(test)]
mod bent;
mod brand;
mod clocks;
mod calendar;
mod clipboard;
mod controls;
mod crash;
mod diary;
mod notes;
mod notifications;
mod config;
mod events;
mod footprint;
mod guides;
mod helpers;
mod kept;
mod launch;
mod layout;
#[cfg(target_env = "gnu")]
mod loadconfig;
mod log;
mod mode;
mod monitors;
mod music;
mod net;
mod panels;
mod sensors;
mod settings;
mod shelf;
mod setup;
mod store;
mod support;
mod taskbar;
mod popups;
mod power;
mod presence;
mod preview;
mod records;
mod render;
mod screentime;
mod scrub;
mod search;
mod taskmgr;
mod todo;
mod tools;
mod ui;
mod update;
mod upkeep;
mod wallpaper;
mod widgets;
mod window;
mod winver;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, FindWindowW, GetMessageW, MSG, PostMessageW, TranslateMessage};
use windows::System::DispatcherQueueController;
use windows::core::{Result, w};

fn main() {
    if let Err(e) = run() {
        log::debug(&format!("fatal: {e}"));
        crash::note(&format!("start: {:#010x}", e.code().0));
        leave(1);
    }
    leave(0);
}

fn leave(code: i32) -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code as u32);
    }
    std::process::exit(code)
}

pub fn ui_thread() -> Result<DispatcherQueueController> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        windows::Win32::System::Ole::OleInitialize(None)?;
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pid) = taskbar::watchdog::watchdog_pid(&args) {
        taskbar::watchdog::run(pid);
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == upkeep::helper::UPKEEP) {
        leave(upkeep::helper::main(&args[1..]));
    }
    if args.get(1).is_some_and(|a| a == sensors::arrange::WORD) {
        leave(sensors::arrange::main(&args[1..]));
    }
    i18n::apply(&app::load_startup_config().0.general.language);
    let exe_path = std::env::current_exe().unwrap_or_default();
    if let Some(mode) = wallpaper::video::saver::mode(&exe_path, &args[1.min(args.len())..]) {
        leave(wallpaper::video::saver::run(mode));
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let args = &args[1.min(args.len())..];
    if let Some(job) = setup::job(&exe, args) {
        leave(setup::run(job));
    }
    crash::watch();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let _ = std::env::set_current_dir(home);
    }
    launch::let_screens_settle(args);
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\Adareva.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if launch::opens_settings(args, true)
                && let Ok(existing) = FindWindowW(window::overlay::CLASS_NAME, None)
            {
                let _ = PostMessageW(Some(existing), events::WM_APP_SHOW, WPARAM(1), LPARAM(0));
            }
            return Ok(());
        }

        if update::gives_way() {
            let _ = CloseHandle(mutex);
            let dir = exe.parent().unwrap_or(&exe);
            if let Err(e) = setup::install::start(dir) {
                log::debug(&format!("update: {e}"));
            }
            return Ok(());
        }

        let first = !config::config_path().exists();

        update::look_back(first);

        if backup::finish() {
            i18n::apply(&app::load_startup_config().0.general.language);
        }

        config::look::adopt();

        let (cfg, cfg_err) = app::load_startup_config();
        if !taskbar::takes_over(&cfg.taskbar) {
            taskbar::explorer::recover_at_startup();
        }
        store::come_back_after_updates();
        let _queue = ui_thread()?;

        let hwnd = window::overlay::create()?;
        let (tx, rx) = events::EventSender::new(hwnd);
        if let Some(e) = cfg_err {
            log::debug(&e.to_string());
        }
        let app = app::App::new(cfg, tx, rx, mutex)?;
        window::overlay::attach(hwnd, Box::new(app));
        if launch::opens_settings(args, false) || first {
            let _ = PostMessageW(Some(hwnd), events::WM_APP_SHOW, WPARAM(1), LPARAM(if first { events::FIRST_STEPS } else { 0 }));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        update::proven();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "NP_LEFT";

    struct Kept;

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = std::fs::write(std::env::var_os(FILE).unwrap(), "");
        }
    }

    thread_local! {
        static KEPT: std::cell::RefCell<Option<Kept>> = const { std::cell::RefCell::new(None) };
    }

    #[test]
    #[ignore = "ends the program"]
    fn a_program_that_leaves() {
        use std::io::Write;
        if std::env::var_os(FILE).is_none() {
            return;
        }
        KEPT.set(Some(Kept));
        write!(std::io::stdout(), "said last").unwrap();
        if std::env::var_os("NP_USUAL").is_some() { std::process::exit(7) } else { leave(7) }
    }

    #[test]
    fn it_ends_at_once_with_nothing_run_after_it() {
        let file = std::env::temp_dir().join(format!("adareva-left-{}", std::process::id()));
        let ends = |usual: bool| {
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.args(["tests::a_program_that_leaves", "--exact", "--ignored", "--nocapture"]).env(FILE, &file);
            if usual {
                c.env("NP_USUAL", "1");
            }
            let out = c.output().unwrap();
            assert!(String::from_utf8_lossy(&out.stdout).contains("said last"), "usual: {usual}");
            (out.status.code(), std::fs::remove_file(&file).is_ok())
        };
        assert_eq!(ends(true), (Some(7), true), "on the usual way out it is let go of, too late");
        assert_eq!(ends(false), (Some(7), false));
    }
}
