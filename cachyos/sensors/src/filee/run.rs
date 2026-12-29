use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};

use super::formats::{Format, Pack};
use super::tasks::Task;
use super::{engine, formats};
use crate::dil;
use crate::tn;
use crate::t;
use crate::jobs::{self, Progress};

const FAILED: &str = tn!("Bu dosya dönüştürülemedi");

fn cannot(what: &'static str, e: impl std::fmt::Display) -> String {
    crate::log(&format!("filee: {what}: {e}"));
    dil::word(what).to_string()
}

fn cli(program: &Path, args: Vec<OsString>, scratch: Option<&Path>) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args).env("FILEE_DATA_DIR", engine::own_data()).env("DOTNET_EnableDiagnostics", "0");
    if let Some(d) = scratch {
        cmd.env("TMPDIR", d);
    }
    if let Some(home) = program.parent().filter(|p| p.is_dir()) {
        cmd.current_dir(home);
    }
    cmd
}

fn words(all: &[&str]) -> Vec<OsString> {
    all.iter().map(OsString::from).collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub now: Vec<String>,
    pub later: Vec<(String, Vec<String>)>,
}

impl Answer {
    pub fn read(v: &Value) -> Option<Answer> {
        let now = strings(v.get("targets")?);
        let needs = v.get("needsEngines");
        let later = strings(&v["withEngines"]).into_iter().map(|t| (t.clone(), needs.map(|n| strings(&n[&t])).unwrap_or_default())).collect();
        Some(Answer { now, later })
    }

    fn write(&self) -> Value {
        let needs: serde_json::Map<String, Value> = self.later.iter().map(|(t, p)| (t.clone(), json!(p))).collect();
        json!({"targets": self.now, "withEngines": self.later.iter().map(|(t, _)| t).collect::<Vec<_>>(), "needsEngines": needs})
    }
}

#[derive(Default)]
struct Known {
    here: String,
    answers: HashMap<String, Answer>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn answers_file() -> PathBuf {
    engine::home().join(format!("bicimler-{}.json", engine::VERSION))
}

fn read_known(text: &str) -> Option<Known> {
    let v: Value = serde_json::from_str(text).ok()?;
    let answers = v.get("yanitlar")?.as_object()?.iter().filter_map(|(id, a)| Some((id.clone(), Answer::read(a)?))).collect();
    Some(Known { here: v.get(t!("var"))?.as_str()?.to_string(), answers })
}

fn answers() -> MutexGuard<'static, Option<Known>> {
    let mut all = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let here = formats::here();
    if all.is_none() {
        *all = std::fs::read_to_string(answers_file()).ok().as_deref().and_then(read_known);
    }
    if all.as_ref().is_none_or(|k| k.here != here) {
        *all = Some(Known { here, ..Known::default() });
    }
    all
}

pub fn known(from: &Format) -> Option<Answer> {
    answers().as_ref().and_then(|k| k.answers.get(from.id).cloned())
}

fn learn(id: &str, a: Answer) {
    let mut all = answers();
    let Some(k) = all.as_mut() else { return };
    k.answers.insert(id.to_string(), a);
    let kept: serde_json::Map<String, Value> = k.answers.iter().map(|(id, a)| (id.clone(), a.write())).collect();
    let file = answers_file();
    let new = file.with_extension("yeni");
    if let Err(e) = std::fs::write(&new, json!({"var": k.here, "yanitlar": kept}).to_string()).and_then(|_| std::fs::rename(&new, &file)) {
        crate::log(&format!("filee: answers not kept: {e}"));
    }
}

fn forget() {
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_file(answers_file());
}

static ASKING: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

fn asking() -> MutexGuard<'static, Vec<&'static str>> {
    ASKING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_asked(formats: &[&'static Format]) -> bool {
    let on = asking();
    formats.iter().any(|f| on.contains(&f.id))
}

pub fn ask(about: &[&'static Format]) {
    if !engine::ready() {
        return;
    }
    let new: Vec<&'static Format> = {
        let unknown: Vec<_> = about.iter().copied().filter(|f| known(f).is_none()).collect();
        let mut on = asking();
        let new: Vec<_> = unknown.into_iter().filter(|f| !on.contains(&f.id)).collect();
        on.extend(new.iter().map(|f| f.id));
        new
    };
    if new.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().name("filee-ask".into()).spawn(move || {
        for f in new {
            let cmd = cli(&engine::program(), words(&["formats", f.id, "--json"]), None);
            match jobs::run_lines(cmd, &Progress::quiet(), Duration::from_secs(60), &mut |_| {}) {
                Ok(said) => match serde_json::from_str::<Value>(&said.out).ok().as_ref().and_then(Answer::read) {
                    Some(a) => learn(f.id, a),
                    None => crate::log(&format!("filee: no answer about {}: {}", f.id, said.errors)),
                },
                Err(e) => crate::log(&format!("filee: {e}")),
            }
            asking().retain(|id| *id != f.id);
        }
    });
}

pub fn ask_usual() {
    const USUAL: [&str; 24] = [
        "jpg", "png", "pdf", "mp4", "docx", "webp", "heic", "mkv", "mp3", "xlsx", "zip", "gif", "txt", "pptx", "wav", "mov", "m4a", "flac", "rar", "svg", "doc", "epub", "7z", "bmp",
    ];
    ask(&USUAL.iter().filter_map(|id| formats::by_id(id)).collect::<Vec<_>>());
}

pub fn get_pack(pack: &Pack, mb: u32, progress: &Progress) -> Result<(), String> {
    progress.say(&t!("{} indiriliyor, yalnız bu seferlik ({} MB)", pack.name, mb));
    let cmd = cli(&engine::program(), words(&["engines", "install", pack.id, "--json"]), None);
    let said = jobs::run_lines(cmd, progress, Duration::from_secs(3 * 3600), &mut |l| {
        if let Some(p) = fraction(l) {
            progress.set(p);
        }
    })?;
    let v: Value = serde_json::from_str(&said.out).unwrap_or_default();
    if matches!(v["state"].as_str(), Some("installed" | "skipped")) {
        forget();
        return Ok(());
    }
    let why = v["error"].as_str().unwrap_or(&said.errors).to_string();
    crate::log(&format!("filee: {} not fetched: {why}", pack.id));
    Err(t!("{} indirilemedi. İnternet bağlantısını denetleyip yeniden deneyin.", pack.name))
}

fn fraction(line: &str) -> Option<f64> {
    let v: Value = serde_json::from_str(line).ok()?;
    v["fraction"].as_f64().map(|f| f.clamp(0.0, 1.0))
}

#[derive(Debug, Default, PartialEq)]
pub struct Became {
    pub source: PathBuf,
    pub made: Vec<PathBuf>,
    pub why: Option<&'static str>,
    pub needs: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    To(&'static Format),
    Recipe(&'static str),
    Task(&'static Task),
}

fn arguments(files: &[PathBuf], how: How, out: &Path) -> Vec<OsString> {
    let mut a = words(&["convert"]);
    a.extend(files.iter().map(OsString::from));
    match how {
        How::To(f) => a.extend(words(&["--to", f.id])),
        How::Recipe(id) => a.extend(words(&["--preset", id])),
        How::Task(t) => a.extend(words(&["--preset", t.recipe()])),
    }
    a.extend([OsString::from("--output"), out.into(), "--json".into()]);
    a
}

struct Watch {
    of: usize,
    done: usize,
    going: HashMap<String, f64>,
}

impl Watch {
    fn hear(&mut self, line: &str) -> Option<f64> {
        let v: Value = serde_json::from_str(line).ok()?;
        let source = v["source"].as_str()?.to_string();
        match v["event"].as_str()? {
            "progress" => {
                self.going.insert(source, v["fraction"].as_f64()?.clamp(0.0, 1.0));
            }
            "file" => {
                self.going.remove(&source);
                self.done += 1;
            }
            _ => return None,
        }
        Some(((self.done as f64 + self.going.values().sum::<f64>()) / self.of.max(1) as f64).min(1.0))
    }
}

fn trouble(key: &str) -> &'static str {
    if key.contains("password") || key.contains("encrypt") || key.contains("scrambled") {
        return t!("Bu dosyanın parolası var");
    }
    match key {
        "error.empty_file" => t!("Bu dosya boş"),
        "error.no_black_bars" => t!("Bu videoda siyah şerit yok"),
        "error.no_transparency" => t!("Bu resimde boş kenar yok"),
        "error.no_audio" => t!("Bu dosyada ses yok"),
        "error.no_route" | "error.unsupported_source" => t!("Bu dosya o biçime çevrilemiyor"),
        "error.pdf_no_tables" | "error.document_no_tables" => t!("Bu dosyada tablo yok"),
        k if k.contains("not_enough_space") => t!("Diskte yer yok"),
        _ => dil::word(FAILED),
    }
}

fn files_of(json: &str) -> Option<Vec<Became>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let one = |f: &Value| {
        let made: Vec<PathBuf> = strings(&f["outputs"]).into_iter().map(PathBuf::from).collect();
        let done = f["state"].as_str() == Some("done");
        let why = (made.is_empty() && !done).then(|| trouble(f["errorKey"].as_str().unwrap_or_default()));
        if let Some(e) = f["error"].as_str() {
            crate::log(&format!("filee: {e} ({})", f["errorKey"].as_str().unwrap_or("-")));
        }
        Became { source: f["source"].as_str().unwrap_or_default().into(), made, why, needs: strings(&f["needsEngines"]) }
    };
    Some(v.get("files")?.as_array()?.iter().map(one).collect())
}

pub fn convert(program: &Path, files: &[PathBuf], how: How, out: &Path, scratch: &Path, progress: &Progress, part: &dyn Fn(f64)) -> Result<Vec<Became>, String> {
    let mut watch = Watch { of: files.len(), done: 0, going: HashMap::new() };
    let cmd = cli(program, arguments(files, how, out), Some(scratch));
    let said = jobs::run_lines(cmd, progress, Duration::from_secs(12 * 3600), &mut |l| {
        if let Some(p) = watch.hear(l) {
            part(p);
        }
    })
    .map_err(|e| if progress.stopped() { e } else { cannot(FAILED, e) })?;
    files_of(&said.out).ok_or_else(|| {
        let error = serde_json::from_str::<Value>(&said.out).ok().and_then(|v| v["error"].as_str().map(String::from));
        cannot(FAILED, error.unwrap_or(said.errors))
    })
}

pub fn version() -> Result<String, String> {
    let said = jobs::run_lines(cli(&engine::program(), words(&["version"]), None), &Progress::quiet(), Duration::from_secs(60), &mut |_| {})?;
    if said.ok { Ok(said.out.trim().to_string()) } else { Err(said.errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn what_a_format_can_become_is_read_with_what_is_missing() {
        let text = r#"{ "id": "md", "name": "Markdown", "category": "text", "extensions": ["md", "markdown"], "writable": true,
             "targets": ["pdf", "docx"], "withEngines": ["pptx", "odt"], "needsEngines": { "pptx": ["pandoc"], "odt": ["pandoc", "libreoffice"] } }"#;
        let a = Answer::read(&serde_json::from_str(text).unwrap()).unwrap();
        assert_eq!(a.now, ["pdf", "docx"]);
        assert_eq!(a.later, [("pptx".to_string(), vec!["pandoc".to_string()]), ("odt".into(), vec!["pandoc".into(), "libreoffice".into()])]);
        assert_eq!(Answer::read(&a.write()), Some(a.clone()), "kept and read again");
        assert_eq!(Answer::read(&json!({"error": "unknown format 'x'."})), None);
        let kept = json!({"var": "ffmpeg", "yanitlar": {"md": a.write(), "bozuk": 3}}).to_string();
        let k = read_known(&kept).unwrap();
        assert_eq!((k.here.as_str(), k.answers.len()), ("ffmpeg", 1));
        assert!(read_known("{").is_none());
    }

    #[test]
    fn it_is_asked_for_json_and_a_folder_of_its_own() {
        let png = formats::by_id("png").unwrap();
        let a = arguments(&p(&["/a/a b.webp"]), How::To(png), Path::new("/iş"));
        assert_eq!(a, words(&["convert", "/a/a b.webp", "--to", "png", "--output", "/iş", "--json"]));
        let m = arguments(&p(&["a.pdf", "b.pdf"]), How::Recipe("merge-pdf"), Path::new("o"));
        assert_eq!(m[3..5], words(&["--preset", "merge-pdf"])[..]);
    }

    #[test]
    fn how_far_it_is_counts_the_files_going_on_and_those_done() {
        let mut w = Watch { of: 4, done: 0, going: HashMap::new() };
        assert_eq!(w.hear(r#"{"event":"progress","source":"/a.mkv","fraction":0.5}"#), Some(0.125));
        assert_eq!(w.hear(r#"{"event":"progress","source":"/b.mkv","fraction":0.5}"#), Some(0.25));
        assert_eq!(w.hear(r#"{"event":"file","source":"/a.mkv","state":"done","outputs":["/o/a.mp4"]}"#), Some(0.375));
        assert_eq!(w.hear("warning: something"), None);
        assert_eq!(fraction(r#"{"id":"pandoc","stage":"downloading","fraction":0.4211,"bytesDone":1,"bytesTotal":2}"#), Some(0.4211));
    }

    #[test]
    fn what_became_of_each_file_is_read() {
        let f = files_of(
            r#"{ "preset": "MP4", "target": "mp4", "converted": 1, "skipped": 0, "failed": 2, "files": [
                 { "source": "/v/a.mkv", "state": "done", "outputs": ["/o/a.mp4"] },
                 { "source": "/v/b.mkv", "state": "failed", "outputs": [], "error": "No engine can do this conversion", "errorKey": "error.no_route", "needsEngines": ["pandoc"] },
                 { "source": "/v/c.pdf", "state": "failed", "outputs": [], "error": "x", "errorKey": "error.pst_password_protected" } ] }"#,
        )
        .unwrap();
        assert_eq!((f[0].made.clone(), f[0].why), (p(&["/o/a.mp4"]), None));
        assert_eq!((f[1].why, f[1].needs.clone()), (Some("Bu dosya o biçime çevrilemiyor"), vec!["pandoc".to_string()]));
        assert_eq!(f[2].why, Some("Bu dosyanın parolası var"));
        assert!(files_of(r#"{ "error": "no files to convert.", "errorKey": "cli.no_files" }"#).is_none());
    }
}
