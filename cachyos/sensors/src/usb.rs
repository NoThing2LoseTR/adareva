use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::{adb, dil, log, t, tn};

const BEAT: Duration = Duration::from_secs(10);
const FIND_AGAIN: Duration = Duration::from_secs(30);
const SERVER_TIME: Duration = Duration::from_secs(10);
const TRY_AGAIN: Duration = Duration::from_secs(5);
const DARK_TIME: Duration = Duration::from_millis(1500);
const PAGE_WAIT: Duration = Duration::from_secs(7);
const SILENT: Duration = Duration::from_secs(8);
const BYE_TIME: Duration = Duration::from_millis(2600);
const TAP_AGAIN: Duration = Duration::from_secs(15);
const TAPS: u32 = 3;
const LOST: Duration = Duration::from_secs(30);
const REVIVE_AGAIN: Duration = Duration::from_secs(600);
const SCREEN: Duration = Duration::from_secs(60);
const SCREEN_AGAIN: Duration = Duration::from_secs(180);
const LOOK_MOST: Duration = Duration::from_secs(120);
const DEAF: u32 = 2;
const OFFLINE: Duration = Duration::from_secs(15);
const OFFLINE_MOST: Duration = Duration::from_secs(240);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    NoAdb,
    NoPhone,
    Unauthorized,
    Showing(Vec<String>),
}

static STATE: Mutex<State> = Mutex::new(State::Off);
static RESTING: AtomicBool = AtomicBool::new(false);
static LINES: Mutex<Vec<(u64, TcpStream)>> = Mutex::new(Vec::new());
static DARK: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
static TELL: Mutex<Option<Sender<Word>>> = Mutex::new(None);
static PAGE_SEEN: Mutex<Option<Instant>> = Mutex::new(None);
static ON_CABLE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
static TAP_ASKED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or(State::Off)
}

fn set_state(s: State) {
    if let Ok(mut now) = STATE.lock() {
        *now = s;
    }
}

pub fn page_seen() {
    if let Ok(mut seen) = PAGE_SEEN.lock() {
        *seen = Some(Instant::now());
    }
}

pub fn page_on_cable(in_sight: bool) {
    if let Ok(mut last) = ON_CABLE.lock() {
        *last = Some((Instant::now(), in_sight));
    }
}

fn without_a_word(last: Option<(Instant, bool)>, since: Instant) -> Option<Duration> {
    last.filter(|(at, in_sight)| *in_sight && *at >= since).map(|(at, _)| at.elapsed())
}

pub fn tap_wanted() {
    let news = TAP_ASKED.lock().is_ok_and(|mut asked| asked.replace(Instant::now()).is_none_or(|at| at.elapsed() > TAP_AGAIN));
    if news {
        look();
    }
}

pub fn resting() -> bool {
    RESTING.load(Ordering::SeqCst)
}

fn silent_for() -> Duration {
    PAGE_SEEN.lock().ok().and_then(|s| *s).map_or(Duration::MAX, |seen| seen.elapsed())
}

fn page_seen_since(at: Instant) -> bool {
    PAGE_SEEN.lock().ok().and_then(|s| *s).is_some_and(|seen| seen >= at)
}

fn note(what: &str) {
    log(&format!("telefon: {what}"));
    if !cfg!(test) {
        let file = crate::media::data_dir().join("telefon-gunluk.txt");
        let old = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&file, last_lines(&old, &format!("{}  {what}", crate::trash::now_local().replace('T', " ")), 200));
    }
}

fn last_lines(old: &str, line: &str, most: usize) -> String {
    let mut lines: Vec<&str> = old.lines().collect();
    lines.push(line);
    let from = lines.len().saturating_sub(most);
    lines[from..].join("\n") + "\n"
}

pub fn find_adb() -> Option<PathBuf> {
    const NAME: &str = "adb";
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        places.extend(std::env::split_paths(&path).map(|d| d.join(NAME)));
    }
    places.push(PathBuf::from("/usr/bin/adb"));
    if let Some(home) = std::env::var_os("HOME") {
        places.push(PathBuf::from(home).join("Android/Sdk/platform-tools").join(NAME));
    }
    places.into_iter().find(|p| p.is_file())
}

fn start_server(exe: &Path) -> bool {
    let child = Command::new(exe).arg("start-server").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < SERVER_TIME => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn script() -> String {
    let said = [
        (tn!("ekran kendiliğinden yandı, yine kapatıldı"), 1),
        (tn!("bilgisayar kapanıyor ya da uyuyor: ekran kapatıldı"), 1),
        (tn!("bağlantı koptu"), 1),
        (tn!("bilgisayardan $quiet saniyedir ses yok"), 1),
        (tn!("$why: ekran kapatıldı"), 1),
        (tn!("$why: telefon kendi hâline bırakıldı"), 1),
    ];
    let bare = include_str!("phone.sh").lines().filter(|l| !l.trim_start().starts_with('#')).collect::<Vec<_>>().join("\n");
    said.iter().fold(bare, |s, (tr, n)| s.replacen(tr, dil::word(tr), *n))
}

enum Word {
    Here(Vec<(String, String)>),
    NoAdb,
    Said(u64, String),
    Ended(u64),
    Look,
}

struct Phone {
    no: u64,
    serial: String,
    line: TcpStream,
    ready: Option<(String, Instant)>,
    page: bool,
    renew: bool,
    deaf: u32,
    taps: (u32, Instant),
    revived: Option<Instant>,
    empty: u32,
}

pub struct Usb {
    stop: Arc<AtomicBool>,
    tell: Sender<Word>,
    watch: Option<JoinHandle<()>>,
    ask: Option<JoinHandle<()>>,
    asking: Arc<Mutex<Option<TcpStream>>>,
}

impl Drop for Usb {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut tell) = TELL.lock() {
            *tell = None;
        }
        if let Some(line) = self.asking.lock().ok().and_then(|mut l| l.take()) {
            let _ = line.shutdown(Shutdown::Both);
        }
        if let Some(t) = self.ask.take() {
            t.thread().unpark();
        }
        let _ = self.tell.send(Word::Look);
        if let Some(t) = self.watch.take() {
            let _ = t.join();
        }
        set_state(State::Off);
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Option<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).spawn(work).map_err(|e| log(&format!("{name}: {e}"))).ok()
}

pub fn start(port: u16) -> Usb {
    let stop = Arc::new(AtomicBool::new(false));
    let asking = Arc::new(Mutex::new(None));
    let (tell, words) = channel();
    if let Ok(mut t) = TELL.lock() {
        *t = Some(tell.clone());
    }
    let watch = Watch { port, tell: tell.clone(), adb: true, here: Vec::new(), phones: Vec::new(), later: HashMap::new(), count: 0, beat: Instant::now(), check: (Instant::now(), BEAT), screen: Instant::now() + SCREEN, shake: None };
    let flag = stop.clone();
    let watch = spawn("sensor-usb", move || watch.run(&flag, &words));
    let (flag, to, line) = (stop.clone(), tell.clone(), asking.clone());
    let ask = spawn("sensor-adb", move || ask_for_phones(&flag, &to, &line));
    Usb { stop, tell, watch, ask, asking }
}

fn look() {
    if let Ok(tell) = TELL.lock()
        && let Some(tell) = &*tell
    {
        let _ = tell.send(Word::Look);
    }
}

pub fn rest() {
    RESTING.store(true, Ordering::SeqCst);
    let lines = LINES.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
    if let Ok(mut dark) = DARK.0.lock() {
        *dark = 0;
    }
    let started = Instant::now();
    let told = lines.iter().filter(|(_, line)| (&*line).write_all(b"-\n").is_ok()).count();
    if told > 0
        && let Ok(dark) = DARK.0.lock()
        && let Ok((dark, _)) = DARK.1.wait_timeout_while(dark, DARK_TIME, |dark| *dark < told)
    {
        if *dark < told {
            note(t!("bilgisayar kapanıyor ya da uyuyor: telefona söylendi, cevabı beklenmedi"));
        } else {
            note(&t!("bilgisayar kapanıyor ya da uyuyor: telefon ekranını kapattı ({} sn)", format!("{:.1}", started.elapsed().as_secs_f32())));
        }
    }
    crate::server::say_bye(started + BYE_TIME);
    look();
}

pub fn rest_now() {
    let here = adb::phones().unwrap_or_default();
    for (serial, _) in here.iter().filter(|(_, state)| state == "device") {
        let Ok(line) = adb::shell(serial, &format!("m=kapat\n{}", script())) else { continue };
        let mut from = BufReader::new(line);
        let _ = std::iter::from_fn(|| next_line(&mut from)).take(200).any(|said| said == "karardi");
    }
}

pub fn wake() {
    RESTING.store(false, Ordering::SeqCst);
    look();
}

fn ask_for_phones(stop: &AtomicBool, tell: &Sender<Word>, asking: &Mutex<Option<TcpStream>>) {
    let on = || !stop.load(Ordering::SeqCst);
    let mut wait = TRY_AGAIN;
    while on() {
        let Ok(mut phones) = adb::Phones::watch() else {
            match find_adb() {
                None => {
                    let _ = tell.send(Word::NoAdb);
                    std::thread::park_timeout(TRY_AGAIN);
                }
                Some(exe) if start_server(&exe) => std::thread::park_timeout(Duration::from_millis(500)),
                Some(_) => {
                    std::thread::park_timeout(wait);
                    wait = (wait * 2).min(FIND_AGAIN);
                }
            }
            continue;
        };
        wait = TRY_AGAIN;
        if let Ok(mut line) = asking.lock() {
            *line = phones.line().ok();
        }
        while on()
            && let Ok(list) = phones.next()
        {
            let _ = tell.send(Word::Here(list));
        }
        if on() {
            let _ = tell.send(Word::Here(Vec::new()));
            std::thread::park_timeout(TRY_AGAIN);
        }
    }
}

const LINE: u64 = 1000;
const LINES_A_MINUTE: u32 = 300;

fn next_line(from: &mut impl BufRead) -> Option<String> {
    let mut line = Vec::new();
    from.take(LINE).read_until(b'\n', &mut line).ok()?;
    let whole = line.last() == Some(&b'\n') || (line.len() as u64) < LINE;
    let plain = || String::from_utf8_lossy(&line).chars().filter(|c| !c.is_control()).take(300).collect::<String>().trim().to_string();
    (whole && !line.is_empty()).then(plain)
}

fn listen(no: u64, line: TcpStream, tell: &Sender<Word>) {
    let mut from = BufReader::new(line);
    let (mut since, mut lines) = (Instant::now(), 0);
    while let Some(said) = next_line(&mut from) {
        if since.elapsed() > Duration::from_secs(60) {
            (since, lines) = (Instant::now(), 0);
        }
        lines += 1;
        if lines > LINES_A_MINUTE {
            break;
        }
        if said == "karardi" {
            if let Ok(mut dark) = DARK.0.lock() {
                *dark += 1;
            }
            DARK.1.notify_all();
        } else if said.len() > 1 {
            let _ = tell.send(Word::Said(no, said));
        }
    }
    let _ = tell.send(Word::Ended(no));
}

struct Watch {
    port: u16,
    tell: Sender<Word>,
    adb: bool,
    here: Vec<(String, String)>,
    phones: Vec<Phone>,
    later: HashMap<String, Instant>,
    count: u64,
    beat: Instant,
    check: (Instant, Duration),
    screen: Instant,
    shake: Option<(Instant, Duration)>,
}

impl Watch {
    fn run(mut self, stop: &AtomicBool, words: &Receiver<Word>) {
        while !stop.load(Ordering::SeqCst) {
            match words.recv_timeout(self.free()) {
                Ok(word) => self.hear(word),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if RESTING.load(Ordering::SeqCst) {
                for mut phone in self.phones.drain(..) {
                    let _ = phone.line.write_all(b"-\n");
                }
            } else {
                self.meet();
                self.greet();
                self.open_pages();
                self.tap();
                self.mend();
                self.see();
            }
            if let Ok(mut lines) = LINES.lock() {
                *lines = self.phones.iter().filter_map(|p| Some((p.no, p.line.try_clone().ok()?))).collect();
            }
            set_state(self.state());
        }
        if let Ok(mut lines) = LINES.lock() {
            lines.clear();
        }
        for phone in &self.phones {
            let _ = adb::no_tunnel(&phone.serial, self.port);
            let _ = phone.line.shutdown(Shutdown::Both);
        }
    }

    fn free(&self) -> Duration {
        let now = Instant::now();
        let beat = (!self.phones.is_empty()).then_some(self.beat);
        let pages = self.phones.iter().filter(|p| !p.page).filter_map(|p| p.ready.as_ref().map(|(_, since)| *since + PAGE_WAIT));
        let later = self.later.values().copied().filter(|_| !RESTING.load(Ordering::SeqCst));
        let shake = self.shake.map(|(at, _)| at).filter(|_| !RESTING.load(Ordering::SeqCst));
        let next = beat.into_iter().chain(pages).chain(later).chain(shake).min();
        next.map_or(Duration::from_secs(3600), |at| at.saturating_duration_since(now))
    }

    fn hear(&mut self, word: Word) {
        match word {
            Word::Look => {}
            Word::NoAdb => self.adb = false,
            Word::Here(list) => {
                self.adb = true;
                self.here = list;
                let offline = self.here.iter().any(|(_, state)| state == "offline");
                self.shake = offline.then(|| self.shake.unwrap_or((Instant::now() + OFFLINE, OFFLINE)));
                let here = |serial: &str| self.here.iter().any(|(s, state)| s == serial && state == "device");
                self.later.retain(|serial, _| here(serial));
                self.phones.retain(|p| {
                    let stays = here(&p.serial);
                    if !stays {
                        let _ = p.line.shutdown(Shutdown::Both);
                    }
                    stays
                });
            }
            Word::Said(no, said) => {
                let Some(phone) = self.phones.iter_mut().find(|p| p.no == no) else { return };
                if let Some(model) = said.strip_prefix("hazir") {
                    let model = Some(model.trim()).filter(|m| !m.is_empty()).unwrap_or(&phone.serial).to_string();
                    note(&t!("telefon bağlandı: {}", if model == phone.serial { "?" } else { &model }));
                    phone.ready = Some((model, Instant::now()));
                } else if said == "yeni" {
                    phone.renew = true;
                } else if said == "yenilendi" {
                    if phone.empty > 0 {
                        note(t!("telefonun ekranı boş kalmıştı, sayfa yeniden açıldı"));
                    } else {
                        note(t!("telefondaki sayfa susmuştu (tarayıcısı takılmış olabilir), yeniden açıldı"));
                    }
                    phone.empty = 0;
                    phone.revived = Some(Instant::now());
                    phone.taps.0 = 0;
                    if let Ok(mut last) = ON_CABLE.lock() {
                        *last = None;
                    }
                } else if said == "bos" {
                    phone.empty += 1;
                    if phone.empty == 1 {
                        note(t!("telefonun ekranı boş, sayfa ise çalışıyor"));
                        self.screen = Instant::now();
                    } else if phone.revived.is_none_or(|at| at.elapsed() >= SCREEN_AGAIN) {
                        let _ = phone.line.write_all(format!("yenile http://localhost:{}/?hafif=1\n", self.port).as_bytes());
                    }
                } else if said == "dolu" {
                    if std::mem::take(&mut phone.empty) > 0 {
                        note(t!("telefonun ekranı kendiliğinden düzeldi"));
                    }
                } else if said == "uyandi" {
                    log("telefon: ekranı kararmıştı, yakıldı");
                } else if let Some(line) = said.strip_prefix("gunluk ") {
                    note(&t!("  telefonun yazdığı: {}", line));
                } else {
                    note(&t!("  telefondan: {}", said));
                }
            }
            Word::Ended(no) => {
                if let Some(at) = self.phones.iter().position(|p| p.no == no) {
                    let phone = self.phones.remove(at);
                    let wait = if phone.ready.is_some() { TRY_AGAIN } else { FIND_AGAIN };
                    self.later.insert(phone.serial, Instant::now() + wait);
                }
            }
        }
    }

    fn meet(&mut self) {
        let now = Instant::now();
        self.later.retain(|_, at| now < *at);
        let new: Vec<String> = self.here.iter().filter(|(_, state)| state == "device").map(|(serial, _)| serial.clone()).collect();
        for serial in new {
            if self.phones.iter().any(|p| p.serial == serial) || self.later.contains_key(&serial) {
                continue;
            }
            match self.reach(&serial) {
                Ok(phone) => self.phones.push(phone),
                Err(e) => {
                    log(&format!("telefon {serial}: {e}"));
                    self.later.insert(serial, Instant::now() + TRY_AGAIN);
                }
            }
        }
    }

    fn reach(&mut self, serial: &str) -> io::Result<Phone> {
        adb::tunnel(serial, self.port)?;
        let line = adb::shell(serial, &script())?;
        line.set_read_timeout(None)?;
        self.count += 1;
        let (no, from, tell) = (self.count, line.try_clone()?, self.tell.clone());
        std::thread::Builder::new().name("sensor-phone".into()).spawn(move || listen(no, from, &tell))?;
        Ok(Phone { no, serial: serial.into(), line, ready: None, page: false, renew: false, deaf: 0, taps: (0, Instant::now()), revived: None, empty: 0 })
    }

    fn greet(&mut self) {
        let now = Instant::now();
        if now < self.beat {
            return;
        }
        self.beat = now + BEAT;
        for phone in &mut self.phones {
            if phone.line.write_all(b"+\n").is_err() {
                let _ = phone.line.shutdown(Shutdown::Both);
            }
        }
    }

    fn open_pages(&mut self) {
        for phone in self.phones.iter_mut().filter(|p| !p.page) {
            let Some((_, since)) = phone.ready.as_ref().filter(|(_, since)| since.elapsed() >= PAGE_WAIT) else { continue };
            if phone.renew || !page_seen_since(*since) {
                let _ = phone.line.write_all(format!("sayfa http://localhost:{}/\n", self.port).as_bytes());
            }
            phone.page = true;
            phone.renew = false;
            phone.taps.0 = 0;
        }
    }

    fn tap(&mut self) {
        if !TAP_ASKED.lock().ok().and_then(|at| *at).is_some_and(|at| at.elapsed() < Duration::from_secs(3)) {
            return;
        }
        for phone in self.phones.iter_mut().filter(|p| p.page && p.taps.0 < TAPS && (p.taps.0 == 0 || p.taps.1.elapsed() >= TAP_AGAIN)) {
            let _ = phone.line.write_all(b"dokun\n");
            phone.taps = (phone.taps.0 + 1, Instant::now());
        }
    }

    fn mend(&mut self) {
        let now = Instant::now();
        if let Some((at, wait)) = self.shake.filter(|(at, _)| now >= *at) {
            if wait == OFFLINE {
                note(t!("telefon takılı ama konuşulamıyor, bağlantısı yenileniyor"));
            }
            if let Err(e) = adb::reconnect_offline() {
                log(&format!("telefon: {e}"));
            }
            let wait = (wait * 2).min(OFFLINE_MOST);
            self.shake = Some((at.max(now) + wait, wait));
        }
        if silent_for() < SILENT {
            self.check = (now, BEAT);
            return;
        }
        if now < self.check.0 || !self.phones.iter().any(|p| p.page) {
            return;
        }
        let port = self.port;
        let last = ON_CABLE.lock().ok().and_then(|l| *l).filter(|_| self.phones.len() == 1);
        let mut dying = false;
        for phone in self.phones.iter_mut().filter(|p| p.page) {
            match adb::has_tunnel(&phone.serial, port) {
                Ok(true) => {
                    phone.deaf = 0;
                    let silent = phone.ready.as_ref().and_then(|(_, since)| without_a_word(last, *since));
                    if let Some(silent) = silent.filter(|_| phone.revived.is_none_or(|at| at.elapsed() >= REVIVE_AGAIN)) {
                        dying = true;
                        if silent >= LOST {
                            let _ = phone.line.write_all(format!("yenile http://localhost:{port}/?hafif=1\n").as_bytes());
                        }
                    }
                }
                Ok(false) if adb::tunnel(&phone.serial, port).is_ok() => {
                    note(t!("telefonun bilgisayara yolu kapanmıştı, yeniden açıldı"));
                    phone.deaf = 0;
                    phone.page = false;
                    if let Some((_, since)) = &mut phone.ready {
                        *since = Instant::now();
                    }
                }
                _ => {
                    phone.deaf += 1;
                    if phone.deaf >= DEAF {
                        phone.deaf = 0;
                        note(t!("telefon cevap vermiyordu, bağlantısı yenilendi"));
                        if let Err(e) = adb::reconnect(&phone.serial) {
                            log(&format!("telefon: {e}"));
                        }
                    }
                }
            }
        }
        let well = !dying && self.phones.iter().all(|p| p.page && p.deaf == 0);
        let wait = if well { (self.check.1 * 2).min(LOOK_MOST) } else if dying { BEAT - Duration::from_secs(1) } else { BEAT };
        self.check = (Instant::now() + wait, wait);
    }

    fn see(&mut self) {
        let now = Instant::now();
        if now < self.screen || now + BEAT - Duration::from_secs(1) > self.beat {
            return;
        }
        let last = ON_CABLE.lock().ok().and_then(|l| *l);
        let [phone] = &mut self.phones[..] else { return };
        let runs = phone.page && phone.ready.as_ref().and_then(|(_, since)| without_a_word(last, *since)).is_some_and(|silent| silent < SILENT);
        if runs {
            self.screen = now + SCREEN;
            let _ = phone.line.write_all(b"bak\n");
        }
    }

    fn state(&self) -> State {
        let showing: Vec<String> = self.phones.iter().filter_map(|p| p.ready.as_ref().map(|(model, _)| model.clone())).collect();
        if !showing.is_empty() {
            State::Showing(showing)
        } else if !self.adb {
            State::NoAdb
        } else if self.here.iter().any(|(_, state)| state == "unauthorized") {
            State::Unauthorized
        } else {
            State::NoPhone
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch() -> Watch {
        Watch { port: 8642, tell: channel().0, adb: true, here: Vec::new(), phones: Vec::new(), later: HashMap::new(), count: 0, beat: Instant::now(), check: (Instant::now(), BEAT), screen: Instant::now(), shake: None }
    }

    fn list(of: &[(&str, &str)]) -> Word {
        Word::Here(of.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())
    }

    fn phone(no: u64, serial: &str) -> (Phone, TcpStream) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let line = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let far = l.accept().unwrap().0;
        far.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        (Phone { no, serial: serial.into(), line, ready: None, page: false, renew: false, deaf: 0, taps: (0, Instant::now()), revived: None, empty: 0 }, far)
    }

    #[test]
    fn the_script_goes_to_the_phone_without_comments_and_fits_one_question() {
        let s = script();
        assert!(s.starts_with("on=300"), "{}", &s[..40]);
        assert!(!s.lines().any(|l| l.trim_start().starts_with('#')) && !s.contains('\r'));
        assert!(s.len() < 4000, "older phones take 4 KB at once: {}", s.len());
        for word in ["karardi", "hazir ", "yeni", "uyandi", "yenilendi", "gunluk ", "bos", "dolu", "bak)", "sayfa*)", "yenile*)", "-)", "-t $quiet"] {
            assert!(s.contains(word), "{word}");
        }
        assert!(!s.contains("stayon"), "nothing keeps the screen on without us");
        assert!(BEAT * 4 <= Duration::from_secs(40));
    }

    #[test]
    fn a_phone_cant_say_more_than_our_script_would() {
        let all = |bytes: &[u8]| {
            let mut from = bytes;
            std::iter::from_fn(|| next_line(&mut from)).collect::<Vec<_>>()
        };
        assert_eq!(all(b"hazir SM-X000F\r\nyeni\n\nkarardi"), ["hazir SM-X000F", "yeni", "", "karardi"]);
        assert_eq!(all(b"a\x1b[2Jb\x07c\n"), ["a[2Jbc"], "nothing that a terminal would obey");
        assert!(all(&vec![b'x'; 5000]).is_empty(), "a line without an end");
        assert_eq!(all(&[vec![b'x'; 900], b"\ny\n".to_vec()].concat())[0].len(), 300);
    }

    #[test]
    fn settings_are_told_how_far_it_got() {
        let mut w = watch();
        assert_eq!(w.state(), State::NoPhone);
        w.hear(Word::NoAdb);
        assert_eq!(w.state(), State::NoAdb);
        w.hear(list(&[("a", "unauthorized")]));
        assert_eq!(w.state(), State::Unauthorized);
        w.hear(list(&[("a", "device")]));
        assert_eq!(w.state(), State::NoPhone, "not before its screen is on");
        w.phones.push(phone(1, "a").0);
        w.hear(Word::Said(1, "hazir SM-X000F".into()));
        assert_eq!(w.state(), State::Showing(vec!["SM-X000F".into()]));
        w.hear(list(&[("a", "offline")]));
        assert_eq!(w.state(), State::NoPhone);
        assert!(w.phones.is_empty());
    }

    #[test]
    fn a_phone_that_ended_is_tried_again_later() {
        let mut w = watch();
        w.hear(list(&[("a", "device")]));
        w.phones.push(phone(1, "a").0);
        w.hear(Word::Said(1, "hazir".into()));
        assert_eq!(w.state(), State::Showing(vec!["a".into()]), "a phone without a model goes by its serial");
        w.hear(Word::Ended(7));
        assert_eq!(w.phones.len(), 1, "another one, long gone");
        w.hear(Word::Ended(1));
        assert!(w.phones.is_empty() && w.later.contains_key("a"));
        assert!(w.free() <= TRY_AGAIN && w.free() > Duration::from_secs(1));
        w.hear(list(&[]));
        assert!(w.later.is_empty(), "unplugged");
        assert!(w.free() > Duration::from_secs(60), "nothing to do until a phone comes");
    }

    #[test]
    fn a_page_that_was_left_said_so_and_one_that_died_didnt() {
        let now = Instant::now();
        let ago = |secs| now - Duration::from_secs(secs);
        assert!(without_a_word(Some((ago(40), true)), ago(100)).is_some_and(|silent| silent >= LOST), "it was in sight and fell silent");
        assert!(without_a_word(Some((ago(3), true)), ago(100)).is_some_and(|silent| silent < LOST), "it may only be slow");
        assert_eq!(without_a_word(Some((ago(40), false)), ago(100)), None, "closed, or another app is in front");
        assert_eq!(without_a_word(Some((ago(40), true)), ago(20)), None, "that was before this phone came");
        assert_eq!(without_a_word(None, ago(100)), None, "never seen");
        let mut w = watch();
        w.phones.push(phone(1, "a").0);
        w.phones[0].taps.0 = TAPS;
        w.hear(Word::Said(1, "yenilendi".into()));
        assert!(w.phones[0].revived.is_some() && w.phones[0].taps.0 == 0);
    }

    #[test]
    fn an_empty_screen_is_looked_at_twice_and_the_page_opened_anew() {
        let mut w = watch();
        let (p, mut far) = phone(1, "a");
        w.phones.push(p);
        let heard = |far: &mut TcpStream, what: &str| {
            let mut said = vec![0; what.len()];
            far.read_exact(&mut said).unwrap();
            assert_eq!(String::from_utf8_lossy(&said), what);
        };
        w.screen = Instant::now() + SCREEN;
        w.hear(Word::Said(1, "bos".into()));
        assert!(w.phones[0].empty == 1 && w.screen <= Instant::now(), "it may only be changing pages: looked at again soon");
        w.hear(Word::Said(1, "dolu".into()));
        assert_eq!(w.phones[0].empty, 0);
        w.hear(Word::Said(1, "bos".into()));
        w.hear(Word::Said(1, "bos".into()));
        heard(&mut far, "yenile http://localhost:8642/?hafif=1\n");
        w.hear(Word::Said(1, "yenilendi".into()));
        assert!(w.phones[0].empty == 0 && w.phones[0].revived.is_some());
        w.hear(Word::Said(1, "bos".into()));
        w.hear(Word::Said(1, "bos".into()));
        w.phones[0].line.write_all(b"+\n").unwrap();
        heard(&mut far, "+\n");
    }

    #[test]
    fn the_page_opens_only_when_the_phone_doesnt_show_it() {
        use std::io::Read;
        *PAGE_SEEN.lock().unwrap() = None;
        let mut w = watch();
        let (p, mut far) = phone(1, "a");
        w.phones.push(p);
        w.open_pages();
        assert!(!w.phones[0].page, "its screen isn't on yet");
        w.phones[0].ready = Some(("a".into(), Instant::now()));
        w.open_pages();
        assert!(!w.phones[0].page, "it has a few seconds to ask for values");
        w.phones[0].ready = Some(("a".into(), Instant::now() - PAGE_WAIT));
        w.open_pages();
        assert!(w.phones[0].page);
        let mut said = [0; 28];
        far.read_exact(&mut said).unwrap();
        assert_eq!(&said, b"sayfa http://localhost:8642/");

        let (p, mut far) = phone(2, "b");
        w.phones = vec![p];
        w.phones[0].ready = Some(("b".into(), Instant::now() - PAGE_WAIT));
        page_seen();
        w.open_pages();
        assert!(w.phones[0].page);
        w.beat = Instant::now();
        w.greet();
        let mut said = [0; 2];
        far.read_exact(&mut said).unwrap();
        assert_eq!(&said, b"+\n", "nothing was opened: only the usual word");
        w.phones[0].page = false;
        w.hear(Word::Said(2, "yeni".into()));
        w.open_pages();
        let mut said = [0; 6];
        far.read_exact(&mut said).unwrap();
        assert_eq!(&said, b"sayfa ", "an old page is opened anew all the same");
    }

    #[test]
    fn the_log_keeps_its_last_lines() {
        assert_eq!(last_lines("", "a", 3), "a\n");
        assert_eq!(last_lines("a\nb\nc\n", "d", 3), "b\nc\nd\n");
    }
}
