use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::Deserialize;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_SHARING_VIOLATION, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{HSTRING, PCWSTR, w};

use super::helper::{self, Order};
use super::history::{Counts, folder};
use super::{End, News, facts, gone, history, mend, name_of};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{self, Lang, tr, trf};
use crate::setup::install::known;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Progress {
    pub durum: String,
    pub ad: String,
    pub basladi: i64,
    pub bitti: i64,
    pub adimlar: Vec<String>,
    pub adim: usize,
    pub adim_basi: i64,
    pub yuzdeli: bool,
    pub cikti_basi: u64,
    pub satir: String,
    pub kalan: i32,
    pub bitis: String,
    pub bitis_notu: String,
    pub durduruldu: bool,
    pub yeniden_baslat: bool,
    pub acilan: u64,
    pub klasor: String,
    pub rapor: String,
    pub hata: String,
    pub yapilanlar: Vec<String>,
    pub uyarilar: Vec<Line>,
    pub oneriler: Vec<Line>,
    pub isler: Vec<String>,
    pub gizlenen: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(from = "Said")]
pub struct Line {
    pub text: String,
    pub at: i64,
    pub key: String,
    pub job: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Said {
    Text(String),
    Line {
        metin: String,
        zaman: i64,
        ad: String,
        #[serde(rename = "is")]
        job: String,
    },
}

impl From<Said> for Line {
    fn from(s: Said) -> Line {
        match s {
            Said::Text(text) => Line { text, ..Line::default() },
            Said::Line { metin, zaman, ad, job } => Line { text: metin, at: zaman, key: ad, job },
        }
    }
}

impl Progress {
    pub fn name(&self) -> &'static str {
        name_of(&self.ad)
    }

    pub fn step(&self) -> &str {
        self.adim.checked_sub(1).and_then(|i| self.adimlar.get(i)).map_or("", String::as_str)
    }

    pub fn counts(&self) -> Counts {
        Counts { done: self.yapilanlar.len() as u32, warnings: self.uyarilar.len() as u32, advice: self.oneriler.len() as u32 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Asking,
    Running,
    Counting(i32),
    Over,
    Broken,
    Refused(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub stage: Stage,
    pub progress: Progress,
    pub percent: Option<u8>,
    pub stopping: bool,
    pub before: Option<Box<Run>>,
    pub note: String,
    pub left: Vec<Line>,
    pub deleted: Vec<String>,
    pub gone: gone::Gone,
}

impl Run {
    pub fn report(&self) -> Option<PathBuf> {
        let p = &self.progress;
        let path = match self.stage {
            Stage::Over | Stage::Counting(_) if !p.rapor.is_empty() => PathBuf::from(&p.rapor),
            Stage::Broken if !p.klasor.is_empty() => PathBuf::from(&p.klasor).join("islem-gunlugu.txt"),
            _ => return None,
        };
        Some(path).filter(|p| history::is_text(p))
    }

    pub fn wants_restart(&self) -> bool {
        self.progress.yeniden_baslat || self.before.as_ref().is_some_and(|b| b.wants_restart())
    }

    fn shown(&self, l: &Line) -> bool {
        !self.deleted.contains(&l.text)
    }

    pub fn warnings(&self) -> Vec<&Line> {
        self.progress.uyarilar.iter().filter(|l| self.shown(l)).collect()
    }

    pub fn advice(&self) -> Vec<&Line> {
        self.progress.oneriler.iter().filter(|l| self.shown(l)).collect()
    }

    pub fn rest(&self) -> Vec<&Line> {
        let again = |l: &Line| self.progress.uyarilar.iter().chain(&self.progress.oneriler).any(|f| f.text == l.text);
        self.left.iter().filter(|l| self.shown(l) && !again(l)).collect()
    }

    pub fn found(&self) -> Vec<&Line> {
        [self.warnings(), self.advice(), self.rest()].concat()
    }

    pub fn counts(&self) -> Counts {
        Counts { warnings: self.warnings().len() as u32, advice: self.advice().len() as u32, ..self.progress.counts() }
    }

    pub fn mendable(&self) -> Vec<&'static str> {
        mend::all(self.found(), &self.progress.adimlar)
    }

    fn delete(&mut self, texts: &[String]) -> (Vec<Line>, bool) {
        let (off, on): (Vec<Line>, Vec<Line>) = self.found().into_iter().cloned().partition(|l| texts.contains(&l.text));
        self.deleted.extend(off.iter().map(|l| l.text.clone()));
        (off, on.iter().any(|l| l.at > 0))
    }

    pub fn active(&self) -> bool {
        matches!(self.stage, Stage::Asking | Stage::Running | Stage::Counting(_))
    }

    pub fn fraction(&self) -> f32 {
        let all = self.progress.adimlar.len();
        if all == 0 || self.progress.adim == 0 {
            return 0.0;
        }
        if !matches!(self.stage, Stage::Running) {
            return 1.0;
        }
        ((self.progress.adim - 1) as f32 + self.percent.map_or(0.0, |p| p as f32 / 100.0)) / all as f32
    }
}

static RUN: LazyLock<Mutex<Run>> = LazyLock::new(Mutex::default);

fn lock() -> std::sync::MutexGuard<'static, Run> {
    RUN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now() -> Run {
    lock().clone()
}

#[cfg(test)]
pub fn pretend(run: Run) {
    *lock() = run;
}

const LOOK: Duration = Duration::from_millis(600);

fn stop_file() -> PathBuf {
    crate::config::data_dir().join("bakim-dur")
}

pub fn mend(jobs: Vec<&'static str>, tx: EventSender) {
    start(jobs, End::On, mend::SLUG, tx);
}

pub fn start(jobs: Vec<&'static str>, end: End, slug: &str, tx: EventSender) {
    {
        let mut run = lock();
        if run.active() || jobs.is_empty() {
            return;
        }
        let was = std::mem::take(&mut *run);
        let fix = slug == mend::SLUG && was.stage == Stage::Over;
        let left = if fix { mend::still_open(was.found(), &was.progress.adimlar, &jobs) } else { Vec::new() };
        *run = Run { stage: Stage::Asking, before: fix.then(|| Box::new(was)), left, ..Run::default() };
    }
    tell(&tx, News::Run);
    let order = Order { jobs, end, slug: slug.into(), lang: i18n::current(), stop: stop_file() };
    crate::net::spawn("upkeep", move || {
        let _ = std::fs::remove_file(&order.stop);
        let begun = chrono::Local::now().timestamp();
        match as_admin(&order) {
            Ok(process) => {
                history::set_wants_desktop(true);
                let code = follow(Some(process), begun, &tx);
                unsafe {
                    let _ = CloseHandle(process);
                }
                if code == helper::RUNS_ALREADY && busy() {
                    follow(None, 0, &tx);
                }
            }
            Err(why) => {
                refuse(why);
                tell(&tx, News::Run);
            }
        }
    });
}

fn refuse(why: String) {
    let mut run = lock();
    *run = match run.before.take() {
        Some(was) => Run { note: why, ..*was },
        None => Run { stage: Stage::Refused(why), ..Run::default() },
    };
}

pub fn resume(tx: &EventSender) {
    if lock().active() {
        return;
    }
    let tx = tx.clone();
    crate::net::spawn("upkeep", move || {
        if busy() {
            follow(None, 0, &tx);
            return;
        }
        let Some(p) = read() else { return };
        if p.durum != "calisiyor" {
            if history::wants_desktop() {
                on_desktop(&p);
            }
        } else if !history::last().knows(p.basladi) {
            *lock() = Run { stage: Stage::Broken, progress: p, ..Run::default() };
            tell(&tx, News::Run);
        }
    });
}

pub fn stop() {
    let mut run = lock();
    if run.active() && std::fs::write(stop_file(), "").is_ok() {
        run.stopping = true;
    }
}

pub fn delete(texts: &[String]) {
    let mut run = lock();
    if run.deleted.is_empty() {
        run.gone = gone::now();
    }
    let (off, records) = run.delete(texts);
    gone::delete(&off, records, run.progress.rapor.as_ref(), run.counts());
}

pub fn put_back(all: bool) {
    let mut run = lock();
    let was = std::mem::take(&mut run.gone);
    run.deleted.clear();
    gone::put_back(if all { gone::Gone::default() } else { was });
}

pub fn dismiss() {
    let seen = {
        let mut run = lock();
        if run.active() {
            return;
        }
        std::mem::take(&mut *run)
    };
    if seen.stage == Stage::Broken {
        history::seen(seen.progress.basladi);
    }
}

fn tell(tx: &EventSender, news: News) {
    tx.send(AppEvent::Upkeep(news));
}

fn as_admin(order: &Order) -> Result<HANDLE, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (file, args) = (HSTRING::from(exe.as_path()), HSTRING::from(order.arguments()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) if !info.hProcess.is_invalid() => Ok(info.hProcess),
        Ok(()) => Err(tr("Windows couldn't start the maintenance.").into()),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Err(tr("Permission wasn't given; nothing was done.").into()),
        Err(e) => Err(trf("Windows couldn't start the maintenance: {}", &[&e.message()])),
    }
}

pub fn busy() -> bool {
    match std::fs::OpenOptions::new().read(true).open(folder().join("adareva-bakim.kilit")) {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32),
    }
}

pub fn at_work() -> bool {
    read().is_some_and(|p| p.durum == "calisiyor")
}

fn read() -> Option<Progress> {
    parse(&std::fs::read(folder().join("adareva-durum.json")).ok()?)
}

fn parse(json: &[u8]) -> Option<Progress> {
    serde_json::from_slice(json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json)).ok()
}

fn follow(process: Option<HANDLE>, begun: i64, tx: &EventSender) -> i32 {
    let mut counting = false;
    loop {
        let over = match process {
            Some(p) => (unsafe { WaitForSingleObject(p, LOOK.as_millis() as u32) }) != WAIT_TIMEOUT,
            None => {
                std::thread::sleep(LOOK);
                !busy()
            }
        };
        let code = process.filter(|_| over).map_or(helper::DONE, |p| {
            let mut code = 1u32;
            unsafe {
                let _ = GetExitCodeProcess(p, &mut code);
            }
            code as i32
        });
        if over && code == helper::RUNS_ALREADY {
            return code;
        }
        let progress = read().filter(|p| p.basladi + 2 >= begun);
        let percent = progress.as_ref().filter(|p| p.yuzdeli && !over).and_then(percent_now);
        let (changed, stage, progress) = {
            let mut run = lock();
            let next = Run { stage: stage_of(progress.as_ref(), over, code), percent, progress: progress.unwrap_or_default(), ..run.clone() };
            let changed = next != *run;
            *run = next.clone();
            (changed, next.stage, next.progress)
        };
        if over {
            let _ = std::fs::remove_file(stop_file());
            facts::forget();
            history::track();
            gone::heard(&progress);
            on_desktop(&progress);
            let (title, detail, trouble) = ending(&stage, &progress);
            if let Stage::Refused(why) = stage {
                refuse(why);
            } else if progress.durduruldu {
                let mut run = lock();
                if let Some(was) = &run.before {
                    run.left = was.found().into_iter().cloned().collect();
                }
            }
            tell(tx, News::Ended { title, detail, trouble });
            return code;
        }
        if matches!(stage, Stage::Counting(_)) && !counting {
            counting = true;
            on_desktop(&progress);
            tell(tx, News::Counting);
        }
        if changed {
            tell(tx, News::Run);
        }
    }
}

fn on_desktop(p: &Progress) {
    history::set_wants_desktop(false);
    let report = Path::new(&p.rapor);
    if !history::is_text(report) {
        return;
    }
    let name = if i18n::current() == Lang::Tr { "Bakım Sonucu.txt" } else { "Maintenance Result.txt" };
    let done = known(&FOLDERID_Desktop).map(|desktop| in_place_of(&desktop.join(name), report));
    if let Some(Err(e)) = done {
        crate::log::debug(&format!("upkeep: the desktop: {e}"));
    }
}

fn in_place_of(to: &Path, from: &Path) -> std::io::Result<()> {
    let text = std::fs::read(from)?;
    match std::fs::remove_file(to) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::OpenOptions::new().write(true).create_new(true).open(to)?.write_all(&text)
}

fn stage_of(p: Option<&Progress>, over: bool, code: i32) -> Stage {
    match p {
        None if over => Stage::Refused(match code {
            helper::DONE => tr("The maintenance ended before it began.").into(),
            c => trf("The maintenance couldn't start (code {}). PowerShell may be blocked on this PC.", &[&c]),
        }),
        None => Stage::Asking,
        Some(p) if matches!(p.durum.as_str(), "bitti" | "hata") => Stage::Over,
        Some(_) if over => Stage::Broken,
        Some(p) if p.durum == "sayiyor" => Stage::Counting(p.kalan.max(0)),
        Some(_) => Stage::Running,
    }
}

fn ending(stage: &Stage, p: &Progress) -> (String, String, bool) {
    match stage {
        Stage::Over if !p.hata.is_empty() => (tr("The maintenance ended with an error").into(), p.hata.clone(), true),
        Stage::Over if p.durduruldu => (tr("The maintenance was stopped").into(), p.counts().words(), false),
        Stage::Over if p.yeniden_baslat && p.bitis != "kapat" => (trf("{} is done", &[&p.name()]), format!("{} · {}", p.counts().words(), tr("A restart is needed")), false),
        Stage::Over => (trf("{} is done", &[&p.name()]), p.counts().words(), false),
        Stage::Refused(why) => (tr("The maintenance didn't start").into(), why.clone(), true),
        _ => (tr("The maintenance was broken off").into(), p.step().into(), true),
    }
}

fn percent_now(p: &Progress) -> Option<u8> {
    const TAIL: u64 = 4096;
    let mut f = std::fs::File::open(helper::output_file()).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(p.cikti_basi.max(len.saturating_sub(TAIL)))).ok()?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).ok()?;
    last_percent(&tail)
}

fn last_percent(output: &[u8]) -> Option<u8> {
    let s: Vec<u8> = output.iter().copied().filter(|b| *b != 0).collect();
    let number = |digits: &[u8]| std::str::from_utf8(digits).ok()?.parse::<f32>().ok().filter(|v| *v <= 100.0).map(|v| v as u8);
    let part = |b: &u8| b.is_ascii_digit() || matches!(b, b'.' | b',');
    (0..s.len()).rev().filter(|i| s[*i] == b'%').find_map(|i| {
        let before = s[..i].iter().rev().skip_while(|b| **b == b' ').take_while(|b| part(b)).count();
        let end = s[..i].iter().rposition(|b| *b != b' ').map_or(0, |e| e + 1);
        let text: Vec<u8> = s[end.saturating_sub(before)..end].iter().map(|b| if *b == b',' { b'.' } else { *b }).collect();
        number(&text).or_else(|| {
            let after: Vec<u8> = s[i + 1..].iter().copied().take_while(|b| b.is_ascii_digit()).collect();
            number(&after)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_script_writes_is_understood() {
        let json = "\u{feff}{\"durum\":\"calisiyor\",\"ad\":\"tam-bakim\",\"basladi\":1766500000,\"bitti\":0,\"adimlar\":[\"Geçici dosyalar\",\"Disk Temizleme\"],\"adim\":2,\"adimBasi\":1766500100,\"yuzdeli\":false,\"ciktiBasi\":120,\"satir\":\"x\",\"kalan\":-1,\"bitis\":\"kapat\",\"bitisNotu\":\"\",\"durduruldu\":false,\"yenidenBaslat\":true,\"acilan\":1024,\"klasor\":\"C:\\\\BakimRaporlari\\\\x\",\"rapor\":\"\",\"hata\":\"\",\"yapilanlar\":[\"a\"],\"uyarilar\":[],\"oneriler\":[\"b\",{\"metin\":\"c\",\"zaman\":1766000000,\"ad\":\"x\",\"is\":\"cokme\"}],\"isler\":[\"cokme\"],\"gizlenen\":[]}";
        let p = parse(json.as_bytes()).unwrap();
        assert_eq!((p.name(), p.step(), p.adim_basi, p.cikti_basi), ("Full maintenance", "Disk Temizleme", 1766500100, 120));
        assert_eq!((p.yeniden_baslat, p.klasor.as_str(), p.kalan), (true, r"C:\BakimRaporlari\x", -1));
        assert_eq!(p.counts().words(), "Done: 1 · Advice: 2");
        assert_eq!(p.oneriler, [Line { text: "b".into(), ..Line::default() }, Line { text: "c".into(), at: 1766000000, key: "x".into(), job: "cokme".into() }]);
        assert!(parse(b"{\"durum\":\"calis").is_none(), "half a file isn't taken");
        crate::bent::text(json, 3000, |t| {
            let Some(p) = parse(t.as_bytes()) else { return };
            let r = Run { stage: stage_of(Some(&p), false, 0), progress: p, ..Run::default() };
            let _ = (r.fraction(), r.counts(), r.report(), r.mendable(), ending(&r.stage, &r.progress));
        });
        let run = Run { stage: Stage::Running, percent: Some(50), progress: p, ..Run::default() };
        assert_eq!(run.fraction(), 0.75);
        assert_eq!(Run { stage: Stage::Over, ..run }.fraction(), 1.0);
    }

    #[test]
    fn a_report_takes_the_place_of_the_last_one_and_isnt_written_into_it() {
        let dir = std::env::temp_dir().join(format!("adareva-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (report, desktop, other) = (dir.join("a.txt"), dir.join("Bakım Sonucu.txt"), dir.join("other.ini"));
        std::fs::write(&report, "new").unwrap();
        in_place_of(&desktop, &report).unwrap();
        assert_eq!(std::fs::read_to_string(&desktop).unwrap(), "new");
        std::fs::write(&other, "important").unwrap();
        std::fs::remove_file(&desktop).unwrap();
        std::fs::hard_link(&other, &desktop).unwrap();
        in_place_of(&desktop, &report).unwrap();
        assert_eq!((std::fs::read_to_string(&desktop).unwrap().as_str(), std::fs::read_to_string(&other).unwrap().as_str()), ("new", "important"));
        assert!(in_place_of(&desktop, &dir.join("none.txt")).is_err() && desktop.exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!history::is_text(Path::new("")) && !history::is_text(Path::new(r"C:\Users\ada\x.txt")) && !history::is_text(Path::new(r"C:\BakimRaporlari\..\x.txt")));
    }

    #[test]
    fn every_name_the_script_writes_is_read() {
        let script = include_str!("bakim/adareva.ps1");
        let list = script.split("$durum = [ordered]@{").nth(1).unwrap().split("\n    }").next().unwrap();
        let written: Vec<&str> = list.lines().filter_map(|l| l.split('=').next().map(str::trim).filter(|k| !k.is_empty())).collect();
        let read = serde_json::to_value(Names::default()).unwrap();
        let mut known: Vec<&str> = read.as_object().unwrap().keys().map(String::as_str).collect();
        let mut written_sorted = written.clone();
        known.sort();
        written_sorted.sort();
        assert_eq!(written_sorted, known);
    }

    #[derive(Default, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    #[rustfmt::skip]
    struct Names {
        durum: (), ad: (), basladi: (), bitti: (), adimlar: (), adim: (), adim_basi: (), yuzdeli: (), cikti_basi: (), satir: (), kalan: (),
        bitis: (), bitis_notu: (), durduruldu: (), yeniden_baslat: (), acilan: (), klasor: (), rapor: (), hata: (), yapilanlar: (), uyarilar: (), oneriler: (),
        isler: (), gizlenen: (),
    }

    fn line(text: &str, at: i64) -> Line {
        Line { text: text.into(), at, key: text.into(), job: "cokme".into() }
    }

    #[test]
    fn deleted_lines_are_gone_from_all_that_tells_of_the_result() {
        let mut r = Run { stage: Stage::Over, progress: Progress { yapilanlar: vec!["a".into()], uyarilar: vec![line("mavi ekran", 50), line("Arka planda sürekli oyun kaydı açık.", 0)], oneriler: vec![line("b", 0)], ..Progress::default() }, left: vec![line("kapanma", 40), line("b", 0)], ..Run::default() };
        let texts = |l: Vec<&Line>| l.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(r.found()), ["mavi ekran", "Arka planda sürekli oyun kaydı açık.", "b", "kapanma"], "what it says again is there once");
        assert_eq!((r.mendable(), r.counts().words()), (vec!["kayit"], "Done: 1 · Warnings: 2 · Advice: 1".into()));
        let (off, records) = r.delete(&["mavi ekran".into(), "Arka planda sürekli oyun kaydı açık.".into()]);
        assert_eq!((off.len(), records), (2, true), "the shutdowns are records too");
        assert_eq!((texts(r.found()), r.mendable().len(), r.counts().words()), (vec!["b".into(), "kapanma".into()], 0, "Done: 1 · Advice: 1".into()));
        assert_eq!(mend::still_open(r.found(), &[], &["dokum"]).len(), 2);
        let (off, records) = r.delete(&["kapanma".into(), "mavi ekran".into()]);
        assert_eq!((off, records), (vec![line("kapanma", 40)], false));
    }

    #[test]
    fn a_fix_that_doesnt_begin_leaves_the_result_as_it_was() {
        let result = Run { stage: Stage::Over, progress: Progress { uyarilar: vec![line("Arka planda sürekli oyun kaydı açık.", 0), line("x", 0)], yeniden_baslat: true, rapor: folder().join("r.txt").to_string_lossy().into(), ..Progress::default() }, ..Run::default() };
        assert_eq!(result.mendable(), ["kayit"]);
        assert_eq!(result.report(), Some(folder().join("r.txt")));
        assert_eq!(Run { progress: Progress { rapor: r"C:\Users\x\r.exe".into(), ..Progress::default() }, ..result.clone() }.report(), None);
        let asking = Run { stage: Stage::Asking, before: Some(Box::new(result.clone())), ..Run::default() };
        assert!(asking.wants_restart() && asking.report().is_none());
        pretend(asking);
        refuse("izin yok".into());
        assert_eq!(now(), Run { note: "izin yok".into(), ..result });
        pretend(Run { stage: Stage::Asking, ..Run::default() });
        refuse("izin yok".into());
        assert_eq!(now().stage, Stage::Refused("izin yok".into()));
        pretend(Run::default());
        let broken = Run { stage: Stage::Broken, progress: Progress { klasor: folder().join("k").to_string_lossy().into(), ..Progress::default() }, ..Run::default() };
        assert!(broken.report().unwrap().ends_with("k/islem-gunlugu.txt"));
    }

    #[test]
    fn a_run_goes_from_asking_to_its_end() {
        let p = |durum: &str| Progress { durum: durum.into(), kalan: 90, adimlar: vec!["Virüs taraması".into()], adim: 1, ..Progress::default() };
        assert_eq!(stage_of(None, false, 0), Stage::Asking);
        assert_eq!(stage_of(Some(&p("calisiyor")), false, 0), Stage::Running);
        assert_eq!(stage_of(Some(&p("sayiyor")), false, 0), Stage::Counting(90));
        assert_eq!(stage_of(Some(&p("bitti")), true, 0), Stage::Over);
        assert_eq!(stage_of(Some(&p("calisiyor")), true, 1), Stage::Broken);
        assert!(matches!(stage_of(None, true, 6), Stage::Refused(w) if w.contains("(code 6)")));
        assert_eq!(ending(&Stage::Broken, &p("calisiyor")), ("The maintenance was broken off".into(), "Virüs taraması".into(), true));
        let done = Progress { ad: "hizli-temizlik".into(), yapilanlar: vec!["a".into(), "b".into()], yeniden_baslat: true, ..p("bitti") };
        assert_eq!(ending(&Stage::Over, &done).1, "Done: 2 · A restart is needed");
        assert_eq!(ending(&Stage::Over, &Progress { bitis: "kapat".into(), ..done }).1, "Done: 2");
    }

    #[test]
    fn percentages_are_found_however_they_are_written() {
        assert_eq!(last_percent(b"[====   5.0%   ]\r[=====  45.3% ====  ]"), Some(45));
        assert_eq!(last_percent("Doğrulama %7 tamamlandı.\rDoğrulama %62 tamamlandı.".as_bytes()), Some(62));
        let sfc: Vec<u8> = "Verification 88% complete.".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(last_percent(&sfc), Some(88));
        assert_eq!(last_percent(b"Progress: 1024 of 4096 done; Stage:  50%; Total: 12%; ETA: 0:01"), Some(12));
        assert_eq!(last_percent("[====  50,5 % ]".as_bytes()), Some(50));
        assert_eq!(last_percent(b"nothing"), None);
        assert_eq!(last_percent(b"999%"), None);
    }
}

#[cfg(test)]
mod whole {
    use super::*;
    use std::os::windows::io::IntoRawHandle;
    use std::sync::mpsc::Receiver;
    use std::time::Instant;
    use windows::Win32::Foundation::HWND;

    fn helper(end: End) -> (HANDLE, i64) {
        let _ = std::fs::remove_file(stop_file());
        let order = Order { jobs: vec!["gecici", "dism"], end, slug: "tam-bakim".into(), lang: crate::i18n::Lang::Tr, stop: stop_file() };
        let begun = chrono::Local::now().timestamp();
        let args: Vec<String> = order.arguments().splitn(6, ' ').map(|a| a.trim_matches('"').to_string()).collect();
        let mut run = std::process::Command::new(std::env::var("NP_ADAREVA_EXE").unwrap());
        run.env("COR_ENABLE_PROFILING", "1").env("COR_PROFILER_PATH", r"C:\kotu\k.dll").env("windir", r"C:\kotu");
        let child = run.args(args).spawn().unwrap();
        (HANDLE(child.into_raw_handle()), begun)
    }

    fn news(rx: &Receiver<AppEvent>) -> Vec<News> {
        rx.try_iter().filter_map(|e| if let AppEvent::Upkeep(n) = e { Some(n) } else { None }).collect()
    }

    fn followed(end: End, mut each: impl FnMut(&Run) + Send) -> (i32, Vec<News>) {
        let (tx, rx) = EventSender::new(HWND::default());
        *lock() = Run { stage: Stage::Asking, ..Run::default() };
        let (process, begun) = helper(end);
        let p = process.0 as usize;
        let code = std::thread::scope(|s| {
            let t = s.spawn(move || follow(Some(HANDLE(p as *mut _)), begun, &tx));
            let until = Instant::now() + Duration::from_secs(60);
            while !t.is_finished() && Instant::now() < until {
                each(&now());
                std::thread::sleep(Duration::from_millis(100));
            }
            t.join().unwrap()
        });
        (code, news(&rx))
    }

    #[test]
    #[ignore = "needs wine.sh"]
    fn a_whole_run_is_followed() {
        let mut seen = Vec::new();
        let (code, news) = followed(End::On, |r| {
            if seen.last() != Some(&(r.stage.clone(), r.progress.adim, r.percent)) {
                seen.push((r.stage.clone(), r.progress.adim, r.percent));
            }
        });
        assert_eq!(code, helper::DONE, "{seen:?}");
        assert_eq!(seen[0].0, Stage::Asking);
        assert!(seen.contains(&(Stage::Running, 1, None)) && seen.contains(&(Stage::Running, 2, None)) && seen.contains(&(Stage::Running, 2, Some(45))), "{seen:?}");
        assert!(!seen.iter().any(|s| s.2 == Some(99)), "an earlier step's percentage");
        assert_eq!(now().stage, Stage::Over);
        assert!(matches!(news.last(), Some(News::Ended { title, trouble: false, .. }) if title == "Full maintenance is done"), "{news:?}");
        let left: Vec<_> = std::fs::read_dir(r"C:\windows\Temp").unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("adareva-bakim-")).collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(!busy());
        let desktop = known(&FOLDERID_Desktop).unwrap();
        let there = ["Bakım Sonucu.txt", "Maintenance Result.txt"].map(|n| std::fs::read_to_string(desktop.join(n)).unwrap_or_default());
        assert!(there.contains(&"deneme raporu".to_string()) && !history::wants_desktop(), "{there:?}");
    }

    #[test]
    #[ignore = "needs wine.sh"]
    fn it_can_be_stopped_and_a_second_doesnt_begin() {
        let mut second = None;
        let mut resumed = false;
        let (code, news) = followed(End::On, |r| {
            if r.stage == Stage::Running && r.progress.adim == 2 && second.is_none() {
                assert!(busy());
                let (p, _) = helper(End::On);
                unsafe {
                    WaitForSingleObject(p, 20_000);
                    let mut c = 0;
                    GetExitCodeProcess(p, &mut c).unwrap();
                    second = Some(c as i32);
                }
                resumed = read().is_some();
                stop();
            }
        });
        assert_eq!((code, second, resumed), (helper::DONE, Some(helper::RUNS_ALREADY), true));
        let r = now();
        assert!(r.progress.durduruldu && r.stopping, "{r:?}");
        assert!(matches!(news.last(), Some(News::Ended { title, .. }) if title == "The maintenance was stopped"), "{news:?}");
        assert!(!stop_file().exists());
    }

    #[test]
    #[ignore = "needs wine.sh"]
    fn it_counts_down_and_says_so_once() {
        let mut least = i32::MAX;
        let (_, news) = followed(End::Off, |r| {
            if let Stage::Counting(s) = r.stage {
                least = least.min(s);
            }
        });
        assert!(least <= 117, "{least}");
        assert_eq!(news.iter().filter(|n| matches!(n, News::Counting)).count(), 1);
    }
}
