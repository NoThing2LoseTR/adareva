use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub portable: bool,
    pub on_battery: bool,
}

fn of(battery: Option<(u8, bool)>) -> Power {
    Power { portable: battery.is_some(), on_battery: battery.is_some_and(|(_, plugged)| !plugged) }
}

pub fn now() -> Power {
    static SEEN: Mutex<Option<(Instant, Power)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, p)) = *seen
        && at.elapsed() < Duration::from_secs(3)
    {
        return p;
    }
    let p = of(crate::linux::battery(Path::new("/sys")));
    *seen = Some((Instant::now(), p));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_battery_without_its_charger_counts() {
        assert_eq!(of(None), Power::default());
        assert_eq!(of(Some((80, true))), Power { portable: true, on_battery: false });
        assert_eq!(of(Some((80, false))), Power { portable: true, on_battery: true });
    }
}
