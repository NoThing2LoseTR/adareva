use std::time::{Duration, Instant};

use windows::Win32::Graphics::Gdi::{DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::core::PCWSTR;

pub const SIGN_IN: &str = "--startup";

const LEAST: Duration = Duration::from_secs(15);
const STILL: Duration = Duration::from_secs(6);
const MOST: Duration = Duration::from_secs(45);
const LOOK_EVERY: Duration = Duration::from_secs(1);

fn may_start(waited: Duration, unchanged: Duration) -> bool {
    waited >= MOST || (waited >= LEAST && unchanged >= STILL)
}

pub fn let_screens_settle(args: &[String]) {
    if !args.iter().any(|a| a == SIGN_IN) || !on_energy_saver() {
        return;
    }
    let start = Instant::now();
    let (mut seen, mut changed) = (screens(), start);
    while !may_start(start.elapsed(), changed.elapsed()) {
        std::thread::sleep(LOOK_EVERY);
        let now = screens();
        if now != seen {
            (seen, changed) = (now, Instant::now());
        }
    }
    crate::log::debug(&format!("start: on energy saver, waited {} s for the screens", start.elapsed().as_secs()));
}

fn on_energy_saver() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.SystemStatusFlag == 1
}

fn screens() -> Vec<(Vec<u16>, u32, [u32; 3])> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(None, i, &mut d, 0) }.as_bool() {
            break;
        }
        let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let on = unsafe { EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m) }.as_bool();
        let mode = if on { [m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency] } else { [0; 3] };
        out.push((d.DeviceID.to_vec(), d.StateFlags.0, mode));
    }
    out
}

pub fn opens_settings(args: &[String], already_running: bool) -> bool {
    args.iter().any(|a| a == "--settings") || (already_running && !args.iter().any(|a| a == SIGN_IN))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shows(args: &[&str], running: bool) -> bool {
        opens_settings(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), running)
    }

    #[test]
    fn the_start_waits_for_the_screens_but_not_for_ever() {
        let s = Duration::from_secs;
        assert!(!may_start(s(5), s(5)), "the reporter's froze about ten seconds in");
        assert!(may_start(s(15), s(15)));
        assert!(!may_start(s(20), s(2)), "the screen has just changed");
        assert!(may_start(s(26), s(6)));
        assert!(may_start(s(45), s(0)), "one that keeps changing doesn't keep the app away");
    }

    #[test]
    fn a_start_by_hand_never_waits_and_the_screens_can_be_read() {
        let start = Instant::now();
        let_screens_settle(&["adareva.exe".into(), "--settings".into()]);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(screens(), screens(), "nothing changes by itself");
    }

    #[test]
    fn sign_in_is_quiet_for_both_first_and_second_instance() {
        assert!(!shows(&[SIGN_IN], false));
        assert!(!shows(&[SIGN_IN], true));
    }

    #[test]
    fn a_manual_relaunch_opens_settings_but_a_plain_first_launch_does_not() {
        assert!(!shows(&[], false));
        assert!(shows(&[], true));
        assert!(shows(&["--startup-notes"], true));
    }

    #[test]
    fn an_explicit_settings_request_always_wins() {
        for running in [false, true] {
            assert!(shows(&["--settings"], running));
            assert!(shows(&[SIGN_IN, "--settings"], running));
        }
    }
}
