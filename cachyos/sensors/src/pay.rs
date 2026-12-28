use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use serde_json::{Value, json};

use crate::procs;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub memory: u64,
    pub now: Option<f64>,
    pub average: f64,
}

type Before = (Instant, Vec<(i32, u64)>);
static BEFORE: Mutex<Option<Before>> = Mutex::new(None);

fn share(ticks: u64, seconds: f64) -> f64 {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    if seconds <= 0.0 { 0.0 } else { (ticks as f64 / procs::ticks_per_second() / seconds / cores * 1000.0).round() / 10.0 }
}

fn age(stat: &str, up: f64) -> Option<f64> {
    let started: u64 = stat.get(stat.rfind(')')? + 2..)?.split_whitespace().nth(19)?.parse().ok()?;
    Some(up - started as f64 / procs::ticks_per_second())
}

fn part(all: &[procs::Proc], which: impl Fn(&procs::Proc) -> bool, before: Option<&Before>) -> Option<Part> {
    let mine: Vec<&procs::Proc> = all.iter().filter(|p| which(p)).collect();
    let up: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
    let mut out = Part { memory: mine.iter().map(|p| p.rss).sum(), ..Part::default() };
    for p in &mine {
        let stat = std::fs::read_to_string(Path::new("/proc").join(p.pid.to_string()).join("stat")).unwrap_or_default();
        out.average += age(&stat, up).map_or(0.0, |s| share(p.ticks, s));
    }
    out.now = before.and_then(|(at, was)| {
        let seconds = at.elapsed().as_secs_f64();
        let worked: u64 = mine.iter().filter_map(|p| was.iter().find(|(pid, _)| *pid == p.pid).map(|(_, t)| p.ticks.saturating_sub(*t))).sum();
        (seconds > 0.5 && !mine.is_empty()).then(|| share(worked, seconds))
    });
    (!mine.is_empty()).then_some(out)
}

pub fn look() -> [Option<Part>; 2] {
    let all = procs::read(Path::new("/proc"), procs::me());
    let me = std::process::id() as i32;
    let Ok(mut before) = BEFORE.lock() else { return [None, None] };
    let parts = [part(&all, |p| p.pid == me, before.as_ref()), part(&all, |p| p.exe == "plasmashell", before.as_ref())];
    *before = Some((Instant::now(), all.iter().map(|p| (p.pid, p.ticks)).collect()));
    parts
}

pub fn json() -> Value {
    let one = |p: Option<Part>| p.map(|p| json!({"bellek": p.memory / (1 << 20), "simdi": p.now, "ortalama": p.average}));
    let [service, plasma] = look();
    json!({"servis": one(service), "plasma": one(plasma)})
}

pub fn records() -> String {
    let one = |name: &str, p: Option<Part>| p.map(|p| format!("{name}: {} MB, {:.1} % on average since it started", p.memory / (1 << 20), p.average));
    let all = procs::read(Path::new("/proc"), procs::me());
    let service = part(&all, |p| p.exe == "adareva-sensors", None);
    let plasma = part(&all, |p| p.exe == "plasmashell", None);
    [one("adareva-sensors", service), one("plasmashell", plasma)].into_iter().flatten().collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_very_program_is_measured() {
        let [me, _] = look();
        let me = me.expect("it runs");
        assert!(me.memory > 1 << 20 && me.average >= 0.0);
        let began = Instant::now();
        let mut n = 0u64;
        while began.elapsed().as_millis() < 700 {
            n = std::hint::black_box(n.wrapping_mul(31).wrapping_add(1));
        }
        let [me, _] = look();
        assert!(me.expect("still").now.is_some_and(|v| v > 0.0 && v <= 100.0));
    }

    #[test]
    fn the_age_comes_from_the_start() {
        let stat = "12 (a (b) c) S 1 1 1 0 -1 0 0 0 0 0 5 5 0 0 20 0 3 0 500 0 0";
        let t = procs::ticks_per_second();
        assert_eq!(age(stat, 100.0), Some(100.0 - 500.0 / t));
        assert_eq!(age("x", 1.0), None);
    }
}
