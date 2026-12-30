use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use windows::Foundation::{AsyncStatus, IAsyncOperation, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};
use windows::core::{Interface, Result, RuntimeType};

use super::newsong::NewSong;
use super::timeline::{ART_RETRIES, SessionState, art_retry_due, choose_art, held, pick_session, prefer};
use super::who::{self, Player};
use super::{MediaSnapshot, MusicAction, apple};
use crate::events::{AppEvent, EventSender};
use crate::log;

static PLAYER: Mutex<String> = Mutex::new(String::new());
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LIVE: Mutex<Option<Weak<Shared>>> = Mutex::new(None);

pub fn set_player(player: &str) {
    let changed = PLAYER.lock().is_ok_and(|mut p| {
        let changed = *p != player;
        *p = player.to_string();
        changed
    });
    let live = LIVE.lock().ok().and_then(|l| l.clone());
    if let (true, Some(weak)) = (changed, live) {
        let spawned = std::thread::Builder::new().name("music-pick".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            refresh(&weak);
        });
        if let Err(e) = spawned {
            log::debug(&format!("music: {e}"));
        }
    }
}

pub fn players_seen() -> Vec<String> {
    SEEN.lock().map(|s| s.clone()).unwrap_or_default()
}

const MAX_ART_BYTES: u32 = 4 * 1024 * 1024;
const TICKS_PER_MS: i64 = 10_000;

struct Tracked {
    session: Session,
    id: String,
    playing: bool,
    last_active_ms: u64,
    tokens: [i64; 3],
    songs: NewSong,
    player: Option<Player>,
    looks: u8,
}

const PLAYER_LOOKS: u8 = 4;

impl Tracked {
    fn meet(&mut self, weak: &Weak<Shared>) {
        if self.player.is_some() || self.looks >= PLAYER_LOOKS {
            return;
        }
        self.looks += 1;
        self.player = who::find(&self.id);
        if let Some(p) = &self.player {
            let w = weak.clone();
            p.when_gone(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                refresh(&w);
            });
        }
    }

    fn over(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.runs())
    }
}

#[derive(Default)]
struct State {
    manager: Option<Manager>,
    sessions: Vec<Tracked>,
    over: Vec<Tracked>,
    art_key: Option<(String, String)>,
    art: Option<Arc<Vec<u8>>>,
    art_before: Option<Arc<Vec<u8>>>,
    art_tries: u8,
    art_pending: bool,
    last_sent: Option<Option<MediaSnapshot>>,
    hand: Option<(Session, u64)>,
}

const ART_RETRY_MS: u64 = 700;

#[derive(Default)]
struct Shown {
    session: Option<Session>,
    start_ticks: i64,
    duration_ms: u64,
}

struct Shared {
    tx: EventSender,
    state: Mutex<State>,
    shown: Mutex<Shown>,
    again: AtomicBool,
}

pub struct MusicService {
    shared: Arc<Shared>,
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn datetime_to_tick_ms(universal: i64) -> u64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    let now_ft = ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64;
    let now = now_ms();
    if universal <= 0 || universal > now_ft {
        return now;
    }
    now.saturating_sub(((now_ft - universal) / TICKS_PER_MS) as u64)
}

impl MusicService {
    pub fn start(tx: EventSender) -> Self {
        let shared = Arc::new(Shared { tx, state: Mutex::new(State::default()), shown: Mutex::new(Shown::default()), again: AtomicBool::new(false) });
        let weak = Arc::downgrade(&shared);
        if let Ok(mut live) = LIVE.lock() {
            *live = Some(weak.clone());
        }
        let spawned = std::thread::Builder::new().name("music".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if let Err(e) = init(&weak) {
                log::debug(&format!("media sessions unavailable: {e}"));
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("music thread failed: {e}"));
        }
        MusicService { shared }
    }

    pub fn act(&self, a: MusicAction) {
        if a == MusicAction::Switch {
            return self.switch();
        }
        let Ok(shown) = self.shared.shown.lock() else { return };
        let Some(s) = &shown.session else { return };
        if let Some(what) = by_its_window(s, a) {
            let weak = Arc::downgrade(&self.shared);
            let id = s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default();
            return apple::act(&id, what, move || {
                if let Some(shared) = weak.upgrade()
                    && let Ok(mut st) = shared.state.lock()
                {
                    st.last_sent = None;
                }
                refresh(&weak);
            });
        }
        let r = match a {
            MusicAction::PlayPause => s.TryTogglePlayPauseAsync().map(drop),
            MusicAction::Next => s.TrySkipNextAsync().map(drop),
            MusicAction::Prev => s.TrySkipPreviousAsync().map(drop),
            MusicAction::Seek(f) => {
                let ms = (f.clamp(0.0, 1.0) as f64 * shown.duration_ms as f64) as i64;
                s.TryChangePlaybackPositionAsync(shown.start_ticks + ms * TICKS_PER_MS).map(drop)
            }
            MusicAction::Switch => return,
        };
        if let Err(e) = r {
            log::debug(&format!("media action failed: {e}"));
        }
    }
}

fn declines_seek(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|p| p.Controls()).and_then(|c| c.IsPlaybackPositionEnabled()).is_ok_and(|on| !on)
}

fn by_its_window(s: &Session, a: MusicAction) -> Option<apple::Do> {
    let what = match a {
        MusicAction::Seek(f) if declines_seek(s) => apple::Do::Seek(f),
        MusicAction::Prev if s.GetPlaybackInfo().and_then(|p| p.Controls()).and_then(|c| c.IsPreviousEnabled()).is_ok_and(|on| !on) => apple::Do::Back,
        _ => return None,
    };
    apple::is(&s.SourceAppUserModelId().ok()?.to_string_lossy()).then_some(what)
}

impl MusicService {
    fn switch(&self) {
        let Some(shown) = self.shared.shown.lock().ok().and_then(|s| s.session.clone()) else { return };
        let weak = Arc::downgrade(&self.shared);
        let spawned = std::thread::Builder::new().name("music-switch".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let Some(shared) = weak.upgrade() else { return };
            if let Ok(mut st) = shared.state.lock() {
                let at = st.sessions.iter().position(|t| t.session == shown).map_or(0, |i| i + 1);
                let next = st.sessions.get(at).or(st.sessions.first()).map(|t| t.session.clone());
                st.hand = next.map(|s| (s, now_ms()));
            }
            refresh(&weak);
        });
        if let Err(e) = spawned {
            log::debug(&format!("music switch: {e}"));
        }
    }
}

impl Drop for MusicService {
    fn drop(&mut self) {
        if let Ok(mut st) = self.shared.state.lock() {
            let over = std::mem::take(&mut st.over);
            for t in st.sessions.drain(..).chain(over) {
                unsubscribe(&t);
            }
            if let Some(m) = st.manager.take() {
                drop(m);
            }
        }
    }
}

fn init(weak: &Weak<Shared>) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let w = weak.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&w);
        look_again(&w);
        Ok(())
    }))?;
    let w = weak.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&w);
        Ok(())
    }))?;
    if let Some(shared) = weak.upgrade() {
        if let Ok(mut st) = shared.state.lock() {
            st.manager = Some(manager);
        }
    }
    refresh(weak);
    Ok(())
}

fn subscribe(session: &Session, weak: &Weak<Shared>) -> [i64; 3] {
    let mk = || {
        let w = weak.clone();
        move || refresh(&w)
    };
    let a = mk();
    let b = mk();
    let c = mk();
    [
        session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            a();
            Ok(())
        })),
        session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            b();
            Ok(())
        })),
        session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            c();
            Ok(())
        })),
    ]
    .map(|r| r.unwrap_or(0))
}

fn unsubscribe(t: &Tracked) {
    let [a, b, c] = t.tokens;
    let _ = t.session.RemoveMediaPropertiesChanged(a);
    let _ = t.session.RemovePlaybackInfoChanged(b);
    let _ = t.session.RemoveTimelinePropertiesChanged(c);
}

pub(super) fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false)
}

fn look_again(weak: &Weak<Shared>) {
    const LATER_MS: [u64; 2] = [500, 2_500];
    if weak.upgrade().is_none_or(|s| s.again.swap(true, Ordering::Relaxed)) {
        return;
    }
    let w = weak.clone();
    let spawned = std::thread::Builder::new().name("music-again".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        for ms in LATER_MS {
            std::thread::sleep(Duration::from_millis(ms));
            if let Some(s) = w.upgrade() {
                s.again.store(false, Ordering::Relaxed);
            }
            refresh(&w);
        }
    });
    if let Err(e) = spawned {
        log::debug(&format!("music again: {e}"));
        if let Some(s) = weak.upgrade() {
            s.again.store(false, Ordering::Relaxed);
        }
    }
}

fn answer<T: RuntimeType + 'static>(op: IAsyncOperation<T>) -> Option<T> {
    const MOST_MS: u64 = 1_500;
    let until = now_ms() + MOST_MS;
    while op.Status().ok()? == AsyncStatus::Started {
        if now_ms() >= until {
            let _ = op.Cancel();
            log::debug("media: no answer");
            return None;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    op.GetResults().ok()
}

fn refresh(weak: &Weak<Shared>) {
    let Some(shared) = weak.upgrade() else { return };
    let Ok(mut st) = shared.state.lock() else { return };
    let Some(manager) = st.manager.clone() else { return };
    let now = now_ms();

    let list: Vec<Session> = manager.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
    let mut kept = Vec::with_capacity(list.len());
    let mut old = std::mem::take(&mut st.sessions);
    old.append(&mut st.over);
    for s in list {
        let mut t = match old.iter().position(|t| t.session == s) {
            Some(i) => old.swap_remove(i),
            None => Tracked {
                id: s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default(),
                tokens: subscribe(&s, weak),
                session: s,
                playing: false,
                last_active_ms: now,
                songs: NewSong::default(),
                player: None,
                looks: 0,
            },
        };
        t.meet(weak);
        if t.over() { st.over.push(t) } else { kept.push(t) }
    }
    for gone in &old {
        unsubscribe(gone);
    }
    for t in &mut kept {
        let playing = is_playing(&t.session);
        if playing && !t.playing {
            t.last_active_ms = now;
        }
        t.playing = playing;
    }
    st.sessions = kept;
    if let Ok(mut seen) = SEEN.lock() {
        for t in &st.sessions {
            if !t.id.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(&t.id)) {
                seen.push(t.id.clone());
            }
        }
    }

    let current = manager.GetCurrentSession().ok().and_then(|s| st.sessions.iter().position(|t| t.session == s));
    let current_id = current.map(|i| st.sessions[i].id.clone());
    let states: Vec<SessionState> = st
        .sessions
        .iter()
        .map(|t| SessionState { id: t.id.clone(), playing: t.playing, last_active_ms: t.last_active_ms })
        .collect();
    let player = PLAYER.lock().map(|p| p.clone()).unwrap_or_default();
    let hand = st.hand.as_ref().and_then(|(s, since)| held(&states, st.sessions.iter().position(|t| t.session == *s), *since));
    if hand.is_none() {
        st.hand = None;
    }
    let pick = hand.or_else(|| prefer(&states, &player)).or_else(|| {
        pick_session(&states, current_id.as_deref()).map(|i| if !states[i].playing && current.is_some() { current.unwrap_or(i) } else { i })
    });

    let built = pick.and_then(|i| snapshot(&mut st, i));
    if let Ok(mut shown) = shared.shown.lock() {
        *shown = match (&built, pick) {
            (Some((s, start_ticks)), Some(i)) => Shown {
                session: Some(st.sessions[i].session.clone()),
                start_ticks: *start_ticks,
                duration_ms: s.duration_ms,
            },
            _ => Shown::default(),
        };
    }
    let snap = built.map(|(s, _)| s);
    let retry = snap.is_some() && wants_art_retry(&mut st);
    let changed = st.last_sent.as_ref() != Some(&snap);
    if changed {
        st.last_sent = Some(snap.clone());
    }
    drop(st);
    if changed {
        shared.tx.send(AppEvent::Media(snap));
    }
    if retry {
        let w = weak.clone();
        let spawned = std::thread::Builder::new().name("music-art".into()).spawn(move || {
            std::thread::sleep(Duration::from_millis(ART_RETRY_MS));
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if let Some(shared) = w.upgrade()
                && let Ok(mut st) = shared.state.lock()
            {
                st.art_pending = false;
            }
            refresh(&w);
        });
        if let Err(e) = spawned {
            log::debug(&format!("art retry thread failed: {e}"));
            if let Ok(mut st) = shared.state.lock() {
                st.art_pending = false;
            }
        }
    }
}

fn wants_art_retry(st: &mut State) -> bool {
    let due = !st.art_pending && art_retry_due(st.art_tries);
    if due {
        st.art_tries += 1;
        st.art_pending = true;
    }
    due
}

const APPLE_MUSIC_ID: &str = "applemusic";
const APPLE_SEPARATORS: [&str; 2] = [" \u{2014} ", " \u{2013} "];

fn artist_and_album(app_id: &str, artist: &str, album: &str) -> (String, String) {
    let whole = (artist.to_string(), album.to_string());
    if !album.is_empty() || !app_id.to_ascii_lowercase().contains(APPLE_MUSIC_ID) {
        return whole;
    }
    APPLE_SEPARATORS
        .iter()
        .find_map(|sep| artist.split_once(sep))
        .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
        .filter(|(a, _)| !a.is_empty())
        .unwrap_or(whole)
}

fn parse_timeline(start: i64, end: i64, min_seek: i64, max_seek: i64, pos: i64) -> (u64, u64, i64) {
    let (origin, finish) = if end > start {
        (start, end)
    } else if max_seek > min_seek {
        (min_seek, max_seek)
    } else if max_seek > 0 {
        (0, max_seek)
    } else {
        (start, end)
    };
    let pos_ms = ((pos - origin).max(0) / TICKS_PER_MS) as u64;
    let dur_ms = ((finish - origin).max(0) / TICKS_PER_MS) as u64;
    (pos_ms, dur_ms, origin)
}

fn snapshot(st: &mut State, i: usize) -> Option<(MediaSnapshot, i64)> {
    let t = &st.sessions[i];
    let props = answer(t.session.TryGetMediaPropertiesAsync().ok()?)?;
    let title = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
    let artist = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
    let album = props.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default();
    let (artist, album) = artist_and_album(&t.id, &artist, &album);
    let info = t.session.GetPlaybackInfo().ok();
    let raw_rate = info.as_ref().and_then(|p| p.PlaybackRate().ok()).and_then(|r| r.Value().ok()).unwrap_or(1.0);
    let rate = if raw_rate.is_finite() && raw_rate > 0.0 { raw_rate } else { 1.0 };
    let no_seek = declines_seek(&t.session) && !apple::is(&t.id);
    let (position_ms, duration_ms, start_ticks, updated_at_ms) = match t.session.GetTimelineProperties() {
        Ok(tl) => {
            let start = tl.StartTime().map(|d| d.duration).unwrap_or(0);
            let end = tl.EndTime().map(|d| d.duration).unwrap_or(0);
            let min_seek = tl.MinSeekTime().map(|d| d.duration).unwrap_or(0);
            let max_seek = tl.MaxSeekTime().map(|d| d.duration).unwrap_or(0);
            let pos = tl.Position().map(|d| d.duration).unwrap_or(0);
            let upd = tl.LastUpdatedTime().map(|d| d.universal_time).unwrap_or(0);
            let (pos_ms, dur_ms, origin) = parse_timeline(start, end, min_seek, max_seek, pos);
            (pos_ms, dur_ms, origin, datetime_to_tick_ms(upd))
        }
        Err(_) => (0, 0, 0, now_ms()),
    };
    let playing = t.playing;
    let app_id = t.id.clone();

    let key = (title.clone(), artist.clone());
    if st.art_key.as_ref() != Some(&key) {
        st.art_before = st.art.take().or(st.art_before.take());
        st.art_key = Some(key);
        st.art_tries = 0;
    }
    if st.art_tries <= ART_RETRIES {
        let settled = st.art_tries == ART_RETRIES && !st.art_pending;
        let read = read_thumbnail(&props).map(Arc::new);
        st.art = choose_art(read, st.art.take(), st.art_before.as_ref(), settled);
        if settled {
            st.art_tries += 1;
        }
    }
    let told = MediaSnapshot {
        app_id,
        title,
        artist,
        album,
        playing,
        position_ms,
        duration_ms,
        updated_at_ms,
        rate,
        art: st.art.clone(),
        no_seek,
        player: i,
        players: st.sessions.len(),
    };
    Some((st.sessions[i].songs.settle(told, now_ms()), start_ticks))
}

fn read_thumbnail(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    let stream = answer(props.Thumbnail().ok()?.OpenReadAsync().ok()?)?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ART_BYTES as u64 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = answer(reader.LoadAsync(size as u32).ok()?.cast::<IAsyncOperation<u32>>().ok()?)?;
    let mut buf = vec![0u8; n as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPLE: &str = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";

    #[test]
    fn timeline_falls_back_to_seek_bounds_when_end_time_is_zero() {
        assert_eq!(parse_timeline(0, 0, 0, 180_000 * TICKS_PER_MS, 45_000 * TICKS_PER_MS), (45_000, 180_000, 0));
        assert_eq!(parse_timeline(10 * TICKS_PER_MS, 100 * TICKS_PER_MS, 0, 0, 40 * TICKS_PER_MS), (30, 90, 10 * TICKS_PER_MS));
        assert_eq!(parse_timeline(0, 0, 0, 0, 0), (0, 0, 0));
    }

    #[test]
    fn apple_music_artist_and_album_are_told_apart() {
        let got = artist_and_album(APPLE, "Queen \u{2014} A Night at the Opera", "");
        assert_eq!(got, ("Queen".to_string(), "A Night at the Opera".to_string()));
        let got = artist_and_album(APPLE, "Queen \u{2013} Jazz", "");
        assert_eq!(got, ("Queen".to_string(), "Jazz".to_string()));
    }

    #[test]
    fn other_artists_and_apps_are_left_as_they_are() {
        let keep = |id: &str, a: &str, b: &str| artist_and_album(id, a, b) == (a.to_string(), b.to_string());
        assert!(keep(APPLE, "AC-DC", ""));
        assert!(keep(APPLE, "Queen \u{2014} Live", "Live Killers"));
        assert!(keep("Spotify.exe", "Queen \u{2014} Jazz", ""));
    }
}
