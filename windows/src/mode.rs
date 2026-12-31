use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Power::PowerSetActiveScheme;
use windows::core::{GUID, PCWSTR, s, w};

use crate::controls::{quiet, registry, system};
use crate::log;

const FILE: &str = "mode.json";
const FIRST: Duration = Duration::from_millis(300);
const ON: &str = "1";
const OFF: &str = "0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Knob {
    Plan,
    PowerPlugged,
    PowerBattery,
    GameMode,
    Quiet,
    EnergySaver,
    Recording,
}

type Changes = BTreeMap<Knob, (String, String)>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    changes: Changes,
}

pub fn end() {
    if cfg!(test) || !crate::config::data_dir().join(FILE).is_file() {
        return;
    }
    let begun = std::thread::Builder::new().name("mode".into()).spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        put_back_in(&crate::config::data_dir());
    });
    if let Err(e) = begun {
        log::debug(&format!("mode: {e}"));
    }
}

pub fn put_back(app: &Path) {
    put_back_in(&app.join("data"));
}

fn put_back_in(data: &Path) {
    let file = data.join(FILE);
    if !file.is_file() {
        return;
    }
    let mut kept = crate::kept::load::<Kept>(&file);
    give_back(&mut kept.changes, read, write);
    let done = if kept.changes.is_empty() { std::fs::remove_file(&file) } else { crate::kept::save(&file, &kept) };
    if let Err(e) = done {
        log::debug(&format!("mode: {e}"));
    }
}

fn give_back(changes: &mut Changes, read: impl Fn(Knob) -> Option<String>, write: impl Fn(Knob, &str) -> Result<(), String>) {
    for (knob, (was, ours)) in std::mem::take(changes).into_iter().rev() {
        let done = match read(knob) {
            None => false,
            Some(now) if now != ours => true,
            Some(_) => write(knob, &was).inspect_err(|e| log::debug(&format!("mode: {knob:?} stays: {e}"))).is_ok(),
        };
        if !done {
            changes.insert(knob, (was, ours));
        }
    }
}

const GAME_BAR: PCWSTR = w!(r"Software\Microsoft\GameBar");
const GAME_MODE: PCWSTR = w!("AutoGameModeEnabled");
const GAME_DVR: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\GameDVR");
const RECORDING: PCWSTR = w!("HistoricalCaptureEnabled");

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

fn own(knob: Knob) -> Option<(Get, Set)> {
    if knob == Knob::PowerPlugged { power_mode().plugged } else { power_mode().battery }
}

fn in_use(knob: Knob) -> Option<(Get, SetNow)> {
    power_mode().in_use.filter(|_| crate::power::on_battery() == (knob == Knob::PowerBattery))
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

fn read(knob: Knob) -> Option<String> {
    let on = |v: bool| if v { ON } else { OFF }.to_string();
    match knob {
        Knob::Plan => system::power_plan().map(word),
        Knob::PowerPlugged | Knob::PowerBattery => {
            let get = own(knob).map(|c| c.0).or_else(|| in_use(knob).map(|c| c.0))?;
            let mut is = GUID::zeroed();
            (unsafe { get(&mut is) } == 0).then(|| word(is))
        }
        Knob::GameMode => Some(on(registry::read_number(GAME_BAR, GAME_MODE) != Some(0))),
        Knob::Recording => Some(on(registry::read_number(GAME_DVR, RECORDING) == Some(1))),
        Knob::Quiet => quiet::read().map(on),
        Knob::EnergySaver => {
            system::energy_saver();
            std::thread::sleep(FIRST);
            system::energy_saver().map(on)
        }
    }
}

fn write(knob: Knob, v: &str) -> Result<(), String> {
    match knob {
        Knob::Plan => done(unsafe { PowerSetActiveScheme(None, Some(&id(v)?)) }.0),
        Knob::PowerPlugged | Knob::PowerBattery => {
            let to = id(v)?;
            match (own(knob), in_use(knob)) {
                (Some((_, set)), _) => done(unsafe { set(&to) }),
                (None, Some((_, set))) => done(unsafe { set(to) }),
                (None, None) => Err("not now".into()),
            }
        }
        Knob::GameMode => registry::write_number(GAME_BAR, GAME_MODE, u32::from(v == ON)),
        Knob::Recording => registry::write_number(GAME_DVR, RECORDING, u32::from(v == ON)),
        Knob::Quiet => quiet::set(v == ON).map_err(|e| e.message().to_string()),
        Knob::EnergySaver => system::set_energy_saver(v == ON),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn what_a_mode_left_goes_back_and_what_was_changed_by_hand_stays() {
        let said = r#"{"mode":"saver","back":"balanced","changes":{"plan":["a","b"],"power_plugged":["0","9"],"power_battery":["0","9"],"energy_saver":["0","1"],"game_mode":["1","0"]}}"#;
        let mut changes = serde_json::from_str::<Kept>(said).unwrap().changes;
        let pc = RefCell::new(BTreeMap::from([(Knob::Plan, "b".to_string()), (Knob::PowerPlugged, "9".into()), (Knob::GameMode, "1".into()), (Knob::EnergySaver, "1".into())]));
        let order = RefCell::new(Vec::new());
        let read = |k: Knob| pc.borrow().get(&k).cloned();
        let write = |k: Knob, v: &str| {
            if k == Knob::EnergySaver {
                return Err("no".into());
            }
            order.borrow_mut().push(k);
            pc.borrow_mut().insert(k, v.into());
            Ok(())
        };
        give_back(&mut changes, read, write);
        assert_eq!(*order.borrow(), [Knob::PowerPlugged, Knob::Plan]);
        assert_eq!((read(Knob::Plan).unwrap(), read(Knob::PowerPlugged).unwrap()), ("a".into(), "0".into()));
        assert_eq!(changes.keys().copied().collect::<Vec<_>>(), [Knob::PowerBattery, Knob::EnergySaver]);
        let again = serde_json::from_str::<Kept>(&serde_json::to_string(&Kept { changes: changes.clone() }).unwrap()).unwrap();
        assert_eq!(again.changes, changes);
    }

    #[test]
    fn the_file_goes_when_nothing_is_left_to_do() {
        let data = crate::kept::test_file("mode-end").parent().unwrap().join("mode-end");
        std::fs::create_dir_all(&data).unwrap();
        for said in [r#"{"mode":"game","back":null,"changes":{}}"#, "{", ""] {
            std::fs::write(data.join(FILE), said).unwrap();
            put_back_in(&data);
            assert!(!data.join(FILE).exists(), "{said}");
        }
        put_back_in(&data);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_plan_and_a_word_are_the_same_both_ways() {
        let balanced = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
        assert_eq!(id(&word(balanced)), Ok(balanced));
        assert!(id("x").is_err());
    }
}
