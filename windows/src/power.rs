use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub battery: Option<u8>,
    pub plugged: bool,
    pub saving: bool,
}

const NO_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;

impl Power {
    fn from(s: &SYSTEM_POWER_STATUS) -> Power {
        let there = s.BatteryFlag & NO_BATTERY == 0 && s.BatteryLifePercent != UNKNOWN;
        Power { battery: there.then(|| s.BatteryLifePercent.min(100)), plugged: s.ACLineStatus != 0, saving: s.SystemStatusFlag == 1 }
    }

    pub fn on_battery(self) -> bool {
        self.battery.is_some() && !self.plugged
    }
}

pub fn now() -> Power {
    #[cfg(test)]
    if let Some(p) = PRETENDED.get() {
        return p;
    }
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_ok() { Power::from(&s) } else { Power { plugged: true, ..Power::default() } }
}

pub fn portable() -> bool {
    now().battery.is_some()
}

pub fn on_battery() -> bool {
    now().on_battery()
}

pub fn saving() -> bool {
    now().saving || crate::mode::now() == crate::mode::Mode::Saver || crate::controls::system::energy_saver() == Some(true)
}

static VIDEOS_GO_ON: AtomicBool = AtomicBool::new(false);

pub fn set_videos_go_on(on: bool) -> bool {
    VIDEOS_GO_ON.swap(on, Ordering::Relaxed) != on
}

pub fn videos_rest() -> bool {
    crate::mode::videos_rest() || !VIDEOS_GO_ON.load(Ordering::Relaxed) && on_battery()
}

#[cfg(test)]
thread_local! {
    static PRETENDED: std::cell::Cell<Option<Power>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub fn pretend(p: Option<Power>) {
    PRETENDED.set(p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_counts_only_where_there_is_one() {
        let is = |flag, percent, line, saver| Power::from(&SYSTEM_POWER_STATUS { ACLineStatus: line, BatteryFlag: flag, BatteryLifePercent: percent, SystemStatusFlag: saver, ..Default::default() });
        assert_eq!(is(128, 255, 1, 0), Power { battery: None, plugged: true, saving: false });
        assert!(!is(128, 255, 0, 0).on_battery());
        assert_eq!(is(8, 83, 1, 0), Power { battery: Some(83), plugged: true, saving: false });
        assert!(!is(8, 83, 1, 0).on_battery());
        assert!(is(0, 40, 0, 0).on_battery() && !is(0, 40, 0, 0).saving);
        assert!(is(4, 9, 0, 1).saving);
        assert_eq!(is(255, 255, 255, 0).battery, None);
    }

    #[test]
    fn the_videos_rest_on_the_battery_unless_told_to_go_on() {
        pretend(Some(Power { battery: Some(60), plugged: false, saving: false }));
        assert!(videos_rest());
        pretend(Some(Power { battery: Some(60), plugged: true, saving: false }));
        assert!(!videos_rest());
        pretend(Some(Power { battery: None, plugged: true, saving: false }));
        assert!(!videos_rest() && !portable());
        pretend(None);
    }
}
