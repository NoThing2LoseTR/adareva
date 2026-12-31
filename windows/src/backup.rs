use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FileOpenDialog, FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, PCWSTR, w};

use crate::brand::before;
use crate::calendar::remind::Reminder;
use crate::config::data_dir;
use crate::notes::Note;
use crate::todo::Todo;
use crate::{kept, log};

const FORMAT: u32 = 1;
const MOST_BYTES: u64 = 20 * 1024 * 1024;
const ABOUT: &str = "An Adareva backup. Anyone who has this file can read the notes, tasks and reminders in it.";

const SETTINGS: &str = "config.toml";
const NOTES: &str = "notes.json";
const TASKS: &str = "todos.json";
const REMINDERS: &str = "reminders.json";
const FILES: [&str; 4] = [SETTINGS, NOTES, TASKS, REMINDERS];

const WAITING: &str = "restore.json";
const BEFORE: &str = "before-restore";
const KEPT: usize = 5;
const ENDING: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    about: String,
    format: u32,
    version: String,
    settings: String,
    notes: Vec<Note>,
    tasks: Vec<Todo>,
    reminders: Vec<Reminder>,
}

#[derive(Serialize, Deserialize)]
struct Waiting {
    pid: u32,
    before: String,
    backup: Backup,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Choosing,
    Saved,
    Ready,
    Trouble(&'static str),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);
static CHOSEN: Mutex<Option<Backup>> = Mutex::new(None);

fn keep_chosen(b: Option<Backup>) -> Option<Backup> {
    std::mem::replace(&mut *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()), b)
}

fn set(s: State) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

#[cfg(test)]
pub fn pretend_chosen(dir: &Path) {
    keep_chosen(Some(collect(dir).unwrap()));
    set(State::Ready);
}

pub fn state() -> State {
    *STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn forget() {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if *s != State::Choosing {
        keep_chosen(None);
        *s = State::Idle;
    }
}

fn collect(dir: &Path) -> io::Result<Backup> {
    fn list<T: serde::de::DeserializeOwned>(file: PathBuf) -> io::Result<Vec<T>> {
        match kept::read(&file) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }
    let settings = match std::fs::read_to_string(dir.join(SETTINGS)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        other => other?,
    };
    Ok(Backup {
        about: ABOUT.into(),
        format: FORMAT,
        version: env!("ADAREVA_VERSION").into(),
        settings,
        notes: list(dir.join(NOTES))?,
        tasks: list(dir.join(TASKS))?,
        reminders: list(dir.join(REMINDERS))?,
    })
}

fn parse(bytes: &[u8]) -> Option<Backup> {
    let b: Backup = serde_json::from_slice(bytes).map_err(|e| log::debug(&format!("backup: {e}"))).ok()?;
    let good = b.format == FORMAT && crate::config::parse_most(&b.settings).map_err(|e| log::debug(&format!("backup: {e}"))).is_ok();
    good.then_some(b)
}

fn read_backup(file: &Path) -> Option<Backup> {
    let size = std::fs::metadata(file).ok()?.len();
    if size > MOST_BYTES {
        return None;
    }
    parse(&std::fs::read(file).ok()?)
}

fn stage(dir: &Path, backup: Backup, pid: u32) -> io::Result<()> {
    let all = dir.join(BEFORE);
    std::fs::create_dir_all(&all)?;
    let mut names = numbered(&all);
    let before = names.last().map_or(1, |n| n + 1);
    let folder = all.join(before.to_string());
    std::fs::create_dir(&folder)?;
    for name in FILES {
        copy_or_remove(&dir.join(name), &folder.join(name))?;
    }
    kept::save(&dir.join(WAITING), &Waiting { pid, before: before.to_string(), backup })?;
    names.push(before);
    for old in &names[..names.len().saturating_sub(KEPT)] {
        let _ = std::fs::remove_dir_all(all.join(old.to_string()));
    }
    Ok(())
}

fn numbered(dir: &Path) -> Vec<u32> {
    let mut all: Vec<u32> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect();
    all.sort_unstable();
    all
}

fn copy_or_remove(from: &Path, to: &Path) -> io::Result<()> {
    let gone = |r: io::Result<()>| match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    };
    if from.exists() { std::fs::copy(from, to).map(drop) } else { gone(std::fs::remove_file(to)) }
}

fn put(dir: &Path, b: &Backup) -> io::Result<()> {
    kept::save(&dir.join(NOTES), &b.notes)?;
    kept::save(&dir.join(TASKS), &b.tasks)?;
    kept::save(&dir.join(REMINDERS), &b.reminders)?;
    kept::write_plain(&dir.join(SETTINGS), b.settings.as_bytes())?;
    if b.about != ABOUT && b.about.contains(before::NAME) {
        crate::setup::old::keep_defaults(&dir.join(SETTINGS));
    }
    Ok(())
}

pub fn finish() -> bool {
    finish_in(&data_dir())
}

fn finish_in(dir: &Path) -> bool {
    let file = dir.join(WAITING);
    if !file.exists() {
        return false;
    }
    let waiting = kept::read(&file).ok().and_then(|b| serde_json::from_slice::<Waiting>(&b).ok());
    let done = waiting.is_some_and(|w| {
        wait_for_end(w.pid);
        match put(dir, &w.backup) {
            Ok(()) => true,
            Err(e) => {
                log::debug(&format!("restoring failed: {e}"));
                for name in FILES {
                    if let Err(e) = copy_or_remove(&dir.join(BEFORE).join(&w.before).join(name), &dir.join(name)) {
                        log::debug(&format!("{name} couldn't be put back: {e}"));
                    }
                }
                false
            }
        }
    });
    if let Err(e) = std::fs::remove_file(&file) {
        log::debug(&format!("the waiting backup stays: {e}"));
    }
    done
}

fn wait_for_end(pid: u32) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, ENDING.as_millis() as u32);
            let _ = CloseHandle(process);
        }
    }
}

pub fn export() {
    on_thread(|| {
        let Some(to) = pick(true) else { return State::Idle };
        let saved = collect(&data_dir()).and_then(|b| kept::write_plain(&to, &serde_json::to_vec_pretty(&b)?));
        match saved {
            Ok(()) => State::Saved,
            Err(e) => {
                log::debug(&format!("backup: {e}"));
                State::Trouble(k!("The backup couldn't be saved."))
            }
        }
    });
}

pub fn choose() {
    on_thread(|| {
        let Some(from) = pick(false) else { return State::Idle };
        match read_backup(&from) {
            Some(b) => {
                keep_chosen(Some(b));
                State::Ready
            }
            None => State::Trouble(k!("This is no Adareva backup, or it is damaged.")),
        }
    });
}

pub fn restore() -> bool {
    let Some(b) = keep_chosen(None) else { return false };
    match stage(&data_dir(), b, std::process::id()) {
        Ok(()) => {
            set(State::Idle);
            true
        }
        Err(e) => {
            log::debug(&format!("backup: {e}"));
            set(State::Trouble(k!("The backup couldn't be restored. Nothing was changed.")));
            false
        }
    }
}

fn on_thread(work: impl FnOnce() -> State + Send + 'static) {
    if state() == State::Choosing {
        return;
    }
    set(State::Choosing);
    let spawned = std::thread::Builder::new().name("backup".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        set(work());
    });
    if let Err(e) = spawned {
        log::debug(&format!("backup thread failed: {e}"));
        set(State::Idle);
    }
}

pub fn pick_one(endings: &str) -> Option<PathBuf> {
    ask_for(false, Some(endings))
}

fn pick(save: bool) -> Option<PathBuf> {
    ask_for(save, None)
}

fn ask_for(save: bool, endings_of: Option<&str>) -> Option<PathBuf> {
    let ask = || -> windows::core::Result<PathBuf> {
        unsafe {
            let which = if save { &FileSaveDialog } else { &FileOpenDialog };
            let dialog: IFileDialog = CoCreateInstance(which, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
            let endings = match (endings_of, before::BACKUP.filter(|_| !save)) {
                (Some(e), _) => e.into(),
                (None, Some(b)) => format!("*.adareva;*.{b}"),
                (None, None) => "*.adareva".into(),
            };
            let endings = HSTRING::from(endings);
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Adareva"), pszSpec: PCWSTR(endings.as_ptr()) }])?;
            if endings_of.is_none() {
                dialog.SetDefaultExtension(w!("adareva"))?;
            }
            if save {
                let t = windows::Win32::System::SystemInformation::GetLocalTime();
                dialog.SetFileName(&HSTRING::from(format!("Adareva {:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)))?;
            }
            dialog.Show(None)?;
            let p = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(p.to_string().unwrap_or_default());
            CoTaskMemFree(Some(p.0 as *const _));
            Ok(path)
        }
    };
    ask().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("adareva-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fill(dir: &Path, settings: &str, note: &str) {
        std::fs::write(dir.join(SETTINGS), settings).unwrap();
        kept::save(&dir.join(NOTES), &[Note { text: note.into(), at_ms: 5 }]).unwrap();
        kept::save(&dir.join(TASKS), &[Todo { text: "rent".into(), due: Some(9), done: false, added_ms: 1 }]).unwrap();
    }

    const NOBODY: u32 = 3;

    #[test]
    fn a_backup_comes_back_on_another_pc_as_it_was() {
        let (old, new) = (folder("old"), folder("new"));
        fill(&old, "# mine\ntheme = \"black\"\n", "চা");
        kept::save(&old.join(REMINDERS), &[Reminder { what: "tea".into(), at: 7, said: false, seen: false }]).unwrap();
        let file = serde_json::to_vec_pretty(&collect(&old).unwrap()).unwrap();
        assert!(String::from_utf8_lossy(&file).contains("Anyone who has this file can read"));

        stage(&new, parse(&file).unwrap(), NOBODY).unwrap();
        assert!(!new.join(NOTES).exists(), "nothing changes before the next start");
        assert!(finish_in(&new));
        assert_eq!(collect(&new).unwrap(), collect(&old).unwrap());
        assert_eq!(std::fs::read_to_string(new.join(SETTINGS)).unwrap(), "# mine\ntheme = \"black\"\n");
        assert!(!finish_in(&new), "only once");
        [old, new].iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    #[test]
    fn a_backup_of_the_program_before_this_one_brings_what_was_on_there() {
        let d = folder("before");
        let theirs = Backup { about: ABOUT.replace("Adareva", before::NAME).replace("An ", "A "), settings: "[sensors]\nport = 9000\nwifi = false\n".into(), ..collect(&d).unwrap() };
        assert!(put(&d, &theirs).is_ok());
        let is = crate::config::parse(&std::fs::read_to_string(d.join(SETTINGS)).unwrap()).unwrap();
        assert_eq!((is.sensors.port, is.sensors.wifi), (9000, false), "what it says stays as it is");
        for (table, key, value) in before::DEFAULTS.iter().filter(|(t, k, _)| (*t, *k) != ("sensors", "wifi")) {
            let have: toml::Table = std::fs::read_to_string(d.join(SETTINGS)).unwrap().parse().unwrap();
            assert_eq!(have[*table][*key].to_string(), *value, "{table}.{key}");
        }
        let ours = Backup { about: ABOUT.into(), ..theirs };
        assert!(put(&d, &ours).is_ok());
        assert_eq!(std::fs::read_to_string(d.join(SETTINGS)).unwrap(), ours.settings, "our own comes back as it was");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_was_there_is_kept_beside_it() {
        let (a, b) = (folder("a"), folder("b"));
        fill(&a, "theme = \"black\"", "new");
        fill(&b, "theme = \"glass\"", "old");
        stage(&b, collect(&a).unwrap(), NOBODY).unwrap();
        assert!(finish_in(&b));
        assert_eq!(collect(&b).unwrap().notes[0].text, "new");
        assert_eq!(collect(&b.join(BEFORE).join("1")).unwrap().notes[0].text, "old");
        [a, b].iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    #[test]
    fn taking_the_wrong_file_first_loses_nothing() {
        let (wrong, d) = (folder("wrong"), folder("own"));
        fill(&wrong, "", "wrong");
        fill(&d, "", "own");
        for _ in 0..3 {
            stage(&d, collect(&wrong).unwrap(), NOBODY).unwrap();
            assert!(finish_in(&d));
        }
        assert_eq!(collect(&d.join(BEFORE).join("1")).unwrap().notes[0].text, "own");
        std::fs::write(d.join(BEFORE).join("mine.txt"), "x").unwrap();
        for _ in 0..4 {
            stage(&d, collect(&wrong).unwrap(), NOBODY).unwrap();
        }
        assert_eq!(numbered(&d.join(BEFORE)), [3, 4, 5, 6, 7], "but they don't pile up");
        assert!(d.join(BEFORE).join("mine.txt").exists());
        [wrong, d].iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    #[test]
    fn a_restore_that_cant_be_finished_puts_everything_back() {
        let (a, b) = (folder("full"), folder("blocked"));
        fill(&a, "theme = \"black\"", "new");
        fill(&b, "theme = \"glass\"", "old");
        stage(&b, collect(&a).unwrap(), NOBODY).unwrap();
        std::fs::create_dir(b.join("config.toml.tmp")).unwrap();
        assert!(!finish_in(&b));
        let now = collect(&b).unwrap();
        assert_eq!((now.settings.as_str(), now.notes[0].text.as_str()), ("theme = \"glass\"", "old"));
        assert!(!b.join(WAITING).exists(), "it isn't tried for ever");
        [a, b].iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    #[test]
    fn a_file_that_isnt_a_whole_backup_is_refused() {
        let d = folder("bad");
        fill(&d, "theme = \"black\"", "x");
        let good = collect(&d).unwrap();
        let as_file = |b: &Backup| serde_json::to_vec(b).unwrap();
        assert!(parse(&as_file(&good)).is_some());
        assert!(parse(b"").is_none() && parse(b"{}").is_none() && parse(b"[1]").is_none());
        let whole = as_file(&good);
        assert!(parse(&whole[..whole.len() - 5]).is_none(), "cut off");
        assert!(parse(&as_file(&Backup { settings: "theme = ".into(), ..good.clone() })).is_none(), "settings that can't be read");
        assert!(parse(&as_file(&Backup { format: 2, ..good })).is_none(), "from a later version");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_damaged_file_stops_the_export_instead_of_going_missing_in_it() {
        let d = folder("damaged");
        std::fs::write(d.join(NOTES), "[{\"te").unwrap();
        assert!(collect(&d).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_pc_without_any_files_has_an_empty_backup() {
        let d = folder("empty");
        let b = collect(&d).unwrap();
        assert!(b.settings.is_empty() && b.notes.is_empty() && b.tasks.is_empty() && b.reminders.is_empty());
        assert_eq!(parse(&serde_json::to_vec(&b).unwrap()), Some(b));
        std::fs::remove_dir_all(d).unwrap();
    }
}
