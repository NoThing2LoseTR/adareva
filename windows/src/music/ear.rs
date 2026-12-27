use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::core::{HSTRING, Result};

use crate::log;

pub const BANDS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sound {
    pub bands: [f32; BANDS],
    pub loud: f32,
    pub beat: f32,
}

impl Sound {
    pub fn at(&self, at: f32) -> f32 {
        let x = at.clamp(0.0, 1.0) * (BANDS - 1) as f32;
        let i = (x as usize).min(BANDS - 2);
        let t = x - i as f32;
        let b = |k: usize| self.bands[k.min(BANDS - 1)];
        let (before, a, c, after) = (b(i.saturating_sub(1)), b(i), b(i + 1), b(i + 2));
        let bend = 2.0 * before - 5.0 * a + 4.0 * c - after + t * (3.0 * (a - c) + after - before);
        (a + 0.5 * t * (c - before + t * bend)).clamp(0.0, 1.0)
    }

    fn mixed(&self, o: &Sound, k: f32) -> Sound {
        let m = |a: f32, b: f32| a + (b - a) * k;
        Sound { bands: std::array::from_fn(|i| m(self.bands[i], o.bands[i])), loud: m(self.loud, o.loud), beat: m(self.beat, o.beat) }
    }

    pub fn eased(&self, k: f32) -> Sound {
        Sound::default().mixed(self, k.clamp(0.0, 1.0))
    }

    pub fn made_up(ms: u64) -> Sound {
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

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    heard: Mutex<(Sound, u64, u64)>,
}

pub struct Ear {
    shared: Arc<Shared>,
    pub output: Option<String>,
    since: u64,
}

const DEAF_MS: u64 = 1_200;
const GLIDE_MS: f32 = 600.0;

impl Ear {
    pub fn start(output: Option<String>) -> Ear {
        let shared = Arc::new(Shared::default());
        let (theirs, id) = (shared.clone(), output.clone());
        let spawned = std::thread::Builder::new().name("music-ear".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            while !theirs.stop.load(Ordering::Relaxed) {
                if let Err(e) = listen(&theirs, id.as_deref()) {
                    log::debug(&format!("music ear: {e}"));
                }
                std::thread::sleep(Duration::from_millis(400));
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("music ear: {e}"));
        }
        Ear { shared, output, since: now_ms() }
    }

    pub fn now(&self) -> Sound {
        let now = now_ms();
        let Ok((sound, at, last)) = self.shared.heard.lock().map(|h| *h) else { return Sound::made_up(now) };
        let sound = sound.eased(1.0 - now.saturating_sub(at) as f32 / 400.0);
        let quiet = now.saturating_sub(last.max(self.since));
        if quiet <= DEAF_MS { sound } else { sound.mixed(&Sound::made_up(now), ((quiet - DEAF_MS) as f32 / GLIDE_MS).min(1.0)) }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn device(all: &IMMDeviceEnumerator, id: Option<&str>) -> Result<IMMDevice> {
    unsafe {
        match id {
            Some(id) => all.GetDevice(&HSTRING::from(id)),
            None => all.GetDefaultAudioEndpoint(eRender, eConsole),
        }
    }
}

fn id_of(d: &IMMDevice) -> Option<String> {
    unsafe {
        let p = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Float,
    Short,
    Long,
}

fn kind_of(f: &WAVEFORMATEX) -> Option<Kind> {
    const PCM: u32 = 1;
    const FLOAT: u32 = 3;
    const EXTENSIBLE: u16 = 0xFFFE;
    let tag = if f.wFormatTag == EXTENSIBLE {
        let long = unsafe { &*std::ptr::from_ref(f).cast::<WAVEFORMATEXTENSIBLE>() };
        let sub = long.SubFormat;
        sub.data1
    } else {
        u32::from(f.wFormatTag)
    };
    match (tag, f.wBitsPerSample) {
        (FLOAT, 32) => Some(Kind::Float),
        (PCM, 16) => Some(Kind::Short),
        (PCM, 32) => Some(Kind::Long),
        _ => None,
    }
}

fn mono(bytes: &[u8], channels: usize, kind: Kind) -> impl Iterator<Item = f32> + '_ {
    let size = if kind == Kind::Short { 2 } else { 4 };
    let one = move |s: &[u8]| match kind {
        Kind::Float => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        Kind::Short => f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.0,
        Kind::Long => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
    };
    bytes.chunks_exact(size * channels.max(1)).map(move |frame| {
        let v = frame.chunks_exact(size).map(one).sum::<f32>() / channels.max(1) as f32;
        if v.is_finite() { v } else { 0.0 }
    })
}

fn listen(shared: &Shared, id: Option<&str>) -> Result<()> {
    const EVERY: Duration = Duration::from_millis(8);
    const LOOKS: u32 = 250;
    const BUFFER: i64 = 2_000_000;
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let output = device(&all, id)?;
        let mine = id_of(&output);
        let client: IAudioClient = output.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (rate, channels, kind) = ((*format).nSamplesPerSec as f32, (*format).nChannels as usize, kind_of(&*format));
        let begun = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, BUFFER, 0, format, None);
        CoTaskMemFree(Some(format.cast()));
        begun?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut analyser = Analyser::new(rate.max(8_000.0));
        let (mut at, mut looks) = (now_ms(), 0);
        while !shared.stop.load(Ordering::Relaxed) {
            std::thread::sleep(EVERY);
            let mut came = false;
            let mut loud = false;
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                came |= frames > 0;
                if let Some(kind) = kind.filter(|_| !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0) {
                    let size = if kind == Kind::Short { 2 } else { 4 };
                    let bytes = std::slice::from_raw_parts(data.cast_const(), frames as usize * channels * size);
                    loud |= mono(bytes, channels, kind).any(|s| s.abs() > 1e-4);
                    analyser.hear(mono(bytes, channels, kind));
                } else {
                    analyser.hear(std::iter::repeat_n(0.0, frames as usize));
                }
                capture.ReleaseBuffer(frames)?;
            }
            let now = now_ms();
            if came {
                at = now;
            } else if now.saturating_sub(at) > 60 {
                analyser.hush((now - at) as f32 / 1000.0);
                at = now;
            }
            if let Ok(mut h) = shared.heard.lock() {
                *h = (analyser.now, now, if loud { now } else { h.2 });
            }
            looks += 1;
            if id.is_none() && looks % LOOKS == 0 && device(&all, None).ok().and_then(|d| id_of(&d)) != mine {
                break;
            }
        }
        client.Stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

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
        for (k, band) in s.bands.iter().enumerate() {
            assert!((s.at(k as f32 / (BANDS - 1) as f32) - band).abs() < 1e-4);
        }
        assert_eq!(s.eased(0.0), Sound::default());
        assert_eq!(s.eased(1.0), s);
    }

    #[test]
    fn samples_are_read_as_they_are_written() {
        let f: Vec<u8> = [0.5f32, -0.25, 1.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(mono(&f, 2, Kind::Float).collect::<Vec<_>>(), [0.125, 0.5]);
        let s: Vec<u8> = [16384i16, 16384, -32768, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(mono(&s, 2, Kind::Short).collect::<Vec<_>>(), [0.5, -0.5]);
        let nan: Vec<u8> = f32::NAN.to_le_bytes().to_vec();
        assert_eq!(mono(&nan, 1, Kind::Float).collect::<Vec<_>>(), [0.0]);
        let format = |tag, bits| WAVEFORMATEX { wFormatTag: tag, wBitsPerSample: bits, ..Default::default() };
        assert_eq!((kind_of(&format(3, 32)), kind_of(&format(1, 16)), kind_of(&format(1, 24))), (Some(Kind::Float), Some(Kind::Short), None));
    }
}
