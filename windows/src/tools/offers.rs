use super::convert::{self, To, ending_of};
use super::documents;
use super::filee::formats::{self, Family, Format};
use super::filee::packs::{self, FFMPEG, FILEE, Pack};
use super::filee::run::{self, Answer, How};
use super::filee::table::ALL;
use super::filee::tasks::{self, EDIT, Task};
use super::{edit, film, names};
use crate::i18n::tr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Own(To),
    Do(&'static Task),
    Filee(How),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub what: What,
    pub label: String,
    pub ending: Option<&'static str>,
    pub family: Family,
    pub wanted: bool,
    pub packs: Vec<&'static Pack>,
    pub task: Option<&'static Task>,
}

impl Offer {
    pub fn whole(&self) -> String {
        match self.ending {
            Some(e) => format!("{} ({})", self.label, e.to_uppercase()),
            None => self.label.clone(),
        }
    }

    pub fn asks(&self) -> bool {
        !self.packs.is_empty()
    }

    pub fn unpacks(&self) -> bool {
        matches!(self.what, What::Filee(How::To(f)) if f.id == formats::FOLDER)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lot {
    pub files: Vec<String>,
    pub formats: Vec<&'static Format>,
    pub offers: Vec<Offer>,
    pub side: Option<u32>,
}

fn formats_of(files: &[String]) -> Vec<&'static Format> {
    let mut out: Vec<&'static Format> = Vec::new();
    for f in files.iter().filter_map(|f| formats::of_thing(f)) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

pub fn any(files: &[String]) -> bool {
    files.iter().any(|f| formats::of_thing(f).is_some_and(|f| !f.wanted().is_empty()))
}

impl Lot {
    pub fn of(files: &[String]) -> Option<Lot> {
        let mut files: Vec<String> = files.iter().filter(|f| formats::of_thing(f).is_some()).cloned().collect();
        let first = formats::of_thing(files.first()?)?;
        let mut lot = Lot::default();
        for _ in 0..2 {
            lot = Lot { formats: formats_of(&files), files: files.clone(), ..Lot::default() };
            lot.look_again();
            if !lot.offers.is_empty() {
                return Some(lot);
            }
            files.retain(|f| formats::of_thing(f) == Some(first));
        }
        let _ = lot;
        None
    }

    pub fn look_again(&mut self) {
        let own = convert::together(&self.files).filter(|(_, f)| f.len() == self.files.len());
        let own = own.map(|(kind, files)| convert::offers(kind, &files, if kind.is_document() { documents::engine(kind) } else { None }, self.side)).unwrap_or_default();
        self.offers = offers(&self.files, &self.formats, &own, &run::known, &|p| p.is_here() || p.is_the_users());
    }

    pub fn unknown(&self) -> Vec<&'static Format> {
        self.formats.iter().copied().filter(|f| run::to_ask(f)).collect()
    }

    pub fn offer(&self, what: What) -> Option<&Offer> {
        self.offers.iter().find(|o| o.what == what)
    }
}

pub fn format_of(to: To) -> Option<&'static Format> {
    (!matches!(to, To::Mp4At(_))).then(|| formats::by_id(to.ending())).flatten()
}

fn offer(what: What, f: &'static Format, wanted: bool, packs: Vec<&'static Pack>) -> Offer {
    let (label, ending) = match f.id {
        "docx" => ("Word".to_string(), Some("docx")),
        "xlsx" => ("Excel".into(), Some("xlsx")),
        "pptx" => ("PowerPoint".into(), Some("pptx")),
        "txt" => (tr("Text").into(), Some("txt")),
        _ => (f.label(), None),
    };
    Offer { what, label, ending, family: f.group.family(), wanted, packs, task: None }
}

fn with_filee(more: Vec<&'static Pack>, here: &dyn Fn(&Pack) -> bool) -> Vec<&'static Pack> {
    packs::by_id(FILEE).filter(|p| !here(p)).into_iter().chain(more).collect()
}

fn offers(files: &[String], formats: &[&'static Format], own: &[To], known: &dyn Fn(&Format) -> Option<Answer>, here: &dyn Fn(&Pack) -> bool) -> Vec<Offer> {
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
    let already = |to: &Format| formats.iter().all(|f| *f == to);
    let by_ffmpeg = by_ffmpeg(formats, here);
    let several = files.len() > 1;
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
        let by_own = own.iter().find(|o| format_of(**o) == Some(to));
        if let Some(o) = by_own {
            let mut made = offer(What::Own(*o), to, is_wanted, if *o == To::Mp4 { by_ffmpeg.clone() } else { Vec::new() });
            if several && *o == To::Pdf && !ending_of(&files[0]).is_empty() && convert::kind_of(&files[0]) == Some(convert::Kind::Picture) {
                made.label = tr("One PDF").into();
            }
            out.push(made);
        } else if let Some(packs) = through_filee(to) {
            out.push(offer(What::Filee(How::To(to)), to, is_wanted, packs));
        }
        if to.id == "mp4" {
            out.extend(sizes(own, to, &by_ffmpeg));
        }
    }
    if already_mp4(formats) {
        out.splice(0..0, sizes(own, formats[0], &by_ffmpeg));
    }
    join(files, formats, &mut out);
    if !out.is_empty() {
        out.extend(tasks::of(formats, files.len()).filter_map(|t| to_do(t, files, formats, here)));
    }
    out
}

fn by_ffmpeg(formats: &[&'static Format], here: &dyn Fn(&Pack) -> bool) -> Vec<&'static Pack> {
    let unsure = formats.iter().any(|f| f.id == "mpg");
    packs::by_id(FFMPEG).filter(|p| unsure && !here(p)).into_iter().collect()
}

fn sizes(own: &[To], mp4: &'static Format, packs: &[&'static Pack]) -> Vec<Offer> {
    let each = |o: &To| Offer { label: o.label().into(), ..offer(What::Own(*o), mp4, true, packs.to_vec()) };
    own.iter().filter(|o| matches!(o, To::Mp4At(_))).map(each).collect()
}

fn to_do(t: &'static Task, files: &[String], formats: &[&'static Format], here: &dyn Fn(&Pack) -> bool) -> Option<Offer> {
    let own = edit::can(t, files);
    if !own && !t.filees() {
        return None;
    }
    let missing = if t.id == EDIT { !film::can_edit() } else { !own };
    let packs = match (missing, own) {
        (false, _) => by_ffmpeg(formats, here),
        (_, true) => packs::by_id(FFMPEG).into_iter().collect(),
        _ => with_filee(t.needs.iter().filter_map(|id| packs::by_id(id)).filter(|p| !here(p)).collect(), here),
    };
    let what = if own { What::Do(t) } else { What::Filee(How::Task(t)) };
    let family = formats.first().map_or(Family::Others, |f| f.group.family());
    Some(Offer { what, label: names::label(t).into(), ending: None, family, wanted: t.main, packs, task: Some(t) })
}

fn already_mp4(formats: &[&'static Format]) -> bool {
    matches!(formats, [one] if one.id == "mp4")
}

fn join(files: &[String], formats: &[&'static Format], out: &mut Vec<Offer>) {
    let pdf = |f: &Format| f.id == "pdf";
    let all_pdf = formats.iter().all(|f| pdf(f));
    let to_pdf = out.iter().position(|o| matches!(o.what, What::Filee(How::To(f)) if pdf(f)));
    if files.len() < 2 || !(all_pdf || to_pdf.is_some()) {
        return;
    }
    let Some(f) = formats::by_id("pdf") else { return };
    let packs = to_pdf.map(|i| out[i].packs.clone()).unwrap_or_default();
    let one = Offer { label: tr("One PDF").into(), ..offer(What::Filee(How::Recipe(MERGE)), f, true, packs) };
    out.insert(to_pdf.map_or(0, |i| i + 1), one);
}

pub const MERGE: &str = "merge-pdf";

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn told(f: &Format) -> Option<Answer> {
        super::super::filee::says::of(f.id)
    }

    fn list(files: &[&str], own: &[To], known: &dyn Fn(&Format) -> Option<Answer>) -> Vec<Offer> {
        let files = s(files);
        offers(&files, &formats_of(&files), own, known, &|p| p.id == FILEE).into_iter().filter(|o| o.task.is_none()).collect()
    }

    fn usual(files: &[&str], own: &[To]) -> Vec<Offer> {
        list(files, own, &told).into_iter().filter(|o| o.wanted).collect()
    }

    fn tasks_of(files: &[&str], own: &[To]) -> Vec<Offer> {
        let files = s(files);
        offers(&files, &formats_of(&files), own, &told, &|p| p.id == FILEE).into_iter().filter(|o| o.task.is_some()).collect()
    }

    fn ids(o: &Offer) -> Vec<&'static str> {
        o.packs.iter().map(|p| p.id).collect()
    }

    fn labels(o: &[Offer]) -> Vec<&str> {
        o.iter().map(|o| o.label.as_str()).collect()
    }

    const PICTURE: [To; 5] = [To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp];

    #[test]
    fn a_picture_becomes_what_people_want_and_windows_makes_what_it_can() {
        let o = usual(&[r"D:\a.heic"], &PICTURE);
        assert_eq!(labels(&o), ["JPG", "PNG", "WEBP", "PDF", "GIF", "ICO", "AVIF", "TIFF", "BMP", "SVG"], "not HEIC again");
        assert_eq!(o[0].what, What::Own(To::Jpg));
        assert_eq!(o[2].what, What::Filee(How::To(formats::by_id("webp").unwrap())));
        assert!(o.iter().all(|o| o.wanted && o.packs.is_empty() && o.family == Family::Pictures || o.label == "PDF"));
    }

    #[test]
    fn what_else_can_be_done_comes_after_the_formats() {
        let own = |o: &[Offer]| o.iter().filter(|o| matches!(o.what, What::Do(_))).map(|o| o.task.unwrap().id).collect::<Vec<_>>();
        let o = tasks_of(&[r"D:\a.jpg"], &PICTURE);
        assert_eq!(labels(&o)[..5], ["Make smaller", "Half the size", "Turn left", "Turn right", "Remove location info"]);
        assert_eq!(own(&o), ["compress-image", "half-size", "rotate-left", "rotate-right", "clean-picture", "grayscale", "flip-horizontal", "double-size"]);
        assert!(o.iter().all(|o| o.wanted == o.task.unwrap().main && o.packs.is_empty()));
        assert!(own(&tasks_of(&[r"D:\a.heic"], &PICTURE)).is_empty());
        let films = tasks_of(&[r"D:\a.mp4", r"D:\b.mkv"], &[]);
        assert_eq!(own(&films), ["for-whatsapp", "for-youtube", "for-discord", "for-mail", "no-sound"]);
        assert_eq!(own(&tasks_of(&[r"D:\a.mp4"], &[]))[0], EDIT, "one at a time");
        let join = films.iter().find(|o| o.label == "Join into one").unwrap();
        assert_eq!((join.what, ids(join)), (What::Filee(How::Task(join.task.unwrap())), vec!["ffmpeg"]));
        assert!(tasks_of(&[r"D:\a.ttf", r"D:\b.mp3"], &[]).is_empty());
        assert_eq!(labels(&tasks_of(&[r"D:\a.docx", r"D:\b.xlsx"], &[])), ["All in one ZIP"]);
        let mut all = offers(&s(&[r"D:\a.jpg"]), &formats_of(&s(&[r"D:\a.jpg"])), &PICTURE, &told, &|_| false);
        all.retain(|o| o.task.is_none() || o.wanted);
        assert!(all.iter().skip_while(|o| o.task.is_none()).all(|o| o.task.is_some()));
    }

    #[test]
    fn what_filee_said_adds_the_rest_and_what_is_missing() {
        let said = |f: &Format| {
            (f.id == "png").then(|| Answer { now: s(&["jpg", "webp", "pdf", "qoi", "psd"]), later: vec![("heic".into(), s(&["ffmpeg"])), ("eps".into(), s(&["ghostscript"]))] })
        };
        let o = list(&[r"D:\a.png"], &[To::Jpg, To::Pdf], &said);
        assert_eq!(labels(&o), ["JPG", "WEBP", "PDF", "HEIC", "PSD", "QOI", "EPS"]);
        assert_eq!(o.iter().map(|o| o.wanted).collect::<Vec<_>>(), [true, true, true, true, false, false, false]);
        assert_eq!(ids(&o[3]), ["ffmpeg"]);
        assert_eq!(o[6].packs[0].name, "Ghostscript");
    }

    #[test]
    fn all_is_offered_before_filee_is_here_and_it_comes_first() {
        let files = s(&[r"D:\a.png"]);
        let o = offers(&files, &formats_of(&files), &[To::Jpg], &told, &|_| false);
        let of = |label: &str| ids(o.iter().find(|o| o.label == label).unwrap());
        assert_eq!((of("JPG"), of("WEBP"), of("HEIC"), of("EPS")), (vec![], vec!["filee"], vec!["filee", "ffmpeg"], vec!["filee", "ghostscript"]));
        assert_eq!((of("Make smaller"), of("Remove the background")), (vec![], vec!["filee"]));
        let o = offers(&files, &formats_of(&files), &[], &told, &|p| p.id == "ghostscript");
        assert_eq!(ids(o.iter().find(|o| o.label == "EPS").unwrap()), ["filee"]);
        let films = s(&[r"D:\a.mp4"]);
        let edit = offers(&films, &formats_of(&films), &[], &told, &|_| false).into_iter().find(|o| o.task.is_some_and(|t| t.id == EDIT)).unwrap();
        assert_eq!(ids(&edit), ["ffmpeg"]);
    }

    #[test]
    fn no_text_is_offered_where_there_are_no_words() {
        let said = |f: &Format| matches!(f.id, "png" | "mp4" | "pdf").then(|| Answer { now: s(&["jpg", "txt"]), later: Vec::new() });
        let text = |file: &str| list(&[file], &[], &said).iter().any(|o| matches!(o.what, What::Filee(How::To(f)) if f.id == "txt"));
        assert!(!text(r"D:\a.png") && !text(r"D:\a.mp4") && text(r"D:\a.pdf"));
    }

    #[test]
    fn several_pictures_become_one_pdf_and_several_documents_can() {
        let o = usual(&[r"D:\a.png", r"D:\b.png"], &PICTURE);
        assert_eq!(o.iter().filter(|o| o.label.contains("PDF")).map(|o| (o.label.as_str(), o.what)).collect::<Vec<_>>(), [("One PDF", What::Own(To::Pdf))]);
        let o = usual(&[r"D:\a.docx", r"D:\b.docx"], &[]);
        assert_eq!(labels(&o)[..2], ["PDF", "One PDF"]);
        assert_eq!(o[1].what, What::Filee(How::Recipe(MERGE)));
        let o = usual(&[r"D:\a.pdf", r"D:\b.pdf"], &[To::Jpg, To::Png]);
        assert_eq!((labels(&o)[0], labels(&o)[1], o[1].whole().as_str()), ("One PDF", "Word", "Word (DOCX)"));
    }

    #[test]
    fn files_of_two_kinds_become_what_both_can() {
        let o = usual(&[r"D:\a.docx", r"D:\b.xlsx"], &[]);
        assert_eq!(labels(&o), ["PDF", "One PDF", "Word", "Text", "HTML", "EPUB", "Excel", "CSV", "ODS"]);
        let o = usual(&[r"D:\a.png", r"D:\b.jpg"], &PICTURE);
        assert_eq!(labels(&o)[..2], ["JPG", "PNG"]);
        assert!(usual(&[r"D:\a.ttf", r"D:\b.mp3"], &[]).is_empty());
    }

    #[test]
    fn films_need_ffmpeg_only_where_windows_does_not_do_it() {
        let film = [To::Mp4, To::Mp4At(1080), To::Mp4At(720), To::Mp3, To::Wav];
        let o = usual(&[r"D:\a.mkv"], &film);
        assert_eq!(labels(&o), ["MP4", "MP4 1080p", "MP4 720p", "MOV", "WEBM", "AVI", "GIF", "MP3", "M4A", "WAV"]);
        let ffmpeg: Vec<&str> = o.iter().filter(|o| !o.packs.is_empty()).map(|o| o.label.as_str()).collect();
        assert_eq!(ffmpeg, ["MOV", "WEBM", "AVI", "GIF", "M4A"]);
        let o = usual(&[r"D:\a.mp4"], &film[1..]);
        assert_eq!(labels(&o)[..3], ["MP4 1080p", "MP4 720p", "MKV"]);
        for (file, needs) in [(r"D:\a.mpg", vec!["ffmpeg"]), (r"D:\a.MPEG", vec!["ffmpeg"]), (r"D:\a.mkv", vec![])] {
            let files = s(&[file]);
            let o = offers(&files, &formats_of(&files), &film, &told, &|_| false);
            for what in ["MP4", "MP4 720p", "For Discord"] {
                assert_eq!(ids(o.iter().find(|o| o.label.starts_with(what)).unwrap()), needs, "{file} {what}");
            }
            let o = offers(&files, &formats_of(&files), &film, &told, &|p| p.id == FFMPEG);
            assert!(ids(o.iter().find(|o| o.label == "MP4").unwrap()).is_empty(), "it is there");
        }
        let o = usual(&[r"D:\a.mp4"], &film[1..]);
        assert_eq!(labels(&o).iter().filter(|l| l.starts_with("MP4")).count(), 2);
    }

    #[test]
    fn a_lot_is_made_of_what_can_be_converted() {
        assert!(Lot::of(&s(&[r"D:\setup.exe", r"D:\x.bilinmez"])).is_none());
        assert!(!any(&s(&[r"D:\setup.exe"])) && any(&s(&[r"D:\setup.exe", r"D:\a.zip"])));
        let lot = Lot::of(&s(&[r"D:\not.lnk", r"D:\a.png", r"D:\b.png"])).unwrap();
        assert_eq!((lot.files.len(), lot.formats.len()), (2, 1));
        let lot = Lot::of(&s(&[r"D:\a.ttf", r"D:\b.mp3", r"D:\c.ttf"])).unwrap();
        assert_eq!(lot.files, [r"D:\a.ttf", r"D:\c.ttf"]);
        assert!(lot.offer(lot.offers[0].what).is_some());
    }

    #[test]
    fn every_format_windows_makes_has_its_own_name_at_filee() {
        let all = [To::Png, To::Jpg, To::Pdf, To::Bmp, To::Tiff, To::Mp4, To::Mp3, To::M4a, To::Wav, To::Flac, To::Docx, To::Rtf, To::Txt, To::Xlsx, To::Csv, To::Pptx];
        assert!(all.iter().all(|t| format_of(*t).is_some_and(|f| f.made)));
        assert_eq!(format_of(To::Mp4At(720)), None);
    }
}
