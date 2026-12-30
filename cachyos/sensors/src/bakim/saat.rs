use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const RECORD: &str = "/run/adareva-bakim-saat";
pub const BACK: &str = "--bakim-saat-geri";

#[derive(Clone, Debug, PartialEq)]
struct Unit {
    cpus: BTreeSet<usize>,
    cores: usize,
    top: u64,
}

struct Held {
    file: PathBuf,
    was: u64,
    top: u64,
}

pub struct Clock {
    pub cpus: Vec<usize>,
    held: Vec<Held>,
    record: PathBuf,
}

fn number(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn listed(text: &str) -> BTreeSet<usize> {
    text.trim()
        .split([',', ' '])
        .filter_map(|part| {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            Some(a.parse().ok()?..=b.parse().ok()?)
        })
        .flatten()
        .collect()
}

fn units(cpu: &Path) -> Vec<Unit> {
    let all: BTreeSet<usize> = std::fs::read_dir(cpu).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_prefix("cpu")?.parse().ok()).filter(|n| cpu.join(format!("cpu{n}/topology")).is_dir()).collect();
    let of = |n: usize, name: &str| -> BTreeSet<usize> {
        let mut set = listed(&std::fs::read_to_string(cpu.join(format!("cpu{n}/topology/{name}"))).unwrap_or_default());
        set.retain(|c| all.contains(c));
        set.insert(n);
        set
    };
    let mut out: Vec<Unit> = Vec::new();
    for &n in &all {
        if out.iter().any(|u| u.cpus.contains(&n)) {
            continue;
        }
        let mut cpus = of(n, "thread_siblings_list");
        let group = of(n, "cluster_cpus_list");
        if group.len() * 2 <= all.len() {
            cpus.extend(group);
        }
        cpus.retain(|c| !out.iter().any(|u| u.cpus.contains(c)));
        let cores = cpus.iter().map(|c| of(*c, "thread_siblings_list")).collect::<BTreeSet<_>>().len();
        let top = cpus.iter().filter_map(|c| number(&cpu.join(format!("cpu{c}/cpufreq/cpuinfo_max_freq")))).max().unwrap_or(0);
        out.push(Unit { cpus, cores, top });
    }
    out
}

fn choose(mut units: Vec<Unit>, threads: usize) -> Vec<usize> {
    units.sort_by_key(|u| (u.top, std::cmp::Reverse(u.cpus.first().copied())));
    let cores: usize = units.iter().map(|u| u.cores).sum();
    let want = threads.min(cores.div_ceil(2));
    let (mut cpus, mut have) = (BTreeSet::new(), 0);
    for u in units {
        if have >= want && cpus.len() >= threads {
            break;
        }
        have += u.cores;
        cpus.extend(u.cpus);
    }
    cpus.into_iter().collect()
}

impl Clock {
    pub fn take(sys: &Path, record: &Path, threads: usize) -> Clock {
        back(record);
        let cpu = sys.join("devices/system/cpu");
        let cpus = choose(units(&cpu), threads);
        let mut held: Vec<Held> = std::fs::read_dir(cpu.join("cpufreq"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let of = listed(&std::fs::read_to_string(p.join("related_cpus")).unwrap_or_default());
                !of.is_empty() && of.iter().all(|c| cpus.contains(c))
            })
            .filter_map(|p| Some(Held { was: number(&p.join("scaling_max_freq"))?, top: number(&p.join("cpuinfo_max_freq"))?, file: p.join("scaling_max_freq") }))
            .filter(|h| h.was > 0 && h.top > 0)
            .collect();
        held.sort_by(|a, b| a.file.cmp(&b.file));
        let told: String = held.iter().map(|h| format!("{} {}\n", h.was, h.file.display())).collect();
        if !held.is_empty() && std::fs::write(record, told).is_err() {
            held.clear();
        }
        held.retain(|h| std::fs::write(&h.file, h.was.to_string()).is_ok());
        Clock { cpus, held, record: record.into() }
    }

    pub fn steers(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn set(&self, part: f64) {
        for h in &self.held {
            let _ = std::fs::write(&h.file, ((h.top as f64 * part) as u64).min(h.was).to_string());
        }
    }

    pub fn ghz(&self, part: f64) -> f64 {
        self.held.iter().map(|h| (h.top as f64 * part).min(h.was as f64)).fold(0.0, f64::max) / 1e6
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        back(&self.record);
    }
}

pub fn back(record: &Path) {
    let Ok(told) = std::fs::read_to_string(record) else { return };
    for (was, file) in told.lines().filter_map(|l| l.split_once(' ')) {
        let (Ok(was), file) = (was.parse::<u64>(), Path::new(file)) else { continue };
        if number(file).is_some_and(|now| now < was) {
            let _ = std::fs::write(file, was.to_string());
        }
    }
    let _ = std::fs::remove_file(record);
}

unsafe extern "C" {
    fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
}

pub type Mask = [u64; 16];

pub fn mask(cpus: &[usize]) -> Mask {
    let mut m = [0; 16];
    for c in cpus.iter().filter(|c| **c < 1024) {
        m[c / 64] |= 1 << (c % 64);
    }
    m
}

pub fn stay_on(mask: &Mask) {
    if mask.iter().any(|m| *m != 0) {
        unsafe { sched_setaffinity(0, size_of::<Mask>(), mask.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn processor(name: &str, of: &[(usize, usize, u64)]) -> PathBuf {
        let sys = std::env::temp_dir().join(format!("adareva-saat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        let cpu = sys.join("devices/system/cpu");
        let mut n = 0;
        for (threads, cores, khz) in of {
            let group = format!("{}-{}", n, n + threads * cores - 1);
            for _ in 0..*cores {
                let core = format!("{}-{}", n, n + threads - 1);
                for c in n..n + threads {
                    let (t, p) = (cpu.join(format!("cpu{c}/topology")), cpu.join(format!("cpufreq/policy{c}")));
                    std::fs::create_dir_all(&t).unwrap();
                    std::fs::create_dir_all(&p).unwrap();
                    std::fs::write(t.join("thread_siblings_list"), &core).unwrap();
                    std::fs::write(t.join("cluster_cpus_list"), &group).unwrap();
                    for (f, v) in [("related_cpus", c as u64), ("scaling_max_freq", *khz), ("cpuinfo_max_freq", *khz)] {
                        std::fs::write(p.join(f), format!("{v}\n")).unwrap();
                    }
                    std::os::unix::fs::symlink(&p, cpu.join(format!("cpu{c}/cpufreq"))).unwrap();
                }
                n += threads;
            }
        }
        sys
    }

    fn clock_of(sys: &Path, n: usize) -> u64 {
        number(&sys.join(format!("devices/system/cpu/cpufreq/policy{n}/scaling_max_freq"))).unwrap()
    }

    #[test]
    fn a_list_of_processors_is_read() {
        assert_eq!(listed("0-2,8\n").into_iter().collect::<Vec<_>>(), [0, 1, 2, 8]);
        assert_eq!(listed("0 1 5").len(), 3);
        assert!(listed("").is_empty());
        assert_eq!(mask(&[0, 3, 64])[..2], [9, 1]);
    }

    #[test]
    fn the_thriftiest_cores_are_taken() {
        let intel = [[(2, 1, 5_500_000); 8].as_slice(), &[(1, 4, 4_300_000); 3]].concat();
        let sys = processor("intel", &intel);
        let cpu = sys.join("devices/system/cpu");
        assert_eq!(units(&cpu).len(), 11);
        assert_eq!(choose(units(&cpu), 10), (16..28).collect::<Vec<_>>());
        assert_eq!(choose(units(&cpu), 4), [24, 25, 26, 27]);
        let amd = processor("amd", &[(2, 1, 5_050_000); 8]);
        assert_eq!(choose(units(&amd.join("devices/system/cpu")), 6), (8..16).collect::<Vec<_>>());
        let small = processor("small", &[(1, 1, 3_000_000); 2]);
        assert_eq!(choose(units(&small.join("devices/system/cpu")), 1), [1]);
        for d in [sys, amd, small] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn the_clocks_are_put_back() {
        let sys = processor("geri", &[(2, 1, 5_000_000); 4]);
        let file = |n: usize| sys.join(format!("devices/system/cpu/cpufreq/policy{n}/scaling_max_freq"));
        std::fs::write(file(7), "2000000").unwrap();
        let record = sys.join("kayit");
        let c = Clock::take(&sys, &record, 3);
        assert_eq!((c.cpus.as_slice(), c.steers()), ([4, 5, 6, 7].as_slice(), true));
        c.set(0.5);
        assert_eq!([0, 4, 6, 7].map(|n| clock_of(&sys, n)), [5_000_000, 2_500_000, 2_500_000, 2_000_000], "the others stay as they are");
        assert_eq!(c.ghz(0.5), 2.5);
        std::mem::forget(c);
        back(&record);
        assert_eq!([4, 5, 6, 7].map(|n| clock_of(&sys, n)), [5_000_000, 5_000_000, 5_000_000, 2_000_000]);
        assert!(!record.exists());
        std::mem::forget({
            let c = Clock::take(&sys, &record, 3);
            c.set(0.3);
            c
        });
        let c = Clock::take(&sys, &record, 3);
        assert_eq!(clock_of(&sys, 4), 5_000_000);
        c.set(0.4);
        std::fs::write(file(5), "5200000").unwrap();
        drop(c);
        assert_eq!((clock_of(&sys, 4), clock_of(&sys, 5)), (5_000_000, 5_200_000), "one that was raised since is left alone");
        for n in 0..8 {
            std::fs::write(sys.join(format!("devices/system/cpu/cpufreq/policy{n}/related_cpus")), "0 1 2 3 4 5 6 7").unwrap();
        }
        let c = Clock::take(&sys, &record, 3);
        assert!(!c.steers() && !record.exists());
        c.set(0.3);
        assert_eq!(clock_of(&sys, 4), 5_000_000);
        drop(c);
        let _ = std::fs::remove_dir_all(sys);
    }
}
