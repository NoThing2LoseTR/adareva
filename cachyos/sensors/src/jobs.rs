use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{dil, t};

const KEPT: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Done,
    Failed,
    Stopped,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Running => "suruyor",
            State::Done => "bitti",
            State::Failed => "hata",
            State::Stopped => "durdu",
        }
    }
}

struct Job {
    id: u64,
    state: State,
    part: f64,
    made: Vec<String>,
    error: String,
    step: String,
    note: String,
    sizes: String,
    missing: Vec<String>,
    stop: Arc<AtomicBool>,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct Progress {
    id: u64,
    stop: Arc<AtomicBool>,
}

impl Progress {
    pub fn quiet() -> Progress {
        Progress { id: 0, stop: Arc::new(AtomicBool::new(false)) }
    }

    pub fn unheard() -> Progress {
        Progress { id: u64::MAX, stop: Arc::new(AtomicBool::new(false)) }
    }

    fn change(&self, what: impl FnOnce(&mut Job)) {
        if let Ok(mut jobs) = JOBS.lock()
            && let Some(j) = jobs.iter_mut().find(|j| j.id == self.id)
        {
            what(j);
        }
    }

    pub fn set(&self, part: f64) {
        self.change(|j| j.part = part.clamp(0.0, 1.0));
        if self.id == 0 {
            let part = (part.clamp(0.0, 1.0) * 100.0).floor();
            if dil::turkish() {
                eprint!("\r  %{part:.0} ");
            } else {
                eprint!("\r  {part:.0}% ");
            }
        }
    }

    pub fn say(&self, step: &str) {
        self.change(|j| {
            if j.step != step {
                j.step = step.to_string();
                j.part = 0.0;
            }
        });
        if self.id == 0 {
            eprintln!("\r  {step}");
        }
    }

    pub fn note(&self, note: &str) {
        self.change(|j| j.note = note.to_string());
    }

    pub fn sizes(&self, sizes: &str) {
        self.change(|j| j.sizes = sizes.to_string());
    }

    pub fn miss(&self, id: &str) {
        self.change(|j| {
            if !j.missing.iter().any(|m| m == id) {
                j.missing.push(id.to_string());
            }
        });
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    #[cfg(test)]
    pub fn halt(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

pub fn start(work: impl FnOnce(&Progress) -> Result<Vec<String>, String> + Send + 'static) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let stop = Arc::new(AtomicBool::new(false));
    if let Ok(mut jobs) = JOBS.lock() {
        jobs.push(Job { id, state: State::Running, part: 0.0, made: Vec::new(), error: String::new(), step: String::new(), note: String::new(), sizes: String::new(), missing: Vec::new(), stop: stop.clone() });
        let extra = jobs.len().saturating_sub(KEPT);
        let finished: Vec<u64> = jobs.iter().filter(|j| j.state != State::Running).map(|j| j.id).take(extra).collect();
        jobs.retain(|j| !finished.contains(&j.id));
    }
    let progress = Progress { id, stop };
    let _ = std::thread::Builder::new().name(format!("job-{id}")).spawn(move || {
        let outcome = work(&progress);
        if let Ok(mut jobs) = JOBS.lock()
            && let Some(j) = jobs.iter_mut().find(|j| j.id == id)
        {
            match outcome {
                Ok(made) => {
                    j.state = if progress.stopped() { State::Stopped } else { State::Done };
                    j.part = 1.0;
                    j.made = made;
                }
                Err(e) => {
                    j.state = if progress.stopped() { State::Stopped } else { State::Failed };
                    j.error = e;
                }
            }
        }
    });
    id
}

pub fn status(id: u64) -> Option<Value> {
    let jobs = JOBS.lock().ok()?;
    let j = jobs.iter().find(|j| j.id == id)?;
    Some(json!({
        "no": j.id, "durum": j.state.word(), "ilerleme": (j.part * 1000.0).round() / 1000.0, "yapilan": j.made, "hata": j.error,
        "adim": j.step, "not": j.note, "boylar": j.sizes, "eksik": j.missing,
    }))
}

fn about<T>(id: u64, what: impl FnOnce(&Job) -> T) -> Option<T> {
    JOBS.lock().ok()?.iter().find(|j| j.id == id).map(what)
}

pub fn runs(id: u64) -> bool {
    about(id, |j| j.state == State::Running) == Some(true)
}

pub fn any_of(which: &dyn Fn(u64) -> bool) -> bool {
    JOBS.lock().is_ok_and(|all| all.iter().any(|j| j.state == State::Running && which(j.id)))
}

pub fn how_far(id: u64) -> Option<(f64, String)> {
    about(id, |j| (j.part, j.step.clone()))
}

pub fn why_failed(id: u64) -> Option<String> {
    about(id, |j| (j.state == State::Failed).then(|| j.error.clone())).flatten()
}

pub fn stop(id: u64) -> bool {
    let Ok(jobs) = JOBS.lock() else { return false };
    match jobs.iter().find(|j| j.id == id) {
        Some(j) => {
            j.stop.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut out = lines[lines.len().saturating_sub(3)..].join(" · ");
    if out.chars().count() > 300 {
        out = out.chars().take(300).collect::<String>() + "…";
    }
    out
}

fn worked(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut rest = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    Some(rest.next()?.parse::<u64>().ok()? + rest.next()?.parse::<u64>().ok()?)
}

const STUCK: Duration = Duration::from_secs(60);

fn wait(mut child: Child, progress: &Progress, (most, stuck): (Duration, Option<Duration>), errors: std::thread::JoinHandle<String>, meanwhile: &mut dyn FnMut()) -> Result<(), String> {
    let started = Instant::now();
    let mut last = (worked(child.id()), started);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let said = errors.join().unwrap_or_default();
                return if status.success() { Ok(()) } else { Err(tail(&said)) };
            }
            Ok(None) if progress.stopped() || started.elapsed() > most => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if progress.stopped() { t!("Durduruldu").into() } else { t!("Çok uzun sürdü").into() });
            }
            Ok(None) => {
                let now = worked(child.id());
                if now != last.0 {
                    last = (now, Instant::now());
                } else if stuck.is_some_and(|s| last.1.elapsed() > s) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("stuck".into());
                }
                meanwhile();
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

pub fn run(cmd: Command, progress: &Progress, most: Duration) -> Result<String, String> {
    run_while(cmd, progress, most, &mut || {})
}

pub fn run_while(mut cmd: Command, progress: &Progress, most: Duration, meanwhile: &mut dyn FnMut()) -> Result<String, String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().ok_or("no output")?;
    let mut err = child.stderr.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let errors = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    wait(child, progress, (most, None), errors, meanwhile)?;
    Ok(reader.join().unwrap_or_default())
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}
const SIGINT: i32 = 2;
const SIGKILL: i32 = 9;
const TIDY: Duration = Duration::from_secs(3);

pub fn end_group(child: &mut Child) {
    let group = -(child.id() as i32);
    let told = Instant::now();
    unsafe { kill(group, SIGINT) };
    while told.elapsed() < TIDY && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(50));
    }
    unsafe { kill(group, SIGKILL) };
    let _ = child.wait();
}

pub struct Said {
    pub out: String,
    pub errors: String,
}

pub fn run_lines(mut cmd: Command, progress: &Progress, most: Duration, line: &mut dyn FnMut(&str)) -> Result<Said, String> {
    let mut child = cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().ok_or("no output")?;
    let err = child.stderr.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = out.read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    let (tx, lines) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(err).split(b'\n').map_while(Result::ok) {
            if tx.send(String::from_utf8_lossy(&l).trim().to_string()).is_err() {
                break;
            }
        }
    });
    let started = Instant::now();
    let mut errors = String::new();
    loop {
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(l) if !l.is_empty() => {
                line(&l);
                errors.push_str(&l);
                errors.push('\n');
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if progress.stopped() || started.elapsed() > most {
            end_group(&mut child);
            return Err(if progress.stopped() { t!("Durduruldu").into() } else { t!("Çok uzun sürdü").into() });
        }
    }
    let _ = child.wait();
    Ok(Said { out: reader.join().unwrap_or_default(), errors: tail(&errors) })
}

pub fn ffmpeg(args: &[&str], seconds: Option<f64>, progress: &Progress, (from, to): (f64, f64)) -> Result<(), String> {
    let exe = which("ffmpeg").ok_or(t!("ffmpeg kurulu değil"))?;
    let mut child = Command::new(exe)
        .args(["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-progress", "pipe:1", "-nostats"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let out = child.stdout.take().ok_or("no output")?;
    let mut err = child.stderr.take().ok_or("no output")?;
    let shown = progress.clone();
    let _counter = std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let (Some(us), Some(total)) = (line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()), seconds)
                && total > 0.0
            {
                shown.set(from + (to - from) * (us / 1e6 / total).clamp(0.0, 1.0));
            }
        }
    });
    let errors = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    wait(child, progress, (Duration::from_secs(6 * 3600), Some(STUCK)), errors, &mut || {})
}

pub fn free_name(dir: &Path, stem: &str, ending: &str) -> PathBuf {
    let numbered = |n: u32| match n {
        1 => dir.join(format!("{stem}.{ending}")),
        n => dir.join(format!("{stem} ({n}).{ending}")),
    };
    (1..1000).map(numbered).find(|p| !p.exists()).unwrap_or_else(|| numbered(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_waits_for_ever_is_ended() {
        let asleep = |secs: &str| Command::new("sleep").arg(secs).spawn().unwrap();
        let none = || std::thread::spawn(String::new);
        let begun = Instant::now();
        let got = wait(asleep("30"), &Progress::unheard(), (Duration::from_secs(60), Some(Duration::from_secs(1))), none(), &mut || {});
        assert_eq!((got, begun.elapsed() < Duration::from_secs(5)), (Err("stuck".into()), true));
        assert_eq!(wait(asleep("2"), &Progress::unheard(), (Duration::from_secs(60), None), none(), &mut || {}), Ok(()));
        assert!(worked(std::process::id()).is_some() && worked(u32::MAX).is_none());
    }

    #[test]
    fn a_job_says_how_it_went() {
        let id = start(|p| {
            p.set(0.5);
            Ok(vec!["/tmp/a.png".into()])
        });
        let failed = start(|_| Err("olmadı".into()));
        std::thread::sleep(Duration::from_millis(200));
        let s = status(id).unwrap();
        assert_eq!((s["durum"].as_str(), s["ilerleme"].as_f64(), s["yapilan"][0].as_str()), (Some("bitti"), Some(1.0), Some("/tmp/a.png")));
        let f = status(failed).unwrap();
        assert_eq!((f["durum"].as_str(), f["hata"].as_str()), (Some("hata"), Some("olmadı")));
        assert!(status(999_999).is_none());
    }

    #[test]
    fn a_stopped_job_is_stopped() {
        let id = start(|p| {
            while !p.stopped() {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err("Durduruldu".into())
        });
        assert!(stop(id));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(status(id).unwrap()["durum"], "durdu");
    }

    #[test]
    fn a_free_name_is_found_beside_taken_ones() {
        let dir = std::env::temp_dir().join(format!("adareva-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_name(&dir, "a", "png"), dir.join("a.png"));
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        std::fs::write(dir.join("a (2).png"), b"x").unwrap();
        assert_eq!(free_name(&dir, "a", "png"), dir.join("a (3).png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_that_fails_says_why_in_its_last_lines() {
        let e = run(sh("echo one >&2; echo two >&2; exit 3"), &Progress::quiet(), Duration::from_secs(5)).unwrap_err();
        assert_eq!(e, "one · two");
        assert_eq!(run(sh("echo ok"), &Progress::quiet(), Duration::from_secs(5)).unwrap(), "ok\n");
    }

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script]);
        c
    }

    #[test]
    fn the_lines_come_as_they_are_written_and_the_answer_even_of_a_failure() {
        let mut heard = Vec::new();
        let said = run_lines(sh("echo bir >&2; echo iki >&2; echo yanıt; exit 1"), &Progress::quiet(), Duration::from_secs(5), &mut |l| heard.push(l.to_string())).unwrap();
        assert_eq!((heard, said.out.as_str()), (vec!["bir".to_string(), "iki".into()], "yanıt\n"));
        assert_eq!(said.errors, "bir · iki");
    }

    #[test]
    fn stopping_ends_what_the_program_started_too() {
        let p = Progress::quiet();
        let flag = p.stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let mark = std::env::temp_dir().join(format!("adareva-grup-{}", std::process::id()));
        let script = format!("(trap '' INT; sleep 5; touch '{}') & wait", mark.display());
        let started = Instant::now();
        assert_eq!(run_lines(sh(&script), &p, Duration::from_secs(20), &mut |_| {}).err().as_deref(), Some("Durduruldu"));
        assert!(started.elapsed() < Duration::from_millis(4500), "{:?}", started.elapsed());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!mark.exists());
    }

    #[test]
    fn a_job_says_what_it_does_and_what_it_misses() {
        let id = start(|p| {
            p.set(0.7);
            p.say("İndiriliyor");
            p.note("Dönüştürülmedi: a.png");
            p.miss("pandoc");
            p.miss("pandoc");
            Err("olmadı".into())
        });
        std::thread::sleep(Duration::from_millis(200));
        let s = status(id).unwrap();
        assert_eq!((s["adim"].as_str(), s["ilerleme"].as_f64(), s["not"].as_str()), (Some("İndiriliyor"), Some(0.0), Some("Dönüştürülmedi: a.png")));
        assert_eq!(s["eksik"], json!(["pandoc"]));
    }
}
