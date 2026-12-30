use std::sync::Arc;
use std::time::{Duration, Instant};

use super::sight::{Asked, Frame, Play, Reel, STRIP, Stills, strip};
use super::window::{Tell, Told};
use super::*;
use std::sync::atomic::AtomicU32;
use crate::tools::{convert, edit, filee::tasks, media};
use crate::wallpaper::video::optimize::hidden;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let d = std::env::temp_dir().join(format!("np film {name} ğış-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Folder(d)
    }

    fn names(&self) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(&self.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn here() -> bool {
    let is = can_edit();
    if !is {
        println!("no ffmpeg here");
    }
    is
}

fn run(args: &[&str]) -> String {
    let (program, _) = ffmpeg::programs().unwrap();
    let out = hidden(&program).args(["-hide_banner", "-nostdin", "-y"]).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}\n{said}");
    said
}

fn film(dir: &Folder, name: &str, size: &str, fps: u32, seconds: u32, more: &[&str]) -> PathBuf {
    let file = dir.0.join(name);
    let (picture, sound) = (format!("testsrc2=size={size}:rate={fps}:duration={seconds}"), format!("sine=frequency=440:duration={seconds}"));
    let (gap, to) = ((fps * 2).to_string(), file.to_string_lossy().into_owned());
    let mut a = vec!["-f", "lavfi", "-i", &picture, "-f", "lavfi", "-i", &sound, "-pix_fmt", "yuv420p", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-g", &gap, "-c:a", "aac"];
    a.extend(more);
    a.push(&to);
    run(&a);
    file
}

fn go(file: &Path, wish: &Wish) -> Result<(PathBuf, (u64, u64)), No> {
    make(file, wish, &AtomicBool::new(false), &|_| {})
}

fn made(file: &Path, wish: &Wish) -> (PathBuf, Own) {
    let (new, _) = go(file, wish).unwrap();
    let own = own(&new).unwrap();
    (new, own)
}

fn alike(first: u32, new: &Path, old: &Path, of: &str) -> f64 {
    let said = run(&["-i", &new.to_string_lossy(), "-i", &old.to_string_lossy(), "-filter_complex", &format!("[0:v]trim=start_frame={first},settb=AVTB,setpts=N*1000[a];[1:v]{of},settb=AVTB,setpts=N*1000[b];[a][b]ssim=shortest=1"), "-f", "null", "-"]);
    said.rsplit_once("All:").and_then(|(_, t)| t.split_whitespace().next()).unwrap().parse().unwrap()
}

fn near(new: &Path, old: &Path, of: &str) {
    let is = alike(0, new, old, of).max(alike(1, new, old, of));
    assert!(is > 0.98, "{}: {is}", new.display());
}

fn name(file: &Path) -> String {
    file.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn a_piece_of_a_film_is_taken_over_as_it_is() {
    if !here() {
        return;
    }
    let dir = Folder::new("piece");
    let file = film(&dir, "a.mkv", "640x360", 30, 10, &[]);
    let wish = Wish { time: Some((5.1, 8.0)), ..Wish::default() };
    let old = own(&file).unwrap();
    let c = coming(&file, &old, &wish);
    assert!(c.copy && !c.there && (c.span.0 - 4.0).abs() < 0.05 && c.bytes.is_some(), "{c:?}");
    let (new, o) = made(&file, &wish);
    assert!((o.seconds - 4.0).abs() < 0.15, "{o:?}");
    assert_eq!((o.w, o.h, o.codec.as_str(), o.sound.as_deref()), (640, 360, "h264", Some("aac")));
    assert_eq!(alike(0, &new, &file, "trim=start_frame=120"), 1.0);
    let (new, o) = made(&file, &Wish { exact: true, ..wish });
    assert!((o.seconds - 2.9).abs() < 0.1, "{o:?}");
    near(&new, &file, "trim=start_frame=153");
    assert_eq!(dir.names(), ["a - shortened (2).mp4", "a - shortened.mp4", "a.mkv"]);
}

#[test]
fn a_film_is_cropped_turned_and_mirrored_without_a_loss_one_sees() {
    if !here() {
        return;
    }
    let dir = Folder::new("crop");
    let file = film(&dir, "a.mp4", "1280x720", 30, 1, &[]);
    let (new, o) = made(&file, &Wish { part: [0.25, 0.0, 0.5, 1.0], ..Wish::default() });
    assert_eq!((o.w, o.h, name(&new).as_str()), (640, 720, "a - cropped.mp4"));
    near(&new, &file, "crop=640:720:320:0");
    let (new, o) = made(&file, &Wish { turn: 1, mirror: true, part: [0.0, 0.0, 1.0, 0.5], ..Wish::default() });
    assert_eq!((o.w, o.h, name(&new).as_str()), (720, 640, "a - edited.mp4"));
    near(&new, &file, "transpose=clock,hflip,crop=720:640:0:0");
}

#[test]
fn a_film_gets_another_size() {
    if !here() {
        return;
    }
    let dir = Folder::new("size");
    let file = film(&dir, "a.mkv", "1920x1080", 30, 1, &[]);
    let (new, o) = made(&file, &Wish { side: Some(2160), ..Wish::default() });
    assert_eq!((o.w, o.h, name(&new).as_str()), (3840, 2160, "a - 4K.mp4"));
    let paths = [file.to_string_lossy().into_owned()];
    let to = |to| {
        let o = convert::convert(&paths, convert::Kind::Video, to, &AtomicBool::new(false), &|_| {});
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
        o.made[0].clone()
    };
    let same = to(convert::To::Mp4);
    assert!(same.ends_with(r"\a.mp4") && alike(0, Path::new(&same), &file, "null") == 1.0, "{same}");
    let small = PathBuf::from(to(convert::To::Mp4At(720)));
    assert_eq!((own(&small).unwrap().h, name(&small).as_str()), (720, "a - 720p.mp4"));
    near(&small, &file, "scale=1280:720:flags=lanczos");
    let mov = film(&dir, "b.mov", "320x180", 30, 1, &[]);
    let (new, _) = made(&mov, &Wish { common: true, ..Wish::default() });
    assert_eq!(name(&new), "b.mp4");
    assert_eq!(go(&new, &Wish { common: true, ..Wish::default() }), Err(No::Pointless("This video is already like that".into())));
}

fn task(file: &Path, id: &str) -> Result<PathBuf, String> {
    let (t, files) = (tasks::by_id(id).unwrap(), [file.to_string_lossy().into_owned()]);
    assert!(edit::can(t, &files), "{id}");
    let o = edit::make(&files, t, &AtomicBool::new(false), &|_| {});
    o.made.first().map(PathBuf::from).ok_or(o.why)
}

#[test]
fn a_film_gets_below_what_can_be_sent() {
    if !here() {
        return;
    }
    let dir = Folder::new("fit");
    let file = film(&dir, "maç.mkv", "1280x720", 60, 3, &["-vf", "noise=alls=60:allf=t", "-crf", "1"]);
    let was = file.metadata().unwrap().len();
    assert!(was > plan::bytes(20) * 2, "{was}");
    let small = task(&file, "for-discord").unwrap();
    let o = own(&small).unwrap();
    assert!(name(&small) == "maç - Discord.mp4" && o.bytes <= plan::bytes(20) && o.bytes > 3_000_000, "{o:?}");
    assert!((o.seconds - 3.0).abs() < 0.3 && o.sound.is_some() && o.codec == "h264");
    assert_eq!(task(&small, "for-discord").unwrap_err(), "That film is smaller than 20 MB as it is");
    assert_eq!(task(&small, "for-youtube").unwrap_err(), "This video can go to YouTube just as it is");
    let quiet = own(&task(&file, "no-sound").unwrap()).unwrap();
    assert!(quiet.sound.is_none() && (quiet.fps - 60.0).abs() < 0.1 && quiet.bytes > was / 2, "the picture is as it was");
    assert_eq!(dir.names(), ["maç - Discord.mp4", "maç - no sound.mp4", "maç.mkv"], "nothing unfinished is left");
}

#[test]
fn a_bright_film_is_made_for_all_screens_where_it_has_to() {
    if !here() {
        return;
    }
    let dir = Folder::new("hdr");
    let file = film(&dir, "a.mkv", "1280x720", 30, 1, &["-pix_fmt", "yuv420p10le", "-vf", "setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc", "-c:v", "libx265", "-x265-params", "log-level=error"]);
    assert_eq!(own(&file).unwrap().hdr, Some("smpte2084"));
    let (_, o) = made(&file, &Wish { goal: Goal::WhatsApp, ..Wish::default() });
    assert_eq!((o.hdr, o.deep, o.codec.as_str()), (None, false, "h264"));
    let (program, _) = ffmpeg::programs().unwrap();
    let reel = Reel::new(program, file.clone(), own(&file).unwrap());
    assert!(reel.still(0.5, (160, 90), false, &|| false).is_some());
}

#[test]
fn one_that_is_stopped_leaves_nothing_and_ends_at_once() {
    if !here() {
        return;
    }
    let dir = Folder::new("stop");
    let file = film(&dir, "a.mp4", "1920x1080", 60, 8, &[]);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let began = Instant::now();
    let done = make(&file, &Wish { turn: 1, ..Wish::default() }, &stop, &|p| {
        if p > 0.0 {
            flag.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(done, Err(No::Stopped));
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    assert_eq!(dir.names(), ["a.mp4"]);
    std::fs::write(dir.0.join("b.mp4"), b"tiny").unwrap();
    assert_eq!(go(&dir.0.join("b.mp4"), &Wish::default()), Err(No::Cannot("The video can't be read".into())));
}

fn middle(f: &Frame) -> [u8; 3] {
    let at = (f.size.1 / 2 * f.size.0 + f.size.0 / 2) as usize * 4;
    [f.px[at], f.px[at + 1], f.px[at + 2]]
}

fn is(c: [u8; 3], want: [u8; 3]) -> bool {
    c.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 24)
}

const RED: [u8; 3] = [0, 0, 254];
const BLUE: [u8; 3] = [254, 0, 0];

fn two_colours(dir: &Folder) -> Arc<Reel> {
    let file = dir.0.join("iki renk.mp4");
    run(&["-f", "lavfi", "-i", "color=red:size=320x180:rate=30:duration=6,drawbox=color=blue:t=fill:enable='gte(t,3)'", "-f", "lavfi", "-i", "sine=duration=6", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", &file.to_string_lossy()]);
    let (program, _) = ffmpeg::programs().unwrap();
    let own = own(&file).unwrap();
    Arc::new(Reel::new(program, file, own))
}

#[test]
fn the_window_sees_the_film_where_it_is_moved_to() {
    if !here() {
        return;
    }
    let dir = Folder::new("see");
    let reel = two_colours(&dir);
    let (tell, hear) = Tell::to_test();
    let stills = Stills::start(reel.clone(), tell.clone());
    let wait = |what: &str| hear.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| panic!("{what}"));
    for at in [0.5, 1.0, 5.0] {
        stills.ask(at, (160, 90));
    }
    loop {
        match wait("a still") {
            Told::Frame { frame, at, run: 0 } if at == 5.0 => {
                assert!(frame.size == (160, 90) && is(middle(&frame), BLUE), "{:?}", middle(&frame));
                break;
            }
            Told::Frame { frame, .. } => assert!(is(middle(&frame), RED)),
            _ => panic!("something else"),
        }
    }
    stills.ask(5.99, (160, 90));
    assert!(matches!(wait("the end"), Told::Frame { frame, .. } if is(middle(&frame), BLUE)));
    drop(stills);
    strip(reel, (96, 54), Arc::default(), tell);
    let mut seen = [false; STRIP];
    for _ in 0..STRIP {
        let Told::Strip(i, frame) = wait("the strip") else { panic!("something else") };
        assert!(is(middle(&frame), if i < STRIP / 2 { RED } else { BLUE }), "{i}");
        seen[i] = true;
    }
    assert!(seen.iter().all(|s| *s));
}

#[test]
fn the_film_plays_from_where_it_is_to_where_it_ends() {
    if !here() {
        return;
    }
    let dir = Folder::new("play");
    let reel = two_colours(&dir);
    let (tell, hear) = Tell::to_test();
    let waiting = Arc::new(AtomicU32::new(0));
    let asked = |from: f64, to: f64| Asked { from, to, size: (160, 90), muted: Arc::new(AtomicBool::new(true)), waiting: waiting.clone() };
    let play = Play::start(reel.clone(), asked(2.0, 4.5), 7, tell.clone());
    let (mut last, mut shown, mut began) = (0.0, 0, None);
    loop {
        match hear.recv_timeout(Duration::from_secs(20)).expect("it plays") {
            Told::Frame { frame, at, run } => {
                waiting.fetch_sub(1, Ordering::Relaxed);
                began.get_or_insert_with(Instant::now);
                assert!(run == 7 && at >= last && (2.0..4.5).contains(&at), "{at}");
                if (at - 3.0).abs() > 0.05 {
                    assert!(is(middle(&frame), if at < 3.0 { RED } else { BLUE }), "{at}");
                }
                (last, shown) = (at, shown + 1);
            }
            Told::Played(run) => {
                assert_eq!(run, 7);
                break;
            }
            _ => panic!("something else"),
        }
    }
    let took = began.unwrap().elapsed().as_secs_f64();
    assert!((2.0..4.5).contains(&took) && shown > 30 && last > 4.3, "{took} s, {shown} pictures, the last at {last}");
    drop(play);
    let play = Play::start(reel, asked(0.0, 6.0), 8, tell);
    let _ = hear.recv_timeout(Duration::from_secs(20)).expect("it plays");
    drop(play);
    std::thread::sleep(Duration::from_millis(400));
    while let Ok(t) = hear.try_recv() {
        assert!(!matches!(t, Told::Played(_) | Told::NoPicture));
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(hear.try_recv().is_err());
}

#[test]
fn windows_itself_does_what_it_can_without_ffmpeg() {
    let can = |wish: Wish| media::can(&wish);
    assert!(can(Wish { side: Some(720), ..Wish::default() }) && can(Wish { silent: true, ..Wish::default() }));
    assert!(!can(Wish { turn: 1, ..Wish::default() }) && !can(Wish { part: [0.0, 0.0, 0.5, 1.0], ..Wish::default() }));
}

#[test]
#[ignore = "needs Filee"]
fn a_film_is_saved_as_whatever_is_chosen() {
    assert!(here() && super::super::filee::engine::ready());
    let dir = Folder::new("into");
    let words = dir.0.join("w.srt");
    std::fs::write(&words, "1\n00:00:01,000 --> 00:00:03,000\nMerhaba\n").unwrap();
    let film = film(&dir, "a.mp4", "1920x1080", 30, 6, &[]);
    let file = dir.0.join("k.mkv");
    run(&["-i", &film.to_string_lossy(), "-i", &words.to_string_lossy(), "-map", "0", "-map", "1", "-c", "copy", "-c:s", "srt", &file.to_string_lossy()]);
    let own = own(&file).unwrap();
    assert!(own.words);
    let cut = Wish { time: Some((2.0, 4.0)), ..Wish::default() };
    let part = Wish { part: [0.0, 0.0, 0.5, 1.0], turn: 1, ..Wish::default() };
    for (wish, id, called) in [
        (&Wish::default(), "mov", "k.mov"),
        (&Wish::default(), "mp3", "k.mp3"),
        (&Wish::default(), "srt", "k.srt"),
        (&cut, "mkv", "k - shortened.mkv"),
        (&cut, "webm", "k - shortened.webm"),
        (&cut, "avi", "k - shortened.avi"),
        (&cut, "wav", "k - shortened.wav"),
        (&cut, "gif", "k - shortened.gif"),
        (&part, "png", "k - edited.png"),
        (&part, "jpg", "k - edited.jpg"),
        (&part, "pdf", "k - edited.pdf"),
        (&Wish::default(), "png", "k.png"),
    ] {
        let since = Instant::now();
        let format = formats::by_id(id).unwrap();
        let (new, _) = save(&file, wish, Some(As { format, at: 3.0 }), &AtomicBool::new(false), &|_, p| assert!((0.0..=1.0).contains(&p), "{id}: {p}"))
        .unwrap_or_else(|e| panic!("{id}: {}", match e { No::Pointless(w) | No::Cannot(w) => w, No::Stopped => "stopped".into() }));
        println!("{id}: {} {} bytes, {:.1} s", name(&new), new.metadata().unwrap().len(), since.elapsed().as_secs_f32());
        assert_eq!(name(&new), called);
        match into::keeps(format) {
            Keeps::Film => {
                let o = super::own(&new).unwrap();
                let long = wish.time.map_or(6.0, |(a, b)| b - a);
                assert!((o.w, o.h) == (1920, 1080) && (o.seconds - long).abs() < 0.2 && o.sound.is_some(), "{id}: {o:?}");
            }
            Keeps::Still if matches!(id, "png" | "jpg") => {
                let o = super::own(&new).unwrap();
                assert_eq!((o.w, o.h), if wish.turn == 1 { (540, 1920) } else { (1920, 1080) }, "{id}");
            }
            Keeps::Words => assert!(std::fs::read_to_string(&new).unwrap().contains("Merhaba")),
            _ => {}
        }
    }
    assert!(dir.names().iter().all(|n| !n.starts_with(".adareva") && !n.ends_with(".part")), "{:?}", dir.names());
    assert!(matches!(save(&file, &Wish::default(), Some(As { format: formats::by_id("mkv").unwrap(), at: 0.0 }), &AtomicBool::new(false), &|_, _| {}), Err(No::Pointless(_))));
}
