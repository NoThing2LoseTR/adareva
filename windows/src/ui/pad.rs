use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, GetRawInputDeviceInfoW, GetRawInputDeviceList, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE, RAWINPUTDEVICELIST, RID_DEVICE_INFO, RIDI_DEVICEINFO, RIM_TYPEHID,
};
use windows::core::w;

use crate::controls::registry::read_number;
use crate::log;

const NOTCH: i32 = 120;
const SWIPE_MS: u64 = 400;
const FIRST: i32 = 100;
const EACH: i32 = 180;

#[derive(Clone, Copy)]
struct Swipe {
    at: u64,
    turned: bool,
    way: i32,
    gone: i32,
    next: i32,
}

#[derive(Default)]
pub struct Sideways {
    swipe: Option<Swipe>,
}

impl Sideways {
    pub fn along(&mut self, delta: i32, now: u64) -> i32 {
        self.turned(delta, now, from_touchpad(), || (from_touchpad() || is_there()).then(windows_turns_it))
    }

    fn turned(&mut self, delta: i32, now: u64, touchpad: bool, turns: impl FnOnce() -> Option<bool>) -> i32 {
        let going = self.swipe.filter(|s| now.saturating_sub(s.at) < SWIPE_MS);
        if !touchpad && delta % NOTCH == 0 && going.is_none() {
            return delta;
        }
        let mut swipe = match going {
            Some(s) => s,
            None => {
                let Some(turned) = turns() else { return delta };
                log::debug(&format!("touchpad: sideways {delta}, said to be one: {touchpad}, turned round: {turned}"));
                Swipe { at: now, turned, way: 0, gone: 0, next: FIRST }
            }
        };
        let by = if swipe.turned { -delta } else { delta };
        if by != 0 && by.signum() != swipe.way {
            (swipe.way, swipe.gone, swipe.next) = (by.signum(), 0, FIRST);
        }
        swipe.at = now;
        swipe.gone += by.abs();
        let mut tabs = 0;
        while swipe.gone >= swipe.next {
            swipe.gone -= swipe.next;
            swipe.next = EACH;
            tabs += 1;
        }
        self.swipe = Some(swipe);
        swipe.way * tabs * NOTCH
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

    fn tabs(s: &mut Sideways, from: u64, steps: &[i32]) -> Vec<i32> {
        steps.iter().enumerate().map(|(k, d)| s.turned(*d, from + 10 * k as u64, false, || Some(true)) / NOTCH).collect()
    }

    #[test]
    fn a_touchpad_goes_the_way_the_fingers_go() {
        assert_eq!(tabs(&mut Sideways::default(), 0, &[-13, -120, -40]), [0, 1, 0], "a whole notch in a swipe is part of it");
        assert_eq!(Sideways::default().turned(-120, 0, true, || Some(true)), NOTCH);
        assert_eq!(Sideways::default().turned(130, 0, true, || Some(false)), NOTCH);
    }

    #[test]
    fn the_first_tab_comes_early_and_the_next_ones_dont_run_away() {
        let mut s = Sideways::default();
        let moved = tabs(&mut s, 0, &[-20; 24]);
        let at: Vec<usize> = moved.iter().enumerate().filter(|(_, t)| **t != 0).map(|(k, _)| (k + 1) * 20).collect();
        assert_eq!(at, [100, 280, 460], "480, four tabs at a notch each");
        assert!(moved.iter().all(|t| (0..=1).contains(t)));
        assert_eq!(tabs(&mut s, 5_000, &[-90, -9]), [0, 0]);
        assert_eq!(tabs(&mut s, 9_000, &[-90, -10]), [0, 1]);
        assert_eq!(tabs(&mut Sideways::default(), 0, &[-300]), [2]);
    }

    #[test]
    fn turning_back_starts_afresh() {
        let mut s = Sideways::default();
        assert_eq!(tabs(&mut s, 0, &[-60, -60, 50, 50, 0, 60]), [0, 1, 0, -1, 0, 0]);
        assert_eq!(tabs(&mut Sideways::default(), 0, &[-60, 60, -60, 60]), [0; 4]);
    }

    #[test]
    fn the_setting_is_read_once_a_swipe() {
        let mut s = Sideways::default();
        s.turned(-50, 0, true, || Some(true));
        assert_eq!(s.turned(-50, 300, true, || panic!("read again")), NOTCH);
        assert_eq!(s.turned(-100, 1_000, true, || Some(false)), -NOTCH);
        assert_eq!(s.turned(120, 2_000, false, || Some(true)), 120);
    }
}
