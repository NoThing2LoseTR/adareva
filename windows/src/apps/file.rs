use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS, FileOpenDialog, IFileOpenDialog, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    SIGDN_FILESYSPATH, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::{MAX_NAME, MOST, News, entry};
use crate::config::AiApp;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::log;
use crate::search::AppItem;
use crate::taskbar::pins::invoke_item_in;

const KINDS: &str = "*.exe;*.lnk;*.url;*.appref-ms;*.vbs;*.vbe;*.js;*.wsf;*.bat;*.cmd;*.ps1;*.ahk;*.py;*.pyw;*.jar;*.msc;*.cpl";
const OWN_PICTURE: [&str; 4] = ["exe", "lnk", "url", "appref-ms"];
const LEAST: usize = 4;

pub fn is_file(target: &str) -> bool {
    let b = target.as_bytes();
    let drive = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let share = target.strip_prefix(r"\\").is_some_and(|t| !t.starts_with(['?', '.', '\\']) && t.split('\\').filter(|p| !p.is_empty()).count() >= 3);
    (drive || share) && !target.ends_with('\\') && !target.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?' | '/'))
}

fn ending(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn about<'a>(stem: &str, start: &'a [AppItem]) -> Option<&'a AppItem> {
    let s = stem.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let named = |name: &str| s.match_indices(name).any(|(i, _)| edge(s[..i].chars().next_back()) && edge(s[i + name.len()..].chars().next()));
    let same = start.iter().find(|a| a.name.to_lowercase() == s);
    same.or_else(|| start.iter().filter(|a| a.name.chars().count() >= LEAST && named(&a.name.to_lowercase())).max_by_key(|a| a.name.chars().count()))
}

pub fn with_file(list: &[AiApp], path: &str, start: &[AppItem]) -> (Vec<AiApp>, String) {
    if let Some(there) = list.iter().find(|a| a.target.eq_ignore_ascii_case(path)) {
        return (list.to_vec(), there.name.clone());
    }
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let app = about(&stem, start);
    let same = app.filter(|a| a.name.to_lowercase() == stem.to_lowercase()).map(entry);
    let own = OWN_PICTURE.contains(&ending(path).as_str());
    let new = AiApp {
        name: same.as_ref().map_or_else(|| stem.chars().take(MAX_NAME).collect(), |a| a.name.clone()),
        target: path.to_string(),
        icon: app.filter(|_| !own).map(|a| entry(a).target).unwrap_or_default(),
    };
    let name = new.name.clone();
    let mut out = list.to_vec();
    match same.and_then(|a| out.iter().position(|o| o.target.eq_ignore_ascii_case(&a.target))) {
        Some(i) => out[i] = new,
        None if out.len() < MOST => out.push(new),
        None => {}
    }
    (out, name)
}

pub fn pick(tx: EventSender) {
    static UP: AtomicBool = AtomicBool::new(false);
    if UP.swap(true, Ordering::Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new().name("app-file".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if let Ok(path) = ask() {
            tx.send(AppEvent::Apps(News::Picked(path)));
        }
        UP.store(false, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        UP.store(false, Ordering::Relaxed);
        log::debug(&format!("file dialog thread failed: {e}"));
    }
}

fn ask() -> Result<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS)?;
        dialog.SetTitle(&HSTRING::from(tr("Add an app")))?;
        let (name, kinds, all) = (HSTRING::from(tr("Programs and scripts")), HSTRING::from(KINDS), HSTRING::from(tr("All files")));
        dialog.SetFileTypes(&[
            COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(kinds.as_ptr()) },
            COMDLG_FILTERSPEC { pszName: PCWSTR(all.as_ptr()), pszSpec: w!("*.*") },
        ])?;
        dialog.Show(None)?;
        let p = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(s)
    }
}

pub fn open(name: String, path: String, tx: EventSender) {
    let spawned = std::thread::Builder::new().name("open-file".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let folder = folder_of(&path);
        let done = if ending(&path) == "ps1" { run_powershell(&path, folder.as_deref()) } else { invoke_item_in(&path, folder.as_deref()) };
        if !done {
            log::debug("apps: a file did not open");
            tx.send(AppEvent::Apps(News::NotOpened(name)));
        }
    });
    if let Err(e) = spawned {
        log::debug(&format!("opening a file failed: {e}"));
    }
}

fn folder_of(path: &str) -> Option<String> {
    Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).filter(|p| !p.is_empty())
}

fn powershell_args(path: &str) -> String {
    format!("-ExecutionPolicy Bypass -File \"{path}\"")
}

fn run_powershell(path: &str, folder: Option<&str>) -> bool {
    if !Path::new(path).is_file() {
        return false;
    }
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let exe = HSTRING::from(format!(r"{}\WindowsPowerShell\v1.0\powershell.exe", String::from_utf16_lossy(&buf[..n.min(buf.len())])));
    let (args, folder) = (HSTRING::from(powershell_args(path)), folder.map(HSTRING::from));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> Vec<AppItem> {
        let app = |name: &str, id: &str| AppItem { name: name.into(), id: id.into() };
        super::super::sorted(vec![app("Vesktop", "dev.vencord.vesktop"), app("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App"), app("Steam", "Valve.Steam"), app("Not", "a.not")])
    }

    #[test]
    fn a_file_is_named_by_its_full_path() {
        for good in [r"C:\Betikler\vesktop.vbs", r"D:\a.bat", r"\\nas\ortak\oyna.cmd", r"C:\Users\me\Masaüstü\Vesktop Başlat.vbs"] {
            assert!(is_file(good), "{good}");
        }
        for bad in ["vesktop.vbs", r"C:\", r"C:\Betikler\", r"C:vesktop.vbs", "/usr/bin/x", r"\\?\C:\a.vbs", r"\\.\pipe\x", r"\\nas\ortak", r#"C:\a" b.vbs"#, "C:\\a\nb.vbs", r"shell:startup", "https://a.b/c.vbs", ""] {
            assert!(!is_file(bad), "{bad}");
        }
    }

    #[test]
    fn a_script_named_like_an_app_on_the_tab_starts_it_from_now_on() {
        let apps = start();
        let tab: Vec<AiApp> = ["Paint", "Vesktop", "Steam"].iter().map(|n| entry(apps.iter().find(|a| a.name == *n).unwrap())).collect();
        let (list, name) = with_file(&tab, r"C:\Betikler\vesktop.vbs", &apps);
        assert_eq!(name, "Vesktop");
        assert_eq!(list.len(), 3, "in its place");
        assert_eq!(list[1], AiApp { name: "Vesktop".into(), target: r"C:\Betikler\vesktop.vbs".into(), icon: r"shell:AppsFolder\dev.vencord.vesktop".into() });
        assert_eq!((&list[0], &list[2]), (&tab[0], &tab[2]));
        assert_eq!(with_file(&list, r"c:\betikler\VESKTOP.vbs", &apps).0, list);
        let (list, _) = with_file(&tab[..1], r"C:\Betikler\vesktop.vbs", &apps);
        assert_eq!(list.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Paint", "Vesktop"]);
    }

    #[test]
    fn other_files_come_at_the_end_with_the_picture_of_what_they_are_about() {
        let apps = start();
        let tab = vec![entry(apps.iter().find(|a| a.name == "Vesktop").unwrap())];
        let (list, name) = with_file(&tab, r"C:\Betikler\vesktop_başlat.vbs", &apps);
        assert_eq!((name.as_str(), list.len()), ("vesktop_başlat", 2));
        assert_eq!(list[1].icon, tab[0].target, "a script about Vesktop shows Vesktop's picture");
        assert_eq!(with_file(&tab, r"C:\x\Vesktop.exe", &apps).0[0].icon, "", "a program has its own");
        assert_eq!(with_file(&tab, r"C:\x\notlar.bat", &apps).0[1].icon, "", "a short name in a word is no name");
        assert_eq!(with_file(&tab, r"C:\x\yedek al.bat", &[]).0[1], AiApp { name: "yedek al".into(), target: r"C:\x\yedek al.bat".into(), icon: String::new() });
        let full: Vec<AiApp> = (0..MOST).map(|i| AiApp { name: format!("a{i}"), target: format!(r"C:\a{i}.bat"), ..AiApp::default() }).collect();
        assert_eq!(with_file(&full, r"C:\b.bat", &apps).0, full);
    }

    #[test]
    #[ignore = "starts programs"]
    fn a_script_runs_where_it_is() {
        let dir = std::env::temp_dir().join(format!("adareva betik {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bir.bat"), "@echo off\r\necho tamam> bat.txt\r\n").unwrap();
        std::fs::write(dir.join("iki.vbs"), "CreateObject(\"Scripting.FileSystemObject\").CreateTextFile(\"vbs.txt\").Write \"tamam\"\r\n").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        for name in ["bir.bat", "iki.vbs", "yok.vbs"] {
            let path = dir.join(name).to_string_lossy().into_owned();
            let tx = tx.clone();
            std::thread::spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                }
                let _ = tx.send((name, invoke_item_in(&path, folder_of(&path).as_deref())));
            });
        }
        let mut done: Vec<(&str, bool)> = (0..3).map(|_| rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap()).collect();
        done.sort();
        assert_eq!(done, [("bir.bat", true), ("iki.vbs", true), ("yok.vbs", false)]);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < end && !(dir.join("bat.txt").exists() && dir.join("vbs.txt").exists()) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let made = (dir.join("bat.txt").exists(), dir.join("vbs.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(made, (true, true));
    }

    #[test]
    fn a_file_starts_in_its_own_folder() {
        assert_eq!(folder_of(r"C:\Betikler\vesktop.vbs").as_deref(), Some(r"C:\Betikler"));
        assert_eq!(folder_of(r"D:\a.bat").as_deref(), Some(r"D:\"));
        assert_eq!(powershell_args(r"C:\a b\c.ps1"), r#"-ExecutionPolicy Bypass -File "C:\a b\c.ps1""#);
    }
}
