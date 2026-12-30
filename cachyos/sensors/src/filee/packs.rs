use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use serde_json::{Value, json};

use super::{engine, kit, run};
use crate::dil;
use crate::jobs::{self, Progress};
use crate::paket;
use crate::t;
use crate::tn;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Get {
    Kit,
    Filee(u32),
    Pacman(&'static str),
}

#[derive(Debug)]
pub struct Pack {
    pub id: &'static str,
    pub name: &'static str,
    title: &'static str,
    about: &'static str,
    pub get: Get,
    program: &'static str,
}

impl PartialEq for Pack {
    fn eq(&self, other: &Pack) -> bool {
        self.id == other.id
    }
}

pub const FILEE: &str = "filee";

pub static ALL: [Pack; 7] = [
    Pack {
        id: FILEE,
        name: "Filee",
        title: tn!("Dosya çevirici"),
        about: tn!("Resimleri, PDF'leri, Word dosyalarını, arşivleri ve daha pek çoğunu yüzlerce biçime çevirir; adadaki işlerin çoğunu da o yapar: birleştirme, bölme, tek ZIP, arka planı silme. O olmadan Adareva yalnız bu bilgisayardaki programların yapabildiğini yapar: JPG, PNG, PDF, MP4, MP3 gibi. Pandoc ve calibre onunla çalışır ve onu da birlikte getirir."),
        get: Get::Kit,
        program: "",
    },
    Pack {
        id: "ffmpeg",
        name: "FFmpeg",
        title: tn!("Video ve ses"),
        about: tn!("Video ve müzikle ilgili işler için: video düzenleyici, kırpma ve kesme, YouTube ya da WhatsApp için hazır videolar, öbür video ve ses biçimleri, HEIC resimleri. Duvar kâğıdı videolarını ekranın boyuna getirmek de onunla olur. CachyOS'ta çoğu zaman kurulu gelir."),
        get: Get::Pacman("ffmpeg"),
        program: "ffmpeg",
    },
    Pack {
        id: "libreoffice",
        name: "LibreOffice",
        title: tn!("Ofis belgeleri"),
        about: tn!("Eski ve başka ofis dosyalarını açar: DOC, PPT, ODT, ODP ve RTF. Word, Excel ve PowerPoint dosyaları PDF ya da resim olurken görünüşlerini daha iyi korur. Ofis programı olarak da kullanabilirsiniz."),
        get: Get::Pacman("libreoffice-fresh"),
        program: "soffice",
    },
    Pack {
        id: "pandoc",
        name: "Pandoc",
        title: tn!("Yazı biçimleri"),
        about: tn!("Yazarların ve programcıların biçimleri için: LaTeX, RST, Org, AsciiDoc ve benzerleri; Word dosyasından PowerPoint yapmak için de. PDF, Word ve düz metin bunu istemez."),
        get: Get::Kit,
        program: "pandoc",
    },
    Pack {
        id: "calibre",
        name: "calibre",
        title: tn!("Kindle için e-kitap"),
        about: tn!("Kindle ve öbür okuyucular için kitap yapar: MOBI, AZW3, LIT ve başkaları. Bunları açmak, EPUB ya da PDF yapmak onsuz da olur."),
        get: Get::Filee(202),
        program: "ebook-convert",
    },
    Pack {
        id: "tesseract",
        name: "Tesseract",
        title: tn!("Resimdeki yazıyı okuma"),
        about: tn!("Taranmış PDF'in içinde arama yapılabilir hâle getirir, yalnız resim olan altyazıları (DVD, SUP) yazıya çevirir. Türkçe ve İngilizce okur."),
        get: Get::Pacman("tesseract tesseract-data-eng tesseract-data-tur"),
        program: "tesseract",
    },
    Pack {
        id: "ghostscript",
        name: "Ghostscript",
        title: tn!("Baskı dosyaları (EPS, PS)"),
        about: tn!("Matbaaların ve çizim programlarının kullandığı dosyaları açar ve yapar: EPS ve PS. PDF için gerekmez."),
        get: Get::Pacman("ghostscript"),
        program: "gs",
    },
];

pub fn by_id(id: &str) -> Option<&'static Pack> {
    ALL.iter().find(|p| p.id == id)
}

pub fn all_of(ids: &[String]) -> Option<Vec<&'static Pack>> {
    ids.iter().map(|id| by_id(id)).collect()
}

pub fn here() -> Vec<&'static str> {
    ALL.iter().filter(|p| p.is_here()).map(|p| p.id).collect()
}

impl Pack {
    pub fn mb(&self) -> u32 {
        match self.get {
            Get::Kit => kit::of(self.id).map_or(0, |k| k.mb()),
            Get::Filee(mb) => mb,
            Get::Pacman(_) => 0,
        }
    }

    pub fn packages(&self) -> Vec<&'static str> {
        if let Get::Pacman(names) = self.get { names.split_whitespace().collect() } else { Vec::new() }
    }

    fn folder(&self) -> PathBuf {
        engine::own_data().join("engines").join(self.id)
    }

    fn is_ours(&self) -> bool {
        match self.get {
            _ if self.id == FILEE => engine::ready(),
            Get::Pacman(_) => false,
            _ => self.folder().is_dir(),
        }
    }

    fn is_the_systems(&self) -> bool {
        !self.program.is_empty() && jobs::which(self.program).is_some()
    }

    pub fn is_here(&self) -> bool {
        self.is_ours() || self.is_the_systems()
    }

    fn places(&self) -> Vec<PathBuf> {
        if self.id == FILEE { engine::folders() } else { vec![self.folder()] }
    }
}

#[derive(Default)]
struct Work {
    now: Option<(&'static str, u64)>,
    asked: Vec<(&'static str, u64)>,
    going: Vec<&'static str>,
    leaving: Vec<(&'static str, Arc<AtomicBool>)>,
    trouble: Vec<(&'static str, String)>,
}

static WORK: Mutex<Work> = Mutex::new(Work { now: None, asked: Vec::new(), going: Vec::new(), leaving: Vec::new(), trouble: Vec::new() });

fn work() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, PartialEq)]
enum State {
    Away,
    Ours,
    TheSystems,
    Waiting,
    Getting(f64, String, bool),
    Installing,
    Leaving,
    Removing,
}

fn asked_for(w: &Work, id: &str) -> Option<u64> {
    w.asked.iter().find(|(i, no)| *i == id && jobs::runs(*no)).map(|(_, no)| *no)
}

fn state(p: &Pack) -> State {
    {
        let w = work();
        if w.going.contains(&p.id) {
            return State::Removing;
        }
        if w.leaving.iter().any(|(id, _)| *id == p.id) {
            return State::Leaving;
        }
        let asked = asked_for(&w, p.id).is_some();
        if let Some((_, no)) = w.now.filter(|(id, _)| *id == p.id) {
            let (part, step) = jobs::how_far(no).unwrap_or_default();
            return State::Getting(part, step, asked);
        }
        if asked {
            return State::Waiting;
        }
    }
    if !p.packages().is_empty() && paket::installs(&p.packages()) {
        return State::Installing;
    }
    match (p.is_ours(), p.is_the_systems()) {
        (true, _) => State::Ours,
        (_, true) => State::TheSystems,
        _ => State::Away,
    }
}

fn trouble(p: &Pack) -> Option<String> {
    let w = work();
    let removing = w.trouble.iter().find(|(id, _)| *id == p.id).map(|(_, why)| why.clone());
    removing.or_else(|| w.asked.iter().find(|(id, _)| *id == p.id).and_then(|(_, no)| jobs::why_failed(*no))).or_else(|| Some(p.packages()).filter(|n| !n.is_empty()).and_then(|n| paket::why_not(&n)))
}

static GETTING: Mutex<()> = Mutex::new(());

fn turn(progress: &Progress) -> Result<MutexGuard<'static, ()>, String> {
    loop {
        match GETTING.try_lock() {
            Ok(g) => return Ok(g),
            Err(TryLockError::Poisoned(p)) => return Ok(p.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        if progress.stopped() {
            return Err(t!("Durduruldu").into());
        }
        let now = work().now;
        if let Some((part, step)) = now.and_then(|(_, no)| jobs::how_far(no)) {
            progress.say(&step);
            progress.set(part);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

pub fn get(p: &'static Pack, progress: &Progress) -> Result<(), String> {
    let _mine = turn(progress)?;
    let first = by_id(FILEE).filter(|f| p.id != FILEE && !f.is_here());
    for p in first.into_iter().chain([p]).filter(|p| !p.is_here()) {
        work().now = Some((p.id, progress.id()));
        let done = match p.get {
            Get::Kit => kit::of(p.id).map_or(Err(p.name.to_string()), |k| kit::get(k, progress)),
            Get::Filee(mb) => run::get_pack(p, mb, progress),
            Get::Pacman(name) => Err(t!("Bunun için {} gerekiyor: sudo pacman -S {}", p.name, name)),
        };
        work().now = None;
        run::forget();
        done?;
    }
    engine::tidy();
    Ok(())
}

fn begin(p: &'static Pack) -> Result<(), String> {
    if !matches!(state(p), State::Away) {
        return Ok(());
    }
    if !p.packages().is_empty() {
        return paket::install(&p.packages().iter().map(|n| n.to_string()).collect::<Vec<_>>());
    }
    let mut w = work();
    if let Some((_, stop)) = w.leaving.iter().find(|(id, _)| *id == FILEE) {
        stop.store(true, Ordering::Relaxed);
    }
    w.trouble.retain(|(id, _)| *id != p.id);
    w.asked.retain(|(id, _)| *id != p.id);
    let no = jobs::start(move |progress| {
        let done = get(p, progress);
        run::ask_usual();
        done.map(|()| Vec::new())
    });
    w.asked.push((p.id, no));
    Ok(())
}

fn cancel(p: &Pack) {
    let w = work();
    if let Some((_, stop)) = w.leaving.iter().find(|(id, _)| *id == p.id) {
        stop.store(true, Ordering::Relaxed);
    }
    let no = asked_for(&w, p.id);
    drop(w);
    no.map(jobs::stop);
}

fn is_needed(w: &Work, p: &Pack) -> bool {
    let fetching = |no: u64| w.asked.iter().any(|(_, n)| *n == no);
    jobs::any_of(&|no| !fetching(no) || p.id == FILEE)
}

fn remove(p: &'static Pack) {
    if state(p) != State::Ours {
        return;
    }
    let mut w = work();
    w.trouble.retain(|(id, _)| *id != p.id);
    w.asked.retain(|(id, _)| *id != p.id);
    let stop = Arc::new(AtomicBool::new(false));
    if is_needed(&w, p) {
        w.leaving.push((p.id, stop.clone()));
    } else {
        w.going.push(p.id);
    }
    drop(w);
    let _ = std::thread::Builder::new().name("pack-remove".into()).spawn(move || {
        if !wait_until_free(p, &stop) {
            return;
        }
        let done: Vec<_> = p.places().iter().filter(|d| d.is_dir()).filter_map(|d| std::fs::remove_dir_all(d).err()).collect();
        run::forget();
        let mut w = work();
        w.going.retain(|id| *id != p.id);
        if let Some(e) = done.first() {
            crate::log(&format!("packs: {} is still there: {e}", p.id));
            w.trouble.push((p.id, t!("Kaldırılamadı: {}", e)));
        }
    });
}

fn wait_until_free(p: &Pack, stop: &AtomicBool) -> bool {
    loop {
        let mut w = work();
        if w.going.contains(&p.id) {
            return true;
        }
        let stays = stop.load(Ordering::Relaxed);
        if stays || !is_needed(&w, p) {
            w.leaving.retain(|(id, _)| *id != p.id);
            if stays {
                return false;
            }
            w.going.push(p.id);
            return true;
        }
        drop(w);
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn system_mb(p: &'static Pack) -> Option<u32> {
    static SAID: Mutex<Option<HashMap<&'static str, Option<u32>>>> = Mutex::new(None);
    let said = || SAID.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mb) = said().get_or_insert_default().get(p.id) {
        return *mb;
    }
    said().get_or_insert_default().insert(p.id, None);
    let _ = std::thread::Builder::new().name("pack-size".into()).spawn(move || {
        let args = ["-S", "--needed", "--print", "--print-format", "%s", "--"];
        let out = Command::new("pacman").args(args).args(p.packages()).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).output();
        let mb = out.ok().filter(|o| o.status.success()).and_then(|o| sum_mb(&String::from_utf8_lossy(&o.stdout)));
        said().get_or_insert_default().insert(p.id, mb);
    });
    None
}

fn sum_mb(said: &str) -> Option<u32> {
    let all: u64 = said.lines().filter_map(|l| l.trim().parse::<u64>().ok()).sum();
    (all > 0).then(|| (all as f64 / 1e6).round().max(1.0) as u32)
}

fn told(p: &'static Pack, s: &State) -> (String, &'static str) {
    match s {
        State::Away => match (p.get, kit::of(p.id)) {
            (Get::Kit, Some(k)) => (t!("{} MB iner, diskte {} MB yer tutar", k.mb(), k.open_mb()), "indir"),
            (Get::Pacman(_), _) => match system_mb(p) {
                Some(mb) => (t!("CachyOS'un paketlerinden kurulur, {} MB iner; parolanızı KDE sorar", mb), "kur"),
                None => (t!("CachyOS'un paketlerinden kurulur; parolanızı KDE sorar").into(), "kur"),
            },
            _ => (t!("{} MB iner", p.mb()), "indir"),
        },
        State::Ours => (kit::of(p.id).map_or(t!("Kurulu").into(), |k| t!("Kurulu, diskte {} MB", k.open_mb())), "kaldir"),
        State::TheSystems => (t!("Bu bilgisayarda zaten var").into(), ""),
        State::Waiting => (t!("Sırasını bekliyor").into(), "iptal"),
        State::Getting(_, step, asked) => (step.clone(), if *asked { "iptal" } else { "" }),
        State::Installing => (t!("Kuruluyor… Parolanızı KDE sorar.").into(), ""),
        State::Leaving => (t!("Süren iş bitince kaldırılacak").into(), "iptal"),
        State::Removing => (t!("Kaldırılıyor…").into(), ""),
    }
}

pub fn json() -> Value {
    let one = |p: &'static Pack| {
        let s = state(p);
        let (words, button) = told(p, &s);
        let busy = !matches!(s, State::Away | State::Ours | State::TheSystems);
        json!({
            "id": p.id, "ad": p.name, "baslik": dil::word(p.title), "aciklama": dil::word(p.about),
            "yazi": words, "dugme": button, "var": matches!(s, State::Ours | State::TheSystems), "suruyor": busy,
            "pay": if let State::Getting(part, ..) = s { Some((part * 1000.0).round() / 1000.0) } else { None },
            "hata": if busy { None } else { trouble(p).filter(|_| s != State::TheSystems) },
        })
    };
    json!({"paketler": ALL.iter().map(one).collect::<Vec<_>>()})
}

pub fn act(id: &str, what: &str) -> Result<(), String> {
    let p = by_id(id).ok_or(t!("Bilinmeyen paket"))?;
    match what {
        "indir" | "kur" => begin(p)?,
        "iptal" => cancel(p),
        "kaldir" => remove(p),
        _ => return Err("is".into()),
    }
    Ok(())
}

pub fn renew() {
    if engine::is_old()
        && !engine::paid()
        && let Some(p) = by_id(FILEE)
        && let Err(e) = get(p, &Progress::unheard())
    {
        crate::log(&format!("packs: Filee not renewed: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_says_what_it_is_for_and_how_it_gets_here() {
        for p in &ALL {
            assert!(!p.title.is_empty() && p.about.len() > 60, "{}", p.id);
            assert!(match p.get {
                Get::Kit => kit::of(p.id).is_some(),
                Get::Filee(mb) => mb > 0,
                Get::Pacman(names) => !names.is_empty() && !p.program.is_empty(),
            }, "{}", p.id);
        }
        assert_eq!(all_of(&["pandoc".into(), "calibre".into()]).unwrap().len(), 2);
        assert_eq!(all_of(&["pandoc".into(), "whisper".into()]), None);
    }

    #[test]
    fn every_state_has_its_words_and_its_button() {
        let of = |id: &str, s: State| told(by_id(id).unwrap(), &s);
        let (words, button) = of("pandoc", State::Away);
        assert!(words.contains("21 MB iner") && button == "indir", "{words}");
        assert_eq!(of("calibre", State::Away), ("202 MB iner".into(), "indir"));
        assert_eq!(of("ghostscript", State::Away).1, "kur");
        assert_eq!((of("filee", State::Ours).1, of("ffmpeg", State::TheSystems).1), ("kaldir", ""), "the system's own isn't ours to remove");
        assert_eq!((of("pandoc", State::Waiting).1, of("filee", State::Getting(0.4, "x".into(), false)).1), ("iptal", ""));
        assert_eq!(of("filee", State::Leaving), ("Süren iş bitince kaldırılacak".into(), "iptal"));
    }

    #[test]
    fn one_that_is_to_go_waits_for_what_runs() {
        let (filee, pandoc) = (by_id(FILEE).unwrap(), by_id("pandoc").unwrap());
        let (go, end) = std::sync::mpsc::channel::<()>();
        let no = jobs::start(move |_| end.recv().map(|()| Vec::new()).map_err(|e| e.to_string()));
        assert!(is_needed(&Work::default(), pandoc), "files are being made");
        let fetches = Work { asked: vec![("calibre", no)], ..Work::default() };
        assert!(is_needed(&fetches, filee), "Filee fetches another");
        let stop = Arc::new(AtomicBool::new(false));
        work().leaving.push((FILEE, stop.clone()));
        assert_eq!(state(filee), State::Leaving);
        cancel(filee);
        assert!(!wait_until_free(filee, &stop) && work().leaving.is_empty());
        go.send(()).unwrap();
    }

    #[test]
    fn pacmans_sizes_are_summed() {
        assert_eq!(sum_mb("139012345\n2100000\n"), Some(141));
        assert_eq!((sum_mb("120\n"), sum_mb(""), sum_mb("there is nothing to do\n")), (Some(1), None, None));
    }

    #[test]
    fn the_page_is_told_of_all_and_asks_for_nothing_else() {
        let v = json();
        assert_eq!(v["paketler"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect::<Vec<_>>(), ALL.iter().map(|p| p.id).collect::<Vec<_>>());
        assert!(act("linux", "kur").is_err() && act("pandoc", "x").is_err());
    }
}
