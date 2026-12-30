mod pc;
mod settle;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{config, jobs, log, media, notify, pil, t, tn};
use settle::{ON, Turn, settle, turned};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Balanced,
    Game,
    Work,
    Saver,
}

const ALL: [Mode; 4] = [Mode::Balanced, Mode::Game, Mode::Work, Mode::Saver];

impl Mode {
    pub fn id(self) -> &'static str {
        ["dengeli", "oyun", "is", "ekonomi"][self as usize]
    }

    pub fn from_id(id: &str) -> Option<Mode> {
        ALL.into_iter().find(|m| m.id() == id)
    }

    fn name(self) -> &'static str {
        crate::dil::word([tn!("Dengeli"), tn!("Oyun"), tn!("İş"), tn!("Ekonomi")][self as usize])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Knob {
    Power,
    Quiet,
}

impl Knob {
    fn id(self) -> &'static str {
        ["guc", "rahatsiz_etme"][self as usize]
    }
}

const KNOBS: [Knob; 2] = [Knob::Power, Knob::Quiet];

fn wants(mode: Mode, knob: Knob) -> Option<&'static str> {
    match (mode, knob) {
        (Mode::Game, Knob::Power) => Some("performance"),
        (Mode::Game, Knob::Quiet) => Some(ON),
        (Mode::Saver, Knob::Power) => Some("power-saver"),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    mode: Mode,
    back: Option<Mode>,
    boot: String,
    changes: settle::Changes<Knob>,
}

impl Kept {
    fn goes_on(mut self, boot: &str) -> Kept {
        for m in std::iter::once(&mut self.mode).chain(self.back.as_mut()) {
            if *m == Mode::Game && self.boot != boot {
                *m = Mode::Balanced;
            }
        }
        self.boot = boot.into();
        self
    }

    fn json(&self) -> Value {
        let changes: serde_json::Map<String, Value> = self.changes.iter().map(|(k, (was, ours))| (k.id().into(), json!([was, ours]))).collect();
        json!({"mod": self.mode.id(), "geri": self.back.map(Mode::id), "acilis": self.boot, "degisen": changes})
    }

    fn from_json(v: &Value) -> Kept {
        let mode = |k: &str| v[k].as_str().and_then(Mode::from_id);
        let word = |v: &Value| v.as_str().map(String::from);
        let changes = KNOBS.iter().filter_map(|k| Some((*k, (word(&v["degisen"][k.id()][0])?, word(&v["degisen"][k.id()][1])?)))).collect();
        Kept { mode: mode("mod").unwrap_or_default(), back: mode("geri"), boot: word(&v["acilis"]).unwrap_or_default(), changes }
    }
}

fn file() -> PathBuf {
    media::data_dir().join("mod.json")
}

fn load(file: &Path) -> Kept {
    Kept::from_json(&std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

fn save(file: &Path, kept: &Kept) {
    let new = file.with_extension("json.yeni");
    if let Err(e) = std::fs::write(&new, kept.json().to_string()).and_then(|_| std::fs::rename(&new, file)) {
        log(&format!("mode: not kept: {e}"));
    }
}

static NOW: Mutex<(Mode, Option<Mode>)> = Mutex::new((Mode::Balanced, None));
static WORK: OnceLock<Sender<Sender<()>>> = OnceLock::new();

const EVERY: Duration = Duration::from_secs(4);
const TRIES: u32 = 100;
const AGAIN: u32 = 30;
const WAIT: Duration = Duration::from_secs(5);

pub fn now() -> Mode {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).0
}

fn put(mode: Mode, back: Option<Mode>) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = (mode, back);
    let (tx, rx) = channel();
    if WORK.get().is_some_and(|w| w.send(tx).is_ok()) {
        let _ = rx.recv_timeout(WAIT);
    }
}

pub fn take(mode: Mode) {
    log(&format!("mode: {}", mode.id()));
    put(mode, None);
}

pub fn start() {
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default().trim().to_string();
    let kept = load(&file()).goes_on(&boot);
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = (kept.mode, kept.back);
    let (tx, rx) = channel();
    if std::thread::Builder::new().name("mod".into()).spawn(move || run(&rx, &file(), kept)).is_ok() {
        let _ = WORK.set(tx);
    }
}

fn run(asked: &Receiver<Sender<()>>, file: &Path, mut kept: Kept) {
    let mut told = false;
    let mut tries = 0;
    let mut plugged = None;
    let mut done: Option<Sender<()>> = None;
    let mut again = AGAIN;
    loop {
        let before = kept.clone();
        (kept.mode, kept.back) = *NOW.lock().unwrap_or_else(|e| e.into_inner());
        let wrong = settle(&mut pc::Pc, &KNOBS, |k| wants(kept.mode, k), None, &mut kept.changes);
        if again == AGAIN {
            wrong.iter().for_each(|w| log(&format!("mode {}: {w}", kept.mode.id())));
        }
        let left = again > 0 && (!wrong.is_empty() || kept.changes.keys().any(|k| wants(kept.mode, *k).is_none()));
        if kept != before {
            save(file, &kept);
        }
        if let Some(done) = done.take() {
            let _ = done.send(());
        }
        if !told && tries < TRIES {
            told = pc::rest_videos(kept.mode != Mode::Balanced);
            tries += 1;
        }
        loop {
            let power = pil::now();
            if power.portable {
                let turn = turned(plugged.replace(!power.on_battery), !power.on_battery, now() == Mode::Saver, NOW.lock().unwrap_or_else(|e| e.into_inner()).1);
                match turn {
                    Some(Turn::Ask) if config::load().ask_saver => ask(),
                    Some(Turn::Back(mode)) => {
                        *NOW.lock().unwrap_or_else(|e| e.into_inner()) = (mode, None);
                        notify("battery-profile-balanced", &t!("Yeniden {} modu", mode.name()), t!("Bilgisayar fişe takıldı"));
                        (told, tries, again) = (false, 0, AGAIN);
                        break;
                    }
                    _ => {}
                }
            }
            let news = if power.portable || left || !told && tries < TRIES { asked.recv_timeout(EVERY) } else { asked.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match news {
                Ok(tx) => {
                    done = Some(tx);
                    (told, tries, again) = (false, 0, AGAIN);
                    break;
                }
                Err(RecvTimeoutError::Timeout) if left => {
                    again -= 1;
                    break;
                }
                Err(RecvTimeoutError::Timeout) if !told && tries < TRIES => {
                    told = pc::rest_videos(kept.mode != Mode::Balanced);
                    tries += 1;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn ask() {
    let _ = std::thread::Builder::new().name("mod-soru".into()).spawn(|| {
        if jobs::which("notify-send").is_none() {
            return;
        }
        let out = Command::new("notify-send")
            .args(["-a", "Adareva", "-i", "battery-profile-powersave", "-t", "25000", "-A", &format!("ac={}", t!("Aç")), "-A", &format!("kalsin={}", t!("Şimdi değil")), t!("Pile geçildi"), t!("Ekonomi modu açılsın mı?")])
            .stdin(Stdio::null())
            .output();
        let yes = out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "ac");
        let was = now();
        if yes && was != Mode::Saver && pil::now().on_battery {
            log("mode: ekonomi, until the charger is back");
            put(Mode::Saver, Some(was));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_is_known_by_its_name() {
        for m in ALL {
            assert_eq!(Mode::from_id(m.id()), Some(m));
        }
        assert_eq!(Mode::from_id("game"), None);
        assert!(KNOBS.iter().all(|k| wants(Mode::Balanced, *k).is_none()), "everything as the owner has it");
    }

    #[test]
    fn game_ends_with_the_pc_and_the_others_go_on() {
        let kept = |mode| Kept { mode, back: Some(Mode::Work), boot: "one".into(), ..Kept::default() };
        assert_eq!(kept(Mode::Game).goes_on("one").mode, Mode::Game, "only Adareva started again");
        assert_eq!(kept(Mode::Game).goes_on("two"), Kept { boot: "two".into(), ..kept(Mode::Balanced) });
        assert_eq!(kept(Mode::Saver).goes_on("two").mode, Mode::Saver);
        let waits = |boot| Kept { back: Some(Mode::Game), ..kept(Mode::Saver) }.goes_on(boot).back;
        assert_eq!((waits("one"), waits("two")), (Some(Mode::Game), Some(Mode::Balanced)));
        assert_eq!(Kept::default().goes_on("one").mode, Mode::Balanced, "no mode comes by itself");
    }

    #[test]
    fn it_is_kept_and_a_broken_file_is_none() {
        let dir = std::env::temp_dir().join(format!("adareva-mod-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mod.json");
        assert_eq!(load(&file), Kept::default());
        let kept = Kept { mode: Mode::Saver, back: Some(Mode::Balanced), boot: "one".into(), changes: [(Knob::Power, ("balanced".to_string(), "power-saver".to_string()))].into() };
        save(&file, &kept);
        assert_eq!(load(&file), kept);
        std::fs::write(&file, "{").unwrap();
        assert_eq!(load(&file), Kept::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
