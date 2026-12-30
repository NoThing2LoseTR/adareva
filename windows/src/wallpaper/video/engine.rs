use std::sync::Arc;
use std::sync::Once;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;
use windows::Foundation::{Size, TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlayer, MediaPlayerFailedEventArgs, MediaPlayerSurface};
use windows::Storage::StorageFile;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionStretch, Compositor, SpriteVisual};
use windows::Win32::Foundation::{E_FAIL, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification, UnregisterPowerSettingNotification};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, MSG, PBT_APMPOWERSTATUSCHANGE, PBT_POWERSETTINGCHANGE, PostMessageW,
    RegisterClassExW, RegisterWindowMessageW, SPI_SETDESKWALLPAPER, SetTimer, TranslateMessage, WM_APP, WM_DISPLAYCHANGE, WM_POWERBROADCAST, WM_SETTINGCHANGE,
    WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{AgileReference, HSTRING, Interface, PCWSTR, Ref, Result, w};

use super::desktop::{self, Layer, Place, ShellWatch};
use super::eyes::{self, Proof, Seen};
use super::optimize::cover_size;
use super::{Film, News, Screen, State, Why, note};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{either, tr};
use crate::layout::RectI;
use crate::log;

const WM_CMD: u32 = WM_APP + 1;
const WM_OPENED: u32 = WM_APP + 2;
const WM_FAILED: u32 = WM_APP + 3;
pub const WM_LOST: u32 = WM_APP + 4;
const WM_SESSION: u32 = WM_APP + 5;
const WM_SCREENS_POWER: u32 = WM_APP + 6;
const WM_LATER: u32 = WM_APP + 7;
pub const WM_SHELL: u32 = WM_APP + 8;

const LATER_DISPLAYS: usize = 1;
const LATER_EXPLORER: usize = 2;
const LATER_PICTURE: usize = 3;
const LATER_POWER: usize = 4;

const TIMER_LOOK: usize = 1;
const TIMER_REBUILD: usize = 2;
const TIMER_SHOW: usize = 3;
const TIMER_WATCH: usize = 4;
const TIMER_SHELL: usize = 5;
const TIMER_SURE: usize = 6;

const LOOK_MS: u32 = 150;
const SHOW_MS: u32 = 250;
const SHOW_OVER_MS: u32 = 600;
const REBUILD_DISPLAYS_MS: u32 = 1500;
const REBUILD_EXPLORER_MS: u32 = 2500;
const REBUILD_LOST_MS: u32 = 1000;
const RETRY_MS: u32 = 3000;
const TRIES: u32 = 10;
const RETRY_SLOW_MS: u32 = 30_000;
const OPEN_NOW: Duration = Duration::from_millis(800);
const SURE_MS: u32 = 4000;
const WATCH_MS: u32 = 2000;
const SHELL_MS: u32 = 20;
const MENDS: usize = 30;
const STILL: u32 = 5;
const SOON: Duration = Duration::from_secs(10);
const WRONG: u32 = 3;
const AGAIN_MS: [u32; 5] = [2000, 5000, 15_000, 60_000, 300_000];
const AGAIN_NEVER_PLAYED: usize = 3;
const MAKING: Duration = Duration::from_secs(5);
const WELL: Duration = Duration::from_secs(120);

const WTS_SESSION_LOCK: u32 = 7;
const WTS_SESSION_UNLOCK: u32 = 8;

const CLASS: PCWSTR = w!("AdarevaVideoEngine");

#[derive(Debug)]
pub enum Command {
    Show { films: Vec<Film>, into_worker: bool, anew: bool, asked: bool },
    Look,
    Quit,
}

pub struct Handle {
    tx: Sender<Command>,
    hwnd: Arc<AtomicIsize>,
    done: Receiver<()>,
}

impl Handle {
    pub fn spawn(events: EventSender) -> Option<Handle> {
        let (tx, rx) = channel();
        let (said_done, done) = channel();
        let hwnd = Arc::new(AtomicIsize::new(0));
        let theirs = hwnd.clone();
        let spawned = std::thread::Builder::new().name("video".into()).spawn(move || {
            if let Err(e) = run(&rx, &theirs, &events) {
                log::debug(&format!("video: {e}"));
                events.send(AppEvent::Video(News::Trouble(tr("Video wallpapers can't be shown on this PC").into())));
            }
            theirs.store(0, Ordering::Release);
            let _ = said_done.send(());
        });
        match spawned {
            Ok(_) => Some(Handle { tx, hwnd, done }),
            Err(e) => {
                log::debug(&format!("video thread failed: {e}"));
                None
            }
        }
    }

    pub fn send(&self, c: Command) {
        if self.tx.send(c).is_err() {
            return;
        }
        let h = self.hwnd.load(Ordering::Acquire);
        if h != 0 {
            post(h, WM_CMD, 0);
        }
    }

    pub fn ended(&self) -> bool {
        !matches!(self.done.try_recv(), Err(TryRecvError::Empty))
    }

    pub fn stop(self, wait: Duration) {
        self.send(Command::Quit);
        if !wait.is_zero() {
            let _ = self.done.recv_timeout(wait);
        }
    }
}

fn post(hwnd: isize, msg: u32, wp: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(wp), LPARAM(0));
    }
}

struct Shown {
    id: u64,
    film: Film,
    screen: String,
    rect: RectI,
    hwnd: HWND,
    player: MediaPlayer,
    surface: MediaPlayerSurface,
    _visual: SpriteVisual,
    _target: DesktopWindowTarget,
    opened: bool,
    seen: bool,
    playing: bool,
    failed: bool,
    at: i64,
    still: u32,
    proof: Proof,
}

impl Shown {
    fn state(&self, why: Why) -> State {
        match (self.failed, self.opened, self.playing) {
            (true, _, _) => State::Failed,
            (_, false, _) => State::Starting,
            (_, _, true) => State::Playing,
            _ => State::Paused(why),
        }
    }

    fn at(&self) -> Option<TimeSpan> {
        self.player.PlaybackSession().and_then(|p| p.Position()).ok()
    }

    fn end(self) {
        let _ = self.player.Pause();
        let _ = self.surface.Close();
        let _ = self.player.Close();
        desktop::destroy(self.hwnd);
    }
}

enum Flow {
    Done,
    Pass,
    Quit,
}

struct Engine {
    compositor: Compositor,
    control: HWND,
    events: EventSender,
    films: Vec<Film>,
    screens: Vec<Screen>,
    shown: Vec<Shown>,
    broken: Vec<String>,
    layer: Option<Layer>,
    locked: bool,
    screens_off: bool,
    fails: Receiver<(u64, String)>,
    fails_tx: Sender<(u64, String)>,
    next_id: u64,
    told: Option<Vec<(String, State)>>,
    tries: u32,
    into_worker: bool,
    shell: Option<ShellWatch>,
    settling: Option<Vec<Screen>>,
    mends: Vec<Instant>,
    built: Instant,
    wrong: u32,
    making: Option<Instant>,
    quiet: bool,
    why: Why,
    saver: bool,
    full: bool,
    rests: bool,
    asked: bool,
    looks: u32,
    falls: usize,
    fell: Option<Instant>,
    played: Vec<String>,
}

fn run(rx: &Receiver<Command>, hwnd_out: &AtomicIsize, events: &EventSender) -> Result<()> {
    let _queue: DispatcherQueueController = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })?
    };
    let compositor = Compositor::new()?;
    let control = control_window()?;
    desktop::tell_to(control);
    hwnd_out.store(control.0 as isize, Ordering::Release);
    let power: Option<HPOWERNOTIFY> = unsafe {
        let _ = WTSRegisterSessionNotification(control, NOTIFY_FOR_THIS_SESSION);
        RegisterPowerSettingNotification(HANDLE(control.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE).ok()
    };
    let (fails_tx, fails) = channel();
    let mut e = Engine {
        compositor,
        control,
        events: events.clone(),
        films: Vec::new(),
        screens: Vec::new(),
        shown: Vec::new(),
        broken: Vec::new(),
        layer: None,
        locked: false,
        screens_off: false,
        fails,
        fails_tx,
        next_id: 1,
        told: None,
        tries: 0,
        into_worker: false,
        shell: None,
        settling: None,
        mends: Vec::new(),
        built: Instant::now(),
        wrong: 0,
        making: None,
        quiet: false,
        why: Why::default(),
        saver: false,
        full: false,
        rests: false,
        asked: false,
        looks: 0,
        falls: 0,
        fell: None,
        played: Vec::new(),
    };
    let mut quit = e.commands(rx);
    let mut msg = MSG::default();
    while !quit {
        let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if got.0 <= 0 {
            break;
        }
        if msg.hwnd == control {
            match e.on_message(&msg, rx) {
                Flow::Quit => quit = true,
                Flow::Done => {}
                Flow::Pass => unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                },
            }
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    e.clear();
    unsafe {
        let _ = WTSUnRegisterSessionNotification(control);
        if let Some(p) = power {
            let _ = UnregisterPowerSettingNotification(p);
        }
        let _ = DestroyWindow(control);
    }
    desktop::forget(control);
    Ok(())
}

impl Engine {
    fn commands(&mut self, rx: &Receiver<Command>) -> bool {
        let (mut show, mut all, mut look) = (None, false, false);
        loop {
            match rx.try_recv() {
                Ok(Command::Show { films, into_worker, anew, asked }) => {
                    show = Some((films, into_worker));
                    all |= anew;
                    self.asked |= asked;
                }
                Ok(Command::Look) => look = true,
                Ok(Command::Quit) | Err(TryRecvError::Disconnected) => return true,
                Err(TryRecvError::Empty) => break,
            }
        }
        if let Some((films, into_worker)) = show {
            let same_place = into_worker == self.into_worker;
            self.films = films;
            self.into_worker = into_worker;
            self.tries = 0;
            self.falls = 0;
            self.wrong = 0;
            if !(same_place && self.change(all)) {
                self.rebuild();
            }
            self.timer(TIMER_WATCH, WATCH_MS);
        } else if look {
            self.timer(TIMER_LOOK, LOOK_MS);
        }
        false
    }

    fn on_message(&mut self, msg: &MSG, rx: &Receiver<Command>) -> Flow {
        match msg.message {
            WM_CMD => {
                if self.commands(rx) {
                    return Flow::Quit;
                }
            }
            WM_OPENED => self.opened(msg.wParam.0 as u64),
            WM_FAILED => self.failed(),
            WM_LOST => {
                note(either("Windows video penceresini kapattı", "Windows closed the video's window"));
                self.timer(TIMER_REBUILD, REBUILD_LOST_MS);
            }
            WM_SESSION => {
                match msg.wParam.0 as u32 {
                    WTS_SESSION_LOCK => self.locked = true,
                    WTS_SESSION_UNLOCK => self.locked = false,
                    _ => return Flow::Done,
                }
                note(if self.locked { either("bilgisayar kilitlendi", "the PC was locked") } else { either("kilit açıldı", "the PC was unlocked") });
                self.look_now();
                self.back();
            }
            WM_SCREENS_POWER => {
                let off = msg.wParam.0 == 0;
                let changed = off != self.screens_off;
                if changed {
                    note(if off { either("ekranlar kapandı", "the screens went off") } else { either("ekranlar açıldı", "the screens came on") });
                }
                self.screens_off = off;
                self.look_now();
                self.back();
                if changed && !off && !self.films.is_empty() {
                    self.wrong = 0;
                    self.timer(TIMER_REBUILD, REBUILD_DISPLAYS_MS);
                }
            }
            WM_SHELL => {
                if self.layer.is_some() && self.lately() < MENDS {
                    self.timer(TIMER_SHELL, SHELL_MS);
                }
            }
            WM_LATER => match msg.wParam.0 {
                LATER_DISPLAYS => {
                    note(either("ekran düzeni değişti", "the screens' layout changed"));
                    self.timer(TIMER_REBUILD, REBUILD_DISPLAYS_MS);
                }
                LATER_EXPLORER => {
                    note(either("Windows Gezgini yeniden başladı", "Windows Explorer restarted"));
                    self.timer(TIMER_REBUILD, REBUILD_EXPLORER_MS);
                }
                LATER_PICTURE => {
                    self.keep_order();
                    self.prove_again();
                }
                LATER_POWER => self.look_now(),
                _ => {}
            },
            WM_TIMER => {
                let id = msg.wParam.0;
                unsafe {
                    let _ = KillTimer(Some(self.control), id);
                }
                match id {
                    TIMER_LOOK => self.look_now(),
                    TIMER_REBUILD => self.rebuild(),
                    TIMER_SHOW => self.show_opened(),
                    TIMER_WATCH => self.watch(),
                    TIMER_SHELL => self.mend(),
                    TIMER_SURE => {
                        if !self.shown.is_empty() && !self.change(true) {
                            self.rebuild();
                        }
                    }
                    _ => {}
                }
            }
            _ => return Flow::Pass,
        }
        Flow::Done
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe {
            SetTimer(Some(self.control), id, ms, None);
        }
    }

    fn clear(&mut self) {
        self.shell = None;
        self.shown.drain(..).for_each(Shown::end);
        self.broken.clear();
        if let Some(l) = self.layer.take() {
            desktop::refresh(l);
        }
    }

    fn wanted(&self) -> Vec<Film> {
        self.films.iter().filter(|f| self.screens.iter().any(|s| s.id == f.screen)).cloned().collect()
    }

    fn change(&mut self, all: bool) -> bool {
        let Some(layer) = self.layer else { return false };
        let well = self.broken.is_empty() && self.making.is_none() && !self.shown.iter().any(|s| s.failed);
        if self.shown.is_empty() || !well || super::screens() != self.screens {
            return false;
        }
        let ours: Vec<(HWND, RectI)> = self.shown.iter().map(|s| (s.hwnd, s.rect)).collect();
        let Place::Right(layer) = desktop::look(layer, &ours) else { return false };
        if all && desktop::find(self.into_worker) != Some(layer) {
            return false;
        }
        self.layer = Some(layer);
        let wanted = self.wanted();
        let up: Vec<(Film, bool)> = self.shown.iter().map(|s| (s.film.clone(), s.seen)).collect();
        let mut opened = Vec::new();
        for f in coming(&up, &wanted, all) {
            let Some(file) = open_within(&f.file, OPEN_NOW) else { return false };
            opened.push((f, file));
        }
        let mut gone = false;
        for (mut s, stays) in std::mem::take(&mut self.shown).into_iter().zip(staying(&up, &wanted, all)) {
            if !stays {
                s.end();
                gone = true;
                continue;
            }
            if let Some(f) = wanted.iter().find(|f| f.same(&s.film)) {
                s.film = f.clone();
            }
            self.shown.push(s);
        }
        if gone {
            desktop::refresh(layer);
        }
        for (film, file) in opened {
            let Some(screen) = self.screens.iter().find(|s| s.id == film.screen).cloned() else { continue };
            match self.show(&film, Some(file), &screen, layer) {
                Ok(s) => self.shown.push(s),
                Err(e) => {
                    log::debug(&format!("video: a film couldn't take over: {e}"));
                    return false;
                }
            }
        }
        self.look_now();
        true
    }

    fn end_followed(&mut self) {
        let mut i = 0;
        while i < self.shown.len() {
            let s = &self.shown[i];
            if self.shown[i + 1..].iter().any(|n| n.screen == s.screen && n.seen && !n.failed) {
                self.shown.remove(i).end();
            } else {
                i += 1;
            }
        }
    }

    fn rebuild(&mut self) {
        self.clear();
        self.settling = None;
        self.making = None;
        self.built = Instant::now();
        self.screens = super::screens();
        let wanted = self.wanted();
        if wanted.is_empty() {
            self.report();
            return;
        }
        let new = !desktop::is_there();
        let Some(layer) = desktop::find(self.into_worker) else {
            self.tries += 1;
            if self.tries == TRIES {
                note(either("masaüstünün arkasında yer bulunamadı", "no place was found behind the desktop"));
                self.events.send(AppEvent::Video(News::Trouble(tr("Video wallpapers can't be shown on this desktop").into())));
            }
            self.timer(TIMER_REBUILD, if self.tries < TRIES { RETRY_MS } else { RETRY_SLOW_MS });
            self.report();
            return;
        };
        if self.tries > 0 {
            self.events.send(AppEvent::Video(News::Trouble(String::new())));
        }
        self.tries = 0;
        self.layer = Some(layer);
        let opened: Vec<(Film, Option<StorageFile>)> = wanted.into_iter().map(|f| {
            let file = open_file(&f.file);
            (f, file)
        }).collect();
        for (film, file) in opened {
            let Some(screen) = self.screens.iter().find(|s| s.id == film.screen).cloned() else { continue };
            match self.show(&film, file, &screen, layer) {
                Ok(s) => self.shown.push(s),
                Err(e) => {
                    log::debug(&format!("video: a film couldn't be set up: {e}"));
                    note(&format!("{}: {e}", either("video hazırlanamadı", "a video couldn't be set up")));
                    self.broken.push(screen.id.clone());
                }
            }
        }
        if !self.broken.is_empty() {
            let played = self.films.iter().any(|f| self.broken.contains(&f.screen) && self.played.contains(&f.file));
            self.again(played);
        }
        self.shell = desktop::watch_shell(layer);
        self.look_now();
        if new {
            note(either("Windows videoların katmanını yeni açtı", "Windows has only just made the layer for the videos"));
            self.timer(TIMER_SURE, SURE_MS);
        }
    }

    fn back(&mut self) {
        if self.films.is_empty() || self.locked || self.screens_off {
            return;
        }
        self.falls = 0;
        if self.shown.iter().any(|s| s.failed) || !self.broken.is_empty() {
            self.timer(TIMER_REBUILD, REBUILD_DISPLAYS_MS);
        }
        self.prove_again();
        self.timer(TIMER_WATCH, 300);
    }

    fn watch(&mut self) {
        if self.films.is_empty() || self.locked || self.screens_off {
            return;
        }
        self.timer(TIMER_WATCH, WATCH_MS);
        self.looks = self.looks.wrapping_add(1);
        if self.looks % 3 == 0 {
            self.look_now();
        }
        if self.quiet {
            return;
        }
        let now = super::screens();
        if now == self.screens {
            self.settling = None;
        } else if self.settling.as_ref() == Some(&now) {
            note(either("ekranlar değişmiş", "the screens are others now"));
            self.events.send(AppEvent::Video(News::Screens));
            self.rebuild();
            return;
        } else {
            self.settling = Some(now);
            return;
        }
        self.mend();
        self.look_for_still_ones();
        self.prove();
        if self.fell.is_some_and(|t| t.elapsed() > WELL) {
            self.falls = 0;
            self.fell = None;
        }
    }

    fn lately(&mut self) -> usize {
        self.mends.retain(|t| t.elapsed() < Duration::from_secs(60));
        self.mends.len()
    }

    fn mend(&mut self) {
        let Some(layer) = self.layer else { return };
        if self.shown.is_empty() {
            return;
        }
        let ours: Vec<(HWND, RectI)> = self.shown.iter().map(|s| (s.hwnd, s.rect)).collect();
        let mut place = desktop::look(layer, &ours);
        if place == Place::Making {
            if self.making.get_or_insert_with(Instant::now).elapsed() < MAKING {
                return;
            }
            place = Place::Gone;
        } else {
            self.making = None;
        }
        match place {
            Place::Making => {}
            Place::Right(now) => self.layer = Some(now),
            Place::Covered(now) => {
                note(either("Windows'un resmi videonun önüne geçmiş, video öne alındı", "Windows' picture was in front of the video, which was put before it"));
                self.layer = Some(now);
                self.keep_order();
                self.prove_again();
                self.lately();
                self.mends.push(Instant::now());
            }
            Place::Gone => {
                let since = self.built.elapsed();
                if let Some(wrong) = believed(self.wrong, since) {
                    note(if layer.is_hidden() {
                        either("Windows videoların katmanını gizlemiş, videolar yeniden kuruluyor", "Windows has hidden the layer for the videos, they are set up anew")
                    } else {
                        either("masaüstünün katmanı değişmiş, videolar yeniden kuruluyor", "the desktop's layer is another one, the videos are set up anew")
                    });
                    self.wrong = wrong;
                    self.layer = None;
                    self.timer(TIMER_REBUILD, SHOW_MS);
                    return;
                }
            }
        }
        let layer = self.layer.unwrap_or(layer);
        for s in &self.shown {
            if !desktop::lies_over(s.hwnd, s.rect) {
                note(either("video yerinden kaymış, düzeltildi", "a video was out of its place, put right"));
                desktop::move_to(s.hwnd, layer, s.rect);
            }
            if s.seen && !s.failed && !desktop::is_shown(s.hwnd) {
                note(either("video gizlenmiş, yeniden gösterildi", "a video was hidden, shown again"));
                desktop::show(s.hwnd);
            }
        }
    }

    fn look_for_still_ones(&mut self) {
        let mut fell = false;
        for s in self.shown.iter_mut().filter(|s| s.playing && s.opened && !s.failed) {
            let Ok(at) = s.player.PlaybackSession().and_then(|p| p.Position()) else { continue };
            s.still = if at.duration == s.at { s.still + 1 } else { 0 };
            s.at = at.duration;
            if s.still >= STILL {
                s.still = 0;
                fell = true;
            }
        }
        if fell {
            note(either("video durmuş, yeniden başlatılıyor", "a video stood still, started again"));
            self.again(true);
        }
    }

    fn prove(&mut self) {
        for i in 0..self.shown.len() {
            let s = &self.shown[i];
            let hidden = self.shown[i + 1..].iter().any(|n| n.screen == s.screen && n.seen);
            if !s.playing || !s.seen || s.failed || hidden || !s.proof.is_wanted() {
                continue;
            }
            let Some(now) = eyes::look(s.rect) else { continue };
            let s = &mut self.shown[i];
            let moves = match s.proof.add(now) {
                Seen::Nothing => continue,
                Seen::Moves => true,
                Seen::Stuck => false,
            };
            note(if moves { either("video ekranda oynuyor", "the video moves on the screen") } else { either("video ekranda donuk duruyor", "the video stands still on the screen") });
            self.events.send(AppEvent::Video(News::OnScreen { screen: s.screen.clone(), moves }));
        }
    }

    fn prove_again(&mut self) {
        for s in &mut self.shown {
            s.proof = Proof::new(!s.film.calm);
        }
    }

    fn again(&mut self, played: bool) {
        self.falls += 1;
        self.fell = Some(Instant::now());
        if let Some(ms) = again_after(self.falls, played) {
            self.timer(TIMER_REBUILD, ms);
        }
    }

    fn show(&mut self, film: &Film, file: Option<StorageFile>, screen: &Screen, layer: Layer) -> Result<Shown> {
        let Some(file) = file else {
            return Err(windows::core::Error::new(E_FAIL, "the film's file can't be opened"));
        };
        let hwnd = desktop::host(layer, screen.rect)?;
        let made = self.fill(hwnd, film, screen, &file);
        if made.is_err() {
            desktop::destroy(hwnd);
        }
        made
    }

    fn fill(&mut self, hwnd: HWND, film: &Film, screen: &Screen, file: &StorageFile) -> Result<Shown> {
        let interop: ICompositorDesktopInterop = self.compositor.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let player = MediaPlayer::new()?;
        player.SetAutoPlay(false)?;
        player.SetIsMuted(true)?;
        player.SetIsLoopingEnabled(true)?;
        if let Ok(m) = player.CommandManager() {
            let _ = m.SetIsEnabled(false);
        }
        let (w, h) = surface_size(film, screen);
        player.SetSurfaceSize(Size { Width: w as f32, Height: h as f32 })?;
        let surface = player.GetSurface(&self.compositor)?;
        let brush = self.compositor.CreateSurfaceBrushWithSurface(&surface.CompositionSurface()?)?;
        brush.SetStretch(CompositionStretch::UniformToFill)?;
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        visual.SetBrush(&brush)?;
        target.SetRoot(&visual)?;
        let id = self.next_id;
        self.next_id += 1;
        let control = self.control.0 as isize;
        player.MediaOpened(&TypedEventHandler::new(move |_, _| {
            post(control, WM_OPENED, id as usize);
            Ok(())
        }))?;
        let fails = self.fails_tx.clone();
        player.MediaFailed(&TypedEventHandler::new(move |_, args: Ref<MediaPlayerFailedEventArgs>| {
            let why = args.as_ref().and_then(|a| a.ErrorMessage().ok()).map(|m| m.to_string_lossy()).unwrap_or_default();
            let _ = fails.send((id, why));
            post(control, WM_FAILED, 0);
            Ok(())
        }))?;
        player.SetSource(&MediaSource::CreateFromStorageFile(file)?)?;
        Ok(Shown {
            id,
            film: film.clone(),
            screen: screen.id.clone(),
            rect: screen.rect,
            hwnd,
            player,
            surface,
            _visual: visual,
            _target: target,
            opened: false,
            seen: false,
            playing: false,
            failed: false,
            at: -1,
            still: 0,
            proof: Proof::new(!film.calm),
        })
    }

    fn opened(&mut self, id: u64) {
        if let Some(i) = self.shown.iter().position(|s| s.id == id) {
            let (before, s) = self.shown.split_at_mut(i);
            let s = &mut s[0];
            s.opened = true;
            let was = before.iter().rev().find(|b| b.screen == s.screen && b.film.source == s.film.source && b.seen && !b.failed);
            let over = was.is_some();
            if let Some(at) = was.and_then(Shown::at)
                && let Err(e) = s.player.PlaybackSession().and_then(|p| p.SetPosition(at))
            {
                log::debug(&format!("video: a film begins from the start: {e}"));
            }
            if !self.played.contains(&s.film.file) {
                self.played.push(s.film.file.clone());
            }
            self.timer(TIMER_SHOW, if over { SHOW_OVER_MS } else { SHOW_MS });
        }
        self.report();
    }

    fn failed(&mut self) {
        let mut fell = None;
        while let Ok((id, why)) = self.fails.try_recv() {
            log::debug(&format!("video: Windows couldn't play a film: {why}"));
            if let Some(s) = self.shown.iter_mut().find(|s| s.id == id) {
                note(&format!("{}: {why}", either("Windows videoyu oynatamadı", "Windows couldn't play the video")));
                s.failed = true;
                s.playing = false;
                desktop::hide(s.hwnd);
                if !s.film.raw {
                    fell = Some(fell.unwrap_or(false) || s.opened);
                }
            }
        }
        if let Some(played) = fell {
            self.again(played);
        }
        self.report();
    }

    fn show_opened(&mut self) {
        let mut came = 0;
        for s in self.shown.iter_mut().filter(|s| s.opened && !s.seen && !s.failed) {
            desktop::show(s.hwnd);
            s.seen = true;
            came += 1;
        }
        self.keep_order();
        if came == 0 {
            self.end_followed();
        } else {
            self.timer(TIMER_SHOW, SHOW_MS);
            note(&format!("{}: {came}", either("ekrana gelen video", "videos on the screen now")));
        }
        self.report();
    }

    fn keep_order(&self) {
        if let Some(l) = self.layer {
            let ours: Vec<HWND> = self.shown.iter().map(|s| s.hwnd).collect();
            desktop::keep_order(l, &ours);
        }
    }

    fn look_now(&mut self) {
        let saver = !self.films.is_empty() && super::saver::running();
        if saver != self.saver {
            note(if saver { either("ekran koruyucu başladı", "the screen saver came on") } else { either("ekran koruyucu bitti", "the screen saver ended") });
            self.saver = saver;
        }
        let rests = !self.films.is_empty() && resting(crate::power::videos_rest(), &mut self.asked);
        if rests != self.rests {
            note(if rests { either("bilgisayar pille ya da seçilen modda çalışıyor, videolar durdu", "the PC is on its battery or in a mode, the videos rest") } else { either("videolar sürüyor", "the videos go on") });
            self.rests = rests;
        }
        let full = if self.shown.is_empty() || saver { None } else { super::fullscreen_anywhere(&self.screens) };
        if full.is_some() != self.full {
            self.full = full.is_some();
            match &full {
                Some(class) => note(&format!("{} ({class})", either("önde tam ekran bir program var, videolar durdu", "a program is fullscreen in front, the videos rest"))),
                None if !saver => note(either("tam ekran program gitti, videolar sürüyor", "the fullscreen program is gone, the videos go on")),
                None => {}
            }
        }
        let quiet = self.locked || self.screens_off || rests || (!self.shown.is_empty() && (saver || self.full));
        if self.quiet && !quiet {
            self.timer(TIMER_WATCH, 300);
        }
        self.quiet = quiet;
        self.why = match () {
            _ if rests && crate::mode::videos_rest() => Why::Mode,
            _ if rests => Why::Battery,
            _ if self.full => Why::Fullscreen,
            _ if quiet => Why::Away,
            _ => Why::Covered,
        };
        let covered: Vec<bool> = self.shown.iter().map(|s| super::covered(s.rect)).collect();
        for (s, play) in self.shown.iter_mut().zip(super::plan(&covered, quiet)) {
            let play = play && !s.failed;
            if play == s.playing {
                continue;
            }
            let done = if play { s.player.Play() } else { s.player.Pause() };
            match done {
                Ok(()) => s.playing = play,
                Err(e) => log::debug(&format!("video: play/pause failed: {e}")),
            }
        }
        self.report();
    }

    fn report(&mut self) {
        let mut now: Vec<(String, State)> = Vec::new();
        for s in &self.shown {
            let state = s.state(self.why);
            match now.iter_mut().find(|(screen, _)| *screen == s.screen) {
                Some(_) if state == State::Starting => {}
                Some((_, was)) => *was = state,
                None => now.push((s.screen.clone(), state)),
            }
        }
        now.extend(self.broken.iter().map(|s| (s.clone(), State::Failed)));
        if self.told.as_ref() != Some(&now) {
            self.told = Some(now.clone());
            self.events.send(AppEvent::Video(News::States(now)));
        }
    }
}

fn resting(battery: bool, asked: &mut bool) -> bool {
    *asked &= battery;
    battery && !*asked
}

fn coming(up: &[(Film, bool)], wanted: &[Film], all: bool) -> Vec<Film> {
    wanted.iter().filter(|f| all || !up.iter().any(|(u, _)| u.same(f))).cloned().collect()
}

fn staying(up: &[(Film, bool)], wanted: &[Film], all: bool) -> Vec<bool> {
    let right = |f: &Film| wanted.iter().any(|w| w.same(f));
    let there = |screen: &str| up.iter().any(|(f, seen)| *seen && f.screen == screen && right(f));
    let stays = |(f, seen): &(Film, bool)| {
        let screen = wanted.iter().any(|w| w.screen == f.screen);
        screen && if right(f) { *seen || !all } else { *seen && (all || !there(&f.screen)) }
    };
    up.iter().map(stays).collect()
}

fn believed(wrong: u32, since: Duration) -> Option<u32> {
    if wrong < WRONG {
        return Some(if since < SOON { wrong + 1 } else { 0 });
    }
    let wait = Duration::from_secs((10 << (wrong - WRONG).min(9)).min(3600));
    (since >= wait).then_some(wrong + 1)
}

fn again_after(falls: usize, played: bool) -> Option<u32> {
    let last = AGAIN_MS.len() - 1;
    (falls > 0 && (played || falls <= AGAIN_NEVER_PLAYED)).then(|| AGAIN_MS[(falls - 1).min(last)])
}

fn surface_size(film: &Film, screen: &Screen) -> (u32, u32) {
    match (film.w, film.h) {
        (0, _) | (_, 0) => screen.size(),
        own if film.raw => cover_size(own, screen.size()),
        own => own,
    }
}

pub(super) fn open_file(path: &str) -> Option<StorageFile> {
    open_within(path, Duration::from_secs(10))
}

fn open_within(path: &str, wait: Duration) -> Option<StorageFile> {
    let (tx, rx) = channel();
    let path = path.to_string();
    let spawned = std::thread::Builder::new().name("video-open".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path)).and_then(|op| op.join());
        let _ = tx.send(file.and_then(|f| AgileReference::new(&f)));
    });
    if spawned.is_err() {
        return None;
    }
    match rx.recv_timeout(wait).map(|r| r.and_then(|a| a.resolve())) {
        Ok(Ok(f)) => Some(f),
        Ok(Err(e)) => {
            log::debug(&format!("video: the film's file: {e}"));
            None
        }
        Err(_) => None,
    }
}

fn taskbar_created() -> u32 {
    static MSG: AtomicU32 = AtomicU32::new(0);
    let m = MSG.load(Ordering::Relaxed);
    if m != 0 {
        return m;
    }
    let m = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    MSG.store(m, Ordering::Relaxed);
    m
}

fn control_window() -> Result<HWND> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else { return };
            let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(control_proc), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
            if RegisterClassExW(&wc) == 0 {
                log::debug("video: engine class not registered");
            }
        }
    });
    let _ = taskbar_created();
    unsafe {
        let module = GetModuleHandleW(None)?;
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("Adareva video"), WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), None)
    }
}

unsafe extern "system" fn control_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let me = hwnd.0 as isize;
    match msg {
        WM_WTSSESSION_CHANGE => {
            post(me, WM_SESSION, wp.0);
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 {
                let s = unsafe { &*(lp.0 as *const POWERBROADCAST_SETTING) };
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && s.DataLength >= 1 {
                    post(me, WM_SCREENS_POWER, usize::from(s.Data[0]));
                }
            }
            if wp.0 as u32 == PBT_APMPOWERSTATUSCHANGE {
                post(me, WM_LATER, LATER_POWER);
            }
            LRESULT(1)
        }
        WM_DISPLAYCHANGE => {
            post(me, WM_LATER, LATER_DISPLAYS);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETDESKWALLPAPER.0 => {
            post(me, WM_LATER, LATER_PICTURE);
            LRESULT(0)
        }
        m if m != 0 && m == taskbar_created() => {
            post(me, WM_LATER, LATER_EXPLORER);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_that_fell_comes_back_ever_later() {
        assert_eq!(again_after(1, true), Some(2000));
        assert_eq!(again_after(5, true), Some(300_000));
        assert_eq!(again_after(50, true), Some(300_000), "for ever, when it can play");
        assert_eq!(again_after(3, false), Some(15_000));
        assert_eq!(again_after(4, false), None, "Windows can't play it, it seems");
        assert_eq!(again_after(0, true), None);
    }

    #[test]
    fn a_film_that_was_asked_for_plays_on_the_battery_until_the_next_time() {
        let mut asked = false;
        assert!(resting(true, &mut asked), "Windows was started on the battery");
        asked = true;
        assert!(!resting(true, &mut asked) && !resting(true, &mut asked), "picked, or switched on");
        assert!(!resting(false, &mut asked), "at the charger");
        assert!(resting(true, &mut asked), "and without it again");
        asked = true;
        assert!(!resting(false, &mut asked) && resting(true, &mut asked));
    }

    #[test]
    fn a_film_as_it_was_picked_is_drawn_no_bigger_than_its_copy() {
        let screen = Screen { id: "a".into(), rect: RectI { left: 0, top: 0, right: 1920, bottom: 1080 }, primary: true };
        let film = |w, h, raw| Film { w, h, raw, ..Film::default() };
        assert_eq!(surface_size(&film(7680, 4320, true), &screen), (1920, 1080));
        assert_eq!(surface_size(&film(1080, 1920, true), &screen), (1080, 1920), "never bigger than it is");
        assert_eq!(surface_size(&film(2560, 1440, false), &screen), (2560, 1440));
        assert_eq!(surface_size(&film(0, 0, true), &screen), (1920, 1080));
    }

    #[test]
    fn a_film_makes_way_only_once_the_one_that_comes_for_it_is_seen() {
        let film = |screen: &str, file: &str| Film { screen: screen.into(), file: file.into(), ..Film::default() };
        let (a, b) = (film("main", r"C:\a.mp4"), film("side", r"C:\b.mp4"));
        let raw = Film { raw: true, ..film("main", r"D:\new.mov") };
        let copy = film("main", r"C:\new-1920x1080.mp4");
        let up = [(a.clone(), true), (b.clone(), true)];
        let wanted = [b.clone(), raw.clone()];
        assert_eq!(coming(&up, &wanted, false), [raw.clone()]);
        assert_eq!(staying(&up, &wanted, false), [true, true], "the old one until the new one is seen");
        let up = [(a.clone(), true), (b.clone(), true), (raw.clone(), false)];
        let wanted = [b.clone(), copy.clone()];
        assert_eq!(coming(&up, &wanted, false), [copy.clone()]);
        assert_eq!(staying(&up, &wanted, false), [true, true, false]);
        assert_eq!((coming(&up, &[a.clone(), b.clone()], false).len(), staying(&up, &[a.clone(), b.clone()], false)), (0, vec![true, true, false]));
        assert_eq!(staying(&[(a.clone(), true), (b.clone(), true)], &[a.clone()], false), [true, false]);
        let up = [(a.clone(), true), (b.clone(), false)];
        assert_eq!(coming(&up, &[a.clone(), b.clone()], true), [a.clone(), b.clone()]);
        assert_eq!(staying(&up, &[a.clone(), b.clone()], true), [true, false], "one not seen yet comes anew");
        assert!(coming(&up, &[a.clone(), b.clone()], false).is_empty());
        assert_eq!(staying(&up, &[a, b], false), [true, true]);
    }

    #[test]
    fn films_said_to_be_gone_again_and_again_are_set_up_ever_less_often() {
        let s = Duration::from_secs;
        assert_eq!(believed(0, s(500)), Some(0));
        assert_eq!(believed(2, s(500)), Some(0));
        assert_eq!(believed(0, s(1)), Some(1));
        assert_eq!(believed(2, s(1)), Some(3));
        assert_eq!(believed(3, s(9)), None);
        assert_eq!(believed(3, s(11)), Some(4));
        assert_eq!(believed(4, s(11)), None);
        assert_eq!(believed(4, s(21)), Some(5));
        assert_eq!(believed(40, s(3599)), None);
        assert_eq!(believed(40, s(3600)), Some(41));
    }
}
