use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, MOVE_FILE_FLAGS, MoveFileExW, SetFileAttributesW};
use windows::core::HSTRING;

use super::formats::{self, Pack};
use super::run::{self, How};
use super::{Step, engine};
use crate::events::{AppEvent, EventSender};
use crate::tools::News;
use crate::tools::convert::{self, Outcome, cannot, free_folder, until_free};
use crate::{log, net};

const AFTER_START: std::time::Duration = std::time::Duration::from_secs(15);
const NO_ROOM: &str = k!("That folder can't be written to");

struct Beside(PathBuf);

impl Beside {
    fn new(dir: &Path) -> io::Result<Beside> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = dir.join(format!(".adareva-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&path)?;
        let own = Beside(path);
        unsafe {
            let _ = SetFileAttributesW(&HSTRING::from(own.0.as_path()), FILE_ATTRIBUTE_HIDDEN);
        }
        Ok(own)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        for _ in 0..20 {
            match std::fs::remove_dir_all(&self.0) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(std::time::Duration::from_millis(100)),
                _ => return,
            }
        }
        log::debug(&format!("filee: {} is still there", self.0.display()));
    }
}

fn parted(name: &str, ending: Option<&str>) -> (String, String) {
    let whole = ending.and_then(|e| name.strip_suffix(e)).and_then(|n| n.strip_suffix('.'));
    if let (Some(stem), Some(e)) = (whole.filter(|n| !n.is_empty()), ending) {
        return (stem.into(), e.into());
    }
    let path = Path::new(name);
    let of = |p: Option<&std::ffi::OsStr>| p.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    (of(path.file_stem()), of(path.extension()))
}

fn with_pictures(mut made: Vec<PathBuf>) -> Vec<PathBuf> {
    let pictures = |m: &PathBuf| {
        let (stem, dir) = (m.file_stem()?.to_string_lossy(), m.parent()?);
        let second = stem.rsplit_once(" (").filter(|(_, n)| n.ends_with(')')).map(|(s, n)| format!("{s}_files ({n}"));
        [Some(format!("{stem}_files")), second].into_iter().flatten().map(|n| dir.join(n)).find(|p| p.is_dir())
    };
    for folder in made.iter().filter_map(pictures).collect::<Vec<_>>() {
        if !made.contains(&folder) {
            made.push(folder);
        }
    }
    made
}

fn settle(made: &Path, dir: &Path, ending: Option<&str>) -> io::Result<PathBuf> {
    let name = made.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let from = HSTRING::from(made);
    let to = |to: &Path| unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from);
    if made.is_dir() {
        return free_folder(dir, &name, to);
    }
    let (stem, own) = parted(&name, ending);
    until_free(dir, &stem, &own, to).map(|(path, _)| path)
}

fn place(source: &Path, made: &[PathBuf], dir: &Path, ending: Option<&str>) -> io::Result<PathBuf> {
    if let [one] = made {
        return settle(one, dir, ending);
    }
    let name = source.file_stem().unwrap_or_default().to_string_lossy();
    let folder = free_folder(dir, &name, |p| std::fs::create_dir(p))?;
    for m in made {
        settle(m, &folder, ending)?;
    }
    Ok(folder)
}

fn by_folder(files: &[String]) -> Vec<(PathBuf, Vec<String>)> {
    let mut out: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for f in files {
        let dir = Path::new(f).parent().map(Path::to_path_buf).unwrap_or_default();
        match out.iter_mut().find(|(d, _)| *d == dir) {
            Some((_, all)) => all.push(f.clone()),
            None => out.push((dir, vec![f.clone()])),
        }
    }
    out
}

pub fn make(files: &[String], how: How, stop: &AtomicBool, part: &dyn Fn(f32)) -> Outcome {
    let mut out = Outcome::default();
    let lots = match how {
        How::Recipe(_) => vec![(by_folder(files).swap_remove(0).0, files.to_vec())],
        How::To(_) => by_folder(files),
    };
    let ending = match how {
        How::To(f) => Some(f.ending()),
        How::Recipe(_) => Some("pdf"),
    };
    let mut before = 0;
    let failed = |out: &mut Outcome, files: &[String], why: String| {
        if out.failed.is_empty() {
            out.why = why;
        }
        out.failed.extend_from_slice(files);
    };
    for (dir, lot) in &lots {
        let work = match Beside::new(dir) {
            Ok(w) => w,
            Err(e) => {
                failed(&mut out, lot, cannot(NO_ROOM, e));
                continue;
            }
        };
        let done = run::convert(lot, how, &work.0, stop, &|p| part((before as f32 + p * lot.len() as f32) / files.len() as f32));
        before += lot.len();
        let done = match done {
            Ok(d) => d,
            Err(why) if why.is_empty() => {
                out.stopped = true;
                break;
            }
            Err(why) => {
                failed(&mut out, lot, why);
                continue;
            }
        };
        for f in done {
            let made = with_pictures(f.made.iter().map(PathBuf::from).filter(|m| m.exists()).collect());
            if made.is_empty() {
                if let Some(why) = f.why {
                    failed(&mut out, &[f.source], crate::i18n::tr(why).into());
                }
                for p in f.needs.iter().filter_map(|id| formats::pack(id)) {
                    if !out.missing.contains(&p) {
                        out.missing.push(p);
                    }
                }
                continue;
            }
            match place(Path::new(&f.source), &made, dir, ending) {
                Ok(p) => out.made.push(p.to_string_lossy().into_owned()),
                Err(e) => failed(&mut out, &[f.source], cannot(NO_ROOM, e)),
            }
        }
    }
    if out.made.is_empty() && out.failed.is_empty() && !out.stopped {
        failed(&mut out, files, crate::i18n::tr("This file couldn't be converted").into());
    }
    out
}

pub fn start(job: u64, files: Vec<String>, how: How, packs: Vec<&'static Pack>, tx: EventSender) -> Arc<AtomicBool> {
    let stop = convert::begin();
    let flag = stop.clone();
    net::spawn("filee", move || {
        let last = std::cell::Cell::new((Step::Converting, -1.0f32));
        let say = |step: Step, part: f32| {
            if step != last.get().0 || (part - last.get().1).abs() >= 0.01 {
                last.set((step, part));
                tx.send(AppEvent::Tool(News::Progress { job, part, step }));
            }
        };
        let ready = || -> Result<(), String> {
            let new = !engine::ready();
            engine::fetch(&flag, &say)?;
            for p in &packs {
                run::get_pack(p, &flag, &|part| say(Step::Getting(p.name, p.mb), part))?;
            }
            if new || !packs.is_empty() {
                run::ask_usual(tx.clone());
            }
            Ok(())
        };
        let outcome = match ready() {
            Ok(()) => {
                say(Step::Converting, 0.0);
                make(&files, how, &flag, &|p| say(Step::Converting, p))
            }
            Err(why) => Outcome { stopped: why.is_empty(), failed: files.clone(), why, ..Outcome::default() },
        };
        convert::over();
        tx.send(AppEvent::Tool(News::Converted { job, outcome }));
    });
    stop
}

pub fn start_due(tx: EventSender) {
    if !engine::due() && !engine::ready() {
        return;
    }
    net::spawn("filee-get", move || {
        std::thread::sleep(AFTER_START);
        match engine::fetch(&AtomicBool::new(false), &|_, _| {}) {
            Ok(()) => run::ask_usual(tx),
            Err(e) => log::debug(&format!("filee: not fetched at the start: {e}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("np-filee-job-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_keep_both_parts_of_a_double_ending() {
        let p = |n: &str, e| parted(n, e);
        assert_eq!(p("yedek.tar.gz", Some("tar.gz")), ("yedek".into(), "tar.gz".into()));
        assert_eq!(p("a.b.png", Some("png")), ("a.b".into(), "png".into()));
        assert_eq!(p("a.srt", Some("mp4")), ("a".into(), "srt".into()));
        assert_eq!(p("adsız", Some("")), ("adsız".into(), String::new()));
    }

    #[test]
    fn new_files_never_take_the_place_of_others() {
        let dir = folder("place");
        let work = Beside::new(&dir).unwrap();
        std::fs::write(dir.join("a.webp"), b"old").unwrap();
        std::fs::write(work.0.join("a.webp"), b"new").unwrap();
        let made = place(&dir.join("a.png"), &[work.0.join("a.webp")], &dir, Some("webp")).unwrap();
        assert_eq!(made, dir.join("a (2).webp"));
        assert_eq!((std::fs::read(dir.join("a.webp")).unwrap(), std::fs::read(made).unwrap()), (b"old".to_vec(), b"new".to_vec()));
        for n in ["r_1.png", "r_2.png"] {
            std::fs::write(work.0.join(n), b"x").unwrap();
        }
        let many = place(&dir.join("r.pdf"), &[work.0.join("r_1.png"), work.0.join("r_2.png")], &dir, Some("png")).unwrap();
        assert_eq!(many, dir.join("r"));
        assert!(many.join("r_2.png").is_file());
        std::fs::create_dir_all(work.0.join("r").join("inside")).unwrap();
        assert_eq!(place(&dir.join("r.zip"), &[work.0.join("r")], &dir, Some("")).unwrap(), dir.join("r (2)"));
        let hidden = work.0.clone();
        drop(work);
        assert!(!hidden.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_file_keeps_the_pictures_it_links_to() {
        let dir = folder("pictures");
        let work = Beside::new(&dir).unwrap();
        for d in ["a_files", "a_files (2)"] {
            std::fs::create_dir(work.0.join(d)).unwrap();
        }
        for f in ["a.md", "a (2).md", "b.md"] {
            std::fs::write(work.0.join(f), b"x").unwrap();
        }
        let with = |f: &str| with_pictures(vec![work.0.join(f)]).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(with("a.md"), ["a.md", "a_files"]);
        assert_eq!(with("a (2).md"), ["a (2).md", "a_files (2)"]);
        assert_eq!(with("b.md"), ["b.md"]);
        let made = place(&dir.join("a.pdf"), &with_pictures(vec![work.0.join("a.md")]), &dir, Some("md")).unwrap();
        assert_eq!(made, dir.join("a"));
        assert!(made.join("a.md").is_file() && made.join("a_files").is_dir());
        drop(work);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_go_by_the_folder_they_are_in() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let g = by_folder(&s(&[r"D:\x\a.png", r"E:\b.png", r"D:\x\c.png"]));
        assert_eq!(g, [(PathBuf::from(r"D:\x"), s(&[r"D:\x\a.png", r"D:\x\c.png"])), (PathBuf::from(r"E:\"), s(&[r"E:\b.png"]))]);
    }
}
