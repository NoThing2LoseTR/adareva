use std::ffi::c_void;
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, LookupAccountNameW, OBJECT_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SID_NAME_USE,
};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_READ_ATTRIBUTES, GETFINALPATHNAMEBYHANDLE_FLAGS,
    GetFileInformationByHandle, GetFinalPathNameByHandleW, MOVE_FILE_FLAGS, MoveFileExW, READ_CONTROL,
};
use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SESSION, WTS_INFO_CLASS, WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName};
use windows::Win32::UI::Shell::{FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Profile};
use windows::core::{Error, HSTRING, PWSTR, Result};

use crate::controls::system::windows_folder;
use crate::setup::install::known;

const FULL: [&str; 2] = ["A;OICI;FA;;;SY", "A;OICI;FA;;;BA"];
const READS: &str = "A;OICI;0x1200a9;;;";
const AT_THE_PC: &str = "IU";

struct Rights(PSECURITY_DESCRIPTOR);

impl Rights {
    fn of(sddl: &str) -> Result<Rights> {
        let mut d = PSECURITY_DESCRIPTOR::default();
        unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(sddl), SDDL_REVISION_1, &mut d, None) }?;
        Ok(Rights(d))
    }
}

impl Drop for Rights {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

fn words(readers: &[String]) -> String {
    let all: String = FULL.iter().map(|f| format!("({f})")).chain(readers.iter().map(|r| format!("({READS}{r})"))).collect();
    format!("O:BAD:PAI{all}")
}

fn readers_of(sddl: &str) -> Option<Vec<String>> {
    let (flags, aces) = sddl.strip_prefix("O:BA")?.split_once("D:")?.1.split_once('(')?;
    let aces: Vec<&str> = aces.strip_suffix(')')?.split(")(").collect();
    let ours = flags.contains('P') && FULL.iter().all(|f| aces.contains(f));
    let others: Option<Vec<String>> = aces.iter().filter(|a| !FULL.contains(a)).map(|a| a.strip_prefix(READS).map(String::from)).collect();
    others.filter(|_| ours)
}

const WHAT: OBJECT_SECURITY_INFORMATION = OBJECT_SECURITY_INFORMATION(OWNER_SECURITY_INFORMATION.0 | DACL_SECURITY_INFORMATION.0);

fn rights_of(open: &File) -> Option<String> {
    unsafe {
        let mut d = PSECURITY_DESCRIPTOR::default();
        GetSecurityInfo(handle(open), SE_FILE_OBJECT, WHAT, None, None, None, None, Some(&mut d)).ok().ok()?;
        let d = Rights(d);
        let mut text = PWSTR::null();
        ConvertSecurityDescriptorToStringSecurityDescriptorW(d.0, SDDL_REVISION_1, WHAT, &mut text, None).ok()?;
        taken(text)
    }
}

unsafe fn taken(text: PWSTR) -> Option<String> {
    let s = unsafe { text.to_string() }.ok();
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    s
}

fn who_is_here() -> Option<String> {
    let said = |what: WTS_INFO_CLASS| unsafe {
        let (mut p, mut n) = (PWSTR::null(), 0);
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, what, &mut p, &mut n).ok()?;
        let s = p.to_string().ok();
        WTSFreeMemory(p.0.cast());
        s.filter(|s| !s.is_empty())
    };
    let name = HSTRING::from(format!(r"{}\{}", said(WTSDomainName)?, said(WTSUserName)?));
    let (mut sid, mut domain) = ([0u64; 16], [0u16; 256]);
    let (mut sid_len, mut domain_len, mut kind) = (size_of_val(&sid) as u32, domain.len() as u32, SID_NAME_USE::default());
    unsafe {
        let sid = PSID(sid.as_mut_ptr().cast());
        LookupAccountNameW(None, &name, Some(sid), &mut sid_len, Some(PWSTR(domain.as_mut_ptr())), &mut domain_len, &mut kind).ok()?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        taken(text)
    }
}

fn is_link(m: &Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
}

fn handle(open: &File) -> HANDLE {
    HANDLE(open.as_raw_handle())
}

fn itself(path: &Path, rights: u32) -> io::Result<File> {
    OpenOptions::new().access_mode(rights).custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0).open(path)
}

fn names(open: &File) -> u32 {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(handle(open), &mut info) }.is_ok() { info.nNumberOfLinks } else { u32::MAX }
}

fn place(open: &File) -> String {
    let mut buf = vec![0u16; 33_000];
    let n = unsafe { GetFinalPathNameByHandleW(handle(open), &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
    String::from_utf16_lossy(buf.get(..n).unwrap_or_default())
}

fn copied(from: &Path, to: &Path, place_of_it: &Path) -> io::Result<()> {
    let mut old = itself(from, FILE_GENERIC_READ.0)?;
    let m = old.metadata()?;
    if !m.is_file() || is_link(&m) || names(&old) != 1 || place(&old).to_lowercase() != place_of_it.to_string_lossy().to_lowercase() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut new = OpenOptions::new().write(true).create_new(true).open(to)?;
    io::copy(&mut old, &mut new)?;
    new.set_modified(m.modified()?)
}

fn carried(from: &Path, to: &Path, place: &Path, deep: u32) -> bool {
    let Ok(all) = std::fs::read_dir(from) else { return false };
    let mut whole = true;
    for e in all {
        let Ok(e) = e else { return false };
        let (old, new, place) = (e.path(), to.join(e.file_name()), place.join(e.file_name()));
        whole &= match std::fs::symlink_metadata(&old) {
            Ok(m) if is_link(&m) => false,
            Ok(m) if m.is_dir() => deep > 0 && std::fs::create_dir(&new).is_ok() && carried(&old, &new, &place, deep - 1),
            Ok(_) => copied(&old, &new, &place).is_ok(),
            Err(_) => false,
        };
    }
    whole
}

fn aside(dir: &Path) -> Result<PathBuf> {
    let mut tries = 0;
    let mut n = 2;
    loop {
        let to = PathBuf::from(format!("{} ({n})", dir.display()));
        match unsafe { MoveFileExW(&HSTRING::from(dir), &HSTRING::from(to.as_path()), MOVE_FILE_FLAGS(0)) } {
            Ok(()) => return Ok(to),
            Err(_) if n < 100 && std::fs::symlink_metadata(&to).is_ok() => n += 1,
            Err(_) if tries < 8 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(e),
        }
    }
}

pub fn own(dir: &Path) -> Result<()> {
    let here = who_is_here().unwrap_or_else(|| AT_THE_PC.into());
    let there = itself(dir, READ_CONTROL.0 | FILE_READ_ATTRIBUTES.0);
    if there.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
        return make(dir, &Rights::of(&words(&[here]))?);
    }
    let real = there.ok().filter(|f| f.metadata().is_ok_and(|m| m.is_dir() && !is_link(&m)));
    let Some(mut readers) = real.as_ref().and_then(rights_of).as_deref().and_then(readers_of) else {
        drop(real);
        let old = aside(dir)?;
        make(dir, &Rights::of(&words(&[here]))?)?;
        let place = dir.parent().and_then(|p| p.canonicalize().ok()).unwrap_or_default().join(old.file_name().unwrap_or_default());
        let gone = match std::fs::symlink_metadata(&old) {
            Ok(m) if is_link(&m) => std::fs::remove_dir(&old).or_else(|_| std::fs::remove_file(&old)),
            _ if carried(&old, dir, &place, 8) => std::fs::remove_dir_all(&old),
            _ => Ok(()),
        };
        if gone.is_err() || old.exists() {
            crate::log::debug(&format!("upkeep: {} stays", old.display()));
        }
        return Ok(());
    };
    if readers.contains(&here) {
        return Ok(());
    }
    readers.dedup();
    readers.push(here);
    let rights = Rights::of(&words(&readers))?;
    let what = OBJECT_SECURITY_INFORMATION(WHAT.0 | PROTECTED_DACL_SECURITY_INFORMATION.0);
    let (mut owner, mut list, mut there, mut usual) = (PSID::default(), std::ptr::null_mut::<ACL>(), false.into(), false.into());
    unsafe {
        GetSecurityDescriptorOwner(rights.0, &mut owner, &mut usual)?;
        GetSecurityDescriptorDacl(rights.0, &mut there, &mut list, &mut usual)?;
        SetNamedSecurityInfoW(&HSTRING::from(dir), SE_FILE_OBJECT, what, Some(owner), None, Some(list), None).ok()
    }
}

fn make(dir: &Path, rights: &Rights) -> Result<()> {
    let with = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: rights.0.0.cast::<c_void>(), bInheritHandle: false.into() };
    unsafe { CreateDirectoryW(&HSTRING::from(dir), Some(&with)) }
}

pub struct Apart {
    pub path: PathBuf,
}

impl Apart {
    pub fn new() -> Result<Apart> {
        Self::new_in(&windows_folder().ok_or_else(Error::from_thread)?.join("Temp"))
    }

    pub fn new_in(dir: &Path) -> Result<Apart> {
        let path = dir.join(format!("adareva-bakim-{:032x}", windows::core::GUID::new()?.to_u128()));
        make(&path, &Rights::of(&words(&[]))?)?;
        Ok(Apart { path })
    }
}

impl Drop for Apart {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn is_a_lever(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["COR_", "CORECLR_", "COMPLUS_", "DOTNET_", "DEVPATH", "PSMODULE", "PSEXECUTION", "__PS"].iter().any(|p| name.starts_with(p))
}

pub fn environment(run: &mut Command, temp: &Path) {
    for (name, _) in std::env::vars_os() {
        if is_a_lever(&name.to_string_lossy()) {
            run.env_remove(name);
        }
    }
    if let Some(windows) = windows_folder() {
        let system = windows.join("System32");
        let ours = [system.clone(), windows.clone(), system.join("Wbem"), system.join(r"WindowsPowerShell\v1.0")];
        let rest = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = std::env::join_paths(ours.into_iter().chain(std::env::split_paths(&rest))) {
            run.env("PATH", path);
        }
        run.env("SystemRoot", &windows).env("windir", &windows).env("ComSpec", system.join("cmd.exe"));
        run.env("SystemDrive", windows.to_string_lossy().chars().take(2).collect::<String>());
    }
    run.env("PATHEXT", ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC");
    let folders = [
        (&FOLDERID_ProgramFiles, &["ProgramFiles", "ProgramW6432"][..]),
        (&FOLDERID_ProgramFilesX86, &["ProgramFiles(x86)"]),
        (&FOLDERID_ProgramData, &["ProgramData", "ALLUSERSPROFILE"]),
        (&FOLDERID_Profile, &["USERPROFILE"]),
    ];
    for (folder, names) in folders {
        if let Some(path) = known(folder) {
            for name in names {
                run.env(name, &path);
            }
        }
    }
    run.env("TEMP", temp).env("TMP", temp);
}

pub fn anew(file: &Path, open: impl Fn(&Path) -> io::Result<std::fs::File>) -> io::Result<Option<std::fs::File>> {
    const HELD: Option<i32> = Some(windows::Win32::Foundation::ERROR_SHARING_VIOLATION.0 as i32);
    let mut tries = 0;
    loop {
        let done = match std::fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => open(file),
        };
        tries += 1;
        match done {
            Ok(f) => return Ok(Some(f)),
            Err(_) if tries < 8 => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) if e.raw_os_error() == HELD => return Ok(None),
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("adareva-guarded-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_folder_of_ours_is_known_again() {
        let one = "S-1-5-21-1-2-3-1001".to_string();
        assert_eq!(readers_of(&words(std::slice::from_ref(&one))), Some(vec![one.clone()]));
        assert_eq!(readers_of(&words(&[])), Some(vec![]));
        for not in [
            "",
            "O:BAD:AI(A;OICIID;FA;;;BA)(A;OICIID;FA;;;SY)(A;OICIID;0x1200a9;;;BU)(A;ID;0x1301bf;;;AU)(A;OICIIOID;SDGXGWGR;;;AU)",
            "O:S-1-5-21-1-2-3-1002D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)",
            "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;AU)",
            "O:BAD:AI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)",
            "O:BAD:PAI(A;OICI;FA;;;SY)",
            "O:BAD:P",
        ] {
            assert_eq!(readers_of(not), None, "{not}");
        }
    }

    #[test]
    fn an_earlier_folder_is_put_aside_and_what_was_in_it_copied() {
        let dir = folder("own");
        let aside = PathBuf::from(format!("{} (2)", dir.display()));
        std::fs::create_dir_all(dir.join("Raporlar")).unwrap();
        std::fs::write(dir.join(r"Raporlar\a.txt"), "a").unwrap();
        std::fs::write(dir.join("orijinal-ayarlar.json"), "[]").unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(9_000_000);
        File::options().write(true).open(dir.join(r"Raporlar\a.txt")).unwrap().set_modified(long_ago).unwrap();
        own(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(r"Raporlar\a.txt")).unwrap(), "a");
        assert_eq!(std::fs::read_to_string(dir.join("orijinal-ayarlar.json")).unwrap(), "[]");
        let kept = std::fs::metadata(dir.join(r"Raporlar\a.txt")).unwrap().modified().unwrap();
        assert!(kept.duration_since(long_ago).unwrap_or_default().as_secs() < 3, "{kept:?}");
        assert!(!aside.exists(), "all of it is in the new one");
        let told = itself(&dir, READ_CONTROL.0).ok().as_ref().and_then(rights_of);
        println!("{told:?}");
        let ours = told.as_deref().and_then(readers_of);
        let made = std::fs::metadata(&dir).unwrap().creation_time();
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        own(&dir).unwrap();
        assert!(dir.join("b.txt").exists() && !aside.exists());
        assert!(ours.is_none() || std::fs::metadata(&dir).unwrap().creation_time() == made);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_leads_elsewhere_isnt_copied_and_the_old_folder_stays() {
        let (dir, elsewhere) = (folder("lead"), folder("lead-elsewhere"));
        let aside = PathBuf::from(format!("{} (2)", dir.display()));
        for d in [&dir.join("in"), &elsewhere] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(elsewhere.join("secret.txt"), "secret").unwrap();
        std::fs::hard_link(elsewhere.join("secret.txt"), dir.join(r"in\adareva-cikti.txt")).unwrap();
        std::fs::write(dir.join(r"in\own.txt"), "own").unwrap();
        own(&dir).unwrap();
        assert!(!dir.join(r"in\adareva-cikti.txt").exists() && dir.join(r"in\own.txt").exists());
        assert!(aside.join(r"in\adareva-cikti.txt").exists(), "nothing of anybody's is deleted that isn't in the new one");
        assert!(copied(&elsewhere.join("secret.txt"), &dir.join("x"), &dir.join("secret.txt")).is_err() && !dir.join("x").exists());
        let place = elsewhere.canonicalize().unwrap().join("SECRET.txt");
        std::fs::remove_dir_all(&aside).unwrap();
        copied(&elsewhere.join("secret.txt"), &dir.join("x"), &place).unwrap();
        std::fs::create_dir_all(&aside).unwrap();
        let other = folder("lead-3");
        std::fs::create_dir_all(&other).unwrap();
        let first = super::aside(&other).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let second = super::aside(&other).unwrap();
        assert!(first.to_string_lossy().ends_with(" (2)") && second.to_string_lossy().ends_with(" (3)"), "{second:?}");
        for d in [&dir, &elsewhere, &aside, &first, &second] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn who_is_at_the_pc_has_a_number() {
        let sid = who_is_here();
        assert!(sid.as_deref().is_none_or(|s| s.starts_with("S-1-")), "{sid:?}");
        assert!(Rights::of(&words(&[sid.unwrap_or(AT_THE_PC.into())])).is_ok());
    }

    #[test]
    fn a_file_is_begun_anew_and_held() {
        let dir = folder("anew");
        std::fs::create_dir_all(&dir).unwrap();
        let (file, elsewhere) = (dir.join("cikti.txt"), dir.join("elsewhere.txt"));
        std::fs::write(&elsewhere, "important").unwrap();
        std::fs::hard_link(&elsewhere, &file).unwrap();
        let open = |f: &Path| OpenOptions::new().write(true).create_new(true).share_mode(windows::Win32::Storage::FileSystem::FILE_SHARE_READ.0).open(f);
        let held = anew(&file, open).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "important", "what had its name isn't written into");
        assert!(anew(&file, open).unwrap().is_none(), "one holds it");
        drop(held);
        assert!(anew(&file, open).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_apart_goes_with_its_owner() {
        let apart = Apart::new_in(&std::env::temp_dir()).unwrap();
        let path = apart.path.clone();
        std::fs::create_dir(path.join("in")).unwrap();
        std::fs::write(path.join(r"in\a"), "a").unwrap();
        drop(apart);
        assert!(!path.exists());
    }

    #[test]
    fn the_users_variables_have_no_say() {
        for bad in ["COR_ENABLE_PROFILING", "cor_profiler_path_64", "COMPLUS_Version", "CORECLR_PROFILER", "PSModulePath", "DOTNET_STARTUP_HOOKS", "__PSLockdownPolicy"] {
            assert!(is_a_lever(bad), "{bad}");
        }
        assert!(!["Path", "COMPUTERNAME", "LOCALAPPDATA", "ADAREVA_BAKIM", "ComSpec"].into_iter().any(is_a_lever));
        let temp = std::env::temp_dir().join("apart");
        let mut run = Command::new(crate::controls::system::system32("cmd.exe").unwrap());
        run.args(["/c", "set"]).env("COR_PROFILER_PATH", r"C:\evil.dll").env("windir", r"C:\evil");
        environment(&mut run, &temp);
        let got: std::collections::HashMap<String, String> =
            String::from_utf8_lossy(&run.output().unwrap().stdout).lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_uppercase(), v.trim().to_string())).collect();
        let windows = windows_folder().unwrap().to_string_lossy().to_string();
        assert_eq!((got["WINDIR"].as_str(), got["TEMP"].as_str(), got["TMP"].as_str()), (windows.as_str(), &*temp.to_string_lossy(), &*temp.to_string_lossy()));
        assert!(got["PATH"].to_lowercase().starts_with(&format!(r"{windows}\system32;{windows};").to_lowercase()), "{}", got["PATH"]);
        assert!(got["SYSTEMDRIVE"].len() == 2 && got.contains_key("PROGRAMFILES"));
    }
}
