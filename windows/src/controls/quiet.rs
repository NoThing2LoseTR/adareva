#![allow(non_snake_case)]

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, PCWSTR, PWSTR, Result, interface};

const CLSID_QUIET_HOURS_SETTINGS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const ALL_SHOWN: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const PRIORITY_ONLY: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    fn UserSelectedProfile(&self, id: *mut PWSTR) -> HRESULT;
    fn SetUserSelectedProfile(&self, id: PCWSTR) -> HRESULT;
}

fn settings() -> Result<IQuietHoursSettings> {
    unsafe { CoCreateInstance(&CLSID_QUIET_HOURS_SETTINGS, None, CLSCTX_LOCAL_SERVER) }
}

fn profile() -> Result<String> {
    let mut id = PWSTR::null();
    unsafe {
        settings()?.UserSelectedProfile(&mut id).ok()?;
        let name = if id.is_null() { String::new() } else { id.to_string().unwrap_or_default() };
        CoTaskMemFree(Some(id.0.cast_const().cast()));
        Ok(name)
    }
}

fn holds_back(profile: &str) -> Option<bool> {
    (!profile.is_empty()).then(|| !profile.eq_ignore_ascii_case(ALL_SHOWN))
}

static ON: AtomicBool = AtomicBool::new(false);

pub fn read() -> Option<bool> {
    let on = holds_back(&profile().ok()?)?;
    ON.store(on, Ordering::Relaxed);
    Some(on)
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set(on: bool) -> Result<()> {
    let id = HSTRING::from(if on { PRIORITY_ONLY } else { ALL_SHOWN });
    unsafe { settings()?.SetUserSelectedProfile(PCWSTR(id.as_ptr())).ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_profile_but_the_open_one_holds_notifications_back() {
        assert_eq!(holds_back(ALL_SHOWN), Some(false));
        assert_eq!(holds_back(PRIORITY_ONLY), Some(true));
        assert_eq!(holds_back("Microsoft.QuietHoursProfile.AlarmsOnly"), Some(true));
        assert_eq!(holds_back(""), None);
    }

    #[test]
    #[ignore = "reads this PC's setting"]
    fn live_do_not_disturb() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        println!("{:?}", read());
    }
}
