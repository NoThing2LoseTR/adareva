use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::IsUserAnAdmin;

use super::guard::Guard;
use super::{End, UNDO, gone, guarded, history, job_of, run};
use crate::i18n::Lang;
use crate::log;

pub const UPKEEP: &str = "--upkeep";

pub const DONE: i32 = 0;
pub const RUNS_ALREADY: i32 = 3;
const NOT_ADMIN: i32 = 5;
const NOT_STARTED: i32 = 6;
const NO_FOLDER: i32 = 7;

pub fn output_file() -> PathBuf {
    history::folder().join("adareva-cikti.txt")
}

static TURKISH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bakim-tr.packed"));
static ENGLISH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bakim-en.packed"));

pub fn body(turkish: bool) -> Option<String> {
    String::from_utf8(miniz_oxide::inflate::decompress_to_vec(if turkish { TURKISH } else { ENGLISH }).ok()?).ok()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub jobs: Vec<&'static str>,
    pub end: End,
    pub slug: String,
    pub lang: Lang,
    pub stop: PathBuf,
}

impl Order {
    pub fn arguments(&self) -> String {
        format!("{UPKEEP} {} {} {} {} \"{}\"", self.jobs.join(","), self.end.id(), self.slug, self.lang.code(), self.stop.display())
    }

    pub fn read(args: &[String]) -> Option<Order> {
        let [first, jobs, end, slug, lang, stop] = args else { return None };
        if first != UPKEEP {
            return None;
        }
        let jobs: Option<Vec<&'static str>> = jobs.split(',').map(|id| if id == UNDO { Some(UNDO) } else { job_of(id).map(|j| j.id) }).collect();
        let jobs = jobs?;
        let slug_ok = !slug.is_empty() && slug.len() <= 40 && slug.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
        let stop = PathBuf::from(stop);
        let stop_ok = stop.is_absolute() && !stop.to_string_lossy().chars().any(|c| c.is_control() || c == '"');
        (slug_ok && stop_ok).then(|| Order { jobs, end: End::from_id(end).unwrap_or_default(), slug: slug.clone(), lang: Lang::from_code(lang).unwrap_or(Lang::En), stop })
    }

    fn script(&self) -> Option<String> {
        let body = body(self.lang == Lang::Tr)?;
        let jobs: Vec<String> = self.jobs.iter().map(|j| quoted(j)).collect();
        let mut s = String::from("$env:PSModulePath = \"$PSHOME\\Modules;$env:ProgramFiles\\WindowsPowerShell\\Modules\"\n");
        let _ = writeln!(s, "$AdarevaIsler = @({})", jobs.join(", "));
        let gone = self.stop.with_file_name(gone::FILE);
        let temp = std::env::temp_dir();
        for (name, value) in [
            ("AdarevaBitis", self.end.id()),
            ("AdarevaAd", &self.slug),
            ("AdarevaDur", &self.stop.to_string_lossy()),
            ("AdarevaSilinen", &gone.to_string_lossy()),
            ("AdarevaCikti", &output_file().to_string_lossy()),
            ("AdarevaTemp", temp.to_string_lossy().trim_end_matches('\\')),
        ] {
            let _ = writeln!(s, "${name} = {}", quoted(value));
        }
        s.push_str(&body);
        Some(s)
    }
}

fn quoted(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

pub fn main(args: &[String]) -> i32 {
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() || !unsafe { IsUserAnAdmin() }.as_bool() {
        return NOT_ADMIN;
    }
    let Some(order) = Order::read(args) else { return NOT_STARTED };
    crate::i18n::set(order.lang);
    work(&order).unwrap_or_else(|e| {
        log::debug(&format!("upkeep: {e}"));
        NOT_STARTED
    })
}

fn work(order: &Order) -> Result<i32, String> {
    let text = |e: std::io::Error| e.to_string();
    if run::busy() {
        return Ok(RUNS_ALREADY);
    }
    if let Err(e) = guarded::own(&history::folder()) {
        log::debug(&format!("upkeep: the folder: {e}"));
        return Ok(NO_FOLDER);
    }
    let begin = |f: &Path| OpenOptions::new().write(true).create_new(true).share_mode(FILE_SHARE_READ.0).open(f);
    let Some(out) = guarded::anew(&output_file(), begin).map_err(text)? else {
        return Ok(RUNS_ALREADY);
    };
    let apart = guarded::Apart::new().map_err(|e| e.to_string())?;
    let script = Script::put_in(&apart.path, &order.script().ok_or("the script")?)?;
    let shell = crate::controls::system::system32(r"WindowsPowerShell\v1.0\powershell.exe").ok_or("PowerShell")?;
    let _guard = Guard::new(run::at_work);
    let mut run = Command::new(shell);
    guarded::environment(&mut run, &apart.path);
    let code = run
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", "& ([ScriptBlock]::Create([IO.File]::ReadAllText($env:ADAREVA_BAKIM,[Text.Encoding]::UTF8)))"])
        .env("ADAREVA_BAKIM", &script.path)
        .stdin(Stdio::null())
        .stderr(Stdio::from(out.try_clone().map_err(text)?))
        .stdout(Stdio::from(out))
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()
        .map_err(text)?
        .code()
        .unwrap_or(NOT_STARTED);
    Ok(code)
}

struct Script {
    path: PathBuf,
    file: Option<std::fs::File>,
}

impl Script {
    fn put_in(dir: &Path, text: &str) -> Result<Script, String> {
        let id = windows::core::GUID::new().map_err(|e| e.to_string())?;
        let path = dir.join(format!("adareva-bakim-{:032x}.ps1", id.to_u128()));
        let text_of = |e: std::io::Error| e.to_string();
        OpenOptions::new().write(true).create_new(true).share_mode(0).open(&path).and_then(|mut f| f.write_all(text.as_bytes())).map_err(text_of)?;
        let mut script = Script { file: None, path };
        let mut file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&script.path).map_err(text_of)?;
        let mut there = String::new();
        file.read_to_string(&mut there).map_err(text_of)?;
        script.file = Some(file);
        if there == text { Ok(script) } else { Err("the script's file".into()) }
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        self.file = None;
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        let (head, path) = line.split_once(" \"").unwrap();
        head.split(' ').map(String::from).chain([path.trim_end_matches('"').to_string()]).collect()
    }

    fn order() -> Order {
        Order { jobs: vec!["gecici", "guc", "virus"], end: End::Restart, slug: "tam-bakim".into(), lang: Lang::Tr, stop: r"C:\Program Files\Adareva\data\bakim-dur".into() }
    }

    #[test]
    fn an_order_survives_the_command_line() {
        let args = words(&order().arguments());
        assert_eq!(Order::read(&args), Some(order()));
        let undo = Order { jobs: vec![UNDO], slug: "geri-alma".into(), end: End::On, ..order() };
        assert_eq!(Order::read(&words(&undo.arguments())), Some(undo));
    }

    #[test]
    fn nothing_unknown_gets_in() {
        let with = |i: usize, v: &str| {
            let mut a = words(&order().arguments());
            a[i] = v.into();
            Order::read(&a)
        };
        assert_eq!(with(0, "--update"), None);
        assert_eq!(with(1, "gecici,format-c"), None);
        assert_eq!(with(1, ""), None);
        assert_eq!(with(3, "../../x"), None);
        assert_eq!(with(3, "'; calc"), None);
        assert_eq!(with(5, "goreli"), None);
        assert_eq!(with(4, "xx").unwrap().lang, Lang::En);
        assert_eq!(with(2, "baska").unwrap().end, End::On, "in doubt the PC stays on");
        assert_eq!(Order::read(&[]), None);
    }

    #[test]
    fn the_script_begins_with_what_was_chosen() {
        let s = Order { stop: "C:\\Ali'nin\\d".into(), ..order() }.script().unwrap();
        let head: Vec<&str> = s.lines().skip(1).take(5).collect();
        assert!(s.lines().nth(7).unwrap().starts_with("$AdarevaTemp = '") && !s.lines().nth(7).unwrap().ends_with("\\'"));
        assert_eq!(head, ["$AdarevaIsler = @('gecici', 'guc', 'virus')", "$AdarevaBitis = 'yeniden'", "$AdarevaAd = 'tam-bakim'", "$AdarevaDur = 'C:\\Ali''nin\\d'", "$AdarevaSilinen = 'C:\\Ali''nin\\bakim-silinen.json'"]);
        for name in ["AdarevaIsler", "AdarevaBitis", "AdarevaAd", "AdarevaDur", "AdarevaSilinen", "AdarevaCikti", "AdarevaTemp"] {
            assert!(s.matches(&format!("${name}")).count() > 1, "{name}");
        }
        assert!(s.contains("function DismOnar") && s.trim_end().ends_with("exit $AdarevaCikis") && s.contains("'Tam bakım'"));
        let english = Order { lang: Lang::Ja, ..order() }.script().unwrap();
        assert!(english.contains("function DismOnar") && english.contains("'Full maintenance'") && !english.contains("'Tam bakım'"));
        assert_eq!(english.lines().count(), s.lines().count());
        assert_eq!(quoted("a\u{2019}b"), "'a\u{2019}\u{2019}b'");
    }

    #[test]
    fn the_scripts_file_goes_with_it() {
        let s = Script::put_in(&std::env::temp_dir(), "Write-Host 'ğ'").unwrap();
        let path = s.path.clone();
        let mut read = String::new();
        OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&path).unwrap().read_to_string(&mut read).unwrap();
        assert_eq!(read, "Write-Host 'ğ'");
        assert!(OpenOptions::new().write(true).open(&path).is_err(), "nobody else writes to it");
        assert!(std::fs::remove_file(&path).is_err(), "or takes it away");
        drop(s);
        assert!(!path.exists());
    }
}
