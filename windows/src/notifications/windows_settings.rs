use windows::core::{HSTRING, PCWSTR, w};

use crate::controls::registry::read_number;

const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Allowed {
    Nothing,
    ListOnly,
    Banner,
}

pub fn allowed(all: Option<u32>, app: Option<u32>, banner: Option<u32>) -> Allowed {
    let off = |v: Option<u32>| v == Some(0);
    if off(all) || off(app) {
        Allowed::Nothing
    } else if off(banner) {
        Allowed::ListOnly
    } else {
        Allowed::Banner
    }
}

pub fn pops(allowed: Allowed, without_banners: bool) -> bool {
    allowed == Allowed::Banner || (without_banners && allowed == Allowed::ListOnly)
}

pub fn for_app(aumid: &str) -> Allowed {
    let all = number(&HSTRING::from(SETTINGS), w!("NOC_GLOBAL_SETTING_TOASTS_ENABLED"));
    if !crate::taskbar::pins::valid_app_id(aumid) {
        return allowed(all, None, None);
    }
    let key = HSTRING::from(format!(r"{SETTINGS}\{aumid}"));
    allowed(all, number(&key, w!("Enabled")), number(&key, w!("ShowBanner")))
}

fn number(key: &HSTRING, name: PCWSTR) -> Option<u32> {
    read_number(PCWSTR(key.as_ptr()), name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_turned_off_in_windows_shows_nothing() {
        assert_eq!(allowed(None, Some(0), None), Allowed::Nothing);
        assert_eq!(allowed(Some(0), Some(1), Some(1)), Allowed::Nothing, "all notifications off");
    }

    #[test]
    fn banners_off_keeps_it_in_the_list_only() {
        assert_eq!(allowed(None, None, Some(0)), Allowed::ListOnly);
    }

    #[test]
    fn with_banners_off_in_windows_it_pops_up_only_when_asked_to() {
        assert!(pops(Allowed::Banner, false));
        assert!(!pops(Allowed::ListOnly, false));
        assert!(pops(Allowed::ListOnly, true));
        assert!(!pops(Allowed::Nothing, true), "turned off in Windows stays off");
    }

    #[test]
    fn values_that_are_not_there_are_on() {
        assert_eq!(allowed(None, None, None), Allowed::Banner);
        assert_eq!(allowed(Some(1), Some(1), Some(1)), Allowed::Banner);
    }
}
