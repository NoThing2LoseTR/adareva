use super::*;
use crate::filee::tasks;
use crate::{edit, offers};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let d = std::env::temp_dir().join(format!("adareva-film-dene-{name}-{}", std::process::id()));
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
    convert::tools().ffmpeg
}

fn ffmpeg(args: &[&str]) -> String {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-nostdin", "-y"]).args(args);
    let out = cmd.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}\n{said}");
    said + &String::from_utf8_lossy(&out.stdout)
}

fn film(dir: &Folder, name: &str, size: &str, fps: u32, seconds: u32, more: &[&str]) -> PathBuf {
    let file = dir.0.join(name);
    let (picture, sound) = (format!("testsrc2=size={size}:rate={fps}:duration={seconds}"), format!("sine=frequency=440:duration={seconds}"));
    let (gap, to) = ((fps * 2).to_string(), file.to_string_lossy().into_owned());
    let mut a = vec!["-f", "lavfi", "-i", &picture, "-f", "lavfi", "-i", &sound, "-pix_fmt", "yuv420p", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-g", &gap, "-c:a", "aac"];
    a.extend(more);
    a.push(&to);
    ffmpeg(&a);
    file
}

fn made(file: &Path, wish: &Wish) -> (PathBuf, Own) {
    let (new, _) = match make(file, wish, &Progress::unheard(), (0.0, 1.0)) {
        Ok(m) => m,
        Err(No::Pointless(why) | No::Cannot(why)) => panic!("{why}"),
    };
    let own = own(&new).unwrap();
    (new, own)
}

fn alike(new: &Path, old: &Path, of: &str) -> f64 {
    alike_from(0, new, old, of)
}

fn alike_from(first: u32, new: &Path, old: &Path, of: &str) -> f64 {
    let said = ffmpeg(&["-i", &new.to_string_lossy(), "-i", &old.to_string_lossy(), "-filter_complex", &format!("[0:v]trim=start_frame={first},settb=AVTB,setpts=N*1000[a];[1:v]{of},settb=AVTB,setpts=N*1000[b];[a][b]ssim=shortest=1"), "-f", "null", "-"]);
    said.rsplit_once("All:").and_then(|(_, t)| t.split_whitespace().next()).unwrap().parse().unwrap()
}

fn near(new: &Path, old: &Path, of: &str) {
    let is = alike(new, old, of).max(alike_from(1, new, old, of));
    assert!(is > 0.98, "{}: {is}", new.display());
}

#[test]
fn a_piece_of_a_film_is_taken_over_as_it_is() {
    if !here() {
        return;
    }
    let dir = Folder::new("piece");
    for (name, more) in [("a.mkv", &[][..]), ("b.mp4", &[]), ("c.ts", &["-output_ts_offset", "3"])] {
        let file = film(&dir, name, "640x360", 30, 10, more);
        let wish = Wish { time: Some((5.1, 8.0)), ..Wish::default() };
        assert!(wish.copies(&own(&file).unwrap()), "{name}");
        let (new, o) = made(&file, &wish);
        assert!((o.seconds - 4.0).abs() < 0.15, "{name}: {o:?}");
        assert_eq!((o.w, o.h, o.codec.as_str(), o.sound.as_deref()), (640, 360, "h264", Some("aac")));
        assert_eq!(alike(&new, &file, "trim=start_frame=120"), 1.0, "{name}");
        let (new, o) = made(&file, &Wish { exact: true, ..wish });
        assert!((o.seconds - 2.9).abs() < 0.1, "{name}: {o:?}");
        near(&new, &file, "trim=start_frame=153");
    }
    assert_eq!(dir.names(), ["a - kesilmiş (2).mp4", "a - kesilmiş.mp4", "a.mkv", "b - kesilmiş (2).mp4", "b - kesilmiş.mp4", "b.mp4", "c - kesilmiş (2).mp4", "c - kesilmiş.mp4", "c.ts"]);
}

#[test]
fn sound_and_picture_stay_together() {
    if !here() {
        return;
    }
    let dir = Folder::new("sync");
    let file = dir.0.join("a.mkv");
    ffmpeg(&["-f", "lavfi", "-i", "color=black:size=320x180:rate=30:duration=10,drawbox=color=white:t=fill:enable='between(t,6,6.2)'", "-f", "lavfi", "-i", "sine=frequency=1000:duration=10,volume='between(t,6,6.2)':eval=frame", "-c:v", "libx264", "-g", "60", "-c:a", "aac", &file.to_string_lossy()]);
    for exact in [false, true] {
        let (new, _) = made(&file, &Wish { time: Some((5.0, 9.0)), exact, ..Wish::default() });
        let said = ffmpeg(&["-i", &new.to_string_lossy(), "-af", "silencedetect=noise=-30dB:d=0.3", "-vf", "blackdetect=d=0.3:pix_th=0.2", "-f", "null", "-"]);
        let at = |what: &str| said.split_once(what).and_then(|(_, t)| t.split_whitespace().next()).and_then(|t| t.parse::<f64>().ok()).unwrap_or_else(|| panic!("{what}: {said}"));
        let (heard, seen) = (at("silence_end: "), at("black_end:"));
        assert!((heard - seen).abs() < 0.08 && (seen - if exact { 1.0 } else { 2.0 }).abs() < 0.08, "exact {exact}: heard {heard}, seen {seen}");
    }
}

#[test]
fn a_film_is_cropped_turned_and_mirrored_without_a_loss_one_sees() {
    if !here() {
        return;
    }
    let dir = Folder::new("crop");
    let file = film(&dir, "a.mp4", "1280x720", 30, 2, &[]);
    let part = Wish { part: [0.25, 0.0, 0.5, 1.0], ..Wish::default() };
    let (new, o) = made(&file, &part);
    assert_eq!((o.w, o.h), (640, 720));
    assert!(new.ends_with("a - kırpılmış.mp4"));
    near(&new, &file, "crop=640:720:320:0");
    let (new, o) = made(&file, &Wish { turn: 1, mirror: true, part: [0.0, 0.0, 1.0, 0.5], ..Wish::default() });
    assert_eq!((o.w, o.h), (720, 640));
    assert!(new.ends_with("a - düzenlenmiş.mp4"));
    near(&new, &file, "transpose=clock,hflip,crop=720:640:0:0");
    let phone = dir.0.join("tel.mp4");
    ffmpeg(&["-display_rotation", "90", "-i", &file.to_string_lossy(), "-c", "copy", &phone.to_string_lossy()]);
    let upright = own(&phone).unwrap();
    assert_eq!((upright.w, upright.h), (720, 1280));
    let (new, o) = made(&phone, &Wish { part: [0.0, 0.0, 1.0, 0.5], ..Wish::default() });
    assert_eq!((o.w, o.h), (720, 640));
    near(&new, &phone, "crop=720:640:0:0");
    let (_, o) = made(&phone, &Wish { silent: true, ..Wish::default() });
    assert_eq!((o.w, o.h, o.sound), (720, 1280, None));
}

#[test]
fn a_film_gets_another_size() {
    if !here() {
        return;
    }
    let dir = Folder::new("size");
    let file = film(&dir, "a.mkv", "1920x1080", 30, 1, &[]);
    let (new, o) = made(&file, &Wish { side: Some(720), ..Wish::default() });
    assert_eq!((o.w, o.h, new.file_name().unwrap().to_string_lossy().as_ref()), (1280, 720, "a - 720p.mp4"));
    near(&new, &file, "scale=1280:720:flags=lanczos");
    let (new, o) = made(&file, &Wish { side: Some(2160), ..Wish::default() });
    assert_eq!((o.w, o.h, new.file_name().unwrap().to_string_lossy().as_ref()), (3840, 2160, "a - 4K.mp4"));
    let to = |key: &str| offers::make(std::slice::from_ref(&file), offers::What::from_key(key).unwrap(), &[], &Progress::unheard()).unwrap().remove(0);
    let same = to("mp4");
    assert!(same.ends_with("/a.mp4") && alike(Path::new(&same), &file, "null") == 1.0, "{same}");
    let small = to("mp4-720");
    assert!(small.ends_with("/a - 720p (2).mp4") && own(Path::new(&small)).unwrap().h == 720, "{small}");
    let mov = film(&dir, "b.mov", "320x180", 30, 1, &[]);
    let common = Wish { common: true, ..Wish::default() };
    let (new, _) = made(&mov, &common);
    assert!(new.ends_with("b.mp4"));
    assert!(matches!(make(&new, &common, &Progress::unheard(), (0.0, 1.0)), Err(No::Pointless(why)) if why == "Bu video zaten böyle"));
}

fn task(file: &Path, id: &str) -> Result<String, String> {
    let (t, files) = (tasks::by_id(id).unwrap(), [file.to_path_buf()]);
    assert!(edit::can(t, &files, &convert::tools()), "{id}");
    edit::make(&convert::tools(), &files, t, &Progress::unheard()).map(|mut m| m.remove(0))
}

#[test]
fn a_film_gets_below_what_can_be_sent() {
    if !here() {
        return;
    }
    let dir = Folder::new("fit");
    let file = film(&dir, "maç.mkv", "1280x720", 60, 5, &["-vf", "noise=alls=60:allf=t", "-crf", "4"]);
    let was = file.metadata().unwrap().len();
    assert!(was > plan::bytes(64), "{was}");
    let small = task(&file, "for-discord").unwrap();
    let o = own(Path::new(&small)).unwrap();
    assert!(small.ends_with("/maç - Discord.mp4") && o.bytes <= plan::bytes(20) && o.bytes > 3_000_000, "{small}: {o:?}");
    assert!((o.seconds - 5.0).abs() < 0.3 && o.sound.is_some() && o.codec == "h264");
    assert_eq!(task(Path::new(&small), "for-discord").unwrap_err(), "Bu video zaten 20 MB'tan küçük");
    assert_eq!(task(Path::new(&small), "for-youtube").unwrap_err(), "Bu video YouTube'a olduğu gibi yüklenebilir");
    let sent = own(Path::new(&task(&file, "for-whatsapp").unwrap())).unwrap();
    assert!(sent.h == 720 && (sent.fps - 30.0).abs() < 0.1 && sent.bytes <= plan::bytes(64), "{sent:?}");
    let quiet = own(Path::new(&task(&file, "no-sound").unwrap())).unwrap();
    assert!(quiet.sound.is_none() && (quiet.fps - 60.0).abs() < 0.1 && quiet.bytes > was / 2, "the picture is as it was");
    assert_eq!(dir.names(), ["maç - Discord.mp4", "maç - WhatsApp.mp4", "maç - sessiz.mp4", "maç.mkv"], "nothing unfinished is left");
}

#[test]
fn a_bright_film_stays_so_or_is_made_for_all_screens() {
    if !here() {
        return;
    }
    let dir = Folder::new("hdr");
    let file = film(&dir, "a.mkv", "1280x720", 30, 1, &["-pix_fmt", "yuv420p10le", "-c:v", "libx265", "-x265-params", "log-level=error", "-color_primaries", "bt2020", "-color_trc", "smpte2084", "-colorspace", "bt2020nc"]);
    let o = own(&file).unwrap();
    assert_eq!((o.hdr, o.deep, o.codec.as_str()), (Some("smpte2084"), true, "hevc"));
    let (_, o) = made(&file, &Wish { part: [0.0, 0.0, 0.5, 1.0], ..Wish::default() });
    assert_eq!((o.w, o.hdr, o.deep, o.codec.as_str()), (640, Some("smpte2084"), true, "hevc"));
    let (_, o) = made(&file, &Wish { goal: Goal::WhatsApp, ..Wish::default() });
    assert_eq!((o.hdr, o.deep, o.codec.as_str()), (None, false, "h264"));
}

#[test]
fn the_window_is_told_what_would_come_of_it() {
    if !here() {
        return;
    }
    let dir = Folder::new("window");
    let file = film(&dir, "a.mp4", "640x360", 30, 10, &[]);
    let v = look(&file).unwrap();
    assert_eq!((v["ad"].as_str(), v["en"].as_u64(), v["boy"].as_u64(), v["ses"].as_bool(), v["kisa"].as_str()), (Some("a.mp4"), Some(640), Some(360), Some(true), Some("360p")));
    let of = |w: Value| outcome(&file, &wish(&w), None).unwrap();
    let v = of(json!({}));
    assert_eq!((v["ayni"].as_bool(), v["kopya"].as_bool()), (Some(true), Some(true)));
    let v = of(json!({"bas": 5.1, "son": 8}));
    assert_eq!((v["ayni"].as_bool(), v["kopya"].as_bool(), v["bas"].as_f64(), v["ad"].as_str()), (Some(false), Some(true), Some(4.0), Some("a - kesilmiş.mp4")));
    let v = of(json!({"bas": 5.1, "son": 8, "tam": true, "don": -1, "hedef": "discord"}));
    assert_eq!((v["kopya"].as_bool(), v["bas"].as_f64(), v["en"].as_u64(), v["mb"].as_u64()), (Some(false), Some(5.1), Some(360), Some(20)));
    for at in [0.0, 5.0, 9.99] {
        assert!(picture(&file, at).unwrap().starts_with(&[0xFF, 0xD8]), "{at}");
    }
    assert!(picture(&file, f64::NAN).is_err() && !is_film(&dir.0) && !is_film(Path::new("a.mp4")) && is_film(&file));
    assert_eq!(own(&dir.0.join("yok.mp4")).unwrap_err(), "Bu dosya okunamadı");
    let progress = Progress::unheard();
    progress.halt();
    assert!(make(&file, &Wish { turn: 1, ..Wish::default() }, &progress, (0.0, 1.0)).is_err());
    assert_eq!(dir.names(), ["a.mp4"]);
}

#[test]
fn the_window_says_what_it_is_saved_as() {
    let of = |v: Value| save_as(&v).map(|a| (a.format.id, a.at));
    assert_eq!((of(json!({"tur": "mkv", "an": 2.5})), of(json!({"tur": "png", "an": -1.0})), of(json!({"tur": "gif"}))), (Some(("mkv", 2.5)), Some(("png", 0.0)), Some(("gif", 0.0))));
    assert!([json!({}), json!({"tur": "mp4"}), json!({"tur": "../x"}), json!({"tur": 3}), json!({"tur": "ifo"})].into_iter().all(|v| of(v).is_none()));
}

#[test]
#[ignore = "needs Filee"]
fn a_film_is_saved_as_whatever_is_chosen() {
    assert!(here() && crate::filee::engine::ready());
    let dir = Folder::new("into");
    let words = dir.0.join("w.srt");
    std::fs::write(&words, "1\n00:00:01,000 --> 00:00:03,000\nMerhaba\n").unwrap();
    let film = film(&dir, "a.mp4", "1920x1080", 30, 6, &[]);
    let file = dir.0.join("k.mkv");
    ffmpeg(&["-i", &film.to_string_lossy(), "-i", &words.to_string_lossy(), "-map", "0", "-map", "1", "-c", "copy", "-c:s", "srt", &file.to_string_lossy()]);
    let own = own(&file).unwrap();
    assert!(own.words);
    let cut = Wish { time: Some((2.0, 4.0)), ..Wish::default() };
    let part = Wish { part: [0.0, 0.0, 0.5, 1.0], turn: 1, ..Wish::default() };
    for (wish, id, called) in [
        (&Wish::default(), "mov", "k.mov"),
        (&Wish::default(), "mp3", "k.mp3"),
        (&Wish::default(), "srt", "k.srt"),
        (&cut, "mkv", "k - kesilmiş.mkv"),
        (&cut, "webm", "k - kesilmiş.webm"),
        (&cut, "avi", "k - kesilmiş.avi"),
        (&cut, "wav", "k - kesilmiş.wav"),
        (&cut, "gif", "k - kesilmiş.gif"),
        (&part, "png", "k - düzenlenmiş.png"),
        (&part, "jpg", "k - düzenlenmiş.jpg"),
        (&part, "pdf", "k - düzenlenmiş.pdf"),
        (&Wish::default(), "png", "k.png"),
    ] {
        let since = std::time::Instant::now();
        let format = formats::by_id(id).unwrap();
        let said = outcome(&file, wish, Some(As { format, at: 3.0 })).unwrap();
        let (new, _) = match make_into(&file, wish, As { format, at: 3.0 }, &Progress::unheard()) {
            Ok(m) => m,
            Err(No::Pointless(why) | No::Cannot(why)) => panic!("{id}: {why}"),
        };
        let name = new.file_name().unwrap().to_string_lossy().into_owned();
        println!("{id}: {name} {} bytes, {:.1} s", new.metadata().unwrap().len(), since.elapsed().as_secs_f32());
        assert_eq!((name.as_str(), said["ad"].as_str().unwrap()), (called, called));
        match into::keeps(format) {
            Keeps::Film => {
                let o = super::own(&new).unwrap();
                let long = wish.time.map_or(6.0, |(a, b)| b - a);
                assert!((o.w, o.h) == (1920, 1080) && (o.seconds - long).abs() < 0.2 && o.sound.is_some(), "{id}: {o:?}");
            }
            Keeps::Still if matches!(id, "png" | "jpg") => {
                let o = super::own(&new).unwrap();
                assert_eq!((o.w, o.h), if wish.turn == 1 { (540, 1920) } else { (1920, 1080) }, "{id}");
                assert_eq!((said["en"].as_u64(), said["boy"].as_u64()), (Some(o.w.into()), Some(o.h.into())));
            }
            Keeps::Words => assert!(std::fs::read_to_string(&new).unwrap().contains("Merhaba")),
            _ => {}
        }
    }
    assert!(dir.names().iter().all(|n| !n.starts_with('.')), "{:?}", dir.names());
    assert!(matches!(make_into(&file, &Wish::default(), As { format: formats::by_id("mkv").unwrap(), at: 0.0 }, &Progress::unheard()), Err(No::Pointless(_))));
}
