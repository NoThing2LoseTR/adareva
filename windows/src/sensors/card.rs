use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::AssignProcessToJobObject;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::log;
use crate::tools::libre::Job;

const FULL: &str = "temperature.gpu,utilization.gpu,utilization.memory,power.draw,clocks.gr,memory.used,fan.speed,power.limit,clocks_event_reasons.sw_power_cap,clocks_event_reasons.hw_thermal_slowdown,clocks_event_reasons.sw_thermal_slowdown";
const PLAIN: &str = "temperature.gpu,utilization.gpu,utilization.memory,power.draw,clocks.gr,memory.used,fan.speed,power.limit";
const FRESH: Duration = Duration::from_secs(6);
const IDLE: Duration = Duration::from_secs(20);
const AGAIN: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub temp: Option<f64>,
    pub load: Option<f64>,
    pub mem_load: Option<f64>,
    pub power: Option<f64>,
    pub clock: Option<f64>,
    pub vram: Option<f64>,
    pub fan: Option<f64>,
    pub limit: Option<f64>,
    pub power_cap: Option<bool>,
    pub hot: Option<bool>,
}

pub fn parse(line: &str) -> Reading {
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok());
    let flag = |i: usize| f.get(i).and_then(|v| match *v {
        "Active" => Some(true),
        "Not Active" => Some(false),
        _ => None,
    });
    let hot = match (flag(9), flag(10)) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(false) || b.unwrap_or(false)),
    };
    Reading { temp: n(0), load: n(1), mem_load: n(2), power: n(3), clock: n(4), vram: n(5).map(|mib| mib / 1024.0), fan: n(6), limit: n(7), power_cap: flag(8), hot }
}

#[derive(Default)]
struct Watch {
    latest: Option<(Instant, Reading)>,
    asked: Option<Instant>,
    runs: bool,
    not_before: Option<Instant>,
    limit: Option<f64>,
    limit_asked: bool,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Watch) -> T) -> Option<T> {
    WATCH.lock().ok().map(|mut w| f(w.get_or_insert_with(Watch::default)))
}

fn tool() -> Option<PathBuf> {
    let system = std::env::var_os("SystemRoot").map(|d| PathBuf::from(d).join(r"System32\nvidia-smi.exe"));
    let older = std::env::var_os("ProgramFiles").map(|d| PathBuf::from(d).join(r"NVIDIA Corporation\NVSMI\nvidia-smi.exe"));
    system.into_iter().chain(older).find(|p| p.is_file())
}

pub fn latest() -> Option<Reading> {
    let (now, start) = with(|w| {
        let at = Instant::now();
        w.asked = Some(at);
        let start = !w.runs && w.not_before.is_none_or(|t| t <= at) && !crate::power::on_battery();
        w.runs |= start;
        (w.latest.as_ref().filter(|(t, _)| t.elapsed() < FRESH).map(|(_, r)| r.clone()), start)
    })?;
    if start {
        let begun = std::thread::Builder::new().name("card".into()).spawn(|| {
            if follow(FULL) == 0 {
                follow(PLAIN);
            }
            with(|w| {
                w.runs = false;
                let idle = w.asked.is_some_and(|t| t.elapsed() >= IDLE);
                w.not_before = (!idle).then(|| Instant::now() + AGAIN);
            });
        });
        if begun.is_err() {
            with(|w| w.runs = false);
        }
    }
    now
}

pub fn limit() -> Option<f64> {
    let (now, ask) = with(|w| {
        let ask = w.limit.is_none() && !w.limit_asked && !crate::power::on_battery();
        w.limit_asked |= ask;
        (w.limit, ask)
    })?;
    if ask {
        let _ = std::thread::Builder::new().name("card-limit".into()).spawn(|| {
            let Some((_job, child)) = begin(&["--query-gpu=power.limit", "--format=csv,noheader,nounits"]) else { return };
            let said = child.wait_with_output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().and_then(|l| l.trim().parse::<f64>().ok()));
            with(|w| w.limit = said.filter(|l| *l > 0.0));
        });
    }
    now
}

fn begin(args: &[&str]) -> Option<(Job, Child)> {
    let job = Job::new().ok()?;
    let mut child = Command::new(tool()?).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    if let Err(e) = unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())) } {
        log::debug(&format!("nvidia-smi: {e}"));
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    Some((job, child))
}

fn follow(fields: &str) -> usize {
    let Some((_job, mut child)) = begin(&[&format!("--query-gpu={fields}"), "--format=csv,noheader,nounits", "-lms", "2000"]) else { return 0 };
    let mut count = 0;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let r = parse(&line);
            let mut wanted = true;
            with(|w| {
                if r.temp.is_some() && w.latest.as_ref().is_none_or(|(t, _)| t.elapsed() > Duration::from_millis(500)) {
                    w.limit = r.limit.filter(|l| *l > 0.0).or(w.limit);
                    w.latest = Some((Instant::now(), r));
                    count += 1;
                }
                wanted = w.asked.is_some_and(|t| t.elapsed() < IDLE);
            });
            if !wanted {
                break;
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_tool_reads_as_the_panel_wants() {
        let r = parse("45, 12, 3, 31.42, 210, 1536, 30, 200.00, Not Active, Not Active, Active");
        let want = Reading { temp: Some(45.0), load: Some(12.0), mem_load: Some(3.0), power: Some(31.42), clock: Some(210.0), vram: Some(1.5), fan: Some(30.0), limit: Some(200.0), power_cap: Some(false), hot: Some(true) };
        assert_eq!(r, want);
        let r = parse("50, 0, 0, [N/A], 210, 900, [N/A], [N/A]");
        assert_eq!((r.temp, r.power, r.fan, r.limit, r.power_cap, r.hot), (Some(50.0), None, None, None, None, None));
        assert_eq!(parse("ERROR: The argument is not valid"), Reading::default());
    }
}
