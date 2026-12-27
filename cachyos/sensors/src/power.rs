use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::{log, smbios};

pub const FILE: &str = "/run/adareva/cpu-power";
pub const STICKS: &str = "/run/adareva/memory";

pub fn package(sys: &Path) -> Option<PathBuf> {
    let all = std::fs::read_dir(sys.join("class/powercap")).ok()?;
    let mut found: Vec<PathBuf> = all
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("intel-rapl:") && !n.to_string_lossy()[11..].contains(':')))
        .filter(|p| std::fs::read_to_string(p.join("name")).is_ok_and(|n| n.trim().starts_with("package")))
        .collect();
    found.sort();
    found.into_iter().next()
}

pub fn watts(before: u64, now: u64, range: u64, secs: f64) -> Option<f64> {
    if secs <= 0.0 {
        return None;
    }
    let used = if now >= before { now - before } else { range.checked_sub(before)? + now };
    Some(used as f64 / 1e6 / secs)
}

fn read(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn write(file: &Path, text: &str) -> bool {
    let tmp = file.with_extension("tmp");
    let done = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, file));
    if let Err(e) = &done {
        log(&format!("can't write {}: {e}", file.display()));
    }
    done.is_ok()
}

pub fn run() -> ! {
    let table = std::fs::read("/sys/firmware/dmi/tables/DMI").unwrap_or_default();
    let sticks = smbios::sticks(&table);
    let told = !sticks.is_empty() && write(Path::new(STICKS), &smbios::to_text(&sticks));
    let Some(domain) = package(Path::new("/sys")) else {
        log("no RAPL package counter on this PC");
        while told {
            std::thread::park();
        }
        std::process::exit(0);
    };
    let range = read(&domain.join("max_energy_range_uj")).unwrap_or(u64::MAX);
    let mut before: Option<(Instant, u64)> = None;
    loop {
        let now = Instant::now();
        if let Some(count) = read(&domain.join("energy_uj")) {
            if let Some((at, b)) = before
                && let Some(w) = watts(b, count, range, now.duration_since(at).as_secs_f64())
            {
                write(Path::new(FILE), &format!("{w:.1}\n"));
            }
            before = Some((now, count));
        }
        std::thread::sleep(Duration::from_secs(if crate::pil::now().on_battery { 3 } else { 1 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watts_are_joules_per_second_even_over_the_wrap() {
        assert_eq!(watts(1_000_000, 51_000_000, u64::MAX, 1.0), Some(50.0));
        assert_eq!(watts(262_143_000_000, 10_000_000, 262_143_328_850, 1.0), Some(10.328850));
        assert_eq!(watts(5, 6, 10, 0.0), None);
    }
}
