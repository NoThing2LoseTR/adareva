mod desk;
mod keys;
mod open;
mod pick;
mod says;
mod scan;
mod task;

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PWSTR;

use super::{disks, hwinfo};
use crate::log;
use crate::setup::identity::{self, Outcome};
use keys::Key;

pub use desk::{main, program};

pub const WORD: &str = "--hwinfo";
const SET: &str = "set";
const BACK: &str = "back";
const DISKS: &str = "disks";
const NO_DISKS: &str = "no-disks";

const OURS: &str = r"Software\Adareva\HWiNFO";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Asking,
    Closing,
    Looking,
    Ticking,
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Refused,
    NotHere,
    StaysOpen,
    Silent,
    Nothing,
    OtherAccount,
    Gone,
    Odd,
}

const WHYS: [(Why, i32); 8] = [(Why::Refused, 5), (Why::NotHere, 8), (Why::StaysOpen, 9), (Why::Silent, 10), (Why::Nothing, 11), (Why::OtherAccount, 12), (Why::Odd, 13), (Why::Gone, 14)];

impl Why {
    fn code(self) -> i32 {
        WHYS.iter().find(|(w, _)| *w == self).map_or(1, |(_, c)| *c)
    }

    fn of(code: i32) -> Why {
        WHYS.iter().find(|(_, c)| *c == code).map_or(Why::Odd, |(w, _)| *w)
    }

    pub fn words(self) -> &'static str {
        match self {
            Why::Refused => k!("Permission wasn't given; nothing was done."),
            Why::NotHere => k!("HWiNFO isn't installed on this PC."),
            Why::StaysOpen => k!("HWiNFO couldn't be closed. Close it yourself (right-click its icon by the clock, Exit) and press again."),
            Why::Silent => k!("HWiNFO opened, but listed no sensors. Its window may be asking something: answer it and press again."),
            Why::Nothing => k!("No values came. HWiNFO is set as it was before; the guide shows how to do it by hand."),
            Why::OtherAccount => k!("HWiNFO runs under another Windows account, where its values can't be read."),
            Why::Gone => k!("HWiNFO opened and closed again at once. Open it yourself once to see what it says, then press again."),
            Why::Odd => k!("It didn't work out. HWiNFO is set as it was before; the guide shows how to do it by hand."),
        }
    }
}

impl Step {
    const ALL: [Step; 5] = [Step::Asking, Step::Closing, Step::Looking, Step::Ticking, Step::Waiting];

    pub fn words(self) -> (usize, &'static str) {
        let words = match self {
            Step::Asking => k!("Windows asks for permission: say Yes."),
            Step::Closing => k!("HWiNFO is being closed…"),
            Step::Looking => k!("Looking at what this PC measures. It takes a minute…"),
            Step::Ticking => k!("Choosing the values the panel shows…"),
            Step::Waiting => k!("HWiNFO starts again; waiting for its values…"),
        };
        (self as usize, words)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    No,
    Now(Step),
    Done,
    PutBack,
    Failed(Why),
}

static STATE: Mutex<State> = Mutex::new(State::No);

pub fn state() -> State {
    STATE.lock().map(|s| *s).unwrap_or_default()
}

fn note(s: State) {
    if let Ok(mut now) = STATE.lock() {
        *now = s;
    }
}

#[cfg(test)]
pub fn pretend(s: State) {
    note(s);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Set,
    Back,
}

pub fn press(what: What) {
    if matches!(state(), State::Now(_)) {
        return;
    }
    note(State::Now(Step::Asking));
    let begun = std::thread::Builder::new().name("hwinfo".into()).spawn(move || {
        let end = go(what);
        hear_it_out();
        log::debug(&format!("HWiNFO set up: {end:?}"));
        hwinfo::learn_names();
        note(end);
    });
    if begun.is_err() {
        note(State::Failed(Why::Odd));
    }
}

fn go(what: What) -> State {
    let Some(sid) = own_sid().filter(|s| desk::is_sid(s)) else { return State::Failed(Why::Odd) };
    if let Some(k) = Key::make(HKEY_CURRENT_USER, OURS).ok().filter(|_| what == What::Set) {
        let _ = k.set_number("Step", Step::Asking as u32);
        let _ = k.forget("Log");
        let _ = k.forget("Reason");
    }
    let disks = if disks::all_told() { NO_DISKS } else { DISKS };
    let word = format!("{WORD} {} {sid} {disks}", if what == What::Set { SET } else { BACK });
    let ended = identity::start_as_admin(&word, || {
        let step = Key::open(HKEY_CURRENT_USER, OURS).and_then(|k| k.number("Step")).and_then(|n| Step::ALL.get(n as usize).copied());
        note(State::Now(step.unwrap_or(Step::Asking)));
    });
    match ended {
        Ok(0) if what == What::Set => State::Done,
        Ok(0) => State::PutBack,
        Ok(code) => State::Failed(Why::of(code as i32)),
        Err(Outcome::Declined) => State::Failed(Why::Refused),
        Err(e) => {
            log::debug(&format!("HWiNFO: {e:?}"));
            State::Failed(Why::Odd)
        }
    }
}

fn hear_it_out() {
    let Some(k) = Key::open(HKEY_CURRENT_USER, OURS) else { return };
    for line in k.texts("Log") {
        log::debug(&format!("as administrator: {line}"));
    }
}

fn own_sid() -> Option<String> {
    struct Token(HANDLE);
    impl Drop for Token {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    unsafe {
        let mut token = Token(HANDLE::default());
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token.0).ok()?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token.0, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        GetTokenInformation(token.0, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len).ok()?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub count: u32,
    pub missing: Vec<String>,
    pub before: bool,
    pub reason: String,
}

pub fn found() -> Found {
    let Some(k) = Key::open(HKEY_CURRENT_USER, OURS) else { return Found::default() };
    let missing = k.texts("Missing").first().map(|m| m.split(',').filter(|f| !f.is_empty()).map(String::from).collect()).unwrap_or_default();
    let reason = k.texts("Reason").into_iter().next().unwrap_or_default();
    Found { count: k.number("Count").unwrap_or_default(), missing, before: keys::is_there(HKEY_CURRENT_USER, &format!(r"{OURS}\Before")), reason }
}

pub fn names() -> hwinfo::Names {
    let lines = Key::open(HKEY_CURRENT_USER, OURS).map(|k| k.texts("Names")).unwrap_or_default();
    read_names(&lines)
}

fn read_names(lines: &[String]) -> hwinfo::Names {
    let one = |l: &String| {
        let mut p = l.split('\t').map(String::from);
        Some(((p.next()?, p.next()?), Arc::new((p.next()?, p.next()?))))
    };
    lines.iter().filter_map(one).collect()
}

pub fn has_task() -> bool {
    Key::open(HKEY_CURRENT_USER, OURS).and_then(|k| k.number("Task")).is_some_and(|t| t == 1)
}

pub fn start_by_task() -> bool {
    has_task() && own_sid().is_some_and(|sid| task::run_ours(&sid))
}

pub fn start_with_adareva() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::net::spawn("hwinfo-start", || {
        if hwinfo::processes().is_empty() {
            start_by_task();
        }
    });
}

pub fn forget_task() {
    task::forget();
}

pub fn forget() {
    let _ = keys::remove(HKEY_CURRENT_USER, OURS);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    NoTicks,
    Off,
    Closed,
}

pub fn gap() -> Gap {
    gap_at(desk::THEIRS)
}

fn gap_at(path: &str) -> Gap {
    let Some(k) = Key::open(HKEY_CURRENT_USER, path) else { return Gap::NoTicks };
    let ticked = |s: &String| Key::open(HKEY_CURRENT_USER, &format!(r"{path}\{s}")).is_some_and(|sensor| sensor.subkeys().iter().any(|r| Key::open(HKEY_CURRENT_USER, &format!(r"{path}\{s}\{r}")).is_some_and(|r| r.number(desk::TICK) == Some(1))));
    if !k.subkeys().iter().any(ticked) {
        Gap::NoTicks
    } else if k.number(desk::REPORTS) != Some(1) {
        Gap::Off
    } else {
        Gap::Closed
    }
}

#[cfg(test)]
mod tests;
