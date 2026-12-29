use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use super::formats::{Get, Pack};
use super::run::{self, How};
use super::tasks::Task;
use super::{engine, formats};
use crate::dil;
use crate::tn;
use crate::t;
use crate::convert::writable_dir;
use crate::edit::NO_SMALLER;
use crate::jobs::Progress;
use crate::media;
use crate::names;
use crate::offers::size_text;

const AFTER_START: Duration = Duration::from_secs(20);
const FAILED: &str = tn!("Bu dosya dönüştürülemedi");
const NO_ROOM: &str = tn!("Klasöre yazılamadı");

struct Folder(PathBuf);

impl Folder {
    fn beside(dir: &Path) -> io::Result<Folder> {
        Folder::new(dir, ".adareva-")
    }

    fn scratch() -> io::Result<Folder> {
        let dir = scratch_dir();
        std::fs::create_dir_all(&dir)?;
        Folder::new(&dir, "is-")
    }

    fn new(dir: &Path, start: &str) -> io::Result<Folder> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = dir.join(format!("{start}{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&path)?;
        Ok(Folder(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        for _ in 0..20 {
            match std::fs::remove_dir_all(&self.0) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
                _ => return,
            }
        }
        crate::log(&format!("filee: {} is still there", self.0.display()));
    }
}

fn scratch_dir() -> PathBuf {
    media::cache_dir().join("donusturme")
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

static NAMING: Mutex<()> = Mutex::new(());

fn settle(made: &Path, dir: &Path, ending: Option<&str>, called: Option<&str>) -> io::Result<PathBuf> {
    let name = made.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (stem, own) = if made.is_dir() { (name, String::new()) } else { parted(&name, ending) };
    named_free(made, dir, called.unwrap_or(&stem), &own)
}

pub fn named_free(made: &Path, dir: &Path, stem: &str, ending: &str) -> io::Result<PathBuf> {
    let _one = NAMING.lock().unwrap_or_else(|e| e.into_inner());
    let to = free(dir, stem, ending);
    std::fs::rename(made, &to)?;
    Ok(to)
}

fn free(dir: &Path, stem: &str, ending: &str) -> PathBuf {
    let name = |stem: &str| if ending.is_empty() { stem.to_string() } else { format!("{stem}.{ending}") };
    let taken = |p: &PathBuf| std::fs::symlink_metadata(p).is_ok();
    let first = dir.join(name(stem));
    if !taken(&first) {
        return first;
    }
    (2..).map(|n| dir.join(name(&format!("{stem} ({n})")))).find(|p| !taken(p)).unwrap_or(first)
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

fn place(source: &Path, made: &[PathBuf], dir: &Path, ending: Option<&str>, task: Option<&Task>) -> io::Result<PathBuf> {
    let own = source.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let called = task.map(|t| names::stem(t, &own));
    if let [one] = made {
        return settle(one, dir, ending, called.as_deref());
    }
    let name = called.unwrap_or(own);
    let folder = {
        let _one = NAMING.lock().unwrap_or_else(|e| e.into_inner());
        let folder = free(dir, &name, "");
        std::fs::create_dir(&folder)?;
        folder
    };
    for m in made {
        settle(m, &folder, ending, None)?;
    }
    Ok(folder)
}

fn by_folder(files: &[PathBuf]) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let mut out: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for f in files {
        let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
        match out.iter_mut().find(|(d, _)| *d == dir) {
            Some((_, all)) => all.push(f.clone()),
            None => out.push((dir, vec![f.clone()])),
        }
    }
    out
}

fn named(files: &[PathBuf]) -> String {
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match files {
        [] => String::new(),
        [one] => name(one),
        [first, rest @ ..] => t!("{} ve {} tane daha", name(first), rest.len()),
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub made: Vec<String>,
    pub failed: Vec<PathBuf>,
    pub why: String,
    pub sizes: (u64, u64),
}

impl Outcome {
    pub fn fail(&mut self, files: &[PathBuf], why: String) {
        if self.failed.is_empty() {
            self.why = why;
        }
        self.failed.extend_from_slice(files);
    }

    pub fn told(self, progress: &Progress) -> Result<Vec<String>, String> {
        match (self.made.is_empty(), self.failed.as_slice()) {
            (true, []) => Err(dil::word(FAILED).into()),
            (true, [_]) => Err(self.why),
            (true, many) => Err(format!("{}: {}", self.why, named(many))),
            (false, failed) => {
                if !failed.is_empty() {
                    progress.note(&t!("Dönüştürülmedi: {}", named(failed)));
                } else if self.sizes.0 > 0 {
                    progress.sizes(&t!("Önce {}, şimdi {}", size_text(self.sizes.0), size_text(self.sizes.1)));
                }
                Ok(self.made)
            }
        }
    }
}

pub fn make(program: &Path, files: &[PathBuf], how: How, progress: &Progress) -> Result<Vec<String>, String> {
    made_of(program, files, how, progress)?.told(progress)
}

pub fn made_of(program: &Path, files: &[PathBuf], how: How, progress: &Progress) -> Result<Outcome, String> {
    let (ending, task, all) = match how {
        How::To(f) => (Some(f.ending()), None, false),
        How::Recipe(_) => (Some("pdf"), None, true),
        How::Task(t) => (t.ending, Some(t), t.joins()),
    };
    let lots = if all { vec![(by_folder(files).swap_remove(0).0, files.to_vec())] } else { by_folder(files) };
    let scratch = Folder::scratch().map_err(|e| format!("{}: {e}", dil::word(NO_ROOM)))?;
    let mut out = Outcome::default();
    let mut before = 0;
    for (dir, lot) in &lots {
        let dir = &writable_dir(dir);
        let work = match Folder::beside(dir) {
            Ok(w) => w,
            Err(e) => {
                out.fail(lot, format!("{}: {e}", dil::word(NO_ROOM)));
                continue;
            }
        };
        let done = run::convert(program, lot, how, &work.0, &scratch.0, progress, &|p| progress.set((before as f64 + p * lot.len() as f64) / files.len() as f64));
        before += lot.len();
        let done = match done {
            Ok(d) => d,
            Err(e) if progress.stopped() => return Err(e),
            Err(e) => {
                out.fail(lot, e);
                continue;
            }
        };
        for f in done {
            let new = with_pictures(f.made.into_iter().filter(|m| m.exists()).collect());
            if new.is_empty() {
                if let Some(because) = f.why {
                    out.fail(&[f.source], because.to_string());
                }
                f.needs.iter().for_each(|id| progress.miss(id));
                continue;
            }
            if task.is_some_and(|t| t.smaller) {
                let size = |p: &Path| p.metadata().map(|m| m.len()).unwrap_or(0);
                let (was, is) = (size(&f.source), new.iter().map(|m| size(m)).sum::<u64>());
                if is >= was {
                    out.fail(&[f.source], dil::word(NO_SMALLER).into());
                    continue;
                }
                out.sizes = (out.sizes.0 + was, out.sizes.1 + is);
            }
            match place(&f.source, &new, dir, ending, task) {
                Ok(p) => out.made.push(p.to_string_lossy().into_owned()),
                Err(e) => out.fail(&[f.source], format!("{}: {e}", dil::word(NO_ROOM))),
            }
        }
    }
    Ok(out)
}

pub fn prepare(packs: &[&'static Pack], progress: &Progress) -> Result<(), String> {
    let new = !engine::ready();
    engine::fetch(progress)?;
    for p in packs {
        match p.get {
            Get::Filee(mb) => run::get_pack(p, mb, progress)?,
            Get::Pacman(_) if formats::here().split('+').any(|h| h == p.id) => {}
            Get::Pacman(name) => {
                progress.miss(p.id);
                return Err(t!("Bunun için {} gerekiyor: sudo pacman -S {}", p.name, name));
            }
        }
    }
    if new || !packs.is_empty() {
        run::ask_usual();
    }
    Ok(())
}

pub fn start() {
    let _ = std::fs::remove_dir_all(scratch_dir());
    if !engine::due() && !engine::ready() {
        return;
    }
    let _ = std::thread::Builder::new().name("filee-get".into()).spawn(|| {
        std::thread::sleep(AFTER_START);
        match engine::fetch(&Progress::unheard()) {
            Ok(()) => run::ask_usual(),
            Err(e) => crate::log(&format!("filee: not fetched at the start: {e}")),
        }
    });
}

pub fn install() -> Result<String, String> {
    let new = !engine::ready();
    let got = engine::fetch(&Progress::quiet());
    if new {
        eprintln!();
    }
    got?;
    let version = run::version().map_err(|e| t!("Dönüştürücü bu bilgisayarda çalışmadı: {}", e))?;
    let dir = std::env::temp_dir().join(format!("adareva-donusturucu-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let source = dir.join("deneme.png");
    let webp = formats::by_id("webp").ok_or(dil::word(FAILED))?;
    let done = std::fs::write(&source, DOT).map_err(|e| e.to_string()).and_then(|_| make(&engine::program(), &[source], How::To(webp), &Progress::unheard()));
    let good = done.and_then(|made| std::fs::read(&made[0]).map_err(|e| e.to_string())).map(|b| b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"));
    let _ = std::fs::remove_dir_all(&dir);
    match good {
        Ok(true) => Ok(version),
        Ok(false) => Err(t!("Dönüştürücü denemede başka bir dosya yaptı").into()),
        Err(e) => Err(t!("Dönüştürücü denemeyi yapamadı: {}", e)),
    }
}

const DOT: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE,
    0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xF7, 0x03, 0x41, 0x43, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("adareva-is-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn stand_in(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = format!(
            r#"#!/bin/sh
shift
files=""
while [ $# -gt 0 ]; do
  case "$1" in
    --to|--preset) to=$2; shift 2;;
    --output) out=$2; shift 2;;
    --json) shift;;
    *) printf '%s\n' "$1" >> "$TMPDIR/liste"; shift;;
  esac
done
sep=""
printf '{{"files":['
while IFS= read -r f; do
  n=$(basename "$f"); n=${{n%.*}}
  echo "{{\"event\":\"progress\",\"source\":\"$f\",\"fraction\":0.5}}" >&2
  {body}
  sep=","
done < "$TMPDIR/liste"
echo ']}}'
"#
        );
        let program = dir.join("filee-cli");
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    fn to(id: &str) -> How {
        How::To(formats::by_id(id).unwrap())
    }

    fn left(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    const ONE: &str = r#"echo yeni > "$out/$n.$to"; printf '%s{"source":"%s","state":"done","outputs":["%s"]}' "$sep" "$f" "$out/$n.$to""#;

    #[test]
    fn new_files_stand_beside_the_old_ones_and_take_no_ones_place() {
        let (d, bin) = (folder("yan"), folder("yan-bin"));
        for n in ["Kaş sahili.png", "b.png", "b.webp"] {
            std::fs::write(d.join(n), b"eski").unwrap();
        }
        let program = stand_in(&bin, ONE);
        let made = make(&program, &[d.join("Kaş sahili.png"), d.join("b.png")], to("webp"), &Progress::unheard()).unwrap();
        assert_eq!(made, [d.join("Kaş sahili.webp").to_string_lossy(), d.join("b (2).webp").to_string_lossy()]);
        assert_eq!(std::fs::read(d.join("b.webp")).unwrap(), b"eski");
        assert_eq!(left(&d), ["Kaş sahili.png", "Kaş sahili.webp", "b (2).webp", "b.png", "b.webp"], "nothing unfinished is left");
        for x in [d, bin] {
            let _ = std::fs::remove_dir_all(x);
        }
    }

    #[test]
    fn several_pages_and_the_pictures_of_a_text_get_a_folder() {
        let (d, bin) = (folder("sayfa"), folder("sayfa-bin"));
        for n in ["rapor.pdf", "kitap.epub"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let pages = r#"echo 1 > "$out/$n-1.$to"; echo 2 > "$out/$n-2.$to"; printf '%s{"source":"%s","state":"done","outputs":["%s","%s"]}' "$sep" "$f" "$out/$n-1.$to" "$out/$n-2.$to""#;
        let made = make(&stand_in(&bin, pages), &[d.join("rapor.pdf")], to("png"), &Progress::unheard()).unwrap();
        assert_eq!(made, [d.join("rapor").to_string_lossy()]);
        assert_eq!(left(&d.join("rapor")), ["rapor-1.png", "rapor-2.png"]);
        let text = r#"mkdir "$out/${n}_files"; echo r > "$out/${n}_files/img0001.jpg"; echo m > "$out/$n.$to"; printf '%s{"source":"%s","state":"done","outputs":["%s"]}' "$sep" "$f" "$out/$n.$to""#;
        let made = make(&stand_in(&bin, text), &[d.join("kitap.epub")], to("md"), &Progress::unheard()).unwrap();
        assert_eq!(made, [d.join("kitap").to_string_lossy()]);
        assert_eq!(left(&d.join("kitap")), ["kitap.md", "kitap_files"]);
        for x in [d, bin] {
            let _ = std::fs::remove_dir_all(x);
        }
    }

    #[test]
    fn what_did_not_work_is_said() {
        let (d, bin) = (folder("hata"), folder("hata-bin"));
        for n in ["a.png", "b.png"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let none = r#"printf '%s{"source":"%s","state":"failed","outputs":[],"error":"x","errorKey":"error.empty_file"}' "$sep" "$f""#;
        let program = stand_in(&bin, none);
        assert_eq!(make(&program, &[d.join("a.png")], to("webp"), &Progress::unheard()), Err("Bu dosya boş".into()));
        assert_eq!(make(&program, &[d.join("a.png"), d.join("b.png")], to("webp"), &Progress::unheard()), Err("Bu dosya boş: a.png ve 1 tane daha".into()));
        std::fs::write(&program, "#!/bin/sh\necho Unhandled exception >&2\nexit 134\n").unwrap();
        assert_eq!(make(&program, &[d.join("a.png")], to("webp"), &Progress::unheard()), Err(FAILED.into()));
        assert_eq!(left(&d), ["a.png", "b.png"]);
        for x in [d, bin] {
            let _ = std::fs::remove_dir_all(x);
        }
    }

    #[test]
    fn names_keep_both_parts_of_a_double_ending() {
        assert_eq!(parted("yedek.tar.gz", Some("tar.gz")), ("yedek".into(), "tar.gz".into()));
        assert_eq!(parted("a.b.png", Some("png")), ("a.b".into(), "png".into()));
        assert_eq!(parted("a.srt", Some("mp4")), ("a".into(), "srt".into()));
        assert_eq!(parted("adsız", Some("")), ("adsız".into(), String::new()));
    }

    #[test]
    fn an_unpacked_archive_stays_a_folder() {
        let d = folder("arsiv");
        let work = Folder::beside(&d).unwrap();
        std::fs::create_dir_all(work.0.join("yedek.v2/içi")).unwrap();
        std::fs::create_dir(d.join("yedek.v2")).unwrap();
        assert_eq!(place(&d.join("yedek.v2.zip"), &[work.0.join("yedek.v2")], &d, Some(""), None).unwrap(), d.join("yedek.v2 (2)"));
        assert!(d.join("yedek.v2 (2)/içi").is_dir());
        drop(work);
        assert_eq!(left(&d), ["yedek.v2", "yedek.v2 (2)"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
