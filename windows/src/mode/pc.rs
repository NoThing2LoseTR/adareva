use std::sync::OnceLock;
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme};
use windows::core::{GUID, PCWSTR, s, w};

use super::Knob;
use super::settle::{OFF, ON, Settings};
use crate::controls::{quiet, registry, system};

const GAME_BAR: PCWSTR = w!(r"Software\Microsoft\GameBar");
const GAME_MODE: PCWSTR = w!("AutoGameModeEnabled");

type Get = unsafe extern "system" fn(*mut GUID) -> u32;
type Set = unsafe extern "system" fn(*const GUID) -> u32;
type SetNow = unsafe extern "system" fn(GUID) -> u32;

#[derive(Default)]
struct PowerMode {
    plugged: Option<(Get, Set)>,
    battery: Option<(Get, Set)>,
    in_use: Option<(Get, SetNow)>,
}

fn power_mode() -> &'static PowerMode {
    static CALLS: OnceLock<PowerMode> = OnceLock::new();
    CALLS.get_or_init(|| {
        unsafe {
            let Ok(dll) = LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return PowerMode::default() };
            let each = |get, set| Some((std::mem::transmute::<_, Get>(GetProcAddress(dll, get)?), std::mem::transmute::<_, Set>(GetProcAddress(dll, set)?)));
            PowerMode {
                plugged: each(s!("PowerGetUserConfiguredACPowerMode"), s!("PowerSetUserConfiguredACPowerMode")),
                battery: each(s!("PowerGetUserConfiguredDCPowerMode"), s!("PowerSetUserConfiguredDCPowerMode")),
                in_use: GetProcAddress(dll, s!("PowerGetActualOverlayScheme"))
                    .zip(GetProcAddress(dll, s!("PowerSetActiveOverlayScheme")))
                    .map(|(get, set)| (std::mem::transmute::<_, Get>(get), std::mem::transmute::<_, SetNow>(set))),
            }
        }
    })
}

pub fn own_way(cpu: &str) -> bool {
    ["7900X3D", "7950X3D", "9900X3D", "9950X3D"].iter().any(|n| cpu.contains(n))
}

fn word(id: GUID) -> String {
    format!("{:032x}", id.to_u128())
}

fn id(word: &str) -> Result<GUID, String> {
    u128::from_str_radix(word, 16).map(GUID::from_u128).map_err(|e| e.to_string())
}

fn done(code: u32) -> Result<(), String> {
    if code == 0 { Ok(()) } else { Err(format!("{code:#x}")) }
}

fn plan() -> Option<String> {
    let mut active: *mut GUID = std::ptr::null_mut();
    unsafe {
        if PowerGetActiveScheme(None, &mut active) != ERROR_SUCCESS || active.is_null() {
            return None;
        }
        let is = word(*active);
        let _ = LocalFree(Some(HLOCAL(active.cast())));
        Some(is)
    }
}

const LOOK: Duration = Duration::from_millis(50);
const LOOKS: u32 = 20;

pub struct Pc {
    waited: bool,
}

impl Pc {
    pub fn new() -> Pc {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Pc { waited: false }
    }

    fn saver_is(there: impl Fn(Option<bool>) -> bool) -> Option<bool> {
        for _ in 0..LOOKS {
            if there(system::energy_saver()) {
                break;
            }
            std::thread::sleep(LOOK);
        }
        system::energy_saver()
    }
}

fn own(knob: Knob) -> Option<(Get, Set)> {
    if knob == Knob::PowerPlugged { power_mode().plugged } else { power_mode().battery }
}

fn in_use(knob: Knob) -> Option<(Get, SetNow)> {
    power_mode().in_use.filter(|_| crate::power::on_battery() == (knob == Knob::PowerBattery))
}

impl Settings<Knob> for Pc {
    fn read(&mut self, knob: Knob) -> Option<String> {
        let on = |v: bool| if v { ON } else { OFF }.to_string();
        match knob {
            Knob::Plan => plan(),
            Knob::PowerPlugged | Knob::PowerBattery => {
                let get = own(knob).map(|c| c.0).or_else(|| in_use(knob).map(|c| c.0))?;
                let mut is = GUID::zeroed();
                (unsafe { get(&mut is) } == 0).then(|| word(is))
            }
            Knob::GameMode => Some(on(registry::read_number(GAME_BAR, GAME_MODE) != Some(0))),
            Knob::Quiet => quiet::read().map(on),
            Knob::EnergySaver => {
                let now = if std::mem::replace(&mut self.waited, true) { system::energy_saver() } else { Pc::saver_is(|s| s.is_some()) };
                now.map(on)
            }
        }
    }

    fn write(&mut self, knob: Knob, v: &str) -> Result<(), String> {
        match knob {
            Knob::Plan => {
                let to = id(v)?;
                done(unsafe { PowerSetActiveScheme(None, Some(&to)) }.0)
            }
            Knob::PowerPlugged | Knob::PowerBattery => {
                let to = id(v)?;
                match (own(knob), in_use(knob)) {
                    (Some((_, set)), _) => done(unsafe { set(&to) }),
                    (None, Some((_, set))) => done(unsafe { set(to) }),
                    (None, None) => Err("not now".into()),
                }
            }
            Knob::GameMode => registry::write_number(GAME_BAR, GAME_MODE, u32::from(v == ON)),
            Knob::Quiet => {
                quiet::set(v == ON).map_err(|e| e.message().to_string())?;
                quiet::read();
                Ok(())
            }
            Knob::EnergySaver => {
                system::set_energy_saver(v == ON)?;
                if Pc::saver_is(|s| s == Some(v == ON)) != Some(v == ON) {
                    crate::log::debug("mode: Windows doesn't say that its energy saver has changed");
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_and_a_word_are_the_same_both_ways() {
        let balanced = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
        assert_eq!(word(balanced), super::super::PLAN_BALANCED);
        assert_eq!(id(super::super::PLAN_BALANCED), Ok(balanced));
        for w in [super::super::POWER_BEST, super::super::POWER_LEAST] {
            assert_eq!(word(id(w).unwrap()), w);
        }
        assert_eq!(word(GUID::zeroed()).len(), 32);
        assert!(id("x").is_err());
    }

    #[test]
    fn only_the_processors_with_two_chips_are_left_alone() {
        assert!(own_way("AMD Ryzen 9 7950X3D 16-Core Processor"));
        assert!(!own_way("AMD Ryzen 7 7800X3D 8-Core Processor") && !own_way("AMD Ryzen 9 7950X") && !own_way(""));
    }

    #[test]
    #[ignore = "reads this PC's settings"]
    fn live_settings() {
        let mut pc = Pc::new();
        for k in super::super::KNOBS {
            println!("{k:?}: {:?}", pc.read(k));
        }
    }
}
