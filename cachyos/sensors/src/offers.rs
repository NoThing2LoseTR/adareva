use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use crate::t;

use crate::convert::{self, Kind, To, Tools};
use crate::filee::formats::{self, Family, Format};
use crate::filee::packs::{self, Get, Pack};
use crate::filee::run::{self, Answer, How};
use crate::filee::table::ALL;
use crate::filee::tasks::{self, Task};
use crate::filee::{engine, job};
use crate::jobs::Progress;
use crate::{edit, film, names};

const MERGE: &str = "merge-pdf";
const FILEE: &str = "filee:";
const OWN: &str = "kendi:";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Own(To),
    Do(&'static Task),
    Filee(How),
}

impl What {
    fn key(self) -> String {
        match self {
            What::Own(to) => to.key().into(),
            What::Filee(How::To(f)) => format!("{FILEE}{}", f.id),
            What::Filee(How::Recipe(r)) => format!("{FILEE}{r}"),
            What::Filee(How::Task(t)) => format!("{FILEE}{}", t.id),
            What::Do(t) => format!("{OWN}{}", t.id),
        }
    }

    pub fn from_key(key: &str) -> Option<What> {
        if let Some(id) = key.strip_prefix(OWN) {
            return tasks::by_id(id).map(What::Do);
        }
        match key.strip_prefix(FILEE) {
            None => To::from_key(key).map(What::Own),
            Some(MERGE) => Some(What::Filee(How::Recipe(MERGE))),
            Some(id) => {
                let task = tasks::by_id(id).filter(|t| t.filees()).map(|t| What::Filee(How::Task(t)));
                task.or_else(|| formats::by_id(id).filter(|f| f.made).map(|f| What::Filee(How::To(f))))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub what: What,
    pub label: &'static str,
    pub ending: Option<&'static str>,
    pub family: Family,
    pub wanted: bool,
    pub packs: Vec<&'static Pack>,
    pub task: Option<&'static Task>,
}

#[derive(Debug, Default)]
pub struct Lot {
    pub files: Vec<PathBuf>,
    pub formats: Vec<&'static Format>,
    pub offers: Vec<Offer>,
}

fn formats_of(files: &[PathBuf]) -> Vec<&'static Format> {
    let mut out: Vec<&'static Format> = Vec::new();
    for f in files.iter().filter_map(|f| formats::of_thing(f)) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

impl Lot {
    pub fn of(files: &[PathBuf], tools: &Tools) -> Option<Lot> {
        let mut files: Vec<PathBuf> = files.iter().filter(|f| formats::of_thing(f).is_some()).cloned().collect();
        let first = formats::of_thing(files.first()?)?;
        let film = tools.ffmpeg && convert::kind_of(files.first()?) == Some(Kind::Video);
        let side = if film { film::side(&files) } else { None };
        for _ in 0..2 {
            let formats = formats_of(&files);
            let offers = offers(&files, &formats, tools, side, &run::known, &|p| p.is_here());
            if !offers.is_empty() {
                return Some(Lot { files, formats, offers });
            }
            files.retain(|f| formats::of_thing(f) == Some(first));
        }
        None
    }
}

pub fn format_of(to: To) -> Option<&'static Format> {
    (!matches!(to, To::Mp4At(_))).then(|| formats::by_id(to.ending())).flatten()
}

fn offer(what: What, f: &'static Format, wanted: bool, packs: Vec<&'static Pack>) -> Offer {
    let (label, ending) = f.label();
    Offer { what, label, ending, family: f.group.family(), wanted, packs, task: None }
}

fn with_filee(more: Vec<&'static Pack>, here: &dyn Fn(&Pack) -> bool) -> Vec<&'static Pack> {
    packs::by_id(packs::FILEE).filter(|p| !here(p)).into_iter().chain(more).collect()
}

fn offers(files: &[PathBuf], formats: &[&'static Format], tools: &Tools, side: Option<u32>, known: &dyn Fn(&Format) -> Option<Answer>, here: &dyn Fn(&Pack) -> bool) -> Vec<Offer> {
    let kind = files.first().and_then(|f| convert::kind_of(f)).filter(|k| files.iter().all(|f| convert::kind_of(f) == Some(*k)));
    let own = kind.map(|k| convert::offers(k, files, tools, side)).unwrap_or_default();
    let answers: Vec<Option<Answer>> = formats.iter().map(|f| known(f)).collect();
    let through_filee = |to: &'static Format| -> Option<Vec<&'static Pack>> {
        let mut all: Vec<&'static Pack> = Vec::new();
        for (from, answer) in formats.iter().zip(&answers) {
            if *from == to {
                continue;
            }
            let needs = match answer {
                Some(a) if a.now.iter().any(|t| t == to.id) => Vec::new(),
                Some(a) => packs::all_of(&a.later.iter().find(|(t, _)| t == to.id)?.1)?,
                None => return None,
            };
            all.extend(needs.into_iter().filter(|p| !here(p) && !all.contains(p)).collect::<Vec<_>>());
        }
        Some(with_filee(all, here))
    };
    let sizes = |f: &'static Format| own.iter().filter(|to| matches!(to, To::Mp4At(_))).map(|to| Offer { label: to.label(), ..offer(What::Own(*to), f, true, Vec::new()) }).collect::<Vec<_>>();
    let already = |to: &Format| formats.iter().all(|f| *f == to);
    let mut wanted: Vec<&'static Format> = Vec::new();
    for id in formats.iter().flat_map(|f| f.wanted()) {
        wanted.extend(formats::by_id(id).filter(|f| !wanted.contains(f)));
    }
    let rest = ALL.iter().filter(|f| f.made && !wanted.contains(f));
    let mut out: Vec<Offer> = Vec::new();
    for (to, is_wanted) in wanted.iter().map(|f| (*f, true)).chain(rest.map(|f| (f, false))) {
        if already(to) || to.id == "txt" && formats.iter().any(|f| f.wordless()) {
            continue;
        }
        if let Some(o) = own.iter().find(|o| format_of(**o) == Some(to)) {
            let mut made = offer(What::Own(*o), to, is_wanted, Vec::new());
            if files.len() > 1 && *o == To::Pdf && kind == Some(Kind::Picture) {
                made.label = t!("Tek PDF");
            }
            out.push(made);
        } else if let Some(packs) = through_filee(to) {
            out.push(offer(What::Filee(How::To(to)), to, is_wanted, packs));
        }
        if to.id == "mp4" {
            out.extend(sizes(to));
        }
    }
    if let [one] = formats
        && one.id == "mp4"
    {
        out.splice(0..0, sizes(one));
    }
    join(files, formats, &mut out, here);
    if !out.is_empty() {
        out.extend(tasks::of(formats, files.len()).filter_map(|t| to_do(t, files, formats, tools, here)));
    }
    out
}

fn to_do(t: &'static Task, files: &[PathBuf], formats: &[&'static Format], tools: &Tools, here: &dyn Fn(&Pack) -> bool) -> Option<Offer> {
    let own = edit::can(t, files, tools);
    if !own && !t.filees() {
        return None;
    }
    let packs = if own { Vec::new() } else { with_filee(t.needs.iter().filter_map(|id| packs::by_id(id)).filter(|p| !here(p)).collect(), here) };
    let what = if own { What::Do(t) } else { What::Filee(How::Task(t)) };
    let family = formats.first().map_or(Family::Others, |f| f.group.family());
    Some(Offer { what, label: names::label(t), ending: None, family, wanted: t.main, packs, task: Some(t) })
}

fn join(files: &[PathBuf], formats: &[&'static Format], out: &mut Vec<Offer>, here: &dyn Fn(&Pack) -> bool) {
    let all_pdf = formats.iter().all(|f| f.id == "pdf");
    let to_pdf = out.iter().position(|o| o.label == "PDF");
    if files.len() < 2 || !(all_pdf || to_pdf.is_some()) {
        return;
    }
    let Some(f) = formats::by_id("pdf") else { return };
    let packs = to_pdf.map(|i| out[i].packs.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| with_filee(Vec::new(), here));
    let one = Offer { label: t!("Tek PDF"), ..offer(What::Filee(How::Recipe(MERGE)), f, true, packs) };
    out.insert(to_pdf.map_or(0, |i| i + 1), one);
}

pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    let (v, unit) = match bytes {
        0..1_000 => return if crate::dil::turkish() { format!("{bytes} bayt") } else { format!("{bytes} bytes") },
        1_000..1_000_000 => (b / 1e3, "KB"),
        1_000_000..1_000_000_000 => (b / 1e6, "MB"),
        _ => (b / 1e9, "GB"),
    };
    let t = if v >= 100.0 || unit == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    let t = t.trim_end_matches(".0");
    if crate::dil::turkish() { format!("{} {unit}", t.replace('.', ",")) } else { format!("{t} {unit}") }
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

fn called(files: &[PathBuf]) -> String {
    let kind = files.first().and_then(|f| convert::kind_of(f)).filter(|k| files.iter().all(|f| convert::kind_of(f) == Some(*k)));
    match (files, kind) {
        ([one], _) => name(one),
        (many, Some(k)) => format!("{} {}", many.len(), k.many()),
        (many, None) => t!("{} dosya", many.len()),
    }
}

fn kinds(formats: &[&'static Format]) -> String {
    const MOST: usize = 4;
    let names: Vec<String> = formats.iter().take(MOST).map(|f| if f.id == formats::FOLDER { t!("Klasör").into() } else { f.id.to_uppercase() }).collect();
    format!("{}{}", names.join(", "), if formats.len() > MOST { ", …" } else { "" })
}

fn pack_json(p: &Pack) -> Value {
    json!({"id": p.id, "ad": p.name, "mb": p.mb(), "paket": if let Get::Pacman(name) = p.get { name } else { "" }})
}

pub fn packs(ids: &Value) -> Vec<&'static Pack> {
    ids.as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(packs::by_id).collect()
}

pub fn lacking(ids: &Value) -> Value {
    packs(ids).into_iter().filter(|p| !p.is_here()).map(pack_json).collect()
}

pub fn answer(files: &[PathBuf]) -> Value {
    let Some(lot) = Lot::of(files, &convert::tools()) else {
        return json!({"dosyalar": [], "ad": called(files), "bicim": "", "boyut": "", "simge": "notlar", "secenekler": [], "soruluyor": false});
    };
    run::ask(&lot.formats);
    let bytes: u64 = lot.files.iter().filter_map(|f| std::fs::metadata(f).ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
    let one = |o: &Offer| {
        json!({
            "ad": o.label, "uzanti": o.ending, "hedef": o.what.key(), "onde": o.wanted, "grup": o.family.name(),
            "gerek": o.packs.iter().map(|p| pack_json(p)).collect::<Vec<_>>(),
            "is": o.task.is_some(), "simge": o.task.map_or("", names::icon), "alt": o.task.and_then(names::note).unwrap_or_default(),
        })
    };
    let formats = || lot.offers.iter().filter(|o| o.task.is_none());
    let usual = formats().filter(|o| o.wanted);
    let rest = Family::ALL.iter().flat_map(|f| formats().filter(move |o| !o.wanted && o.family == *f));
    let tasks = lot.offers.iter().filter(|o| o.task.is_some());
    json!({
        "dosyalar": lot.files.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(),
        "ad": called(&lot.files),
        "bicim": kinds(&lot.formats),
        "boyut": if bytes > 0 { size_text(bytes) } else { String::new() },
        "simge": lot.formats.first().map_or("notlar", |f| if f.id == formats::FOLDER { "dosyalar" } else { f.group.family().icon() }),
        "secenekler": usual.chain(rest).chain(tasks).map(one).collect::<Vec<_>>(),
        "soruluyor": run::is_asked(&lot.formats),
        "kurulu": packs::here(),
    })
}

fn step_of(o: Option<&Offer>) -> String {
    match o {
        Some(o) if o.task.is_some() => o.label.into(),
        Some(o) if o.label == t!("Klasöre çıkar") => t!("Arşiv klasöre çıkarılıyor").into(),
        Some(Offer { label, ending: Some(e), .. }) => t!("Dönüştürülüyor: {}", format!("{label} ({})", e.to_uppercase())),
        Some(o) => t!("Dönüştürülüyor: {}", o.label),
        None => t!("Dönüştürülüyor").into(),
    }
}

pub fn make(files: &[PathBuf], what: What, also: &[&'static Pack], progress: &Progress) -> Result<Vec<String>, String> {
    let tools = convert::tools();
    let lot = Lot::of(files, &tools).ok_or(t!("Bu dosyalar dönüştürülemiyor."))?;
    let offer = lot.offers.iter().find(|o| o.what == what);
    let step = step_of(offer);
    let mut packs = offer.map(|o| o.packs.clone()).unwrap_or_default();
    packs.extend(also.iter().filter(|p| !offer.is_some_and(|o| o.packs.contains(p))));
    match what {
        What::Own(to) => {
            progress.say(&step);
            let failed = match convert::convert(&lot.files, to, progress) {
                Ok(made) => return Ok(made),
                Err(e) if progress.stopped() => return Err(e),
                Err(e) => e,
            };
            let f = format_of(to).filter(|_| engine::ready()).ok_or(failed.clone())?;
            let how = if lot.files.len() > 1 && to == To::Pdf { How::Recipe(MERGE) } else { How::To(f) };
            if !packs.is_empty() {
                job::prepare(&packs, progress)?;
                progress.say(&step);
            }
            job::make(&engine::program(), &lot.files, how, progress).map_err(|e| if progress.stopped() { e } else { failed })
        }
        What::Do(t) if t.id == tasks::EDIT => Err(t!("Bu dönüştürme yapılamıyor.").into()),
        What::Do(t) => {
            progress.say(&step);
            edit::make(&tools, &lot.files, t, progress)
        }
        What::Filee(how) => {
            job::prepare(&packs, progress)?;
            progress.say(&step);
            job::make(&engine::program(), &lot.files, how, progress)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    fn all() -> Tools {
        Tools { ffmpeg: true, magick: Some("/usr/bin/magick".into()), soffice: None, pdftoppm: true, pdftotext: true }
    }

    fn list(files: &[&str], tools: &Tools, known: &dyn Fn(&Format) -> Option<Answer>, packs: &[&str]) -> Vec<Offer> {
        let files = p(files);
        offers(&files, &formats_of(&files), tools, None, known, &|p| packs.contains(&p.id)).into_iter().filter(|o| o.task.is_none()).collect()
    }

    fn told(f: &Format) -> Option<Answer> {
        crate::filee::says::of(f.id)
    }

    fn tasks_of(files: &[&str], tools: &Tools) -> Vec<Offer> {
        let files = p(files);
        offers(&files, &formats_of(&files), tools, None, &told, &|_| true).into_iter().filter(|o| o.task.is_some()).collect()
    }

    fn ids(o: &Offer) -> Vec<&str> {
        o.packs.iter().map(|p| p.id).collect()
    }

    fn of<'a>(all: &'a [Offer], label: &str) -> &'a Offer {
        all.iter().find(|o| o.label == label).unwrap_or_else(|| panic!("no {label}"))
    }

    fn labels(o: &[Offer]) -> Vec<&str> {
        o.iter().map(|o| o.label).collect()
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    const FILEE_ONLY: [&str; 1] = ["filee"];

    #[test]
    fn a_picture_becomes_what_people_want_and_this_pc_makes_what_it_can() {
        let o = list(&["/a/x.heic"], &all(), &told, &["filee", "ffmpeg"]);
        assert_eq!(labels(&o)[..10], ["JPG", "PNG", "WEBP", "PDF", "GIF", "ICO", "AVIF", "TIFF", "BMP", "SVG"], "not HEIC again");
        assert_eq!(o[0].what, What::Own(To::Jpg));
        assert_eq!(o[2].what, What::Filee(How::To(formats::by_id("webp").unwrap())));
        assert!(o[..10].iter().all(|o| o.wanted && o.packs.is_empty()));
        assert!(o[10..].iter().all(|o| !o.wanted) && ids(of(&o, "EPS")) == ["ghostscript"]);
    }

    #[test]
    fn what_filee_said_adds_the_rest_and_what_cant_be_had_isnt_offered() {
        let said = |f: &Format| {
            (f.id == "png").then(|| Answer {
                now: s(&["jpg", "webp", "pdf", "qoi", "psd"]),
                later: vec![("heic".into(), s(&["ffmpeg"])), ("eps".into(), s(&["ghostscript"])), ("srt".into(), s(&["whisper"]))],
            })
        };
        let o = list(&["/a/x.png"], &all(), &said, &FILEE_ONLY);
        assert_eq!(labels(&o), ["JPG", "WEBP", "PDF", "HEIC", "TIFF", "BMP", "PSD", "QOI", "EPS"]);
        assert_eq!(ids(&o[3]), ["ffmpeg"]);
        assert_eq!(o.last().unwrap().packs[0].name, "Ghostscript");
    }

    #[test]
    fn all_is_offered_before_filee_is_here_and_it_comes_first() {
        let o = list(&["/a/x.png"], &all(), &told, &[]);
        assert_eq!((ids(of(&o, "JPG")), ids(of(&o, "WEBP")), ids(of(&o, "HEIC")), ids(of(&o, "EPS"))), (vec![], vec!["filee"], vec!["filee", "ffmpeg"], vec!["filee", "ghostscript"]));
        assert_eq!(ids(of(&list(&["/a/x.png"], &all(), &told, &["ghostscript"]), "EPS")), ["filee"]);
        let files = p(&["/a/x.png"]);
        let o = offers(&files, &formats_of(&files), &all(), None, &told, &|_| false);
        assert_eq!((ids(of(&o, "Küçült")), ids(of(&o, "Arka planı sil"))), (vec![], vec!["filee"]));
    }

    #[test]
    fn films_go_through_ffmpeg_here_and_filee_does_the_rest() {
        let o = list(&["/a/x.mkv"], &all(), &told, &["filee", "ffmpeg"]);
        assert_eq!(labels(&o)[..10], ["MP4", "MP4 (1080p)", "MP4 (720p)", "MOV", "WEBM", "AVI", "GIF", "MP3", "M4A", "WAV"]);
        assert_eq!((o[0].what, o[3].packs.len()), (What::Own(To::Mp4), 0));
        let o = list(&["/a/x.mkv"], &Tools::default(), &told, &FILEE_ONLY);
        assert!(o.iter().all(|o| ids(o).contains(&"ffmpeg")), "nothing is made of a film without it");
        let o = list(&["/a/x.mp4"], &all(), &told, &FILEE_ONLY);
        assert_eq!(labels(&o)[..3], ["MP4 (1080p)", "MP4 (720p)", "MKV"]);
    }

    #[test]
    fn documents_need_no_office() {
        let o = list(&["/a/x.docx"], &all(), &told, &FILEE_ONLY);
        assert_eq!(labels(&o)[..4], ["PDF", "Metin", "HTML", "EPUB"]);
        assert_eq!((o[1].ending, o[0].what), (Some("txt"), What::Filee(How::To(formats::by_id("pdf").unwrap()))));
        assert!(o[..4].iter().all(|o| o.packs.is_empty()));
        let office = Tools { soffice: Some("/usr/bin/soffice".into()), ..all() };
        assert_eq!(list(&["/a/x.docx"], &office, &told, &[])[0].what, What::Own(To::Pdf));
        assert_eq!(ids(&list(&["/a/x.doc"], &all(), &told, &FILEE_ONLY)[0]), ["libreoffice"]);
    }

    #[test]
    fn no_text_is_offered_where_there_are_no_words() {
        let said = |f: &Format| matches!(f.id, "png" | "mp4" | "pdf").then(|| Answer { now: s(&["jpg", "txt"]), later: Vec::new() });
        let text = |file: &str| list(&[file], &all(), &said, &FILEE_ONLY).iter().any(|o| o.ending == Some("txt"));
        assert!(!text("/a/x.png") && !text("/a/x.mp4") && text("/a/x.pdf"));
    }

    #[test]
    fn several_files_become_one_pdf() {
        let o = list(&["/a/x.png", "/a/y.png"], &all(), &told, &FILEE_ONLY);
        assert_eq!(o.iter().filter(|o| o.label.contains("PDF")).map(|o| (o.label, o.what)).collect::<Vec<_>>(), [("Tek PDF", What::Own(To::Pdf))]);
        let o = list(&["/a/x.docx", "/a/y.docx"], &all(), &told, &FILEE_ONLY);
        assert_eq!((labels(&o)[0], labels(&o)[1], o[1].what), ("PDF", "Tek PDF", What::Filee(How::Recipe(MERGE))));
        let o = list(&["/a/x.pdf", "/a/y.pdf"], &all(), &told, &FILEE_ONLY);
        assert_eq!(labels(&o)[..2], ["Tek PDF", "Word"]);
        assert_eq!(ids(&list(&["/a/x.pdf", "/a/y.pdf"], &all(), &told, &[])[0]), ["filee"]);
    }

    #[test]
    fn what_else_can_be_done_comes_after_the_formats() {
        let own = |o: &[Offer]| o.iter().filter(|o| matches!(o.what, What::Do(_))).map(|o| o.task.unwrap().id).collect::<Vec<_>>();
        let o = tasks_of(&["/a/x.jpg"], &all());
        assert_eq!(labels(&o)[..5], ["Küçült", "Yarı boy", "Sola döndür", "Sağa döndür", "Konum bilgisini sil"]);
        assert_eq!(own(&o), ["compress-image", "half-size", "rotate-left", "rotate-right", "clean-picture", "grayscale", "flip-horizontal", "double-size"]);
        assert!(o.iter().all(|o| o.wanted == o.task.unwrap().main && o.packs.is_empty()));
        assert!(own(&tasks_of(&["/a/x.heic"], &all())).is_empty());
        let films = tasks_of(&["/a/x.mp4", "/a/y.mkv"], &all());
        assert_eq!(own(&films), ["for-whatsapp", "for-youtube", "for-discord", "for-mail", "no-sound"]);
        assert_eq!(own(&tasks_of(&["/a/x.mp4"], &all()))[0], "edit-video", "one at a time");
        let join = films.iter().find(|o| o.label == "Tek dosyada birleştir").unwrap();
        assert_eq!(join.what, What::Filee(How::Task(join.task.unwrap())));
        assert!(!tasks_of(&["/a/x.mp4"], &Tools::default()).iter().any(|o| o.task.unwrap().id == "for-discord"), "it takes ffmpeg");
        assert!(tasks_of(&["/a/x.ttf", "/a/y.mp3"], &all()).is_empty());
        assert_eq!(labels(&tasks_of(&["/a/x.docx", "/a/y.xlsx"], &all())), ["Hepsi tek ZIP"]);
    }

    #[test]
    fn what_the_island_asks_for_is_known_by_its_key() {
        let webp = What::Filee(How::To(formats::by_id("webp").unwrap()));
        let task = |id| tasks::by_id(id).unwrap();
        for w in [What::Own(To::Mp4At(1440)), webp, What::Filee(How::Recipe(MERGE)), What::Do(task("for-discord")), What::Filee(How::Task(task("pdf-split")))] {
            assert_eq!(What::from_key(&w.key()), Some(w));
        }
        assert_eq!(What::from_key("filee:merge-pdf"), Some(What::Filee(How::Recipe("merge-pdf"))));
        assert_eq!((What::from_key("filee:yok"), What::from_key("exe"), What::from_key("filee:")), (None, None, None));
        assert_eq!((What::from_key("filee:for-discord"), What::from_key("kendi:yok")), (None, None), "Filee has no such recipe");
    }

    #[test]
    fn what_a_job_lacks_is_said_like_an_offers_needs() {
        let said = |id: &str| pack_json(packs::by_id(id).unwrap());
        assert_eq!(said("calibre"), json!({"id": "calibre", "ad": "calibre", "mb": 202, "paket": ""}));
        assert_eq!((said("filee")["mb"].as_u64(), said("ghostscript")["paket"].as_str()), (Some(61), Some("ghostscript")));
        assert_eq!(lacking(&json!(["yok-boyle", "whisper"])), json!([]));
        assert_eq!(super::packs(&json!(["libreoffice", 3, "whisper"])).iter().map(|p| p.name).collect::<Vec<_>>(), ["LibreOffice"]);
        assert_eq!((lacking(&json!([])), super::packs(&Value::Null).len()), (json!([]), 0));
        assert!(packs::here().iter().all(|h| lacking(&json!([h])) == json!([])));
    }

    #[test]
    fn a_lot_is_made_of_what_can_be_converted() {
        assert!(Lot::of(&p(&["/a/setup.exe", "/a/x.bilinmez"]), &all()).is_none());
        let lot = Lot::of(&p(&["/a/x.desktop", "/a/x.png", "/a/y.png"]), &all()).unwrap();
        assert_eq!((lot.files.len(), lot.formats.len()), (2, 1));
        let lot = Lot::of(&p(&["/a/x.ttf", "/a/y.mp3", "/a/z.ttf"]), &all()).unwrap();
        assert_eq!(lot.files, p(&["/a/x.ttf", "/a/z.ttf"]));
    }

    #[test]
    fn sizes_and_names_are_written_as_people_do() {
        assert_eq!((size_text(812), size_text(812_400), size_text(2_430_000), size_text(3_000_000), size_text(143_400_131), size_text(1_340_000_000)), ("812 bayt".into(), "812 KB".into(), "2,4 MB".into(), "3 MB".into(), "143 MB".into(), "1,3 GB".into()));
        assert_eq!((called(&p(&["/a/x.png"])), called(&p(&["/a/x.png", "/a/y.jpg"])), called(&p(&["/a/x.png", "/a/y.zip"]))), ("x.png".into(), "2 resim".into(), "2 dosya".into()));
        assert_eq!(kinds(&formats_of(&p(&["/a/x.png", "/a/y.jpg"]))), "PNG, JPG");
        let word = offer(What::Own(To::Docx), formats::by_id("docx").unwrap(), true, Vec::new());
        assert_eq!((step_of(Some(&word)), step_of(None)), ("Dönüştürülüyor: Word (DOCX)".into(), "Dönüştürülüyor".into()));
    }
}
