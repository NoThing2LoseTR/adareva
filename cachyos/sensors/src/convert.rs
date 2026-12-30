use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::edit::No;
use crate::film::plan::Wish;
use crate::filee::job::{self, Folder};
use crate::{dil, film, t, tn, trash};
use crate::jobs::{self, Progress};
use crate::media::{self, PICTURE_ENDINGS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Sound,
    Video,
    Document,
    Pdf,
    Sheet,
    Slides,
}

const KINDS: [(Kind, &str, &[&str]); 7] = [
    (Kind::Picture, tn!("resim"), &PICTURE_ENDINGS),
    (Kind::Video, tn!("video"), &["3gp", "avi", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "webm", "wmv"]),
    (Kind::Sound, tn!("ses dosyası"), &["aac", "amr", "flac", "m4a", "mp3", "ogg", "opus", "wav", "wma"]),
    (Kind::Pdf, tn!("PDF"), &["pdf"]),
    (Kind::Document, tn!("belge"), &["doc", "docm", "docx", "dotx", "odt", "rtf", "txt"]),
    (Kind::Sheet, tn!("tablo"), &["csv", "ods", "xls", "xlsb", "xlsm", "xlsx"]),
    (Kind::Slides, tn!("sunu"), &["odp", "pps", "ppsx", "ppt", "pptm", "pptx"]),
];

impl Kind {
    pub fn many(self) -> &'static str {
        dil::word(KINDS.iter().find(|k| k.0 == self).map_or(tn!("dosya"), |k| k.1))
    }
}

pub fn kind_of(path: &Path) -> Option<Kind> {
    let ending = media::ending(path);
    KINDS.iter().find(|(_, _, endings)| endings.contains(&ending.as_str())).map(|k| k.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Bmp,
    Csv,
    Docx,
    Flac,
    Jpg,
    M4a,
    Mp3,
    Mp4,
    Mp4At(u32),
    Pdf,
    Png,
    Pptx,
    Rtf,
    Tiff,
    Txt,
    Wav,
    Xlsx,
}

const TARGETS: [(To, &str, &str, &str); 20] = [
    (To::Bmp, "bmp", "BMP", "bmp"),
    (To::Csv, "csv", "CSV", "csv"),
    (To::Docx, "docx", "Word", "docx"),
    (To::Flac, "flac", "FLAC", "flac"),
    (To::Jpg, "jpg", "JPG", "jpg"),
    (To::M4a, "m4a", "M4A", "m4a"),
    (To::Mp3, "mp3", "MP3", "mp3"),
    (To::Mp4, "mp4", "MP4", "mp4"),
    (To::Mp4At(2160), "mp4-2160", "MP4 (4K)", "mp4"),
    (To::Mp4At(1440), "mp4-1440", "MP4 (1440p)", "mp4"),
    (To::Mp4At(1080), "mp4-1080", "MP4 (1080p)", "mp4"),
    (To::Mp4At(720), "mp4-720", "MP4 (720p)", "mp4"),
    (To::Pdf, "pdf", tn!("PDF"), "pdf"),
    (To::Png, "png", "PNG", "png"),
    (To::Pptx, "pptx", "PowerPoint", "pptx"),
    (To::Rtf, "rtf", "RTF", "rtf"),
    (To::Tiff, "tiff", "TIFF", "tiff"),
    (To::Txt, "txt", tn!("Metin"), "txt"),
    (To::Wav, "wav", "WAV", "wav"),
    (To::Xlsx, "xlsx", "Excel", "xlsx"),
];

impl To {
    fn row(self) -> &'static (To, &'static str, &'static str, &'static str) {
        TARGETS.iter().find(|t| t.0 == self).unwrap_or(&TARGETS[0])
    }

    pub fn key(self) -> &'static str {
        self.row().1
    }

    pub fn label(self) -> &'static str {
        dil::word(self.row().2)
    }

    pub fn ending(self) -> &'static str {
        self.row().3
    }

    pub fn sizes() -> impl Iterator<Item = To> {
        TARGETS.iter().map(|t| t.0).filter(|t| matches!(t, To::Mp4At(_)))
    }

    pub fn from_key(k: &str) -> Option<To> {
        TARGETS.iter().find(|t| t.1 == k).map(|t| t.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tools {
    pub ffmpeg: bool,
    pub magick: Option<PathBuf>,
    pub soffice: Option<PathBuf>,
    pub pdftoppm: bool,
    pub pdftotext: bool,
}

pub fn tools() -> Tools {
    Tools {
        ffmpeg: jobs::which("ffmpeg").is_some() && jobs::which("ffprobe").is_some(),
        magick: jobs::which("magick").or_else(|| jobs::which("convert")),
        soffice: jobs::which("soffice").or_else(|| jobs::which("libreoffice")),
        pdftoppm: jobs::which("pdftoppm").is_some(),
        pdftotext: jobs::which("pdftotext").is_some(),
    }
}

pub fn offers(kind: Kind, files: &[PathBuf], t: &Tools, side: Option<u32>) -> Vec<To> {
    let pages = [To::Jpg, To::Png].map(|to| (t.pdftoppm, to));
    let possible: Vec<(bool, To)> = match kind {
        Kind::Picture => {
            let any = t.magick.is_some() || t.ffmpeg;
            vec![(any, To::Png), (any, To::Jpg), (t.magick.is_some(), To::Pdf), (any, To::Tiff), (any, To::Bmp)]
        }
        Kind::Sound => [To::Mp3, To::M4a, To::Wav, To::Flac].map(|to| (t.ffmpeg, to)).to_vec(),
        Kind::Video => {
            let own = side.unwrap_or(1080 + 1);
            let sizes = To::sizes().filter(|to| matches!(to, To::Mp4At(s) if *s < own));
            [To::Mp4].into_iter().chain(sizes).chain([To::Mp3, To::Wav]).map(|to| (t.ffmpeg, to)).collect()
        }
        Kind::Pdf => [(t.soffice.is_some(), To::Docx), (t.pdftotext, To::Txt)].into_iter().chain(pages).collect(),
        Kind::Document | Kind::Sheet | Kind::Slides if t.soffice.is_none() => Vec::new(),
        Kind::Document => [To::Pdf, To::Docx, To::Txt, To::Rtf].map(|to| (true, to)).into_iter().chain(pages).collect(),
        Kind::Sheet => [To::Pdf, To::Xlsx, To::Csv].map(|to| (true, to)).to_vec(),
        Kind::Slides => [To::Pdf, To::Pptx].map(|to| (true, to)).into_iter().chain(pages).collect(),
    };
    let has_already = |to: To| files.iter().all(|f| is_already(f, to));
    possible.into_iter().filter(|(can, to)| *can && !has_already(*to)).map(|(_, to)| to).collect()
}

fn is_already(file: &Path, to: To) -> bool {
    let ending = match media::ending(file).as_str() {
        "jpeg" | "jfif" => "jpg".to_string(),
        "tif" => "tiff".to_string(),
        e => e.to_string(),
    };
    ending == to.key()
}

pub fn missing(kind: Kind, t: &Tools) -> Option<&'static str> {
    match kind {
        Kind::Picture if t.magick.is_none() && !t.ffmpeg => Some(t!("Resimler için ImageMagick gerekli: sudo pacman -S imagemagick")),
        Kind::Picture if t.magick.is_none() => Some(t!("Resimden PDF için ImageMagick gerekli: sudo pacman -S imagemagick")),
        Kind::Sound | Kind::Video if !t.ffmpeg => Some(t!("Ses ve video için ffmpeg gerekli: sudo pacman -S ffmpeg")),
        Kind::Document | Kind::Sheet | Kind::Slides if t.soffice.is_none() => Some(t!("Belgeler için LibreOffice gerekli: sudo pacman -S libreoffice-fresh")),
        Kind::Pdf if t.soffice.is_none() => Some(t!("PDF'ten Word için LibreOffice gerekli: sudo pacman -S libreoffice-fresh")),
        _ => None,
    }
}

fn out_dir(first: &Path) -> PathBuf {
    writable_dir(&first.parent().map(Path::to_path_buf).unwrap_or_else(media::home))
}

pub fn writable_dir(dir: &Path) -> PathBuf {
    let probe = dir.join(format!(".adareva-yazilabilir-{}", std::process::id()));
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return dir.to_path_buf();
    }
    downloads()
}

pub fn downloads() -> PathBuf {
    let home = media::home();
    let named = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).ok().and_then(|t| {
        t.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=").map(|v| v.trim_matches('"').replace("$HOME", &home.to_string_lossy())))
    });
    let dir = named.map(PathBuf::from).unwrap_or_else(|| home.join("Downloads"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "dosya".into())
}

fn ffmpeg_args(to: To) -> Vec<&'static str> {
    let mut a: Vec<&str> = Vec::new();
    match to {
        To::Mp3 => a.extend(["-vn", "-map", "0:a:0", "-c:a", "libmp3lame", "-q:a", "2"]),
        To::M4a => a.extend(["-vn", "-map", "0:a:0", "-c:a", "aac", "-b:a", "192k"]),
        To::Wav => a.extend(["-vn", "-map", "0:a:0", "-c:a", "pcm_s16le"]),
        To::Flac => a.extend(["-vn", "-map", "0:a:0", "-c:a", "flac"]),
        To::Jpg => a.extend(["-frames:v", "1", "-q:v", "2"]),
        _ => a.extend(["-frames:v", "1"]),
    }
    a
}

fn office_filter(to: To) -> &'static str {
    match to {
        To::Docx => "docx:MS Word 2007 XML",
        To::Txt => "txt:Text (encoded):UTF8",
        To::Rtf => "rtf:Rich Text Format",
        To::Xlsx => "xlsx:Calc MS Excel 2007 XML",
        To::Csv => "csv:Text - txt - csv (StarCalc):44,34,UTF8,1,,0,false,true,false,false,false,-1",
        To::Pptx => "pptx:Impress MS PowerPoint 2007 XML",
        _ => "pdf",
    }
}

fn scratch() -> Result<Folder, String> {
    Folder::scratch().map_err(|e| e.to_string())
}

fn bring(from: &Folder, to_dir: &Path, stem: &str) -> Result<Vec<String>, String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(&from.0).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    found.sort();
    let many = found.len() > 1;
    let mut made = Vec::new();
    for (i, f) in found.iter().enumerate() {
        let ending = media::ending(f);
        let name = if many { format!("{stem}-{}", i + 1) } else { stem.to_string() };
        let dest = jobs::free_name(to_dir, &name, &ending);
        if std::fs::rename(f, &dest).is_err() {
            std::fs::copy(f, &dest).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(f);
        }
        made.push(dest.to_string_lossy().into_owned());
    }
    if made.is_empty() { Err(t!("Dönüştürme sonucunda dosya oluşturulamadı").into()) } else { Ok(made) }
}

fn office(t: &Tools, src: &Path, to: To, pdf_in: bool, progress: &Progress) -> Result<Folder, String> {
    let exe = t.soffice.clone().ok_or(t!("LibreOffice kurulu değil"))?;
    let dir = scratch()?;
    let profile = job::scratch_dir().join("libreoffice");
    let mut cmd = Command::new(exe);
    cmd.arg(format!("-env:UserInstallation=file://{}", trash::encode(&profile))).args(["--headless", "--norestore", "--nologo", "--nolockcheck"]);
    if pdf_in {
        cmd.arg("--infilter=writer_pdf_import");
    }
    cmd.args(["--convert-to", office_filter(to), "--outdir"]).arg(&dir.0).arg(src);
    jobs::run(cmd, progress, Duration::from_secs(600))?;
    Ok(dir)
}

fn pdf_pages(src: &Path, to: To, progress: &Progress) -> Result<Folder, String> {
    let dir = scratch()?;
    let mut cmd = Command::new("pdftoppm");
    cmd.args(["-r", "150"]);
    if to == To::Jpg {
        cmd.args(["-jpeg", "-jpegopt", "quality=92"]);
    } else {
        cmd.arg("-png");
    }
    cmd.arg(src).arg(dir.0.join("sayfa"));
    jobs::run(cmd, progress, Duration::from_secs(600))?;
    Ok(dir)
}

fn one(t: &Tools, kind: Kind, src: &Path, to: To, progress: &Progress, part: (f64, f64)) -> Result<Vec<String>, String> {
    let dir = out_dir(src);
    let name = stem(src);
    let path = |s: &Path| s.to_string_lossy().into_owned();
    match kind {
        Kind::Video if matches!(to, To::Mp4 | To::Mp4At(_)) => {
            let own = film::own(src)?;
            let side = if let To::Mp4At(s) = to { Some(s).filter(|s| *s < own.w.min(own.h)) } else { None };
            let wish = Wish { side, common: true, ..Wish::default() };
            match film::make(src, &wish, progress, part) {
                Ok((made, _)) => Ok(vec![path(&made)]),
                Err(No::Pointless(why) | No::Cannot(why)) => Err(why),
            }
        }
        Kind::Sound | Kind::Video => {
            let seconds = media::facts(src).ok().and_then(|f| f.seconds).or_else(|| sound_seconds(src));
            let dest = jobs::free_name(&dir, &name, to.ending());
            let tmp = dir.join(format!(".{}.adareva.{}", name, to.ending()));
            let (s, d) = (path(src), path(&tmp));
            let mut args: Vec<&str> = vec!["-i", &s];
            args.extend(ffmpeg_args(to));
            args.push(&d);
            match jobs::ffmpeg(&args, seconds, progress, part) {
                Ok(()) => {
                    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
                    Ok(vec![path(&dest)])
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    Err(e)
                }
            }
        }
        Kind::Picture => {
            let dest = jobs::free_name(&dir, &name, to.ending());
            if let Some(magick) = &t.magick {
                let mut cmd = Command::new(magick);
                cmd.arg(format!("{}[0]", src.display())).arg("-auto-orient");
                if to == To::Jpg {
                    cmd.args(["-background", "white", "-alpha", "remove", "-alpha", "off", "-quality", "92"]);
                }
                cmd.arg(&dest);
                jobs::run(cmd, progress, Duration::from_secs(300))?;
            } else {
                let (s, d) = (path(src), path(&dest));
                let mut args: Vec<&str> = vec!["-i", &s];
                args.extend(ffmpeg_args(to));
                args.push(&d);
                jobs::ffmpeg(&args, None, progress, part)?;
            }
            Ok(vec![path(&dest)])
        }
        Kind::Pdf => match to {
            To::Txt => {
                let dest = jobs::free_name(&dir, &name, "txt");
                let mut cmd = Command::new("pdftotext");
                cmd.arg("-layout").arg(src).arg(&dest);
                jobs::run(cmd, progress, Duration::from_secs(300))?;
                Ok(vec![path(&dest)])
            }
            To::Jpg | To::Png => bring(&pdf_pages(src, to, progress)?, &dir, &name),
            _ => bring(&office(t, src, to, true, progress)?, &dir, &name),
        },
        Kind::Document | Kind::Sheet | Kind::Slides => match to {
            To::Jpg | To::Png => {
                let pdf_dir = office(t, src, To::Pdf, false, progress)?;
                let pdf = std::fs::read_dir(&pdf_dir.0).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).find(|p| media::ending(p) == "pdf").ok_or(t!("PDF yapılamadı"))?;
                bring(&pdf_pages(&pdf, to, progress)?, &dir, &name)
            }
            _ => bring(&office(t, src, to, false, progress)?, &dir, &name),
        },
    }
}

fn sound_seconds(src: &Path) -> Option<f64> {
    let exe = jobs::which("ffprobe")?;
    let mut cmd = Command::new(exe);
    cmd.args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(src);
    jobs::run(cmd, &Progress::quiet(), Duration::from_secs(20)).ok()?.trim().parse().ok()
}

pub fn convert(files: &[PathBuf], to: To, progress: &Progress) -> Result<Vec<String>, String> {
    let t = tools();
    let kind = files.first().and_then(|f| kind_of(f)).ok_or(t!("Bu dosyalar dönüştürülemiyor."))?;
    let files: Vec<PathBuf> = files.iter().filter(|f| kind_of(f) == Some(kind)).cloned().collect();
    let side = if kind == Kind::Video { film::side(&files) } else { None };
    if !offers(kind, &files, &t, side).contains(&to) {
        return Err(missing(kind, &t).unwrap_or(t!("Bu dönüştürme yapılamıyor.")).to_string());
    }
    if kind == Kind::Picture && to == To::Pdf {
        let magick = t.magick.clone().ok_or(t!("ImageMagick kurulu değil"))?;
        let dir = out_dir(&files[0]);
        let name = if files.len() == 1 { stem(&files[0]) } else { format!("{} {}", files.len(), Kind::Picture.many()) };
        let dest = jobs::free_name(&dir, &name, "pdf");
        let mut cmd = Command::new(magick);
        cmd.args(&files).arg("-auto-orient").arg(&dest);
        jobs::run(cmd, progress, Duration::from_secs(600))?;
        return Ok(vec![dest.to_string_lossy().into_owned()]);
    }
    let mut made = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let n = files.len() as f64;
    for (i, f) in files.iter().enumerate() {
        if progress.stopped() {
            break;
        }
        let part = (i as f64 / n, (i + 1) as f64 / n);
        progress.set(part.0);
        match one(&t, kind, f, to, progress, part) {
            Ok(m) => made.extend(m),
            Err(e) => failed.push(format!("{}: {e}", f.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())),
        }
    }
    match (made.is_empty(), failed.as_slice()) {
        (_, []) => Ok(made),
        (true, [one]) => Err(t!("Dönüştürülmedi: {}", one)),
        (true, [first, rest @ ..]) => Err(t!("Dönüştürülmedi: {}", t!("{} ve {} tane daha", first, rest.len()))),
        (false, [one]) => {
            progress.note(&t!("Dönüştürülmedi: {}", one));
            Ok(made)
        }
        (false, [first, rest @ ..]) => {
            progress.note(&t!("Dönüştürülmedi: {}", t!("{} ve {} tane daha", first, rest.len())));
            Ok(made)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn a_file_is_known_by_its_ending() {
        let kinds = ["/a/film.MKV", "/a/notlar.txt", "/a/b.PNG", "/a/x.zip", "/a/adsiz"].map(|f| kind_of(&p(f)));
        assert_eq!(kinds, [Some(Kind::Video), Some(Kind::Document), Some(Kind::Picture), None, None]);
        assert_eq!((Kind::Picture.many(), Kind::Slides.many()), ("resim", "sunu"));
    }

    #[test]
    fn what_is_offered_depends_on_the_programs_here() {
        let all = Tools { ffmpeg: true, magick: Some(p("/usr/bin/magick")), soffice: Some(p("/usr/bin/soffice")), pdftoppm: true, pdftotext: true };
        assert_eq!(offers(Kind::Picture, &[p("a.png")], &all, None), vec![To::Jpg, To::Pdf, To::Tiff, To::Bmp]);
        assert_eq!(offers(Kind::Picture, &[p("a.jpeg")], &all, None), vec![To::Png, To::Pdf, To::Tiff, To::Bmp]);
        let film = |side| offers(Kind::Video, &[p("a.mp4")], &all, side);
        assert_eq!(film(None), [To::Mp4At(1080), To::Mp4At(720), To::Mp3, To::Wav]);
        assert_eq!(film(Some(2160))[..3], [To::Mp4At(1440), To::Mp4At(1080), To::Mp4At(720)]);
        assert_eq!((film(Some(720)), film(Some(4320))[0]), (vec![To::Mp3, To::Wav], To::Mp4At(2160)));
        assert_eq!(offers(Kind::Pdf, &[p("a.pdf")], &all, None), vec![To::Docx, To::Txt, To::Jpg, To::Png]);
        let bare = Tools { ffmpeg: true, ..Tools::default() };
        assert_eq!(offers(Kind::Document, &[p("a.docx")], &bare, None), vec![]);
        assert_eq!(missing(Kind::Document, &bare), Some("Belgeler için LibreOffice gerekli: sudo pacman -S libreoffice-fresh"));
        assert_eq!(offers(Kind::Picture, &[p("a.webp")], &bare, None), vec![To::Png, To::Jpg, To::Tiff, To::Bmp]);
        assert_eq!(offers(Kind::Pdf, &[p("a.pdf")], &bare, None), vec![]);
    }

    #[test]
    fn formats_have_names_both_ways() {
        for (to, key, ..) in TARGETS {
            assert_eq!((to.key(), To::from_key(key)), (key, Some(to)));
        }
        assert_eq!(To::from_key("mp4-720"), Some(To::Mp4At(720)));
        assert_eq!(To::from_key("exe"), None);
    }

    #[test]
    fn what_is_made_on_the_way_is_in_a_folder_of_the_users_own() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("adareva-ofis-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (soffice, said) = (d.join("soffice"), d.join("dedi"));
        let script = format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nwhile [ \"$1\" != --outdir ]; do shift; done\necho pdf > \"$2/a.pdf\"\n", said.display());
        std::fs::write(&soffice, script).unwrap();
        std::fs::set_permissions(&soffice, std::fs::Permissions::from_mode(0o755)).unwrap();
        let t = Tools { soffice: Some(soffice), ..Tools::default() };
        let own = job::scratch_dir();
        let made = office(&t, &d.join("a.odt"), To::Pdf, false, &Progress::quiet()).unwrap();
        let said = std::fs::read_to_string(said).unwrap();
        assert!(said.contains(&format!("-env:UserInstallation=file://{}/libreoffice\n", trash::encode(&own))), "{said}");
        assert!(made.0.starts_with(&own) && made.0.metadata().unwrap().permissions().mode() & 0o077 == 0, "{:?}", made.0);
        let folder = made.0.clone();
        assert_eq!(bring(&made, &d, "a").unwrap(), [d.join("a.pdf").to_string_lossy()]);
        drop(made);
        assert!(!folder.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_sound_file_is_really_converted() {
        if jobs::which("ffmpeg").is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("adareva-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("ses.wav");
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-y"]).arg(&src);
        jobs::run(cmd, &Progress::quiet(), Duration::from_secs(30)).unwrap();
        let made = convert(&[src.clone()], To::Flac, &Progress::quiet()).unwrap();
        assert_eq!(made, vec![dir.join("ses.flac").to_string_lossy().into_owned()]);
        let again = convert(&[src], To::Flac, &Progress::quiet()).unwrap();
        assert_eq!(again, vec![dir.join("ses (2).flac").to_string_lossy().into_owned()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
