use crate::i18n::{tr, trf};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_SAME_DEVICE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, IsUserAnAdmin, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SLGP_RAWPATH, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostMessageW};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, w};

use super::identity::{self, Outcome};
use super::old;
use crate::events::WM_APP_QUIT;
use crate::log;
use crate::brand::{self, before};
use crate::window::overlay::CLASS_NAME;

pub const EXE: &str = "adareva.exe";
const NEW: &str = "adareva.new";
const OLD: &str = "adareva.old";
const NAME: &str = "Adareva";
const APPS_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Adareva");
const BAD: &str = "adareva.bad";
const ENDING: Duration = Duration::from_secs(10);
const WHOLE: Duration = Duration::from_secs(3);
const LEFT_BEHIND: &str = "left-behind.txt";
const TRIAL: Duration = Duration::from_secs(150);
const GONE: Duration = Duration::from_secs(15);

pub fn known(folder: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as *const _));
        path
    }
}

fn installed() -> Option<PathBuf> {
    location(APPS_KEY).or_else(|| location(before::APPS_KEY).filter(|d| is_before(d)))
}

fn is_before(dir: &Path) -> bool {
    std::fs::read(dir.join(before::EXE)).is_ok_and(|b| old::is_marked(&b))
}

fn location(key: PCWSTR) -> Option<PathBuf> {
    listed(key, w!("InstallLocation")).map(PathBuf::from)
}

pub fn version() -> Option<String> {
    let dir = installed()?;
    if dir.join(EXE).is_file() {
        return listed(APPS_KEY, w!("DisplayVersion"));
    }
    listed(before::APPS_KEY, w!("DisplayVersion")).filter(|_| is_before(&dir)).map(|v| format!("{} {v}", before::NAME))
}

fn listed(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    let n = buf.iter().position(|c| *c == 0)?;
    (r.is_ok() && n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

fn programs() -> PathBuf {
    known(&FOLDERID_LocalAppData).unwrap_or_else(|| PathBuf::from(r"C:\")).join("Programs")
}

pub fn default_dir() -> PathBuf {
    installed().filter(|d| d.is_absolute()).map(|d| renamed(&d)).unwrap_or_else(|| programs().join(NAME))
}

fn renamed(dir: &Path) -> PathBuf {
    let old = dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(before::NAME));
    if old { dir.with_file_name(NAME) } else { dir.to_path_buf() }
}

pub fn folder_in(picked: &Path) -> PathBuf {
    let own = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case(NAME)) || picked.join(EXE).is_file() || is_before(picked);
    if own { picked.into() } else { picked.join(NAME) }
}

fn within(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let (a, b) = (plain(a), plain(b));
    a == b || a.starts_with(&format!("{b}\\"))
}

fn earlier(dir: &Path) -> Option<PathBuf> {
    let places = [location(before::APPS_KEY), Some(programs().join(before::NAME))];
    let old = places.into_iter().flatten().find(|d| d.is_absolute() && is_before(d))?;
    let made = old.file_name().is_some_and(|n| n.eq_ignore_ascii_case(before::NAME));
    let apart = !within(dir, &old) && !within(&old, dir);
    (made && apart && is_free(dir)).then_some(old)
}

fn is_free(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(mut inside) => inside.next().is_none(),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

fn end_inside(dir: &Path) {
    let me = std::process::id();
    for pid in process_ids() {
        if pid == me || !crate::taskmgr::sys::exe_path(pid).is_some_and(|exe| within(Path::new(&exe), dir)) {
            continue;
        }
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(p, 1);
                WaitForSingleObject(p, 2000);
                let _ = CloseHandle(p);
            }
        }
    }
}

fn process_ids() -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            out.push(e.th32ProcessID);
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    out
}

fn carry(from: &Path, to: &Path) -> io::Result<()> {
    if !is_free(to) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let _ = std::fs::remove_dir(to);
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(test)]
    if std::env::var_os("NP_APART").is_some() {
        return carry_apart(from, to, &|a, b| if a.is_dir() { Err(io::ErrorKind::PermissionDenied.into()) } else { std::fs::rename(a, b) });
    }
    let since = Instant::now();
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if e.raw_os_error() == Some(ERROR_NOT_SAME_DEVICE.0 as i32) => break,
            Err(_) if since.elapsed() < WHOLE => std::thread::sleep(Duration::from_millis(250)),
            Err(e) => {
                log::debug(&format!("setup: {} doesn't move as a whole ({e}): in parts", from.display()));
                return carry_apart(from, to, &|a, b| std::fs::rename(a, b));
            }
        }
    }
    if let Err(e) = copy_tree(from, to) {
        let _ = std::fs::remove_dir_all(to);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(from);
    Ok(())
}

enum Step {
    Moved(PathBuf, PathBuf),
    Copied(PathBuf),
    Made(PathBuf),
}

fn carry_apart(from: &Path, to: &Path, shift: Shift) -> io::Result<()> {
    let mut steps = Vec::new();
    if let Err(e) = part(from, to, shift, &mut steps) {
        for step in steps.into_iter().rev() {
            let back = match &step {
                Step::Moved(was, is) => patiently(|| std::fs::rename(is, was)),
                Step::Copied(is) => patiently(|| std::fs::remove_file(is)),
                Step::Made(is) => std::fs::remove_dir(is),
            };
            if let Err(e) = back {
                log::debug(&format!("setup: not taken back: {e}"));
            }
        }
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(from);
    if from.exists() {
        let note = to.join("data").join(LEFT_BEHIND);
        let _ = std::fs::create_dir_all(to.join("data")).and_then(|_| std::fs::write(note, from.to_string_lossy().as_bytes()));
    }
    Ok(())
}

type Shift<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

fn part(from: &Path, to: &Path, shift: Shift, steps: &mut Vec<Step>) -> io::Result<()> {
    if shift(from, to).is_ok() {
        steps.push(Step::Moved(from.into(), to.into()));
        return Ok(());
    }
    let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", from.display()));
    let kind = std::fs::symlink_metadata(from).map_err(named)?.file_type();
    if kind.is_dir() {
        if !to.is_dir() {
            std::fs::create_dir(to).map_err(named)?;
            steps.push(Step::Made(to.into()));
        }
        for entry in std::fs::read_dir(from).map_err(named)? {
            let entry = entry.map_err(named)?;
            part(&entry.path(), &to.join(entry.file_name()), shift, steps)?;
        }
        Ok(())
    } else if kind.is_file() {
        steps.push(Step::Copied(to.into()));
        patiently(|| std::fs::copy(from, to).map(|_| ())).map_err(named)
    } else {
        Err(named(io::ErrorKind::Unsupported.into()))
    }
}

pub fn clear_left_behind(data: &Path) {
    let note = data.join(LEFT_BEHIND);
    let Ok(said) = std::fs::read_to_string(&note) else { return };
    let dir = PathBuf::from(said.trim());
    let made = dir.is_absolute() && dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(before::NAME));
    let again = location(before::APPS_KEY).is_some_and(|d| within(&d, &dir));
    if made && !again {
        let _ = std::fs::remove_dir_all(&dir);
        if dir.exists() {
            return;
        }
    }
    let _ = std::fs::remove_file(&note);
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (kind, there) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy_tree(&entry.path(), &there)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &there)?;
        } else {
            return Err(io::Error::new(io::ErrorKind::Unsupported, entry.path().display().to_string()));
        }
    }
    Ok(())
}

fn forget_old_files(dir: &Path) {
    for name in before::FILES {
        let file = dir.join(name);
        if file.exists() && let Err(e) = patiently(|| std::fs::remove_file(&file)) {
            log::debug(&format!("setup: {name} is still there: {e}"));
        }
    }
}

fn quit_running() -> Result<(), String> {
    for class in [CLASS_NAME, before::CLASS] {
        let Ok(app) = (unsafe { FindWindowW(class, None) }) else { continue };
        end(app, class).map_err(|e| trf("Adareva is still running and couldn't be closed: {}", &[&e]))?;
    }
    Ok(())
}

fn end(app: HWND, class: PCWSTR) -> windows::core::Result<()> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(app, Some(&mut pid));
        let process = match OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
            Ok(p) => p,
            Err(_) if FindWindowW(class, None).is_err() => return Ok(()),
            Err(e) => return Err(e),
        };
        let _ = PostMessageW(Some(app), WM_APP_QUIT, WPARAM(0), LPARAM(0));
        let mut done = Ok(());
        if WaitForSingleObject(process, ENDING.as_millis() as u32) != WAIT_OBJECT_0 {
            done = TerminateProcess(process, 1);
            WaitForSingleObject(process, 2000);
        }
        let _ = CloseHandle(process);
        done
    }
}

fn stage(program: &[u8], dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(NEW), program)
}

fn swap(dir: &Path) -> io::Result<()> {
    swap_to(&dir.join(EXE))
}

fn swap_to(exe: &Path) -> io::Result<()> {
    let (new, old) = (exe.with_file_name(NEW), exe.with_file_name(OLD));
    let had = exe.is_file();
    if had {
        patiently(|| {
            let _ = std::fs::remove_file(&old);
            std::fs::rename(exe, &old)
        })?;
    }
    if let Err(e) = patiently(|| std::fs::rename(&new, exe)) {
        if had {
            let _ = std::fs::rename(&old, exe);
        }
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    Ok(())
}

fn patiently(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let since = Instant::now();
    loop {
        match act() {
            Err(_) if since.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(200)),
            done => return done,
        }
    }
}

pub fn go_back(dir: &Path, trial: &Trial) -> io::Result<()> {
    bring_back(dir)?;
    let _ = std::fs::write(&trial.file, format!("{}\n{}\n{}\n", trial.from, trial.to, crate::update::BACK));
    if installed().is_some_and(|d| d == dir) {
        let _ = write("DisplayVersion", &trial.from);
    }
    Ok(())
}

fn bring_back(dir: &Path) -> io::Result<()> {
    let (exe, old, bad) = (dir.join(EXE), dir.join(OLD), dir.join(BAD));
    if !old.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let had = exe.is_file();
    if had {
        patiently(|| {
            let _ = std::fs::remove_file(&bad);
            std::fs::rename(&exe, &bad)
        })?;
    }
    if let Err(e) = patiently(|| std::fs::rename(&old, &exe)) {
        if had {
            let _ = std::fs::rename(&bad, &exe);
        }
        return Err(e);
    }
    if had {
        let _ = std::fs::rename(&bad, &old);
    }
    Ok(())
}

pub fn tidy(dir: &Path) {
    let me = std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let left: Vec<PathBuf> = [OLD].into_iter().chain(before::FILES).filter(|n| me.as_deref() != Some(n)).map(|n| dir.join(n)).filter(|f| f.exists()).collect();
    if left.is_empty() {
        return;
    }
    crate::net::spawn("setup-tidy", move || {
        for file in left {
            if let Err(e) = patiently(|| std::fs::remove_file(&file)) {
                log::debug(&format!("setup: {} is still there: {e}", file.display()));
            }
        }
    });
}

fn this_as(app: bool) -> Result<Vec<u8>, String> {
    let me = std::env::current_exe();
    #[cfg(test)]
    let me = std::env::var_os("NP_PROGRAM").map(PathBuf::from).map_or(me, Ok);
    let bytes = me.and_then(std::fs::read).map_err(|e| trf("This file can't be read: {}", &[&e]))?;
    identity::belonging(&bytes, app)
}

pub fn become_app(exe: &Path) -> Result<bool, String> {
    let now = std::fs::read(exe).map_err(|e| trf("This file can't be read: {}", &[&e]))?;
    let app = identity::belonging(&now, true)?;
    if app == now {
        return Ok(false);
    }
    let dir = exe.parent().unwrap_or(exe);
    stage(&app, dir).and_then(|_| swap_to(exe)).map_err(|e| trf("It couldn't be put in that folder: {}", &[&e]))?;
    Ok(true)
}

pub fn install(dir: &Path, notifications: bool, converter: bool, asks: &dyn Fn()) -> Result<Option<Outcome>, String> {
    let program = this_as(true)?;
    let unfit = |e: io::Error| trf("It couldn't be put in that folder: {}", &[&e]);
    let from = earlier(dir);
    let took_over = from.is_some() || is_before(dir);
    if from.is_some() {
        std::fs::create_dir_all(dir).map_err(unfit)?;
    }
    stage(&program, from.as_deref().unwrap_or(dir)).map_err(unfit)?;
    quit_running()?;
    if let Some(old) = &from {
        end_inside(old);
        if let Err(e) = carry(old, dir) {
            let _ = std::fs::remove_file(old.join(NEW));
            let _ = start_exe(&old.join(before::EXE));
            return Err(trf("The app's folder couldn't be moved, so nothing changed. Close what is open in it and try again: {}", &[&e]));
        }
    }
    if let Err(e) = swap(dir) {
        let back = match &from {
            Some(old) if std::fs::rename(dir, old).is_ok() => Some(old.join(before::EXE)),
            Some(_) => Some(dir.join(before::EXE)),
            None => installed().and_then(|d| [d.join(EXE), d.join(before::EXE)].into_iter().find(|e| e.is_file())),
        };
        if let Some(exe) = back.filter(|e| e.is_file()) {
            let _ = start_exe(&exe);
        }
        return Err(unfit(e));
    }
    forget_old_files(dir);
    identity::forget_old();
    if let Err(e) = list(dir, program.len(), took_over) {
        log::debug(&format!("setup: not in the list of apps: {e}"));
    }
    if let Err(e) = shortcut(dir, took_over) {
        log::debug(&format!("setup: no shortcut: {e}"));
    }
    let known = notifications.then(|| {
        asks();
        identity::register(dir, true)
    });
    if converter {
        crate::tools::filee::engine::want(dir);
    }
    let config = dir.join("data").join("config.toml");
    if took_over {
        old::keep_defaults(&config);
    }
    if let Some(beside) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        super::extra::take(beside, &config);
    }
    start(dir)?;
    Ok(known)
}

pub fn update(dir: &Path) -> Result<(), String> {
    let trial = Trial::of(dir);
    if !dir.join(EXE).is_file() {
        return Err(tr("there is no app to update").into());
    }
    let done = this_as(true).and_then(|program| {
        stage(&program, dir).map_err(|e| e.to_string())?;
        quit_running()?;
        swap(dir).map_err(|e| e.to_string())?;
        if installed().is_some_and(|d| d == dir) {
            let _ = list(dir, program.len(), false).inspect_err(|e| log::debug(&format!("setup: {e}")));
        }
        identity::refresh(dir);
        Ok(())
    });
    let app = start(dir);
    let pid = app.as_ref().ok().copied().flatten();
    match (&done, trial) {
        (Ok(()), Some(trial)) if app.is_err() || !trial.works(pid, TRIAL, GONE) => {
            log::debug("setup: the new version doesn't work; the one before comes back");
            end_all(&dir.join(EXE), pid);
            go_back(dir, &trial).map_err(|e| e.to_string())?;
            start(dir).map(|_| ())
        }
        _ => app.and(done),
    }
}

pub struct Trial {
    file: PathBuf,
    pub from: String,
    pub to: String,
}

impl Trial {
    pub fn of(dir: &Path) -> Option<Trial> {
        let file = crate::update::trial_file(&dir.join("data"));
        let said = std::fs::read_to_string(&file).ok()?;
        let mut lines = said.lines().map(|l| l.trim().to_string());
        Some(Trial { from: lines.next()?, to: lines.next()?, file })
    }

    fn works(&self, app: Option<u32>, whole: Duration, gone: Duration) -> bool {
        const LOOK: Duration = Duration::from_millis(250);
        let (mut looked, mut missing, mut seen) = (Duration::ZERO, Duration::ZERO, app.is_some());
        while self.file.exists() {
            let there = app.is_some_and(runs) || unsafe { FindWindowW(CLASS_NAME, None) }.is_ok();
            seen |= there;
            missing = if there { Duration::ZERO } else { missing + LOOK };
            if (seen && missing > gone) || looked > whole {
                return false;
            }
            std::thread::sleep(LOOK);
            looked += LOOK;
        }
        true
    }
}

fn end_all(exe: &Path, app: Option<u32>) {
    let end = |pid: u32| unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(p, 1);
            WaitForSingleObject(p, 2000);
            let _ = CloseHandle(p);
        }
    };
    let of_it = || process_ids().into_iter().filter(|pid| crate::taskmgr::sys::exe_path(*pid).is_some_and(|e| within(Path::new(&e), exe))).collect::<Vec<_>>();
    let app = app.filter(|pid| of_it().contains(pid));
    app.into_iter().for_each(end);
    let since = Instant::now();
    while !of_it().is_empty() && since.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(200));
    }
    of_it().into_iter().for_each(end);
}

fn runs(pid: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let there = WaitForSingleObject(p, 0) != WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        there
    }
}

pub fn start(dir: &Path) -> Result<Option<u32>, String> {
    start_exe(&dir.join(EXE))
}

fn start_exe(exe: &Path) -> Result<Option<u32>, String> {
    let dir = exe.parent().ok_or("no folder")?;
    let through = unsafe { IsUserAnAdmin() }.as_bool();
    let mut run = if through {
        let mut shell = Command::new(crate::controls::system::windows_folder().unwrap_or_default().join("explorer.exe"));
        shell.arg(exe);
        shell
    } else {
        Command::new(exe)
    };
    let app = run.current_dir(dir).spawn().map_err(|e| trf("It couldn't be started: {}", &[&e]))?;
    Ok((!through).then(|| app.id()))
}

fn write(name: &str, text: &str) -> windows::core::Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, APPS_KEY, &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), size_of_val(&wide[..]) as u32) }.ok()
}

fn write_number(name: &str, n: u32) -> windows::core::Result<()> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, APPS_KEY, &HSTRING::from(name), REG_DWORD.0, Some((&raw const n).cast()), 4) }.ok()
}

fn list(dir: &Path, size: usize, took_over: bool) -> windows::core::Result<()> {
    let exe = dir.join(EXE);
    write("DisplayName", NAME)?;
    write("DisplayVersion", env!("ADAREVA_VERSION"))?;
    write("Publisher", env!("CARGO_PKG_AUTHORS"))?;
    write("DisplayIcon", &exe.to_string_lossy())?;
    write("InstallLocation", &dir.to_string_lossy())?;
    write("UninstallString", &format!("\"{}\" {}", exe.display(), super::UNINSTALL))?;
    if brand::PAGE.is_empty() {
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPS_KEY, w!("URLInfoAbout"));
        }
    } else {
        write("URLInfoAbout", brand::PAGE)?;
    }
    write_number("EstimatedSize", (size / 1024) as u32)?;
    write_number("NoModify", 1)?;
    write_number("NoRepair", 1)?;
    forget_old_entry(took_over);
    Ok(())
}

fn shortcut_file() -> Option<PathBuf> {
    known(&FOLDERID_Programs).map(|d| d.join(format!("{NAME}.lnk")))
}

fn old_shortcut_file() -> Option<PathBuf> {
    known(&FOLDERID_Programs).map(|d| d.join(before::SHORTCUT))
}

fn forget_old_shortcut(ours: bool) {
    let Some(file) = old_shortcut_file().filter(|f| f.is_file()) else { return };
    if ours || link_target(&file).is_some_and(|exe| old::was_it(&exe)) {
        let _ = std::fs::remove_file(file);
    }
}

fn link_target(file: &Path) -> Option<String> {
    let mut buf = [0u16; 1024];
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(file), STGM_READ).ok()?;
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

fn forget_old_entry(ours: bool) {
    if ours || location(before::APPS_KEY).is_some_and(|d| old::was_it(&d.join(before::EXE).to_string_lossy())) {
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, before::APPS_KEY) };
    }
}

fn shortcut(dir: &Path, took_over: bool) -> windows::core::Result<()> {
    let Some(file) = shortcut_file() else { return Ok(()) };
    forget_old_shortcut(took_over);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(dir.join(EXE).as_path()))?;
        link.SetArguments(w!("--settings"))?;
        link.SetWorkingDirectory(&HSTRING::from(dir))?;
        link.SetDescription(&HSTRING::from(tr("Dynamic Island and dock")))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_path()), true)
    }
}

pub fn leave_and_uninstall() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no folder")?;
    let (copy, _held) = stage_temp("Adareva-Uninstall.exe", &this_as(false)?).map_err(|e| e.to_string())?;
    start_setup(&copy, super::UNINSTALL_FROM, dir).map(|_| ())
}

pub const STAGED: &str = "Adareva-stage-";
const SHARE_READ: u32 = 0x1;

pub fn stage_temp(name: &str, bytes: &[u8]) -> io::Result<(PathBuf, File)> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("{STAGED}{}-{nanos}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join(name);
    OpenOptions::new().write(true).create_new(true).open(&path)?.write_all(bytes)?;
    let mut held = OpenOptions::new().read(true).share_mode(SHARE_READ).open(&path)?;
    let mut now = Vec::with_capacity(bytes.len());
    held.read_to_end(&mut now)?;
    if now != bytes {
        return Err(io::Error::other("the staged file changed"));
    }
    Ok((path, held))
}

pub fn clear_staged() {
    let Ok(all) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in all.flatten() {
        if e.file_name().to_string_lossy().starts_with(STAGED) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

pub fn start_setup(exe: &Path, what: &str, dir: &Path) -> Result<Child, String> {
    let home = exe.parent().ok_or("no folder")?;
    Command::new(exe).arg(what).arg(dir).current_dir(home).spawn().map_err(|e| e.to_string())
}

pub fn uninstall(dir: &Path, data: bool) -> Result<(), String> {
    if !dir.join(EXE).is_file() {
        return Err(tr("Adareva isn't in that folder any more").into());
    }
    quit_running()?;
    if let Err(e) = patiently(|| free(&dir.join(EXE))) {
        let _ = start(dir);
        return Err(trf("Adareva is still in use: {}", &[&e]));
    }
    identity::unregister();
    crate::sensors::arrange::forget();
    crate::wallpaper::video::saver::forget(dir);
    crate::wallpaper::frames::leave(dir);
    crate::wallpaper::video::lock::leave(dir);
    if let Err(e) = crate::autostart::remove() {
        log::debug(&format!("setup: {e}"));
    }
    if let Some(link) = shortcut_file() {
        let _ = std::fs::remove_file(link);
    }
    forget_old_shortcut(false);
    remove_files(dir, data).map_err(|e| trf("Some files are still in use: {}", &[&e]))?;
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, APPS_KEY) };
    forget_old_entry(false);
    Ok(())
}

fn free(exe: &Path) -> io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(exe).map(|_| ())
}

fn remove_files(dir: &Path, data: bool) -> io::Result<()> {
    patiently(|| std::fs::remove_file(dir.join(EXE)))?;
    for left in [OLD, NEW, BAD].into_iter().chain(before::FILES) {
        let _ = std::fs::remove_file(dir.join(left));
    }
    let _ = std::fs::remove_dir_all(crate::tools::filee::engine::home_in(dir));
    let kept = dir.join("data");
    if data && kept.is_dir() {
        patiently(|| std::fs::remove_dir_all(&kept))?;
    }
    let _ = patiently(|| match std::fs::remove_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        done => done,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = windows::Win32::System::Threading::CREATE_NO_WINDOW.0;

    #[test]
    fn a_staged_file_is_new_held_unchanged_and_still_starts() {
        let cmd = std::fs::read(r"C:\Windows\System32\cmd.exe").unwrap();
        let (path, held) = stage_temp("np-stage-test.exe", &cmd).unwrap();
        let dir = path.parent().unwrap().to_path_buf();
        assert!(dir.file_name().unwrap().to_string_lossy().starts_with(STAGED));
        assert_eq!(std::fs::read(&path).unwrap(), cmd);
        assert!(OpenOptions::new().write(true).open(&path).is_err(), "nobody may change it while held");
        assert!(std::fs::remove_file(&path).is_err(), "nor take it away");
        let ran = Command::new(&path).args(["/c", "exit", "0"]).creation_flags(CREATE_NO_WINDOW).status().unwrap();
        assert!(ran.success());
        drop(held);
        let (again, held2) = stage_temp("np-stage-test.exe", b"x").unwrap();
        assert_ne!(again.parent(), Some(dir.as_path()));
        drop(held2);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(again.parent().unwrap());
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("np-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn it_gets_a_folder_of_its_own() {
        assert_eq!(folder_in(Path::new(r"D:\Apps")), Path::new(r"D:\Apps\Adareva"));
        assert_eq!(folder_in(Path::new(r"D:\")), Path::new(r"D:\Adareva"));
        assert_eq!(folder_in(Path::new(r"D:\Apps\adareva")), Path::new(r"D:\Apps\adareva"));
        let d = folder("own");
        std::fs::write(d.join(EXE), "x").unwrap();
        assert_eq!(folder_in(&d), d);
        std::fs::remove_file(d.join(EXE)).unwrap();
        std::fs::write(d.join(before::EXE), [b"x", before::MARK].concat()).unwrap();
        assert_eq!(folder_in(&d), d, "the folder of the program before this one");
        std::fs::write(d.join(before::EXE), "x").unwrap();
        assert_eq!(is_before(&d), before::MARK.is_empty(), "another program of that name isn't it");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_named_as_before_becomes_adareva_beside_it() {
        let home = Path::new(r"C:\Users\B\AppData\Local\Programs");
        assert_eq!(renamed(&home.join(before::NAME)), home.join("Adareva"));
        assert_eq!(renamed(&Path::new(r"D:\").join(before::NAME.to_lowercase())), Path::new(r"D:\Adareva"));
        assert_eq!(renamed(Path::new(r"D:\Tools")), Path::new(r"D:\Tools"), "a folder the user named stays");
        assert_eq!(renamed(Path::new(r"D:\Apps\Adareva")), Path::new(r"D:\Apps\Adareva"));
    }

    #[test]
    fn folders_are_within_by_their_whole_names() {
        assert!(within(Path::new(r"C:\A\Before"), Path::new(r"c:\a\before\")));
        assert!(within(Path::new(r"C:\A\Before\data\platform-tools\adb.exe"), Path::new(r"C:\A\Before")));
        assert!(!within(Path::new(r"C:\A\Before2\x.exe"), Path::new(r"C:\A\Before")));
        assert!(!within(Path::new(r"C:\A"), Path::new(r"C:\A\Before")));
    }

    #[test]
    fn an_earlier_folder_moves_whole_and_only_into_a_free_one() {
        let root = folder("carry");
        let (old, new) = (root.join("Before"), root.join("Adareva"));
        std::fs::create_dir_all(old.join("data").join("wallpapers")).unwrap();
        std::fs::write(old.join(before::EXE), "old").unwrap();
        std::fs::write(old.join("data").join("config.toml"), "theme").unwrap();
        std::fs::write(old.join("data").join("wallpapers").join("video.json"), "{}").unwrap();
        assert!(is_free(&new));
        std::fs::create_dir(&new).unwrap();
        assert!(is_free(&new), "an empty folder is free");
        carry(&old, &new).unwrap();
        assert!(!old.exists());
        assert_eq!(std::fs::read(new.join("data").join("config.toml")).unwrap(), b"theme");
        assert!(new.join("data").join("wallpapers").join("video.json").is_file());
        forget_old_files(&new);
        assert!(!new.join(before::EXE).exists() && new.join("data").is_dir());
        std::fs::create_dir_all(&old).unwrap();
        assert!(!is_free(&new) && carry(&old, &new).is_err(), "never over a folder with something in it");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn inside(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, root, out) } else { out.push((p.strip_prefix(root).unwrap().into(), std::fs::read(&p).unwrap_or_default())) }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    fn an_earlier_folder(root: &Path) -> (PathBuf, PathBuf) {
        let (old, new) = (root.join(before::NAME), root.join("Adareva-new"));
        std::fs::create_dir_all(old.join("data").join("wallpapers").join("videos")).unwrap();
        std::fs::create_dir_all(old.join("data").join("empty")).unwrap();
        for (name, text) in [(before::EXE, "old"), (NEW, "new"), (r"data\config.toml", "theme"), (r"data\notes.json", "[]"), (r"data\wallpapers\videos\a.mp4", "film"), (r"data\wallpapers\b.jpg", "picture")] {
            std::fs::write(old.join(name), text).unwrap();
        }
        (old, new)
    }

    fn held(file: &Path, share: u32) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(share).open(file).unwrap()
    }

    fn as_windows(open: &Path) -> impl Fn(&Path, &Path) -> io::Result<()> {
        let open = open.to_path_buf();
        move |a, b| if a.is_dir() && open.starts_with(a) { Err(io::ErrorKind::PermissionDenied.into()) } else { std::fs::rename(a, b) }
    }

    #[test]
    fn a_folder_something_is_open_in_moves_in_parts() {
        let root = folder("apart");
        let (old, new) = an_earlier_folder(&root);
        let was = inside(&old);
        let film = old.join(r"data\wallpapers\videos\a.mp4");
        let shift = as_windows(&film);
        let film = held(&film, 1);
        carry_apart(&old, &new, &shift).unwrap();
        let note = new.join("data").join(LEFT_BEHIND);
        assert_eq!(std::fs::read_to_string(&note).unwrap(), old.to_string_lossy());
        std::fs::remove_file(&note).unwrap();
        assert_eq!(inside(&new), was, "all of it is there");
        assert!(new.join("data").join("empty").is_dir());
        assert_eq!(inside(&old).iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), [Path::new(r"data\wallpapers\videos\a.mp4")], "only what was open stays behind");
        std::fs::write(&note, old.to_string_lossy().as_bytes()).unwrap();
        clear_left_behind(&new.join("data"));
        assert!(old.exists() && note.exists());
        drop(film);
        clear_left_behind(&new.join("data"));
        assert!(!old.exists() && !note.exists());
        assert_eq!(inside(&new), was);
        std::fs::write(&note, root.to_string_lossy().as_bytes()).unwrap();
        clear_left_behind(&new.join("data"));
        assert!(new.exists() && !note.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_can_neither_move_nor_be_read_puts_all_back() {
        let root = folder("apart-back");
        let (old, new) = an_earlier_folder(&root);
        let was = inside(&old);
        let film = old.join(r"data\wallpapers\videos\a.mp4");
        let shift = as_windows(&film);
        let shut = held(&film, 0);
        let said = carry_apart(&old, &new, &shift).unwrap_err().to_string();
        assert!(said.contains("a.mp4"), "it says which: {said}");
        assert!(!new.exists());
        drop(shut);
        assert_eq!(inside(&old), was, "nothing has changed");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_is_whole() {
        let root = folder("copy");
        std::fs::create_dir_all(root.join("a").join("b")).unwrap();
        std::fs::write(root.join("a").join("one"), "1").unwrap();
        std::fs::write(root.join("a").join("b").join("two"), "2").unwrap();
        copy_tree(&root.join("a"), &root.join("c")).unwrap();
        assert_eq!(std::fs::read(root.join("c").join("b").join("two")).unwrap(), b"2");
        assert!(copy_tree(&root.join("a"), &root.join("c")).is_err(), "never into a folder that is there");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn put(program: &[u8], dir: &Path) -> io::Result<()> {
        stage(program, dir).and_then(|_| swap(dir))
    }

    #[test]
    fn a_portable_copy_becomes_the_app_whatever_its_name() {
        let d = folder("portable");
        let exe = d.join("My Adareva.exe");
        let setup = include_bytes!("../../res/app.manifest");
        std::fs::write(&exe, setup).unwrap();
        assert_eq!(become_app(&exe), Ok(true));
        assert_eq!(std::fs::read(&exe).unwrap(), identity::belonging(setup, true).unwrap());
        assert_eq!(std::fs::read(d.join(OLD)).unwrap(), setup, "the running one is moved aside");
        assert_eq!(become_app(&exe), Ok(false), "only once");
        std::fs::write(&exe, "something else").unwrap();
        assert!(become_app(&exe).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_it_cant_be_in_shows_before_anything_is_closed() {
        let d = folder("unfit");
        std::fs::write(d.join("file"), "x").unwrap();
        assert!(stage(b"one", &d.join("file").join("Adareva")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_new_version_takes_the_place_and_settings_stay() {
        let d = folder("put").join("Adareva");
        put(b"one", &d).unwrap();
        std::fs::create_dir_all(d.join("data")).unwrap();
        std::fs::write(d.join("data").join("config.toml"), "theme").unwrap();
        put(b"two", &d).unwrap();
        assert_eq!(std::fs::read(d.join(EXE)).unwrap(), b"two");
        assert_eq!(std::fs::read(d.join("data").join("config.toml")).unwrap(), b"theme");
        tidy(&d);
        patiently(|| if d.join(OLD).exists() { Err(io::ErrorKind::ResourceBusy.into()) } else { Ok(()) }).unwrap();
        assert!(!d.join(NEW).exists());
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn the_version_before_comes_back_when_the_new_one_doesnt_work() {
        let d = folder("back");
        assert!(bring_back(&d).is_err(), "there was none");
        put(b"one", &d).unwrap();
        put(b"two", &d).unwrap();
        let file = crate::update::trial_file(&d.join("data"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "0.9.1\r\n0.9.2\r\n").unwrap();
        go_back(&d, &Trial::of(&d).unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "0.9.1\n0.9.2\nback\n", "the one before learns of it");
        assert_eq!((std::fs::read(d.join(EXE)).unwrap(), std::fs::read(d.join(OLD)).unwrap()), (b"one".to_vec(), b"two".to_vec()));
        assert!(!d.join(BAD).exists());
        std::fs::remove_file(d.join(EXE)).unwrap();
        bring_back(&d).unwrap();
        assert_eq!(std::fs::read(d.join(EXE)).unwrap(), b"two");
        assert!(!d.join(OLD).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_new_version_has_to_show_that_it_works() {
        let d = folder("trial");
        assert!(Trial::of(&d).is_none(), "nobody asked for it");
        let file = crate::update::trial_file(&d.join("data"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "0.9.1\n0.9.2\n").unwrap();
        let trial = Trial::of(&d).unwrap();
        let ms = Duration::from_millis;
        let me = Some(std::process::id());
        let mut ended = Command::new(r"C:\Windows\System32\cmd.exe").args(["/c", "exit 1"]).spawn().unwrap();
        let _ = ended.wait();
        let since = Instant::now();
        assert!(!trial.works(Some(ended.id()), ms(20_000), ms(600)), "it has ended");
        assert!(since.elapsed() < ms(5_000));
        assert!(!trial.works(None, ms(900), ms(300)), "it never began");
        assert!(!trial.works(me, ms(900), ms(300)), "it runs but doesn't answer");
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(ms(500));
                std::fs::remove_file(&file).unwrap();
            });
            assert!(trial.works(me, ms(20_000), ms(5_000)));
        });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_running_program_can_be_replaced() {
        let d = folder("running");
        std::fs::copy(r"C:\Windows\System32\PING.EXE", d.join(EXE)).unwrap();
        let mut child = Command::new(d.join(EXE)).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn().unwrap();
        let busy = free(&d.join(EXE)).is_err();
        let done = put(b"new", &d);
        let _ = child.kill();
        let _ = child.wait();
        done.unwrap();
        assert!(busy && free(&d.join(EXE)).is_ok());
        assert_eq!(std::fs::read(d.join(EXE)).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[ignore = "installs and removes programs of this account: under Wine only"]
    fn it_takes_the_place_of_the_program_before_it() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let old = programs().join(before::NAME);
        let new = programs().join(NAME);
        let _ = (std::fs::remove_dir_all(&old), std::fs::remove_dir_all(&new));
        std::fs::create_dir_all(old.join("data").join("wallpapers").join("videos")).unwrap();
        std::fs::copy(std::env::var("NP_BEFORE").unwrap(), old.join(before::EXE)).unwrap();
        let settings = format!("{} settings. Empty = all defaults.\ntheme = \"{}\"\n\n[sensors]\nport = 9000\n", before::HEADER, before::THEME.unwrap_or("glass"));
        std::fs::write(old.join("data").join("config.toml"), settings).unwrap();
        std::fs::write(old.join("data").join("notes.json"), "[]").unwrap();
        std::fs::write(old.join("data").join("wallpapers").join("videos").join("a.mp4"), "film").unwrap();
        let say = |key: PCWSTR, name: PCWSTR, text: &str| {
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(wide.as_ptr().cast()), size_of_val(&wide[..]) as u32) }.ok().unwrap();
        };
        say(before::APPS_KEY, w!("InstallLocation"), &old.to_string_lossy());
        say(before::APPS_KEY, w!("DisplayVersion"), "3.2.0");
        std::fs::create_dir_all(old_shortcut_file().unwrap().parent().unwrap()).unwrap();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(old.join(before::EXE).as_path())).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(old_shortcut_file().unwrap().as_path()), true).unwrap();
        }
        assert_eq!(version(), Some(format!("{} 3.2.0", before::NAME)));
        assert_eq!(default_dir(), new);

        assert_eq!(install(&new, false, false, &|| ()), Ok(None));

        assert!(!old.exists() && !old_shortcut_file().unwrap().exists(), "nothing of it stays");
        assert!(listed(before::APPS_KEY, w!("DisplayVersion")).is_none());
        assert_eq!((version().as_deref(), location(APPS_KEY)), (Some(env!("ADAREVA_VERSION")), Some(new.clone())));
        assert!(new.join(EXE).is_file() && !new.join(before::EXE).exists() && shortcut_file().unwrap().is_file());
        assert!(new.join("data").join("notes.json").is_file());
        assert_eq!(std::fs::read(new.join("data").join("wallpapers").join("videos").join("a.mp4")).unwrap(), b"film");
        let config = crate::config::parse(&std::fs::read_to_string(new.join("data").join("config.toml")).unwrap()).unwrap();
        assert_eq!((config.sensors.port, config.sensors.enabled, config.sensors.wifi, config.saver.enabled), (9000, true, true, true), "what was on stays on");
        assert_eq!(config.theme, crate::config::Config::default().theme);
        end_inside(&new);
        uninstall(&new, true).unwrap();
        assert!(!new.exists() && listed(APPS_KEY, w!("DisplayVersion")).is_none());
    }

    #[test]
    #[ignore = "puts the program in the user's folder; run by hand, in Wine"]
    fn beside_what_a_removed_one_left_it_starts_anew() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let (old, new) = (programs().join(before::NAME), programs().join(NAME));
        let _ = (std::fs::remove_dir_all(&old), std::fs::remove_dir_all(&new));
        std::fs::create_dir_all(old.join("data").join("wallpapers")).unwrap();
        std::fs::write(old.join("data").join("config.toml"), "[sensors]\nport = 9000\n").unwrap();
        std::fs::write(old.join("data").join("wallpapers").join("a.mp4"), "film").unwrap();
        let was = inside(&old);
        assert_eq!((version(), default_dir()), (None, new.clone()));
        assert_eq!(install(&new, false, false, &|| ()), Ok(None));
        assert!(new.join(EXE).is_file() && shortcut_file().unwrap().is_file());
        assert!(!new.join("data").join("config.toml").exists(), "as on a new PC");
        assert_eq!(inside(&old), was);
        end_inside(&new);
        uninstall(&new, true).unwrap();
        assert!(!new.exists() && inside(&old) == was);
        std::fs::remove_dir_all(&old).unwrap();
    }

    #[test]
    #[ignore = "installs and removes programs of this account: under Wine only"]
    fn over_an_earlier_version_all_its_data_stays_as_it_is() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let dir = programs().join(NAME);
        let _ = std::fs::remove_dir_all(&dir);
        let data = dir.join("data");
        std::fs::create_dir_all(data.join("wallpapers").join("videos")).unwrap();
        std::fs::copy(std::env::var("NP_SAME").unwrap(), dir.join(EXE)).unwrap();
        for (file, text) in [
            ("config.toml", include_str!("../config/testdata/094-secilen.toml")),
            ("notes.json", "[{\"text\":\"Süt\"}]"),
            ("todo.json", "[]"),
            ("clipboard.json", "[1, 2]"),
            ("screentime.json", "{}"),
            ("sensor-devices.json", "[]"),
        ] {
            std::fs::write(data.join(file), text).unwrap();
        }
        std::fs::write(data.join("wallpapers").join("videos").join("a.mp4"), "film").unwrap();
        std::fs::write(data.join("wallpapers").join("lock.json"), "{\"from\":\"\"}").unwrap();
        let was = inside(&data);
        assert!(was.len() >= 8);

        assert_eq!(install(&dir, false, false, &|| ()), Ok(None));

        assert_eq!((version().as_deref(), location(APPS_KEY)), (Some(env!("ADAREVA_VERSION")), Some(dir.clone())));
        let now = inside(&data);
        for (file, content) in &was {
            assert!(now.iter().any(|(f, c)| f == file && c == content), "{file:?} is another now, or gone");
        }
        end_inside(&dir);
        uninstall(&dir, true).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn removing_leaves_what_isnt_ours() {
        let fill = |d: &Path| {
            std::fs::create_dir_all(d.join("data")).unwrap();
            std::fs::write(d.join(EXE), "x").unwrap();
            std::fs::write(d.join(before::EXE), "x").unwrap();
            std::fs::write(d.join("data").join("a"), "x").unwrap();
        };
        let d = folder("remove");
        fill(&d);
        remove_files(&d, false).unwrap();
        assert!(d.join("data").join("a").exists() && !d.join(EXE).exists() && !d.join(before::EXE).exists());
        fill(&d);
        std::fs::write(d.join("mine.txt"), "x").unwrap();
        remove_files(&d, true).unwrap();
        assert!(d.join("mine.txt").exists() && !d.join("data").exists());
        std::fs::remove_file(d.join("mine.txt")).unwrap();
        fill(&d);
        remove_files(&d, true).unwrap();
        assert!(!d.exists());
    }
}
