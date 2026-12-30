use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sevenz_rust2::{ArchiveReader, EntryDecision, Password};
use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
use windows::Win32::Security::Cryptography::{BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData};

use super::kits::KITS;
use super::{Step, engine};
use crate::i18n::tr;
use crate::net::Net;
use crate::{brand, log};

#[derive(Debug, PartialEq)]
pub struct Kit {
    pub id: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub open: u64,
    pub folders: &'static [&'static str],
}

const MARK: &str = ".kit";
const FILEES: &str = ".filee-component";
const SPARE: u64 = 1024 * 1024 * 1024;
const NO_ROOM: &str = k!("There is no room for the download");
const NOT_GOT: &str = k!("The download didn't work. Check the internet connection and try again.");
const NOT_UNPACKED: &str = k!("What was downloaded couldn't be unpacked");

fn cannot(what: &str, e: impl std::fmt::Display) -> String {
    log::debug(&format!("kit: {what}: {e}"));
    tr(what).to_string()
}

pub fn of(id: &str) -> Option<&'static Kit> {
    KITS.iter().find(|k| k.id == id)
}

pub fn reads_no_dvds() -> bool {
    engine::own_data().join("engines").join("ffmpeg").join(MARK).is_file()
}

impl Kit {
    fn program(&self) -> &'static str {
        match self.id {
            "filee" => engine::PROGRAM,
            "ghostscript" => "gswin64c.exe",
            "ffmpeg" => "ffmpeg.exe",
            "pandoc" => "pandoc.exe",
            _ => "tesseract.exe",
        }
    }

    fn main(&self) -> &'static str {
        let own = |f: &&&str| f.ends_with(self.id) || **f == engine::VERSION;
        self.folders.iter().find(own).copied().unwrap_or_default()
    }

    pub fn is_here(&self) -> bool {
        self.works_in(&engine::home())
    }

    fn works_in(&self, home: &Path) -> bool {
        let main = home.join(self.main());
        self.folders.iter().all(|f| home.join(f).is_dir()) && (!main.join(MARK).is_file() || main.join(self.program()).is_file())
    }

    pub fn is_old(&self) -> bool {
        let home = engine::home();
        self.is_here() && !self.is_in(&home)
    }

    fn is_in(&self, home: &Path) -> bool {
        self.works_in(home) && self.folders.iter().all(|f| self.stands(&home.join(f)))
    }

    fn stands(&self, place: &Path) -> bool {
        let whole = !place.ends_with(self.main()) || place.join(self.program()).is_file();
        place.is_dir() && (place.join(FILEES).exists() || std::fs::read_to_string(place.join(MARK)).map_or(true, |of| of == self.file && whole))
    }

    pub fn mb(&self) -> u32 {
        (self.size as f64 / 1e6).round().max(1.0) as u32
    }
}

pub fn get(kit: &'static Kit, stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    let home = engine::home();
    if kit.is_in(&home) {
        return Ok(());
    }
    fetch(kit, brand::KITS, &home, stop, say)
}

fn fetch(kit: &Kit, from: &str, home: &Path, stop: &AtomicBool, say: &dyn Fn(Step, f32)) -> Result<(), String> {
    say(Step::Getting(kit.name, kit.mb()), 0.0);
    std::fs::create_dir_all(home).map_err(|e| cannot(NO_ROOM, e))?;
    if !has_room(home, kit.size + kit.open) {
        return Err(cannot(NO_ROOM, "the drive is nearly full"));
    }
    let file = home.join("kit.part");
    let done = download(kit, &format!("{from}{}", kit.file), &file, stop, &|part| say(Step::Getting(kit.name, kit.mb()), part)).and_then(|_| {
        say(Step::Unpacking, 0.0);
        let archive = File::open(&file).map_err(|e| cannot(NOT_UNPACKED, e))?;
        unpack(kit, BufReader::new(archive), home, stop, &|part| say(Step::Unpacking, part))
    });
    let _ = std::fs::remove_file(&file);
    done
}

fn has_room(home: &Path, more: u64) -> bool {
    crate::upkeep::facts::space(home).is_none_or(|(free, _)| free >= more + SPARE)
}

pub fn may(kits: &[&Kit]) -> bool {
    let paid = || NetworkInformation::GetInternetConnectionProfile()?.GetConnectionCost()?.NetworkCostType();
    if matches!(paid(), Ok(NetworkCostType::Fixed | NetworkCostType::Variable)) {
        return false;
    }
    let home = engine::home();
    let _ = std::fs::create_dir_all(&home);
    has_room(&home, kits.iter().map(|k| k.size + k.open).sum())
}

fn download(kit: &Kit, address: &str, to: &Path, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<(), String> {
    let mut file = File::create(to).map_err(|e| cannot(NO_ROOM, e))?;
    let mut sum = Sum::new().map_err(|e| cannot(NOT_GOT, e))?;
    let (mut got, mut full) = (0u64, None);
    let net = Net::new().map_err(|e| cannot(NOT_GOT, e))?;
    let there = net.pieces(address, &mut |piece| {
        if stop.load(Ordering::Relaxed) || got + piece.len() as u64 > kit.size {
            return false;
        }
        if let Err(e) = file.write_all(piece).and_then(|_| sum.add(piece).map_err(io::Error::from)) {
            full = Some(e);
            return false;
        }
        got += piece.len() as u64;
        part(got as f32 / kit.size as f32);
        true
    });
    if stop.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    if let Some(e) = full {
        return Err(cannot(NO_ROOM, e));
    }
    match there {
        Ok(true) => {}
        Ok(false) => return Err(cannot(NOT_GOT, "the page isn't there")),
        Err(e) => return Err(cannot(NOT_GOT, e)),
    }
    let found = sum.done().map_err(|e| cannot(NOT_GOT, e))?;
    if got != kit.size || found != kit.sha256 {
        return Err(cannot(NOT_GOT, format!("{got} bytes, {found}: not the file it should be")));
    }
    Ok(())
}

fn unpack(kit: &Kit, archive: impl Read + Seek, home: &Path, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<(), String> {
    let (new, old) = (home.join(format!("{}.part", kit.id)), home.join(format!("{}.old", kit.id)));
    for left in [&new, &old] {
        let _ = std::fs::remove_dir_all(left);
    }
    let done = write_all(kit, archive, &new, stop, part).and_then(|_| {
        let settle = || -> io::Result<()> {
            for folder in kit.folders {
                std::fs::write(new.join(folder).join(MARK), kit.file)?;
                place(&new.join(folder), &home.join(folder), &old, |there| kit.stands(there))?;
            }
            Ok(())
        };
        settle().map_err(|e| cannot(NO_ROOM, e))
    });
    for left in [&new, &old] {
        let _ = std::fs::remove_dir_all(left);
    }
    done
}

fn place(new: &Path, to: &Path, old: &Path, stays: impl Fn(&Path) -> bool) -> io::Result<()> {
    if stays(to) {
        return Ok(());
    }
    if let Some(above) = to.parent() {
        std::fs::create_dir_all(above)?;
    }
    if to.exists() {
        let _ = std::fs::remove_dir_all(old);
        patiently(|| std::fs::rename(to, old))?;
    }
    patiently(|| std::fs::rename(new, to)).inspect_err(|_| {
        let _ = std::fs::rename(old, to);
    })
}

fn write_all(kit: &Kit, archive: impl Read + Seek, into: &Path, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<(), String> {
    let mut all = ArchiveReader::new(archive, Password::empty()).map_err(|e| cannot(NOT_UNPACKED, e))?;
    all.set_thread_count(1);
    let (mut piece, mut written, mut full) = (vec![0u8; 256 * 1024], 0u64, None);
    let done = all.for_each_entries_with_decision(|entry, from| {
        if entry.is_directory() {
            return Ok(EntryDecision::Continue);
        }
        let Some(to) = below(into, entry.name()) else { return Err(io::Error::from(ErrorKind::InvalidData).into()) };
        let made = to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| File::create(&to));
        let mut file = match made {
            Ok(f) => f,
            Err(e) => {
                full = Some(e);
                return Ok(EntryDecision::Stop);
            }
        };
        loop {
            let n = from.read(&mut piece)?;
            if n == 0 {
                return Ok(EntryDecision::Continue);
            }
            if let Err(e) = file.write_all(&piece[..n]) {
                full = Some(e);
                return Ok(EntryDecision::Stop);
            }
            written += n as u64;
            part((written as f32 / kit.open.max(1) as f32).min(1.0));
            if stop.load(Ordering::Relaxed) {
                return Ok(EntryDecision::Stop);
            }
        }
    });
    if stop.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    if let Some(e) = full {
        return Err(cannot(NO_ROOM, e));
    }
    done.map_err(|e| cannot(NOT_UNPACKED, e))
}

fn below(into: &Path, name: &str) -> Option<PathBuf> {
    let mut to = into.to_path_buf();
    for word in name.split(['/', '\\']) {
        if word.is_empty() || word == "." || word == ".." || word.contains(':') {
            return None;
        }
        to.push(word);
    }
    Some(to)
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

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("np-kit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_sum_is_the_same_in_pieces() {
        let of = |pieces: &[&[u8]]| {
            let mut s = Sum::new().unwrap();
            pieces.iter().for_each(|p| s.add(p).unwrap());
            s.done().unwrap()
        };
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!((of(&[b"abc"]).as_str(), of(&[b"a", b"", b"bc"]).as_str()), (abc, abc));
    }

    #[test]
    fn the_table_is_whole_and_filee_is_the_version_we_know() {
        assert!(KITS.iter().all(|k| k.sha256.len() == 64 && k.size > 0 && k.open > k.size && !k.folders.is_empty() && k.file.ends_with(".7z")));
        assert_eq!(of("filee").unwrap().folders, [engine::VERSION]);
        for id in ["ffmpeg", "pandoc", "ghostscript", "tesseract"] {
            assert!(of(id).unwrap().folders.contains(&format!("data/engines/{id}").as_str()), "{id}");
        }
        assert!(of("libreoffice").is_none(), "Filee fetches it from its makers");
        assert!(KITS.iter().all(|k| k.main() != "" && k.program().ends_with(".exe")));
    }

    #[test]
    fn a_kit_is_there_when_its_folders_and_its_program_are() {
        let home = folder("there");
        let kit = Kit { id: "tesseract", name: "A", file: "a-2.7z", size: 1, sha256: "", open: 2, folders: &["data/engines/tesseract", "data/engines/words"] };
        let (a, words) = (home.join("data/engines/tesseract"), home.join("data/engines/words"));
        std::fs::create_dir_all(&a).unwrap();
        assert!(!kit.works_in(&home), "one of two");
        std::fs::create_dir_all(&words).unwrap();
        assert!(kit.works_in(&home) && kit.is_in(&home), "from before there were kits");
        for d in [&a, &words] {
            std::fs::write(d.join(MARK), "a-2.7z").unwrap();
        }
        assert!(!kit.works_in(&home) && !kit.is_in(&home), "its program was taken away");
        std::fs::write(a.join("tesseract.exe"), "").unwrap();
        assert!(kit.works_in(&home) && kit.is_in(&home));
        std::fs::write(a.join(MARK), "a-1.7z").unwrap();
        assert!(kit.works_in(&home) && !kit.is_in(&home), "an older one works, and there is a newer");
        std::fs::write(a.join(FILEES), "").unwrap();
        assert!(kit.is_in(&home), "Filee has put its own there since");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_folder_takes_the_place_of_the_older_one() {
        let home = folder("place");
        let (new, to, old) = (home.join("new"), home.join("data/engines/a"), home.join("a.old"));
        for (d, what) in [(&new, "2"), (&to, "1")] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("x"), what).unwrap();
        }
        let said = || std::fs::read_to_string(to.join("x")).unwrap();
        place(&new, &to, &old, |_| true).unwrap();
        assert_eq!(said(), "1", "that one stays");
        place(&new, &to, &old, |_| false).unwrap();
        assert_eq!((said().as_str(), new.exists()), ("2", false));
        assert!(place(&new, &to, &old, |_| false).is_err(), "nothing new");
        assert_eq!(said(), "2", "back again");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn files_only_go_below_the_folder() {
        let d = Path::new(r"C:\k");
        assert_eq!(below(d, "2.8.0/engines/7zip/7z.exe"), Some(d.join("2.8.0").join("engines").join("7zip").join("7z.exe")));
        for bad in ["../x", "a/../../x", "/x", r"C:\x", "a//b", ""] {
            assert_eq!(below(d, bad), None, "{bad}");
        }
    }

    #[test]
    #[ignore = "needs the kits"]
    fn the_real_ones_are_unpacked() {
        let (kits, home) = (PathBuf::from(std::env::var("NP_KITS").expect("NP_KITS")), PathBuf::from(std::env::var("NP_FILEE").expect("NP_FILEE")));
        let only = std::env::var("NP_ONLY").unwrap_or_default();
        for kit in KITS.iter().filter(|k| only.is_empty() || only.split(',').any(|o| o == k.id)) {
            let since = Instant::now();
            unpack(kit, BufReader::new(File::open(kits.join(kit.file)).unwrap()), &home, &AtomicBool::new(false), &|_| {}).unwrap();
            println!("{}: {:.1} s", kit.id, since.elapsed().as_secs_f32());
            assert!(kit.is_in(&home) && !home.join(format!("{}.part", kit.id)).exists());
        }
    }

    #[test]
    #[ignore = "needs a server"]
    fn one_is_fetched_checked_and_unpacked() {
        let home = folder("fetch");
        let from = std::env::var("NP_FROM").expect("NP_FROM");
        let kit = KITS.iter().min_by_key(|k| k.size).unwrap();
        fetch(kit, &from, &home, &AtomicBool::new(false), &|_, _| {}).unwrap();
        assert!(kit.is_in(&home) && !home.join("kit.part").exists());
        let other = Kit { sha256: "0", folders: &["x"], ..*kit };
        assert!(fetch(&other, &from, &home, &AtomicBool::new(false), &|_, _| {}).is_err());
        assert!(!home.join("x").exists() && !home.join("kit.part").exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
