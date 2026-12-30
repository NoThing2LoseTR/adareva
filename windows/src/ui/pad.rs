use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, GetRawInputDeviceInfoW, GetRawInputDeviceList, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE, RAWINPUTDEVICELIST, RID_DEVICE_INFO, RIDI_DEVICEINFO, RIM_TYPEHID,
};
use windows::core::w;

use crate::controls::registry::read_number;
use crate::log;

const NOTCH: i32 = 120;
const SWIPE_MS: u64 = 400;
const SLOWER: i32 = 2;

#[derive(Default)]
pub struct Sideways {
    last: Option<(u64, bool)>,
    rest: i32,
}

impl Sideways {
    pub fn along(&mut self, delta: i32, now: u64) -> i32 {
        self.turned(delta, now, from_touchpad(), || (from_touchpad() || is_there()).then(windows_turns_it))
    }

    fn turned(&mut self, delta: i32, now: u64, touchpad: bool, turns: impl FnOnce() -> Option<bool>) -> i32 {
        let going = self.last.filter(|(at, _)| now.saturating_sub(*at) < SWIPE_MS);
        if !touchpad && delta % NOTCH == 0 && going.is_none() {
            return delta;
        }
        let Some(turned) = going.map_or_else(turns, |(_, turned)| Some(turned)) else { return delta };
        if going.is_none() {
            self.rest = 0;
            log::debug(&format!("touchpad: sideways {delta}, said to be one: {touchpad}, turned round: {turned}"));
        }
        self.last = Some((now, turned));
        self.rest += if turned { -delta } else { delta };
        let steps = self.rest / SLOWER;
        self.rest %= SLOWER;
        steps
    }
}

fn from_touchpad() -> bool {
    let mut from = INPUT_MESSAGE_SOURCE::default();
    unsafe { GetCurrentInputMessageSource(&mut from) }.is_ok() && from.deviceType == IMDT_TOUCHPAD
}

fn is_there() -> bool {
    const TOUCHPAD: (u16, u16) = (0x0D, 0x05);
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    unsafe {
        if GetRawInputDeviceList(None, &mut count, size) == u32::MAX || count == 0 {
            return false;
        }
        let mut all = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let got = GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut count, size);
        if got == u32::MAX {
            return false;
        }
        all.iter().take(got as usize).filter(|d| d.dwType == RIM_TYPEHID).any(|d| {
            let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
            let mut room = info.cbSize;
            let said = GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some((&raw mut info).cast()), &mut room);
            said != u32::MAX && said > 0 && (info.Anonymous.hid.usUsagePage, info.Anonymous.hid.usUsage) == TOUCHPAD
        })
    }
}

fn windows_turns_it() -> bool {
    read_number(w!(r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad"), w!("ScrollDirection")).unwrap_or(0) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_wheel_goes_the_way_it_is_tilted() {
        let mut s = Sideways::default();
        assert_eq!(s.turned(120, 0, false, || Some(true)), 120);
        assert_eq!(s.turned(-240, 5_000, false, || Some(true)), -240);
        for at in [10_000, 10_010] {
            assert_eq!(s.turned(15, at, false, || None), 15);
        }
        is_there();
    }

    #[test]
    fn a_touchpad_goes_the_way_the_fingers_go() {
        let mut s = Sideways::default();
        let steps: Vec<i32> = [-13, -120, -40].iter().zip([0, 10, 20]).map(|(d, at)| s.turned(*d, at, false, || Some(true))).collect();
        assert_eq!(steps, [6, 60, 20], "a whole notch in a swipe is part of it");
        assert_eq!(Sideways::default().turned(-120, 0, true, || Some(true)), 60);
        assert_eq!(Sideways::default().turned(13, 0, true, || Some(false)), 6);
    }

    #[test]
    fn the_setting_is_read_once_a_swipe() {
        let mut s = Sideways::default();
        s.turned(-10, 0, true, || Some(true));
        assert_eq!(s.turned(-10, 300, true, || panic!("read again")), 5);
        assert_eq!(s.turned(-10, 1_000, true, || Some(false)), -5);
        assert_eq!(s.turned(120, 2_000, false, || Some(true)), 120);
    }
}
