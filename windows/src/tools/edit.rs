use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Imaging::IWICImagingFactory;

use super::convert::{Kind, NO_ROOM, Outcome, UNREADABLE, Unfinished, cannot, ending_of, kind_of, read};
use super::filee::packs::{FFMPEG, FILEE, Pack};
use super::filee::run::How;
use super::filee::tasks::{EDIT, Task};
use super::film::{self, plan::Wish};
use super::filee::{self};
use super::{News, marks, names};
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::render::{few, picture};

const SMALLER: f32 = 0.75;
const KEPT: f32 = 0.95;
const LONGEST: u32 = 30_000;
const POINTS: u64 = 120_000_000;

pub fn can(t: &Task, files: &[String]) -> bool {
    let all = |endings: &[&str]| files.iter().all(|f| endings.contains(&ending_of(f).as_str()));
    match t.id {
        "compress-image" => all(&["jpg", "jpeg", "jfif", "png"]),
        "half-size" | "double-size" | "rotate-left" | "rotate-right" | "flip-horizontal" | "grayscale" => all(&["jpg", "jpeg", "jfif", "png", "bmp"]),
        "clean-picture" => all(&["jpg", "jpeg", "jfif", "png", "webp"]),
        "merge-images" => files.iter().all(|f| kind_of(f) == Some(Kind::Picture)),
        _ => film_wish(t).is_some() && files.iter().all(|f| kind_of(f) == Some(Kind::Video)),
    }
}

fn film_wish(t: &Task) -> Option<Wish> {
    match (t.id, t.goal) {
        (EDIT, _) => Some(Wish::default()),
        ("no-sound", _) => Some(Wish { silent: true, ..Wish::default() }),
        (_, Some(goal)) => Some(Wish { goal, ..Wish::default() }),
        _ => None,
    }
}

struct Pic {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Pic {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.w as usize + x as usize) * 4;
        [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]]
    }

    fn of(&self, w: u32, h: u32, from: impl Fn(u32, u32) -> (u32, u32)) -> Pic {
        let mut px = Vec::with_capacity(self.px.len());
        for y in 0..h {
            for x in 0..w {
                let (a, b) = from(x, y);
                px.extend(self.at(a, b));
            }
        }
        Pic { w, h, px }
    }

    fn grey(mut self) -> Pic {
        for p in self.px.chunks_exact_mut(4) {
            let v = (u32::from(p[0]) * 114 + u32::from(p[1]) * 587 + u32::from(p[2]) * 299 + 500) / 1000;
            p[..3].fill(v as u8);
        }
        self
    }
}

fn done(wic: &IWICImagingFactory, t: &Task, p: Pic) -> windows::core::Result<Pic> {
    let sized = |w: u32, h: u32| Ok(Pic { w, h, px: picture::resized(wic, (p.w, p.h), &p.px, (w, h))? });
    let (w, h) = (p.w, p.h);
    match t.id {
        "half-size" => sized((w / 2).max(1), (h / 2).max(1)),
        "double-size" => sized(w * 2, h * 2),
        "rotate-left" => Ok(p.of(h, w, |x, y| (w - 1 - y, x))),
        "rotate-right" => Ok(p.of(h, w, |x, y| (y, h - 1 - x))),
        "flip-horizontal" => Ok(p.of(w, h, |x, y| (w - 1 - x, y))),
        "grayscale" => Ok(p.grey()),
        _ => Ok(p),
    }
}

const UNWRITTEN: &str = k!("That picture couldn't be written");

fn one_picture(file: &str, t: &Task) -> Result<Vec<u8>, String> {
    let old = std::fs::read(file).map_err(|e| cannot(UNREADABLE, e))?;
    if t.id == "clean-picture" {
        return marks::clean(&old).ok_or_else(|| tr(UNREADABLE).into());
    }
    let wic = picture::factory().map_err(|e| cannot(k!("Windows' picture support is missing"), e))?;
    let (w, h, px) = read(&wic, file)?;
    let p = done(&wic, t, Pic { w, h, px }).map_err(|e| cannot(UNWRITTEN, e))?;
    let (to, quality) = match ending_of(file).as_str() {
        "png" => (picture::Format::Png, KEPT),
        "bmp" => (picture::Format::Bmp, KEPT),
        _ => (picture::Format::Jpeg, if t.smaller { SMALLER } else { KEPT }),
    };
    let new = if t.smaller && to == picture::Format::Png {
        few::png(p.w, p.h, &p.px)
    } else {
        picture::encode_at(&wic, p.w, p.h, &p.px, to, quality).map_err(|e| cannot(UNWRITTEN, e))?
    };
    Ok(marks::carry(&old, new))
}

fn joined(sizes: &[(u32, u32)]) -> ((u32, u32), Vec<(u32, u32, u32, u32)>) {
    let upright = sizes.iter().filter(|(w, h)| h > w).count() * 2 > sizes.len();
    let sides = |s: &(u32, u32)| if upright { (f64::from(s.0.max(1)), f64::from(s.1.max(1))) } else { (f64::from(s.1.max(1)), f64::from(s.0.max(1))) };
    let mut across = sizes.iter().map(|s| sides(s).1).fold(f64::INFINITY, f64::min);
    let long = |across: f64| sizes.iter().map(|s| (sides(s).0 * across / sides(s).1).max(1.0)).sum::<f64>();
    let most = f64::from(LONGEST);
    let over = (long(across) / most).max((long(across) * across / POINTS as f64).sqrt());
    if over > 1.0 {
        across = (across / over).max(1.0);
    }
    let across = across.floor().max(1.0);
    let mut at = 0u32;
    let mut places = Vec::new();
    for s in sizes {
        let along = (sides(s).0 * across / sides(s).1).round().max(1.0) as u32;
        places.push(if upright { (at, 0, along, across as u32) } else { (0, at, across as u32, along) });
        at += along;
    }
    (if upright { (at, across as u32) } else { (across as u32, at) }, places)
}

fn all_pictures(files: &[String], stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<u8>, String> {
    let wic = picture::factory().map_err(|e| cannot(k!("Windows' picture support is missing"), e))?;
    let size = |f: &String| picture::open(&wic, Path::new(f)).and_then(|p| picture::size(&p)).map_err(|e| cannot(UNREADABLE, e));
    let sizes = files.iter().map(size).collect::<Result<Vec<_>, _>>()?;
    let ((w, h), places) = joined(&sizes);
    let mut all = vec![0u8; w as usize * h as usize * 4];
    for (i, (f, at)) in files.iter().zip(&places).enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let (pw, ph, px) = read(&wic, f)?;
        let px = if (pw, ph) == (at.2, at.3) { px } else { picture::resized(&wic, (pw, ph), &px, (at.2, at.3)).map_err(|e| cannot(UNWRITTEN, e))? };
        for (row, line) in px.chunks_exact(at.2 as usize * 4).enumerate() {
            let from = ((at.1 as usize + row) * w as usize + at.0 as usize) * 4;
            all[from..from + line.len()].copy_from_slice(line);
        }
        progress((i + 1) as f32 / files.len() as f32);
    }
    let to = if ending_of(&files[0]) == "png" { picture::Format::Png } else { picture::Format::Jpeg };
    picture::encode_at(&wic, w, h, &all, to, KEPT).map_err(|e| cannot(UNWRITTEN, e))
}

#[derive(Debug, PartialEq)]
pub enum No {
    Stopped,
    Pointless(String),
    Cannot(String),
}

impl From<String> for No {
    fn from(why: String) -> No {
        if why.is_empty() { No::Stopped } else { No::Cannot(why) }
    }
}

fn one(files: &[String], t: &Task, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(String, (u64, u64)), No> {
    let first = Path::new(&files[0]);
    if let Some(wish) = film_wish(t) {
        return film::make(first, &wish, stop, progress).map(|(made, sizes)| (made.to_string_lossy().into_owned(), sizes));
    }
    let nameless = || No::Cannot(tr("That file has no name").into());
    let (dir, own) = first.parent().zip(first.file_stem()).ok_or_else(nameless)?;
    let was = first.metadata().map(|m| m.len()).unwrap_or(0);
    let stem = names::stem(t, &own.to_string_lossy());
    let ending = match (t.ending, t.joins()) {
        (Some(e), _) => e.to_string(),
        (None, true) => if ending_of(&files[0]) == "png" { "png" } else { "jpg" }.into(),
        (None, false) => first.extension().unwrap_or_default().to_string_lossy().into_owned(),
    };
    let part = Unfinished::begin(dir, &format!("{stem}.{ending}")).map_err(|e| cannot(NO_ROOM, e))?;
    let new = if t.joins() { all_pictures(files, stop, progress)? } else { one_picture(&files[0], t)? };
    if t.smaller && new.len() as u64 >= was {
        return Err(No::Pointless(tr(NO_SMALLER).into()));
    }
    std::fs::write(&part.0, new).map_err(|e| cannot(NO_ROOM, e))?;
    let is = part.0.metadata().map(|m| m.len()).unwrap_or(0);
    let made = part.finish(dir, &stem, &ending).map_err(|e| cannot(NO_ROOM, e))?;
    Ok((made.to_string_lossy().into_owned(), (was, is)))
}

pub const NO_SMALLER: &str = k!("It doesn't get any smaller");

pub fn make(files: &[String], t: &'static Task, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    let jobs: Vec<&[String]> = if t.joins() { vec![files] } else { files.chunks(1).collect() };
    let mut out = Outcome::default();
    for (i, job) in jobs.iter().enumerate() {
        let part = |p: f32| progress((i as f32 + p) / jobs.len() as f32);
        let done = if stop.load(Ordering::Relaxed) { Err(No::Stopped) } else { one(job, t, stop, &part) };
        match done {
            Ok((file, (was, is))) => {
                out.made.push(file);
                if t.smaller || t.goal.is_some() {
                    out.sizes = (out.sizes.0 + was, out.sizes.1 + is);
                }
            }
            Err(No::Stopped) => {
                out.stopped = true;
                break;
            }
            Err(No::Pointless(why)) => out.fail(job, why),
            Err(No::Cannot(why)) => {
                let by_filee = (t.filees() && filee::engine::ready()).then(|| filee::job::make(job, How::Task(t), stop, &part));
                match by_filee {
                    Some(o) if !o.made.is_empty() => {
                        out.made.extend(o.made);
                        out.sizes = (out.sizes.0 + o.sizes.0, out.sizes.1 + o.sizes.1);
                        if !o.failed.is_empty() {
                            out.fail(&o.failed, o.why);
                        }
                    }
                    _ => {
                        if film_wish(t).is_some() {
                            out.miss(FFMPEG);
                        } else if t.filees() {
                            out.miss(FILEE);
                        }
                        out.fail(job, why);
                    }
                }
            }
        }
        part(1.0);
    }
    out
}

pub fn start(job: u64, files: Vec<String>, t: &'static Task, packs: Vec<&'static Pack>, tx: EventSender) -> Arc<AtomicBool> {
    let news = tx.clone();
    filee::job::start_with(job, packs, tx, move |stop, progress| {
        if t.id != EDIT {
            return make(&files, t, stop, progress);
        }
        if let Some(f) = files.first() {
            news.send(AppEvent::Tool(News::Film(film::News::Open(f.clone()))));
        }
        Outcome { stopped: true, ..Outcome::default() }
    })
}

#[cfg(test)]
mod tests {
    use super::super::filee::tasks::by_id;
    use super::*;
    use crate::render::image::decode_pixels;

    fn folder(name: &str) -> std::path::PathBuf {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let d = std::env::temp_dir().join(format!("np-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn run(files: &[&Path], id: &str) -> Outcome {
        let files: Vec<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        let t = by_id(id).unwrap();
        assert!(can(t, &files), "{id}");
        make(&files, t, &AtomicBool::new(false), &|_| {})
    }

    fn pixels(file: &str) -> (u32, u32, Vec<u8>) {
        decode_pixels(&std::fs::read(file).unwrap(), 10_000).unwrap()
    }

    fn six(dir: &Path, name: &str) -> (std::path::PathBuf, Vec<[u8; 4]>) {
        let c: Vec<[u8; 4]> = (0..6u8).map(|i| [i * 40, 250 - i * 40, i * 7, 255]).collect();
        let wic = picture::factory().unwrap();
        let file = dir.join(name);
        std::fs::write(&file, picture::encode(&wic, 2, 3, &c.concat(), picture::Format::Png).unwrap()).unwrap();
        (file, c)
    }

    #[test]
    fn a_picture_is_turned_and_mirrored_beside_the_old_one() {
        let dir = folder("turn");
        let (file, c) = six(&dir, "a.PNG");
        let got = |id: &str| {
            let o = run(&[&file], id);
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{id}");
            let (w, h, px) = pixels(&o.made[0]);
            (w, h, px.chunks(4).map(|p| c.iter().position(|c| c == p).unwrap()).collect::<Vec<_>>(), o.made[0].clone())
        };
        let left = got("rotate-left");
        assert_eq!((left.0, left.1, &left.2[..]), (3, 2, &[1, 3, 5, 0, 2, 4][..]));
        assert!(left.3.ends_with(r"a - turned.PNG"), "{}", left.3);
        let right = got("rotate-right");
        assert_eq!((right.0, right.1, &right.2[..]), (3, 2, &[4, 2, 0, 5, 3, 1][..]));
        assert!(right.3.ends_with(r"a - turned (2).PNG"));
        assert_eq!(got("flip-horizontal").2, [1, 0, 3, 2, 5, 4]);
        let o = run(&[&file], "grayscale");
        assert!(pixels(&o.made[0]).2.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255));
        let sizes = |id| { let (w, h, _) = pixels(&run(&[&file], id).made[0]); (w, h) };
        assert_eq!((sizes("half-size"), sizes("double-size")), ((1, 1), (4, 6)));
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with("part")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn photo(dir: &Path, name: &str, w: u32, h: u32) -> std::path::PathBuf {
        let mut n = 7u32;
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let v = |k: u32| ((x * k + y * 2) % 200 + (n >> 16) % 24) as u8;
                px.extend([v(1), v(2), v(3), 255]);
            }
        }
        let wic = picture::factory().unwrap();
        let to = if name.ends_with("png") { picture::Format::Png } else { picture::Format::Jpeg };
        let file = dir.join(name);
        std::fs::write(&file, picture::encode_at(&wic, w, h, &px, to, 0.97).unwrap()).unwrap();
        file
    }

    fn smaller_and_smaller(name: &str) {
        let dir = folder(name);
        let file = photo(&dir, name, 320, 200);
        let o = run(&[&file], "compress-image");
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
        let is = std::fs::metadata(&o.made[0]).unwrap().len();
        assert_eq!(o.sizes, (std::fs::metadata(&file).unwrap().len(), is));
        assert!(is * 10 < o.sizes.0 * 7, "{:?}", o.sizes);
        assert_eq!((pixels(&o.made[0]).0, pixels(&o.made[0]).1), (320, 200));
        let mut last = o.made[0].clone();
        let why = loop {
            let o = run(&[Path::new(&last)], "compress-image");
            match o.made.first() {
                Some(f) => last = f.clone(),
                None => break o.why,
            }
        };
        assert_eq!(why, NO_SMALLER);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_screenshot_gets_smaller_and_says_by_how_much() {
        smaller_and_smaller("b.png");
    }

    #[test]
    fn a_photo_gets_smaller_and_says_by_how_much() {
        smaller_and_smaller("b.jpg");
    }

    #[test]
    fn pictures_are_joined_as_they_stand() {
        assert_eq!(joined(&[(200, 100), (100, 50)]), ((100, 100), vec![(0, 0, 100, 50), (0, 50, 100, 50)]));
        assert_eq!(joined(&[(100, 200), (300, 600)]), ((200, 200), vec![(0, 0, 100, 200), (100, 0, 100, 200)]));
        let many = vec![(4000, 3000); 200];
        let ((w, h), places) = joined(&many);
        assert!(h <= LONGEST + 200 && u64::from(w) * u64::from(h) <= POINTS + 1_000_000 && w > 0 && places.len() == 200);
        let dir = folder("join");
        let (a, b) = (photo(&dir, "1.jpg", 80, 40), photo(&dir, "2.png", 160, 80));
        let o = run(&[&a, &b], "merge-images");
        assert_eq!(o.why, "");
        let (w, h, px) = pixels(&o.made[0]);
        assert_eq!((w, h, o.made.len()), (80, 80, 1));
        assert!(o.made[0].ends_with(r"1 - joined.jpg") && px.chunks(4).all(|p| p[3] == 255));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_photo_tells_is_taken_out_and_the_picture_stays() {
        let dir = folder("clean");
        let file = photo(&dir, "c.jpg", 60, 40);
        let plain = std::fs::read(&file).unwrap();
        let at = 4 + usize::from(u16::from_be_bytes([plain[4], plain[5]])) - 2 + 2;
        let with = [&plain[..at], b"\xFF\xFE\x00\x0Bsecret me", &plain[at..]].concat();
        std::fs::write(&file, &with).unwrap();
        let o = run(&[&file], "clean-picture");
        assert_eq!(o.why, "");
        let new = std::fs::read(&o.made[0]).unwrap();
        assert!(!new.windows(6).any(|w| w == b"secret"));
        assert_eq!(pixels(&o.made[0]), pixels(&file.to_string_lossy()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_that_cannot_be_read_says_so_and_keeps_no_other_from_it() {
        let dir = folder("bad");
        let bad = dir.join("x.jpg");
        std::fs::write(&bad, b"not a picture").unwrap();
        let good = photo(&dir, "y.jpg", 50, 50);
        let o = run(&[&bad, &good], "rotate-left");
        assert_eq!((o.made.len(), o.failed.len()), (1, 1));
        assert!(!o.why.is_empty() && !can(by_id("rotate-left").unwrap(), &["D:\\a.heic".into()]));
        let film = dir.join("f.mp4");
        std::fs::write(&film, b"tiny").unwrap();
        let o = run(&[&film], "for-discord");
        assert_eq!(o.why, "The video can't be read");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4, "nothing unfinished is left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
