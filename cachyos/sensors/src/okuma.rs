use std::sync::{Mutex, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant};

use crate::linux::{Linux, Now, Roots};
use crate::{config, gpu, pil};

const WANTED: Duration = Duration::from_secs(20);
const MOST_WAIT: Duration = Duration::from_millis(1600);
const EVERY: Duration = Duration::from_secs(1);
const EVERY_SPARING: Duration = Duration::from_secs(2);

static NOW: Mutex<Option<(Instant, Now)>> = Mutex::new(None);
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
static SAMPLER: OnceLock<Thread> = OnceLock::new();
static CARD: OnceLock<Thread> = OnceLock::new();

pub fn wanted() -> bool {
    ASKED.lock().is_ok_and(|a| a.is_some_and(|at| at.elapsed() < WANTED))
}

pub fn card_rests() {
    let _ = CARD.set(std::thread::current());
    while !wanted() {
        std::thread::park();
    }
}

pub fn start(cfg: &config::Config) {
    let mut linux = Linux::new(Roots::real(), cfg, gpu::start());
    let begun = std::thread::Builder::new().name("sampler".into()).spawn(move || {
        loop {
            let read = linux.read(Instant::now());
            if let Ok(mut now) = NOW.lock() {
                *now = Some((Instant::now(), read));
            }
            std::thread::sleep(if pil::now().on_battery { EVERY_SPARING } else { EVERY });
            while !wanted() {
                std::thread::park();
            }
        }
    });
    if let Ok(t) = begun {
        let _ = SAMPLER.set(t.thread().clone());
    }
}

pub fn with<T: Default>(f: impl FnOnce(&Now) -> T) -> T {
    let asked = Instant::now();
    let rested = !wanted();
    if let Ok(mut a) = ASKED.lock() {
        *a = Some(asked);
    }
    if rested && let Some(t) = SAMPLER.get() {
        t.unpark();
        if let Some(c) = CARD.get() {
            c.unpark();
        }
        let new = || NOW.lock().is_ok_and(|n| n.as_ref().is_some_and(|(at, _)| *at >= asked));
        while !new() && asked.elapsed() < MOST_WAIT {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    NOW.lock().ok().and_then(|n| n.as_ref().map(|(_, now)| f(now))).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_question_nothing_is_read_and_without_readings_nobody_waits() {
        let began = Instant::now();
        assert_eq!(with(|n| n.panel.to_string()), "");
        assert!(began.elapsed() < Duration::from_millis(500));
        assert!(wanted(), "for a while after it");
    }
}
