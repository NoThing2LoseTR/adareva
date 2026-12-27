use std::fmt;

use serde::{Deserialize, Deserializer};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey, VK_F1, VK_INSERT, VK_OEM_3, VK_SNAPSHOT,
    VK_SPACE,
};

use super::printkey::PrintKey;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Search = 1,
    Screenshot = 2,
    ToggleIsland = 3,
}

pub const JOBS: [Job; 3] = [Job::Search, Job::Screenshot, Job::ToggleIsland];

impl Job {
    pub fn from_id(id: usize) -> Option<Job> {
        JOBS.into_iter().find(|j| *j as usize == id)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hotkey(Option<(u32, u16)>);

const MODS: [(&str, HOT_KEY_MODIFIERS); 4] = [("ctrl", MOD_CONTROL), ("alt", MOD_ALT), ("shift", MOD_SHIFT), ("win", MOD_WIN)];

fn key_code(name: &str) -> Option<u16> {
    match name {
        "space" => return Some(VK_SPACE.0),
        "printscreen" => return Some(VK_SNAPSHOT.0),
        "insert" => return Some(VK_INSERT.0),
        "`" => return Some(VK_OEM_3.0),
        _ => {}
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| VK_F1.0 + n - 1);
    }
    let one = name.as_bytes();
    (one.len() == 1 && one[0].is_ascii_alphanumeric()).then(|| u16::from(one[0].to_ascii_uppercase()))
}

fn key_name(vk: u16) -> String {
    match vk {
        k if k == VK_SPACE.0 => "Space".into(),
        k if k == VK_SNAPSHOT.0 => "Print Screen".into(),
        k if k == VK_INSERT.0 => "Insert".into(),
        k if k == VK_OEM_3.0 => "`".into(),
        k if (VK_F1.0..VK_F1.0 + 24).contains(&k) => format!("F{}", k - VK_F1.0 + 1),
        k => char::from(k as u8).to_string(),
    }
}

impl Hotkey {
    pub fn parse(s: &str) -> Option<Hotkey> {
        let s = s.trim().to_ascii_lowercase();
        if s == "off" {
            return Some(Hotkey(None));
        }
        let mut parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let vk = key_code(parts.pop()?)?;
        let mut mods = 0;
        for p in parts {
            mods |= MODS.iter().find(|(n, _)| *n == p)?.1.0;
        }
        (mods & !MOD_SHIFT.0 != 0 || vk == VK_SNAPSHOT.0).then_some(Hotkey(Some((mods, vk))))
    }

    fn is_print_alone(self) -> bool {
        self.0 == Some((0, VK_SNAPSHOT.0))
    }

    pub fn is(&self, s: &str) -> bool {
        Hotkey::parse(s) == Some(*self)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some((mods, vk)) = self.0 else { return f.write_str("Off") };
        for (name, m) in MODS {
            if mods & m.0 != 0 {
                write!(f, "{}{}+", name[..1].to_uppercase(), &name[1..])?;
            }
        }
        f.write_str(&key_name(vk))
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Hotkey::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("unknown keys {s:?}, expected something like \"alt+space\" or \"off\"")))
    }
}

#[derive(Default)]
pub struct Hotkeys {
    keys: [Hotkey; JOBS.len()],
    print: Option<(Job, PrintKey)>,
}

impl Hotkeys {
    pub fn set(&mut self, hwnd: HWND, job: Job, key: Hotkey) -> bool {
        let slot = &mut self.keys[job as usize - 1];
        if *slot == key {
            return true;
        }
        unsafe {
            if self.print.as_ref().is_some_and(|(j, _)| *j == job) {
                self.print = None;
            } else if slot.0.is_some() {
                let _ = UnregisterHotKey(Some(hwnd), job as i32);
            }
            let ours = match key.0 {
                Some((mods, vk)) => RegisterHotKey(Some(hwnd), job as i32, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, u32::from(vk)).is_ok(),
                None => true,
            };
            let ours = ours || (key.is_print_alone() && self.print.is_none() && self.take_print(hwnd, job));
            self.keys[job as usize - 1] = if ours { key } else { Hotkey::default() };
            ours
        }
    }

    fn take_print(&mut self, hwnd: HWND, job: Job) -> bool {
        match PrintKey::start(hwnd, job as usize) {
            Ok(k) => self.print = Some((job, k)),
            Err(e) => crate::log::debug(&format!("Print Screen: {e}")),
        }
        self.print.is_some()
    }

    pub fn renew(&mut self, hwnd: HWND) {
        if let Some((job, old)) = self.print.take() {
            drop(old);
            self.take_print(hwnd, job);
        }
    }
}

#[derive(Default)]
pub struct Refused(Vec<(Hotkey, u32)>);

impl Refused {
    pub fn note(&mut self, now: &[Hotkey]) -> Vec<Hotkey> {
        let times = |k: &Hotkey| self.0.iter().find(|(o, _)| o == k).map_or(1, |(_, n)| n + 1);
        self.0 = now.iter().map(|k| (*k, times(k))).collect();
        self.0.iter().filter(|(_, n)| *n == 2).map(|(k, _)| *k).collect()
    }

    pub fn wait(&self) -> Option<u32> {
        let least = self.0.iter().map(|(_, n)| *n).min()?;
        Some(if least == 1 { 3_000 } else { 30_000 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_key_is_asked_for_again_and_told_once() {
        let key = Hotkey::parse("alt+space").unwrap();
        let mut r = Refused::default();
        assert!(r.note(&[key]).is_empty() && r.wait() == Some(3_000));
        assert_eq!(r.note(&[key]), [key]);
        assert!(r.note(&[key]).is_empty() && r.wait() == Some(30_000));
        assert!(r.note(&[]).is_empty() && r.wait().is_none());
    }

    #[test]
    fn keys_are_read_as_people_write_them() {
        assert_eq!(Hotkey::parse("alt+space").unwrap().to_string(), "Alt+Space");
        assert_eq!(Hotkey::parse(" Ctrl + Shift + x ").unwrap().to_string(), "Ctrl+Shift+X");
        assert_eq!(Hotkey::parse("ctrl+printscreen").unwrap().to_string(), "Ctrl+Print Screen");
        assert_eq!(Hotkey::parse("win+f12").unwrap().to_string(), "Win+F12");
        assert_eq!(Hotkey::parse("PrintScreen").unwrap().to_string(), "Print Screen");
        assert!(Hotkey::parse("printscreen").unwrap().is_print_alone() && !Hotkey::parse("ctrl+printscreen").unwrap().is_print_alone());
        assert_eq!(Hotkey::parse("off").unwrap(), Hotkey::default());
    }

    #[test]
    fn keys_needed_for_typing_are_refused() {
        for s in ["a", "space", "shift+a", "ctrl+", "ctrl+nonsense", "foo+a", "", "alt+f25"] {
            assert_eq!(Hotkey::parse(s), None, "{s:?}");
        }
    }

    #[test]
    fn print_screen_is_ours_though_somebody_has_it() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};
        use windows::core::w;
        unsafe {
            let window = || CreateWindowExW(Default::default(), w!("Static"), w!("Adareva test"), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            let (theirs, ours) = (window(), window());
            assert!(RegisterHotKey(Some(theirs), 1, HOT_KEY_MODIFIERS(0), u32::from(VK_SNAPSHOT.0)).is_ok());
            let mut keys = Hotkeys::default();
            let print = Hotkey::parse("printscreen").unwrap();
            assert!(keys.set(ours, Job::Screenshot, print) && keys.print.is_some());
            assert!(keys.set(ours, Job::Screenshot, print), "asked for again");
            keys.renew(ours);
            assert!(keys.print.is_some());
            assert!(keys.set(ours, Job::Screenshot, Hotkey::default()) && keys.print.is_none());
            let _ = UnregisterHotKey(Some(theirs), 1);
            assert!(keys.set(ours, Job::Screenshot, print) && keys.print.is_none());
            assert!(keys.set(ours, Job::Screenshot, Hotkey::default()));
            let _ = DestroyWindow(theirs);
            let _ = DestroyWindow(ours);
        }
    }

    #[test]
    fn jobs_come_back_from_their_numbers() {
        for (slot, j) in JOBS.into_iter().enumerate() {
            assert_eq!(j as usize - 1, slot);
            assert_eq!(Job::from_id(j as usize), Some(j));
        }
        assert_eq!(Job::from_id(3), Some(Job::ToggleIsland));
        assert_eq!(Job::from_id(0), None);
    }
}
