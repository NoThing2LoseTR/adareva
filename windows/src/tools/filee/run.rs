use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::AssignProcessToJobObject;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::super::libre::Job;
use super::formats::{Format, Group};
use super::packs::{DVDS, FFMPEG, Pack};
use super::tasks::Task;
use super::{Step, engine, formats, kit, packs, says};
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::tools::News;
use crate::{kept, log, net};

const DATA: &str = "FILEE_DATA_DIR";

fn cannot(what: &str, e: impl std::fmt::Display) -> String {
    log::debug(&format!("filee: {what}: {e}"));
    tr(what).to_string()
}

const FAILED: &str = k!("This file couldn't be converted");

fn run(program: &Path, args: &[OsString], data: &Path, stop: &AtomicBool, line: &mut dyn FnMut(&str)) -> Result<String, String> {
    let says = |e: &dyn std::fmt::Display| cannot(FAILED, e);
    let job = Job::new().map_err(|e| says(&e))?;
    let mut run = Command::new(program);
    run.args(args).env(DATA, data).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
    if let Some(home) = program.parent() {
        run.current_dir(home);
    }
    let mut child = run.spawn().map_err(|e| says(&e))?;
    if let Err(e) = unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())) } {
        let _ = child.kill();
        return Err(says(&e));
    }
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else { return Err(says(&"no output")) };
    let answer = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = BufReader::new(out).read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    let (tx, lines) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(err).split(b'\n').map_while(Result::ok) {
            if tx.send(String::from_utf8_lossy(&l).trim().to_string()).is_err() {
                break;
            }
        }
    });
    loop {
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(l) if !l.is_empty() => line(&l),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if stop.load(Ordering::Relaxed) {
            drop(job);
            let _ = child.wait();
            return Err(String::new());
        }
    }
    let _ = child.wait();
    Ok(answer.join().unwrap_or_default())
}

fn words(all: &[&str]) -> Vec<OsString> {
    all.iter().map(OsString::from).collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub now: Vec<String>,
    pub later: Vec<(String, Vec<String>)>,
}

fn answer(json: &str) -> Option<Answer> {
    let v: Value = serde_json::from_str(json).ok()?;
    let now = strings(v.get("targets")?);
    let needs = v.get("needsEngines");
    let later = strings(&v["withEngines"]).into_iter().map(|t| (t.clone(), needs.map(|n| strings(&n[&t])).unwrap_or_default())).collect();
    Some(Answer { now, later })
}

static KNOWN: Mutex<Option<HashMap<String, Answer>>> = Mutex::new(None);

fn answers() -> MutexGuard<'static, Option<HashMap<String, Answer>>> {
    let mut all = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if all.is_none() {
        *all = Some(kept::load(&answers_file()));
    }
    all
}

fn answers_file() -> PathBuf {
    engine::home().join(format!("formats-{}.json", engine::VERSION))
}

fn said(from: &Format) -> Option<Answer> {
    (cfg!(test) || engine::ready()).then(|| answers().as_ref().and_then(|a| a.get(from.id).cloned())).flatten()
}

pub fn to_ask(from: &Format) -> bool {
    engine::ready() && said(from).is_none()
}

pub fn known(from: &Format) -> Option<Answer> {
    let a = said(from).or_else(|| says::of(from.id).map(|a| with(a, &|id| packs::by_id(id).is_some_and(|p| p.is_here() || p.is_the_users()))))?;
    Some(if matches!(from.id, "iso" | "ifo") { without_dvds(a, kit::reads_no_dvds()) } else { a })
}

fn with(a: Answer, here: &dyn Fn(&str) -> bool) -> Answer {
    let Answer { mut now, later } = a;
    let mut rest = Vec::new();
    for (to, needs) in later {
        let needs: Vec<String> = needs.into_iter().filter(|id| !here(id)).collect();
        if needs.is_empty() {
            now.push(to);
        } else {
            rest.push((to, needs));
        }
    }
    Answer { now, later: rest }
}

fn without_dvds(mut a: Answer, ours: bool) -> Answer {
    let film = |id: &str| formats::by_id(id).is_some_and(|f| matches!(f.group, Group::Video | Group::Audio) || f.id == "gif");
    if ours {
        let (films, rest) = a.now.into_iter().partition(|id| film(id));
        a.now = rest;
        a.later.extend(Vec::into_iter(films).map(|id| (id, vec![DVDS.to_string()])));
    }
    for (_, needs) in a.later.iter_mut().filter(|(to, _)| film(to)) {
        needs.iter_mut().filter(|n| *n == FFMPEG).for_each(|n| *n = DVDS.into());
    }
    a
}

#[cfg(test)]
pub fn teach(id: &str, a: Answer) {
    if let Some(all) = answers().as_mut() {
        all.insert(id.into(), a);
    }
}

pub(super) fn forget() {
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(HashMap::new());
    let _ = std::fs::remove_file(answers_file());
}

pub fn ask(about: Vec<&'static Format>, tx: EventSender) {
    static ASKING: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let asking = || ASKING.lock().unwrap_or_else(|e| e.into_inner());
    if !engine::ready() {
        return;
    }
    let new: Vec<&'static Format> = {
        let mut on = asking();
        let new: Vec<_> = about.into_iter().filter(|f| to_ask(f) && !on.contains(&f.id)).collect();
        on.extend(new.iter().map(|f| f.id));
        new
    };
    if new.is_empty() {
        return;
    }
    net::spawn("filee-ask", move || {
        for f in new {
            let said = run(&engine::program(), &words(&["formats", f.id, "--json"]), &engine::own_data(), &AtomicBool::new(false), &mut |l| log::debug(&format!("filee: {l}")));
            if let Some(a) = said.ok().as_deref().and_then(answer) {
                let mut all = answers();
                if let Some(all) = all.as_mut() {
                    all.insert(f.id.into(), a);
                    if let Err(e) = kept::save(&answers_file(), all) {
                        log::debug(&format!("filee: answers not kept: {e}"));
                    }
                }
                drop(all);
                tx.send(AppEvent::Tool(News::Known));
            }
            asking().retain(|id| *id != f.id);
        }
    });
}

pub fn ask_usual(tx: EventSender) {
    const USUAL: [&str; 24] = [
        "jpg", "png", "pdf", "mp4", "docx", "webp", "heic", "mkv", "mp3", "xlsx", "zip", "gif", "txt", "pptx", "wav", "mov", "m4a", "flac", "rar", "svg", "doc", "epub", "7z", "bmp",
    ];
    ask(USUAL.iter().filter_map(|id| formats::by_id(id)).collect(), tx);
}

pub(super) fn install(pack: &Pack, stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    let id = if pack.id == DVDS { FFMPEG } else { pack.id };
    let said = run(&engine::program(), &words(&["engines", "install", id, "--json"]), &engine::own_data(), stop, &mut |l| {
        if let Some(p) = fraction(l) {
            say(Step::Getting(pack.name, pack.mb()), p);
        }
    })?;
    let v: Value = serde_json::from_str(&said).unwrap_or_default();
    if matches!(v["state"].as_str(), Some("installed" | "skipped")) {
        return Ok(());
    }
    let why = v["error"].as_str().unwrap_or("no answer").to_string();
    log::debug(&format!("filee: {} not fetched: {why}", pack.id));
    Err(crate::i18n::trf("{} couldn't be downloaded. Check the internet connection and try again.", &[&pack.name]))
}

fn fraction(line: &str) -> Option<f32> {
    let v: Value = serde_json::from_str(line).ok()?;
    v["fraction"].as_f64().map(|f| f.clamp(0.0, 1.0) as f32)
}

#[derive(Debug, Default, PartialEq)]
pub struct File {
    pub source: String,
    pub made: Vec<String>,
    pub why: Option<&'static str>,
    pub needs: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    To(&'static Format),
    Recipe(&'static str),
    Task(&'static Task),
}

const LINE: usize = 24_000;

fn lots(files: &[String]) -> Vec<&[String]> {
    let mut out = Vec::new();
    let (mut from, mut long) = (0, 0);
    for (i, f) in files.iter().enumerate() {
        let own = f.encode_utf16().count() + 3;
        if i > from && long + own > LINE {
            out.push(&files[from..i]);
            (from, long) = (i, 0);
        }
        long += own;
    }
    if from < files.len() {
        out.push(&files[from..]);
    }
    out
}

fn arguments(files: &[String], how: How, out: &Path) -> Vec<OsString> {
    let mut a = words(&["convert"]);
    a.extend(files.iter().map(OsString::from));
    match how {
        How::To(f) => a.extend(words(&["--to", f.id])),
        How::Recipe(id) => a.extend(words(&["--preset", id])),
        How::Task(t) => a.extend(words(&["--preset", t.recipe()])),
    }
    a.push("--output".into());
    a.push(out.into());
    a.push("--json".into());
    a
}

struct Watch {
    of: usize,
    done: usize,
    going: HashMap<String, f32>,
}

impl Watch {
    fn hear(&mut self, line: &str) -> Option<f32> {
        let v: Value = serde_json::from_str(line).ok()?;
        let source = v["source"].as_str()?.to_string();
        match v["event"].as_str()? {
            "progress" => {
                self.going.insert(source, v["fraction"].as_f64()?.clamp(0.0, 1.0) as f32);
            }
            "file" => {
                self.going.remove(&source);
                self.done += 1;
            }
            _ => return None,
        }
        Some(((self.done as f32 + self.going.values().sum::<f32>()) / self.of.max(1) as f32).min(1.0))
    }
}

fn trouble(key: &str) -> &'static str {
    if key.contains("password") || key.contains("encrypt") || key.contains("scrambled") {
        return k!("That file has a password");
    }
    match key {
        "error.empty_file" => k!("That file is empty"),
        "error.no_black_bars" => k!("There are no black bars in it"),
        "error.no_transparency" => k!("There is nothing see-through in it"),
        "error.no_audio" => k!("There is no sound in that file"),
        "error.no_route" | "error.unsupported_source" => k!("This file can't be made into that format"),
        "error.pdf_no_tables" | "error.document_no_tables" => k!("There are no tables in that file"),
        "error.blocked_by_windows" => k!("Windows blocked a part of the converter"),
        k if k.contains("not_enough_space") => k!("There is no room to work in"),
        _ => FAILED,
    }
}

fn files_of(json: &str) -> Option<Vec<File>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let one = |f: &Value| {
        let made = strings(&f["outputs"]);
        let done = f["state"].as_str() == Some("done");
        let why = (made.is_empty() && !done).then(|| trouble(f["errorKey"].as_str().unwrap_or_default()));
        if let Some(e) = f["error"].as_str() {
            log::debug(&format!("filee: {e} ({})", f["errorKey"].as_str().unwrap_or("-")));
        }
        File { source: f["source"].as_str().unwrap_or_default().into(), made, why, needs: strings(&f["needsEngines"]) }
    };
    Some(v.get("files")?.as_array()?.iter().map(one).collect())
}

pub fn convert(files: &[String], how: How, out: &Path, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<Vec<File>, String> {
    convert_with(&engine::program(), &engine::own_data(), files, how, out, stop, part)
}

fn convert_with(program: &Path, data: &Path, files: &[String], how: How, out: &Path, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<Vec<File>, String> {
    let all = matches!(how, How::Recipe(_)) || matches!(how, How::Task(t) if t.joins());
    let lots = if all { vec![files] } else { lots(files) };
    let mut all = Vec::new();
    for lot in &lots {
        let before = all.len();
        let mut watch = Watch { of: lot.len(), done: 0, going: HashMap::new() };
        let said = run(program, &arguments(lot, how, out), data, stop, &mut |l| {
            if let Some(p) = watch.hear(l) {
                part((before as f32 + p * lot.len() as f32) / files.len() as f32);
            }
        })?;
        match files_of(&said) {
            Some(done) => all.extend(done),
            None => return Err(cannot(FAILED, said.lines().find(|l| l.contains("\"error\"")).unwrap_or("no answer"))),
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_dvd_needs_filees_own_ffmpeg() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let later = |a: &Answer| a.later.iter().map(|(to, by)| format!("{to}:{}", by.join("+"))).collect::<Vec<_>>();
        let there = Answer { now: s(&["mp4", "zip", "mp3", "gif", "folder"]), later: vec![("pdf".into(), s(&["libreoffice"]))] };
        let a = without_dvds(there.clone(), true);
        assert_eq!(a.now, s(&["zip", "folder"]));
        assert_eq!(later(&a), ["pdf:libreoffice", "mp4:ffmpeg-dvd", "mp3:ffmpeg-dvd", "gif:ffmpeg-dvd"]);
        assert_eq!(without_dvds(there.clone(), false), there, "that one reads them");
        let a = without_dvds(Answer { now: s(&["zip"]), later: vec![("mp4".into(), s(&["ffmpeg"])), ("srt".into(), s(&["tesseract"]))] }, false);
        assert_eq!(later(&a), ["mp4:ffmpeg-dvd", "srt:tesseract"]);
    }

    #[test]
    fn what_is_here_isnt_asked_for_again() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let a = Answer { now: s(&["png"]), later: vec![("heic".into(), s(&["ffmpeg"])), ("odt".into(), s(&["pandoc"])), ("mobi".into(), s(&["pandoc", "calibre"]))] };
        assert_eq!(with(a.clone(), &|_| false), a);
        let b = with(a, &|id| matches!(id, "ffmpeg" | "pandoc"));
        assert_eq!((b.now, b.later), (s(&["png", "heic", "odt"]), vec![("mobi".to_string(), s(&["calibre"]))]));
    }

    #[test]
    fn what_a_format_can_become_is_read_with_what_is_missing() {
        let a = answer(
            r#"{ "id": "md", "name": "Markdown", "category": "text", "extensions": ["md", "markdown"], "writable": true,
                 "targets": ["pdf", "docx"], "withEngines": ["pptx", "odt"], "needsEngines": { "pptx": ["pandoc"], "odt": ["pandoc", "libreoffice"] } }"#,
        )
        .unwrap();
        assert_eq!(a.now, ["pdf", "docx"]);
        assert_eq!(a.later, [("pptx".to_string(), s(&["pandoc"])), ("odt".into(), s(&["pandoc", "libreoffice"]))]);
        assert_eq!(answer(r#"{ "error": "unknown format 'x'.", "errorKey": "cli.unknown_format" }"#), None);
        assert_eq!(answer("Unhandled exception"), None);
    }

    #[test]
    fn many_files_go_in_lots_that_fit() {
        let files: Vec<String> = (0..500).map(|i| format!(r"D:\Resimler\{}\{i:04}.png", "a".repeat(90))).collect();
        let l = lots(&files);
        assert!(l.len() > 1 && l.iter().map(|x| x.len()).sum::<usize>() == 500);
        assert!(l.iter().all(|x| x.iter().map(|f| f.len() + 3).sum::<usize>() <= LINE));
        assert_eq!(lots(&s(&["a", "b"])).len(), 1);
        assert!(lots(&[]).is_empty());
    }

    #[test]
    fn it_is_asked_for_json_and_a_folder_of_its_own() {
        let png = formats::by_id("png").unwrap();
        let a = arguments(&s(&[r"D:\a b.webp"]), How::To(png), Path::new(r"D:\iş"));
        assert_eq!(a, words(&["convert", r"D:\a b.webp", "--to", "png", "--output", r"D:\iş", "--json"]));
        let m = arguments(&s(&["a.pdf", "b.pdf"]), How::Recipe("merge-pdf"), Path::new("o"));
        assert_eq!(m[3..5], words(&["--preset", "merge-pdf"])[..]);
    }

    #[test]
    fn how_far_it_is_counts_the_files_going_on_and_those_done() {
        let mut w = Watch { of: 4, done: 0, going: HashMap::new() };
        assert_eq!(w.hear(r#"{"event":"progress","source":"D:\\a.mkv","fraction":0.5}"#), Some(0.125));
        assert_eq!(w.hear(r#"{"event":"progress","source":"D:\\b.mkv","fraction":0.5}"#), Some(0.25));
        assert_eq!(w.hear(r#"{"event":"file","source":"D:\\a.mkv","state":"done","outputs":["D:\\o\\a.mp4"]}"#), Some(0.375));
        assert_eq!(w.hear("warning: something"), None);
        assert_eq!(fraction(r#"{"id":"ffmpeg","stage":"downloading","component":"ffmpeg","fraction":0.4211,"bytesDone":1,"bytesTotal":2}"#), Some(0.4211));
    }

    #[test]
    fn what_became_of_each_file_is_read() {
        let f = files_of(
            r#"{ "preset": "MP4", "target": "mp4", "converted": 1, "skipped": 0, "failed": 2, "files": [
                 { "source": "D:\\a.mkv", "state": "done", "outputs": ["D:\\o\\a.mp4"] },
                 { "source": "D:\\b.mkv", "state": "failed", "outputs": [], "error": "No engine can do this conversion", "errorKey": "error.no_route", "needsEngines": ["ffmpeg"] },
                 { "source": "D:\\c.pdf", "state": "failed", "outputs": [], "error": "x", "errorKey": "error.pst_password_protected" } ] }"#,
        )
        .unwrap();
        assert_eq!((f[0].made.clone(), f[0].why), (s(&[r"D:\o\a.mp4"]), None));
        assert_eq!((f[1].why, f[1].needs.clone()), (Some("This file can't be made into that format"), s(&["ffmpeg"])));
        assert_eq!(f[2].why, Some("That file has a password"));
        assert!(files_of(r#"{ "error": "no files to convert.", "errorKey": "cli.no_files" }"#).is_none());
    }

    fn stand_in(name: &str, says: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("np-filee-run-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = String::from("@echo off\r\n");
        says.iter().for_each(|l| text.push_str(&format!("{l}\r\n")));
        std::fs::write(dir.join("filee-cli.cmd"), text).unwrap();
        dir.join("filee-cli.cmd")
    }

    #[test]
    fn a_whole_run_tells_how_far_it_is_and_what_came_out() {
        let program = stand_in(
            "ok",
            &[
                r#"echo {"event":"progress","source":"D:\\a.png","fraction":0.5} 1>&2"#,
                r#"echo {"event":"file","source":"D:\\a.png","state":"done","outputs":["D:\\o\\a.webp"]} 1>&2"#,
                r#"echo { "files": [ { "source": "D:\\a.png", "state": "done", "outputs": ["D:\\o\\a.webp"] } ] }"#,
            ],
        );
        let parts = Mutex::new(Vec::new());
        let webp = formats::by_id("webp").unwrap();
        let done = convert_with(&program, &std::env::temp_dir(), &s(&[r"D:\a.png"]), How::To(webp), Path::new(r"D:\o"), &AtomicBool::new(false), &|p| parts.lock().unwrap().push(p));
        assert_eq!(done.unwrap(), [File { source: r"D:\a.png".into(), made: s(&[r"D:\o\a.webp"]), ..File::default() }]);
        assert_eq!(*parts.lock().unwrap(), [0.5, 1.0]);
        let _ = std::fs::remove_dir_all(program.parent().unwrap());
    }

    #[test]
    fn a_run_without_an_answer_is_a_failure_and_one_stopped_says_nothing() {
        let program = stand_in("bad", &["echo Unhandled exception 1>&2", "exit /b 1"]);
        let png = How::To(formats::by_id("png").unwrap());
        let go = |stop: bool| convert_with(&program, &std::env::temp_dir(), &s(&["a.webp"]), png, Path::new("o"), &AtomicBool::new(stop), &|_| {});
        assert_eq!(go(false), Err("This file couldn't be converted".into()));
        assert_eq!(go(true), Err(String::new()));
        let _ = std::fs::remove_dir_all(program.parent().unwrap());
    }

    #[test]
    #[ignore = "needs Filee"]
    fn the_real_one_answers_as_read_here() {
        let var = |n: &str| PathBuf::from(std::env::var(n).expect(n));
        let (program, file) = (var("NP_FILEE").join("filee-cli.exe"), var("NP_FILE"));
        let data = std::env::temp_dir().join("np-filee-real");
        let go = AtomicBool::new(false);
        let said = run(&program, &words(&["formats", "png", "--json"]), &data, &go, &mut |l| println!("{l}")).unwrap();
        println!("{:?}", answer(&said).expect("an answer"));
        let out = data.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let done = convert_with(&program, &data, &[file.to_string_lossy().into_owned()], How::To(formats::by_id("webp").unwrap()), &out, &go, &|p| println!("{p:.2}")).unwrap();
        println!("{done:?}");
        assert!(done[0].made.iter().all(|f| Path::new(f).is_file()));
    }
}
