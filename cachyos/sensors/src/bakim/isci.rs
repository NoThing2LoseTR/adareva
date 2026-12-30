use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::isler::{self, PLAN, Step};
use super::silinen::{self, About, Gone, Kind};
use super::zaman::{self, clock, date_and_clock, span, stamp};
use super::{End, UNDO, coz, job_of, name_of, rapor, size};
use crate::dil;
use crate::t;
use crate::jobs;

pub const DIR: &str = "/var/log/adareva-bakim";
pub const WORKER: &str = "--bakim-isci";
const LAST_CALL: i64 = 120;

pub const DONE: i32 = 0;
pub const RUNS_ALREADY: i32 = 3;
const NOT_ROOT: i32 = 5;
const NOT_STARTED: i32 = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub uid: u32,
    pub jobs: Vec<&'static str>,
    pub end: End,
    pub slug: String,
    pub stop: PathBuf,
    pub turkish: bool,
}

pub fn slug_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

pub fn known_jobs<'a>(ids: impl Iterator<Item = &'a str>) -> Option<Vec<&'static str>> {
    let only_here = |id: &str| [UNDO].iter().chain(&coz::ONLY_HERE).find(|o| **o == id).copied();
    let all: Option<Vec<_>> = ids.map(|id| only_here(id).or_else(|| job_of(id).map(|j| j.id))).collect();
    all.filter(|a| !a.is_empty())
}

impl Order {
    pub fn arguments(&self) -> Vec<String> {
        vec![WORKER.into(), self.uid.to_string(), self.slug.clone(), self.end.id().into(), self.jobs.join(","), self.stop.to_string_lossy().into_owned(), if self.turkish { "tr" } else { "en" }.into()]
    }

    pub fn read(args: &[String]) -> Option<Order> {
        let (args, language) = if args.len() == 6 { (&args[..5], args.last()) } else { (args, None) };
        let [uid, slug, end, jobs, stop] = args else { return None };
        let stop = PathBuf::from(stop);
        (slug_ok(slug) && stop.is_absolute()).then_some(())?;
        Some(Order { uid: uid.parse().ok()?, jobs: known_jobs(jobs.split(','))?, end: End::from_id(end)?, slug: slug.clone(), stop, turkish: language.map_or_else(dil::turkish, |l| l != "en") })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub stage: String,
    pub slug: String,
    pub begun: i64,
    pub ended: i64,
    pub steps: Vec<String>,
    pub step: usize,
    pub step_begun: i64,
    pub percent: Option<u8>,
    pub line: String,
    pub goes_at: i64,
    pub end: String,
    pub end_note: String,
    pub stopped: bool,
    pub reboot: bool,
    pub freed: u64,
    pub folder: String,
    pub report: String,
    pub error: String,
    pub done: Vec<String>,
    pub warnings: Vec<String>,
    pub advice: Vec<String>,
    pub fixes: Vec<(String, String)>,
    pub left: Vec<(String, String)>,
    pub about: BTreeMap<String, About>,
    pub jobs: Vec<String>,
    pub hidden: Vec<String>,
}

impl State {
    pub fn json(&self) -> Value {
        json!({
            "durum": self.stage, "ad": self.slug, "basladi": self.begun, "bitti": self.ended,
            "adimlar": self.steps, "adim": self.step, "adimBasi": self.step_begun, "yuzde": self.percent, "satir": self.line,
            "bitisAni": self.goes_at, "bitis": self.end, "bitisNotu": self.end_note, "durduruldu": self.stopped, "yenidenBaslat": self.reboot,
            "acilan": self.freed, "klasor": self.folder, "rapor": self.report, "hata": self.error,
            "yapilanlar": self.done, "uyarilar": self.warnings, "oneriler": self.advice, "cozumler": self.fixes, "kalanlar": self.left,
            "bilgi": self.about.iter().map(|(text, a)| json!([text, a.name, a.at, a.job])).collect::<Vec<_>>(), "isler": self.jobs, "gizlenen": self.hidden,
        })
    }

    pub fn read(v: &Value) -> Option<State> {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let n = |k: &str| v[k].as_i64().unwrap_or(0);
        let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>();
        let b = |k: &str| v[k].as_bool().unwrap_or(false);
        let pairs = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|p| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string()))).collect::<Vec<_>>();
        Some(State {
            stage: v["durum"].as_str()?.to_string(),
            slug: s("ad"),
            begun: n("basladi"),
            ended: n("bitti"),
            steps: list("adimlar"),
            step: n("adim").max(0) as usize,
            step_begun: n("adimBasi"),
            percent: v["yuzde"].as_u64().map(|p| p.min(100) as u8),
            line: s("satir"),
            goes_at: n("bitisAni"),
            end: s("bitis"),
            end_note: s("bitisNotu"),
            stopped: b("durduruldu"),
            reboot: b("yenidenBaslat"),
            freed: n("acilan").max(0) as u64,
            folder: s("klasor"),
            report: s("rapor"),
            error: s("hata"),
            done: list("yapilanlar"),
            warnings: list("uyarilar"),
            advice: list("oneriler"),
            fixes: pairs("cozumler"),
            left: pairs("kalanlar"),
            about: v["bilgi"].as_array().into_iter().flatten().filter_map(|b| Some((b[0].as_str()?.to_string(), About { name: b[1].as_str()?.into(), at: b[2].as_i64()?, job: b[3].as_str()?.into() }))).collect(),
            jobs: list("isler"),
            hidden: list("gizlenen"),
        })
    }

    pub fn delete(&mut self, texts: &[String]) -> Vec<(String, About)> {
        let kept = |text: &String| !texts.contains(text) || self.fixes.iter().chain(&self.left).any(|(id, t)| id == "imza" && t == text);
        let mut off: Vec<String> = self.warnings.iter().chain(&self.advice).chain(self.left.iter().map(|(_, t)| t)).filter(|t| !kept(t)).cloned().collect();
        off.sort();
        off.dedup();
        for list in [&mut self.warnings, &mut self.advice] {
            list.retain(|t| !off.contains(t));
        }
        for list in [&mut self.fixes, &mut self.left] {
            list.retain(|(_, t)| !off.contains(t));
        }
        off.into_iter().map(|t| (t.clone(), self.about.get(&t).cloned().unwrap_or_default())).collect()
    }

    pub fn open_fixes(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (id, _) in self.fixes.iter().chain(&self.left).filter(|(id, _)| coz::fix_of(id).is_some()) {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
    }

    pub fn step_name(&self) -> &str {
        self.step.checked_sub(1).and_then(|i| self.steps.get(i)).map_or("", String::as_str)
    }
}

pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("yeni");
    std::fs::write(&tmp, text)?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&tmp, path)
}

pub struct Now {
    file: PathBuf,
    log: Option<File>,
    written: Instant,
    news: bool,
    pub state: State,
}

impl Now {
    fn write(&mut self) {
        (self.written, self.news) = (Instant::now(), false);
        let _ = write_whole(&self.file, &self.state.json().to_string());
    }

    fn write_soon(&mut self) {
        self.news = true;
        self.catch_up(Duration::from_millis(400));
    }

    pub fn catch_up(&mut self, most: Duration) {
        if self.news && self.written.elapsed() >= most {
            self.write();
        }
    }

    pub fn log(&mut self, text: &str) {
        if let Some(f) = &mut self.log {
            let _ = writeln!(f, "[{}] {text}", clock(zaman::now()));
        }
    }

    pub fn say(&mut self, text: &str) {
        self.log(text);
        self.show(text);
    }

    pub fn show(&mut self, text: &str) {
        if self.state.line != text {
            self.state.line = text.chars().take(200).collect();
            self.write_soon();
        }
    }

    pub fn percent(&mut self, p: Option<u8>) {
        if self.state.percent != p {
            self.state.percent = p;
            self.write_soon();
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

pub fn parse_user(line: &str) -> Option<User> {
    let f: Vec<&str> = line.trim().split(':').collect();
    let home = PathBuf::from(f.get(5)?);
    (f.len() >= 7 && !f[0].is_empty() && home.is_absolute()).then_some(())?;
    Some(User { name: f[0].to_string(), uid: f[2].parse().ok()?, gid: f[3].parse().ok()?, home })
}

fn user_of(uid: u32) -> Option<User> {
    let out = Command::new("getent").args(["passwd", &uid.to_string()]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find_map(parse_user).filter(|u| u.uid == uid)
}

#[derive(Clone, Debug, Default)]
pub struct Out {
    pub ok: bool,
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Out {
    pub fn why(&self) -> String {
        let all = format!("{}\n{}", self.out, self.err);
        let lines: Vec<&str> = all.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut told: Vec<&str> = lines.iter().copied().filter(|l| l.to_lowercase().starts_with("error")).take(3).collect();
        if told.is_empty() {
            told = lines[lines.len().saturating_sub(2)..].to_vec();
        }
        let s = told.join(" · ");
        if s.is_empty() { t!("kod {}", self.code) } else { s.chars().take(240).collect() }
    }
}

pub enum Heard<'a> {
    Line(&'a str),
    Moment,
}

pub struct Work {
    pub base: PathBuf,
    pub dir: PathBuf,
    pub user: User,
    pub now: Now,
    stop: PathBuf,
    chosen: Vec<&'static str>,
    done_jobs: Vec<&'static str>,
    job: &'static str,
    pub gone: Gone,
    pub stay: Option<String>,
    pub signed: Option<String>,
    head: String,
}

static TOLD_TO_END: AtomicBool = AtomicBool::new(false);
extern "C" fn told_to_end(_: i32) {
    TOLD_TO_END.store(true, Ordering::SeqCst);
}
unsafe extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    fn geteuid() -> u32;
}
const SIGTERM: i32 = 15;

pub fn stop_asked(stop: &Path) -> bool {
    TOLD_TO_END.load(Ordering::SeqCst) || stop.symlink_metadata().is_ok()
}

impl Work {
    pub fn has(&self, id: &str) -> bool {
        self.chosen.contains(&id)
    }

    pub fn stopped(&self) -> bool {
        stop_asked(&self.stop)
    }

    pub fn stop_file(&self) -> PathBuf {
        self.stop.clone()
    }

    pub fn say(&mut self, text: &str) {
        self.now.say(text);
    }

    pub fn log(&mut self, text: &str) {
        self.now.log(text);
    }

    pub fn did(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.now.log(&format!("+ {text}"));
        self.now.state.done.push(text);
        self.now.write();
    }

    pub fn warn(&mut self, text: impl Into<String>) {
        self.tell(text.into(), false, "", Kind::State);
    }

    pub fn advise(&mut self, text: impl Into<String>) {
        self.tell(text.into(), true, "", Kind::State);
    }

    pub fn warn_fix(&mut self, text: impl Into<String>, fix: &str) {
        self.tell(text.into(), false, fix, if fix == "imza" { Kind::EachTime } else { Kind::State });
    }

    pub fn advise_fix(&mut self, text: impl Into<String>, fix: &str) {
        self.tell(text.into(), true, fix, Kind::State);
    }

    pub fn tell(&mut self, text: String, advice: bool, fix: &str, kind: Kind) {
        let s = &mut self.now.state;
        if (if advice { &s.advice } else { &s.warnings }).contains(&text) {
            return;
        }
        let about = silinen::about(&text, advice, self.job, kind);
        if self.gone.hides(&about) {
            if !s.hidden.contains(&about.name) {
                s.hidden.push(about.name);
            }
            self.now.log(&t!("(silinmişti, yazılmadı) {}", text));
            return;
        }
        if !fix.is_empty() {
            s.fixes.push((fix.into(), text.clone()));
        }
        s.about.insert(text.clone(), about);
        if advice { &mut s.advice } else { &mut s.warnings }.push(text.clone());
        self.now.log(&format!("{} {text}", if advice { '>' } else { '!' }));
        self.now.write();
    }

    pub fn take_back(&mut self, fix: &str) {
        let s = &mut self.now.state;
        let off: Vec<String> = s.fixes.iter().filter(|(id, _)| id == fix).map(|(_, text)| text.clone()).collect();
        if off.is_empty() {
            return;
        }
        s.fixes.retain(|(id, _)| id != fix);
        for list in [&mut s.warnings, &mut s.advice] {
            list.retain(|text| !off.contains(text));
        }
        s.about.retain(|text, _| !off.contains(text));
        for text in &off {
            self.now.log(&format!("(-) {text}"));
        }
        self.now.write();
    }

    pub fn wants_restart(&mut self) {
        self.now.state.reboot = true;
    }

    pub fn report(&mut self, file: &str, text: &str) {
        if let Ok(mut f) = File::options().create(true).append(true).open(self.dir.join(file)) {
            let _ = writeln!(f, "{}\n", text.trim_end());
        }
    }

    fn command(cmd: &str, args: &[&str]) -> Command {
        let mut c = Command::new(cmd);
        c.args(args).env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE").stdin(Stdio::null());
        c
    }

    pub fn run(&mut self, cmd: &str, args: &[&str]) -> Out {
        self.now.catch_up(Duration::ZERO);
        self.now.log(&format!("$ {cmd} {}", args.join(" ")));
        let out = match Self::command(cmd, args).output() {
            Ok(o) => Out { ok: o.status.success(), code: o.status.code().unwrap_or(-1), out: String::from_utf8_lossy(&o.stdout).into_owned(), err: String::from_utf8_lossy(&o.stderr).into_owned() },
            Err(e) => Out { ok: false, code: 127, out: String::new(), err: format!("{cmd}: {e}") },
        };
        for l in out.out.lines().chain(out.err.lines()).take(400) {
            self.now.log(&format!("    {l}"));
        }
        if !out.ok {
            self.now.log(&t!("    (kod {})", out.code));
        }
        out
    }

    pub fn watch(&mut self, cmd: &str, args: &[&str], mut each: impl FnMut(&mut Now, Heard) -> bool) -> Out {
        self.now.log(&format!("$ {cmd} {}", args.join(" ")));
        let failed = |e: std::io::Error| Out { ok: false, code: 127, out: String::new(), err: format!("{cmd}: {e}") };
        let (from, to) = match std::io::pipe() {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        let started = to.try_clone().and_then(|errors| Self::command(cmd, args).process_group(0).stdout(to).stderr(errors).spawn());
        let mut child = match started {
            Ok(c) => c,
            Err(e) => return failed(e),
        };
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            let mut from = BufReader::new(from);
            let mut line = Vec::new();
            loop {
                let (used, end) = match from.fill_buf() {
                    Ok(b) if !b.is_empty() => match b.iter().position(|c| matches!(c, b'\r' | b'\n')) {
                        Some(i) => {
                            line.extend_from_slice(&b[..i]);
                            (i + 1, Some(b[i] == b'\r'))
                        }
                        None => {
                            line.extend_from_slice(b);
                            (b.len(), None)
                        }
                    },
                    _ => (0, Some(false)),
                };
                from.consume(used);
                let Some(bar) = end else { continue };
                let text = String::from_utf8_lossy(&line).trim_end().to_string();
                line.clear();
                if (!text.trim().is_empty() && tx.send((text, bar)).is_err()) || used == 0 {
                    return;
                }
            }
        });
        let mut all = String::new();
        let mut moment = Instant::now();
        let mut ended = false;
        loop {
            let go_on = match lines.recv_timeout(Duration::from_millis(250)) {
                Ok((l, bar)) => {
                    if !bar {
                        self.now.log(&format!("    {l}"));
                    }
                    let on = each(&mut self.now, Heard::Line(&l));
                    if !bar && all.len() < 4 << 20 {
                        all.push_str(&l);
                        all.push('\n');
                    }
                    on
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.now.catch_up(Duration::ZERO);
                    true
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let go_on = go_on && (moment.elapsed() < Duration::from_secs(1) || {
                moment = Instant::now();
                each(&mut self.now, Heard::Moment)
            });
            if !go_on {
                jobs::end_group(&mut child);
                ended = true;
                break;
            }
        }
        let status = child.wait();
        let code = status.as_ref().ok().and_then(|s| s.code()).unwrap_or(-1);
        if code != 0 {
            self.now.log(&t!("    (kod {})", code));
        }
        Out { ok: !ended && status.is_ok_and(|s| s.success()), code, out: all, err: String::new() }
    }

    pub fn as_user(&mut self, args: &[&str]) -> Vec<String> {
        let exe = std::env::current_exe().map_or_else(|_| "/usr/local/bin/adareva-sensors".into(), |p| p.to_string_lossy().into_owned());
        let (name, uid, home) = (self.user.name.clone(), self.user.uid, self.user.home.to_string_lossy().into_owned());
        let env = [
            format!("HOME={home}"),
            format!("USER={name}"),
            format!("LOGNAME={name}"),
            format!("PATH={}", std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin".into())),
            "LC_ALL=C.UTF-8".into(),
            format!("XDG_RUNTIME_DIR=/run/user/{uid}"),
            format!("DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus"),
            format!("{}={}", dil::VARIABLE, dil::code()),
        ];
        let mut all = vec!["-u", &name, "--", "env", "-i"];
        all.extend(env.iter().map(String::as_str));
        all.extend([exe.as_str(), super::kisi::PERSONAL]);
        all.extend(args);
        let out = self.run("runuser", &all);
        if !out.ok {
            self.warn(t!("Kişisel dosyalara ait bir iş yapılamadı: {}", out.why()));
        }
        let mut rest = Vec::new();
        for l in out.out.lines() {
            let Some((mark, text)) = l.split_once(' ') else { continue };
            match mark {
                "+" => self.did(text),
                "!" => self.warn(text),
                ">" => self.advise(text),
                "." => self.say(text),
                "=" => rest.push(text.to_string()),
                _ => {}
            }
        }
        rest
    }

    fn kept(&self, whole: bool) -> rapor::Kept {
        let s = &self.now.state;
        let n = |list: &[String]| list.len() as u32;
        rapor::Kept { whole, jobs: self.done_jobs.iter().map(|j| j.to_string()).collect(), counts: Some((n(&s.done), n(&s.warnings), n(&s.advice))), file: String::new() }
    }

    fn trace(&self, whole: bool) {
        let _ = write_whole(&self.dir.join("adareva.json"), &self.kept(whole).trace().to_string());
    }

    fn wrap_up(&mut self) {
        let head = self.summary();
        match rapor::put_together(&self.base, &self.dir, &head, self.kept(!self.now.state.stopped)) {
            Ok(path) => {
                self.now.state.report = path.to_string_lossy().into_owned();
                self.now.state.folder.clear();
                self.now.log = File::options().append(true).open(&path).ok();
                self.head = head;
            }
            Err(e) => {
                self.now.log(&t!("Rapor tek metin yapılamadı: {}", e));
                let summary = self.dir.join("ozet.txt");
                let _ = write_whole(&summary, &head);
                self.now.state.report = summary.to_string_lossy().into_owned();
            }
        }
        self.now.write();
    }

    fn steps(&mut self, plan: &[&'static Step]) {
        self.now.state.steps = plan.iter().map(|s| dil::word(s.name).to_string()).collect();
        let mut n = 0;
        for step in plan {
            if self.stopped() {
                break;
            }
            n += 1;
            let s = &mut self.now.state;
            (s.step, s.step_begun, s.percent, s.line) = (n, zaman::now(), None, String::new());
            self.now.write();
            self.now.log(&format!("==== [{n}/{}] {} ====", plan.len(), dil::word(step.name)));
            self.job = step.jobs.first().copied().unwrap_or("");
            if (step.run)(self) {
                let done: Vec<_> = step.jobs.iter().copied().filter(|j| self.has(j)).collect();
                self.now.state.jobs.extend(done.iter().map(|j| j.to_string()));
                self.done_jobs.extend(done);
            }
            self.trace(false);
        }
        self.job = "";
        self.now.state.percent = None;
        if self.stopped() {
            self.now.state.stopped = true;
            self.warn(t!("Bakım durduruldu; {} işten {} tanesi yapıldı.", plan.len(), n));
        }
        self.trace(!self.now.state.stopped);
    }

    fn summary(&self) -> String {
        let s = &self.now.state;
        let mut t = t!("Adareva Bakım - {}\nİşlem: {}\nToplam süre: {}\n", date_and_clock(s.begun), name_of(&s.slug), span(s.ended - s.begun));
        if s.freed > 0 {
            t += &t!("Açılan yer: {}\n", size(s.freed));
        }
        if s.stopped {
            t += t!("Bakım yarıda durduruldu; bilgisayar açık kaldı.\n");
        } else if s.reboot {
            t += t!("YENİDEN BAŞLATMA GEREKİYOR: bazı değişiklikler bilgisayar yeniden başlatılınca tamamlanır.\n");
        }
        if !s.end_note.is_empty() {
            t += &format!("{}\n", s.end_note);
        }
        let left: Vec<String> = s.left.iter().map(|(_, text)| text.clone()).collect();
        for (name, list, mark) in [(t!("UYARILAR"), &s.warnings, '!'), (t!("ÖNERİLER"), &s.advice, '>'), (t!("ÖNCEKİ BAKIMDAN KALANLAR"), &left, '!'), (t!("YAPILANLAR"), &s.done, '+')] {
            if list.is_empty() && mark != '+' {
                continue;
            }
            t += &format!("\n{name} ({})\n", list.len());
            for l in list {
                t += &format!("  {mark} {l}\n");
            }
        }
        t
    }

    fn end_note(&mut self, text: &str) {
        self.now.log(text);
        self.now.state.end_note = text.into();
        let (head, path) = (self.summary(), PathBuf::from(&self.now.state.report));
        if rapor::change_head(&path, &self.head, &head).is_ok() {
            self.now.log = File::options().append(true).open(&path).ok();
            self.head = head;
        }
    }

    fn stays(&mut self, restart: bool) -> bool {
        let Some(why) = self.stay.clone() else { return false };
        self.end_note(&if restart { t!("Bilgisayar kendiliğinden yeniden başlatılmadı: {}", why) } else { t!("Bilgisayar kendiliğinden kapatılmadı: {}", why) });
        true
    }

    fn finish(&mut self, end: End) {
        let restart = end == End::Restart;
        if end == End::On || self.now.state.stopped {
            return;
        }
        if restart && !self.now.state.reboot {
            self.end_note(t!("Yeniden başlatma gerekmedi; bilgisayar açık kaldı."));
            return;
        }
        if self.stays(restart) {
            return;
        }
        self.now.state.goes_at = zaman::now() + LAST_CALL;
        self.now.state.stage = "sayiyor".into();
        self.now.write();
        while zaman::now() < self.now.state.goes_at {
            if self.stopped() {
                self.now.state.goes_at = 0;
                self.end_note(if restart { t!("Yeniden başlatmadan vazgeçildi; uygun bir zamanda kendin yeniden başlat.") } else { t!("Kapatmadan vazgeçildi; bilgisayar açık kaldı.") });
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        self.now.state.goes_at = 0;
        let Ok(_still) = isler::boot_quiet(self) else {
            self.stay = Some(t!("önyükleyiciye hâlâ yazılıyor.").into());
            self.stays(restart);
            return;
        };
        if self.signed.is_some() {
            isler::boot_check(self);
            if self.stays(restart) {
                return;
            }
        }
        self.end_note(if restart { t!("Başta seçildiği gibi bilgisayar yeniden başlatıldı.") } else { t!("Başta seçildiği gibi bilgisayar kapatıldı.") });
        self.now.state.stage = "bitti".into();
        self.now.state.ended = zaman::now();
        self.now.write();
        let gone = self.run("systemctl", &["--no-ask-password", "--check-inhibitors=no", if restart { "reboot" } else { "poweroff" }]);
        if !gone.ok {
            let why = gone.why();
            self.end_note(&if restart { t!("Bilgisayar yeniden başlatılamadı; kendin yapabilirsin. ({})", why) } else { t!("Bilgisayar kapatılamadı; kendin yapabilirsin. ({})", why) });
        }
    }
}

fn hold() -> Option<Child> {
    Command::new("systemd-inhibit")
        .args(["--what=sleep:idle:shutdown:handle-lid-switch", "--mode=block", "--who=Adareva", &format!("--why={}", t!("Bakım sürüyor")), "sleep", "infinity"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()
}

pub fn free_room(path: &Path) -> Option<(u64, u64)> {
    let out = Command::new("df").args(["-B1", "--output=avail,size"]).arg(path).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut n = text.lines().nth(1)?.split_whitespace().map(|v| v.parse().ok());
    Some((n.next()??, n.next()??))
}

pub fn main(args: &[String]) -> i32 {
    if unsafe { geteuid() } != 0 {
        return NOT_ROOT;
    }
    let Some(order) = Order::read(args) else { return NOT_STARTED };
    dil::choose(if order.turkish { dil::Choice::Turkish } else { dil::Choice::English });
    let Some(user) = user_of(order.uid) else { return NOT_STARTED };
    unsafe {
        signal(SIGTERM, told_to_end);
    }
    work(&order, user, Path::new(DIR))
}

fn work(order: &Order, user: User, base: &Path) -> i32 {
    let _ = std::fs::create_dir_all(base);
    let _ = std::os::unix::fs::chown(base, None, Some(user.gid));
    let _ = std::fs::set_permissions(base, std::fs::Permissions::from_mode(0o750));
    let Ok(lock) = File::create(base.join("kilit")) else { return NOT_STARTED };
    if !(0..5).any(|i| {
        std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 200 }));
        lock.try_lock().is_ok()
    }) {
        return RUNS_ALREADY;
    }
    let begun = zaman::now();
    let mut earlier = (order.slug == coz::SLUG).then(|| std::fs::read_to_string(base.join("durum.json")).ok()).flatten().and_then(|t| serde_json::from_str(&t).ok()).and_then(|v| State::read(&v)).unwrap_or_default();
    let gone = Gone::handed(&order.stop);
    earlier.delete(gone.texts_of(&earlier.report));
    let dir = base.join(format!("{}_{}", stamp(begun), order.slug));
    if std::fs::create_dir_all(&dir).is_err() {
        return NOT_STARTED;
    }
    let state = State { stage: "calisiyor".into(), slug: order.slug.clone(), begun, end: order.end.id().into(), folder: dir.to_string_lossy().into_owned(), reboot: coz::restart_waits_still(&earlier), left: coz::still_open(&earlier, &order.jobs), about: earlier.about.clone(), ..State::default() };
    let log = File::create(dir.join(rapor::LOG)).ok();
    let mut w = Work {
        base: base.into(),
        dir,
        user,
        now: Now { file: base.join("durum.json"), log, written: Instant::now(), news: false, state },
        stop: order.stop.clone(),
        chosen: order.jobs.clone(),
        done_jobs: Vec::new(),
        job: "",
        gone,
        stay: None,
        signed: None,
        head: String::new(),
    };
    w.now.write();
    let mut held = hold();
    let room = |w: &Work| free_room(&w.user.home).map_or(0, |r| r.0);
    let before = room(&w);
    let plan: Vec<&'static Step> = PLAN.iter().filter(|s| s.wanted(&order.jobs)).collect();
    w.steps(&plan);
    let mut left = coz::still_open(&earlier, &w.done_jobs);
    left.retain(|(_, text)| !w.now.state.warnings.contains(text) && !w.now.state.advice.contains(text));
    w.now.state.left = left;
    w.now.state.freed = room(&w).saturating_sub(before);
    w.now.state.ended = zaman::now();
    isler::after(&mut w);
    w.wrap_up();
    rapor::take_in(base);
    if let Some(mut h) = held.take() {
        jobs::end_group(&mut h);
    }
    w.finish(order.end);
    w.now.state.stage = "bitti".into();
    w.now.write();
    drop(lock);
    DONE
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn a_work(name: &str, jobs: &[&'static str]) -> Work {
        let base = std::env::temp_dir().join(format!("adareva-bakim-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("rapor")).unwrap();
        Work {
            dir: base.join("rapor"),
            user: User { name: "deneme".into(), uid: 1000, gid: 1000, home: base.join("ev") },
            now: Now { file: base.join("durum.json"), log: None, written: Instant::now(), news: false, state: State::default() },
            stop: base.join("dur"),
            chosen: jobs.to_vec(),
            done_jobs: Vec::new(),
            job: "",
            gone: Gone::default(),
            stay: None,
            signed: None,
            head: String::new(),
            base,
        }
    }

    #[test]
    fn an_order_is_read_as_it_was_written_and_only_known_jobs_get_in() {
        let o = Order { uid: 1000, jobs: vec!["paket", "trim"], end: End::Off, slug: "hizli-temizlik".into(), stop: "/run/user/1000/adareva-bakim-dur".into(), turkish: false };
        let args = o.arguments();
        assert_eq!(args[0], WORKER);
        assert_eq!(Order::read(&args[1..]), Some(o));
        let bad = |uid: &str, slug: &str, end: &str, jobs: &str, stop: &str| Order::read(&[uid, slug, end, jobs, stop, "tr"].map(String::from));
        assert!(bad("1000", "x", "acik", "geri-al", "/run/x").is_some());
        assert!(bad("1000", "duzeltme", "acik", "imzala,birlestir,kilit", "/run/x").is_some());
        assert!(bad("1000", "x", "acik", "paket,rm", "/run/x").is_none());
        assert!(bad("1000", "x", "acik", "", "/run/x").is_none());
        assert!(bad("1000", "../x", "acik", "paket", "/run/x").is_none());
        assert!(bad("1000", "x", "simdi", "paket", "/run/x").is_none());
        assert!(bad("1000", "x", "acik", "paket", "run/x").is_none());
        assert!(bad("-1", "x", "acik", "paket", "/run/x").is_none());
        assert!(Order::read(&args[1..args.len() - 1]).is_some(), "without the language");
        assert!(Order::read(&args).is_none(), "seven of them");
    }

    #[test]
    fn how_far_it_is_is_read_as_it_was_written() {
        let s = State {
            stage: "calisiyor".into(),
            slug: "tam-bakim".into(),
            begun: 1_766_500_000,
            steps: vec!["Bir".into(), "İki".into()],
            step: 2,
            step_begun: 1_766_500_100,
            percent: Some(45),
            line: "x".into(),
            end: "kapat".into(),
            reboot: true,
            freed: 1024,
            folder: "/var/log/adareva-bakim/x".into(),
            report: "/var/log/adareva-bakim/raporlar/x.txt".into(),
            done: vec!["a".into()],
            advice: vec!["b".into(), "c".into()],
            fixes: vec![("imza".into(), "b".into())],
            left: vec![("".into(), "d".into()), ("imza".into(), "e".into()), ("ag".into(), "f".into())],
            about: [("c".to_string(), About { name: "kapanma".into(), at: 1_766_000_000, job: "cokme".into() })].into(),
            jobs: vec!["cokme".into()],
            hidden: vec!["y".into()],
            ..State::default()
        };
        let back = State::read(&serde_json::from_str(&s.json().to_string()).unwrap()).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.step_name(), "İki");
        assert_eq!(back.open_fixes(), ["imza", "ag"]);
        assert!(State::read(&json!({})).is_none());
        assert_eq!(s.json().as_object().unwrap().len(), 26);
        let mut s = State { warnings: vec!["w".into()], ..back };
        let off = s.delete(&["b", "c", "d", "e", "yok"].map(String::from));
        assert_eq!(off.iter().map(|(t, a)| (t.as_str(), a.at)).collect::<Vec<_>>(), [("c", 1_766_000_000), ("d", 0)]);
        assert_eq!((s.warnings.clone(), s.advice.clone(), s.open_fixes()), (vec!["w".into()], vec!["b".into()], vec!["imza".into(), "ag".into()]));
        assert_eq!(s.left.len(), 2);
    }

    #[test]
    fn what_the_user_deleted_isnt_said_again() {
        let mut w = a_work("silinen", &[]);
        w.job = "saglik";
        let gone = |lines: &[(&str, i64)]| Gone::read(&json!({"satirlar": lines.iter().map(|(n, at)| json!({"ne": n, "zaman": at, "is": "saglik"})).collect::<Vec<_>>()}));
        w.gone = gone(&[("Disk dolu", 0), ("# paket bekliyor", 0), ("kapanma", 100), ("imzasız", 0)]);
        w.warn_fix("Disk dolu", "yer");
        w.advise("12 paket bekliyor");
        w.tell("3 kez kapanmış".into(), false, "kapanma", Kind::Record("kapanma", 100));
        assert!(w.now.state.warnings.is_empty() && w.now.state.advice.is_empty() && w.now.state.fixes.is_empty());
        assert_eq!(w.now.state.hidden, ["Disk dolu", "# paket bekliyor", "kapanma"]);
        w.tell("1 kez kapanmış".into(), false, "kapanma", Kind::Record("kapanma", 101));
        w.warn_fix("imzasız", "imza");
        w.job = "paket";
        w.warn("Disk dolu");
        assert_eq!(w.now.state.warnings, ["1 kez kapanmış", "imzasız", "Disk dolu"]);
        assert_eq!(w.now.state.about["1 kez kapanmış"], About { name: "kapanma".into(), at: 101, job: "saglik".into() });
        let _ = std::fs::remove_dir_all(&w.base);
    }

    #[test]
    fn a_user_is_read_from_passwd() {
        assert_eq!(parse_user("ada:x:1000:1001:Ada:/home/ada:/usr/bin/fish"), Some(User { name: "ada".into(), uid: 1000, gid: 1001, home: "/home/ada".into() }));
        assert_eq!(parse_user("kotu:x:1000:1000::ev:/bin/sh"), None);
        assert_eq!(parse_user(""), None);
    }

    #[test]
    fn programs_are_run_heard_and_ended() {
        let mut w = a_work("kos", &[]);
        let o = w.run("sh", &["-c", "echo merhaba; echo olmadi >&2; exit 3"]);
        assert_eq!((o.ok, o.code, o.out.trim(), o.err.trim()), (false, 3, "merhaba", "olmadi"));
        assert_eq!(w.run("boyle-bir-program-yok", &[]).code, 127);
        let mut heard = Vec::new();
        let o = w.watch("sh", &["-c", "echo bir; printf '%%10\\r%%20\\n'; echo iki >&2"], |_, h| {
            if let Heard::Line(l) = h {
                heard.push(l.to_string());
            }
            true
        });
        assert!(o.ok);
        assert_eq!(heard, ["bir", "%10", "%20", "iki"]);
        let begun = Instant::now();
        let o = w.watch("sh", &["-c", "echo basladi; sleep 30"], |_, h| !matches!(h, Heard::Moment));
        assert!(!o.ok && begun.elapsed() < Duration::from_secs(8), "{:?}", begun.elapsed());
        assert_eq!(Out { out: "a\nerror: failed to commit (conflicting files)\nb\n".into(), ..Out::default() }.why(), "error: failed to commit (conflicting files)");
        let _ = std::fs::remove_dir_all(&w.base);
    }

    #[test]
    fn steps_follow_one_another_until_one_is_told_to_stop() {
        fn first(w: &mut Work) -> bool {
            w.did("biri oldu");
            true
        }
        fn second(w: &mut Work) -> bool {
            std::fs::write(w.stop_file(), "").unwrap();
            false
        }
        static STEPS: [Step; 3] = [Step { jobs: &["paket"], name: "Bir", run: first }, Step { jobs: &["trim"], name: "İki", run: second }, Step { jobs: &["aur"], name: "Üç", run: first }];
        let mut w = a_work("adim", &["paket", "trim", "aur"]);
        w.steps(&STEPS.iter().collect::<Vec<_>>());
        let s = &w.now.state;
        assert!(s.stopped && s.step == 2);
        assert_eq!((s.done.len(), s.warnings[0].as_str()), (1, "Bakım durduruldu; 3 işten 2 tanesi yapıldı."));
        let v: Value = serde_json::from_str(&std::fs::read_to_string(w.dir.join("adareva.json")).unwrap()).unwrap();
        assert_eq!(v, json!({"tamam": false, "isler": ["paket"]}));
        let text = w.summary();
        assert!(text.contains("YAPILANLAR (1)\n  + biri oldu") && text.contains("UYARILAR (1)") && !text.contains("ÖNERİLER"), "{text}");
        let _ = std::fs::remove_dir_all(&w.base);
    }
}
