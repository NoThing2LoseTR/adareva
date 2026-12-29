use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use windows::Foundation::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};
use windows::Media::Editing::MediaClip;
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows::core::{HSTRING, Result};

use super::convert::To;
use super::film::plan::{self, ALL_OF_IT, Goal, Numbers, Own, Wish};
use crate::i18n::{tr, trf};
use crate::log;

const LOOK: Duration = Duration::from_millis(100);

fn profile(to: To) -> Result<MediaEncodingProfile> {
    match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High),
        To::M4a => MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High),
        To::Flac => MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High),
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto),
        _ => MediaEncodingProfile::CreateWav(AudioEncodingQuality::High),
    }
}

fn why(reason: TranscodeFailureReason) -> &'static str {
    match reason {
        TranscodeFailureReason::CodecNotFound => tr("Windows has no support for this file's format"),
        TranscodeFailureReason::InvalidProfile => tr("This file can't be made into that format"),
        _ => tr("This file couldn't be converted"),
    }
}

pub fn convert(from: &Path, to_file: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> std::result::Result<(), String> {
    or_said(run(from, to_file, to, stop, progress))
}

type Outcome = std::result::Result<(), String>;

fn or_said(done: Result<Outcome>) -> Outcome {
    done.unwrap_or_else(|e| {
        log::debug(&format!("convert: {e}"));
        Err(tr("This file couldn't be converted").into())
    })
}

pub fn own(file: &Path) -> Option<Own> {
    let read = || -> Result<Own> {
        let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?;
        let all = MediaEncodingProfile::CreateFromFileAsync(&source)?.join()?;
        let film = all.Video()?;
        let (n, d) = film.FrameRate().and_then(|r| Ok((r.Numerator()?, r.Denominator()?))).unwrap_or((0, 0));
        let seconds = MediaClip::CreateFromFileAsync(&source)?.join()?.OriginalDuration()?.duration as f64 / 1e7;
        let codec = film.Subtype()?.to_string_lossy().to_lowercase();
        let ending = super::convert::ending_of(&file.to_string_lossy());
        Ok(Own {
            w: film.Width()?,
            h: film.Height()?,
            fps: if n > 0 && d > 0 { f64::from(n) / f64::from(d) } else { 30.0 },
            seconds,
            rate: f64::from(film.Bitrate()?),
            codec: if codec.starts_with("av") { "av1".into() } else { codec },
            sound: all.Audio().and_then(|a| a.Subtype()).ok().map(|a| a.to_string_lossy().to_lowercase()),
            wide: 1.0,
            boxed: matches!(ending.as_str(), "mp4" | "mov" | "m4v"),
            bytes: file.metadata().map(|m| m.len()).unwrap_or(0),
            ..Own::default()
        })
    };
    read().inspect_err(|e| log::debug(&format!("convert: Windows can't read the film: {e}"))).ok()
}

pub fn can(wish: &Wish) -> bool {
    wish.time.is_none() && wish.turn.is_multiple_of(4) && !wish.mirror && wish.part == ALL_OF_IT
}

pub fn film(from: &Path, to_file: &Path, own: &Own, wish: &Wish, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    if !can(wish) {
        return Err(trf("{} is needed for it", &[&"FFmpeg"]));
    }
    let same = wish.goal == Goal::Source && wish.side.is_none();
    or_said(match (same, wish.silent) {
        (true, true) => run_silent(from, to_file, stop, progress),
        (true, false) => run(from, to_file, To::Mp4, stop, progress),
        _ => run_film(from, to_file, own, wish, stop, progress),
    })
}

fn rate(own: &Own, wish: &Wish, n: &Numbers) -> u32 {
    if wish.goal != Goal::Source || own.rate <= 0.0 {
        return n.video;
    }
    let points = |s: (u32, u32)| f64::from(s.0.max(1)) * f64::from(s.1.max(1));
    let same = own.worth() * 1.3 * (points(n.size) / points((own.w, own.h))).powf(0.75);
    same.clamp(500_000.0, f64::from(n.video.max(500_000))) as u32
}

fn run_film(from: &Path, to_file: &Path, own: &Own, wish: &Wish, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
    let own_rate = MediaEncodingProfile::CreateFromFileAsync(&source)?.join()?.Video()?.FrameRate().and_then(|r| Ok((r.Numerator()?, r.Denominator()?))).unwrap_or((0, 0));
    let mb = wish.goal.mb();
    let long = || Ok(Err(super::film::too_long(mb.unwrap_or(0))));
    let (mut less, mut from_part) = (1.0, 0.0f32);
    for _ in 0..plan::TRIES {
        let Some(n) = plan::numbers(own, wish, less) else { return long() };
        if let Err(e) = std::fs::File::create(to_file) {
            log::debug(&format!("convert: {e}"));
        }
        let profile = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD1080p)?;
        let new = profile.Video()?;
        new.SetWidth(n.size.0)?;
        new.SetHeight(n.size.1)?;
        new.SetBitrate(rate(own, wish, &n))?;
        let (a, b) = frame_rate(own_rate, n.fps.ceil() as u32);
        new.FrameRate()?.SetNumerator(a)?;
        new.FrameRate()?.SetDenominator(b)?;
        if n.sound > 0 {
            profile.Audio()?.SetBitrate(n.sound.min(192_000))?;
        } else {
            profile.SetAudio(None)?;
        }
        let part = (1.0 - from_part) * if mb.is_some() { 0.8 } else { 1.0 };
        let done = transcode(&source, &made, &profile, stop, &|p| progress(from_part + p * part))?;
        let is = std::fs::metadata(to_file).map(|m| m.len()).unwrap_or(0);
        let Some(mb) = mb.filter(|mb| done.is_ok() && is > plan::bytes(*mb)) else { return Ok(done) };
        log::debug(&format!("convert: {is} bytes for {mb} MB, once more"));
        less = plan::less(mb, is, less);
        from_part += part;
    }
    long()
}

fn frame_rate(own: (u32, u32), most: u32) -> (u32, u32) {
    let known = own.0 > 0 && own.1 > 0;
    if known && f64::from(own.0) / f64::from(own.1) <= f64::from(most) + 0.01 { own } else { (most, 1) }
}

fn run_silent(from: &Path, to_file: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
    let mp4 = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto)?;
    let same = MediaEncodingProfile::CreateFromFileAsync(&source)?.join()?;
    same.SetContainer(&mp4.Container()?)?;
    same.SetAudio(None)?;
    match transcode(&source, &made, &same, stop, progress) {
        Ok(Err(why)) if !why.is_empty() => log::debug(&format!("convert: not taken over: {why}")),
        Err(e) => log::debug(&format!("convert: not taken over: {e}")),
        done => return done,
    }
    if let Err(e) = std::fs::File::create(to_file) {
        log::debug(&format!("convert: {e}"));
    }
    mp4.SetAudio(None)?;
    transcode(&source, &made, &mp4, stop, progress)
}

fn run(from: &Path, to_file: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
    let profile = profile(to)?;
    transcode(&source, &made, &profile, stop, progress)
}

fn transcode(source: &StorageFile, made: &StorageFile, profile: &MediaEncodingProfile, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let coder = MediaTranscoder::new()?;
    let ready = coder.PrepareFileTranscodeAsync(source, made, profile)?.join()?;
    if !ready.CanTranscode()? {
        return Ok(Err(why(ready.FailureReason()?).into()));
    }
    let job = ready.TranscodeAsync()?;
    enum Word {
        Part(f64),
        Over(AsyncStatus),
    }
    let (say, hear) = channel();
    let over = say.clone();
    job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, p| {
        let _ = say.send(Word::Part(p));
        Ok(())
    }))?;
    job.SetCompleted(&AsyncActionWithProgressCompletedHandler::new(move |_, s| {
        let _ = over.send(Word::Over(s));
        Ok(())
    }))?;
    let mut stopping = false;
    loop {
        match hear.recv_timeout(LOOK) {
            Ok(Word::Part(p)) => progress((p / 100.0).clamp(0.0, 1.0) as f32),
            Ok(Word::Over(AsyncStatus::Completed)) => return Ok(Ok(())),
            Ok(Word::Over(_)) if stopping => return Ok(Err(String::new())),
            Ok(Word::Over(_)) | Err(RecvTimeoutError::Disconnected) => {
                job.GetResults()?;
                return Ok(Err(tr("This file couldn't be converted").into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !stopping && stop.load(Ordering::Relaxed) {
            stopping = true;
            job.Cancel()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::convert::{Kind, Outcome, convert as convert_files};
    use super::*;

    fn wav() -> Vec<u8> {
        let data: Vec<u8> = (0..22_050u32).flat_map(|i| ((f64::from(i) * 0.06).sin() * 8_000.0).to_le_bytes16()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(44_100u32.to_le_bytes());
        b.extend(88_200u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    trait Bytes16 {
        fn to_le_bytes16(self) -> [u8; 2];
    }
    impl Bytes16 for f64 {
        fn to_le_bytes16(self) -> [u8; 2] {
            (self as i16).to_le_bytes()
        }
    }

    #[test]
    fn a_sound_becomes_every_format_offered_for_sounds() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join(format!("np-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("tone.wav");
        std::fs::write(&from, wav()).unwrap();
        let go = AtomicBool::new(false);
        let one = |p: &Path| vec![p.to_string_lossy().into_owned()];
        for to in [To::Mp3, To::M4a, To::Flac, To::Wav] {
            let o = convert_files(&one(&from), Kind::Sound, to, &go, &|_| {});
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
            assert!(o.made[0].ends_with(to.ending()) && std::fs::metadata(&o.made[0]).unwrap().len() > 1_000, "{to:?}");
        }
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"no sound here").unwrap();
        let o = convert_files(&one(&bad), Kind::Sound, To::Wav, &go, &|_| {});
        assert!(o.made.is_empty() && o.failed == one(&bad) && !o.why.is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_film_keeps_its_own_pace_up_to_a_limit() {
        assert_eq!(frame_rate((24_000, 1_001), 30), (24_000, 1_001));
        assert_eq!(frame_rate((30_000, 1_000), 30), (30_000, 1_000));
        assert_eq!((frame_rate((60, 1), 30), frame_rate((0, 0), 30)), ((30, 1), (30, 1)));
    }

    #[test]
    fn a_smaller_film_gets_no_more_bits_than_it_needs() {
        let own = Own { w: 1920, h: 1080, fps: 30.0, seconds: 60.0, rate: 3e6, codec: "h264".into(), wide: 1.0, bytes: 23_000_000, ..Own::default() };
        let to = |side, goal| {
            let wish = Wish { side, goal, ..Wish::default() };
            let n = plan::numbers(&own, &wish, 1.0).unwrap();
            (n.size, rate(&own, &wish, &n))
        };
        let (size, bits) = to(Some(720), Goal::Source);
        assert_eq!(size, (1280, 720));
        assert!((2_000_000..2_200_000).contains(&bits), "{bits}");
        assert_eq!(to(None, Goal::YouTube), ((1920, 1080), 8_000_000));
        assert!(can(&Wish::default()) && !can(&Wish { turn: 1, ..Wish::default() }) && !can(&Wish { time: Some((0.0, 1.0)), ..Wish::default() }));
    }

    #[test]
    #[ignore]
    fn a_film_is_converted_and_can_be_stopped() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let from = std::path::PathBuf::from(std::env::var("NP_FILM").expect("NP_FILM"));
        let files = vec![from.to_string_lossy().into_owned()];
        let there = || std::fs::read_dir(from.parent().unwrap()).unwrap().count();
        let before = there();
        let go = std::sync::Arc::new(AtomicBool::new(false));
        for to in [To::Mp4At(720), To::Mp4, To::Mp3, To::Wav] {
            let steps = std::sync::atomic::AtomicU32::new(0);
            let t = std::time::Instant::now();
            let o = convert_files(&files, Kind::Video, to, &go, &|_| {
                steps.fetch_add(1, Ordering::Relaxed);
            });
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
            println!("{to:?}: {} steps, {:?}, {} bytes", steps.load(Ordering::Relaxed), t.elapsed(), std::fs::metadata(&o.made[0]).unwrap().len());
            std::fs::remove_file(&o.made[0]).unwrap();
        }
        let later = go.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            later.store(true, Ordering::Relaxed);
        });
        assert_eq!(convert_files(&files, Kind::Video, To::Mp4At(720), &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
        assert_eq!(there(), before);
    }
}
