use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::convert::{Kind, Tools, kind_of, writable_dir};
use crate::film::plan::Wish;
use crate::filee::tasks::{EDIT, Task};
use crate::filee::{engine, job, run::How};
use crate::jobs::{self, Progress};
use crate::media::ending;
use crate::{dil, film, marks, names, t, tn};

const SMALLER: &str = "75";
const KEPT: &str = "95";
const LONGEST: u32 = 30_000;
const POINTS: u64 = 120_000_000;

pub const NO_SMALLER: &str = tn!("Daha fazla küçülmüyor");
pub const UNREADABLE: &str = tn!("Bu dosya okunamadı");
pub const UNWRITTEN: &str = tn!("Klasöre yazılamadı");

pub fn can(t: &Task, files: &[PathBuf], tools: &Tools) -> bool {
    let all = |endings: &[&str]| files.iter().all(|f| endings.contains(&ending(f).as_str()));
    let of = |kind: Kind| files.iter().all(|f| kind_of(f) == Some(kind));
    let magick = tools.magick.is_some();
    match t.id {
        "compress-image" => magick && all(&["jpg", "jpeg", "jfif", "png"]),
        "half-size" | "double-size" | "rotate-left" | "rotate-right" | "flip-horizontal" | "grayscale" => magick && all(&["jpg", "jpeg", "jfif", "png", "bmp"]),
        "clean-picture" => all(&["jpg", "jpeg", "jfif", "png", "webp"]),
        "merge-images" => magick && of(Kind::Picture),
        EDIT | "no-sound" => tools.ffmpeg && of(Kind::Video),
        _ => t.goal.is_some() && tools.ffmpeg && of(Kind::Video),
    }
}

pub fn cannot(what: &'static str, e: impl std::fmt::Display) -> String {
    crate::log(&format!("edit: {what}: {e}"));
    dil::word(what).to_string()
}

fn how(t: &Task) -> &'static [&'static str] {
    match t.id {
        "half-size" => &["-resize", "50%"],
        "double-size" => &["-resize", "200%"],
        "rotate-left" => &["-rotate", "-90", "+repage"],
        "rotate-right" => &["-rotate", "90", "+repage"],
        "flip-horizontal" => &["-flop"],
        "grayscale" => &["-colorspace", "Gray", "-colorspace", "sRGB"],
        _ => &[],
    }
}

fn written(to: &Path, smaller: bool) -> (Vec<&'static str>, String) {
    let to_png = ending(to) == "png";
    let how = match (to_png, smaller) {
        (true, true) => vec!["-colors", "256"],
        (true, false) => vec![],
        (false, true) => vec!["-quality", SMALLER],
        (false, false) => vec!["-quality", KEPT],
    };
    let kind = match (to_png, smaller) {
        (true, true) => "PNG:",
        (true, false) => "PNG32:",
        _ => "",
    };
    let more: &[&str] = if matches!(ending(to).as_str(), "jpg" | "jpeg" | "jfif") { &["-background", "white", "-alpha", "remove", "-alpha", "off", "-type", "TrueColor"] } else { &[] };
    (how.into_iter().chain(more.iter().copied()).collect(), format!("{kind}{}", to.display()))
}

fn one_picture(tools: &Tools, file: &Path, part: &Path, t: &Task, progress: &Progress) -> Result<(), String> {
    let old = std::fs::read(file).map_err(|e| cannot(UNREADABLE, e))?;
    let new = if t.id == "clean-picture" {
        marks::clean(&old).ok_or_else(|| dil::word(UNREADABLE).to_string())?
    } else {
        let magick = tools.magick.clone().ok_or(t!("ImageMagick kurulu değil"))?;
        let (as_, to) = written(part, t.smaller);
        let mut cmd = Command::new(magick);
        cmd.arg(format!("{}[0]", file.display())).arg("-auto-orient").args(how(t)).arg("-strip").args(as_).arg(to);
        jobs::run(cmd, progress, Duration::from_secs(300)).map_err(|e| if progress.stopped() { e } else { cannot(UNREADABLE, e) })?;
        marks::carry(&old, std::fs::read(part).map_err(|e| cannot(UNWRITTEN, e))?)
    };
    std::fs::write(part, new).map_err(|e| cannot(UNWRITTEN, e))
}

fn joined(sizes: &[(u32, u32)]) -> (bool, u32) {
    let beside = sizes.iter().filter(|(w, h)| h > w).count() * 2 > sizes.len();
    let sides = |s: &(u32, u32)| {
        let (w, h) = (f64::from(s.0.max(1)), f64::from(s.1.max(1)));
        if beside { (w, h) } else { (h, w) }
    };
    let across = sizes.iter().map(|s| sides(s).1).fold(f64::INFINITY, f64::min);
    let long = sizes.iter().map(|s| (sides(s).0 * across / sides(s).1).max(1.0)).sum::<f64>();
    let over = (long / f64::from(LONGEST)).max((long * across / POINTS as f64).sqrt()).max(1.0);
    (beside, (across / over).floor().max(1.0) as u32)
}

fn all_pictures(tools: &Tools, files: &[PathBuf], part: &Path, progress: &Progress) -> Result<(), String> {
    let magick = tools.magick.clone().ok_or(t!("ImageMagick kurulu değil"))?;
    let size = |f: &PathBuf| -> Result<(u32, u32), String> {
        let mut cmd = Command::new(&magick);
        cmd.arg(format!("{}[0]", f.display())).args(["-auto-orient", "-format", "%w %h", "info:"]);
        let said = jobs::run(cmd, progress, Duration::from_secs(120)).map_err(|e| if progress.stopped() { e } else { cannot(UNREADABLE, e) })?;
        let mut n = said.split_whitespace().filter_map(|x| x.parse().ok());
        n.next().zip(n.next()).ok_or_else(|| dil::word(UNREADABLE).to_string())
    };
    let sizes = files.iter().map(size).collect::<Result<Vec<_>, _>>()?;
    progress.set(0.3);
    let (beside, across) = joined(&sizes);
    let to_size = if beside { format!("x{across}") } else { format!("{across}x") };
    let mut cmd = Command::new(&magick);
    for f in files {
        cmd.arg("(").arg(format!("{}[0]", f.display())).args(["-auto-orient", "-resize", &to_size, "+repage", ")"]);
    }
    let (as_, to) = written(part, false);
    cmd.args(["-background", "none"]).arg(if beside { "+append" } else { "-append" }).arg("-strip").args(as_).arg(to);
    jobs::run(cmd, progress, Duration::from_secs(900)).map_err(|e| if progress.stopped() { e } else { cannot(UNREADABLE, e) }).map(|_| ())
}

fn film_wish(t: &Task) -> Option<Wish> {
    let goal = t.goal.unwrap_or_default();
    (t.goal.is_some() || t.id == "no-sound").then(|| Wish { goal, silent: t.goal.is_none(), ..Wish::default() })
}

pub struct Unfinished(pub PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub enum No {
    Pointless(String),
    Cannot(String),
}

impl From<String> for No {
    fn from(why: String) -> No {
        No::Cannot(why)
    }
}

fn one(tools: &Tools, files: &[PathBuf], t: &Task, progress: &Progress, part: (f64, f64)) -> Result<(PathBuf, (u64, u64)), No> {
    let first = &files[0];
    if let Some(wish) = film_wish(t) {
        return film::make(first, &wish, progress, part);
    }
    let dir = writable_dir(first.parent().unwrap_or(Path::new("/")));
    let was = first.metadata().map(|m| m.len()).unwrap_or(0);
    let stem = names::stem(t, &first.file_stem().unwrap_or_default().to_string_lossy());
    let ending = match (t.ending, t.joins()) {
        (Some(e), _) => e.to_string(),
        (None, true) => if ending(first) == "png" { "png" } else { "jpg" }.into(),
        (None, false) => first.extension().unwrap_or_default().to_string_lossy().into_owned(),
    };
    let new = Unfinished(jobs::free_name(&dir, &format!(".{stem}.adareva-{}", std::process::id()), &ending));
    if t.joins() {
        all_pictures(tools, files, &new.0, progress)?;
    } else {
        one_picture(tools, first, &new.0, t, progress)?;
    }
    let is = new.0.metadata().map(|m| m.len()).unwrap_or(0);
    if t.smaller && is >= was {
        return Err(No::Pointless(dil::word(NO_SMALLER).into()));
    }
    let made = job::named_free(&new.0, &dir, &stem, &ending).map_err(|e| cannot(UNWRITTEN, e))?;
    Ok((made, (was, is)))
}

pub fn make(tools: &Tools, files: &[PathBuf], t: &'static Task, progress: &Progress) -> Result<Vec<String>, String> {
    let lots: Vec<&[PathBuf]> = if t.joins() { vec![files] } else { files.chunks(1).collect() };
    let mut out = job::Outcome::default();
    for (i, lot) in lots.iter().enumerate() {
        if progress.stopped() {
            break;
        }
        let part = (i as f64 / lots.len() as f64, (i + 1) as f64 / lots.len() as f64);
        progress.set(part.0);
        match one(tools, lot, t, progress, part) {
            Ok((made, (was, is))) => {
                out.made.push(made.to_string_lossy().into_owned());
                if t.smaller || t.goal.is_some() {
                    out.sizes = (out.sizes.0 + was, out.sizes.1 + is);
                }
            }
            Err(_) if progress.stopped() => break,
            Err(No::Cannot(why)) if t.filees() && engine::ready() => match job::made_of(&engine::program(), lot, How::Task(t), progress) {
                Ok(o) if !o.made.is_empty() => {
                    out.made.extend(o.made);
                    out.sizes = (out.sizes.0 + o.sizes.0, out.sizes.1 + o.sizes.1);
                }
                _ => out.fail(lot, why),
            },
            Err(No::Pointless(why) | No::Cannot(why)) => out.fail(lot, why),
        }
        progress.set(part.1);
    }
    out.told(progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert;
    use crate::filee::tasks::by_id;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("adareva-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn run(files: &[&Path], id: &str) -> Result<Vec<String>, String> {
        let files: Vec<PathBuf> = files.iter().map(|f| f.to_path_buf()).collect();
        let (t, tools) = (by_id(id).unwrap(), convert::tools());
        assert!(can(t, &files, &tools), "{id}");
        make(&tools, &files, t, &Progress::unheard())
    }

    fn magick(args: &[&str]) -> String {
        let mut cmd = Command::new(convert::tools().magick.unwrap());
        cmd.args(args);
        jobs::run(cmd, &Progress::unheard(), Duration::from_secs(60)).unwrap()
    }

    fn points(file: &str) -> Vec<String> {
        magick(&[file, "-depth", "8", "txt:-"]).lines().skip(1).filter_map(|l| Some(l.split('#').nth(1)?[..6].to_string())).collect()
    }

    fn size(file: &str) -> String {
        magick(&[file, "-format", "%wx%h", "info:"])
    }

    #[test]
    fn a_picture_is_turned_and_mirrored_beside_the_old_one() {
        if convert::tools().magick.is_none() {
            return;
        }
        let dir = folder("turn");
        let file = dir.join("a.PNG");
        magick(&["-size", "2x3", "xc:black", "-fill", "#100000", "-draw", "point 0,0", "-fill", "#200000", "-draw", "point 1,0", "-fill", "#300000", "-draw", "point 0,1", "-fill", "#400000", "-draw", "point 1,1", "-fill", "#500000", "-draw", "point 0,2", "-fill", "#600000", "-draw", "point 1,2", &file.to_string_lossy()]);
        let order = |f: &str| points(f).iter().map(|p| p[..1].parse::<u32>().unwrap() - 1).collect::<Vec<_>>();
        let left = run(&[&file], "rotate-left").unwrap().remove(0);
        assert_eq!((order(&left), size(&left)), (vec![1, 3, 5, 0, 2, 4], "3x2".into()));
        assert!(left.ends_with("/a - döndürülmüş.PNG"), "{left}");
        let right = run(&[&file], "rotate-right").unwrap().remove(0);
        assert_eq!(order(&right), [4, 2, 0, 5, 3, 1]);
        assert!(right.ends_with("/a - döndürülmüş (2).PNG"), "{right}");
        assert_eq!(order(&run(&[&file], "flip-horizontal").unwrap()[0]), [1, 0, 3, 2, 5, 4]);
        assert_eq!((size(&run(&[&file], "half-size").unwrap()[0]), size(&run(&[&file], "double-size").unwrap()[0])), ("1x2".into(), "4x6".into()));
        let grey = run(&[&file], "grayscale").unwrap().remove(0);
        assert!(points(&grey).iter().all(|p| p[..2] == p[2..4] && p[2..4] == p[4..]));
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with('.')));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_photo_gets_smaller_until_there_is_nothing_left_to_take() {
        if convert::tools().magick.is_none() {
            return;
        }
        let dir = folder("small");
        for name in ["b.jpg", "b.png"] {
            let file = dir.join(name);
            magick(&["-size", "320x200", "plasma:fractal", "-quality", "97", &file.to_string_lossy()]);
            let made = run(&[&file], "compress-image").unwrap().remove(0);
            let bytes = |f: &str| std::fs::metadata(f).unwrap().len();
            assert!(bytes(&made) * 10 < bytes(&file.to_string_lossy()) * 7, "{name}: {}", bytes(&made));
            assert_eq!(size(&made), "320x200");
            let mut last = made;
            let why = loop {
                match run(&[Path::new(&last)], "compress-image") {
                    Ok(m) => last = m[0].clone(),
                    Err(e) => break e,
                }
            };
            assert_eq!(why, NO_SMALLER);
        }
        let soft = dir.join("c.png");
        magick(&["-size", "256x256", "plasma:fractal", "(", "-size", "256x256", "radial-gradient:white-black", ")", "-alpha", "off", "-compose", "CopyOpacity", "-composite", &soft.to_string_lossy()]);
        let made = run(&[&soft], "compress-image").unwrap().remove(0);
        let steps: u32 = magick(&[&made, "-alpha", "extract", "-unique-colors", "-format", "%w", "info:"]).trim().parse().unwrap();
        assert!(steps > 40, "{steps}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pictures_are_joined_as_they_stand() {
        assert_eq!(joined(&[(200, 100), (100, 50)]), (false, 100));
        assert_eq!(joined(&[(100, 200), (300, 600)]), (true, 200));
        let (_, across) = joined(&vec![(4000, 3000); 200]);
        assert!(across > 100 && across * 3 / 4 * 200 <= LONGEST);
        if convert::tools().magick.is_none() {
            return;
        }
        let dir = folder("join");
        let (a, b) = (dir.join("1.jpg"), dir.join("2.png"));
        magick(&["-size", "80x40", "xc:red", &a.to_string_lossy()]);
        magick(&["-size", "160x80", "xc:none", &b.to_string_lossy()]);
        let made = run(&[&a, &b], "merge-images").unwrap();
        assert_eq!((made.len(), size(&made[0])), (1, "80x80".into()));
        assert!(made[0].ends_with("/1 - birleşik.jpg"), "{}", made[0]);
        assert!(points(&made[0]).last().unwrap().starts_with("FF"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_that_cannot_be_read_says_so() {
        let dir = folder("bad");
        let bad = dir.join("x.jpg");
        std::fs::write(&bad, b"not a picture").unwrap();
        assert!(run(&[&bad], "clean-picture").unwrap_err().starts_with(UNREADABLE));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert!(!can(by_id("rotate-left").unwrap(), &["/a.heic".into()], &convert::tools()));
        assert!(!can(by_id("rotate-left").unwrap(), &["/a.png".into()], &Tools::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
