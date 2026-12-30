use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, WindowFromPoint};

use super::session::is_playing;
use super::who;
use crate::log;
use crate::taskbar::winwatch::process_of;

const LOOK: Duration = Duration::from_millis(200);
const STAYS: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Say {
    Plays { heard: bool },
    Still,
    Away,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Film {
    #[default]
    Still,
    Silent,
    Plays,
    Waits,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Under {
    Film,
    Player(String),
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq)]
enum Do {
    Film(bool),
    Player(String, bool),
}

#[derive(Debug)]
struct Held {
    id: String,
    quiet: bool,
}

#[derive(Default)]
struct Rule {
    film: Film,
    held: Vec<Held>,
    under: Under,
}

impl Rule {
    fn idle(&self) -> bool {
        self.held.is_empty() && !matches!(self.film, Film::Plays | Film::Waits)
    }

    fn hold(&mut self, playing: &[String]) -> Vec<Do> {
        let new: Vec<_> = playing.iter().filter(|p| self.held.iter().all(|h| h.id != **p || h.quiet)).cloned().collect();
        self.held.retain(|h| !new.contains(&h.id));
        self.held.extend(new.iter().map(|id| Held { id: id.clone(), quiet: false }));
        new.into_iter().map(|id| Do::Player(id, false)).collect()
    }

    fn release(&mut self) -> Vec<Do> {
        self.held.drain(..).map(|h| Do::Player(h.id, true)).collect()
    }

    fn hear(&mut self, said: Say, playing: &[String]) -> Vec<Do> {
        match said {
            Say::Plays { heard: true } => {
                self.film = Film::Plays;
                self.hold(playing)
            }
            Say::Plays { heard: false } => {
                self.film = Film::Silent;
                self.release()
            }
            Say::Still => {
                self.film = Film::Still;
                Vec::new()
            }
            Say::Away => {
                self.film = Film::Still;
                self.release()
            }
        }
    }

    fn wait(&mut self, out: &mut Vec<Do>) {
        if self.film == Film::Plays {
            self.film = Film::Waits;
            out.push(Do::Film(false));
        }
    }

    fn look(&mut self, under: Under, playing: &[String]) -> Vec<Do> {
        let mut out = Vec::new();
        for h in &mut self.held {
            h.quiet |= !playing.contains(&h.id);
        }
        let wanted = |p: &String| self.held.iter().find(|h| h.id == *p).is_none_or(|h| h.quiet);
        let started: Vec<String> = playing.iter().filter(|p| wanted(p)).cloned().collect();
        self.held.retain(|h| !started.contains(&h.id));
        if !started.is_empty() {
            self.wait(&mut out);
        }
        if under != self.under {
            match &under {
                Under::Film if self.film == Film::Waits => {
                    self.film = Film::Still;
                    out.push(Do::Film(true));
                }
                Under::Player(id) if self.held.iter().any(|h| h.id == *id) => {
                    self.wait(&mut out);
                    self.held.retain(|h| h.id != *id);
                    out.push(Do::Player(id.clone(), true));
                }
                _ => {}
            }
            self.under = under;
        }
        out
    }
}

pub struct Turns(Sender<Say>);

impl Turns {
    pub fn start(film: isize, play: impl Fn(bool) + Send + 'static) -> Turns {
        let (to, hear) = channel();
        let spawned = std::thread::Builder::new().name("film-turns".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            watch(film, &hear, &play);
        });
        if let Err(e) = spawned {
            log::debug(&format!("film turns: {e}"));
        }
        Turns(to)
    }

    pub fn say(&self, what: Say) {
        let _ = self.0.send(what);
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        self.say(Say::Away);
    }
}

fn watch(film: isize, hear: &Receiver<Say>, play: &dyn Fn(bool)) {
    let mut rule = Rule::default();
    let mut manager = None;
    let mut exes: HashMap<String, Option<String>> = HashMap::new();
    let mut seen = (Under::Other, 0u8);
    loop {
        let said = if rule.idle() {
            match hear.recv() {
                Ok(s) => Some(s),
                Err(_) => return,
            }
        } else {
            match hear.recv_timeout(LOOK) {
                Ok(s) => Some(s),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        if manager.is_none() {
            manager = Manager::RequestAsync().and_then(|m| m.join()).ok();
        }
        let all = manager.as_ref().map(sessions).unwrap_or_default();
        let playing: Vec<String> = all.iter().filter(|(_, s)| is_playing(s)).map(|(id, _)| id.clone()).collect();
        let todo = match said {
            Some(s) => rule.hear(s, &playing),
            None => {
                let here = under(film, &all, &mut exes);
                seen = if here == seen.0 { (here, seen.1.saturating_add(1)) } else { (here, 1) };
                let stays = if seen.1 >= STAYS { seen.0.clone() } else { rule.under.clone() };
                rule.look(stays, &playing)
            }
        };
        for what in todo {
            match what {
                Do::Film(on) => play(on),
                Do::Player(id, on) => all.iter().filter(|(i, _)| *i == id).for_each(|(_, s)| tell(s, on)),
            }
        }
    }
}

fn sessions(m: &Manager) -> Vec<(String, Session)> {
    let Ok(list) = m.GetSessions() else { return Vec::new() };
    (0..list.Size().unwrap_or(0)).filter_map(|i| list.GetAt(i).ok()).filter_map(|s| Some((s.SourceAppUserModelId().ok()?.to_string_lossy(), s))).collect()
}

fn tell(s: &Session, on: bool) {
    if is_playing(s) == on {
        return;
    }
    let told = if on { s.TryPlayAsync() } else { s.TryPauseAsync() };
    if let Err(e) = told {
        log::debug(&format!("film turns: a player isn't told: {e}"));
    }
}

fn under(film: isize, all: &[(String, Session)], exes: &mut HashMap<String, Option<String>>) -> Under {
    let mut at = POINT::default();
    if unsafe { GetCursorPos(&mut at) }.is_err() {
        return Under::Other;
    }
    let w = unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) };
    if w == HWND(film as *mut _) {
        return Under::Film;
    }
    let (_, exe) = process_of(w);
    if exe.is_empty() {
        return Under::Other;
    }
    all.iter()
        .find(|(id, _)| {
            let its = exes.entry(id.clone()).or_insert_with(|| who::program(id).or_else(|| who::find(id).map(|p| p.exe)));
            its.as_ref().is_some_and(|e| e.eq_ignore_ascii_case(&exe))
        })
        .map_or(Under::Other, |(id, _)| Under::Player(id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPLE: &str = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";

    fn apple(on: bool) -> Do {
        Do::Player(APPLE.into(), on)
    }

    fn over_apple() -> Under {
        Under::Player(APPLE.into())
    }

    fn begun() -> (Rule, Vec<String>) {
        let mut r = Rule::default();
        let playing = vec![APPLE.to_string()];
        assert!(r.idle());
        assert_eq!(r.hear(Say::Plays { heard: true }, &playing), [apple(false)]);
        assert_eq!(r.look(Under::Film, &playing), []);
        assert_eq!(r.look(Under::Film, &[]), []);
        assert!(!r.idle());
        (r, playing)
    }

    #[test]
    fn the_one_under_the_pointer_plays() {
        let (mut r, playing) = begun();
        assert_eq!(r.look(Under::Other, &[]), []);
        assert_eq!(r.look(over_apple(), &[]), [Do::Film(false), apple(true)]);
        assert_eq!(r.look(over_apple(), &playing), []);
        assert_eq!(r.look(Under::Other, &playing), []);
        assert_eq!(r.look(Under::Film, &playing), [Do::Film(true)]);
        assert_eq!(r.hear(Say::Plays { heard: true }, &playing), [apple(false)]);
        assert_eq!(r.look(Under::Film, &[]), []);
        assert_eq!(r.look(over_apple(), &[]), [Do::Film(false), apple(true)]);
    }

    #[test]
    fn a_film_that_was_stopped_by_hand_stays_so() {
        let (mut r, playing) = begun();
        assert_eq!(r.hear(Say::Still, &[]), []);
        assert_eq!(r.look(over_apple(), &[]), [apple(true)]);
        assert_eq!(r.look(Under::Film, &playing), []);
        assert!(r.idle(), "nothing is waited for");
    }

    #[test]
    fn music_someone_starts_is_heard_alone() {
        let (mut r, playing) = begun();
        assert_eq!(r.look(Under::Film, &playing), [Do::Film(false)]);
        assert_eq!(r.look(Under::Film, &playing), []);
        assert_eq!(r.look(Under::Other, &playing), []);
        assert_eq!(r.look(Under::Film, &playing), [Do::Film(true)]);
    }

    #[test]
    fn the_music_goes_on_when_the_film_is_gone_or_silent() {
        let (mut r, ..) = begun();
        assert_eq!(r.hear(Say::Away, &[]), [apple(true)]);
        assert!(r.idle());
        let (mut r, playing) = begun();
        assert_eq!(r.hear(Say::Plays { heard: false }, &[]), [apple(true)]);
        assert!(r.idle());
        assert_eq!(r.hear(Say::Plays { heard: true }, &playing), [apple(false)]);
        let mut r = Rule::default();
        assert_eq!(r.hear(Say::Plays { heard: true }, &[]), []);
        assert_eq!((r.look(over_apple(), &[]), r.hear(Say::Away, &[])), (vec![], vec![]));
    }

    #[test]
    fn a_player_that_does_not_stop_is_let_be() {
        let mut r = Rule::default();
        let playing = vec!["Radyo".to_string()];
        r.hear(Say::Plays { heard: true }, &playing);
        assert_eq!(r.look(Under::Film, &playing), []);
        assert_eq!(r.look(Under::Film, &playing), []);
        assert_eq!(r.film, Film::Plays);
    }
}
