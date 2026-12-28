use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetTickCount64;

use super::sources::{Picture, SECTIONS, Section};
use super::video::{self, Card, State};
use crate::i18n::{tr, trf};
use super::{News, Pick, choose, daily, look, screen_size};
use crate::calendar::dates::Day;
use crate::config::{Rgba, Theme};
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::preview::content::size_text;
use crate::render::image::upload_pbgra;
use crate::settings::edit::save_key;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 28.0;
const GAP: f32 = 8.0;
const ROWS: usize = 2;
const RADIUS: f32 = kit::CARD_R;
const RING: f32 = 2.5;
const WHEEL_STEP: f32 = 90.0;
const SWITCH: (f32, f32) = (30.0, 17.0);
const CHIP_H: f32 = 22.0;
const CHIP_PAD: f32 = 8.0;
const CHIP_PAD_MIN: f32 = 2.5;
const CHIP_TEXT: f32 = 11.5;
const CHIP_GAP: f32 = 2.0;
const FRESH_MS: u64 = 2 * 60 * 60_000;
const RETRY_MS: u64 = 20_000;

const GLYPH_CHECK: char = '\u{E73E}';
const GLYPH_EMPTY: char = '\u{E91B}';
const GLYPH_VIDEO: char = '\u{E714}';
const GLYPH_ADD: char = '\u{E710}';
const GLYPH_PLAY: char = '\u{E768}';
const GLYPH_PAUSE: char = '\u{E769}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_WARN: char = '\u{E7BA}';
const CAPTION_H: f32 = 38.0;
const EMPTY: Rgba = Rgba(0x22, 0x22, 0x26, 0xFF);
const SHADE: Rgba = Rgba(0x00, 0x00, 0x00, 0x8C);
const TROUBLE: Rgba = Rgba(0x14, 0x14, 0x16, 0xEE);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const WARN: Rgba = Rgba(0xFF, 0xB4, 0x5A, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum WallAction {
    Section(Section),
    Choose(Pick),
    ToggleDaily,
    Retry,
    Videos,
    PickVideo(String),
    RemoveVideo(String),
    GetFfmpeg,
    ToggleVideos,
}

#[derive(Default)]
struct Shelf {
    pictures: Vec<Picture>,
    looking: bool,
    looked: Option<(u64, i64, bool)>,
    scroll: f32,
}

#[derive(Default)]
struct Changes {
    running: Option<Pick>,
    next: Option<Pick>,
}

impl Changes {
    fn click(&mut self, pick: &Pick) -> Option<Pick> {
        if self.running.is_none() {
            self.running = Some(pick.clone());
            return self.running.clone();
        }
        self.next = (self.running.as_ref() != Some(pick)).then(|| pick.clone());
        None
    }

    fn done(&mut self) -> Option<Pick> {
        self.running = self.next.take();
        self.running.clone()
    }

    fn marked(&self) -> Option<&Pick> {
        self.next.as_ref().or(self.running.as_ref())
    }
}

#[derive(Default)]
pub struct WallPanel {
    shelves: HashMap<Section, Shelf>,
    section: Section,
    section_picked: bool,
    thumbs: HashMap<Pick, ID2D1Bitmap1>,
    current: Option<Pick>,
    changes: Changes,
    trouble: Option<String>,
    daily_at: Option<(u64, i64, Section)>,
    daily_running: bool,
    daily: Option<Section>,
    size: (u32, u32),
    open: Arc<AtomicBool>,
    videos: bool,
    video_thumbs: HashMap<String, ID2D1Bitmap1>,
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn stale(last: Option<(u64, i64, bool)>, now: u64, today: i64) -> bool {
    last.is_none_or(|(at, day, ok)| day != today || now.saturating_sub(at) >= if ok { FRESH_MS } else { RETRY_MS })
}

fn daily_due(last: Option<(u64, i64, Section)>, now: u64, today: i64, section: Section) -> bool {
    last.is_none_or(|(at, day, s)| day != today || s != section || now.saturating_sub(at) >= FRESH_MS)
}

fn cards(pictures: &[Picture]) -> Vec<Pick> {
    let mut out: Vec<Pick> = pictures.iter().map(|p| Pick::Picture(p.id.clone())).collect();
    out.insert(out.len().min(1), Pick::Yours);
    out
}

fn chip_fit(text: f32, n: usize, room: f32) -> (f32, f32) {
    let n = n as f32;
    let free = room - n * CHIP_GAP;
    let pad = ((free - text) / (2.0 * n)).clamp(CHIP_PAD_MIN, CHIP_PAD);
    (pad, CHIP_TEXT * ((free - 2.0 * n * pad) / text).clamp(0.5, 1.0))
}

fn card_rect(i: usize, area: RectF, scroll: f32) -> RectF {
    let h = (area.h - GAP * (ROWS - 1) as f32) / ROWS as f32;
    let w = (h * 16.0 / 9.0).round();
    let (col, row) = ((i / ROWS) as f32, (i % ROWS) as f32);
    RectF { x: area.x + col * (w + GAP) - scroll, y: area.y + row * (h + GAP), w, h }
}

fn video_rects(n: usize, area: RectF) -> Vec<RectF> {
    if n == 0 {
        return Vec::new();
    }
    let nf = n as f32;
    let room = (area.h - CAPTION_H).max(20.0);
    let w = ((area.w - GAP * (nf - 1.0)) / nf).min(room * 16.0 / 9.0).floor().max(1.0);
    let h = (w * 9.0 / 16.0).floor();
    let all = w * nf + GAP * (nf - 1.0);
    let x0 = area.x + ((area.w - all) / 2.0).max(0.0).floor();
    (0..n).map(|i| RectF { x: x0 + i as f32 * (w + GAP), y: area.y, w, h }).collect()
}

fn max_scroll(n: usize, area: RectF) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let last = card_rect(n - 1, area, 0.0);
    (last.x + last.w - area.x - area.w).max(0.0)
}

fn visible(r: RectF, view: RectF) -> Option<RectF> {
    let (x, right) = (r.x.max(view.x), (r.x + r.w).min(view.x + view.w));
    (right - x > 1.0).then_some(RectF { x, w: right - x, ..r })
}

impl WallPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn shelf(&mut self) -> &mut Shelf {
        self.shelves.entry(self.section).or_default()
    }

    fn draw_head(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let (sw, sh) = SWITCH;
        let (on, label, action) = if self.videos {
            (video::is_on(), tr("Play"), Action::Wall(WallAction::ToggleVideos))
        } else {
            (self.daily == Some(self.section), tr("Daily"), Action::Wall(WallAction::ToggleDaily))
        };
        let track = RectF { x: r.x + r.w - sw, y: r.y + (r.h - sh) / 2.0, w: sw, h: sh };
        kit::switch(p, track, on);
        let words_st = TextStyle { size: 11.5, weight: 600, color: if on { theme.text } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
        let dw = p.text_width(label, &words_st).ceil().max(36.0);
        let words = RectF { x: track.x - dw - 6.0, w: dw, ..r };
        p.text(label, words, &words_st);
        let both = RectF { x: words.x, w: r.x + r.w - words.x, ..r };
        hits.push(HitRegion { rect: both, action, drag: false });

        let st = TextStyle { size: CHIP_TEXT, weight: 600, align: Align::Center, ..TextStyle::default() };
        let film = tr("Video");
        let names: f32 = p.text_width(film, &st) + 1.0 + SECTIONS.iter().map(|(_, _, name)| p.text_width(tr(name), &st) + 1.0).sum::<f32>();
        let (pad, size) = chip_fit(names, SECTIONS.len() + 1, words.x - r.x);
        let st = TextStyle { size, ..st };
        let mut x = self.chip(p, r, r.x, (film, self.videos, false), (&st, pad), theme, hits, Action::Wall(WallAction::Videos));
        for (section, _, name) in SECTIONS {
            let look = (tr(name), !self.videos && section == self.section, self.daily == Some(section));
            x = self.chip(p, r, x, look, (&st, pad), theme, hits, Action::Wall(WallAction::Section(section)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(&self, p: &mut Painter, r: RectF, x: f32, (name, here, dot): (&str, bool, bool), (st, pad): (&TextStyle, f32), theme: &Theme, hits: &mut Vec<HitRegion>, action: Action) -> f32 {
        let w = p.text_width(name, st).ceil() + 2.0 * pad;
        let chip = RectF { x, y: r.y + (r.h - CHIP_H) / 2.0, w, h: CHIP_H };
        p.light_as(chip, CHIP_H / 2.0);
        if here {
            p.round_rect(chip, CHIP_H / 2.0, kit::fade(theme.accent, 0x38));
        }
        p.text(name, chip, &TextStyle { color: if here { theme.text } else { theme.subtext }, ..*st });
        if dot {
            p.circle(chip.x + chip.w - 4.0, chip.y + 5.0, 2.0, theme.accent);
        }
        hits.push(HitRegion { rect: RectF { w: w + CHIP_GAP, y: r.y, h: r.h, ..chip }, action, drag: false });
        x + w + CHIP_GAP
    }

    fn draw_trouble(&self, p: &mut Painter, r: RectF, words: &str) {
        let words = tr(words);
        let st = TextStyle { size: 12.0, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(words, &st).ceil() + 28.0).min(r.w);
        let pill = RectF { x: r.x + (r.w - w) / 2.0, y: r.y + r.h - 34.0, w, h: 26.0 };
        p.round_rect(pill, 13.0, TROUBLE);
        p.text(words, pill, &st);
    }

    fn draw_card(&self, p: &mut Painter, r: RectF, pick: &Pick, todays: bool, theme: &Theme) {
        let on = self.current.as_ref() == Some(pick);
        let inner = if on {
            p.round_rect(r, RADIUS, theme.accent);
            r.inset(RING)
        } else {
            r
        };
        let radius = if on { RADIUS - RING } else { RADIUS };
        match self.thumbs.get(pick) {
            Some(b) => p.image(b, inner, radius),
            None => {
                if on {
                    p.round_rect(inner, radius, EMPTY);
                }
                p.round_rect(inner, radius, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18));
                p.line_icon(LineIcon::Picture, inner, 22.0, theme.subtext);
            }
        }
        let name = match pick {
            Pick::Yours => Some(tr("Yours")),
            Pick::Picture(_) if todays => Some(tr("Today's")),
            Pick::Picture(_) | Pick::Film => None,
        };
        let small = TextStyle { size: 10.5, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
        if let Some(name) = name {
            let w = p.text_width(name, &small).ceil() + 14.0;
            let tag = RectF { x: r.x + 7.0, y: r.y + r.h - 25.0, w, h: 18.0 };
            p.round_rect(tag, 9.0, SHADE);
            p.text(name, tag, &small);
        }
        if on {
            let c = RectF { x: r.x + r.w - 25.0, y: r.y + 7.0, w: 18.0, h: 18.0 };
            p.round_rect(c, 9.0, SHADE);
            p.icon(GLYPH_CHECK, c, 9.5, WHITE);
        }
        if self.changes.marked() == Some(pick) {
            p.round_rect(r, RADIUS, SHADE);
            p.text(tr("Changing…"), r, &TextStyle { size: 12.0, ..small });
        }
    }

    fn draw_empty(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let mid = r.y + r.h / 2.0;
        let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        if self.shelves.get(&self.section).is_none_or(|s| s.looking) {
            p.text(tr("Getting today's pictures…"), RectF { y: mid - 10.0, h: 20.0, ..r }, &st);
            return;
        }
        let label = tr("Try again");
        let bw = kit::button_w(p, true, label).max(100.0);
        let b = RectF { x: r.x + r.w / 2.0 - bw / 2.0, y: mid - 15.0, w: bw, h: kit::BUTTON_H };
        kit::button(p, b, Some(LineIcon::Refresh), label);
        hits.push(HitRegion { rect: b, action: Action::Wall(WallAction::Retry), drag: false });
    }

    fn draw_videos(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let view = video::view();
        for (card, c) in view.cards.iter().zip(video_rects(view.cards.len(), r)) {
            self.draw_video_card(p, c, card, view.on, theme, hits);
        }
        if let Some(t) = &view.trouble {
            self.draw_trouble(p, r, t);
        }
    }

    fn draw_video_card(&self, p: &mut Painter, r: RectF, card: &Card, on: bool, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let has = card.film.is_some();
        match self.video_thumbs.get(&card.screen).filter(|_| has) {
            Some(b) => p.image(b, r, RADIUS),
            None => {
                p.round_rect(r, RADIUS, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18));
                p.icon(if has { GLYPH_VIDEO } else { GLYPH_ADD }, r, 20.0, theme.subtext);
            }
        }
        hits.push(HitRegion { rect: r, action: Action::Wall(WallAction::PickVideo(card.screen.clone())), drag: false });
        let small = TextStyle { size: 10.5, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(&card.label, &small).ceil() + 14.0).min(r.w - 14.0);
        let tag = RectF { x: r.x + 7.0, y: r.y + r.h - 25.0, w, h: 18.0 };
        p.round_rect(tag, 9.0, SHADE);
        p.text(&card.label, tag, &small);
        let badge = match card.state {
            Some(State::Failed) => Some(GLYPH_WARN),
            Some(State::Playing) if on => Some(GLYPH_PLAY),
            _ if has && card.progress.is_none() => Some(GLYPH_PAUSE),
            _ => None,
        };
        if let Some(g) = badge.filter(|_| card.state != Some(State::Starting) || !on) {
            let c = RectF { x: r.x + r.w - 25.0, y: r.y + 7.0, w: 18.0, h: 18.0 };
            p.round_rect(c, 9.0, SHADE);
            p.icon(g, c, 9.5, WHITE);
        }
        if has && (card.raw || card.progress.is_none()) {
            let x = RectF { x: r.x + 7.0, y: r.y + 7.0, w: 18.0, h: 18.0 };
            p.round_rect(x, 9.0, SHADE);
            p.icon(GLYPH_REMOVE, x, 8.5, WHITE);
            hits.push(HitRegion { rect: x.inset(-4.0), action: Action::Wall(WallAction::RemoveVideo(card.screen.clone())), drag: false });
        }
        let ready = card.progress.filter(|_| card.raw);
        if let Some(done) = ready {
            p.progress(RectF { x: r.x + 8.0, y: r.y + r.h - 4.0, w: (r.w - 16.0).max(1.0), h: 2.0 }, done, theme.accent);
        } else if let Some(done) = card.progress {
            p.round_rect(r, RADIUS, SHADE);
            let pct = (done * 100.0).round() as u32;
            p.text(&trf("Getting it ready… {}%", &[&pct]), RectF { y: r.y + r.h / 2.0 - 18.0, h: 20.0, ..r }, &TextStyle { size: 12.0, ..small });
            p.progress(RectF { x: r.x + 16.0, y: r.y + r.h / 2.0 + 8.0, w: (r.w - 32.0).max(1.0), h: 4.0 }, done, theme.accent);
        } else if let Some(t) = &card.trouble {
            p.round_rect(r, RADIUS, SHADE);
            let st = TextStyle { size: 11.5, weight: 600, color: WHITE, align: Align::Center, ellipsis: false, ..TextStyle::default() };
            p.text(t, r.inset(12.0), &st);
            if card.ffmpeg {
                hits.push(HitRegion { rect: r, action: Action::Wall(WallAction::GetFfmpeg), drag: false });
            }
        }
        let line = |y: f32, h: f32| RectF { x: r.x + 2.0, y, w: (r.w - 4.0).max(1.0), h };
        let name = card.film.clone().unwrap_or_else(|| tr("Choose a video").to_string());
        p.text(&name, line(r.y + r.h + 5.0, 16.0), &TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Left, ..TextStyle::default() });
        let mut info = format!("{} × {}", card.size.0, card.size.1);
        if let Some((before, after)) = card.shrunk.filter(|(b, a)| a < b) {
            info = format!("{info} · {} → {}", size_text(before), size_text(after));
        }
        if let Some(done) = ready {
            info = trf("Getting it ready… {}%", &[&((done * 100.0).round() as u32)]);
        }
        let still = match card.state {
            _ if !has || card.trouble.is_some() => None,
            _ if !on => Some(tr("Off: switch Play on to see it")),
            Some(State::Paused(why)) => why.text(),
            _ => None,
        };
        if let Some(why) = still {
            info = why.into();
        }
        let color = if card.trouble.is_some() { WARN } else { theme.subtext };
        p.text(&info, line(r.y + r.h + 21.0, 15.0), &TextStyle { size: 11.0, color, align: Align::Left, ..TextStyle::default() });
    }

    fn look(&mut self, ctx: &Ctx) {
        let today = Day::today().number();
        let shelf = self.shelf();
        let refresh = !shelf.looking && stale(shelf.looked, now_ms(), today);
        shelf.looking |= refresh;
        look(ctx.tx.clone(), self.section, refresh, self.open.clone());
    }

    fn see_to_daily(&mut self, ctx: &Ctx) {
        if video::is_on() && video::has_films() {
            return;
        }
        let Some(section) = ctx.cfg.wallpapers.section() else { return };
        self.start_daily(ctx, section);
    }

    fn start_daily(&mut self, ctx: &Ctx, section: Section) {
        let today = Day::today().number();
        if self.daily_running || !daily_due(self.daily_at, now_ms(), today, section) {
            return;
        }
        self.daily_running = true;
        self.daily_at = Some((now_ms(), today, section));
        daily(ctx.tx.clone(), section, screen_size());
    }

    fn toggle_daily(&mut self, ctx: &Ctx) {
        let on = self.daily != Some(self.section);
        let saved = save_key("wallpapers", "from", &format!("\"{}\"", self.section.name()))
            .and_then(|_| save_key("wallpapers", "daily", if on { "true" } else { "false" }));
        match saved {
            Ok(c) => {
                self.daily = c.wallpapers.section();
                if let Some(s) = self.daily {
                    self.daily_at = None;
                    self.start_daily(ctx, s);
                }
            }
            Err(e) => self.trouble = Some(e.to_string()),
        }
    }

    fn news(&mut self, n: &News, ctx: &Ctx) {
        match n {
            News::Pictures(s, p) => self.shelves.entry(*s).or_default().pictures = p.clone(),
            News::Current(c) => self.current = Some(c.clone()),
            News::Thumb(..) if !self.open.load(Ordering::Relaxed) => {}
            News::Thumb(pick, b) => match upload_pbgra(ctx.dev, b.w, b.h, &b.px) {
                Ok(bmp) => {
                    self.thumbs.insert(pick.clone(), bmp);
                }
                Err(e) => log::debug(&format!("wallpaper card failed: {e}")),
            },
            News::Looked(s, r) => {
                let shelf = self.shelves.entry(*s).or_default();
                shelf.looking = false;
                shelf.looked = Some((now_ms(), Day::today().number(), r.is_ok()));
                if *s == self.section {
                    self.trouble = r.clone().err();
                }
            }
            News::Changed(r) => {
                self.trouble = r.clone().err();
                if let Some(next) = self.changes.done() {
                    choose(ctx.tx.clone(), next, self.size);
                }
            }
            News::Daily(r) => {
                self.daily_running = false;
                if let Err(e) = r {
                    self.daily_at = None;
                    self.trouble = Some(e.clone());
                }
            }
        }
    }
}

impl Panel for WallPanel {
    fn id(&self) -> PanelId {
        PanelId::Wallpapers
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.open = Arc::new(AtomicBool::new(true));
        self.daily = ctx.cfg.wallpapers.section();
        if !self.section_picked {
            self.section = ctx.cfg.wallpapers.from;
        }
        self.size = screen_size();
        self.trouble = None;
        self.shelf().scroll = 0.0;
        self.look(ctx);
        if self.videos {
            video::ask_thumbs();
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.open.store(false, Ordering::Relaxed);
        self.thumbs = HashMap::new();
        self.video_thumbs = HashMap::new();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        self.draw_head(p, RectF { h: HEAD_H, y: area.y - 4.0, ..area }, &theme, hits);
        let strip = RectF { y: area.y + HEAD_H, h: area.h - HEAD_H, ..area };
        if self.videos {
            self.draw_videos(p, strip, &theme, hits);
            return;
        }
        let shelf = self.shelf();
        if shelf.pictures.is_empty() {
            self.draw_empty(p, strip, &theme, hits);
            if let Some(t) = &self.trouble {
                self.draw_trouble(p, strip, t);
            }
            return;
        }
        let cards = cards(&shelf.pictures);
        shelf.scroll = shelf.scroll.clamp(0.0, max_scroll(cards.len(), strip));
        crate::ui::scroll::report(strip, shelf.scroll, strip.w + max_scroll(cards.len(), strip), true, WHEEL_STEP);
        let scroll = shelf.scroll;
        p.push_clip(strip);
        for (i, pick) in cards.iter().enumerate() {
            let r = card_rect(i, strip, scroll);
            if let Some(seen) = visible(r, strip) {
                self.draw_card(p, r, pick, i == 0, &theme);
                hits.push(HitRegion { rect: seen, action: Action::Wall(WallAction::Choose(pick.clone())), drag: false });
            }
        }
        p.pop_clip();
        if let Some(t) = &self.trouble {
            self.draw_trouble(p, strip, t);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Wall(a) = a else { return false };
        match a {
            WallAction::Section(s) => {
                if *s == self.section && !self.videos {
                    return false;
                }
                self.videos = false;
                self.section = *s;
                self.section_picked = true;
                self.trouble = None;
                self.shelf().scroll = 0.0;
                self.look(ctx);
            }
            WallAction::Choose(pick) => {
                if self.changes.running.is_none() && self.current.as_ref() == Some(pick) {
                    return false;
                }
                self.trouble = None;
                video::make_way();
                if let Some(now) = self.changes.click(pick) {
                    choose(ctx.tx.clone(), now, self.size);
                }
            }
            WallAction::ToggleDaily => self.toggle_daily(ctx),
            WallAction::Retry => {
                self.shelf().looked = None;
                self.trouble = None;
                self.look(ctx);
            }
            WallAction::Videos => {
                if self.videos {
                    return false;
                }
                self.videos = true;
                self.trouble = None;
                video::ask_thumbs();
            }
            WallAction::PickVideo(screen) => video::pick(screen),
            WallAction::RemoveVideo(screen) => {
                video::remove(screen);
                self.video_thumbs.remove(screen);
            }
            WallAction::GetFfmpeg => video::get_ffmpeg(),
            WallAction::ToggleVideos => video::set_on(!video::is_on()),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Wallpaper(n) => {
                self.news(n, ctx);
                true
            }
            AppEvent::DailyWallpaper => {
                self.see_to_daily(ctx);
                false
            }
            AppEvent::Video(n) => {
                if let video::News::Thumb { screen, w, h, px } = n
                    && self.open.load(Ordering::Relaxed)
                {
                    match upload_pbgra(ctx.dev, *w, *h, px) {
                        Ok(b) => {
                            self.video_thumbs.insert(screen.clone(), b);
                        }
                        Err(e) => log::debug(&format!("video card failed: {e}")),
                    }
                }
                self.open.load(Ordering::Relaxed) && self.videos
            }
            _ => false,
        }
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.shelf().scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.shelf().scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RectF = RectF { x: 10.0, y: 40.0, w: 500.0, h: 168.0 };

    fn pics(n: usize) -> Vec<Picture> {
        (0..n).map(|i| Picture { id: format!("p{i}"), title: String::new() }).collect()
    }

    #[test]
    fn your_own_wallpaper_sits_under_the_newest() {
        let c = cards(&pics(3));
        assert_eq!((&c[0], &c[1], c.len()), (&Pick::Picture("p0".into()), &Pick::Yours, 4));
        assert_eq!(cards(&[]), [Pick::Yours]);
        let (a, b) = (card_rect(0, AREA, 0.0), card_rect(1, AREA, 0.0));
        assert!(a.x == b.x && b.y == a.y + a.h + GAP && b.y + b.h <= AREA.y + AREA.h + 0.01);
    }

    #[test]
    fn scrolling_ends_with_the_last_card_in_full_view() {
        let end = max_scroll(16, AREA);
        let last = card_rect(15, AREA, end);
        assert!((last.x + last.w - AREA.x - AREA.w).abs() < 0.01);
        assert_eq!((max_scroll(2, AREA), max_scroll(0, AREA)), (0.0, 0.0));
    }

    #[test]
    fn of_quick_clicks_the_last_one_wins() {
        let (a, b, c) = (Pick::Picture("a".into()), Pick::Picture("b".into()), Pick::Yours);
        let mut ch = Changes::default();
        assert_eq!(ch.click(&a), Some(a.clone()));
        assert_eq!((ch.click(&b), ch.click(&c)), (None, None));
        assert_eq!(ch.marked(), Some(&c));
        assert_eq!((ch.done(), ch.done()), (Some(c), None));
        ch.click(&a);
        ch.click(&b);
        ch.click(&a);
        assert_eq!((ch.marked().cloned(), ch.done()), (Some(a), None));
    }

    #[test]
    fn the_screens_cards_fit_side_by_side_with_their_captions() {
        let two = video_rects(2, AREA);
        assert_eq!(two.len(), 2);
        assert!(two.iter().all(|r| r.y == AREA.y && r.y + r.h + CAPTION_H <= AREA.y + AREA.h + 0.01));
        assert!(two[0].x >= AREA.x && two[1].x + two[1].w <= AREA.x + AREA.w + 0.01);
        assert!((two[1].x - (two[0].x + two[0].w) - GAP).abs() < 0.01);
        let one = video_rects(1, AREA)[0];
        assert!((one.x - AREA.x - (AREA.w - one.w) / 2.0).abs() <= 1.0);
        assert!(video_rects(0, AREA).is_empty());
    }

    #[test]
    fn half_hidden_cards_take_clicks_only_where_they_show() {
        let r = RectF { x: -50.0, y: 40.0, w: 100.0, h: 80.0 };
        assert_eq!(visible(r, AREA), Some(RectF { x: 10.0, w: 40.0, ..r }));
        assert_eq!(visible(RectF { x: 600.0, ..r }, AREA), None);
    }

    #[test]
    fn a_list_is_looked_up_again_in_time_and_on_a_new_day() {
        assert!(stale(None, 0, 7));
        assert!(!stale(Some((0, 7, true)), FRESH_MS - 1, 7) && stale(Some((0, 7, true)), FRESH_MS, 7));
        assert!(!stale(Some((0, 7, false)), RETRY_MS - 1, 7) && stale(Some((0, 7, false)), RETRY_MS, 7));
        assert!(stale(Some((0, 7, true)), 1, 8));
    }

    #[test]
    fn the_daily_picture_is_due_once_a_day_and_when_its_section_changes() {
        let last = Some((0, 7, Section::Calm));
        assert!(daily_due(None, 0, 7, Section::Calm) && !daily_due(last, 1, 7, Section::Calm));
        assert!(daily_due(last, 1, 8, Section::Calm) && daily_due(last, 1, 7, Section::Space));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_wallpapers() {
        use crate::ui::painter::shot;
        let mut w = WallPanel::new();
        w.shelf().pictures = pics(9);
        w.daily = Some(w.section);
        w.current = Some(Pick::Picture("p0".into()));
        shot::tab(PanelId::Wallpapers, |p, area, hits| {
            for (i, pick) in cards(&pics(9)).into_iter().enumerate() {
                let look = shot::landscape(p, 320, 180, i);
                w.thumbs.insert(pick, look);
            }
            w.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "a picture for the guide"]
    fn picture_wallpaper_videos() {
        use crate::ui::painter::shot;
        shot::speak();
        video::pretend(crate::i18n::samples::made_up("Lake.mp4"));
        let mut w = WallPanel::new();
        w.videos = true;
        shot::tab_as("tab-wallpapers-video", PanelId::Wallpapers, |p, area, hits| {
            let look = shot::landscape(p, 640, 360, 2);
            w.video_thumbs.insert("a".into(), look);
            w.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_wallpaper_video_words() {
        use crate::ui::painter::shot;
        shot::speak();
        let states = [("making", Some(0.42), None, true), ("covered", None, Some(video::Why::Covered), true), ("battery", None, Some(video::Why::Battery), true), ("full", None, Some(video::Why::Fullscreen), true), ("off", None, None, false)];
        for (name, making, why, on) in states {
            video::pretend(crate::i18n::samples::made_up("Lake.mp4"));
            video::pretend_still(making, why, on);
            let mut w = WallPanel::new();
            w.videos = true;
            shot::tab_as(&format!("video-{name}"), PanelId::Wallpapers, |p, area, hits| {
                let look = shot::landscape(p, 640, 360, 2);
                w.video_thumbs.insert("a".into(), look);
                w.draw(p, area, hits);
            });
        }
    }

    #[test]
    fn the_sections_stay_clear_of_the_switch_at_any_width() {
        for w in [464.0, 504.0, 528.0, 760.0] {
            let mut hits = Vec::new();
            crate::ui::painter::shot::take(&format!("wall-head-{w}"), w as u32, 28, |p| {
                let theme = p.theme.clone();
                WallPanel::new().draw_head(p, RectF { x: 0.0, y: 0.0, w, h: 28.0 }, &theme, &mut hits);
            });
            let daily = hits.iter().find(|h| h.action == Action::Wall(WallAction::ToggleDaily)).unwrap().rect;
            let sections: Vec<RectF> = hits.iter().filter(|h| matches!(h.action, Action::Wall(WallAction::Section(_)))).map(|h| h.rect).collect();
            assert_eq!(sections.len(), SECTIONS.len());
            assert!(sections.iter().all(|r| r.x + r.w <= daily.x), "{w}: {} > {}", sections.last().unwrap().x + sections.last().unwrap().w, daily.x);
        }
    }
}
