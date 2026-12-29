use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel, sync_channel};
use std::time::{Duration, Instant};

use super::ffmpeg::{self, Running};
use super::plan::{Own, TAMED, seek};
use super::sound::Sound;
use super::window::{Tell, Told};
use crate::log;

pub struct Frame {
    pub size: (u32, u32),
    pub px: Vec<u8>,
}

const MOST_FPS: f64 = 30.0;
pub const STRIP: usize = 12;

pub struct Reel {
    pub program: PathBuf,
    pub file: PathBuf,
    pub own: Own,
    plain: AtomicBool,
}

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|w| w.to_string()).collect()
}

impl Reel {
    pub fn new(program: PathBuf, file: PathBuf, own: Own) -> Reel {
        Reel { program, file, own, plain: AtomicBool::new(false) }
    }

    fn args(&self, before: &[&str], at: f64, after: &[&str], size: (u32, u32), fps: Option<f64>) -> Vec<String> {
        let mut a = words(&["-hide_banner", "-nostdin", "-v", "error"]);
        a.extend(words(before));
        a.extend(seek(&self.own, at));
        a.extend(words(&["-i", &self.file.to_string_lossy()]));
        a.extend(words(after));
        let mut f = String::new();
        if self.own.woven {
            f += "yadif=deint=interlaced,";
        }
        if let Some(fps) = fps {
            f += &format!("fps={fps},");
        }
        f += &format!("scale={}:{}:flags=bilinear", size.0, size.1);
        if self.own.hdr.is_some() && !self.plain.load(Ordering::Relaxed) {
            f += &format!(",{TAMED}");
        }
        a.extend(words(&["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &f, "-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"]));
        a
    }

    pub fn still(&self, at: f64, size: (u32, u32), quick: bool, enough: &dyn Fn() -> bool) -> Option<Frame> {
        let long = size.0 as usize * size.1 as usize * 4;
        let look = |at: f64| ffmpeg::ask(&self.program, &self.args(if quick { &["-noaccurate_seek"] } else { &[] }, at, &["-frames:v", "1"], size, None), enough);
        for back in [0.0, 2.0 / self.own.fps.clamp(1.0, 60.0), 1.0] {
            match look(at - back) {
                Ok(px) if px.len() >= long => return Some(Frame { size, px: px[..long].to_vec() }),
                Err(e) if e.is_empty() => return None,
                Err(_) if self.own.hdr.is_some() && !self.plain.swap(true, Ordering::Relaxed) => return self.still(at, size, quick, enough),
                Err(e) if at - back <= 0.0 || back >= 1.0 => {
                    log::debug(&format!("film: no picture at {at}: {e}"));
                    return None;
                }
                _ => {}
            }
        }
        None
    }

    fn fps(&self) -> f64 {
        if self.own.fps.is_finite() && self.own.fps > 0.0 { self.own.fps.min(MOST_FPS) } else { MOST_FPS }
    }
}

type Place = (f64, (u32, u32));

const SLOW: Duration = Duration::from_millis(350);

pub struct Stills(Sender<Place>);

impl Stills {
    pub fn start(reel: Arc<Reel>, tell: Tell) -> Stills {
        let (say, hear) = channel();
        let _ = std::thread::Builder::new().name("film-still".into()).spawn(move || look(&reel, &hear, &tell));
        Stills(say)
    }

    pub fn ask(&self, at: f64, size: (u32, u32)) {
        let _ = self.0.send((at, size));
    }
}

fn look(reel: &Reel, hear: &Receiver<Place>, tell: &Tell) {
    let next = std::cell::Cell::new(None::<Place>);
    let gone = std::cell::Cell::new(false);
    let newer = || {
        loop {
            match hear.try_recv() {
                Ok(p) => next.set(Some(p)),
                Err(TryRecvError::Empty) => return next.get().is_some() || gone.get(),
                Err(TryRecvError::Disconnected) => {
                    gone.set(true);
                    return true;
                }
            }
        }
    };
    let (mut slow, mut any) = (false, false);
    while let Some((at, size)) = next.take().or_else(|| hear.recv().ok()) {
        if newer() && next.get().is_some() {
            continue;
        }
        if slow && let Some(frame) = reel.still(at, size, true, &|| gone.get()) {
            any = true;
            tell.say(Told::Frame { frame, at, run: 0 });
        }
        let since = Instant::now();
        let frame = reel.still(at, size, false, &|| newer() && (gone.get() || since.elapsed() > SLOW));
        slow = slow || since.elapsed() > SLOW;
        match frame {
            Some(frame) => {
                any = true;
                tell.say(Told::Frame { frame, at, run: 0 });
            }
            None if !any && !newer() => tell.say(Told::NoPicture),
            None => {}
        }
        if gone.get() {
            return;
        }
    }
}

pub fn strip(reel: Arc<Reel>, size: (u32, u32), gone: Arc<AtomicBool>, tell: Tell) {
    let next = Arc::new(AtomicU32::new(0));
    let quick = reel.own.seconds > 90.0;
    for _ in 0..3 {
        let (reel, next, gone, tell) = (reel.clone(), next.clone(), gone.clone(), tell.clone());
        let _ = std::thread::Builder::new().name("film-strip".into()).spawn(move || {
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed) as usize;
                if i >= STRIP || gone.load(Ordering::Relaxed) {
                    return;
                }
                let at = (i as f64 + 0.5) * reel.own.seconds / STRIP as f64;
                if let Some(frame) = reel.still(at, size, quick, &|| gone.load(Ordering::Relaxed)) {
                    tell.say(Told::Strip(i, frame));
                }
            }
        });
    }
}

pub struct Play {
    stop: Arc<AtomicBool>,
    pub run: u32,
}

impl Drop for Play {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct Asked {
    pub from: f64,
    pub to: f64,
    pub size: (u32, u32),
    pub muted: Arc<AtomicBool>,
    pub waiting: Arc<AtomicU32>,
}

const LATE: f64 = 0.25;
const NAP: Duration = Duration::from_millis(8);
const STUCK: Duration = Duration::from_millis(1_500);

struct Clock {
    sound: Option<Sound>,
    base: f64,
    since: Option<Instant>,
    heard: (f64, Instant),
}

impl Clock {
    fn new(sound: Option<Sound>) -> Clock {
        Clock { sound, base: 0.0, since: None, heard: (0.0, Instant::now()) }
    }

    fn now(&mut self) -> f64 {
        let going = self.since.is_some();
        if let Some(s) = &self.sound {
            match s.at() {
                Some(t) if !going || t > self.heard.0 || self.heard.1.elapsed() < STUCK => {
                    if t > self.heard.0 || !going {
                        self.heard = (t, Instant::now());
                    }
                    self.base = t;
                    self.since = going.then(Instant::now);
                    return t;
                }
                _ => self.sound = None,
            }
        }
        self.base + self.since.map_or(0.0, |s| s.elapsed().as_secs_f64())
    }

    fn go(&mut self) {
        if self.since.is_none() {
            self.since = Some(Instant::now());
            self.heard.1 = Instant::now();
            if let Some(s) = &self.sound {
                s.go();
            }
        }
    }

    fn hold(&mut self) {
        if self.since.is_some() {
            self.base = self.now();
            self.since = None;
            if let Some(s) = &self.sound {
                s.hold();
            }
        }
    }
}

impl Play {
    pub fn start(reel: Arc<Reel>, asked: Asked, run: u32, tell: Tell) -> Play {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let _ = std::thread::Builder::new().name("film-play".into()).spawn(move || {
            let big = reel.own.w * reel.own.h > 1920 * 1088 || matches!(reel.own.codec.as_str(), "hevc" | "av1");
            let done = (big && play(&reel, &asked, run, true, &flag, &tell)) || play(&reel, &asked, run, false, &flag, &tell);
            if !flag.load(Ordering::Relaxed) {
                tell.say(if done { Told::Played(run) } else { Told::NoPicture });
            }
        });
        Play { stop, run }
    }
}

fn play(reel: &Reel, asked: &Asked, run: u32, card: bool, stop: &AtomicBool, tell: &Tell) -> bool {
    let (fps, long) = (reel.fps(), format!("{:.3}", (asked.to - asked.from).max(0.05)));
    let size = asked.size;
    let args = reel.args(if card { &["-hwaccel", "auto"] } else { &[] }, asked.from, &["-t", &long], size, Some(fps));
    let Ok(mut film) = Running::start(&reel.program, &args) else { return false };
    let Some(mut pipe) = film.out() else { return false };
    let (say, hear) = sync_channel::<Vec<u8>>(3);
    let _ = std::thread::Builder::new().name("film-read".into()).spawn(move || {
        loop {
            let mut px = vec![0u8; size.0 as usize * size.1 as usize * 4];
            if pipe.read_exact(&mut px).is_err() || say.send(px).is_err() {
                return;
            }
        }
    });
    let sound = reel.own.sound.as_ref().and_then(|_| {
        let mut args = words(&["-hide_banner", "-nostdin", "-v", "error"]);
        args.extend(seek(&reel.own, asked.from));
        args.extend(words(&["-i", &reel.file.to_string_lossy(), "-t", &long, "-map", "0:a:0", "-ac", "2", "-ar", "48000", "-f", "s16le", "pipe:1"]));
        Sound::start(&reel.program, &args, asked.muted.clone())
    });
    let mut clock = Clock::new(sound);
    let stopped = || stop.load(Ordering::Relaxed);
    let (mut i, mut missed) = (0u32, 0);
    while !stopped() {
        let due = f64::from(i) / fps;
        match hear.recv_timeout(NAP) {
            Ok(px) => {
                clock.go();
                loop {
                    let left = due - clock.now();
                    if left <= 0.0 || stopped() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs_f64(left).min(NAP));
                }
                i += 1;
                let late = clock.now() > due + 1.5 / fps && missed < 6;
                if stopped() || late || asked.waiting.load(Ordering::Relaxed) > 1 {
                    missed += 1;
                    continue;
                }
                missed = 0;
                asked.waiting.fetch_add(1, Ordering::Relaxed);
                tell.say(Told::Frame { frame: Frame { size, px }, at: asked.from + due, run });
            }
            Err(RecvTimeoutError::Timeout) => {
                if clock.now() > due + LATE {
                    clock.hold();
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    i > 0 || stopped()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_sound_the_clock_goes_on_by_itself_and_can_be_held() {
        let mut c = Clock::new(None);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(c.now(), 0.0, "until the first picture is there");
        c.go();
        std::thread::sleep(Duration::from_millis(30));
        c.hold();
        let at = c.now();
        assert!((0.03..0.5).contains(&at), "{at}");
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(c.now(), at);
    }
}
