use std::io::Read;
use std::path::Path;
use std::process::ChildStdout;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose, waveOutGetPosition, waveOutOpen, waveOutPause, waveOutPrepareHeader, waveOutReset, waveOutRestart, waveOutUnprepareHeader, waveOutWrite,
};
use windows::Win32::Media::{MMTIME, TIME_BYTES};
use windows::core::PSTR;

use super::ffmpeg::Running;

const RATE: u32 = 48_000;
const EACH: u32 = 4;
const PIECE: usize = (RATE * EACH / 25) as usize;
const PIECES: usize = 6;

#[derive(Clone, Copy)]
struct Out(HWAVEOUT);
unsafe impl Send for Out {}
unsafe impl Sync for Out {}

struct Shared {
    out: Out,
    stop: AtomicBool,
    over: AtomicBool,
}

pub struct Sound {
    shared: Arc<Shared>,
    feeder: Option<std::thread::JoinHandle<()>>,
}

impl Sound {
    pub fn start(program: &Path, args: &[String], muted: Arc<AtomicBool>) -> Option<Sound> {
        let how = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * EACH, nBlockAlign: EACH as u16, wBitsPerSample: 16, cbSize: 0 };
        let mut out = HWAVEOUT::default();
        if unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &how, None, None, CALLBACK_NULL) } != 0 {
            return None;
        }
        unsafe { waveOutPause(out) };
        let shared = Arc::new(Shared { out: Out(out), stop: AtomicBool::new(false), over: AtomicBool::new(false) });
        let mut sound = Sound { shared: shared.clone(), feeder: None };
        let mut run = Running::start(program, args).ok()?;
        let pipe = run.out()?;
        sound.feeder = std::thread::Builder::new()
            .name("film-sound".into())
            .spawn(move || {
                let _run = run;
                feed(&shared, pipe, &muted);
                shared.over.store(true, Ordering::Relaxed);
            })
            .ok();
        sound.feeder.is_some().then_some(sound)
    }

    pub fn go(&self) {
        unsafe { waveOutRestart(self.shared.out.0) };
    }

    pub fn hold(&self) {
        unsafe { waveOutPause(self.shared.out.0) };
    }

    pub fn at(&self) -> Option<f64> {
        if self.shared.over.load(Ordering::Relaxed) {
            return None;
        }
        let mut t = MMTIME { wType: TIME_BYTES, ..Default::default() };
        let told = unsafe { waveOutGetPosition(self.shared.out.0, &mut t, size_of::<MMTIME>() as u32) };
        (told == 0 && t.wType == TIME_BYTES).then(|| f64::from(unsafe { t.u.cb }) / f64::from(RATE * EACH))
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        unsafe { waveOutReset(self.shared.out.0) };
        if let Some(f) = self.feeder.take() {
            let _ = f.join();
        }
        unsafe { waveOutClose(self.shared.out.0) };
    }
}

fn feed(s: &Shared, mut pipe: ChildStdout, muted: &AtomicBool) {
    let mut room: Vec<Vec<u8>> = vec![vec![0; PIECE]; PIECES];
    let mut heads: Vec<WAVEHDR> = room.iter_mut().map(|r| WAVEHDR { lpData: PSTR(r.as_mut_ptr()), dwBufferLength: PIECE as u32, ..Default::default() }).collect();
    const SIZE: u32 = size_of::<WAVEHDR>() as u32;
    let heard = |h: &WAVEHDR| {
        let flags = unsafe { std::ptr::read_volatile(&raw const h.dwFlags) };
        flags == 0 || flags & WHDR_DONE != 0
    };
    let wait = |h: &WAVEHDR| {
        while !heard(h) && !s.stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    'all: for i in (0..PIECES).cycle() {
        wait(&heads[i]);
        if s.stop.load(Ordering::Relaxed) {
            break;
        }
        let mut n = 0;
        while n < PIECE {
            match pipe.read(&mut room[i][n..]) {
                Ok(0) | Err(_) if n == 0 => break 'all,
                Ok(0) | Err(_) => break,
                Ok(more) => n += more,
            }
        }
        let n = n - n % EACH as usize;
        if muted.load(Ordering::Relaxed) {
            room[i][..n].fill(0);
        }
        let h = &mut heads[i];
        unsafe {
            if h.dwFlags != 0 {
                waveOutUnprepareHeader(s.out.0, h, SIZE);
            }
            (h.dwFlags, h.dwBufferLength) = (0, n as u32);
            if waveOutPrepareHeader(s.out.0, h, SIZE) != 0 || waveOutWrite(s.out.0, h, SIZE) != 0 {
                break;
            }
        }
    }
    heads.iter().for_each(wait);
    if s.stop.load(Ordering::Relaxed) {
        unsafe { waveOutReset(s.out.0) };
    }
    for h in heads.iter_mut().filter(|h| h.dwFlags != 0) {
        unsafe { waveOutUnprepareHeader(s.out.0, h, SIZE) };
    }
}
