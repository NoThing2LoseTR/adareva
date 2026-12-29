use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use crate::log;
pub use crate::wallpaper::video::optimize::ffmpeg_and_probe as programs;
use crate::wallpaper::video::optimize::{hidden, progress_of};

const LOOK: Duration = Duration::from_millis(60);
const ASKED: Duration = Duration::from_secs(30);

pub struct Running(Child);

impl Running {
    pub fn start(program: &Path, args: &[String]) -> Result<Running, String> {
        let mut c: Command = hidden(program);
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c.spawn().map(Running).map_err(|e| e.to_string())
    }

    pub fn out(&mut self) -> Option<ChildStdout> {
        self.0.stdout.take()
    }

    fn troubles(&mut self) -> std::thread::JoinHandle<String> {
        let err = self.0.stderr.take();
        std::thread::spawn(move || {
            let mut all = Vec::new();
            if let Some(mut e) = err {
                let _ = e.read_to_end(&mut all);
            }
            String::from_utf8_lossy(&all).trim().chars().take(600).collect()
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

pub fn ask(program: &Path, args: &[String], enough: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    let mut c = Running::start(program, args)?;
    let (troubles, mut out) = (c.troubles(), c.out().ok_or("no output")?);
    let (say, hear) = channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = out.read_to_end(&mut all);
        let _ = say.send(all);
    });
    let until = Instant::now() + ASKED;
    loop {
        match hear.recv_timeout(LOOK / 3) {
            Ok(all) if !all.is_empty() => return Ok(all),
            Ok(_) => return Err(troubles.join().ok().filter(|t| !t.is_empty()).unwrap_or_else(|| "no answer".into())),
            Err(RecvTimeoutError::Disconnected) => return Err("no answer".into()),
            Err(RecvTimeoutError::Timeout) if enough() => return Err(String::new()),
            Err(RecvTimeoutError::Timeout) if Instant::now() > until => return Err("no answer in time".into()),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

pub fn run(program: &Path, args: &[String], seconds: f64, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<(), String> {
    let first = ["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-progress", "pipe:1", "-nostats"];
    let args: Vec<String> = first.iter().map(|a| a.to_string()).chain(args.iter().cloned()).collect();
    let mut c = Running::start(program, &args)?;
    let (troubles, out) = (c.troubles(), c.out().ok_or("no output")?);
    let (say, hear) = channel();
    std::thread::spawn(move || {
        for us in BufReader::new(out).lines().map_while(Result::ok).filter_map(|l| progress_of(&l)) {
            if say.send(us).is_err() {
                break;
            }
        }
    });
    loop {
        match hear.recv_timeout(LOOK) {
            Ok(us) if seconds > 0.0 => progress((us as f64 / 1e6 / seconds).clamp(0.0, 1.0) as f32),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(LOOK / 3),
        }
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        match c.0.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => {
                let said = troubles.join().unwrap_or_default();
                log::debug(&format!("film: ffmpeg ended with {s}: {said}"));
                return Err(said.lines().last().filter(|l| !l.is_empty()).unwrap_or("ffmpeg").into());
            }
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

pub struct Notes(pub PathBuf);

impl Notes {
    pub fn new() -> Notes {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        Notes(std::env::temp_dir().join(format!("adareva-film-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))))
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        for end in ["-0.log", "-0.log.mbtree", "-0.log.temp", "-0.log.mbtree.temp"] {
            let mut name = self.0.clone().into_os_string();
            name.push(end);
            let _ = std::fs::remove_file(name);
        }
    }
}
