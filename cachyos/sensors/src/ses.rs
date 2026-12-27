use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::{jobs, log, server};

const BANDS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sound {
    bands: [f32; BANDS],
    loud: f32,
    beat: f32,
}

impl Sound {
    fn mixed(&self, o: &Sound, k: f32) -> Sound {
        let m = |a: f32, b: f32| a + (b - a) * k;
        Sound { bands: std::array::from_fn(|i| m(self.bands[i], o.bands[i])), loud: m(self.loud, o.loud), beat: m(self.beat, o.beat) }
    }

    fn eased(&self, k: f32) -> Sound {
        Sound::default().mixed(self, k.clamp(0.0, 1.0))
    }

    fn made_up(ms: u64) -> Sound {
        const BEAT_MS: u64 = 500;
        let t = (ms % 1_000_000) as f32 / 1000.0;
        let beat = (-((ms % BEAT_MS) as f32) / 1000.0 * 7.0).exp();
        let bands = std::array::from_fn(|k| {
            let k = k as f32;
            let sway = 0.27 * (t * (1.3 + 0.17 * k) + k * 1.7).sin() + 0.2 * (t * (2.9 + 0.11 * k) + k * 0.9).sin();
            (0.36 + sway + 0.4 * beat * (1.0 - k / BANDS as f32)).clamp(0.04, 1.0)
        });
        Sound { bands, loud: 0.42 + 0.28 * beat, beat }
    }
}

const N: usize = 2048;
const HOP: usize = 512;
const LOW_HZ: f32 = 45.0;
const HIGH_HZ: f32 = 12_000.0;
const DRUM_HZ: (f32, f32) = (35.0, 130.0);
const RANGE_DB: f32 = 34.0;
const FLOOR_DB: f32 = -66.0;
const TILT_DB: f32 = 2.6;
const BEAT_GAP: f32 = 0.24;

struct Analyser {
    rate: f32,
    window: Vec<f32>,
    last: Vec<f32>,
    new: Vec<f32>,
    turns: Vec<(f32, f32)>,
    now: Sound,
    top: f32,
    drum: f32,
    usual: (f32, f32),
    since_beat: f32,
}

impl Analyser {
    fn new(rate: f32) -> Analyser {
        let tau = std::f32::consts::TAU;
        Analyser {
            rate,
            window: (0..N).map(|i| 0.5 - 0.5 * (tau * i as f32 / N as f32).cos()).collect(),
            last: vec![0.0; N],
            new: Vec::with_capacity(HOP * 4),
            turns: (0..N / 2).map(|i| (-tau * i as f32 / N as f32).sin_cos()).map(|(s, c)| (c, s)).collect(),
            now: Sound::default(),
            top: FLOOR_DB,
            drum: 0.0,
            usual: (0.0, 0.0),
            since_beat: 1.0,
        }
    }

    fn hear(&mut self, samples: impl Iterator<Item = f32>) {
        self.new.extend(samples);
        while self.new.len() >= HOP {
            self.last.drain(..HOP);
            self.last.extend(self.new.drain(..HOP));
            self.look();
        }
    }

    fn hush(&mut self, dt: f32) {
        self.settle(&[0.0; BANDS], false, dt);
    }

    fn powers(&self) -> Vec<f32> {
        let bits = N.trailing_zeros();
        let (mut re, mut im) = (vec![0.0f32; N], vec![0.0f32; N]);
        for i in 0..N {
            re[(i as u32).reverse_bits() as usize >> (32 - bits)] = self.last[i] * self.window[i];
        }
        let mut half = 1;
        while half < N {
            let step = N / (2 * half);
            for start in (0..N).step_by(2 * half) {
                for k in 0..half {
                    let (c, s) = self.turns[k * step];
                    let (a, b) = (start + k, start + k + half);
                    let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - x, im[a] - y);
                    (re[a], im[a]) = (re[a] + x, im[a] + y);
                }
            }
            half *= 2;
        }
        let full = (N as f32 / 4.0).powi(2);
        (0..N / 2).map(|i| (re[i] * re[i] + im[i] * im[i]) / full).collect()
    }

    fn look(&mut self) {
        let p = self.powers();
        let bin = |hz: f32| (hz * N as f32 / self.rate).clamp(1.0, (N / 2 - 2) as f32);
        let db = |x: f32| 10.0 * x.max(1e-12).log10();
        let octaves = (HIGH_HZ / LOW_HZ).log2();
        let level: [f32; BANDS] = std::array::from_fn(|k| {
            let hz = |k: f32| LOW_HZ * (octaves * k / BANDS as f32).exp2();
            let (a, b) = (bin(hz(k as f32)), bin(hz(k as f32 + 1.0)));
            let strongest = if b - a < 1.5 {
                let m = (a + b) / 2.0;
                let (i, t) = (m as usize, m.fract());
                p[i] * (1.0 - t) + p[i + 1] * t
            } else {
                p[a.round() as usize..=b.round() as usize].iter().copied().fold(0.0, f32::max)
            };
            db(strongest) + TILT_DB * octaves * k as f32 / BANDS as f32
        });
        let dt = HOP as f32 / self.rate;
        let loudest = level.iter().copied().fold(FLOOR_DB, f32::max);
        self.top = loudest.max(self.top - 5.0 * dt).max(FLOOR_DB + RANGE_DB / 2.0);
        let want = level.map(|l| ((l - (self.top - RANGE_DB)) / RANGE_DB).clamp(0.0, 1.0).powf(1.25));

        let (a, b) = (bin(DRUM_HZ.0) as usize, bin(DRUM_HZ.1).ceil() as usize);
        let drum = (p[a..=b].iter().sum::<f32>()).sqrt() / 10f32.powf((self.top - TILT_DB) / 20.0);
        let jump = (drum - self.drum).max(0.0);
        self.drum = drum;
        let beat = loudest > FLOOR_DB && self.since_beat >= BEAT_GAP && jump > self.usual.0 + 2.0 * self.usual.1 + 0.03;
        let k = 1.0 - (-dt / 1.2).exp();
        let off = (jump - self.usual.0).abs();
        self.usual = (self.usual.0 + (jump - self.usual.0) * k, self.usual.1 + (off - self.usual.1) * k);
        self.settle(&want, beat, dt);
    }

    fn settle(&mut self, want: &[f32; BANDS], beat: bool, dt: f32) {
        let (up, down) = (1.0 - (-dt * 40.0).exp(), 1.0 - (-dt * 9.0).exp());
        for (now, want) in self.now.bands.iter_mut().zip(want) {
            *now += (want - *now) * if want > now { up } else { down };
        }
        let loud = self.now.bands.iter().sum::<f32>() / BANDS as f32;
        self.now.loud = (loud * 1.5).min(1.0);
        self.since_beat += dt;
        if beat {
            (self.now.beat, self.since_beat) = (1.0, 0.0);
        } else {
            self.now.beat *= (-dt * 6.0).exp();
        }
    }
}

const RATE: u32 = 48_000;
const DEAF: Duration = Duration::from_millis(1200);
const GLIDE: f32 = 0.6;
const LEFT_ALONE: Duration = Duration::from_millis(2500);

struct Heard {
    sound: Sound,
    at: Instant,
    loud: Instant,
    asked: Instant,
}

static EAR: Mutex<Option<Arc<Mutex<Heard>>>> = Mutex::new(None);

fn millis() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn now() -> Sound {
    let ear = {
        let mut ear = EAR.lock().unwrap_or_else(|e| e.into_inner());
        ear.get_or_insert_with(|| {
            let t = Instant::now();
            let new = Arc::new(Mutex::new(Heard { sound: Sound::default(), at: t, loud: t, asked: t }));
            let theirs = new.clone();
            let _ = std::thread::Builder::new().name("ses".into()).spawn(move || listen(&theirs));
            new
        })
        .clone()
    };
    let mut h = ear.lock().unwrap_or_else(|e| e.into_inner());
    h.asked = Instant::now();
    let sound = h.sound.eased(1.0 - h.at.elapsed().as_secs_f32() / 0.4);
    match h.loud.elapsed().checked_sub(DEAF) {
        None => sound,
        Some(over) => sound.mixed(&Sound::made_up(millis()), (over.as_secs_f32() / GLIDE).min(1.0)),
    }
}

fn listen(ear: &Mutex<Heard>) {
    let mut failed = 0;
    loop {
        let began = Instant::now();
        if hear_output(ear) {
            *EAR.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return;
        }
        failed = if began.elapsed() < Duration::from_secs(1) { failed + 1 } else { 0 };
        std::thread::sleep(Duration::from_millis(if failed > 3 { 2000 } else { 300 }));
    }
}

fn left_alone(ear: &Mutex<Heard>) -> bool {
    ear.lock().unwrap_or_else(|e| e.into_inner()).asked.elapsed() > LEFT_ALONE
}

fn output() -> Option<String> {
    let out = Command::new("pactl").arg("get-default-sink").env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !name.is_empty() && !name.contains(char::is_whitespace)).then_some(name)
}

fn recorder(output: &str) -> io::Result<Child> {
    Command::new("parec")
        .args(["--raw", "--format=s16le", "--channels=1", &format!("--rate={RATE}"), "--latency-msec=20", "--client-name=Adareva", "--stream-name=Adareva"])
        .args(["--property=application.id=org.PulseAudio.pavucontrol", "--property=media.role=filter"])
        .arg(format!("--device={output}.monitor"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

fn hear_output(ear: &Mutex<Heard>) -> bool {
    const LOOKS: Duration = Duration::from_secs(3);
    let Some(name) = jobs::which("parec").and_then(|_| output()) else { return left_alone(ear) };
    let mut child = match recorder(&name) {
        Ok(c) => c,
        Err(e) => {
            log(&format!("ses: parec: {e}"));
            return left_alone(ear);
        }
    };
    let Some(mut from) = child.stdout.take() else { return left_alone(ear) };
    let mut analyser = Analyser::new(RATE as f32);
    let mut bytes = [0u8; 8192];
    let mut odd: Option<u8> = None;
    let (mut looked, mut at) = (Instant::now(), Instant::now());
    let nobody = loop {
        let mut loud = false;
        if server::readable(from.as_raw_fd(), Duration::from_millis(60)) {
            let n = match from.read(&mut bytes) {
                Ok(n) if n > 0 => n,
                _ => break left_alone(ear),
            };
            let all: Vec<u8> = odd.take().into_iter().chain(bytes[..n].iter().copied()).collect();
            if all.len() % 2 == 1 {
                odd = all.last().copied();
            }
            let samples = all.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0);
            loud = samples.clone().any(|s| s.abs() > 1e-4);
            analyser.hear(samples);
        } else {
            analyser.hush(at.elapsed().as_secs_f32());
        }
        at = Instant::now();
        {
            let mut h = ear.lock().unwrap_or_else(|e| e.into_inner());
            (h.sound, h.at) = (analyser.now, at);
            if loud {
                h.loud = at;
            }
            if h.asked.elapsed() > LEFT_ALONE {
                break true;
            }
        }
        if looked.elapsed() > LOOKS {
            looked = Instant::now();
            if output().is_some_and(|o| o != name) {
                break false;
            }
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    nobody
}

fn line(s: &Sound) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(2 * BANDS + 5);
    for v in s.bands.iter().chain([&s.loud, &s.beat]) {
        let _ = write!(out, "{:02x}", (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    out.push('\n');
    out
}

pub fn stream(to: &mut impl Write) -> io::Result<()> {
    const LASTS: Duration = Duration::from_secs(8);
    const EVERY: Duration = Duration::from_millis(25);
    to.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
    let end = Instant::now() + LASTS;
    while Instant::now() < end {
        to.write_all(line(&now()).as_bytes())?;
        to.flush()?;
        std::thread::sleep(EVERY);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = super::RATE as f32;

    fn song(seconds: f32) -> Vec<f32> {
        let tau = std::f32::consts::TAU;
        (0..(RATE * seconds) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let d = t % 0.5;
                let drum = (tau * 58.0 * d).sin() * (-d * 18.0).exp();
                let note = [330.0, 392.0, 440.0, 523.0][(t * 4.0) as usize % 4];
                0.6 * drum + 0.12 * (tau * note * t).sin() + 0.05 * (tau * note * 3.0 * t).sin()
            })
            .collect()
    }

    #[test]
    fn a_tone_is_heard_where_it_is() {
        for (hz, near) in [(60.0, 0.05), (1000.0, 0.555), (8000.0, 0.93)] {
            let mut a = Analyser::new(RATE);
            a.hear((0..48_000).map(|i| 0.3 * (std::f32::consts::TAU * hz * i as f32 / RATE).sin()));
            let top = (0..BANDS).max_by(|x, y| a.now.bands[*x].total_cmp(&a.now.bands[*y])).unwrap() as f32 / (BANDS - 1) as f32;
            assert!((top - near).abs() < 0.09, "{hz} Hz at {top}");
            assert!(a.now.bands.iter().copied().fold(0.0, f32::max) > 0.85);
        }
    }

    #[test]
    fn a_drum_twice_a_second_gives_two_beats_a_second() {
        let mut a = Analyser::new(RATE);
        let (mut beats, mut was) = (Vec::new(), 0.0);
        for (i, block) in song(8.0).chunks(HOP).enumerate() {
            a.hear(block.iter().copied());
            if a.now.beat > was + 0.3 {
                beats.push(i as f32 * HOP as f32 / RATE);
            }
            was = a.now.beat;
        }
        let late: Vec<f32> = beats.iter().copied().filter(|t| *t > 1.0).collect();
        assert!((13..=15).contains(&late.len()), "{beats:?}");
        assert!(late.windows(2).all(|w| (w[1] - w[0] - 0.5).abs() < 0.03), "{late:?}");
    }

    #[test]
    fn a_quiet_song_moves_as_much_as_a_loud_one_and_silence_not_at_all() {
        let heard = |k: f32| {
            let mut a = Analyser::new(RATE);
            a.hear(song(3.0).into_iter().map(|s| s * k));
            a.now
        };
        let (loud, quiet) = (heard(1.0), heard(0.05));
        assert!((loud.loud - quiet.loud).abs() < 0.12 && loud.loud > 0.1, "{} {}", loud.loud, quiet.loud);
        assert!(heard(0.0) == Sound::default());
        let mut a = Analyser::new(RATE);
        a.hear(song(2.0).into_iter());
        for _ in 0..20 {
            a.hush(0.06);
        }
        assert!(a.now.loud < 0.01 && a.now.beat < 0.01);
    }

    #[test]
    fn made_up_music_stays_in_bounds_and_moves_smoothly() {
        for from in [0, 3_000_000_000u64] {
            let mut was = Sound::made_up(from);
            for ms in (from..from + 6_000).step_by(16) {
                let s = Sound::made_up(ms);
                assert!(s.bands.iter().all(|b| (0.0..=1.0).contains(b)));
                if ms % 500 > 16 {
                    assert!(s.bands.iter().zip(&was.bands).all(|(a, b)| (a - b).abs() < 0.12), "{ms}");
                }
                was = s;
            }
        }
        let s = Sound::made_up(100);
        assert_eq!(s.eased(0.0), Sound::default());
        assert_eq!(s.eased(1.0), s);
    }

    #[test]
    fn a_line_says_every_part_in_two_digits() {
        let mut s = Sound::default();
        (s.bands[0], s.bands[1], s.loud, s.beat) = (1.0, 0.5, 0.2, 2.0);
        let l = line(&s);
        assert_eq!(l.len(), 2 * BANDS + 5);
        assert!(l.starts_with("ff8000") && l.ends_with("33ff\n"), "{l}");
    }
}
