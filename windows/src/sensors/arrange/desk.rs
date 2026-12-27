use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Shell::IsUserAnAdmin;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION};
use windows::core::{BOOL, HSTRING, PCWSTR};

use super::keys::{self, Key};
use super::open::{self, only_as_explorer};
use super::pick::{self, Pick};
use super::says::{self, Ear};
use super::scan::{self, Scan};
use super::{Step, Why, task};
use crate::log;
use crate::sensors::hwinfo;

pub const THEIRS: &str = r"Software\HWiNFO64\Sensors";
const VALUES: &str = r"Software\HWiNFO64\VSB";
pub const REPORTS: &str = "EnableVSB";
pub const TICK: &str = "InVSB";
const NUMBER: &str = "VSBidx";
const COLOR: &str = "Color";
const COLORS: [u32; 16] =
    [0x0000FF, 0x400040, 0x808040, 0xC08000, 0xC08080, 0x808000, 0x804000, 0x400080, 0x000080, 0xFF0000, 0x004000, 0x008080, 0x808080, 0x000000, 0x8000FF, 0x40_40_80];

const SENSORS_WITHIN: Duration = Duration::from_secs(150);
const VALUES_WITHIN: Duration = Duration::from_secs(120);

pub struct Desk {
    sid: String,
    ours: String,
    root: HKEY,
    disks: bool,
}

pub fn main(args: &[String]) -> i32 {
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() || !unsafe { IsUserAnAdmin() }.as_bool() {
        return Why::Refused.code();
    }
    let Some((back, desk)) = Desk::read(args) else { return Why::Odd.code() };
    if let Ok(mut why) = REASON.lock() {
        why.clear();
    }
    says::forget();
    #[cfg(not(test))]
    {
        let ours = desk.ours.clone();
        std::panic::set_hook(Box::new(move |p| {
            odd(p);
            leave_word(HKEY_USERS, &ours, false);
        }));
    }
    let done = if back { desk.back() } else { desk.set() };
    log::debug(&format!("HWiNFO: {done:?}"));
    leave_word(desk.root, &desk.ours, done.is_ok());
    done.map_or_else(Why::code, |()| 0)
}

static REASON: Mutex<String> = Mutex::new(String::new());
static AT: Mutex<usize> = Mutex::new(0);

fn leave_word(root: HKEY, ours: &str, well: bool) {
    let Ok(k) = Key::make(root, ours) else { return };
    let lines: Vec<String> = log::last(80).lines().map(String::from).collect();
    let _ = k.set_texts("Log", &lines);
    let odd = REASON.try_lock().map(|w| w.clone()).unwrap_or_default();
    match (odd, says::last()) {
        _ if well => _ = k.forget("Reason"),
        (odd, _) if !odd.is_empty() => _ = k.set_text("Reason", &odd),
        (_, said) if !said.is_empty() => _ = k.set_text("Reason", &format!("“{said}”")),
        _ => _ = k.forget("Reason"),
    }
}

pub fn is_sid(s: &str) -> bool {
    let mut parts = s.split('-');
    s.len() < 190 && parts.next() == Some("S") && parts.clone().count() >= 3 && parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

impl Desk {
    fn read(args: &[String]) -> Option<(bool, Desk)> {
        let [_, how, sid, disks] = args else { return None };
        let back = match how.as_str() {
            super::SET => false,
            super::BACK => true,
            _ => return None,
        };
        is_sid(sid).then(|| (back, Desk { sid: sid.clone(), ours: format!(r"{sid}\{}", super::OURS), root: HKEY_USERS, disks: disks == super::DISKS }))
    }

    fn at(&self, name: &str) -> String {
        format!(r"{}\{name}", self.ours)
    }

    fn step(&self, step: Step) {
        log::debug(&format!("HWiNFO, step {}: {step:?}", step as u32));
        if let Ok(mut at) = AT.lock() {
            *at = step as usize;
        }
        if let Ok(k) = Key::make(self.root, &self.ours) {
            let _ = k.set_number("Step", step as u32);
        }
    }

    fn set(&self) -> Result<(), Why> {
        let exe = program().ok_or(Why::NotHere)?;
        let ran = !hwinfo::processes().is_empty();
        self.step(Step::Closing);
        close()?;
        let file = exe.with_extension("INI");
        let was = std::fs::read(&file).ok();
        log::debug(&format!("HWiNFO ran: {ran}, only as Explorer: {}, its file: {:?} bytes", only_as_explorer(&exe), was.as_ref().map(Vec::len)));
        let (now, before) = (self.at("Now"), self.at("Before"));
        keys::copy((HKEY_CURRENT_USER, THEIRS), (self.root, &now)).map_err(odd)?;
        let done = self.arrange(&exe, &file, was.as_deref().unwrap_or_default());
        match &done {
            Ok(()) if !keys::is_there(self.root, &before) => {
                let _ = keys::copy((self.root, &now), (self.root, &before));
                let _ = std::fs::write(kept(&file), was.unwrap_or_default());
            }
            Ok(()) => {}
            Err(_) => {
                let _ = close();
                let _ = keys::copy((self.root, &now), (HKEY_CURRENT_USER, THEIRS));
                put_file(&file, was.as_deref());
                if ran {
                    let _ = start(&exe);
                }
            }
        }
        let _ = keys::remove(self.root, &now);
        done
    }

    fn arrange(&self, exe: &Path, file: &Path, was: &[u8]) -> Result<(), Why> {
        self.step(Step::Looking);
        write_file(file, was, &[("SensorsSM", Some("1")), ("MinimalizeSensorsClose", Some("0"))])?;
        start(exe)?;
        let mut ear = Ear::default();
        let scan = scan::wait(SENSORS_WITHIN, || ear.stuck(windows_of(&hwinfo::processes()))).inspect(|s| log::debug(&format!("HWiNFO lists {} sensors, {} readings", s.sensors.len(), s.readings.len())));
        let scan = scan.filter(pick::is_enough).ok_or_else(|| if hwinfo::processes().is_empty() { Why::Gone } else { Why::Silent })?;
        close()?;

        self.step(Step::Ticking);
        let picks = pick::picks(&scan, self.disks);
        log::debug(&format!("HWiNFO is to send {}", picks.len()));
        tick(HKEY_CURRENT_USER, THEIRS, &picks).map_err(odd)?;
        let shared = line_of(was, "SensorsSM");
        write_file(file, was, &[("SensorsSM", shared.as_deref()), ("MinimalizeSensorsClose", Some("1"))])?;
        let _ = keys::remove(HKEY_CURRENT_USER, VALUES);

        self.step(Step::Waiting);
        let by_task = bring(exe)?;
        let count = arrived(&picks, super::own_sid().is_some_and(|me| me == self.sid))?;
        let mine = !by_task && task::make(exe, &self.sid).inspect_err(|e| log::debug(&format!("HWiNFO's task: {e}"))).is_ok();
        self.tell(count, mine, &scan, &picks).map_err(odd)
    }

    fn tell(&self, count: usize, task: bool, scan: &Scan, picks: &[Pick]) -> windows::core::Result<()> {
        let k = Key::make(self.root, &self.ours)?;
        let names: Vec<String> = picks.iter().filter(|p| p.plain != p.shown).map(|p| [&p.shown.0, &p.shown.1, &p.plain.0, &p.plain.1].map(|s| s.replace('\t', " ")).join("\t")).collect();
        k.set_number("Count", count as u32)?;
        k.set_number("Task", task as u32)?;
        k.set_text("Missing", &pick::missing(scan).join(","))?;
        k.set_texts("Names", &names)
    }

    fn back(&self) -> Result<(), Why> {
        let exe = program().ok_or(Why::NotHere)?;
        let before = self.at("Before");
        if !keys::is_there(self.root, &before) {
            return Err(Why::Odd);
        }
        self.step(Step::Closing);
        let ran = !hwinfo::processes().is_empty();
        close()?;
        self.step(Step::Ticking);
        keys::copy((self.root, &before), (HKEY_CURRENT_USER, THEIRS)).map_err(odd)?;
        let file = exe.with_extension("INI");
        if let Ok(was) = std::fs::read(kept(&file)) {
            put_file(&file, Some(&was).filter(|w| !w.is_empty()).map(Vec::as_slice));
            let _ = std::fs::remove_file(kept(&file));
        }
        let _ = keys::remove(HKEY_CURRENT_USER, VALUES);
        task::forget();
        if ran {
            bring(&exe)?;
        }
        keys::remove(self.root, &self.ours).map_err(odd)
    }
}

fn odd(e: impl std::fmt::Display) -> Why {
    log::debug(&format!("HWiNFO's settings: {e}"));
    if let (Ok(mut why), Ok(at)) = (REASON.try_lock(), AT.try_lock())
        && why.is_empty()
    {
        *why = format!("{at}/4: {e}");
    }
    Why::Odd
}

pub fn program() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::FOLDERID_ProgramFilesX64;
    let exe = crate::setup::install::known(&FOLDERID_ProgramFilesX64)?.join(r"HWiNFO64\HWiNFO64.exe");
    exe.is_file().then_some(exe)
}

fn kept(file: &Path) -> PathBuf {
    file.with_extension("INI.adareva")
}

fn put_file(file: &Path, was: Option<&[u8]>) {
    let done = match was {
        Some(b) => std::fs::write(file, b),
        None => std::fs::remove_file(file),
    };
    if let Err(e) = done
        && e.kind() != io::ErrorKind::NotFound
    {
        log::debug(&format!("HWiNFO64.INI: {e}"));
    }
}

const LINES: [(&str, Option<&str>); 5] = [("SensorsOnly", Some("1")), ("OpenSensors", Some("1")), ("ShowWelcomeAndProgress", Some("0")), ("MinimalizeMainWnd", Some("1")), ("MinimalizeSensors", Some("1"))];

fn write_file(file: &Path, was: &[u8], more: &[(&str, Option<&str>)]) -> Result<(), Why> {
    let lines: Vec<(&str, Option<&str>)> = LINES.iter().chain(more).copied().collect();
    std::fs::write(file, with_lines(was, &lines)).map_err(|e| odd(e.to_string()))
}

fn letters(b: &[u8]) -> (bool, String) {
    match b.strip_prefix(b"\xFF\xFE") {
        Some(wide) => (true, String::from_utf16_lossy(&wide.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())),
        None => (false, b.iter().map(|c| char::from(*c)).collect()),
    }
}

fn with_lines(was: &[u8], lines: &[(&str, Option<&str>)]) -> Vec<u8> {
    let (wide, text) = letters(was);
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    let mut end = None;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            inside = l.eq_ignore_ascii_case("[Settings]");
            if inside {
                end = Some(out.len() + 1);
            }
        } else if inside {
            let name = l.split('=').next().unwrap_or_default().trim();
            if lines.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
                continue;
            }
            if !l.is_empty() {
                end = Some(out.len() + 1);
            }
        }
        out.push(line.to_string());
    }
    let at = end.unwrap_or_else(|| {
        out.push("[Settings]".into());
        out.len()
    });
    out.splice(at..at, lines.iter().filter_map(|(n, v)| v.map(|v| format!("{n}={v}"))));
    let text = out.join("\r\n") + "\r\n";
    if wide { b"\xFF\xFE".iter().copied().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect() } else { text.chars().map(|c| c as u32 as u8).collect() }
}

fn line_of(was: &[u8], name: &str) -> Option<String> {
    let text = letters(was).1;
    let inside = text.lines().skip_while(|l| !l.trim().eq_ignore_ascii_case("[Settings]")).skip(1).take_while(|l| !l.trim().starts_with('['));
    inside.filter_map(|l| l.split_once('=')).find(|(n, _)| n.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string())
}

fn tick(root: HKEY, path: &str, picks: &[Pick]) -> windows::core::Result<()> {
    let sensors = Key::make(root, path)?;
    for s in sensors.subkeys() {
        for r in sensors.within(&s)?.subkeys() {
            let reading = sensors.within(&format!("{s}\\{r}"))?;
            if reading.number(TICK).is_some() || reading.number(NUMBER).is_some() {
                reading.forget(TICK)?;
                reading.forget(NUMBER)?;
            }
        }
    }
    for (i, p) in picks.iter().enumerate() {
        let reading = sensors.within(&p.key)?;
        reading.set_number(TICK, 1)?;
        reading.set_number(NUMBER, i as u32)?;
        if reading.number(COLOR).is_none() {
            reading.set_number(COLOR, COLORS[i % COLORS.len()])?;
        }
    }
    sensors.set_number(REPORTS, 1)
}

fn windows_of(all: &[u32]) -> Vec<HWND> {
    struct Look<'a>(&'a [u32], Vec<HWND>);
    unsafe extern "system" fn one(w: HWND, look: LPARAM) -> BOOL {
        let look = unsafe { &mut *(look.0 as *mut Look) };
        let mut id = 0u32;
        unsafe { GetWindowThreadProcessId(w, Some(&mut id)) };
        if look.0.contains(&id) {
            look.1.push(w);
        }
        true.into()
    }
    let mut look = Look(all, Vec::new());
    unsafe {
        let _ = EnumWindows(Some(one), LPARAM(&mut look as *mut Look as isize));
    }
    look.1
}

fn gone_within(most: Duration) -> bool {
    let begun = Instant::now();
    loop {
        if hwinfo::processes().is_empty() {
            return true;
        }
        if begun.elapsed() >= most {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn close() -> Result<(), Why> {
    let all = hwinfo::processes();
    if all.is_empty() {
        return Ok(());
    }
    for w in windows_of(&all) {
        unsafe {
            let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    if gone_within(Duration::from_secs(4)) {
        return Ok(());
    }
    const ONLY_THIS: LPARAM = LPARAM(1);
    for w in windows_of(&hwinfo::processes()) {
        unsafe {
            SendMessageTimeoutW(w, WM_QUERYENDSESSION, WPARAM(0), ONLY_THIS, SMTO_ABORTIFHUNG, 1000, None);
            SendMessageTimeoutW(w, WM_ENDSESSION, WPARAM(1), ONLY_THIS, SMTO_ABORTIFHUNG, 1000, None);
        }
    }
    if gone_within(Duration::from_secs(4)) {
        return Ok(());
    }
    for id in hwinfo::processes() {
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, id) {
                let _ = TerminateProcess(p, 0);
                let _ = CloseHandle(p);
            }
        }
    }
    if gone_within(Duration::from_secs(5)) { Ok(()) } else { Err(Why::StaysOpen) }
}

fn bring(exe: &Path) -> Result<bool, Why> {
    if let Some(t) = task::other(!only_as_explorer(exe)) {
        if task::run(&t).is_ok() && comes_up() {
            log::debug("HWiNFO started by its task");
            return Ok(true);
        }
        log::debug("HWiNFO has a task that doesn't start it");
    }
    start(exe)?;
    Ok(false)
}

fn start(exe: &Path) -> Result<(), Why> {
    let mut said: Vec<String> = Vec::new();
    for (name, way) in [("as Explorer", open::as_explorer as fn(&Path) -> io::Result<()>), ("by the command line", open::by_command_line)] {
        let done = way(exe);
        log::debug(&format!("HWiNFO started {name}: {done:?}"));
        match done {
            Ok(()) if comes_up() => return Ok(()),
            Ok(()) => log::debug("HWiNFO doesn't stay"),
            Err(e) => said.push(e.to_string()),
        }
    }
    said.dedup();
    Err(if said.is_empty() { Why::Gone } else { odd(said.join(" · ")) })
}

fn comes_up() -> bool {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(15) {
        if !hwinfo::processes().is_empty() {
            std::thread::sleep(Duration::from_millis(1500));
            return !hwinfo::processes().is_empty();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn arrived(picks: &[Pick], same: bool) -> Result<usize, Why> {
    let hoped = picks.iter().filter(|p| !p.plain.0.starts_with("PresentMon")).count();
    let values = HSTRING::from(VALUES);
    let (begun, mut last, mut ear) = (Instant::now(), (0, Instant::now()), Ear::default());
    while begun.elapsed() < VALUES_WITHIN {
        std::thread::sleep(Duration::from_millis(700));
        if ear.stuck(windows_of(&hwinfo::processes())) {
            return Err(Why::Silent);
        }
        let mut came = hwinfo::read_at(HKEY_CURRENT_USER, PCWSTR(values.as_ptr()));
        if came.is_empty() || !same {
            let out_of_reach = !came.is_empty();
            came = hwinfo::read_at(HKEY_LOCAL_MACHINE, PCWSTR(values.as_ptr()));
            if came.is_empty() && out_of_reach && begun.elapsed() > Duration::from_secs(15) {
                return Err(Why::OtherAccount);
            }
        }
        let count = came.iter().filter(|e| picks.iter().any(|p| [&p.shown.1, &p.plain.1].contains(&&e.label))).count();
        if count >= hoped {
            log::debug(&format!("HWiNFO sends {count} of {hoped}"));
            return Ok(came.len());
        }
        if count != last.0 {
            last = (count, Instant::now());
        }
        if count > 0 && last.1.elapsed() > Duration::from_secs(12) {
            log::debug(&format!("HWiNFO sends {count} of {hoped}"));
            return if count * 2 >= hoped { Ok(came.len()) } else { Err(Why::Nothing) };
        }
    }
    Err(Why::Nothing)
}

#[cfg(test)]
mod tests;
