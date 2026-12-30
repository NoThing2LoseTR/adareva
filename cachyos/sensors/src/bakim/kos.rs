use std::fs::{File, TryLockError};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::bak::{self, Now};
use super::gecmis::{self, MONTH, Last};
use super::isci::{self, DIR, Order, State};
use super::isler::read_old;
use super::silinen::{self, Gone};
use super::zaman::{self, ago, ago_short, clock, span};
use super::{End, Group, JOBS, Preset, coz, name_of, rapor, saat, size, virus};
use crate::{ada, dil, jobs, log, t, tn};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Asking,
    Running,
    Counting,
    Over,
    Broken,
    Refused(String),
}

impl Stage {
    fn id(&self) -> &'static str {
        match self {
            Stage::Idle => "bos",
            Stage::Asking => "soruyor",
            Stage::Running => "calisiyor",
            Stage::Counting => "sayiyor",
            Stage::Over => "bitti",
            Stage::Broken => "yarida",
            Stage::Refused(_) => "olmadi",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub stage: Stage,
    pub state: State,
    pub stopping: bool,
    pub before: Option<Box<Run>>,
    pub note: String,
    pub whole: Option<Box<(State, Gone)>>,
}

impl Run {
    pub fn active(&self) -> bool {
        matches!(self.stage, Stage::Asking | Stage::Running | Stage::Counting)
    }
}

struct Window {
    seen: Option<Instant>,
    front: u64,
    preset: String,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static WINDOW: Mutex<Window> = Mutex::new(Window { seen: None, front: 0, preset: String::new() });

fn with<T>(f: impl FnOnce(&mut Run) -> T) -> T {
    f(RUN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Run::default))
}

pub fn now() -> Run {
    with(|r| r.clone())
}

fn stop_file() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", my_uid())));
    dir.join("adareva-bakim-dur")
}

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map_or(u32::MAX, |m| m.uid())
}

fn busy(dir: &Path) -> bool {
    File::open(dir.join("kilit")).is_ok_and(|f| matches!(f.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

fn read_state(dir: &Path) -> Option<State> {
    State::read(&serde_json::from_str(&std::fs::read_to_string(dir.join("durum.json")).ok()?).ok()?)
}

fn program() -> PathBuf {
    std::env::current_exe().ok().filter(|p| p.is_file()).unwrap_or_else(|| "/usr/local/bin/adareva-sensors".into())
}

fn unit(order: &Order, exe: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "--quiet",
        "--collect",
        "--unit=adareva-bakim",
        "--service-type=exec",
        "--nice=5",
        "--property=KillMode=mixed",
        "--property=TimeoutStopSec=30min",
        "--",
    ]
    .map(String::from)
    .to_vec();
    args.insert(0, format!("--description={}", t!("Adareva: bakım")));
    let exe_is_plain = exe.to_str().is_some_and(|p| p.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)));
    if exe_is_plain {
        args.insert(0, format!("--property=ExecStopPost=-{} {}", exe.display(), saat::BACK));
    }
    args.push(exe.to_string_lossy().into_owned());
    args.extend(order.arguments());
    args
}

pub fn start(ids: &[String], end: &str, slug: &str) -> Result<(), String> {
    let known = isci::known_jobs(ids.iter().map(String::as_str)).ok_or(t!("Bilinmeyen iş"))?;
    let end = End::from_id(end).ok_or(t!("Bilinmeyen bitiş"))?;
    if !isci::slug_ok(slug) {
        return Err(t!("Bilinmeyen ad").into());
    }
    if busy(Path::new(DIR)) || with(|r| r.active() || {
        let was = std::mem::take(r);
        *r = Run { stage: Stage::Asking, before: (slug == coz::SLUG && was.stage == Stage::Over).then(|| Box::new(was)), ..Run::default() };
        false
    }) {
        return Err(t!("Zaten bir bakım sürüyor").into());
    }
    tell_islands();
    let order = Order { uid: my_uid(), jobs: known, end, slug: slug.into(), stop: stop_file(), turkish: dil::turkish() };
    let _ = std::thread::Builder::new().name("bakim".into()).spawn(move || {
        let _ = std::fs::remove_file(&order.stop);
        silinen::hand_over(&order.stop, true);
        let begun = zaman::now();
        let out = Command::new("systemd-run").args(unit(&order, &program())).env("SYSTEMD_BUS_TIMEOUT", "300").env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).output();
        match out {
            Ok(o) if o.status.success() => follow(Some(begun)),
            Ok(o) => refuse(refusal(&String::from_utf8_lossy(&o.stderr))),
            Err(e) => refuse(t!("Bakım başlatılamadı: systemd-run çalışmadı ({}).", e)),
        }
    });
    Ok(())
}

pub fn mend(ids: &[String]) -> Result<(), String> {
    let known: Vec<String> = now().state.open_fixes().into_iter().filter(|id| ids.is_empty() || ids.contains(id)).collect();
    let jobs = coz::jobs_of(&known);
    if jobs.is_empty() {
        return Err(t!("Düzeltilecek bir şey yok").into());
    }
    start(&jobs, End::On.id(), coz::SLUG)
}

pub fn delete(texts: &[String]) -> Result<(), String> {
    with(|r| {
        if r.stage != Stage::Over {
            return Err(t!("Silinecek bir sonuç yok").to_string());
        }
        let was = (r.state.clone(), silinen::now());
        let off = r.state.delete(texts);
        if off.is_empty() {
            return Err(t!("Silinecek satır bulunamadı").into());
        }
        r.whole.get_or_insert_with(|| Box::new(was));
        silinen::delete(&off, &r.state);
        Ok(())
    })
}

pub fn put_back(all: bool) {
    with(|r| {
        let before = r.whole.take().map(|was| {
            let gone;
            (r.state, gone) = *was;
            gone
        });
        if let Some(gone) = if all { Some(Gone::default()) } else { before } {
            silinen::put_back(gone);
        }
    });
}

pub fn refusal(err: &str) -> String {
    let e = err.trim();
    let has = |all: &[&str]| all.iter().any(|s| e.contains(s));
    if has(&["Access denied", "authentication required", "Not authorized", "not authorized", "Permission denied"]) {
        t!("Yönetici şifresi verilmedi; hiçbir şey yapılmadı.").into()
    } else if has(&["already loaded", "already exists", "has a fragment file"]) {
        t!("Önceki bakım henüz kapanmadı; birkaç saniye sonra yeniden dene.").into()
    } else if has(&["timed out", "No reply"]) {
        t!("Şifre penceresine cevap gelmedi; hiçbir şey yapılmadı.").into()
    } else {
        t!("Bakım başlatılamadı: {}", e.lines().last().unwrap_or(t!("bilinmeyen sebep")))
    }
}

fn refuse(why: String) {
    log(&format!("bakım: {why}"));
    with(|r| {
        *r = match r.before.take() {
            Some(was) => Run { note: why, ..*was },
            None => Run { stage: Stage::Refused(why), ..Run::default() },
        }
    });
    tell_islands();
}

pub fn resume() {
    let _ = std::thread::Builder::new().name("bakim".into()).spawn(|| {
        let dir = Path::new(DIR);
        if busy(dir) {
            follow(None);
        } else if let Some(s) = read_state(dir).filter(|s| s.stage != "bitti" && !gecmis::last().seen(s.begun)) {
            with(|r| *r = Run { stage: Stage::Broken, state: s, ..Run::default() });
            tell_islands();
        }
    });
}

fn hold_screen() -> Option<Child> {
    Command::new("kde-inhibit").args(["--power", "--screenSaver", "sleep", "86400"]).process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
}

fn stage_of(state: Option<&State>, held: bool, waited: Duration) -> Stage {
    match state {
        None if waited < Duration::from_secs(20) => Stage::Asking,
        None => Stage::Refused(t!("Bakım başlayamadı. Ayrıntısı: journalctl -u adareva-bakim").into()),
        Some(s) if s.stage == "bitti" => Stage::Over,
        Some(_) if !held => Stage::Broken,
        Some(s) if s.stage == "sayiyor" => Stage::Counting,
        Some(_) => Stage::Running,
    }
}

fn follow(begun: Option<i64>) {
    let dir = Path::new(DIR);
    let mut held_screen = hold_screen();
    let started = Instant::now();
    loop {
        let held = busy(dir);
        let state = read_state(dir).filter(|s| begun.is_none_or(|b| s.begun + 2 >= b));
        let stage = stage_of(state.as_ref(), held, started.elapsed());
        let (was, stage) = with(|r| {
            let was = r.stage.clone();
            r.stage = stage;
            if let Some(s) = state {
                r.state = s;
            }
            (was, r.stage.clone())
        });
        if was != stage {
            tell_islands();
            if stage == Stage::Counting {
                let s = now().state;
                gecmis::tell(t!("Bakım bitti"), if s.end == "kapat" { t!("Bilgisayar 2 dakika sonra kapanacak. Vazgeçmek için Adareva'nın Bakım sekmesini aç.") } else { t!("Bilgisayar 2 dakika sonra yeniden başlayacak. Vazgeçmek için Adareva'nın Bakım sekmesini aç.") });
            }
        }
        if !matches!(stage, Stage::Asking | Stage::Running | Stage::Counting) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if let Some(mut c) = held_screen.take() {
        jobs::end_group(&mut c);
    }
    let _ = std::fs::remove_file(stop_file());
    silinen::hand_over(&stop_file(), false);
    bak::forget();
    gecmis::track();
    let over = now();
    if over.stage == Stage::Over {
        silinen::heard(&over.state);
    }
    tell_islands();
    let (title, body) = ending(&over);
    gecmis::tell(&title, &body);
    if let Stage::Refused(why) = over.stage {
        refuse(why);
    }
}

pub fn count_words((done, warnings, advice): (u32, u32, u32)) -> String {
    let mut s = t!("{} iş yapıldı", done);
    if warnings > 0 {
        s += &t!(", {} uyarı", warnings);
    }
    if advice > 0 {
        s += &t!(", {} öneri", advice);
    }
    s
}

fn counts(s: &State) -> (u32, u32, u32) {
    (s.done.len() as u32, s.warnings.len() as u32, s.advice.len() as u32)
}

fn ending(r: &Run) -> (String, String) {
    let s = &r.state;
    match &r.stage {
        Stage::Over if s.stopped => (t!("Bakım durduruldu").into(), count_words(counts(s))),
        Stage::Over => {
            let restart = if s.reboot && s.end != "kapat" { t!(". Yeniden başlatman gerekiyor") } else { "" };
            let first = s.open_fixes().iter().any(|id| id == "imza");
            let more = match s.fixes.len() {
                _ if first => t!(". Yeniden başlatmadan önce Bakım penceresinden önyükleyicinin imzasını düzelt!").to_string(),
                0 => restart.to_string(),
                n => restart.to_string() + &t!(". {} tanesi Bakım penceresinden tek tıkla düzelir", n),
            };
            (t!("{} bitti", name_of(&s.slug)), count_words(counts(s)) + &more)
        }
        Stage::Refused(why) => (t!("Bakım başlamadı").into(), why.clone()),
        _ => (t!("Bakım yarıda kaldı").into(), t!("Son iş: {}", s.step_name())),
    }
}

pub fn stop() {
    with(|r| {
        if r.active() && std::fs::write(stop_file(), "").is_ok() {
            r.stopping = true;
        }
    });
}

pub fn dismiss() {
    let seen = with(|r| {
        if r.active() {
            return None;
        }
        Some(std::mem::take(r).state.begun)
    });
    if let Some(begun) = seen {
        gecmis::set_seen(begun);
        tell_islands();
    }
}

pub fn tell_islands() {
    static TOLD: Mutex<Option<Value>> = Mutex::new(None);
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let how = short();
    if told.as_ref() != Some(&how) {
        ada::post_upkeep(how.clone());
        *told = Some(how);
    }
}

pub fn short() -> Value {
    let r = now();
    json!({"asama": r.stage.id(), "bitisAni": r.state.goes_at, "bekliyor": gecmis::last().waits(zaman::now())})
}

pub fn window_asked() -> Option<Instant> {
    WINDOW.lock().unwrap_or_else(|e| e.into_inner()).seen
}

pub const DISK: &str = "disk-alani";

pub fn call_window(preset: &str) -> bool {
    let lock = || WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let asked = Instant::now();
    {
        let mut w = lock();
        w.front += 1;
        w.preset = Preset::ALL.into_iter().map(Preset::slug).chain([DISK]).find(|s| *s == preset).unwrap_or_default().into();
        if w.seen.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            return false;
        }
    }
    while asked.elapsed() < Duration::from_millis(1600) {
        std::thread::sleep(Duration::from_millis(40));
        if lock().seen.is_some_and(|t| t > asked) {
            return true;
        }
    }
    false
}

const TOOLS: [(&str, &str, &str, &str); 11] = [
    (tn!("AUR paketlerini güncelle"), tn!("Terminalde açılır; ne derleneceğini gösterip sorar"), "paru", "t:paru -Sua"),
    (tn!("AUR paketlerini güncelle"), tn!("Terminalde açılır; ne derleneceğini gösterip sorar"), "yay", "t:yay -Sua"),
    (tn!("Sistemi terminalde güncelle"), tn!("Güncelleme bir soru soruyorsa burada cevaplanır"), "pacman", "t:sudo pacman -Syu"),
    ("CachyOS Hello", tn!("CachyOS'un kendi araçları: sürücüler, çekirdekler, düzeltmeler"), "cachyos-hello", "cachyos-hello"),
    (tn!("Geri dönüş noktaları"), tn!("Btrfs Assistant: anlık görüntüler, geri dönme"), "btrfs-assistant-launcher", "btrfs-assistant-launcher"),
    ("Filelight", tn!("Klasörlerin büyüklüğü, halka halka"), "filelight", "filelight"),
    (tn!("Sistem İzleyicisi"), tn!("İşlemci, bellek, disk ve ağ, canlı"), "plasma-systemmonitor", "plasma-systemmonitor"),
    (tn!("Başlangıç uygulamaları"), tn!("Oturum açılınca kendiliğinden başlayanlar"), "systemsettings", "systemsettings kcm_autostart"),
    (tn!("Güç yönetimi"), tn!("Uyku, ekranın kararması, güç profili"), "systemsettings", "systemsettings kcm_powerdevilprofilesconfig"),
    (tn!("Ekranlar"), tn!("Çözünürlük, yenileme hızı, HDR"), "systemsettings", "systemsettings kcm_kscreen"),
    (tn!("Bilgi Merkezi"), tn!("Donanım, sürücüler, disklerin sağlığı"), "kinfocenter", "kinfocenter"),
];

fn tools() -> Value {
    let terminal = [("konsole", "konsole -e"), ("alacritty", "alacritty -e"), ("kitty", "kitty"), ("ghostty", "ghostty -e")].into_iter().find(|(p, _)| jobs::which(p).is_some()).map(|(_, c)| c);
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for (name, about, needs, cmd) in TOOLS {
        if jobs::which(needs).is_none() || seen.contains(&name) {
            continue;
        }
        let cmd = match (cmd.strip_prefix("t:"), terminal) {
            (None, _) => cmd.to_string(),
            (Some(_), None) => continue,
            (Some(c), Some(t)) => format!("{t} sh -c \"{c}; echo; printf '{}'; read x\"", t!("Kapatmak için Enter: ")),
        };
        seen.push(name);
        let said: Vec<String> = dil::both(tn!("Araçlar")).iter().zip(dil::both(name)).map(|(tools, name)| format!("{tools} > {name}")).collect();
        out.push(json!({"ad": dil::word(name), "aciklama": dil::word(about), "komut": cmd, "sozu": said}));
    }
    out.into()
}

fn undo_names() -> Vec<&'static str> {
    const NAMES: [(&str, &str); 4] = [("guc", tn!("Güç profili")), ("fare", tn!("Fare ivmesi")), ("haftalik-trim", tn!("Haftalık SSD bakımı")), ("haftalik-paket", tn!("Haftalık paket temizliği"))];
    let old = read_old(&Path::new(DIR).join("ilk-ayarlar.json"));
    NAMES.iter().filter(|(k, _)| old.contains_key(*k)).map(|(_, n)| dil::word(n)).collect()
}

fn report_of(run: &Run) -> Option<PathBuf> {
    let s = &run.state;
    let path = match run.stage {
        Stage::Over | Stage::Counting if !s.report.is_empty() => PathBuf::from(&s.report),
        Stage::Broken if !s.folder.is_empty() => Path::new(&s.folder).join(rapor::LOG),
        _ => return None,
    };
    path.is_file().then_some(path)
}

pub fn report_text() -> Option<String> {
    let text = std::fs::read(report_of(&now())?).ok()?;
    Some(rapor::without_log(&String::from_utf8_lossy(&text)).to_string())
}

pub fn json(window: bool) -> Value {
    if window {
        WINDOW.lock().unwrap_or_else(|e| e.into_inner()).seen = Some(Instant::now());
    }
    let run = now();
    if !run.active() {
        bak::look(window);
    }
    let last = gecmis::last();
    let at = zaman::now();
    let mut v = json!({
        "asama": run.stage.id(),
        "duruyor": run.stopping,
        "hazir": presets(&last, at),
        "satirlar": rows(&run, &last, at),
        "hatirlat": last.remind,
        "siradaki": last.next(at),
        "bekliyor": last.waits(at),
        "klasor": Some(rapor::place(Path::new(DIR))).filter(|p| p.is_dir()).unwrap_or_else(|| DIR.into()),
        "saat": at,
        "dil": dil::code(),
    });
    if run.stage != Stage::Idle {
        let s = &run.state;
        let mut k = s.json();
        k["adi"] = name_of(&s.slug).into();
        k["sayilar"] = count_words(counts(s)).into();
        k["isAdi"] = s.step_name().into();
        k["baslangic"] = clock(s.begun).into();
        let running = |since: i64| if run.active() { span(at - since) } else { String::new() };
        k["gecen"] = running(s.begun).into();
        k["isGecen"] = running(s.step_begun).into();
        k["surdu"] = span(s.ended - s.begun).into();
        for (key, list) in [("uyarilar", &s.warnings), ("oneriler", &s.advice)] {
            k[key] = coz::with_fixes(list, &s.fixes, &s.about);
        }
        k["kalanlar"] = coz::with_fixes(s.left.iter().map(|(_, text)| text), &s.left, &s.about);
        let lines = |s: &State| s.warnings.len() + s.advice.len() + s.left.len();
        k["silinen"] = run.whole.as_ref().map_or(0, |w| lines(&w.0) - lines(s)).into();
        k["olmadi"] = run.note.clone().into();
        k["rapor"] = report_of(&run).map_or(String::new(), |p| p.to_string_lossy().into_owned()).into();
        k["acilanYazi"] = if s.freed >= 1 << 20 { size(s.freed) } else { String::new() }.into();
        v["kosu"] = k;
        if let Stage::Refused(why) = &run.stage {
            v["neden"] = why.clone().into();
        }
    }
    if window {
        v["gruplar"] = Group::ALL.iter().map(|g| json!({"id": g.id(), "ad": g.name(), "aciklama": g.about()})).collect();
        v["isler"] = all_jobs(&last, at);
        v["geriAl"] = undo_names().into();
        v["araclar"] = tools();
        v["silinen"] = silinen::now().len().into();
        let w = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        v["pencere"] = json!({"one": w.front, "hazir": w.preset});
    }
    v
}

fn presets(last: &Last, at: i64) -> Value {
    Preset::ALL
        .iter()
        .map(|p| {
            let when = last.of(*p);
            let late = *p != Preset::Settings && when.map_or(*p == Preset::Full && crate::brand::ALL_ON, |t| at - t >= MONTH);
            json!({
                "id": p.slug(), "ad": p.name(), "simge": p.icon(), "gec": late,
                "son": when.map_or(t!("Hiç yapılmadı").into(), |t| ago(t, at)), "sonKisa": when.map_or(String::new(), |t| ago_short(t, at)),
                "isler": JOBS.iter().filter(|j| p.has(j) && !(*p == Preset::Full && j.id == "virus" && !virus::there())).map(|j| j.id).collect::<Vec<_>>(),
            })
        })
        .collect()
}

fn rows(run: &Run, last: &Last, at: i64) -> Value {
    let mut all: Vec<(&str, String, bool)> = Vec::new();
    let running = run.active().then_some(run.state.folder.as_str());
    let mut past = gecmis::past(Path::new(DIR), running);
    if let Some(p) = &mut past
        && let (Some(c), Some((warnings, advice))) = (&mut p.counts, silinen::left_of(&p.report))
    {
        (c.1, c.2) = (warnings, advice);
    }
    if let Some(p) = &past {
        all.push(match p.counts {
            Some((_, w, _)) if w > 0 => (t!("Son bakım"), t!("{} uyarı", w), true),
            Some(_) => (t!("Son bakım"), t!("Sorunsuz").into(), false),
            None => (t!("Son bakım"), t!("Yarıda kaldı").into(), true),
        });
    }
    all.extend(bak::rows());
    all.push(match last.next(at) {
        _ if !last.remind => (t!("Aylık hatırlatma"), t!("Kapalı").into(), false),
        Some(day) => (t!("Aylık hatırlatma"), day, false),
        None if !last.waits(at) => (t!("Aylık hatırlatma"), t!("İlk bakımdan sonra").into(), false),
        None => (t!("Aylık bakım"), t!("Zamanı geldi").into(), true),
    });
    let report = past.map(|p| p.report).filter(|p| p.exists()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    all.iter()
        .map(|(n, w, mind)| {
            let mut row = json!({"ad": n, "deger": w, "dikkat": mind, "dosya": if *n == t!("Son bakım") { report.as_str() } else { "" }});
            if *n == t!("CachyOS diski") {
                (row["sayfa"], row["serit"]) = (DISK.into(), crate::disk::kept().into());
            }
            row
        })
        .collect()
}

fn all_jobs(last: &Last, at: i64) -> Value {
    JOBS.iter()
        .map(|j| {
            let (kind, words) = match bak::of(j.id) {
                Some(Now::Says(s)) => ("soyler", s),
                Some(Now::Already(s)) => ("tamam", s),
                Some(Now::Absent) => ("yok", String::new()),
                None if bak::looking(j.id) => ("bakiliyor", t!("Bakılıyor…").into()),
                None => ("bos", String::new()),
            };
            let words = if words.is_empty() { last.jobs.get(j.id).map_or(String::new(), |t| t!("Son: {}", ago(*t, at).to_lowercase())) } else { words };
            json!({
                "id": j.id, "grup": j.group.id(), "ad": dil::word(j.name), "aciklama": bak::more(j.id).unwrap_or_else(|| dil::word(j.about).to_string()),
                "sure": [j.minutes.0, j.minutes.1], "hal": kind, "durum": words,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worker_is_started_with_what_was_chosen() {
        let order = Order { uid: 1000, jobs: vec!["paket", "trim"], end: End::On, slug: "tam-bakim".into(), stop: "/run/user/1000/adareva-bakim-dur".into(), turkish: true };
        let args = unit(&order, Path::new("/usr/local/bin/adareva-sensors"));
        let at = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(&args[at + 1..], ["/usr/local/bin/adareva-sensors", "--bakim-isci", "1000", "tam-bakim", "acik", "paket,trim", "/run/user/1000/adareva-bakim-dur", "tr"]);
        assert!(args[..at].iter().any(|a| a == "--unit=adareva-bakim"));
        assert!(args[..at].iter().any(|a| a == "--property=ExecStopPost=-/usr/local/bin/adareva-sensors --bakim-saat-geri"));
        assert!(!unit(&order, Path::new("/home/a b/adareva-sensors")).iter().any(|a| a.contains("ExecStopPost")), "systemd would take it apart");
        let s = |x: &str| x.to_string();
        assert!(start(&[s("rm")], "acik", "x").is_err());
        assert!(start(&[s("paket")], "simdi", "x").is_err());
        assert!(start(&[s("paket")], "acik", "../x").is_err());
        assert_eq!(now().stage, Stage::Idle);
    }

    #[test]
    fn a_run_goes_from_the_password_to_its_end() {
        let s = |stage: &str| State { stage: stage.into(), steps: vec!["Virüs taraması".into()], step: 1, slug: "guncelleme".into(), done: vec!["a".into(), "b".into()], ..State::default() };
        let now = Duration::ZERO;
        assert_eq!(stage_of(None, false, now), Stage::Asking);
        assert!(matches!(stage_of(None, false, Duration::from_secs(30)), Stage::Refused(_)));
        assert_eq!(stage_of(Some(&s("calisiyor")), true, now), Stage::Running);
        assert_eq!(stage_of(Some(&s("sayiyor")), true, now), Stage::Counting);
        assert_eq!(stage_of(Some(&s("bitti")), true, now), Stage::Over);
        assert_eq!(stage_of(Some(&s("calisiyor")), false, now), Stage::Broken);
        let run = |stage, state| Run { stage, state, ..Run::default() };
        assert_eq!(ending(&run(Stage::Broken, s("calisiyor"))), ("Bakım yarıda kaldı".into(), "Son iş: Virüs taraması".into()));
        let reboot = State { reboot: true, warnings: vec!["w".into()], ..s("bitti") };
        assert_eq!(ending(&run(Stage::Over, reboot.clone())), ("Güncelleme bitti".into(), "2 iş yapıldı, 1 uyarı. Yeniden başlatman gerekiyor".into()));
        assert_eq!(ending(&run(Stage::Over, State { end: "kapat".into(), ..reboot.clone() })).1, "2 iş yapıldı, 1 uyarı");
        let fixes = |id: &str| State { fixes: vec![(id.into(), "w".into())], ..reboot.clone() };
        assert_eq!(ending(&run(Stage::Over, fixes("anlik"))).1, "2 iş yapıldı, 1 uyarı. Yeniden başlatman gerekiyor. 1 tanesi Bakım penceresinden tek tıkla düzelir");
        assert!(ending(&run(Stage::Over, fixes("imza"))).1.contains("Yeniden başlatmadan önce"));
        assert!(mend(&[]).is_err(), "nothing was found yet");
        assert!(delete(&["w".into()]).is_err(), "nor is there anything to delete");
        assert!(refusal("Failed to start transient service unit: Access denied").contains("şifresi verilmedi"));
        assert!(refusal("Failed to start transient service unit: Unit adareva-bakim.service was already loaded or has a fragment file.").contains("Önceki bakım"));
        assert!(refusal("x\nbaska bir sey").ends_with("baska bir sey"));
    }

    #[test]
    fn a_held_lock_is_seen_and_a_free_one_too() {
        let dir = std::env::temp_dir().join(format!("adareva-kilit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!busy(&dir), "no lock at all");
        let f = File::create(dir.join("kilit")).unwrap();
        assert!(!busy(&dir));
        f.try_lock().unwrap();
        assert!(busy(&dir));
        drop(f);
        assert!(!busy(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tab_and_the_window_get_what_they_show() {
        let v = json(true);
        assert_eq!(v["asama"], "bos");
        assert_eq!(v["hazir"].as_array().unwrap().len(), Preset::ALL.len());
        assert_eq!(v["isler"].as_array().unwrap().len(), JOBS.len());
        for j in v["isler"].as_array().unwrap() {
            assert!(v["gruplar"].as_array().unwrap().iter().any(|g| g["id"] == j["grup"]), "{j}");
        }
        assert!(v["satirlar"].as_array().unwrap().iter().any(|r| r["ad"].as_str().unwrap().starts_with("Aylık")));
        assert!(json(false).get("isler").is_none());
        assert!(TOOLS.iter().all(|t| !t.3.contains('"')));
        assert_eq!(count_words((14, 0, 3)), "14 iş yapıldı, 3 öneri");
    }
}
