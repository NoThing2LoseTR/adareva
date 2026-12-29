use crate::i18n::tr;
use std::collections::VecDeque;
use std::sync::Arc;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetTickCount64;

use super::ear::{Ear, Sound};
use super::line::{self, Look, Motion};
use super::lyrics::{LyricLine, TrackQuery, current_line, fetch};
use super::session::MusicService;
use super::timeline::{estimate_position, steady_position};
use super::{MediaSnapshot, MusicAction, empty, who};
use crate::config::{MusicLine, Rgba};
use crate::controls::audio::{AppVolume, Audio};
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Live, Panel, PanelId};
use crate::render::image::decode_art;
use crate::ui::brand::Brands;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

const ART: f32 = 88.0;
const ART_RADIUS: f32 = 12.0;
const ART_DECODE_PX: u32 = 192;
const GLYPH_PLAY: char = '\u{E768}';
const GLYPH_PAUSE: char = '\u{E769}';
const GLYPH_PREV: char = '\u{E892}';
const GLYPH_NEXT: char = '\u{E893}';
const GLYPH_MUSIC: char = '\u{E8D6}';

const FRAME_MS: u32 = 16;
const SPARE_MS: u32 = 33;
const CALM_MS: u32 = 250;
const PRESS_MS: u64 = 260;
const BUTTON_R: f32 = 22.0;

const LINE_GAP: f32 = 10.0;
const LINE_H: f32 = 44.0;
const LINE_LOW_H: f32 = 34.0;
const TIMES_GAP: f32 = 2.0;
const TIMES_H: f32 = 18.0;
const CONTROLS_W: f32 = 156.0;
const PREV_FROM_RIGHT: f32 = 128.0;
const PLAY_FROM_RIGHT: f32 = 74.0;
const NEXT_FROM_RIGHT: f32 = 22.0;
const PLAY_R: f32 = 23.0;
const PLAY_LIGHT_R: f32 = PLAY_R + 5.0;
const TEXT_GAP: f32 = 16.0;
const CHIP_H: f32 = 18.0;
const CHIP_PAD: f32 = 7.0;
const EQ_REST: f32 = 0.55;
const GLOW_ALPHA: u8 = 0x48;
const PAUSED_SHADE: u8 = 0x5C;
const LYRIC_H: f32 = 44.0;
const CONTROLS_CY: f32 = 34.0;
const NO_LYRICS: &str = k!("No lyrics for this track");
const MIN_LYRIC_DELAY_MS: u32 = 150;

pub fn live_lyric(lines: &[LyricLine], pos_ms: u64) -> (Option<String>, Option<u32>) {
    if lines.is_empty() {
        return (None, None);
    }
    let (lyric, search_from) = match current_line(lines, pos_ms) {
        Some(i) => {
            let text = lines[i].text.trim();
            ((!text.is_empty()).then(|| text.to_string()), i + 1)
        }
        None => (None, 0),
    };
    let next_ms = lines[search_from..]
        .iter()
        .find(|l| u64::from(l.at_ms) > pos_ms)
        .map(|next| {
            u64::from(next.at_ms)
                .saturating_sub(pos_ms)
                .clamp(u64::from(MIN_LYRIC_DELAY_MS), u64::from(u32::MAX)) as u32
        });
    (lyric, next_ms)
}

fn lyric_note(on: bool, lines: Option<&Vec<LyricLine>>) -> Option<&'static str> {
    (on && lines.is_some_and(|l| l.is_empty())).then_some(NO_LYRICS)
}
const ON_ACCENT: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

fn v(x: f32, y: f32) -> windows::Foundation::Numerics::Vector2 {
    windows::Foundation::Numerics::Vector2 { x, y }
}

fn soft(p: &mut Painter, pts: &[windows::Foundation::Numerics::Vector2], c: Rgba) {
    p.fill_polygon(pts, c);
    let mut ring = pts.to_vec();
    ring.push(pts[0]);
    p.stroke(&ring, 2.5, c);
}

fn play_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    soft(p, &[v(cx - s * 0.36, cy - s * 0.5), v(cx + s * 0.5, cy), v(cx - s * 0.36, cy + s * 0.5)], c);
}

fn pause_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let w = s * 0.3;
    for x in [cx - s * 0.12 - w, cx + s * 0.12] {
        p.round_rect(RectF { x, y: cy - s * 0.5, w, h: s }, 2.5, c);
    }
}

fn skip_sides(cx: f32, w: f32, dir: f32) -> [f32; 2] {
    let first = cx - dir * w * 5.0 / 6.0;
    [first, first + dir * w]
}

fn skip_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, dir: f32, c: Rgba) {
    let w = s * 0.5;
    let h = s * 0.62;
    for x0 in skip_sides(cx, w, dir) {
        soft(p, &[v(x0, cy - h / 2.0), v(x0 + dir * w, cy), v(x0, cy + h / 2.0)], c);
    }
}

fn frame_interval(playing: bool, line: MusicLine, settling: bool, press_age_ms: Option<u64>) -> Option<u32> {
    let fading = press_age_ms.is_some_and(|a| a <= PRESS_MS);
    let moves = line != MusicLine::Plain && (playing || settling);
    let frame = if crate::power::on_battery() { SPARE_MS } else { FRAME_MS };
    if moves || fading { Some(frame) } else { playing.then_some(CALM_MS) }
}

fn moving(line: MusicLine) -> MusicLine {
    if crate::power::saving() { MusicLine::Plain } else { line }
}

fn press_glow(age_ms: u64) -> Option<f32> {
    (age_ms < PRESS_MS).then(|| 1.0 - age_ms as f32 / PRESS_MS as f32)
}

fn local_update(s: &mut MediaSnapshot, a: MusicAction, now: u64) {
    match a {
        MusicAction::PlayPause => {
            s.position_ms = estimate_position(s, now);
            s.updated_at_ms = now;
            s.playing = !s.playing;
        }
        MusicAction::Seek(f) => {
            s.position_ms = (f.clamp(0.0, 1.0) as f64 * s.duration_ms as f64) as u64;
            s.updated_at_ms = now;
        }
        MusicAction::Next | MusicAction::Prev => {
            s.position_ms = 0;
            s.updated_at_ms = now;
        }
        MusicAction::Switch => {}
    }
}

fn row_boxes(area: RectF, top: f32) -> (RectF, RectF, RectF) {
    let art = RectF { x: area.x, y: top, w: ART, h: ART };
    let ctl = RectF { x: area.x + area.w - CONTROLS_W, y: top, w: CONTROLS_W, h: ART };
    let tx = art.x + ART + 18.0;
    let first_button = ctl.x + ctl.w - PREV_FROM_RIGHT - BUTTON_R;
    (art, RectF { x: tx, y: top, w: first_button - TEXT_GAP - tx, h: ART }, ctl)
}

fn eq_bars(sound: Option<&Sound>) -> [f32; 3] {
    let Some(s) = sound else { return [EQ_REST; 3] };
    [0.08, 0.42, 0.78].map(|at| 0.25 + 0.75 * s.at(at).clamp(0.0, 1.0))
}

fn ink_on(c: Rgba) -> Rgba {
    let lum = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if lum >= 140.0 { ON_ACCENT } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

fn chip(p: &mut Painter, x: f32, y: f32, label: &str, fg: Rgba, bg: Rgba) -> f32 {
    let st = TextStyle { size: 10.5, weight: 600, color: fg, align: Align::Center, ..TextStyle::default() };
    let w = p.text_width(label, &st).ceil() + 2.0 * CHIP_PAD;
    let r = RectF { x, y, w, h: CHIP_H };
    p.round_rect(r, CHIP_H / 2.0, bg);
    p.text(label, r, &st);
    w
}

fn draw_titles(p: &mut Painter, r: RectF, s: &MediaSnapshot, accent: Rgba, playing: bool, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let mid = r.y + r.h / 2.0;
    let title = TextStyle { size: 18.0, weight: 700, color: theme.text, ..TextStyle::default() };
    let name = if s.title.is_empty() { tr("Unknown title") } else { s.title.as_str() };
    p.text(name, RectF { y: mid - 32.0, h: 26.0, ..r }, &title);
    let artist = TextStyle { size: 13.5, weight: 600, color: accent, ..TextStyle::default() };
    let app = app_name(&s.app_id);
    let (second, app_chip) = if s.artist.is_empty() { (app.as_str(), None) } else { (s.artist.as_str(), Some(app.as_str())) };
    let line = RectF { y: mid - 5.0, h: 20.0, ..r };
    p.text(second, line, &artist);
    let opens = crate::taskbar::pins::valid_app_id(&s.app_id);
    if opens && app_chip.is_none() && !second.is_empty() {
        let w = p.text_width(second, &artist).ceil().min(line.w);
        open_on_click(p, RectF { x: line.x - 5.0, w: w + 10.0, ..line }, hits);
    }
    let Rgba(red, green, blue, _) = theme.text;
    let faint = Rgba(red, green, blue, 0x16);
    let mut x = r.x;
    if let Some(app) = app_chip.filter(|a| !a.is_empty()) {
        let w = chip(p, x, mid + 19.0, app, theme.subtext, faint);
        if opens {
            open_on_click(p, RectF { x, y: mid + 19.0, w, h: CHIP_H }, hits);
        }
        x += w + 6.0;
    }
    if !playing {
        let Rgba(ar, ag, ab, _) = accent;
        x += chip(p, x, mid + 19.0, tr("Paused"), accent, Rgba(ar, ag, ab, 0x26)) + 6.0;
    }
    if s.players > 1 {
        draw_players(p, x, mid + 19.0, s, accent, faint, hits);
    }
}

fn open_on_click(p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
    p.light_as(r, r.h / 2.0);
    let rect = RectF { x: r.x - 3.0, y: r.y - 2.0, w: r.w + 6.0, h: r.h + 6.0 };
    hits.push(HitRegion { rect, action: Action::OpenPlayer, drag: false });
}

const PLAYER_DOTS: usize = 6;

fn draw_players(p: &mut Painter, x: f32, y: f32, s: &MediaSnapshot, accent: Rgba, bg: Rgba, hits: &mut Vec<HitRegion>) {
    let n = s.players.min(PLAYER_DOTS);
    let at = s.player.min(n - 1);
    let step = 10.0;
    let pill = RectF { x, y, w: n as f32 * step + 2.0 * CHIP_PAD - 4.0, h: CHIP_H };
    p.round_rect(pill, CHIP_H / 2.0, bg);
    let off = p.theme.subtext;
    for i in 0..n {
        let (radius, color) = if i == at { (3.2, accent) } else { (2.4, off) };
        p.circle(x + CHIP_PAD + 3.0 + i as f32 * step, y + CHIP_H / 2.0, radius, color);
    }
    let rect = RectF { x: pill.x - 3.0, y: pill.y - 4.0, w: pill.w + 6.0, h: pill.h + 8.0 };
    p.light_as(pill, CHIP_H / 2.0);
    hits.push(HitRegion { rect, action: Action::Music(MusicAction::Switch), drag: false });
}

fn draw_controls(
    p: &mut Painter,
    r: RectF,
    playing: bool,
    accent: Rgba,
    glow: Option<(MusicAction, f32)>,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let c = theme.text;
    let cy = r.y + CONTROLS_CY;
    let right = r.x + r.w;
    let (prev, play, next) = (right - PREV_FROM_RIGHT, right - PLAY_FROM_RIGHT, right - NEXT_FROM_RIGHT);
    if let Some((a, k)) = glow {
        let x = match a {
            MusicAction::Prev => Some(prev),
            MusicAction::PlayPause => Some(play),
            MusicAction::Next => Some(next),
            MusicAction::Seek(_) | MusicAction::Switch => None,
        };
        if let Some(x) = x {
            let alpha = (k * 64.0) as u8;
            let grow = BUTTON_R * (0.9 + 0.35 * (1.0 - k));
            p.circle(x, cy, grow, Rgba(theme.text.0, theme.text.1, theme.text.2, alpha));
        }
    }
    skip_glyph(p, prev, cy, 18.0, -1.0, c);
    p.circle(play, cy, PLAY_R, accent);
    let ink = ink_on(accent);
    if playing {
        pause_glyph(p, play, cy, 18.0, ink);
    } else {
        let cell = RectF { x: play - PLAY_R, y: cy - PLAY_R, w: 2.0 * PLAY_R, h: 2.0 * PLAY_R };
        p.upright(cell, |p, c| play_glyph(p, c.x + PLAY_R + 2.0, cy, 18.0, ink));
    }
    skip_glyph(p, next, cy, 18.0, 1.0, c);
    for (x, a) in [(prev, MusicAction::Prev), (play, MusicAction::PlayPause), (next, MusicAction::Next)] {
        let radius = if a == MusicAction::PlayPause { PLAY_LIGHT_R } else { BUTTON_R };
        let rect = RectF { x: x - radius, y: cy - radius, w: 2.0 * radius, h: 2.0 * radius };
        p.light_as(rect, radius);
        hits.push(HitRegion { rect, action: Action::Music(a), drag: false });
    }
}

fn draw_choice(p: &mut Painter, times: RectF, chosen: MusicLine, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let st = TextStyle { size: 11.0, weight: 600, color: theme.subtext, ..TextStyle::default() };
    let name = tr(chosen.title());
    let words = p.text_width(name, &st).ceil() + 1.0;
    let w = words + 2.0 * CHIP_PAD + 18.0;
    let r = RectF { x: (times.x + (times.w - w) / 2.0).round(), y: times.y + (times.h - CHIP_H) / 2.0, w, h: CHIP_H };
    p.round_rect(r, CHIP_H / 2.0, kit::fade(theme.text, 0x12));
    p.line_icon(LineIcon::Pulse, RectF { x: r.x + CHIP_PAD - 1.0, w: 14.0, ..r }, 13.0, theme.subtext);
    p.text(name, RectF { x: r.x + CHIP_PAD + 17.0, w: words, ..r }, &st);
    p.light_as(r, CHIP_H / 2.0);
    hits.push(HitRegion { rect: RectF { x: r.x - 4.0, y: r.y - 1.0, w: r.w + 8.0, h: r.h + 6.0 }, action: Action::MusicLine, drag: false });
}

const LYRICS_CACHE: usize = 20;

type TrackKey = (String, String);

fn left_ms(duration: u64, shown: u64) -> u64 {
    (duration / 1000).saturating_sub(shown / 1000) * 1000
}

pub fn fmt_time(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub fn app_name(app_id: &str) -> String {
    let lower = app_id.to_ascii_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("vivaldi", "Vivaldi"),
        ("308046b0af4a39cb", "Firefox"),
        ("firefox", "Firefox"),
        ("zunemusic", "Media Player"),
        ("applemusic", "Apple Music"),
        ("youtube", "YouTube"),
    ];
    if let Some((_, name)) = known.iter().find(|(k, _)| lower.contains(k)) {
        return (*name).to_string();
    }
    if let Some(name) = who::name(app_id) {
        return name;
    }
    if who::is_number(app_id) {
        return tr("Browser").into();
    }
    let last = app_id.rsplit(['!', '\\', '/']).next().unwrap_or(app_id);
    let stem = last.strip_suffix(".exe").or_else(|| last.strip_suffix(".EXE")).unwrap_or(last);
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c.flat_map(|ch| ch.to_lowercase())).collect(),
        None => String::new(),
    }
}

fn player_row<'a>(apps: &'a [AppVolume], app_id: &str, playing: bool, last: Option<&str>, started: &dyn Fn(&AppVolume) -> bool) -> Option<&'a AppVolume> {
    let found = who::program(app_id);
    let id = app_id.to_ascii_lowercase();
    let id = if id == "308046b0af4a39cb" { "firefox".to_string() } else { id };
    let tokens: Vec<&str> = id.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).collect();
    let is_found = |a: &AppVolume| found.as_deref().is_some_and(|exe| a.key.eq_ignore_ascii_case(exe));
    let named = |a: &AppVolume| {
        let exe = a.key.rsplit(['\\', '/']).next().unwrap_or(&a.key).to_ascii_lowercase();
        let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        !stem.is_empty() && tokens.iter().any(|t| *t == stem || (stem.len() >= 4 && t.starts_with(stem)))
    };
    let known = apps.iter().any(is_found);
    let mine = |a: &AppVolume| if known { is_found(a) || who::of_package(&id, &a.key) } else { named(a) || who::of_package(&id, &a.key) };
    let heard = |a: &AppVolume| playing && a.active && a.peak > 0.0;
    let was = |a: &AppVolume| last == Some(a.key.as_str());
    let own = apps.iter().filter(|a| mine(a)).rev().max_by_key(|a| (heard(a), was(a), a.active, is_found(a), named(a)));
    if !playing || own.is_some_and(heard) {
        return own;
    }
    apps.iter().filter(|a| !mine(a) && a.active && (heard(a) || was(a)) && started(a)).max_by_key(|a| heard(a)).or(own)
}

fn started_by(all: &[(u32, u32, String)], from: &[u32], helper: &AppVolume) -> bool {
    helper.pids.iter().any(|pid| descends(*pid, from, &|p| all.iter().find(|(id, ..)| *id == p).map(|(_, parent, _)| *parent)))
}

fn processes_of(all: &[(u32, u32, String)], app_id: &str) -> Vec<u32> {
    let Some(exe) = who::program(app_id) else { return Vec::new() };
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(&exe);
    all.iter().filter(|(.., n)| n.eq_ignore_ascii_case(name)).map(|p| p.0).collect()
}

fn descends(pid: u32, from: &[u32], parent: &dyn Fn(u32) -> Option<u32>) -> bool {
    const STEPS: usize = 4;
    std::iter::successors(parent(pid), |p| parent(*p)).take(STEPS).any(|p| from.contains(&p))
}

const LOOK_AGAIN_MS: u64 = 1500;

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

pub struct MusicPanel {
    svc: MusicService,
    snap: Option<MediaSnapshot>,
    art_src: Option<Arc<Vec<u8>>>,
    art: Option<ID2D1Bitmap1>,
    art_accent: Option<Rgba>,
    drag: Option<f32>,
    lyrics_on: bool,
    closed_lyrics_on: bool,
    lyrics: VecDeque<(TrackKey, Vec<LyricLine>)>,
    lyrics_pending: Option<TrackKey>,
    pressed: Option<(MusicAction, u64)>,
    shown_pos: Option<(TrackKey, u64)>,
    audio: Option<Audio>,
    volume: Option<(f32, bool)>,
    volume_key: Option<String>,
    looked: u64,
    volume_bar: Option<RectF>,
    over_volume: bool,
    line: MusicLine,
    motion: Motion,
    open: bool,
    ear: Option<Ear>,
    output: Option<String>,
    last: Option<empty::Last>,
    places: Vec<empty::Place>,
    brands: Brands,
}

impl MusicPanel {
    pub fn new(tx: EventSender) -> Self {
        MusicPanel {
            svc: MusicService::start(tx),
            snap: None,
            art_src: None,
            art: None,
            art_accent: None,
            drag: None,
            lyrics_on: false,
            closed_lyrics_on: false,
            lyrics: VecDeque::new(),
            lyrics_pending: None,
            pressed: None,
            shown_pos: None,
            audio: None,
            volume: None,
            volume_key: None,
            looked: 0,
            volume_bar: None,
            over_volume: false,
            line: MusicLine::default(),
            motion: Motion::default(),
            open: false,
            ear: None,
            output: None,
            last: None,
            places: Vec::new(),
            brands: Brands::default(),
        }
    }

    fn refresh_volume(&mut self) {
        self.audio = Audio::new().ok();
        self.looked = now_ms();
        let last = self.volume_key.take();
        self.output = None;
        self.volume = None;
        let row = match (&self.audio, &self.snap) {
            (Some(audio), Some(snap)) => {
                let all = std::cell::OnceCell::new();
                let started = |h: &AppVolume| {
                    let (all, from) = all.get_or_init(|| {
                        let all = crate::tools::office::processes();
                        let from = processes_of(&all, &snap.app_id);
                        (all, from)
                    });
                    started_by(all, from, h)
                };
                player_row(&audio.apps(), &snap.app_id, snap.playing, last.as_deref(), &started).cloned()
            }
            _ => None,
        };
        if let Some(row) = row {
            self.volume = Some((row.level, row.muted));
            self.volume_key = Some(row.key);
            self.output = row.output;
        }
    }

    fn listen(&mut self) {
        let playing = self.snap.as_ref().is_some_and(|s| s.playing);
        if !(self.open && playing && self.line != MusicLine::Plain) {
            self.ear = None;
        } else if self.ear.as_ref().is_none_or(|e| e.output != self.output) {
            self.ear = Some(Ear::start(self.output.clone()));
        }
    }

    fn next_line(&mut self) {
        self.line = self.line.next();
        match crate::settings::edit::save_key("music", "line", &crate::settings::edit::toml_string(self.line.id())) {
            Ok(_) => crate::settings::window::reread(),
            Err(e) => log::debug(&format!("music line: {e}")),
        }
        self.listen();
    }

    fn draw_volume(&mut self, p: &mut Painter, r: RectF, accent: Rgba, hits: &mut Vec<HitRegion>) {
        let Some((level, muted)) = self.volume else {
            self.volume_bar = None;
            self.over_volume = false;
            return;
        };
        let theme = p.theme.clone();
        let y = r.y + r.h - 10.0;
        let icon = RectF { x: r.x + 4.0, y: y - 10.0, w: 20.0, h: 20.0 };
        p.line_icon(crate::controls::panel::volume_icon(level, muted), icon, 17.0, theme.subtext);
        hits.push(HitRegion { rect: icon, action: Action::ToggleMute, drag: false });
        let x = icon.x + icon.w + 8.0;
        let bar = RectF { x, y: y - 6.0, w: r.x + r.w - 10.0 - x, h: 12.0 };
        p.slider(bar, level, if muted { theme.subtext } else { accent });
        let grab = RectF { y: bar.y - 5.0, h: bar.h + 10.0, ..bar };
        self.volume_bar = Some(grab);
        hits.push(HitRegion { rect: grab, action: Action::VolumeBar, drag: true });
    }

    fn apply_volume(&mut self, f: f32) {
        let f = f.clamp(0.0, 1.0);
        if let (Some(a), Some(key)) = (&self.audio, &self.volume_key)
            && let Err(e) = a.set_app_volume(key, f)
        {
            log::debug(&format!("music volume: {e}"));
        }
        if let Some(v) = &mut self.volume {
            v.0 = f;
            if f > 0.0 {
                v.1 = false;
            }
        }
    }

    fn lines_for(&self, key: &TrackKey) -> Option<&Vec<LyricLine>> {
        self.lyrics.iter().find(|(k, _)| k == key).map(|(_, l)| l)
    }

    fn maybe_fetch_lyrics(&mut self, ctx: &Ctx) {
        self.lyrics_on = ctx.cfg.music.lyrics;
        self.closed_lyrics_on = ctx.cfg.music.closed_lyrics;
        let Some(s) = &self.snap else { return };
        if !self.lyrics_on || s.title.is_empty() {
            return;
        }
        let key = (s.title.clone(), s.artist.clone());
        if self.lines_for(&key).is_some() || self.lyrics_pending.as_ref() == Some(&key) {
            return;
        }
        self.lyrics_pending = Some(key.clone());
        fetch(ctx.tx.clone(), TrackQuery { key, album: s.album.clone(), duration_ms: s.duration_ms });
    }

    fn lyric_pair(&self, s: &MediaSnapshot, pos_ms: u64) -> Option<(String, String)> {
        if !self.lyrics_on {
            return None;
        }
        let lines = self.lines_for(&(s.title.clone(), s.artist.clone()))?;
        let i = current_line(lines, pos_ms)?;
        let next = lines.get(i + 1).map(|l| l.text.clone()).unwrap_or_default();
        Some((lines[i].text.clone(), next))
    }

    fn accent(&self, theme_accent: Rgba) -> Rgba {
        self.art_accent.unwrap_or(theme_accent)
    }

    fn update_art(&mut self, ctx: &Ctx) {
        let src = self.snap.as_ref().and_then(|s| s.art.clone());
        let same = match (&src, &self.art_src) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.art = None;
        self.art_accent = None;
        if let Some(bytes) = &src {
            match decode_art(ctx.dev, bytes, ART_DECODE_PX) {
                Ok(a) => {
                    self.art = Some(a.bitmap);
                    self.art_accent = a.accent;
                }
                Err(e) => log::debug(&format!("album art decode failed: {e}")),
            }
        }
        self.art_src = src;
    }

    fn apply_local(&mut self, a: MusicAction) {
        let now = now_ms();
        if !matches!(a, MusicAction::Seek(_) | MusicAction::Switch) {
            self.pressed = Some((a, now));
        }
        if let Some(s) = &mut self.snap {
            local_update(s, a, now);
        }
        self.shown_pos = None;
    }

    fn draw_art(&self, p: &mut Painter, art: RectF, accent: Rgba, sound: Option<&Sound>) {
        let theme = p.theme.clone();
        if sound.is_some() {
            p.glow(art.x + art.w / 2.0, art.y + art.h / 2.0, art.w * 0.9, Rgba(accent.0, accent.1, accent.2, GLOW_ALPHA));
        }
        match &self.art {
            Some(bmp) => p.image(bmp, art, ART_RADIUS),
            _ => {
                p.round_rect(art, ART_RADIUS, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
                p.icon(GLYPH_MUSIC, art, 28.0, theme.subtext);
            }
        }
        if sound.is_none() {
            p.round_rect(art, ART_RADIUS, Rgba(0, 0, 0, PAUSED_SHADE));
        }
        let ring = RectF { x: art.x + art.w - 22.0, y: art.y + art.h - 22.0, w: 30.0, h: 30.0 };
        p.round_rect(ring, 10.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xFF));
        let badge = ring.inset(3.0);
        p.round_rect(badge, 8.0, accent);
        let ink = ink_on(accent);
        let (bar_w, gap, tall) = (2.6, 2.4, badge.h * 0.56);
        let x0 = badge.x + (badge.w - 3.0 * bar_w - 2.0 * gap) / 2.0;
        let bottom = badge.y + (badge.h + tall) / 2.0;
        for (i, h) in eq_bars(sound).into_iter().enumerate() {
            let x = x0 + i as f32 * (bar_w + gap);
            p.round_rect(RectF { x, y: bottom - tall * h, w: bar_w, h: tall * h }, bar_w / 2.0, ink);
        }
    }
}

impl Panel for MusicPanel {
    fn id(&self) -> PanelId {
        PanelId::Music
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.open = true;
        self.line = ctx.cfg.music.line;
        self.motion.forget_time();
        self.refresh_volume();
        self.listen();
        if self.snap.is_none() {
            self.places = empty::places(ctx.dev, &ctx.cfg.music.player, ctx.cfg.taskbar.pinned.as_deref().unwrap_or_default(), ctx.cfg.music.icons_only);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.drag = None;
        self.volume_bar = None;
        self.over_volume = false;
        self.open = false;
        self.listen();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let Some(s) = self.snap.clone() else {
            self.volume_bar = None;
            self.over_volume = false;
            return empty::draw(p, area, self.last.as_ref(), &self.places, &mut self.brands, hits);
        };
        let accent = self.accent(theme.accent);
        let now = now_ms();
        if self.open && s.playing && self.volume_key.is_none() && now.saturating_sub(self.looked) > LOOK_AGAIN_MS {
            self.refresh_volume();
        }
        let key = (s.title.clone(), s.artist.clone());
        let last = self.shown_pos.as_ref().filter(|(k, _)| *k == key).map(|(_, p)| *p);
        let pos = steady_position(last, estimate_position(&s, now), s.playing);
        let lyric = self.lyric_pair(&s, pos);
        let note = lyric_note(self.lyrics_on, self.lines_for(&key));
        self.shown_pos = Some((key, pos));
        let words = lyric.is_some() || note.is_some();
        let line_h = if words { LINE_LOW_H } else { LINE_H };
        let block = ART + LINE_GAP + line_h + TIMES_GAP + TIMES_H + if words { LYRIC_H } else { 0.0 };
        let top = (area.y + (area.h - block) / 2.0).max(area.y).round();
        let (art, text, ctl) = row_boxes(area, top);
        let sound = self.ear.as_ref().map_or_else(|| Sound::made_up(now), Ear::now);
        let moment = self.motion.step(now, s.playing, sound);
        self.draw_art(p, art, accent, s.playing.then_some(&sound));
        draw_titles(p, text, &s, accent, s.playing, hits);
        let glow = self.pressed.and_then(|(a, at)| press_glow(now.saturating_sub(at)).map(|k| (a, k)));
        draw_controls(p, ctl, s.playing, accent, glow, hits);
        self.draw_volume(p, ctl, accent, hits);

        let duration = s.duration_ms;
        let frac = match (self.drag, duration) {
            (Some(f), _) => f,
            (None, 0) => 0.0,
            (None, d) => pos as f32 / d as f32,
        };
        let seek = RectF { x: area.x, y: art.y + ART + LINE_GAP, w: area.w, h: line_h };
        line::draw(p, seek, &Look { line: moving(self.line), played: frac, seed: line::seed(&s.title, &s.artist), accent, held: self.drag.is_some() }, &moment);
        if duration > 0 && !s.no_seek {
            hits.push(HitRegion { rect: seek, action: Action::Music(MusicAction::Seek(0.0)), drag: true });
        }
        let times = RectF { x: area.x, y: seek.y + seek.h + TIMES_GAP, w: area.w, h: TIMES_H };
        draw_choice(p, times, self.line, hits);
        let mono = TextStyle { size: 12.5, weight: 600, color: theme.subtext, mono: true, ..TextStyle::default() };
        if duration > 0 {
            let shown_ms = (frac.clamp(0.0, 1.0) as f64 * duration as f64) as u64;
            p.text(&fmt_time(shown_ms), times, &mono);
            let rem = format!("-{}", fmt_time(left_ms(duration, shown_ms)));
            p.text(&rem, times, &TextStyle { align: Align::Right, ..mono });
        } else {
            let left = if pos > 0 { fmt_time(pos) } else { "--:--".into() };
            p.text(&left, times, &mono);
            p.text("--:--", times, &TextStyle { align: Align::Right, ..mono });
            if !words {
                let hint = TextStyle { size: 11.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
                p.text(tr("Player doesn't report progress"), RectF { y: times.y + times.h + 1.0, h: 16.0, ..times }, &hint);
            }
        }

        if let Some((cur, next)) = lyric {
            let y = times.y + 24.0;
            let st = TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() };
            p.text(&cur, RectF { x: area.x, y, w: area.w, h: 20.0 }, &st);
            let nx = TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..st };
            p.text(&next, RectF { x: area.x, y: y + 20.0, w: area.w, h: 18.0 }, &nx);
        } else if let Some(n) = note {
            let st = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr(n), RectF { x: area.x, y: times.y + 32.0, w: area.w, h: 18.0 }, &st);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        match a {
            Action::Listen(i) => {
                if let Some(place) = self.places.get(*i) {
                    crate::controls::system::open(&place.target);
                    ctx.tx.send(AppEvent::CloseIsland);
                }
                false
            }
            Action::OpenPlayer => {
                if let Some(s) = &self.snap {
                    crate::search::running::go_to(&s.app_id, &app_name(&s.app_id));
                    ctx.tx.send(AppEvent::CloseIsland);
                }
                false
            }
            Action::Music(m) => {
                self.drag = None;
                self.svc.act(*m);
                self.apply_local(*m);
                self.listen();
                true
            }
            Action::MusicLine => {
                self.next_line();
                true
            }
            Action::SeekPreview(f) => {
                self.drag = Some(f.clamp(0.0, 1.0));
                true
            }
            Action::SetVolume(f) => {
                self.apply_volume(*f);
                true
            }
            Action::ToggleMute => {
                if let (Some(a), Some(key), Some(v)) = (&self.audio, &self.volume_key, &mut self.volume) {
                    let m = !v.1;
                    match a.set_app_mute(key, m) {
                        Ok(()) => v.1 = m,
                        Err(e) => log::debug(&format!("music mute: {e}")),
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Media(snap) => {
                let before = std::mem::replace(&mut self.snap, snap.clone());
                if let (Some(s), None) = (before, snap) {
                    self.last = Some(empty::Last { title: s.title, artist: s.artist, art: self.art.clone() });
                    self.places = empty::places(ctx.dev, &ctx.cfg.music.player, ctx.cfg.taskbar.pinned.as_deref().unwrap_or_default(), ctx.cfg.music.icons_only);
                }
                self.update_art(ctx);
                self.maybe_fetch_lyrics(ctx);
                self.refresh_volume();
                self.listen();
                true
            }
            AppEvent::ConfigChanged => {
                self.line = ctx.cfg.music.line;
                self.listen();
                self.maybe_fetch_lyrics(ctx);
                self.snap.is_some()
            }
            AppEvent::Lyrics { key, lines } => {
                if self.lyrics_pending.as_ref() == Some(key) {
                    self.lyrics_pending = None;
                }
                if self.lyrics.len() >= LYRICS_CACHE {
                    self.lyrics.pop_front();
                }
                self.lyrics.push_back((key.clone(), lines.clone()));
                true
            }
            _ => false,
        }
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_volume = self.volume_bar.is_some_and(|r| r.contains(x, y));
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if !self.over_volume || delta == 0 {
            return false;
        }
        let Some((cur, _)) = self.volume else { return false };
        let next = step_volume(cur, delta);
        self.apply_volume(next);
        true
    }

    fn tick_ms(&self) -> Option<u32> {
        let playing = self.snap.as_ref()?.playing;
        let age = self.pressed.map(|(_, at)| now_ms().saturating_sub(at));
        frame_interval(playing, moving(self.line), self.motion.settling(playing), age)
    }

    fn live(&self) -> Option<Live> {
        let s = self.snap.as_ref()?;
        if !s.playing {
            return None;
        }
        let (lyric, next_lyric_ms) = if self.lyrics_on && self.closed_lyrics_on {
            let pos = estimate_position(s, now_ms());
            self.lines_for(&(s.title.clone(), s.artist.clone()))
                .map(|lines| live_lyric(lines, pos))
                .unwrap_or((None, None))
        } else {
            (None, None)
        };
        Some(Live {
            art: self.art.clone(),
            color: self.art_accent.unwrap_or(Rgba(0xFF, 0xFF, 0xFF, 0xFF)),
            playing: true,
            title: s.title.clone(),
            artist: s.artist.clone(),
            lyric,
            next_lyric_ms,
        })
    }
}

const VOLUME_WHEEL_STEP: f32 = 0.02;

fn step_volume(current: f32, delta: i32) -> f32 {
    (current + (delta as f32 / 120.0) * VOLUME_WHEEL_STEP).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    #[test]
    fn no_lyrics_note_shows_only_after_a_lookup_found_none() {
        let line = LyricLine { at_ms: 0, text: "la".into() };
        assert_eq!(lyric_note(true, Some(&Vec::new())), Some(NO_LYRICS));
        assert_eq!(lyric_note(true, Some(&vec![line])), None);
        assert_eq!(lyric_note(true, None), None);
        assert_eq!(lyric_note(false, Some(&Vec::new())), None);
    }

    #[test]
    fn live_lyric_handles_before_first_mid_track_instrumental_and_last_line() {
        let l = |at_ms, text: &str| LyricLine { at_ms, text: text.into() };
        let lines = [
            l(5_000, "First line"),
            l(9_000, "   "),
            l(12_000, "Second line"),
            l(15_000, "Final line"),
        ];
        assert_eq!(live_lyric(&[], 1_000), (None, None));
        assert_eq!(live_lyric(&lines, 2_000), (None, Some(3_000)));
        assert_eq!(live_lyric(&lines, 5_000), (Some("First line".into()), Some(4_000)));
        assert_eq!(live_lyric(&lines, 8_950), (Some("First line".into()), Some(MIN_LYRIC_DELAY_MS)));
        assert_eq!(live_lyric(&lines, 9_500), (None, Some(2_500)));
        assert_eq!(live_lyric(&lines, 15_000), (Some("Final line".into()), None));
        assert_eq!(live_lyric(&lines, 25_000), (Some("Final line".into()), None));
    }

    #[test]
    fn closed_island_live_lyric_requires_both_flags_and_playing() {
        let mut m = playing();
        let live = m.live().expect("playing");
        assert_eq!(live.lyric, None);
        assert_eq!(live.next_lyric_ms, None);

        m.closed_lyrics_on = true;
        let live = m.live().expect("playing");
        assert_eq!(live.lyric.as_deref(), Some("And the lights come on below"));
        assert!(live.next_lyric_ms.is_some());

        m.lyrics_on = false;
        let live = m.live().expect("playing");
        assert_eq!(live.lyric, None);
        assert_eq!(live.next_lyric_ms, None);

        m.lyrics_on = true;
        m.snap.as_mut().unwrap().playing = false;
        assert!(m.live().is_none());
    }

    #[test]
    fn redraws_fast_only_while_playing_or_a_press_fades() {
        let bars = MusicLine::Bars;
        assert_eq!(frame_interval(true, bars, false, None), Some(FRAME_MS));
        assert_eq!(frame_interval(false, bars, false, None), None);
        assert_eq!(frame_interval(false, bars, true, None), Some(FRAME_MS), "it comes to rest");
        assert_eq!(frame_interval(false, bars, false, Some(50)), Some(FRAME_MS));
        assert_eq!(frame_interval(false, bars, false, Some(PRESS_MS + 1)), None);
        assert_eq!(frame_interval(true, MusicLine::Plain, false, None), Some(CALM_MS));
        let laptop = |saving| crate::power::pretend(Some(crate::power::Power { battery: Some(50), plugged: false, saving }));
        laptop(false);
        assert_eq!((frame_interval(true, bars, false, None), moving(bars)), (Some(SPARE_MS), bars));
        laptop(true);
        assert_eq!(moving(bars), MusicLine::Plain);
        crate::power::pretend(None);
        assert_eq!(frame_interval(false, MusicLine::Plain, true, None), None);
    }

    #[test]
    fn press_glow_fades_out() {
        assert_eq!(press_glow(0), Some(1.0));
        let mid = press_glow(PRESS_MS / 2).unwrap();
        assert!(mid > 0.0 && mid < 1.0);
        assert_eq!(press_glow(PRESS_MS), None);
    }

    #[test]
    fn skipping_restarts_the_bar_at_once() {
        for a in [MusicAction::Next, MusicAction::Prev] {
            let mut s = MediaSnapshot {
                playing: true,
                position_ms: 90_000,
                duration_ms: 200_000,
                updated_at_ms: 1_000,
                rate: 1.0,
                ..Default::default()
            };
            local_update(&mut s, a, 5_000);
            assert_eq!(estimate_position(&s, 5_000), 0);
        }
    }

    #[test]
    fn time_formats_as_minutes_and_hours() {
        assert_eq!((left_ms(10_700, 2_999), left_ms(10_700, 3_000), left_ms(0, 5)), (8_000, 7_000, 0));
        assert_eq!(fmt_time(0), "0:00");
        assert_eq!(fmt_time(187_400), "3:07");
        assert_eq!(fmt_time(3_725_000), "1:02:05");
    }

    #[test]
    fn app_names_are_friendly() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(app_name("Opera.exe"), "Opera");
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_name("vlc.exe"), "Vlc");
        assert_eq!(app_name("00DC299D809B9700"), "Browser");
        who::pretend("F0DC299D809B9702", r"C:\None\Zen Browser\zen.exe");
        assert_eq!(app_name("F0DC299D809B9702"), "Zen");
    }

    #[test]
    fn the_player_row_is_found_by_program_name() {
        let app = |key: &str| AppVolume { key: key.into(), name: String::new(), level: 0.5, active: true, ..Default::default() };
        let apps = vec![app(r"c:\apps\Spotify.exe"), app(r"c:\apps\chrome.exe"), app(r"c:\apps\msedge.exe"), app(r"c:\apps\firefox.exe")];
        let key = |id| player_row(&apps, id, true, None, &|_| false).map(|r| r.key.as_str());
        assert_eq!(key("Spotify.exe"), Some(r"c:\apps\Spotify.exe"));
        assert_eq!(key("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), Some(r"c:\apps\Spotify.exe"));
        assert_eq!(key("Chrome"), Some(r"c:\apps\chrome.exe"));
        assert_eq!(key("MSEdge"), Some(r"c:\apps\msedge.exe"));
        assert_eq!(key("308046B0AF4A39CB"), Some(r"c:\apps\firefox.exe"));
        assert_eq!(key("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), None);
        assert_eq!(key(""), None);
    }

    #[test]
    fn the_slider_is_the_players_own_and_never_anyone_elses() {
        let app = |key: &str, active| AppVolume { key: key.into(), level: 0.5, active, peak: if active { 0.3 } else { 0.0 }, ..Default::default() };
        let row = |apps: &[AppVolume], playing| player_row(apps, "Spotifast.exe", playing, None, &|_| false).map(|a| a.key.clone());
        let (own, other) = (r"c:\apps\Spotifast.exe", r"c:\apps\chrome.exe");
        for (active, playing) in [(false, true), (true, true), (false, false)] {
            assert_eq!(row(&[app(other, true), app(own, active)], playing).as_deref(), Some(own));
        }
        assert_eq!(row(&[app(other, true)], true), None, "not found: no slider at all");
    }

    #[test]
    fn apple_musics_slider_is_not_its_silent_helpers() {
        let folder = r"C:\Program Files\WindowsApps\AppleInc.AppleMusicWin_1.5.7.0_x64__nzyj5cx40ttqa\";
        let app = |name: &str, active, peak| AppVolume { key: format!("{folder}{name}"), level: 0.5, active, peak, ..Default::default() };
        let id = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
        let row = |apps: &[AppVolume], playing| player_row(apps, id, playing, None, &|_| false).map(|a| a.key[folder.len()..].to_string());
        for found in ["AMPLibraryAgent.exe", "AppleMusic.exe"] {
            who::pretend(id, &format!("{folder}{found}"));
            assert_eq!(row(&[app("AMPLibraryAgent.exe", false, 0.0), app("AppleMusic.exe", true, 0.4)], true).as_deref(), Some("AppleMusic.exe"));
        }
        for playing in [true, false] {
            assert_eq!(row(&[app("AMPLibraryAgent.exe", false, 0.0), app("AppleMusic.exe", false, 0.0)], playing).as_deref(), Some("AppleMusic.exe"));
        }
    }

    #[test]
    fn a_silent_players_slider_moves_the_program_it_started_for_the_sound() {
        let app = |key: &str, peak: f32, pid: u32| AppVolume { key: key.into(), level: 0.5, active: true, peak, pids: vec![pid], ..Default::default() };
        let apps = [app(r"c:\a\chrome.exe", 0.4, 30), app(r"c:\s\soloist.exe", 0.3, 20), app(r"c:\s\spotifast.exe", 0.0, 10)];
        let started = |h: &AppVolume| started_by(&[(20, 10, "soloist.exe".into()), (10, 1, "spotifast.exe".into())], &[10], h);
        let after = |apps: &[AppVolume], last: Option<&str>| player_row(apps, "Spotifast.exe", true, last, &started).map(|a| a.key.clone());
        let row = |apps: &[AppVolume]| after(apps, None);
        assert_eq!(row(&apps).as_deref(), Some(r"c:\s\soloist.exe"), "never another app's sound");
        let quiet = [app(r"c:\s\soloist.exe", 0.0, 20), app(r"c:\s\spotifast.exe", 0.0, 10)];
        assert_eq!(after(&quiet, Some(r"c:\s\soloist.exe")).as_deref(), Some(r"c:\s\soloist.exe"));
        assert_eq!(row(&quiet).as_deref(), Some(r"c:\s\spotifast.exe"));
        let loud = [app(r"c:\s\soloist.exe", 0.3, 20), app(r"c:\s\spotifast.exe", 0.2, 10)];
        assert_eq!(row(&loud).as_deref(), Some(r"c:\s\spotifast.exe"));
        assert_eq!(row(&[app(r"c:\s\spotifast.exe", 0.0, 10)]).as_deref(), Some(r"c:\s\spotifast.exe"));
    }

    #[test]
    fn a_program_started_through_another_still_belongs_to_its_player() {
        let parent = |p: u32| match p { 5 => Some(4), 4 => Some(3), 3 => Some(1), 9 => Some(9), _ => None };
        assert!(descends(5, &[3], &parent) && descends(5, &[4], &parent));
        assert!(!descends(5, &[5], &parent) && !descends(5, &[7], &parent));
        assert!(!descends(9, &[1], &parent), "a loop ends");
    }

    fn playing() -> MusicPanel {
        use crate::i18n::samples::made_up;
        crate::ui::painter::shot::speak();
        let (tx, _rx) = EventSender::new(Default::default());
        let mut m = MusicPanel::new(tx);
        m.snap = Some(MediaSnapshot {
            app_id: String::new(),
            title: made_up("Evening over the hills").into(),
            artist: made_up("The Paper Lanterns").into(),
            album: "Slow Roads".into(),
            playing: true,
            position_ms: 83_000,
            duration_ms: 214_000,
            updated_at_ms: now_ms(),
            rate: 1.0,
            art: None,
            no_seek: false,
            player: 0,
            players: 1,
        });
        m.art_accent = Some(Rgba(0xFF, 0xA8, 0x8C, 0xFF));
        m.volume = Some((0.62, false));
        m.lyrics_on = true;
        let line = |at_ms, text: &str| LyricLine { at_ms, text: text.into() };
        m.lyrics.push_back(((made_up("Evening over the hills").into(), made_up("The Paper Lanterns").into()), vec![line(80_000, made_up("And the lights come on below")), line(88_000, made_up("One by one by one"))]));
        m
    }

    #[test]
    fn a_player_that_cant_seek_has_no_bar_to_drag() {
        let seek_bars = |no_seek: bool| {
            let mut m = playing();
            if let Some(s) = m.snap.as_mut() {
                s.no_seek = no_seek;
            }
            let mut n = 0;
            shot::tab(PanelId::Music, |p, area, hits| {
                m.draw(p, area, hits);
                n = hits.iter().filter(|h| matches!(h.action, Action::Music(MusicAction::Seek(_)))).count();
            });
            n
        };
        assert_eq!(seek_bars(false), 1, "a player that seeks: the bar can be dragged");
        assert_eq!(seek_bars(true), 0, "one that can't (#244): the bar only shows where it is");
    }

    #[test]
    fn several_players_can_be_switched_between() {
        let switches = |players: usize| {
            let mut m = playing();
            if let Some(s) = m.snap.as_mut() {
                (s.player, s.players) = (players - 1, players);
            }
            let mut n = 0;
            shot::tab(PanelId::Music, |p, area, hits| {
                m.draw(p, area, hits);
                n = hits.iter().filter(|h| h.action == Action::Music(MusicAction::Switch)).count();
            });
            n
        };
        assert_eq!([switches(1), switches(2), switches(9)], [0, 1, 1]);
    }

    #[test]
    fn a_click_on_the_players_name_goes_to_it() {
        let click_areas = |app: &str, artist: &str, players: usize| {
            let mut m = playing();
            if let Some(s) = m.snap.as_mut() {
                (s.app_id, s.artist, s.players) = (app.into(), artist.into(), players);
            }
            let mut found = Vec::new();
            shot::tab(PanelId::Music, |p, area, hits| {
                m.draw(p, area, hits);
                found = hits.clone();
            });
            let of = |a: Action| found.iter().filter(|h| h.action == a).map(|h| h.rect).collect::<Vec<_>>();
            (of(Action::OpenPlayer), of(Action::Music(MusicAction::Switch)))
        };
        let (name, dots) = click_areas("Spotify.exe", "The Paper Lanterns", 3);
        assert_eq!((name.len(), dots.len()), (1, 1));
        assert!(name[0].x + name[0].w <= dots[0].x + 0.01, "the name and the dots don't share a place");
        let (line, _) = click_areas("Chrome", "", 1);
        assert_eq!(line.len(), 1);
        assert!(line[0].y < name[0].y);
        assert_eq!(click_areas("", "The Paper Lanterns", 1).0.len(), 0);
        assert_eq!(click_areas("a\"b", "The Paper Lanterns", 1).0.len(), 0);
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_music_players() {
        let mut m = playing();
        if let Some(s) = m.snap.as_mut() {
            (s.app_id, s.player, s.players, s.playing) = ("Spotify.exe".into(), 1, 3, false);
        }
        shot::tab_as("tab-music-players", PanelId::Music, |p, area, hits| {
            m.art = Some(shot::landscape(p, 320, 320, 0));
            m.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_music() {
        let mut m = playing();
        m.motion = Motion::going();
        shot::tab(PanelId::Music, |p, area, hits| {
            m.art = Some(shot::landscape(p, 320, 320, 0));
            m.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_music_without_lyrics() {
        for line in [MusicLine::Bars, MusicLine::Ribbon] {
            let mut m = playing();
            (m.motion, m.lyrics_on, m.line) = (Motion::going(), false, line);
            if let Some(s) = m.snap.as_mut() {
                s.app_id = "F0DC299D809B9700".into();
            }
            shot::tab_as(&format!("tab-music-{}", line.id()), PanelId::Music, |p, area, hits| {
                m.art = Some(shot::landscape(p, 320, 320, 0));
                m.draw(p, area, hits);
            });
        }
    }

    #[test]
    fn the_title_ends_well_before_the_buttons_at_any_width() {
        for w in [488.0, 504.0, 640.0, 760.0] {
            let area = RectF { x: 16.0, y: 46.0, w, h: 200.0 };
            let (art, text, ctl) = row_boxes(area, 60.0);
            let first_button = ctl.x + ctl.w - PREV_FROM_RIGHT - BUTTON_R;
            assert!(text.x + text.w + TEXT_GAP <= first_button, "{w}");
            assert!(text.x >= art.x + art.w + 16.0 && ctl.x + ctl.w <= area.x + area.w, "{w}");
        }
    }

    #[test]
    fn the_light_on_the_play_button_is_a_ring_around_it() {
        let area = RectF { x: 0.0, y: 0.0, w: 500.0, h: 200.0 };
        shot::take("music-light", 500, 200, |p| {
            let mut hits = Vec::new();
            p.keep_shapes();
            draw_controls(p, area, true, p.theme.accent, None, &mut hits);
            let shapes = p.take_shapes();
            let (x, y) = (area.w - PLAY_FROM_RIGHT, CONTROLS_CY);
            let (light, radius) = crate::ui::hover::target(&hits, &shapes, area, x, y).unwrap();
            assert_eq!((light.x + radius, light.y + radius), (x, y), "around the button's centre");
            assert_eq!((light.w, light.h), (2.0 * radius, 2.0 * radius), "a circle");
            assert!(radius > PLAY_R, "it can be seen around the button");
            assert!(hits.iter().all(|h| h.rect == light || h.rect.x + h.rect.w <= light.x || h.rect.x >= light.x + light.w));
            assert!(light.y >= 0.0 && light.y + light.h <= ART - 21.0);
        });
    }

    #[test]
    fn the_play_button_icon_reads_on_light_and_dark_colours() {
        assert_eq!(ink_on(Rgba(0xFF, 0xA8, 0x8C, 0xFF)), ON_ACCENT);
        assert_eq!(ink_on(Rgba(0x2B, 0xE4, 0xEA, 0xFF)), ON_ACCENT);
        assert_eq!(ink_on(Rgba(0x5A, 0x2D, 0x82, 0xFF)), Rgba(0xFF, 0xFF, 0xFF, 0xFF));
    }

    #[test]
    fn the_weight_of_the_skip_icons_is_in_the_middle_of_their_light() {
        for dir in [-1.0, 1.0] {
            let weight = skip_sides(100.0, 9.0, dir).iter().map(|x| x + dir * 3.0).sum::<f32>() / 2.0;
            assert!((weight - 100.0).abs() < 0.001, "{dir}: {weight}");
        }
    }

    #[test]
    fn the_badge_bars_move_while_playing_and_rest_when_paused() {
        let rest = eq_bars(None);
        assert!(rest.iter().all(|h| *h == rest[0]));
        let (a, b) = (eq_bars(Some(&Sound::made_up(40))), eq_bars(Some(&Sound::made_up(330))));
        assert_ne!(a, b);
        assert!(a.iter().chain(&b).all(|h| (0.25..=1.0).contains(h)));
    }

    #[test]
    fn step_volume_moves_by_two_percent_per_notch_and_clamps() {
        assert!((step_volume(0.50, 120) - 0.52).abs() < 1e-6);
        assert!((step_volume(0.50, -120) - 0.48).abs() < 1e-6);
        assert!((step_volume(0.50, 60) - 0.51).abs() < 1e-6);
        assert_eq!(step_volume(0.01, -120), 0.0);
        assert_eq!(step_volume(0.99, 120), 1.0);
    }

    #[test]
    fn scrolling_over_the_music_volume_bar_changes_and_unmutes_volume() {
        let mut m = playing();
        m.volume = Some((0.50, true));
        m.volume_bar = Some(RectF { x: 100.0, y: 60.0, w: 120.0, h: 22.0 });
        m.on_hover(10.0, 10.0);
        assert!(!m.on_wheel(120));
        assert_eq!(m.volume, Some((0.50, true)));
        m.on_hover(150.0, 70.0);
        assert!(m.on_wheel(120));
        let (lvl, muted) = m.volume.unwrap();
        assert!((lvl - 0.52).abs() < 1e-6);
        assert!(!muted);
        assert!(m.on_wheel(-60));
        assert!((m.volume.unwrap().0 - 0.51).abs() < 1e-6);
        m.volume = Some((0.01, false));
        assert!(m.on_wheel(-120));
        assert_eq!(m.volume.unwrap().0, 0.0);
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_music_long_title_paused() {
        let mut m = playing();
        if let Some(s) = m.snap.as_mut() {
            s.title = "Evening over the hills (the long version, live)".into();
            s.playing = false;
            s.app_id = "Spotify.exe".into();
        }
        shot::tab_as("tab-music-paused", PanelId::Music, |p, area, hits| {
            m.art = Some(shot::landscape(p, 320, 320, 0));
            m.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "for scripts/film.py; takes a minute"]
    fn film_music() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let mut m = playing();
        let start = std::time::Instant::now();
        for i in 0..50u64 {
            let at = std::time::Duration::from_millis(i * 40);
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            shot::tab_as(&format!("film-music-{i:03}"), PanelId::Music, |p, area, hits| {
                m.art = Some(shot::landscape(p, 320, 320, 0));
                m.snap.as_mut().unwrap().updated_at_ms = now_ms();
                m.draw(p, area, hits);
            });
        }
    }
}
