use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;

use super::isci::{Heard, Work, stop_asked, write_whole};
use super::isler::{packages_free, pacman};
use super::karantina::NOFOLLOW;
use super::saat::{self, Clock};
use super::some_of;
use crate::jobs::{end_group, which};
use crate::linux::{self, Roots};
use crate::t;

const RUN: &str = "/run/adareva-bakim-virus";
const UNPACK: &str = "/var/tmp/adareva-bakim-virus";
const LISTS: &str = "/var/lib/clamav";
const USER: &str = "clamav";
const LARGEST: u64 = 100 << 20;
const EACH: u64 = 32 << 10;
pub const FOUND: &str = "bulunan.json";

pub fn there() -> bool {
    which("clamd").is_some() && which("freshclam").is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    pub at: PathBuf,
    pub kind: String,
}

pub fn mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|l| {
            let (left, right) = l.split_once(" - ")?;
            Some(Mount { at: PathBuf::from(plain(left.split(' ').nth(4)?)), kind: right.split(' ').next()?.to_string() })
        })
        .collect()
}

fn plain(s: &str) -> String {
    let mut out = Vec::new();
    let mut rest = s.as_bytes();
    while let [b, more @ ..] = rest {
        let code = (*b == b'\\').then(|| more.get(..3)).flatten().and_then(|d| std::str::from_utf8(d).ok()).and_then(|d| u8::from_str_radix(d, 8).ok());
        match code {
            Some(c) => (out.push(c), rest = &more[3..]).1,
            None => (out.push(*b), rest = more).1,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn local(m: &Mount) -> bool {
    const KINDS: [&str; 14] = ["btrfs", "ext2", "ext3", "ext4", "xfs", "f2fs", "jfs", "bcachefs", "zfs", "ntfs", "ntfs3", "fuseblk", "vfat", "exfat"];
    KINDS.contains(&m.kind.as_str()) || m.at == Path::new("/")
}

fn mount_of<'a>(all: &'a [Mount], path: &Path) -> Option<&'a Mount> {
    all.iter().filter(|m| path.starts_with(&m.at)).max_by_key(|m| m.at.components().count())
}

fn dull(name: &str) -> bool {
    matches!(name, ".snapshots" | "timeshift" | "timeshift-btrfs" | "shadercache" | "System Volume Information" | "$RECYCLE.BIN" | "$Recycle.Bin" | "lost+found")
}

const CACHES: [&str; 4] = ["paru", "yay", "pikaur", "pip"];

struct Walk<'a> {
    points: HashSet<PathBuf>,
    turns: HashSet<(u64, u64)>,
    skip: Vec<PathBuf>,
    seen: HashSet<(u64, u64)>,
    stop: &'a (dyn Fn() -> bool + Sync),
    large: u64,
}

impl<'a> Walk<'a> {
    fn new(all: &[Mount], roots: &[PathBuf], stop: &'a (dyn Fn() -> bool + Sync)) -> Walk<'a> {
        Walk {
            points: all.iter().map(|m| m.at.clone()).collect(),
            turns: roots.iter().filter_map(|r| r.symlink_metadata().ok()).map(|m| (m.dev(), m.ino())).collect(),
            skip: [LISTS, UNPACK, super::karantina::PLACE, "/var/cache/pacman/pkg", "/var/lib/systemd/coredump", "/proc", "/sys", "/dev"].iter().map(PathBuf::from).collect(),
            seen: HashSet::new(),
            stop,
            large: 0,
        }
    }

    fn go(&mut self, root: &Path, each: &mut dyn FnMut(PathBuf, u64) -> bool) -> bool {
        let Ok(m) = root.symlink_metadata() else { return true };
        if m.is_file() {
            return !self.wanted(&m) || each(root.to_path_buf(), m.len());
        }
        if !m.is_dir() {
            return true;
        }
        let mut folders = vec![root.to_path_buf()];
        while let Some(dir) = folders.pop() {
            if (self.stop)() {
                return false;
            }
            let cache = dir.file_name().is_some_and(|n| n == ".cache");
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let (Ok(m), path) = (e.metadata(), e.path()) else { continue };
                if m.is_dir() {
                    let name = e.file_name();
                    let name = name.to_string_lossy();
                    let has_its_turn = self.points.contains(&path) || self.turns.contains(&(m.dev(), m.ino()));
                    if !has_its_turn && !dull(&name) && !(cache && !CACHES.contains(&&*name)) && !self.skip.contains(&path) {
                        folders.push(path);
                    }
                } else if m.is_file() && self.wanted(&m) && !each(path, m.len()) {
                    return false;
                }
            }
        }
        true
    }

    fn wanted(&mut self, m: &std::fs::Metadata) -> bool {
        if m.len() == 0 || (m.nlink() > 1 && !self.seen.insert((m.dev(), m.ino()))) {
            return false;
        }
        self.large += u64::from(m.len() > LARGEST);
        m.len() <= LARGEST
    }
}

fn disks(all: &[Mount]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in all.iter().filter(|m| local(m) && mount_of(all, &m.at) == Some(m)) {
        if m.at.components().any(|c| dull(&c.as_os_str().to_string_lossy())) {
            continue;
        }
        if let Ok(id) = m.at.symlink_metadata().map(|m| (m.dev(), m.ino()))
            && seen.insert(id)
        {
            out.push(m.at.clone());
        }
    }
    out
}

fn likely(home: &Path, running: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let own = [
        ".local/bin", "bin", ".local/share/applications", ".config/autostart", ".config/autostart-scripts", ".config/plasma-workspace", ".config/systemd", ".local/share/plasma", ".local/share/kwin", ".config/fish",
        ".bashrc", ".bash_profile", ".profile", ".zshrc", ".zprofile", ".cache/paru", ".cache/yay", ".npm", ".bun/install", ".cargo/bin",
    ];
    let dirs = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    let named = |key: &str, plain: &str| folder(&dirs, key, home).unwrap_or_else(|| home.join(plain));
    let mut all: Vec<PathBuf> = running.collect();
    all.extend([named("XDG_DOWNLOAD_DIR", "Downloads"), named("XDG_DESKTOP_DIR", "Desktop")]);
    all.extend(own.iter().map(|d| home.join(d)));
    all.extend(["/tmp", "/var/tmp", "/usr/local", "/etc", "/root", "/srv", "/var/spool/cron"].map(PathBuf::from));
    let mut out: Vec<PathBuf> = Vec::new();
    for p in all.iter().filter_map(|p| p.canonicalize().ok()).filter(|p| p != home && p != Path::new("/")) {
        if !out.iter().any(|o| p.starts_with(o)) {
            out.retain(|o| !o.starts_with(&p));
            out.push(p);
        }
    }
    out
}

fn folder(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let v = text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))?.trim().trim_matches('"');
    let p = match v.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(v),
    };
    p.is_absolute().then_some(p)
}

fn running() -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| std::fs::read_link(e.path().join("exe")).ok())
}

#[derive(Debug, PartialEq)]
enum Says {
    Clean,
    Found(String),
    Unread,
    Lost,
}

fn heard(answer: &str) -> Says {
    let a = answer.trim_end_matches('\0').trim();
    let words = a.split_once(": ").map_or(a, |(_, w)| w);
    match words.strip_suffix(" FOUND") {
        Some(name) => Says::Found(name.trim_end_matches(".UNOFFICIAL").to_string()),
        None if a.is_empty() => Says::Lost,
        None if words == "OK" => Says::Clean,
        None => Says::Unread,
    }
}

#[repr(C)]
struct IoVec {
    base: *const u8,
    len: usize,
}
#[repr(C)]
struct MsgHdr {
    name: *const u8,
    name_len: u32,
    iov: *const IoVec,
    iov_len: usize,
    control: *const Rights,
    control_len: usize,
    flags: i32,
}
#[repr(C, align(8))]
struct Rights {
    len: usize,
    level: i32,
    kind: i32,
    fd: RawFd,
}
unsafe extern "C" {
    fn sendmsg(socket: i32, message: *const MsgHdr, flags: i32) -> isize;
}
const NOSIGNAL: i32 = 0x4000;

fn give(to: &UnixStream, file: &File) -> std::io::Result<()> {
    let byte = [0u8];
    let iov = IoVec { base: byte.as_ptr(), len: 1 };
    let rights = Rights { len: size_of::<usize>() + 8 + 4, level: 1, kind: 1, fd: file.as_raw_fd() };
    let message = MsgHdr { name: std::ptr::null(), name_len: 0, iov: &iov, iov_len: 1, control: &rights, control_len: size_of::<Rights>(), flags: 0 };
    if unsafe { sendmsg(to.as_raw_fd(), &message, NOSIGNAL) } == 1 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

fn door(run: &Path) -> PathBuf {
    run.join("s/clamd.ctl")
}

fn settled(run: &Path, path: &Path, tally: &Tally) -> Option<Says> {
    for _ in 0..2 {
        let round = tally.round.load(Relaxed);
        let says = ask(run, path);
        if says != Says::Lost {
            return Some(says);
        }
        if ready(run) {
            continue;
        }
        tally.lost.store(true, Relaxed);
        while tally.round.load(Relaxed) == round {
            if tally.over() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Some(Says::Unread)
}

fn ask(run: &Path, path: &Path) -> Says {
    const NONBLOCK: i32 = 0o4000;
    let Ok(file) = OpenOptions::new().read(true).custom_flags(NOFOLLOW | NONBLOCK).open(path) else { return Says::Unread };
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Says::Unread;
    }
    let answer = UnixStream::connect(door(run)).and_then(|mut to| {
        to.set_read_timeout(Some(Duration::from_secs(300)))?;
        to.write_all(b"zFILDES\0")?;
        give(&to, &file)?;
        let mut all = String::new();
        to.take(4096).read_to_string(&mut all)?;
        Ok(all)
    });
    answer.map_or(Says::Lost, |a| heard(&a))
}

struct Clamd {
    child: Child,
    run: PathBuf,
    unpack: PathBuf,
}

impl Drop for Clamd {
    fn drop(&mut self) {
        end_group(&mut self.child);
        let _ = std::fs::remove_dir_all(&self.run);
        let _ = std::fs::remove_dir_all(&self.unpack);
    }
}

fn config(run: &Path, unpack: &Path, lists: &Path, threads: usize) -> String {
    let (run, unpack, lists) = (door(run), unpack.display(), lists.display());
    format!(
        "LocalSocket {}\nLocalSocketMode 600\nFixStaleSocket yes\nForeground yes\nUser {USER}\nDatabaseDirectory {lists}\nTemporaryDirectory {unpack}\nMaxThreads {}\nMaxQueue {}\nMaxConnectionQueueLength 200\nSelfCheck 0\nMaxFileSize {LARGEST}\nMaxScanTime 120000\nScanMail no\nPhishingSignatures no\nPhishingScanURLs no\nExitOnOOM yes\n",
        run.display(),
        threads + 1,
        threads * 4 + 4,
    )
}

fn made(dir: &Path, mode: u32, whose: Option<(u32, u32)>) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::DirBuilder::new().mode(mode).create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode))?;
    whose.map_or(Ok(()), |(uid, gid)| std::os::unix::fs::chown(dir, Some(uid), Some(gid)))
}

fn user_ids(name: &str) -> Option<(u32, u32)> {
    let out = Command::new("getent").args(["passwd", name]).output().ok()?;
    let t = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut f = t.trim().split(':').skip(2);
    Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
}

fn start(w: &mut Work, threads: usize, clock: &Clock) -> Result<Clamd, String> {
    clock.set(MOST);
    let whose = user_ids(USER).ok_or(t!("ClamAV'ın kullanıcısı bulunamadı"))?;
    let (run, unpack) = (PathBuf::from(RUN), PathBuf::from(UNPACK));
    let files = made(&run, 0o755, None).and_then(|_| made(&run.join("s"), 0o700, Some(whose))).and_then(|_| made(&unpack, 0o700, Some(whose))).and_then(|_| std::fs::write(run.join("clamd.conf"), config(&run, &unpack, Path::new(LISTS), threads)));
    files.map_err(|e| e.to_string())?;
    let words = File::create(run.join("clamd.txt")).map_err(|e| e.to_string())?;
    let errors = words.try_clone().map_err(|e| e.to_string())?;
    let mut c = Command::new("nice");
    c.args(["-n", "19", "ionice", "-c", "2", "-n", "7", "clamd", "--config-file"]).arg(run.join("clamd.conf")).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stdout(words).stderr(errors).process_group(0);
    let mask = saat::mask(&clock.cpus);
    unsafe {
        c.pre_exec(move || {
            saat::stay_on(&mask);
            Ok(())
        });
    }
    w.log("$ clamd");
    let child = c.spawn().map_err(|e| format!("clamd: {e}"))?;
    let mut clamd = Clamd { child, run, unpack };
    let begun = Instant::now();
    loop {
        if ready(&clamd.run) {
            return Ok(clamd);
        }
        if w.stopped() {
            return Err(String::new());
        }
        let ended = !matches!(clamd.child.try_wait(), Ok(None));
        if ended || begun.elapsed() > Duration::from_secs(400) {
            let said = std::fs::read_to_string(clamd.run.join("clamd.txt")).unwrap_or_default();
            w.log(&said);
            let last = said.lines().rev().find(|l| l.contains("ERROR") || l.contains("Error")).or(said.lines().last()).unwrap_or("").trim().to_string();
            return Err(if last.is_empty() { t!("ClamAV açılmadı").to_string() } else { last });
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn ready(run: &Path) -> bool {
    let pong = UnixStream::connect(door(run)).and_then(|mut to| {
        to.set_read_timeout(Some(Duration::from_secs(10)))?;
        to.write_all(b"zPING\0")?;
        let mut all = String::new();
        to.take(64).read_to_string(&mut all)?;
        Ok(all)
    });
    pong.is_ok_and(|p| p.starts_with("PONG"))
}

#[derive(Default)]
struct Tally {
    files: AtomicU64,
    weight: AtomicU64,
    unread: AtomicU64,
    lost: AtomicBool,
    round: AtomicUsize,
    gone: AtomicBool,
    stop: AtomicBool,
    at_once: AtomicUsize,
    share: AtomicU32,
    ended: AtomicBool,
    found: Mutex<Vec<(PathBuf, String)>>,
}

impl Tally {
    fn take(&self, path: &Path, size: u64, says: Says) {
        match says {
            Says::Clean => {}
            Says::Found(name) => self.found.lock().unwrap_or_else(|e| e.into_inner()).push((path.to_path_buf(), name)),
            Says::Unread | Says::Lost => _ = self.unread.fetch_add(1, Relaxed),
        }
        self.files.fetch_add(1, Relaxed);
        self.weight.fetch_add(size + EACH, Relaxed);
    }

    fn over(&self) -> bool {
        self.stop.load(Relaxed) || self.gone.load(Relaxed)
    }

    fn turn(&self, nth: usize) -> bool {
        while nth >= self.at_once.load(Relaxed) {
            if self.over() || self.ended.load(Relaxed) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        true
    }

    fn rest(&self, worked: &mut Duration) {
        if *worked < Duration::from_millis(10) {
            return;
        }
        let begun = Instant::now();
        loop {
            let share = f64::from(self.share.load(Relaxed)) / 1000.0;
            let left = if share > 0.0 { worked.mul_f64(1.0 / share - 1.0).min(Duration::from_secs(10)).saturating_sub(begun.elapsed()) } else { Duration::from_millis(200) };
            if left.is_zero() || self.over() {
                break;
            }
            std::thread::sleep(left.min(Duration::from_millis(200)));
        }
        *worked = Duration::ZERO;
    }
}

const COOL: f64 = 64.0;
const WARM: f64 = 70.0;
const HOT: f64 = 80.0;
const TOO_HOT: f64 = 87.0;
const PATIENCE: u32 = 60;
const LEAST: f64 = 0.3;
const MOST: f64 = 0.8;
const STEP: f64 = 0.05;
const SHARE: f64 = 0.125;

struct Pace {
    steers: bool,
    clock: f64,
    share: f64,
    felt: Option<f64>,
    cool: u32,
    waited: u32,
}

impl Pace {
    fn new(steers: bool) -> Pace {
        Pace { steers, clock: 0.5, share: if steers { 1.0 } else { 0.5 }, felt: None, cool: 0, waited: 0 }
    }

    fn step(&mut self, heat: Option<f64>) {
        let Some(t) = heat else { return };
        let t = self.felt.map_or(t, |was| was + (t - was) * 0.4);
        self.felt = Some(t);
        self.cool = if t < COOL { self.cool + 1 } else { 0 };
        if t < HOT {
            self.waited = 0;
        } else {
            self.clock = LEAST;
        }
        if t >= HOT && self.waited >= PATIENCE {
            self.share = SHARE;
        } else if t >= TOO_HOT || (t >= HOT && self.share == 0.0) {
            self.waited += 1;
            self.share = 0.0;
        } else if t >= HOT {
            self.share = (self.share / 2.0).max(SHARE);
        } else if t >= WARM && self.steers {
            self.clock = (self.clock - STEP).max(LEAST);
            self.share = self.share.max(SHARE);
        } else if t >= WARM {
            self.share = (self.share * 0.85).max(SHARE);
        } else if t >= COOL || self.cool % 3 != 0 {
            self.share = self.share.max(SHARE);
        } else if self.share < 1.0 {
            self.share = (self.share * 1.5).clamp(SHARE, 1.0);
        } else {
            self.clock = (self.clock + STEP).min(MOST);
        }
    }

    fn thousandths(&self) -> u32 {
        (self.share * 1000.0) as u32
    }
}

fn lists(w: &mut Work) -> bool {
    let newest = || {
        let of = |n: &str| Path::new(LISTS).join(n).metadata().and_then(|m| m.modified()).ok();
        of("main.cvd").or(of("main.cld")).and(of("daily.cld").max(of("daily.cvd")))
    };
    w.say(if newest().is_some() { t!("Virüs tanımları güncelleniyor") } else { t!("Virüs tanımları indiriliyor (yalnız ilk seferde, yaklaşık 200 MB)") });
    let own = PathBuf::from(RUN);
    let conf = own.join("freshclam.conf");
    let whose = std::fs::read_to_string("/etc/clamav/freshclam.conf").unwrap_or_default();
    let proxy: String = whose.lines().filter(|l| l.starts_with("HTTPProxy") || l.starts_with("PrivateMirror")).map(|l| format!("{l}\n")).collect();
    let text = format!("DatabaseDirectory {LISTS}\nDatabaseOwner {USER}\nDatabaseMirror database.clamav.net\n{proxy}");
    if let Err(e) = made(&own, 0o755, None).and_then(|_| std::fs::write(&conf, text)) {
        w.warn(t!("Virüs tanımları güncellenemedi: {}", e));
        return newest().is_some();
    }
    let stop = w.stop_file();
    let out = w.watch("timeout", &["1200", "freshclam", "--stdout", "--show-progress", "--config-file", &conf.to_string_lossy()], |now, h| {
        if let Heard::Line(l) = h
            && let Some(p) = part_of(l)
        {
            now.percent(Some(p));
        }
        !stop_asked(&stop)
    });
    w.now.percent(None);
    let _ = std::fs::remove_dir_all(&own);
    let Some(newest) = newest() else {
        if !w.stopped() {
            w.warn(t!("Virüs tanımları indirilemedi, tarama yapılamadı: {}. İnternet bağlantını denetleyip yeniden dene.", out.why()));
        }
        return false;
    };
    let days = SystemTime::now().duration_since(newest).map_or(0, |d| d.as_secs() / 86400);
    if !out.ok && days >= 7 && !w.stopped() {
        w.advise(t!("Virüs tanımları güncellenemedi, tarama {} günlük tanımlarla yapıldı: {}", days, out.why()));
    }
    true
}

fn part_of(line: &str) -> Option<u8> {
    let (have, all) = line.trim().rsplit(' ').next()?.split_once('/')?;
    let bytes = |s: &str| {
        let unit = s.find(|c: char| c.is_ascii_alphabetic())?;
        let n: f64 = s[..unit].parse().ok()?;
        Some(n * match &s[unit..] {
            "B" => 1.0,
            "KiB" => 1024.0,
            "MiB" => 1048576.0,
            "GiB" => 1073741824.0,
            _ => return None,
        })
    };
    let (have, all) = (bytes(have)?, bytes(all)?);
    (all > 0.0).then(|| (100.0 * have / all).clamp(0.0, 100.0) as u8)
}

fn memory(meminfo: &str) -> (u64, u64) {
    let of = |key: &str| meminfo.lines().find_map(|l| l.strip_prefix(key)?.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()).unwrap_or(0) << 10;
    (of("MemAvailable:"), of("SwapFree:"))
}

fn cores(all: usize, (free, swap): (u64, u64)) -> Option<usize> {
    const LIST: u64 = 1600 << 20;
    if free < LIST && free + swap < LIST * 2 {
        return None;
    }
    let room = free.saturating_sub(LIST) / (250 << 20);
    Some(all.div_ceil(3).min(room.max(2) as usize).max(1))
}

pub fn run(w: &mut Work) -> bool {
    if !there() && !install(w) {
        return false;
    }
    let all = std::thread::available_parallelism().map_or(2, |n| n.get());
    let Some(threads) = cores(all, memory(&std::fs::read_to_string("/proc/meminfo").unwrap_or_default())) else {
        w.warn(t!("Virüs taraması için yeterli boş bellek yok (yaklaşık 1,5 GB gerekir). Açık programları kapatıp yeniden dene."));
        return false;
    };
    if !lists(w) || w.stopped() {
        return false;
    }
    w.say(t!("Virüs tanımları belleğe alınıyor"));
    let clock = Clock::take(&Roots::real().sys, Path::new(saat::RECORD), threads);
    let clamd = match start(w, threads, &clock) {
        Ok(c) => c,
        Err(why) => {
            if !w.stopped() {
                w.warn(t!("Virüs taraması başlatılamadı: {}", why));
            }
            return false;
        }
    };
    let whole = w.has("virus-tam");
    let table = mounts(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default());
    let mut roots = if whole { disks(&table) } else { likely(&w.user.home, running()) };
    roots.retain(|r| whole || mount_of(&table, r).is_some_and(|m| local(m) || m.kind == "tmpfs"));
    let done = go(w, clamd, &table, &roots, threads, &clock);
    drop(clock);
    told(w, whole, &roots, done)
}

fn install(w: &mut Work) -> bool {
    w.say(t!("Virüs tarayıcısı ClamAV kuruluyor"));
    if !packages_free(w) {
        return false;
    }
    let out = pacman(w, &["-S", "--needed", "--noconfirm", "clamav"]);
    if !out.ok || !there() {
        w.warn_fix(t!("Virüs tarayıcısı ClamAV kurulamadı: {}", out.why()), "virus-kur");
        return false;
    }
    w.did(t!("Virüs tarayıcısı ClamAV kuruldu."));
    true
}

fn ghz(n: f64) -> String {
    format!("{n:.1}").replace('.', if crate::dil::turkish() { "," } else { "." })
}

struct Done {
    files: u64,
    unread: u64,
    large: u64,
    found: Vec<(PathBuf, String)>,
    lost: Option<String>,
}

fn ended_of(clamd: &mut Clamd) -> String {
    let begun = Instant::now();
    let status = loop {
        match clamd.child.try_wait() {
            Ok(None) if begun.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(100)),
            Ok(s) => break s,
            Err(_) => break None,
        }
    };
    let said = std::fs::read_to_string(clamd.run.join("clamd.txt")).unwrap_or_default();
    let error = said.lines().rev().find(|l| l.contains("ERROR") || l.contains("Error")).unwrap_or("").trim();
    match status.and_then(|s| s.signal()) {
        Some(9) => t!("bellek yetmedi").to_string(),
        _ if error.to_lowercase().contains("memory") => t!("bellek yetmedi").to_string(),
        Some(n) => t!("çöktü, sinyal {}", n),
        _ if !error.is_empty() => error.chars().take(160).collect(),
        None if status.is_none() => t!("cevap vermedi").to_string(),
        None => t!("kendi kapandı").to_string(),
    }
}

const AGAIN: usize = 5;

fn go(w: &mut Work, clamd: Clamd, table: &[Mount], roots: &[PathBuf], threads: usize, clock: &Clock) -> Done {
    let run = &clamd.run.clone();
    let mut clamd = Some(clamd);
    let mut why = None;
    let mut pace = Pace::new(clock.steers());
    let mut most = threads;
    let mask = &saat::mask(&clock.cpus);
    let sensors = Roots::real();
    let stop_file = w.stop_file();
    let tally = Tally { at_once: AtomicUsize::new(most), share: AtomicU32::new(pace.thousandths()), ..Tally::default() };
    let asked = || tally.over() || stop_asked(&stop_file);
    w.say(t!("Taranacak dosyalar sayılıyor"));
    let (mut count, mut weight) = (0u64, 0u64);
    let mut walk = Walk::new(table, roots, &asked);
    for r in roots {
        walk.go(r, &mut |_, size| {
            (count, weight) = (count + 1, weight + size + EACH);
            if count % 5000 == 0 {
                w.now.show(&t!("Taranacak dosyalar sayılıyor: {}", grouped(count)));
            }
            true
        });
    }
    let large = walk.large;
    w.log(&t!("{} dosya, en çok {} çekirdekte taranıyor", count, threads));
    if !clock.steers() {
        w.log(t!("Çekirdeklerin hızı ayarlanamıyor; işlemci ısınınca ara verilir"));
    }
    clock.set(pace.clock);
    let (to, from) = sync_channel::<(PathBuf, u64)>(4096);
    let from: Arc<Mutex<Receiver<(PathBuf, u64)>>> = Arc::new(Mutex::new(from));
    std::thread::scope(|s| {
        let working: Vec<_> = (0..threads)
            .map(|nth| {
                let (from, tally) = (from.clone(), &tally);
                s.spawn(move || {
                    saat::stay_on(mask);
                    let mut worked = Duration::ZERO;
                    while tally.turn(nth) || tally.over() {
                        let next = from.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        let Ok((path, size)) = next else { break };
                        if tally.over() {
                            continue;
                        }
                        let begun = Instant::now();
                        if let Some(says) = settled(run, &path, tally) {
                            tally.take(&path, size, says);
                        }
                        worked += begun.elapsed();
                        tally.rest(&mut worked);
                    }
                    tally.ended.store(true, Relaxed);
                })
            })
            .collect();
        let asked = &asked;
        s.spawn(move || {
            saat::stay_on(mask);
            let mut walk = Walk::new(table, roots, asked);
            for r in roots {
                if !walk.go(r, &mut |path, size| to.send((path, size)).is_ok()) {
                    break;
                }
            }
        });
        let mut looked = Instant::now();
        let (mut heat, mut sum, mut times, mut top) = (None, 0.0, 0u32, 0.0f64);
        let (mut slowest, mut fastest) = (pace.clock, pace.clock);
        while !working.iter().all(|t| t.is_finished()) {
            std::thread::sleep(Duration::from_millis(250));
            if stop_asked(&stop_file) {
                tally.stop.store(true, Relaxed);
            }
            if looked.elapsed() >= Duration::from_secs(1) {
                looked = Instant::now();
                heat = linux::cpu_heat(&sensors);
                if let Some(t) = heat {
                    (sum, times, top) = (sum + t, times + 1, top.max(t));
                }
                let was = pace.clock;
                pace.step(heat);
                if pace.clock != was {
                    clock.set(pace.clock);
                    (slowest, fastest) = (slowest.min(pace.clock), fastest.max(pace.clock));
                }
                tally.share.store(pace.thousandths(), Relaxed);
            }
            if tally.lost.load(Relaxed) && !tally.over() {
                let round = tally.round.load(Relaxed);
                if ready(run) {
                    tally.lost.store(false, Relaxed);
                    tally.round.store(round + 1, Relaxed);
                    continue;
                }
                let of = clamd.as_mut().map_or(String::new(), ended_of);
                w.log(&t!("ClamAV kapandı: {}", of));
                drop(clamd.take());
                if round < AGAIN {
                    most = (most / 2).max(1);
                    w.now.show(t!("ClamAV kapandı, yeniden açılıyor"));
                    clamd = start(w, threads, clock).inspect_err(|e| w.log(e)).ok();
                    clock.set(pace.clock);
                }
                if clamd.is_none() {
                    why = Some(of);
                    tally.gone.store(true, Relaxed);
                    continue;
                }
                tally.at_once.store(most, Relaxed);
                tally.lost.store(false, Relaxed);
                tally.round.store(round + 1, Relaxed);
            }
            let (files, part) = (tally.files.load(Relaxed), tally.weight.load(Relaxed));
            w.now.percent(Some((100 * part / weight.max(1)).min(99) as u8));
            let bad = tally.found.lock().unwrap_or_else(|e| e.into_inner()).len();
            let mut words = t!("{} / {} dosya tarandı", grouped(files.min(count)), grouped(count));
            if let Some(t) = heat {
                words += &if pace.share == 0.0 { t!("; işlemci {} °C, soğuması bekleniyor", t.round()) } else { t!("; işlemci {} °C", t.round()) };
            }
            w.now.show(&if bad > 0 { t!("{}, {} şüpheli", words, bad) } else { words });
        }
        if times > 0 {
            w.log(&t!("Tararken işlemci ortalama {} °C, en çok {} °C", (sum / f64::from(times)).round(), top.round()));
        }
        if clock.steers() {
            w.log(&t!("Tarayan çekirdekler: {}; hızları {}–{} GHz arasında tutuldu", clock.cpus.len(), ghz(clock.ghz(slowest)), ghz(clock.ghz(fastest))));
        }
    });
    let mut found = tally.found.into_inner().unwrap_or_else(|e| e.into_inner());
    found.sort();
    Done { files: tally.files.into_inner(), unread: tally.unread.into_inner(), large, found, lost: why }
}

pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mark = if crate::dil::turkish() { '.' } else { ',' };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

fn told(w: &mut Work, whole: bool, roots: &[PathBuf], d: Done) -> bool {
    let places: Vec<String> = roots.iter().map(|r| r.to_string_lossy().into_owned()).collect();
    let mut text = if whole { t!("Bütün diskler tarandı: {}", places.join(", ")) } else { t!("Hızlı tarama: çalışan programlar, açılışta başlayanlar, indirilenler, masaüstü, AUR derlemeleri, geçici dosyalar").to_string() };
    text += &t!("\n{} dosyaya bakıldı; 100 MB'tan büyük {} dosya atlandı, {} dosya okunamadı.\n", grouped(d.files), grouped(d.large), grouped(d.unread));
    for (path, name) in &d.found {
        text += &format!("  ! {} ({name})\n", path.display());
    }
    w.report("virus.txt", &text);
    keep(w, &d.found);
    let home = w.user.home.clone();
    let names: Vec<String> = d.found.iter().map(|(p, name)| format!("{} ({name})", short(p, &home))).collect();
    if !names.is_empty() {
        w.warn_fix(t!("Virüs taraması {} şüpheli dosya buldu (silinmedi): {}.", names.len(), some_of(&names, 3, t!("dosya"))), "karantina");
    }
    if w.stopped() {
        w.warn(t!("Virüs taraması durduruldu; {} dosyaya bakılmıştı.", grouped(d.files)));
        return false;
    }
    if let Some(why) = &d.lost {
        w.warn(t!("Virüs taraması yarıda kaldı: ClamAV kapandı ({}). {} dosyaya bakılmıştı.", why, grouped(d.files)));
        return false;
    }
    if names.is_empty() {
        w.did(if whole { t!("Bütün diskler virüse karşı tarandı ({} dosya); tehdit bulunmadı.", grouped(d.files)) } else { t!("Hızlı virüs taraması yapıldı ({} dosya); tehdit bulunmadı.", grouped(d.files)) });
    } else {
        w.did(if whole { t!("Bütün diskler virüse karşı tarandı ({} dosya).", grouped(d.files)) } else { t!("Hızlı virüs taraması yapıldı ({} dosya).", grouped(d.files)) });
    }
    true
}

pub fn short(path: &Path, home: &Path) -> String {
    path.strip_prefix(home).map_or_else(|_| path.to_string_lossy().into_owned(), |p| format!("~/{}", p.display()))
}

fn keep(w: &Work, found: &[(PathBuf, String)]) {
    let all: Vec<_> = found
        .iter()
        .filter_map(|(path, name)| {
            let m = path.symlink_metadata().ok()?;
            Some(json!({"yol": path.to_str()?, "ad": name, "dev": m.dev(), "ino": m.ino(), "boyut": m.len(), "degisti": m.mtime()}))
        })
        .collect();
    let _ = write_whole(&w.base.join(FOUND), &json!(all).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_answers_are_understood() {
        assert_eq!(heard("fd[9]: OK\0"), Says::Clean);
        assert_eq!(heard("fd[12]: Win.Test.EICAR_HDB-1 FOUND\0"), Says::Found("Win.Test.EICAR_HDB-1".into()));
        assert_eq!(heard("fd[9]: Benim.Kuralim.UNOFFICIAL FOUND\0"), Says::Found("Benim.Kuralim".into()));
        assert_eq!(heard("fd[9]: Can't open file or directory ERROR\0"), Says::Unread);
        assert_eq!(heard(""), Says::Lost);
        assert_eq!(part_of("Time:    1.2s, ETA:    0.4s [=======>    ]   42.50MiB/85.00MiB"), Some(50));
        assert_eq!(part_of("Time:    1.2s, ETA:    0.4s [=>]   512.00KiB/1.00MiB"), Some(50));
        assert_eq!(part_of("daily.cvd updated (version: 27500, sigs: 2061000, f-level: 90)"), None);
        assert_eq!(part_of("https://database.clamav.net/daily.cvd"), None);
    }

    #[test]
    fn it_takes_the_cores_that_memory_allows() {
        const G: u64 = 1 << 30;
        assert_eq!(cores(24, (32 * G, 0)), Some(8));
        assert_eq!((cores(8, (32 * G, 0)), cores(4, (32 * G, 0)), cores(2, (32 * G, 0))), (Some(3), Some(2), Some(1)));
        assert_eq!(cores(64, (4 * G, 0)), Some(9));
        assert_eq!(cores(16, (2 * G, 8 * G)), Some(2));
        assert_eq!(cores(1, (32 * G, 0)), Some(1));
        assert_eq!(cores(4, (G, G)), None, "there isn't room for the list");
        assert_eq!(memory("MemTotal:       32000000 kB\nMemAvailable:    1048576 kB\nSwapFree:              0 kB\n"), (G, 0));
        assert_eq!((grouped(12), grouped(1234), grouped(1234567)), ("12".into(), "1.234".into(), "1.234.567".into()));
    }

    #[test]
    fn its_speed_follows_the_heat() {
        let mut p = Pace::new(true);
        let mut go = |heat: f64, n: usize| {
            for _ in 0..n {
                p.step(Some(heat));
            }
            ((p.clock * 100.0).round() as i32, p.thousandths())
        };
        assert_eq!(go(50.0, 2), (50, 1000));
        assert_eq!(go(50.0, 4), (60, 1000), "a step in three seconds");
        assert_eq!(go(50.0, 60), (80, 1000), "no faster than it may");
        assert_eq!(go(67.0, 30), (80, 1000), "warm: it stays as it is");
        assert_eq!(go(95.0, 1), (75, 1000), "a jump isn't taken for the heat itself");
        go(67.0, 10);
        assert_eq!(go(74.0, 30), (30, 1000), "slower, without a pause");
        assert_eq!(go(83.0, 30), (30, 125), "then pauses");
        assert_eq!(go(67.0, 20), (30, 125));
        assert_eq!(go(50.0, 23), (35, 1000), "first without pauses again, then faster");
        assert_eq!(go(95.0, 20), (30, 0), "it waits");
        assert_eq!(go(84.0, 20).1, 0, "until it has cooled");
        assert_eq!(go(75.0, 10).1, 125);
        assert_eq!(go(95.0, 100).1, 125, "others keep it hot: the scan must end some day");
        let mut p = Pace::new(false);
        assert_eq!(p.thousandths(), 500);
        p.step(None);
        assert_eq!(p.thousandths(), 500, "no sensor: half of the time");
        (0..40).for_each(|_| p.step(Some(74.0)));
        assert_eq!(p.thousandths(), 125);
        (0..40).for_each(|_| p.step(Some(50.0)));
        assert_eq!(p.thousandths(), 1000);
    }

    #[test]
    fn it_settles_below_the_heat_that_is_too_much() {
        for (busy, idle, steers) in [(110.0, 45.0, true), (85.0, 55.0, true), (150.0, 40.0, true), (62.0, 40.0, true), (110.0, 45.0, false)] {
            let mut p = Pace::new(steers);
            let (mut t, mut last, mut done) = (idle, Vec::new(), 0.0);
            for second in 0..900 {
                let speed: f64 = if steers { p.clock } else { 1.0 };
                t += (idle + (busy - idle) * speed.powi(3) * p.share - t) / 20.0;
                p.step(Some(t));
                if second >= 300 {
                    last.push(t);
                    done += speed * p.share;
                }
            }
            let (low, high) = last.iter().fold((f64::MAX, 0.0f64), |(l, h), t| (l.min(*t), h.max(*t)));
            assert!(high < 74.0 && (high - low) < 15.0, "{busy} {idle} {steers}: {low:.0}-{high:.0} °C");
            assert!(done / 600.0 > 0.3, "{busy} {idle} {steers}: it hardly works ({:.2})", done / 600.0);
        }
    }

    #[test]
    fn a_pause_is_as_long_as_its_share_says() {
        let t = Tally { share: AtomicU32::new(250), ..Tally::default() };
        let rest = |t: &Tally, ms: u64| {
            let begun = Instant::now();
            let mut worked = Duration::from_millis(ms);
            t.rest(&mut worked);
            (begun.elapsed().as_millis(), worked.as_millis())
        };
        let (long, left) = rest(&t, 40);
        assert!((115..400).contains(&long) && left == 0, "{long} {left}");
        assert_eq!(rest(&t, 5).1, 5, "small ones are put together");
        t.share.store(1000, Relaxed);
        assert!(rest(&t, 500).0 < 50);
        t.share.store(0, Relaxed);
        t.stop.store(true, Relaxed);
        assert!(rest(&t, 500).0 < 100, "stopped, it doesn't wait");
    }

    const TABLE: &str = "22 1 0:21 /@ / rw,noatime shared:1 - btrfs /dev/sda2 rw,subvol=/@
23 22 0:22 / /proc rw shared:5 - proc proc rw
40 22 0:21 /@home /home rw shared:20 - btrfs /dev/sda2 rw,subvol=/@home
41 22 0:21 /@snapshots /.snapshots rw shared:21 - btrfs /dev/sda2 rw
50 22 8:17 / /run/media/ada/Oyun\\040Diski rw - ntfs3 /dev/sdb1 rw
51 40 0:50 / /home/ada/Uzak rw - fuse.sshfs ada@x:/ rw
52 22 0:35 / /tmp rw - tmpfs tmpfs rw
";

    #[test]
    fn only_this_pcs_disks_are_gone_through() {
        let all = mounts(TABLE);
        assert_eq!(all.len(), 7);
        assert_eq!(all[4], Mount { at: "/run/media/ada/Oyun Diski".into(), kind: "ntfs3".into() });
        let at = |p: &str| mount_of(&all, Path::new(p)).map(|m| (m.kind.as_str(), local(m)));
        assert_eq!(at("/home/ada/x"), Some(("btrfs", true)));
        assert_eq!(at("/home/ada/Uzak/x"), Some(("fuse.sshfs", false)));
        assert_eq!(at("/tmp/x"), Some(("tmpfs", false)));
        assert_eq!(at("/homer"), Some(("btrfs", true)));
        let here = disks(&[Mount { at: "/".into(), kind: "overlay".into() }, Mount { at: "/proc".into(), kind: "proc".into() }, Mount { at: "/".into(), kind: "overlay".into() }]);
        assert_eq!(here, [PathBuf::from("/")]);
    }

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("adareva-virus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn file(root: &Path, name: &str, bytes: usize) {
        let p = root.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![b'x'; bytes]).unwrap();
    }

    fn walked(root: &Path, table: &[Mount], more: &[PathBuf]) -> (Vec<String>, u64) {
        let never = || false;
        let mut roots = vec![root.to_path_buf()];
        roots.extend_from_slice(more);
        let mut walk = Walk::new(table, &roots, &never);
        let mut out = Vec::new();
        assert!(walk.go(root, &mut |p, _| {
            out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
            true
        }));
        out.sort();
        (out, walk.large)
    }

    #[test]
    fn each_file_gets_one_look() {
        let dir = place("gez");
        for (name, n) in [("a.txt", 5), ("bos", 0), ("ev/b", 5), ("ev/.cache/firefox/c", 5), ("ev/.cache/paru/clone/x/PKGBUILD", 5), (".snapshots/1/snapshot/a.txt", 5), ("Steam/shadercache/d", 5), ("baska-disk/e", 5), ("iki-yol/f", 5)] {
            file(&dir, name, n);
        }
        std::fs::hard_link(dir.join("a.txt"), dir.join("ev/a-yine")).unwrap();
        std::os::unix::fs::symlink(dir.join("ev/b"), dir.join("bag")).unwrap();
        std::os::unix::fs::symlink("/etc", dir.join("bag-klasor")).unwrap();
        File::create(dir.join("dev.iso")).unwrap().set_len(LARGEST + 1).unwrap();
        let table = [Mount { at: dir.join("baska-disk"), kind: "nfs4".into() }];
        let (all, large) = walked(&dir, &table, &[dir.join("iki-yol")]);
        let one = all.iter().filter(|p| *p == "a.txt" || *p == "ev/a-yine").count();
        assert_eq!(one, 1, "two names, one file: {all:?}");
        let rest: Vec<_> = all.iter().filter(|p| *p != "a.txt" && *p != "ev/a-yine").collect();
        assert_eq!(rest, ["ev/.cache/paru/clone/x/PKGBUILD", "ev/b"]);
        assert_eq!(large, 1);
        let stopped = || true;
        assert!(!Walk::new(&[], &[], &stopped).go(&dir, &mut |_, _| true));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_quick_scan_looks_where_things_come_in() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/adareva-virus-ev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let home = home.canonicalize().unwrap();
        for d in ["İndirilenler/oyun", "Masaüstü", ".local/bin", ".config/autostart"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        file(&home, ".bashrc", 3);
        file(&home, ".config/user-dirs.dirs", 0);
        std::fs::write(home.join(".config/user-dirs.dirs"), "# x\nXDG_DESKTOP_DIR=\"$HOME/Masaüstü\"\nXDG_DOWNLOAD_DIR=\"$HOME/İndirilenler\"\nXDG_MUSIC_DIR=\"$HOME/\"\n").unwrap();
        let runs = [home.join("İndirilenler/oyun"), "/usr/bin/env".into(), home.join("yok")];
        let all = likely(&home, runs.into_iter());
        for p in ["İndirilenler", "Masaüstü", ".local/bin", ".config/autostart", ".bashrc"] {
            assert!(all.contains(&home.join(p)), "{p}: {all:?}");
        }
        assert!(all.contains(&PathBuf::from("/usr/bin/env").canonicalize().unwrap()) && all.contains(&"/etc".into()));
        assert!(!all.contains(&home) && !all.contains(&home.join("İndirilenler/oyun")), "it is in the downloads");
        assert_eq!(folder("XDG_DOWNLOAD_DIR=\"/mnt/veri/İnen\"\n", "XDG_DOWNLOAD_DIR", &home), Some("/mnt/veri/İnen".into()));
        assert_eq!(folder("XDG_DOWNLOAD_DIR=\"\"\n", "XDG_DOWNLOAD_DIR", &home), None);
        assert_eq!((short(&home.join("a/b"), &home), short(Path::new("/opt/x"), &home)), ("~/a/b".into(), "/opt/x".into()));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn an_open_file_is_handed_over() {
        unsafe extern "C" {
            fn recvmsg(socket: i32, message: *mut MsgHdr, flags: i32) -> isize;
        }
        let run = place("kapi");
        std::fs::create_dir_all(run.join("s")).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(door(&run)).unwrap();
        let serve = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut to, _) = listener.accept().unwrap();
                let mut word = [0u8; 8];
                to.read_exact(&mut word).unwrap();
                assert_eq!(&word, b"zFILDES\0");
                let byte = [1u8];
                let iov = IoVec { base: byte.as_ptr(), len: 1 };
                let rights = Rights { len: 0, level: 0, kind: 0, fd: -1 };
                let mut m = MsgHdr { name: std::ptr::null(), name_len: 0, iov: &iov, iov_len: 1, control: &rights, control_len: size_of::<Rights>(), flags: 0 };
                assert_eq!(unsafe { recvmsg(to.as_raw_fd(), &mut m, 0) }, 1);
                let fd = unsafe { std::ptr::read_volatile(&rights.fd) };
                assert!(fd >= 0);
                let mut text = String::new();
                unsafe { <File as std::os::fd::FromRawFd>::from_raw_fd(fd) }.read_to_string(&mut text).unwrap();
                to.write_all(if text.contains("kötü") { "fd[5]: Deneme.Kotu FOUND\0" } else { "fd[5]: OK\0" }.as_bytes()).unwrap();
            }
        });
        std::fs::write(run.join("a"), "iyi").unwrap();
        std::fs::write(run.join("b"), "çok kötü").unwrap();
        std::os::unix::fs::symlink(run.join("b"), run.join("bag")).unwrap();
        assert_eq!(ask(&run, &run.join("a")), Says::Clean);
        assert_eq!(ask(&run, &run.join("b")), Says::Found("Deneme.Kotu".into()));
        assert_eq!(ask(&run, &run.join("bag")), Says::Unread, "no link is followed");
        assert_eq!(ask(&run, &run.join("yok")), Says::Unread);
        assert_eq!(ask(&run, &run.join("s")), Says::Unread, "a folder");
        serve.join().unwrap();
        assert_eq!(ask(&run, &run.join("a")), Says::Lost, "it is gone");
        std::fs::remove_dir_all(&run).unwrap();
    }
}
