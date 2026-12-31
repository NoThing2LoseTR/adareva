use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::display::Told;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Left {
    saving: Option<u8>,
    normal: Option<u8>,
}

pub const WAITS: (Duration, Duration) = (Duration::from_millis(400), Duration::from_millis(250));
const LOOK: Duration = Duration::from_millis(10);
const NEAR: f32 = 0.02;

fn file() -> PathBuf {
    crate::config::data_dir().join("saver.json")
}

impl Left {
    pub fn load() -> Left {
        crate::kept::load(&file())
    }

    pub fn of(&self, saving: bool) -> Option<f32> {
        let side = if saving { self.saving } else { self.normal };
        side.map(|v| f32::from(v.min(100)) / 100.0)
    }

    pub fn switched(&mut self, on: bool, level: f32) -> Option<f32> {
        let was = *self;
        let side = if on { &mut self.normal } else { &mut self.saving };
        *side = Some((level.clamp(0.0, 1.0) * 100.0).round() as u8);
        if *self != was && !cfg!(test) && let Err(e) = crate::kept::save(&file(), self) {
            crate::log::debug(&format!("saver.json: {e}"));
        }
        self.of(on)
    }
}

pub fn offered(saver: Option<bool>, battery: bool) -> Option<bool> {
    saver.filter(|on| *on || battery)
}

pub fn bring(level: f32, told: &Told, before: u64, waits: (Duration, Duration), mut set: impl FnMut(f32) -> bool) {
    let end = Instant::now() + waits.0;
    while told.times() == before && Instant::now() < end {
        std::thread::sleep(LOOK);
    }
    for _ in 0..2 {
        let so_far = told.times();
        if !set(level) {
            return;
        }
        std::thread::sleep(waits.1);
        if told.after(so_far).is_none_or(|now| (now - level).abs() <= NEAR) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const QUICK: (Duration, Duration) = (Duration::from_millis(300), Duration::from_millis(60));

    #[test]
    fn each_side_of_the_switch_comes_back_as_it_was_left() {
        let mut left = Left::default();
        assert_eq!(left.switched(true, 1.0), None);
        assert_eq!(left.switched(false, 0.3), Some(1.0));
        assert_eq!(left.switched(true, 1.0), Some(0.3));
        assert_eq!(left.switched(false, 0.45), Some(1.0));
        assert_eq!(left.switched(true, 0.8), Some(0.45));
        assert_eq!(left.switched(false, 0.45), Some(0.8));
        let kept: Left = serde_json::from_str(&serde_json::to_string(&left).unwrap()).unwrap();
        assert_eq!((kept, kept.of(true), kept.of(false)), (left, Some(0.45), Some(0.8)));
        assert_eq!(serde_json::from_str::<Left>("{}").unwrap(), Left::default());
        assert_eq!(serde_json::from_str::<Left>(r#"{"saving":250}"#).unwrap().of(true), Some(1.0));
    }

    #[test]
    fn a_pc_without_a_battery_has_no_switch_unless_it_is_on() {
        assert_eq!((offered(Some(false), true), offered(Some(true), true)), (Some(false), Some(true)));
        assert_eq!((offered(Some(false), false), offered(Some(true), false)), (None, Some(true)));
        assert_eq!((offered(None, true), offered(None, false)), (None, None));
    }

    fn brought(says: &'static [(u64, u8)]) -> (Vec<f32>, Option<f32>) {
        let told = Arc::new(Told::default());
        told.tell(100);
        let before = told.times();
        let windows = std::thread::spawn({
            let told = told.clone();
            move || {
                let from = Instant::now();
                for (at, pct) in says {
                    std::thread::sleep(Duration::from_millis(*at).saturating_sub(from.elapsed()));
                    told.tell(*pct);
                }
            }
        });
        let mut set = Vec::new();
        bring(0.3, &told, before, QUICK, |v| {
            set.push(v);
            told.tell((v * 100.0).round() as u8);
            true
        });
        let last = told.after(before);
        windows.join().unwrap();
        (set, last)
    }

    #[test]
    fn it_comes_after_windows_own_change() {
        assert_eq!(brought(&[(40, 70)]), (vec![0.3], Some(0.3)));
        assert_eq!(brought(&[]), (vec![0.3], Some(0.3)));
        assert_eq!(brought(&[(20, 90), (50, 70)]), (vec![0.3, 0.3], Some(0.3)));
    }

    #[test]
    fn a_screen_that_cant_be_set_is_left_alone() {
        let told = Told::default();
        let mut tries = 0;
        bring(0.3, &told, 0, (Duration::ZERO, Duration::ZERO), |_| { tries += 1; false });
        assert_eq!(tries, 1);
    }
}
