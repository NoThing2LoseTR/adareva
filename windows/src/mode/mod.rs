mod pc;
mod settle;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use settle::{OFF, ON, Turn as Turned, settle};

use crate::i18n::tr;
use crate::ui::line_icon::LineIcon;

pub type Turn = Turned<Mode>;
type Changes = settle::Changes<Knob>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Balanced,
    Game,
    Work,
    Saver,
}

pub const ALL: [Mode; 4] = [Mode::Balanced, Mode::Game, Mode::Work, Mode::Saver];

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Balanced => tr("Balanced"),
            Mode::Game => tr("Game"),
            Mode::Work => tr("Work"),
            Mode::Saver => tr("Saver"),
        }
    }

    pub fn says(self) -> &'static str {
        match self {
            Mode::Balanced => tr("Everything as you have set it yourself"),
            Mode::Game => tr("Full power and Windows' Game Mode; notifications and videos wait"),
            Mode::Work => tr("The videos on the desktop rest; notifications come"),
            Mode::Saver => tr("Least power; the videos and what only decorates rest"),
        }
    }

    pub fn icon(self) -> LineIcon {
        match self {
            Mode::Balanced => LineIcon::Balance,
            Mode::Game => LineIcon::Gamepad,
            Mode::Work => LineIcon::Briefcase,
            Mode::Saver => LineIcon::Leaf,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Knob {
    Plan,
    PowerPlugged,
    PowerBattery,
    GameMode,
    Quiet,
    EnergySaver,
}

const KNOBS: [Knob; 6] = [Knob::Plan, Knob::PowerPlugged, Knob::PowerBattery, Knob::GameMode, Knob::Quiet, Knob::EnergySaver];

const PLAN_BALANCED: &str = "381b4222f69441f09685ff5bb260df2e";
const POWER_BEST: &str = "ded574b545a04f42873746345c09c238";
const POWER_LEAST: &str = "961cc77725474f9d81747d86181b8a7a";

fn wants(mode: Mode, knob: Knob, own_way: bool) -> Option<&'static str> {
    match (mode, knob) {
        (Mode::Game, Knob::PowerPlugged | Knob::PowerBattery) => (!own_way).then_some(POWER_BEST),
        (Mode::Game, Knob::GameMode | Knob::Quiet) => Some(ON),
        (Mode::Game, Knob::EnergySaver) => Some(OFF),
        (Mode::Work, Knob::GameMode) => Some(OFF),
        (Mode::Saver, Knob::Plan) => Some(PLAN_BALANCED),
        (Mode::Saver, Knob::PowerPlugged | Knob::PowerBattery) => Some(POWER_LEAST),
        (Mode::Saver, Knob::GameMode) => Some(OFF),
        (Mode::Saver, Knob::EnergySaver) => Some(ON),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    mode: Mode,
    back: Option<Mode>,
    changes: Changes,
}

impl Kept {
    fn goes_on(mut self) -> Kept {
        for m in std::iter::once(&mut self.mode).chain(self.back.as_mut()) {
            if *m == Mode::Game {
                *m = Mode::Balanced;
            }
        }
        self
    }
}

static NOW: AtomicU8 = AtomicU8::new(0);
static BACK: Mutex<Option<Mode>> = Mutex::new(None);
static WORK: OnceLock<Sender<Job>> = OnceLock::new();
static GOES_ON: AtomicBool = AtomicBool::new(false);

enum Job {
    Settle { turned: bool },
    Rest(Sender<()>),
}

const FILE: &str = "mode.json";

const REST: Duration = Duration::from_secs(3);

pub fn now() -> Mode {
    ALL.get(usize::from(NOW.load(Ordering::Relaxed))).copied().unwrap_or_default()
}

pub fn videos_rest() -> bool {
    now() != Mode::Balanced
}

fn back() -> Option<Mode> {
    *BACK.lock().unwrap_or_else(|e| e.into_inner())
}

fn put(mode: Mode, back: Option<Mode>) {
    *BACK.lock().unwrap_or_else(|e| e.into_inner()) = back;
    NOW.store(ALL.iter().position(|m| *m == mode).unwrap_or(0) as u8, Ordering::Relaxed);
}

fn tell(job: Job) {
    if let Some(w) = WORK.get() {
        let _ = w.send(job);
    }
}

pub fn take(mode: Mode) {
    change(mode, None);
}

pub fn save_on_battery() {
    change(Mode::Saver, Some(now()).filter(|m| *m != Mode::Saver));
}

fn change(mode: Mode, back: Option<Mode>) {
    put(mode, back);
    tell(Job::Settle { turned: false });
    crate::wallpaper::video::look();
}

pub fn on_power() -> Option<Turn> {
    static PLUGGED: Mutex<Option<bool>> = Mutex::new(None);
    let power = crate::power::now();
    let was = PLUGGED.lock().unwrap_or_else(|e| e.into_inner()).replace(power.plugged);
    let turn = power.battery.and_then(|_| settle::turned(was, power.plugged, now() == Mode::Saver, back()));
    if let Some(Turned::Back(mode)) = turn {
        change(mode, None);
    } else if was.is_some_and(|w| w != power.plugged) {
        tell(Job::Settle { turned: true });
    }
    turn
}

pub fn start() {
    if cfg!(test) || WORK.get().is_some() {
        return;
    }
    let file = crate::config::data_dir().join(FILE);
    let kept = crate::kept::load::<Kept>(&file).goes_on();
    put(kept.mode, kept.back);
    let (tx, rx) = channel();
    let begun = std::thread::Builder::new().name("mode".into()).spawn(move || run(&rx, &file, kept));
    match begun {
        Ok(_) => {
            let _ = WORK.set(tx);
            tell(Job::Settle { turned: false });
        }
        Err(e) => crate::log::debug(&format!("the modes' thread failed to start: {e}")),
    }
}

pub fn hand_over() {
    GOES_ON.store(true, Ordering::Relaxed);
}

pub fn rest() {
    if GOES_ON.load(Ordering::Relaxed) {
        return;
    }
    let (tx, rx) = channel();
    tell(Job::Rest(tx));
    let _ = rx.recv_timeout(REST);
}

pub fn put_back(app: &std::path::Path) {
    let file = app.join("data").join(FILE);
    if !file.is_file() {
        return;
    }
    let mut changes = crate::kept::load::<Kept>(&file).changes;
    if changes.is_empty() {
        return;
    }
    for wrong in settle(&mut pc::Pc::new(), &KNOBS, |_| None, None, &mut changes) {
        crate::log::debug(&format!("the mode's end: {wrong}"));
    }
    if let Err(e) = crate::kept::save(&file, &Kept { changes, ..Kept::default() }) {
        crate::log::debug(&format!("keeping the mode failed: {e}"));
    }
}

fn run(jobs: &Receiver<Job>, file: &std::path::Path, mut kept: Kept) {
    let mut pc = pc::Pc::new();
    let own_way = pc::own_way(&crate::sensors::pc::cpu_name());
    while let Ok(job) = jobs.recv() {
        let (mut turned, mut rest) = (false, None);
        for job in std::iter::once(job).chain(jobs.try_iter()) {
            match job {
                Job::Settle { turned: t } => turned |= t,
                Job::Rest(done) => rest = Some(done),
            }
        }
        let before = kept.clone();
        (kept.mode, kept.back) = (now(), back());
        let mode = if rest.is_some() { Mode::Balanced } else { kept.mode };
        let again = turned.then_some(Knob::EnergySaver);
        for wrong in settle(&mut pc, &KNOBS, |k| wants(mode, k, own_way), again, &mut kept.changes) {
            crate::log::debug(&format!("mode {mode:?}: {wrong}"));
        }
        if kept != before
            && let Err(e) = crate::kept::save(file, &kept)
        {
            crate::log::debug(&format!("keeping the mode failed: {e}"));
        }
        if let Some(done) = rest {
            let _ = done.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::settle::Settings;
    use super::*;

    struct Made(BTreeMap<Knob, String>);

    impl Settings<Knob> for Made {
        fn read(&mut self, knob: Knob) -> Option<String> {
            self.0.get(&knob).cloned()
        }
        fn write(&mut self, knob: Knob, v: &str) -> Result<(), String> {
            self.0.insert(knob, v.into());
            Ok(())
        }
    }

    fn laptop() -> Made {
        let usual = "00000000000000000000000000000000";
        let own_plan = "a1d0c6e45b7f4c2e9f3a6e8b2d4f7c10";
        Made([(Knob::Plan, own_plan), (Knob::PowerPlugged, POWER_BEST), (Knob::PowerBattery, usual), (Knob::GameMode, ON), (Knob::Quiet, OFF), (Knob::EnergySaver, OFF)].map(|(k, v)| (k, v.to_string())).into())
    }

    #[test]
    fn a_mode_changes_what_it_says_and_everything_comes_back() {
        for mode in ALL {
            for own_way in [false, true] {
                let (mut pc, mut c) = (laptop(), Changes::new());
                settle(&mut pc, &KNOBS, |k| wants(mode, k, own_way), None, &mut c);
                for k in KNOBS {
                    let want = wants(mode, k, own_way).map_or_else(|| laptop().0[&k].clone(), String::from);
                    assert_eq!(pc.0[&k], want, "{mode:?} {k:?}");
                }
                settle(&mut pc, &KNOBS, |k| wants(Mode::Balanced, k, own_way), None, &mut c);
                assert_eq!((&pc.0, c.len()), (&laptop().0, 0), "{mode:?}");
            }
        }
    }

    #[test]
    fn game_is_for_the_one_evening() {
        let kept = |mode, back| Kept { mode, back, ..Kept::default() }.goes_on();
        assert_eq!(kept(Mode::Game, None).mode, Mode::Balanced);
        assert_eq!(kept(Mode::Saver, Some(Mode::Game)), Kept { mode: Mode::Saver, back: Some(Mode::Balanced), ..Kept::default() });
        assert_eq!(kept(Mode::Saver, Some(Mode::Work)).back, Some(Mode::Work));
    }

    #[test]
    fn the_plan_goes_back_after_the_power_modes_that_need_it() {
        struct Told(Made, Vec<Knob>);
        impl Settings<Knob> for Told {
            fn read(&mut self, knob: Knob) -> Option<String> {
                self.0.read(knob)
            }
            fn write(&mut self, knob: Knob, v: &str) -> Result<(), String> {
                self.1.push(knob);
                self.0.write(knob, v)
            }
        }
        let (mut pc, mut c) = (Told(laptop(), Vec::new()), Changes::new());
        settle(&mut pc, &KNOBS, |k| wants(Mode::Saver, k, false), None, &mut c);
        assert_eq!(pc.1.first(), Some(&Knob::Plan));
        settle(&mut pc, &KNOBS, |_| None, None, &mut c);
        assert_eq!(pc.1.last(), Some(&Knob::Plan));
    }

    #[test]
    fn it_is_kept_as_words_and_an_older_file_is_understood() {
        let mut c = Kept { mode: Mode::Saver, back: Some(Mode::Work), ..Kept::default() };
        settle(&mut laptop(), &KNOBS, |k| wants(Mode::Saver, k, false), None, &mut c.changes);
        let text = serde_json::to_string(&c).unwrap();
        assert!(text.contains("\"saver\"") && text.contains("\"game_mode\""), "{text}");
        assert_eq!(serde_json::from_str::<Kept>(&text).unwrap(), c);
        assert_eq!(serde_json::from_str::<Kept>("{}").unwrap(), Kept::default());
        assert_eq!(Kept::default().mode, Mode::Balanced, "no mode comes by itself");
    }
}
