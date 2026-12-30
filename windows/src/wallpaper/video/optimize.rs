use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use windows::Foundation::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};
use windows::Media::MediaProperties::{AudioEncodingProperties, H264ProfileIds, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows::core::HSTRING;

use super::{News, note};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{either, tr, trf};
use crate::log;
use crate::net;
use crate::tools::filee::packs;

const BITS_PER_POINT: f64 = 0.1;
const LEAST_RATE: f64 = 2_000_000.0;
const MOST_RATE: f64 = 40_000_000.0;
const MOST_FPS: f64 = 60.0;
const LOOK: Duration = Duration::from_millis(100);
const THUMB_PX: i32 = 360;
const ENCODERS: [&str; 4] = ["h264_nvenc", "h264_amf", "h264_qsv", "libx264"];
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const NO_CODEC: &str = k!("Windows has no support for this file's format");
const GET_FFMPEG: &str = k!("Windows can't read this video. Press here to download FFmpeg, which can (once, {} MB)");

pub fn ask_for_ffmpeg() -> String {
    trf(GET_FFMPEG, &[&packs::by_id(packs::FFMPEG).map_or(0, |p| p.mb())])
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub w: u32,
    pub h: u32,
    pub fps: (u32, u32),
    pub rate: u32,
    pub codec: String,
    pub sound: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub w: u32,
    pub h: u32,
    pub fps: (u32, u32),
    pub rate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub file: String,
    pub w: u32,
    pub h: u32,
    pub before: u64,
    pub after: u64,
}

fn even_down(v: u32) -> u32 {
    (v / 2 * 2).max(2)
}

pub fn cover_size(film: (u32, u32), screen: (u32, u32)) -> (u32, u32) {
    let (fw, fh) = (film.0.max(2), film.1.max(2));
    let k = (f64::from(screen.0.max(2)) / f64::from(fw)).max(f64::from(screen.1.max(2)) / f64::from(fh));
    if k >= 1.0 {
        return (even_down(fw), even_down(fh));
    }
    let up_even = |v: f64| ((v / 2.0).ceil() as u32 * 2).max(2);
    (up_even(f64::from(fw) * k).min(even_down(fw)), up_even(f64::from(fh) * k).min(even_down(fh)))
}

fn fps_of(f: (u32, u32)) -> f64 {
    if f.0 == 0 || f.1 == 0 { 0.0 } else { f64::from(f.0) / f64::from(f.1) }
}

pub fn goal(f: &Facts, screen: (u32, u32)) -> Goal {
    let (w, h) = cover_size((f.w, f.h), screen);
    let own = fps_of(f.fps);
    let fps = if own > MOST_FPS + 0.5 {
        (60, 1)
    } else if own > 0.0 {
        f.fps
    } else {
        (30, 1)
    };
    let out = fps_of(fps);
    let points = f64::from(w) * f64::from(h);
    let want = points * out * BITS_PER_POINT;
    let had = if f.rate > 0 {
        let own_points = f64::from(f.w.max(1)) * f64::from(f.h.max(1));
        f64::from(f.rate) * (points / own_points).min(1.0) * (out / own.max(1.0)).min(1.0)
    } else {
        f64::MAX
    };
    Goal { w, h, fps, rate: want.min(had).clamp(LEAST_RATE, MOST_RATE) as u32 }
}

pub fn fine_as_is(f: &Facts, g: &Goal) -> bool {
    f.codec.eq_ignore_ascii_case("H264") && !f.sound && (f.w, f.h) == (g.w, g.h) && f.fps == g.fps && f.rate <= g.rate.saturating_mul(3) / 2
}

pub fn copy_name(source: &Path, g: &Goal, stamp: u64) -> String {
    let stem: String = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(40)
        .collect();
    let stem = if stem.trim_matches('-').is_empty() { "video".to_string() } else { stem };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let key = format!("{}|{}x{}|{}/{}|{}|{stamp}", source.to_string_lossy().to_lowercase(), g.w, g.h, g.fps.0, g.fps.1, g.rate);
    for b in key.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{stem}-{}x{}-{:08x}.mp4", g.w, g.h, hash as u32)
}

pub struct Job {
    pub screen: String,
    pub job: u64,
    pub source: String,
    pub size: (u32, u32),
}

pub fn spawn(tx: EventSender, j: Job, stop: Arc<AtomicBool>) {
    net::spawn("video-prepare", move || {
        let last = AtomicU32::new(u32::MAX);
        let progress = |done: f32| {
            let pct = (done.clamp(0.0, 1.0) * 100.0) as u32;
            if last.swap(pct, Ordering::Relaxed) != pct {
                tx.send(AppEvent::Video(News::Progress { screen: j.screen.clone(), job: j.job, done }));
            }
        };
        let since = Instant::now();
        let known = |w: u32, h: u32| tx.send(AppEvent::Video(News::Known { screen: j.screen.clone(), job: j.job, source: j.source.clone(), size: (w, h) }));
        let result = make(Path::new(&j.source), j.size, &stop, &progress, &known);
        match &result {
            Ok(m) => note(&format!("{} {} × {}, {} → {} MB, {} s", either("video ekrana göre hazır:", "the video fits its screen:"), m.w, m.h, m.before >> 20, m.after >> 20, since.elapsed().as_secs())),
            Err(e) if !e.is_empty() => note(&format!("{} {e}", either("video ekrana göre hazırlanamadı:", "the video couldn't be made to fit its screen:"))),
            Err(_) => {}
        }
        tx.send(AppEvent::Video(News::Prepared { screen: j.screen, job: j.job, source: j.source, result }));
    });
}

pub fn thumb(tx: EventSender, screen: String, file: String) {
    net::spawn("video-thumb", move || match crate::taskbar::icons::thumbnail_pixels(&file, THUMB_PX) {
        Ok((w, h, px)) => tx.send(AppEvent::Video(News::Thumb { screen, w, h, px })),
        Err(e) => log::debug(&format!("video: no picture of the film: {e}")),
    });
}

type Outcome = Result<Made, String>;

fn make(source: &Path, size: (u32, u32), stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync), known: &dyn Fn(u32, u32)) -> Outcome {
    let before = std::fs::metadata(source).map(|m| m.len()).map_err(|_| tr("The video can't be read").to_string())?;
    let stamp = std::fs::metadata(source).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    match facts_windows(source) {
        Some(f) => {
            let g = goal(&f, size);
            note(&format!("{} {} × {}, {}, {:.0} fps, {:.1} Mbit/s", either("video seçildi:", "a video was picked:"), f.w, f.h, f.codec, fps_of(f.fps), f64::from(f.rate) / 1e6));
            if fine_as_is(&f, &g) {
                return Ok(Made { file: source.to_string_lossy().into_owned(), w: f.w, h: f.h, before, after: before });
            }
            let out = super::films_dir().join(copy_name(source, &g, stamp));
            if let Some(made) = kept(&out, before) {
                return Ok(made);
            }
            known(f.w, f.h);
            match with_windows(source, &out, &g, stop, progress) {
                Ok(()) => finish(&out, &g, before),
                Err(e) if e.is_empty() => Err(e),
                Err(e) => match ffmpeg() {
                    Some(ff) => {
                        log::debug(&format!("video: Windows' transcoder failed ({e}); ffmpeg goes on"));
                        let (g, out, seconds) = match facts_ffprobe(&ff, source) {
                            Some((p, s)) if (p.w, p.h) != (f.w, f.h) => {
                                let g = goal(&Facts { w: p.w, h: p.h, ..f }, size);
                                (g, super::films_dir().join(copy_name(source, &g, stamp)), s)
                            }
                            said => (g, out, said.map_or(0.0, |(_, s)| s)),
                        };
                        if let Some(made) = kept(&out, before) {
                            return Ok(made);
                        }
                        with_ffmpeg(&ff, source, &out, &g, seconds, stop, progress).and_then(|()| finish(&out, &g, before))
                    }
                    None if e == tr(NO_CODEC) || f.codec.to_uppercase().starts_with("MPEG") => Err(ask_for_ffmpeg()),
                    None => Err(e),
                },
            }
        }
        None => {
            note(either("video seçildi: Windows bu biçimi okuyamıyor", "a video was picked: Windows can't read its format"));
            let Some(ff) = ffmpeg() else {
                return Err(ask_for_ffmpeg());
            };
            let Some((f, seconds)) = facts_ffprobe(&ff, source) else {
                return Err(tr("The video can't be read").into());
            };
            let g = goal(&f, size);
            let out = super::films_dir().join(copy_name(source, &g, stamp));
            if let Some(made) = kept(&out, before) {
                return Ok(made);
            }
            with_ffmpeg(&ff, source, &out, &g, seconds, stop, progress).and_then(|()| finish(&out, &g, before))
        }
    }
}

fn kept(out: &Path, before: u64) -> Option<Made> {
    let after = std::fs::metadata(out).ok()?.len();
    if after == 0 {
        return None;
    }
    let f = facts_windows(out)?;
    Some(Made { file: out.to_string_lossy().into_owned(), w: f.w, h: f.h, before, after })
}

fn finish(out: &Path, g: &Goal, before: u64) -> Outcome {
    let after = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    let (w, h) = facts_windows(out).map_or((g.w, g.h), |f| (f.w, f.h));
    Ok(Made { file: out.to_string_lossy().into_owned(), w, h, before, after })
}

fn facts_windows(file: &Path) -> Option<Facts> {
    let read = || -> windows::core::Result<Facts> {
        let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?;
        let p = MediaEncodingProfile::CreateFromFileAsync(&f)?.join()?;
        let v = p.Video()?;
        let rate = v.FrameRate()?;
        Ok(Facts {
            w: v.Width()?,
            h: v.Height()?,
            fps: (rate.Numerator()?, rate.Denominator()?),
            rate: v.Bitrate()?,
            codec: v.Subtype()?.to_string_lossy(),
            sound: p.Audio().is_ok(),
        })
    };
    match read() {
        Ok(f) if f.w > 0 && f.h > 0 => Some(f),
        Ok(_) => None,
        Err(e) => {
            log::debug(&format!("video: Windows can't read the film: {e}"));
            None
        }
    }
}

fn why(reason: TranscodeFailureReason) -> String {
    match reason {
        TranscodeFailureReason::CodecNotFound => tr(NO_CODEC).into(),
        _ => tr("Windows couldn't make the video smaller").into(),
    }
}

fn with_windows(source: &Path, out: &Path, g: &Goal, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(), String> {
    let part = out.with_extension("part");
    let done = transcode(source, &part, g, stop, progress).unwrap_or_else(|e| {
        log::debug(&format!("video: transcoder: {e}"));
        Err(tr("Windows couldn't make the video smaller").into())
    });
    match done {
        Ok(()) => std::fs::rename(&part, out).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            log::debug(&format!("video: the copy couldn't be kept: {e}"));
            tr("The video couldn't be saved").to_string()
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

fn transcode(source: &Path, part: &Path, g: &Goal, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> windows::core::Result<Result<(), String>> {
    if let Err(e) = std::fs::write(part, b"") {
        log::debug(&format!("video: {}: {e}", part.display()));
        return Ok(Err(tr("The video couldn't be saved").into()));
    }
    let from = StorageFile::GetFileFromPathAsync(&HSTRING::from(source))?.join()?;
    let to = StorageFile::GetFileFromPathAsync(&HSTRING::from(part))?.join()?;
    let profile = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD1080p)?;
    let v = profile.Video()?;
    v.SetWidth(g.w)?;
    v.SetHeight(g.h)?;
    v.SetBitrate(g.rate)?;
    let rate = v.FrameRate()?;
    rate.SetNumerator(g.fps.0)?;
    rate.SetDenominator(g.fps.1.max(1))?;
    let shape = v.PixelAspectRatio()?;
    shape.SetNumerator(1)?;
    shape.SetDenominator(1)?;
    let _ = v.SetProfileId(H264ProfileIds::High()?);
    profile.SetAudio(None::<&AudioEncodingProperties>)?;
    let coder = MediaTranscoder::new()?;
    coder.SetHardwareAccelerationEnabled(true)?;
    let ready = coder.PrepareFileTranscodeAsync(&from, &to, &profile)?.join()?;
    if !ready.CanTranscode()? {
        return Ok(Err(why(ready.FailureReason()?)));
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
                return Ok(Err(tr("Windows couldn't make the video smaller").into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !stopping && stop.load(Ordering::Relaxed) {
            stopping = true;
            job.Cancel()?;
        }
    }
}

const NAME: &str = "ffmpeg.exe";
const PROBE: &str = "ffprobe.exe";

pub fn ffmpeg() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        places.push(dir.join(NAME));
    }
    places.push(crate::config::data_dir().join(NAME));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let winget = PathBuf::from(local).join(r"Microsoft\WinGet");
        places.push(winget.join("Links").join(NAME));
        if let Ok(dirs) = std::fs::read_dir(winget.join("Packages")) {
            for d in dirs.flatten().filter(|d| d.file_name().to_string_lossy().starts_with("Gyan.FFmpeg")) {
                places.extend(std::fs::read_dir(d.path()).into_iter().flatten().flatten().map(|v| v.path().join("bin").join(NAME)));
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        places.extend(std::env::split_paths(&path).map(|d| d.join(NAME)));
    }
    places.extend(crate::tools::filee::engine::pack_file("ffmpeg", NAME));
    places.retain(|p| p.is_file());
    let whole = places.iter().position(|p| p.with_file_name(PROBE).is_file());
    (!places.is_empty()).then(|| places.swap_remove(whole.unwrap_or(0)))
}

pub fn ffmpeg_and_probe() -> Option<(PathBuf, PathBuf)> {
    let ffmpeg = ffmpeg()?;
    let probe = ffmpeg.with_file_name(PROBE);
    probe.is_file().then_some((ffmpeg, probe))
}

pub fn hidden(program: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

fn facts_ffprobe(ffmpeg: &Path, film: &Path) -> Option<(Facts, f64)> {
    let probe = ffmpeg.with_file_name("ffprobe.exe");
    let out = hidden(&probe)
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,r_frame_rate,bit_rate,codec_name,sample_aspect_ratio:stream_side_data=rotation:stream_tags=rotate:format=duration,bit_rate", "-of", "json"])
        .arg(film)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    read_probe(&out.stdout)
}

pub fn read_probe(bytes: &[u8]) -> Option<(Facts, f64)> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let s = v.get("streams")?.get(0)?;
    let number = |x: &serde_json::Value| x.as_str().and_then(|t| t.parse::<f64>().ok()).or_else(|| x.as_f64());
    let ratio = |x: &serde_json::Value| -> Option<(u32, u32)> {
        let (n, d) = x.as_str()?.split_once(['/', ':'])?;
        let r = (n.trim().parse().ok()?, d.trim().parse().ok()?);
        (r.0 > 0 && r.1 > 0).then_some(r)
    };
    let fps = ratio(&s["avg_frame_rate"]).or_else(|| ratio(&s["r_frame_rate"])).unwrap_or((30, 1));
    let rate = number(&s["bit_rate"]).or_else(|| number(&v["format"]["bit_rate"])).unwrap_or(0.0);
    let mut size = (u32::try_from(s.get("width")?.as_u64()?).ok()?, u32::try_from(s.get("height")?.as_u64()?).ok()?);
    if let Some((n, d)) = ratio(&s["sample_aspect_ratio"]).filter(|(n, d)| n != d) {
        size.0 = u32::try_from(u64::from(size.0) * u64::from(n) / u64::from(d)).ok()?;
    }
    let turned = s["side_data_list"].as_array().into_iter().flatten().map(|d| &d["rotation"]).chain([&s["tags"]["rotate"]]).filter_map(number);
    if turned.into_iter().any(|r| (r.abs() % 180.0 - 90.0).abs() < 1.0) {
        size = (size.1, size.0);
    }
    let facts = Facts {
        w: size.0,
        h: size.1,
        fps,
        rate: rate.clamp(0.0, f64::from(u32::MAX)) as u32,
        codec: s["codec_name"].as_str().unwrap_or_default().to_uppercase(),
        sound: true,
    };
    Some((facts, number(&v["format"]["duration"]).unwrap_or(0.0)))
}

pub fn ffmpeg_args(from: &Path, out: &Path, g: &Goal, encoder: &str) -> Vec<OsString> {
    let r = g.rate;
    let mut a: Vec<OsString> = ["-hide_banner", "-nostdin", "-y", "-i"].iter().map(OsString::from).collect();
    a.push(from.as_os_str().to_owned());
    let filters = format!("bwdif=mode=send_frame:deint=interlaced,scale={}:{}:flags=lanczos,setsar=1,fps={}/{},format=yuv420p", g.w, g.h, g.fps.0, g.fps.1.max(1));
    let common = ["-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &filters, "-movflags", "+faststart"];
    a.extend(common.iter().map(OsString::from));
    let (most, room) = ((u64::from(r) * 3 / 2).to_string(), (u64::from(r) * 2).to_string());
    let rate = r.to_string();
    let codec: Vec<&str> = match encoder {
        "h264_nvenc" => vec!["-c:v", "h264_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "21", "-b:v", &rate, "-maxrate", &most, "-bufsize", &room, "-profile:v", "high"],
        "h264_amf" => vec!["-c:v", "h264_amf", "-quality", "quality", "-rc", "vbr_peak", "-b:v", &rate, "-maxrate", &most],
        "h264_qsv" => vec!["-c:v", "h264_qsv", "-preset", "slow", "-b:v", &rate, "-maxrate", &most],
        _ => vec!["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-maxrate", &most, "-bufsize", &room, "-profile:v", "high"],
    };
    a.extend(codec.iter().map(OsString::from));
    a.extend(["-progress", "pipe:1", "-nostats", "-f", "mp4"].iter().map(OsString::from));
    a.push(out.as_os_str().to_owned());
    a
}

pub fn progress_of(line: &str) -> Option<u64> {
    let (k, v) = line.split_once('=')?;
    matches!(k.trim(), "out_time_us" | "out_time_ms").then(|| v.trim().parse().ok()).flatten()
}

enum Ran {
    Done,
    Stopped,
    Failed {
        started: bool,
    },
}

fn with_ffmpeg(ffmpeg: &Path, from: &Path, out: &Path, g: &Goal, seconds: f64, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(), String> {
    let part = out.with_extension("part");
    for encoder in ENCODERS {
        let ran = run_ffmpeg(ffmpeg, from, &part, g, encoder, seconds, stop, progress);
        match ran {
            Ran::Done => {
                return std::fs::rename(&part, out).map_err(|e| {
                    let _ = std::fs::remove_file(&part);
                    log::debug(&format!("video: the copy couldn't be kept: {e}"));
                    tr("The video couldn't be saved").to_string()
                });
            }
            Ran::Stopped => {
                let _ = std::fs::remove_file(&part);
                return Err(String::new());
            }
            Ran::Failed { started: false } => log::debug(&format!("video: ffmpeg's {encoder} isn't there")),
            Ran::Failed { started: true } => break,
        }
    }
    let _ = std::fs::remove_file(&part);
    Err(tr("ffmpeg couldn't make the video smaller").into())
}

#[allow(clippy::too_many_arguments)]
fn run_ffmpeg(ffmpeg: &Path, from: &Path, part: &Path, g: &Goal, encoder: &str, seconds: f64, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Ran {
    let child = hidden(ffmpeg).args(ffmpeg_args(from, part, g, encoder)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            log::debug(&format!("video: ffmpeg didn't start: {e}"));
            return Ran::Failed { started: false };
        }
    };
    let (say, hear) = channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                if let Some(us) = progress_of(&line)
                    && say.send(us).is_err()
                {
                    break;
                }
            }
        });
    }
    let mut started = false;
    let since = Instant::now();
    loop {
        match hear.recv_timeout(LOOK) {
            Ok(us) => {
                started |= us > 0;
                if seconds > 0.0 {
                    progress((us as f64 / 1e6 / seconds).clamp(0.0, 1.0) as f32);
                }
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Ran::Stopped;
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ran::Done,
            Ok(Some(status)) => {
                log::debug(&format!("video: ffmpeg with {encoder} ended: {status}, after {:?}", since.elapsed()));
                return Ran::Failed { started };
            }
            Ok(None) => {}
            Err(e) => {
                log::debug(&format!("video: ffmpeg: {e}"));
                let _ = child.kill();
                return Ran::Failed { started };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(w: u32, h: u32, fps: (u32, u32), rate: u32, codec: &str, sound: bool) -> Facts {
        Facts { w, h, fps, rate, codec: codec.into(), sound }
    }

    #[test]
    fn a_film_is_made_just_big_enough_to_cover_the_screen() {
        assert_eq!(cover_size((3840, 2160), (2560, 1440)), (2560, 1440));
        assert_eq!(cover_size((3840, 2160), (1920, 1080)), (1920, 1080));
        assert_eq!(cover_size((3840, 2160), (1080, 1920)), (3414, 1920));
        assert_eq!(cover_size((4096, 2160), (2560, 1440)), (2732, 1440));
        assert_eq!(cover_size((1920, 1080), (2560, 1440)), (1920, 1080));
        assert_eq!(cover_size((1921, 1081), (2560, 1440)), (1920, 1080));
        assert_eq!(cover_size((3440, 1440), (2560, 1440)), (3440, 1440));
    }

    #[test]
    fn the_goal_keeps_the_frames_up_to_sixty_and_spends_bits_by_the_pixel() {
        let f = facts(3840, 2160, (60, 1), 80_000_000, "HEVC", true);
        let g = goal(&f, (2560, 1440));
        assert_eq!((g.w, g.h, g.fps), (2560, 1440, (60, 1)));
        assert_eq!(g.rate, 22_118_400);
        assert_eq!(goal(&facts(1920, 1080, (120, 1), 0, "H264", false), (1920, 1080)).fps, (60, 1));
        assert_eq!(goal(&facts(1920, 1080, (30000, 1001), 0, "H264", false), (1920, 1080)).fps, (30000, 1001));
        assert_eq!(goal(&facts(1920, 1080, (0, 0), 0, "H264", false), (1920, 1080)).fps, (30, 1));
    }

    #[test]
    fn a_thin_film_gets_no_more_bits_than_it_had_and_never_too_few() {
        let g = goal(&facts(3840, 2160, (30, 1), 6_000_000, "H264", false), (2560, 1440));
        assert_eq!(g.rate, 2_666_666);
        let tiny = goal(&facts(3840, 2160, (30, 1), 1_000_000, "H264", false), (2560, 1440));
        assert_eq!(tiny.rate, 2_000_000);
        let huge = goal(&facts(7680, 4320, (60, 1), 0, "H264", false), (7680, 4320));
        assert_eq!(huge.rate, 40_000_000);
    }

    #[test]
    fn only_a_film_that_is_already_right_is_kept_as_it_is() {
        let ok = facts(2560, 1440, (60, 1), 20_000_000, "H264", false);
        assert!(fine_as_is(&ok, &goal(&ok, (2560, 1440))));
        assert!(!fine_as_is(&Facts { sound: true, ..ok.clone() }, &goal(&ok, (2560, 1440))));
        assert!(!fine_as_is(&Facts { codec: "HEVC".into(), ..ok.clone() }, &goal(&ok, (2560, 1440))));
        let big = facts(3840, 2160, (60, 1), 20_000_000, "H264", false);
        assert!(!fine_as_is(&big, &goal(&big, (2560, 1440))));
        let fat = facts(2560, 1440, (60, 1), 90_000_000, "H264", false);
        assert!(!fine_as_is(&fat, &goal(&fat, (2560, 1440))));
    }

    #[test]
    fn the_copy_is_named_after_the_film_its_size_and_where_it_came_from() {
        let g = Goal { w: 2560, h: 1440, fps: (60, 1), rate: 22_118_400 };
        let a = copy_name(Path::new(r"C:\Videos\Deniz kenarı 4K!.mp4"), &g, 1);
        assert!(a.starts_with("Deniz-kenarı-4K--2560x1440-") && a.ends_with(".mp4"), "{a}");
        assert_eq!(a, copy_name(Path::new(r"c:\videos\deniz kenarı 4k!.MP4").with_file_name("Deniz kenarı 4K!.mp4").as_path(), &g, 1));
        assert_ne!(a, copy_name(Path::new(r"C:\Videos\Deniz kenarı 4K!.mp4"), &g, 2));
        assert!(copy_name(Path::new(r"C:\Videos\###.mp4"), &g, 1).starts_with("video-2560x1440-"));
    }

    #[test]
    fn ffprobes_answer_is_read() {
        let json = br#"{"programs":[],"streams":[{"codec_name":"hevc","width":3840,"height":2160,"r_frame_rate":"60/1","avg_frame_rate":"60000/1001","bit_rate":"45000000"}],"format":{"duration":"150.016000","bit_rate":"45210000"}}"#;
        let (f, s) = read_probe(json).unwrap();
        assert_eq!((f.w, f.h, f.fps, f.rate, f.codec.as_str()), (3840, 2160, (60000, 1001), 45_000_000, "HEVC"));
        assert!((s - 150.016).abs() < 1e-9);
        let webm = br#"{"streams":[{"codec_name":"vp9","width":2560,"height":1440,"avg_frame_rate":"0/0","r_frame_rate":"30/1"}],"format":{"duration":"12.5","bit_rate":"9000000"}}"#;
        let (f, _) = read_probe(webm).unwrap();
        assert_eq!((f.fps, f.rate), ((30, 1), 9_000_000));
        assert!(read_probe(b"{}").is_none());
        let size = |said: &str| read_probe(format!(r#"{{"streams":[{{"codec_name":"x",{said}}}],"format":{{}}}}"#).as_bytes()).map(|(f, _)| (f.w, f.h));
        assert_eq!(size(r#""width":720,"height":576,"sample_aspect_ratio":"64:45""#), Some((1024, 576)));
        assert_eq!(size(r#""width":720,"height":576,"sample_aspect_ratio":"0:1""#), Some((720, 576)));
        assert_eq!(size(r#""width":1920,"height":1080,"sample_aspect_ratio":"1:1","side_data_list":[{"rotation":-90}]"#), Some((1080, 1920)));
        assert_eq!(size(r#""width":1920,"height":1080,"tags":{"rotate":"180"}"#), Some((1920, 1080)));
    }

    #[test]
    fn ffmpeg_is_asked_for_the_goal_without_sound() {
        let g = Goal { w: 2560, h: 1440, fps: (60, 1), rate: 20_000_000 };
        let a: Vec<String> = ffmpeg_args(Path::new(r"C:\in.mkv"), Path::new(r"C:\out.part"), &g, "h264_nvenc").into_iter().map(|s| s.to_string_lossy().into_owned()).collect();
        let at = |w: &str| a.iter().position(|x| x == w).unwrap();
        assert_eq!(a[at("-i") + 1], r"C:\in.mkv");
        assert_eq!(a[at("-vf") + 1], "bwdif=mode=send_frame:deint=interlaced,scale=2560:1440:flags=lanczos,setsar=1,fps=60/1,format=yuv420p");
        assert_eq!(a[at("-c:v") + 1], "h264_nvenc");
        assert_eq!(a[at("-maxrate") + 1], "30000000");
        assert!(a.contains(&"-an".to_string()) && a.last().unwrap() == r"C:\out.part" && a[a.len() - 2] == "mp4");
        let x: Vec<String> = ffmpeg_args(Path::new("a"), Path::new("b"), &g, "libx264").into_iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert!(x.contains(&"-crf".to_string()) && x.contains(&"libx264".to_string()));
    }

    #[test]
    fn ffmpegs_progress_lines_are_read() {
        assert_eq!(progress_of("out_time_us=12500000"), Some(12_500_000));
        assert_eq!(progress_of("out_time_ms=12500000"), Some(12_500_000));
        assert_eq!(progress_of("out_time=00:00:12.500000"), None);
        assert_eq!(progress_of("progress=continue"), None);
        assert_eq!(progress_of("out_time_us=N/A"), None);
    }
}
