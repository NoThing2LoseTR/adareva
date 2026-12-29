use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

use windows::Win32::Security::Cryptography::{BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::Step;
use crate::config::data_dir;
use crate::i18n::tr;
use crate::log;
use crate::net::Net;

pub const VERSION: &str = super::table::FROM;
const SHA256: &str = "e065718e82a939eb547234567bcb9ded4016a3e9204d7c801c553403f8d625f4";
const SIZE: u64 = 180_255_687;
pub const MB: u32 = 180;

const PROGRAM: &str = "filee-cli.exe";
const ZIP: &str = "filee.zip";
const WANTED: &str = "wanted";

pub fn home() -> PathBuf {
    data_dir().join("filee")
}

pub fn home_in(dir: &Path) -> PathBuf {
    dir.join("data").join("filee")
}

pub fn own_data() -> PathBuf {
    home().join("data")
}

pub fn packs_in(dir: &Path) -> PathBuf {
    home_in(dir).join("data").join("engines")
}

pub fn pack_file(pack: &str, name: &str) -> Option<PathBuf> {
    fn find(dir: &Path, name: &str, deep: u8) -> Option<PathBuf> {
        let here = dir.join(name);
        if here.is_file() {
            return Some(here);
        }
        let inner = std::fs::read_dir(dir).ok().filter(|_| deep > 0)?;
        inner.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find_map(|p| find(&p, name, deep - 1))
    }
    find(&own_data().join("engines").join(pack), name, 4)
}

pub fn program() -> PathBuf {
    home().join(VERSION).join(PROGRAM)
}

pub fn ready() -> bool {
    program().is_file()
}

pub fn want(dir: &Path) {
    let home = home_in(dir);
    if let Err(e) = std::fs::create_dir_all(&home).and_then(|_| std::fs::write(home.join(WANTED), b"")) {
        log::debug(&format!("filee: {e}"));
    }
}

pub fn due() -> bool {
    !ready() && (home().join(WANTED).is_file() || !older(&home()).is_empty())
}

fn older(home: &Path) -> Vec<PathBuf> {
    let is_version = |n: &str| n.starts_with(|c: char| c.is_ascii_digit()) && n != VERSION;
    let Ok(all) = std::fs::read_dir(home) else { return Vec::new() };
    all.flatten().filter(|e| e.path().is_dir() && is_version(&e.file_name().to_string_lossy())).map(|e| e.path()).collect()
}

static GETTING: Mutex<()> = Mutex::new(());
static PART: AtomicU32 = AtomicU32::new(0);
static UNPACKING: AtomicBool = AtomicBool::new(false);

pub fn fetch(stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    let _mine = loop {
        match GETTING.try_lock() {
            Ok(g) => break g,
            Err(TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(TryLockError::WouldBlock) => {}
        }
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        say(if UNPACKING.load(Ordering::Relaxed) { Step::Unpacking } else { Step::Getting("Filee", MB) }, PART.load(Ordering::Relaxed) as f32 / 1000.0);
        std::thread::sleep(Duration::from_millis(100));
    };
    if ready() {
        return Ok(());
    }
    let done = get(&home(), stop, &|step, part| {
        UNPACKING.store(step == Step::Unpacking, Ordering::Relaxed);
        PART.store((part * 1000.0) as u32, Ordering::Relaxed);
        say(step, part);
    });
    PART.store(0, Ordering::Relaxed);
    UNPACKING.store(false, Ordering::Relaxed);
    done
}

fn get(home: &Path, stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    let no_room = |e: io::Error| cannot(k!("There is no room for the converter"), e);
    std::fs::create_dir_all(home).map_err(no_room)?;
    let zip = home.join(ZIP);
    say(Step::Getting("Filee", MB), 0.0);
    let got = download(&zip, stop, &|part| say(Step::Getting("Filee", MB), part));
    let unpacked = got.and_then(|_| {
        say(Step::Unpacking, 0.0);
        let part = home.join(format!("{VERSION}.part"));
        let _ = std::fs::remove_dir_all(&part);
        std::fs::create_dir_all(&part).map_err(no_room)?;
        let done = unpack(&part, stop).and_then(|_| {
            let place = home.join(VERSION);
            let _ = std::fs::remove_dir_all(&place);
            patiently(|| std::fs::rename(&part, &place)).map_err(no_room)
        });
        if done.is_err() {
            let _ = std::fs::remove_dir_all(&part);
        }
        done
    });
    let _ = std::fs::remove_file(&zip);
    unpacked?;
    let _ = std::fs::remove_file(home.join(WANTED));
    for old in older(home) {
        if let Err(e) = std::fs::remove_dir_all(&old) {
            log::debug(&format!("filee: {} is still there: {e}", old.display()));
        }
    }
    Ok(())
}

fn address() -> String {
    format!("https://github.com/KnifeLemon/Filee/releases/download/v{VERSION}/Filee-{VERSION}-win-Portable.zip")
}

fn cannot(what: &str, e: impl std::fmt::Display) -> String {
    log::debug(&format!("filee: {what}: {e}"));
    tr(what).to_string()
}

const NOT_GOT: &str = k!("The converter couldn't be downloaded. Check the internet connection and try again.");

fn download(to: &Path, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<(), String> {
    let mut file = File::create(to).map_err(|e| cannot(k!("There is no room for the converter"), e))?;
    let mut sum = Sum::new().map_err(|e| cannot(NOT_GOT, e))?;
    let (mut got, mut full) = (0u64, None);
    let net = Net::new().map_err(|e| cannot(NOT_GOT, e))?;
    let there = net.pieces(&address(), &mut |piece| {
        if stop.load(Ordering::Relaxed) || got + piece.len() as u64 > SIZE {
            return false;
        }
        if let Err(e) = file.write_all(piece).and_then(|_| sum.add(piece).map_err(io::Error::from)) {
            full = Some(e);
            return false;
        }
        got += piece.len() as u64;
        part(got as f32 / SIZE as f32);
        true
    });
    if stop.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    if let Some(e) = full {
        return Err(cannot(k!("There is no room for the converter"), e));
    }
    match there {
        Ok(true) => {}
        Ok(false) => return Err(cannot(NOT_GOT, "the page isn't there")),
        Err(e) => return Err(cannot(NOT_GOT, e)),
    }
    file.flush().map_err(|e| cannot(k!("There is no room for the converter"), e))?;
    let found = sum.done().map_err(|e| cannot(NOT_GOT, e))?;
    if got != SIZE || found != SHA256 {
        return Err(cannot(NOT_GOT, format!("{got} bytes, {found}: not the file it should be")));
    }
    Ok(())
}

fn unpack(into: &Path, stop: &AtomicBool) -> Result<(), String> {
    let says = |e: &dyn std::fmt::Display| cannot(k!("The converter couldn't be unpacked"), e);
    let mut child = Command::new(system_dir().join("tar.exe"))
        .arg("-xf")
        .arg(format!("..\\{ZIP}"))
        .current_dir(into)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|e| says(&e))?;
    let ended = loop {
        if let Some(how) = child.try_wait().map_err(|e| says(&e))? {
            break how;
        }
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(String::new());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if !ended.success() || !into.join(PROGRAM).is_file() {
        return Err(says(&ended));
    }
    Ok(())
}

fn system_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() { PathBuf::from(r"C:\Windows\System32") } else { PathBuf::from(String::from_utf16_lossy(&buf[..n])) }
}

fn patiently(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let since = Instant::now();
    loop {
        match act() {
            Err(e) if e.kind() != ErrorKind::NotFound && since.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(250)),
            done => return done,
        }
    }
}

struct Sum(BCRYPT_HASH_HANDLE);

impl Sum {
    fn new() -> windows::core::Result<Sum> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).ok()? };
        Ok(Sum(h))
    }

    fn add(&mut self, bytes: &[u8]) -> windows::core::Result<()> {
        unsafe { BCryptHashData(self.0, bytes, 0).ok() }
    }

    fn done(self) -> windows::core::Result<String> {
        let mut out = [0u8; 32];
        unsafe { BCryptFinishHash(self.0, &mut out, 0).ok()? };
        Ok(out.iter().map(|b| format!("{b:02x}")).collect())
    }
}

impl Drop for Sum {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sum_is_the_same_in_pieces() {
        let of = |pieces: &[&[u8]]| {
            let mut s = Sum::new().unwrap();
            pieces.iter().for_each(|p| s.add(p).unwrap());
            s.done().unwrap()
        };
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!((of(&[b"abc"]).as_str(), of(&[b"a", b"", b"bc"]).as_str()), (abc, abc));
        assert_eq!(SHA256.len(), 64);
    }

    #[test]
    fn older_versions_are_found_by_their_folders() {
        let home = std::env::temp_dir().join(format!("np-filee-{}", std::process::id()));
        for d in ["2.6.0", VERSION, "data", "2.8.0.part"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::write(home.join("2.5.txt"), b"").unwrap();
        let mut names: Vec<String> = older(&home).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["2.6.0", "2.8.0.part"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_setup_asks_for_it_in_the_apps_own_folder() {
        let dir = std::env::temp_dir().join(format!("np-filee-want-{}", std::process::id()));
        want(&dir);
        assert!(dir.join(r"data\filee").join(WANTED).is_file());
        assert_eq!(packs_in(&dir), dir.join(r"data\filee\data\engines"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "downloads 180 MB"]
    fn it_is_fetched_checked_and_unpacked() {
        let home = PathBuf::from(std::env::var("NP_FILEE").expect("NP_FILEE"));
        get(&home, &AtomicBool::new(false), &|s, p| println!("{s:?} {p:.2}")).unwrap();
        assert!(home.join(VERSION).join(PROGRAM).is_file() && !home.join(ZIP).exists());
    }
}
