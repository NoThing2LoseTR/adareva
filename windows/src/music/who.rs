use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FILETIME, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW};
use windows::Win32::System::Threading::{GetProcessTimes, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::core::{HSTRING, PWSTR};

use crate::taskmgr::sys::{exe_path, file_description};

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub exe: String,
    processes: Vec<(u32, u64)>,
}

static FOUND: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static WAITED: Mutex<Option<HashSet<(u32, u64)>>> = Mutex::new(None);

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn stem(path: &str) -> String {
    let name = file_name(path).to_ascii_lowercase();
    name.strip_suffix(".exe").map(str::to_string).unwrap_or(name)
}

pub fn is_number(id: &str) -> bool {
    let id = id.split(';').next().unwrap_or(id);
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn of_package(id: &str, exe: &str) -> bool {
    let Some((name, publisher)) = id.split_once('!').and_then(|(family, _)| family.rsplit_once('_')) else { return false };
    let (start, end) = (format!("{name}_").to_ascii_lowercase(), format!("__{publisher}").to_ascii_lowercase());
    exe.to_ascii_lowercase().split(['\\', '/']).any(|part| part.starts_with(&start) && part.ends_with(&end))
}

fn by_name(id: &str, exe: &str) -> bool {
    if id.contains(['\\', '/']) {
        return same(id, exe);
    }
    let id = id.to_ascii_lowercase();
    if id.ends_with(".exe") {
        return id == file_name(exe).to_ascii_lowercase();
    }
    let s = stem(exe);
    !s.is_empty() && id.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == s)
}

fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            out.extend(exe_path(e.th32ProcessID).map(|p| (e.th32ProcessID, p)));
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    out
}

fn keys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut key = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}

fn texts(root: HKEY, path: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut key = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
            return out;
        }
        for i in 0.. {
            let (mut name, mut data) = ([0u16; 1024], [0u16; 256]);
            let (mut name_len, mut len, mut kind) = (name.len() as u32, size_of_val(&data) as u32, 0u32);
            let r = RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut name_len, None, Some(&mut kind), Some(data.as_mut_ptr().cast()), Some(&mut len));
            if r.is_err() {
                break;
            }
            if kind == REG_SZ.0 {
                let data = String::from_utf16_lossy(&data[..(len as usize / 2).min(data.len())]);
                out.push((String::from_utf16_lossy(&name[..name_len as usize]), data.trim_end_matches('\0').to_string()));
            }
        }
        let _ = RegCloseKey(key);
    }
    out
}

fn mozilla_folder(id: &str) -> Option<String> {
    let id = id.split(';').next()?;
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| {
        keys(root, r"Software\Mozilla").into_iter().find_map(|k| texts(root, &format!(r"Software\Mozilla\{k}\TaskBarIDs")).into_iter().find(|(_, n)| same(n, id)).map(|(folder, _)| folder))
    })
}

fn right_in(exe: &str, folder: &str) -> bool {
    let folder = folder.trim_end_matches(['\\', '/']);
    exe.len() > folder.len() + 1 && exe.is_char_boundary(folder.len()) && same(&exe[..folder.len()], folder) && !exe[folder.len() + 1..].contains(['\\', '/'])
}

pub fn hints_at(id: &str, exe: &str) -> bool {
    let s = stem(exe);
    s.len() >= 4 && id.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t.starts_with(&s))
}

fn pick(id: &str, all: &[(u32, String)], folder: Option<&str>) -> Option<String> {
    let ours = |exe: &str| match folder {
        Some(f) => right_in(exe, f),
        None if id.contains('!') => of_package(id, exe),
        None => by_name(id, exe),
    };
    let mut count: Vec<(&str, usize)> = Vec::new();
    for (_, exe) in all.iter().filter(|(_, e)| ours(e)) {
        match count.iter_mut().find(|(e, _)| same(e, exe)) {
            Some((_, n)) => *n += 1,
            None => count.push((exe, 1)),
        }
    }
    count.into_iter().rev().max_by_key(|(e, n)| (id.contains('!') && hints_at(id, e), *n)).map(|(e, _)| e.to_string())
}

fn began(process: HANDLE) -> Option<u64> {
    let (mut at, mut b, mut c, mut d) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetProcessTimes(process, &mut at, &mut b, &mut c, &mut d) }.ok()?;
    Some((u64::from(at.dwHighDateTime) << 32) | u64::from(at.dwLowDateTime))
}

fn open(pid: u32) -> Result<HANDLE, bool> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) }.map_err(|e| e.code() == ERROR_ACCESS_DENIED.to_hresult())
}

fn close(h: HANDLE) {
    unsafe {
        let _ = CloseHandle(h);
    }
}

fn runs(pid: u32, at: u64) -> bool {
    match open(pid) {
        Err(closed_to_us) => closed_to_us,
        Ok(h) => {
            let is = began(h) == Some(at) && unsafe { WaitForSingleObject(h, 0) } == WAIT_TIMEOUT;
            close(h);
            is
        }
    }
}

pub fn find(id: &str) -> Option<Player> {
    if id.is_empty() {
        return None;
    }
    let all = processes();
    let folder = if is_number(id) { Some(mozilla_folder(id)?) } else { None };
    let exe = pick(id, &all, folder.as_deref()).or_else(|| crate::taskbar::winwatch::enum_tasks().into_iter().find(|w| w.aumid.as_deref().is_some_and(|a| same(a, id))).map(|w| w.exe))?;
    let processes = all
        .iter()
        .filter(|(_, e)| same(e, &exe))
        .filter_map(|(pid, _)| {
            let h = open(*pid).ok()?;
            let at = began(h);
            close(h);
            at.map(|t| (*pid, t))
        })
        .collect::<Vec<_>>();
    if let Ok(mut found) = FOUND.lock() {
        found.get_or_insert_default().insert(id.to_ascii_lowercase(), exe.clone());
    }
    (!processes.is_empty()).then_some(Player { exe, processes })
}

impl Player {
    pub fn runs(&self) -> bool {
        self.processes.iter().any(|(pid, at)| runs(*pid, *at))
    }

    pub fn when_gone(&self, then: impl FnOnce() + Send + 'static) {
        let mine: Vec<(u32, u64)> = {
            let Ok(mut w) = WAITED.lock() else { return };
            let w = w.get_or_insert_default();
            if self.processes.iter().any(|p| w.contains(p)) {
                return;
            }
            w.extend(self.processes.iter().copied());
            self.processes.clone()
        };
        let forget = mine.clone();
        let spawned = std::thread::Builder::new().name("music-player".into()).spawn(move || {
            for (pid, at) in &mine {
                let Ok(h) = open(*pid) else { continue };
                if began(h) == Some(*at) {
                    unsafe { WaitForSingleObject(h, INFINITE) };
                }
                close(h);
            }
            forget_waited(&mine);
            then();
        });
        if let Err(e) = spawned {
            crate::log::debug(&format!("music player: {e}"));
            forget_waited(&forget);
        }
    }
}

fn forget_waited(list: &[(u32, u64)]) {
    if let Ok(mut w) = WAITED.lock()
        && let Some(w) = w.as_mut()
    {
        w.retain(|p| !list.contains(p));
    }
}

pub fn program(id: &str) -> Option<String> {
    FOUND.lock().ok()?.as_ref()?.get(&id.to_ascii_lowercase()).cloned()
}

pub fn name(id: &str) -> Option<String> {
    let exe = program(id)?;
    file_description(&exe).filter(|d| d.chars().count() <= 24).or_else(|| {
        let s = file_name(&exe);
        let s = s.get(..s.len().saturating_sub(4)).filter(|_| s.to_ascii_lowercase().ends_with(".exe")).unwrap_or(s);
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect())
    })
}

#[cfg(test)]
pub fn pretend(id: &str, exe: &str) {
    FOUND.lock().unwrap().get_or_insert_default().insert(id.to_ascii_lowercase(), exe.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(list: &[&str]) -> Vec<(u32, String)> {
        list.iter().enumerate().map(|(i, e)| (i as u32 + 10, e.to_string())).collect()
    }

    #[test]
    fn a_player_is_found_by_what_windows_calls_it() {
        let all = there(&[
            r"C:\Windows\explorer.exe",
            r"C:\Program Files\Zen Browser\zen.exe",
            r"C:\Program Files\Zen Browser\updater.exe",
            r"C:\Program Files\Zen Browser\zen.exe",
            r"C:\Program Files\Zen Browser\browser\helper.exe",
            r"C:\Users\You\AppData\Roaming\Spotify\Spotify.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files\WindowsApps\AppleInc.AppleMusicWin_1.5.7.0_x64__nzyj5cx40ttqa\AMPLibraryAgent.exe",
            r"C:\Program Files\WindowsApps\AppleInc.AppleMusicWin_1.5.7.0_x64__nzyj5cx40ttqa\AppleMusic.exe",
        ]);
        let found = |id: &str, folder: Option<&str>| pick(id, &all, folder).map(|e| file_name(&e).to_string());
        assert_eq!(found("F0DC299D809B9700", Some(r"C:\Program Files\Zen Browser")).as_deref(), Some("zen.exe"));
        assert_eq!(found("F0DC299D809B9700", Some(r"c:\program files\zen browser\")).as_deref(), Some("zen.exe"));
        assert_eq!(found("Spotify.exe", None).as_deref(), Some("Spotify.exe"));
        assert_eq!(found("Chrome", None).as_deref(), Some("chrome.exe"));
        assert_eq!(found("Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod", None).as_deref(), Some("chrome.exe"));
        assert_eq!(found("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", None).as_deref(), Some("AppleMusic.exe"));
        assert_eq!(found(r"C:\Users\You\AppData\Roaming\Spotify\Spotify.exe", None).as_deref(), Some("Spotify.exe"));
        assert_eq!(found("vlc.exe", None), None);
        assert_eq!(found("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", None), None, "another Spotify");
        assert_eq!(found("Example.Player", None), None);
    }

    #[test]
    fn a_browsers_number_is_told_from_a_name() {
        assert!(is_number("F0DC299D809B9700") && is_number("308046B0AF4A39CB;PrivateBrowsingAUMID"));
        assert!(!is_number("Chrome") && !is_number("Spotify.exe") && !is_number("F0DC299D809B97") && !is_number(""));
    }

    #[test]
    fn a_program_that_has_gone_is_noticed() {
        let me = std::process::id();
        let h = open(me).unwrap();
        let at = began(h).unwrap();
        close(h);
        let here = Player { exe: "a.exe".into(), processes: vec![(u32::MAX - 3, 1), (me, at)] };
        assert!(here.runs());
        assert!(!Player { exe: "a.exe".into(), processes: vec![(me, at + 1)] }.runs(), "its number was given again");
        let gone = Player { exe: "a.exe".into(), processes: vec![(u32::MAX - 3, 1)] };
        assert!(!gone.runs());
        let (tx, rx) = std::sync::mpsc::channel();
        gone.when_gone(move || {
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(std::time::Duration::from_secs(5)).is_ok(), "told at once");
    }

    #[test]
    fn a_found_player_has_a_name() {
        pretend("F0DC299D809B9701", r"C:\None\Zen Browser\zen.exe");
        assert_eq!(name("f0dc299d809b9701").as_deref(), Some("Zen"));
        assert_eq!(name("0000000000000000"), None);
    }
}
