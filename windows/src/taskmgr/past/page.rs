use std::cell::Cell;

use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, TimeDelta, TimeZone, Timelike};
use windows::Foundation::Numerics::Vector2;

use super::chart::{COLS, DAY, HOUR, Span, Total, What};
use super::frame::{AppUse, Before, Fold, Frame, NONE};
use super::watch::{self, Ask, Reader, Seen, Then, Told};
use crate::calendar::dates::Day;
use crate::clipboard::panel::{clear_confirmed, tick_ms};
use crate::config::Rgba;
use crate::events::EventSender;
use crate::i18n::{decimal, percent, tr, trf};
use crate::layout::RectF;
use crate::settings::widgets::{self, Look, Pointer, WHITE, faint};
use crate::taskbar::clock::time_of;
use crate::taskmgr::apps::Column;
use crate::taskmgr::panel::{MIB, fmt_mem, fmt_rate, tint};
use crate::taskmgr::window::{CPU, DISK, DISK_FULL, Figure, GRAPHICS, MEMORY, NAME_LEAST, figures};
use crate::ui::app_icons;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const HEAT: Rgba = Rgba(0xFB, 0x92, 0x3C, 0xFF);
const DANGER: Rgba = Rgba(0xFF, 0x9A, 0x92, 0xFF);

const LENGTHS: [i64; 5] = [3 * HOUR, DAY, 7 * DAY, 30 * DAY, 365 * DAY];
const GAPS_IN: i64 = DAY;
const GAP_LEAST: i64 = 5 * 60;

const TITLE_Y: f32 = 20.0;
const CHARTS_Y: f32 = 88.0;
const BOTTOM: f32 = 16.0;
const GAP: f32 = 10.0;
const WORDS_W: f32 = 158.0;
const AXIS_H: f32 = 24.0;
const HEAD_H: f32 = 46.0;
const ROW_H: f32 = 30.0;
const ITEM_H: f32 = 46.0;
const LIST_W: f32 = 258.0;
const CHARTS_PART: f32 = 0.56;
const HOTTEST: f32 = 110.0;
const NOTCH: i64 = 8;

const TIME_W: f32 = 96.0;
const FULLS: [u8; 4] = [5, 10, 25, 50];

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Long(Option<usize>),
    Step(bool),
    Now,
    Plot,
    Moment(i64),
    Closer,
    Sort(Column),
    Of(bool),
    App(String),
    TurnOn,
    Clear,
}

struct Item {
    span: Span,
    name: &'static str,
    value: String,
    colour: Rgba,
    app: Option<String>,
}

#[derive(Default)]
struct Scroll {
    at: f32,
    view: Cell<Option<RectF>>,
    all: Cell<f32>,
}

impl Scroll {
    fn under(&self, at: Option<(f32, f32)>) -> bool {
        self.view.get().is_some_and(|r| at.is_some_and(|(x, y)| r.contains(x, y)))
    }

    fn longer(&self) -> bool {
        self.view.get().is_some_and(|r| self.all.get() > r.h)
    }

    fn clamp(&mut self) -> bool {
        let to = self.at.clamp(0.0, (self.all.get() - self.view.get().map_or(0.0, |r| r.h)).max(0.0));
        std::mem::replace(&mut self.at, to) != to
    }

    fn row(&self, view: RectF, i: usize, h: f32) -> Option<(RectF, RectF)> {
        let r = RectF { y: view.y + i as f32 * h - self.at, h, ..view };
        let top = r.y.max(view.y);
        let shown = RectF { y: top, h: (r.y + r.h).min(view.y + view.h) - top, ..r };
        (shown.h > 0.0).then_some((r, shown))
    }

    fn bar(&self, p: &mut Painter, view: RectF) {
        let all = self.all.get();
        if all > view.h {
            let h = (view.h * view.h / all).max(28.0);
            let y = view.y + (view.h - h) * (self.at / (all - view.h)).clamp(0.0, 1.0);
            p.round_rect(RectF { x: view.x + view.w - 5.0, y, w: 3.0, h }, 1.5, faint(0x50));
        }
    }
}

struct Row {
    name: String,
    path: Option<String>,
    time: String,
    cells: Vec<(String, f32, Rgba)>,
}

#[derive(Default)]
pub struct Past {
    reader: Option<Reader>,
    long: Option<usize>,
    to: Option<i64>,
    at: Option<i64>,
    of_moment: bool,
    app: Option<String>,
    asked: u64,
    seen: Option<Seen>,
    then: Option<Then>,
    sort: Column,
    pub on: bool,
    armed: Option<u64>,
    left: bool,
    plot: Cell<Option<RectF>>,
    rows: Scroll,
    list: Scroll,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Past {
    pub fn show(&mut self, tx: Option<&EventSender>) {
        match tx {
            Some(tx) => {
                self.on = watch::is_on();
                if self.reader.is_none() {
                    self.reader = Some(Reader::start(tx.clone()));
                }
                self.ask(now());
            }
            None => self.reader = None,
        }
    }

    pub fn reads(&self) -> bool {
        self.reader.is_some()
    }

    pub fn follows(&self) -> bool {
        self.to.is_none()
    }

    pub fn every(&self) -> u32 {
        (self.length() / COLS as i64 / 2).clamp(15, 300) as u32 * 1000
    }

    fn length(&self) -> i64 {
        match self.long {
            Some(i) => LENGTHS[i],
            None => self.seen.as_ref().map_or(0, |s| s.span.long()),
        }
    }

    fn span(&self, now: i64) -> Option<Span> {
        let to = self.to.unwrap_or(now);
        self.long.map(|i| Span { from: to - LENGTHS[i], to })
    }

    pub fn ask(&mut self, now: i64) {
        self.asked = Reader::number();
        if let Some(r) = &self.reader {
            r.ask(Ask::Span(self.span(now), self.app.clone(), self.asked));
        }
    }

    pub fn hear(&mut self, told: Told) {
        match told {
            Told::Seen(s) if s.number == self.asked => {
                if self.at.is_some_and(|at| !s.span.holds(at)) {
                    self.at = None;
                }
                self.seen = Some(*s);
                self.ask_then();
            }
            Told::Seen(_) => {}
            Told::Then(t) => {
                if self.meant().is_some_and(|(_, span)| span == t.span) {
                    self.then = Some(*t);
                }
            }
            Told::Cleared(whole) => {
                (self.left, self.seen, self.then, self.app) = (!whole, None, None, None);
                (self.at, self.to, self.of_moment) = (None, None, false);
                self.ask(now());
            }
        }
    }

    fn meant(&self) -> Option<(usize, Span)> {
        let s = self.seen.as_ref()?;
        let col = match self.at {
            Some(at) => s.span.col(at),
            None => s.drawn.cols.iter().rposition(Option::is_some)?,
        };
        Some((col, s.span.of_col(col)))
    }

    fn ask_then(&mut self) {
        match (self.meant(), &self.reader) {
            (Some((_, span)), Some(r)) => r.ask(Ask::Then(span)),
            (None, _) => self.then = None,
            _ => {}
        }
    }

    fn mean(&mut self, at: i64) {
        let was = self.meant();
        self.at = Some(at);
        if self.meant() != was {
            self.ask_then();
        }
    }

    pub fn drag(&mut self, x: f32) -> bool {
        let (Some(r), Some(s)) = (self.plot.get(), &self.seen) else { return false };
        let part = ((x - r.x) / r.w).clamp(0.0, 1.0);
        let at = middle(s.span.of_col(((part * COLS as f32) as usize).min(COLS - 1)));
        let was = (self.meant(), std::mem::replace(&mut self.of_moment, true));
        self.mean(at);
        (self.meant(), true) != was
    }

    pub fn in_plot(&self, at: (f32, f32)) -> bool {
        self.plot.get().is_some_and(|r| r.contains(at.0, at.1))
    }

    fn shift(&mut self, by: i64, now: i64) {
        let Some(long) = self.long.map(|i| LENGTHS[i]) else { return };
        let first = self.seen.as_ref().and_then(|s| s.first).unwrap_or(now);
        let to = (self.to.unwrap_or(now) + by).max((first + long / 2).min(now));
        let to = (to < now).then_some(to);
        if to != self.to {
            self.to = to;
            self.ask(now);
        }
    }

    fn lengthen(&mut self, to: Option<usize>, now: i64) {
        let meant = self.at.filter(|_| self.of_moment).and(self.meant()).map(|(_, span)| middle(span));
        self.long = to;
        match (to, meant) {
            (None, _) => self.to = None,
            (Some(i), Some(m)) => {
                let to = m + LENGTHS[i] / 2;
                (self.to, self.at) = ((to < now).then_some(to), Some(m));
            }
            _ => {}
        }
        (self.list.at, self.rows.at) = (0.0, 0.0);
        self.ask(now);
    }

    fn closer(&self) -> Option<usize> {
        let long = self.length();
        LENGTHS.iter().rposition(|l| *l < long)
    }

    fn choose(&mut self, app: Option<String>) {
        self.app = app;
        self.list.at = 0.0;
        self.ask(now());
    }

    pub fn back(&mut self) -> bool {
        if self.app.is_some() {
            self.choose(None);
        } else if self.of_moment {
            self.of_moment = false;
        } else {
            return false;
        }
        true
    }

    pub fn wheel(&mut self, notches: f32, at: Option<(f32, f32)>) {
        if self.list.under(at) || self.rows.under(at) {
            self.slide(-notches * ITEM_H * 1.5, at);
        } else {
            self.shift((-notches * (self.length() / NOTCH) as f32) as i64, now());
        }
    }

    pub fn slide(&mut self, by: f32, at: Option<(f32, f32)>) {
        for l in [&mut self.list, &mut self.rows] {
            if l.under(at) {
                l.at += by;
            }
        }
    }

    pub fn clamp_scroll(&mut self) -> bool {
        self.list.clamp() | self.rows.clamp()
    }

    pub fn step(&mut self, on: bool) {
        let (Some((col, _)), Some(s)) = (self.meant(), &self.seen) else { return };
        let to = if on { col + 1 } else { col.wrapping_sub(1) };
        self.of_moment = true;
        if to < COLS {
            let part = s.span.of_col(to);
            if part.from < now() {
                self.mean(middle(part));
            }
        } else {
            let long = self.length();
            self.shift(if on { long / 2 } else { -long / 2 }, now());
        }
    }

    pub fn end(&mut self, on: bool) {
        self.at = None;
        self.shift(if on { i64::MAX / 4 } else { i64::MIN / 4 }, now());
    }

    pub fn page(&mut self, on: bool) {
        let long = self.length();
        self.shift(if on { long } else { -long }, now());
    }

    pub fn press(&mut self, hit: Hit, x: f32) -> bool {
        match hit {
            Hit::Long(i) => self.lengthen(i, now()),
            Hit::Step(on) => self.page(on),
            Hit::Now => self.end(true),
            Hit::Plot => {
                self.drag(x);
            }
            Hit::Moment(at) => {
                self.of_moment = true;
                self.mean(at);
            }
            Hit::Closer => {
                self.at = self.meant().map(|(_, span)| middle(span));
                if let Some(i) = self.closer() {
                    self.lengthen(Some(i), now());
                }
            }
            Hit::Sort(c) => (self.sort, self.rows.at) = (c, 0.0),
            Hit::Of(moment) => (self.of_moment, self.rows.at) = (moment, 0.0),
            Hit::App(app) => {
                let again = self.app.as_ref() == Some(&app);
                self.choose((!again).then_some(app));
            }
            Hit::TurnOn => match crate::settings::edit::save_key("taskmgr", "history", &format!("\"{}\"", watch::again().name())) {
                Ok(_) => self.on = true,
                Err(e) => crate::log::debug(&format!("history: {e}")),
            },
            Hit::Clear if clear_confirmed(self.armed, tick_ms()) => {
                self.armed = None;
                if let Some(r) = &self.reader {
                    r.ask(Ask::Clear);
                }
            }
            Hit::Clear => {
                self.armed = Some(tick_ms());
                return true;
            }
        }
        false
    }

    fn items(&self) -> Vec<Item> {
        let Some(s) = &self.seen else { return Vec::new() };
        let mut all: Vec<Item> = s
            .drawn
            .moments
            .iter()
            .zip(&s.names)
            .filter(|(_, app)| self.app.is_none() || **app == self.app)
            .map(|(m, app)| {
                let heat = matches!(m.what, What::CpuHeat | What::GpuHeat);
                let value = if heat { format!("{} °C", m.most) } else { percent(m.most) };
                let (name, colour) = match m.what {
                    What::Cpu => (k!("Processor"), CPU),
                    What::Gpu => (k!("Graphics card"), GRAPHICS),
                    What::Memory => (k!("Memory"), MEMORY),
                    What::CpuHeat => (k!("Processor"), HEAT),
                    What::GpuHeat => (k!("Graphics card"), HEAT),
                };
                Item { span: m.span, name, value, colour, app: app.clone() }
            })
            .collect();
        if s.span.long() <= GAPS_IN && self.app.is_none() {
            let gaps = s.drawn.gaps.iter().filter(|g| g.span.long() >= GAP_LEAST);
            all.extend(gaps.map(|g| Item { span: g.span, name: nothing(g.why), value: String::new(), colour: faint(0x60), app: None }));
        }
        all.sort_by_key(|i| std::cmp::Reverse(i.span.from));
        all
    }

    pub fn draw(&self, p: &mut Painter, ptr: &Pointer, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        self.plot.set(None);
        self.list.view.set(None);
        self.rows.view.set(None);
        let title = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
        let left = self.draw_ways(p, ptr, a, hits);
        p.text(tr("History"), RectF { x: a.x, y: TITLE_Y, w: left - a.x - 12.0, h: 38.0 }, &title);
        let Some(s) = &self.seen else { return };
        if s.first.is_none() {
            self.draw_none(p, ptr, a, hits);
            return;
        }
        let small = TextStyle { size: 12.5, color: faint(0xA8), ..TextStyle::default() };
        let line = RectF { x: a.x, y: TITLE_Y + 38.0, w: a.w, h: 20.0 };
        let words = stretch(s.span);
        p.text(&words, line, &small);
        if let Some(app) = &self.app {
            let st = TextStyle { size: 12.5, weight: 600, color: WHITE, ..TextStyle::default() };
            let x = a.x + p.text_width(&words, &small).ceil() + 12.0;
            let w = (p.text_width(app, &st).ceil() + 40.0).min(a.x + a.w - x);
            let r = RectF { x, y: line.y - 1.0, w, h: 22.0 };
            let c = p.theme.accent;
            p.round_rect(r, 11.0, Rgba(c.0, c.1, c.2, if ptr.look(r) == Look::Idle { 0x38 } else { 0x58 }));
            p.text(app, RectF { x: r.x + 12.0, w: r.w - 38.0, ..r }, &st);
            p.icon('\u{E711}', RectF { x: r.x + r.w - 24.0, w: 16.0, ..r }, 9.0, WHITE);
            hits.push((r, Hit::App(app.clone())));
        }
        let room = a.h - CHARTS_Y - BOTTOM - GAP;
        let charts = RectF { y: CHARTS_Y, h: (room * CHARTS_PART).round(), ..a };
        self.draw_charts(p, charts, s, hits);
        let below = RectF { y: charts.y + charts.h + GAP, h: room - charts.h, ..a };
        self.draw_apps(p, ptr, RectF { w: a.w - LIST_W - GAP, ..below }, s, hits);
        self.draw_items(p, ptr, RectF { x: a.x + a.w - LIST_W, w: LIST_W, ..below }, hits);
    }

    fn draw_ways(&self, p: &mut Painter, ptr: &Pointer, a: RectF, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        let three = trf("{} h", &[&(LENGTHS[0] / HOUR)]);
        let labels = [three.as_str(), tr("Day"), tr("Week"), tr("Month"), tr("Year"), tr("All")];
        let cy = TITLE_Y + 19.0;
        let mut x = a.x + a.w - widgets::segments_width(p, &labels);
        let segments = widgets::segments(p, ptr, x, cy, &labels, Some(self.long.unwrap_or(LENGTHS.len())));
        hits.extend(segments.into_iter().enumerate().map(|(i, r)| (r, Hit::Long((i < LENGTHS.len()).then_some(i)))));
        x -= 12.0;
        let now = self.to.is_none();
        let first = self.long.is_none() || self.seen.as_ref().is_some_and(|s| s.first.is_none_or(|f| f >= s.span.from));
        let st = TextStyle { size: 13.0, color: faint(if now { 0x60 } else { 0xFF }), align: Align::Center, ..TextStyle::default() };
        let words = p.text_width(tr("Now"), &st).ceil() + 24.0;
        for (w, hit, off) in [(32.0, Hit::Step(true), now), (words, Hit::Now, now), (32.0, Hit::Step(false), first)] {
            x -= w;
            let r = RectF { x, y: cy - 16.0, w, h: 32.0 };
            let ptr = if off { Pointer::default() } else { *ptr };
            widgets::button_in(p, &ptr, r, "");
            match hit {
                Hit::Now => p.text(tr("Now"), r, &st),
                Hit::Step(on) => p.icon(if on { '\u{E76C}' } else { '\u{E76B}' }, r, 11.0, faint(if off { 0x50 } else { 0xE0 })),
                _ => {}
            }
            if !off {
                hits.push((r, hit));
            }
            x -= 4.0;
        }
        x
    }

    fn draw_none(&self, p: &mut Painter, ptr: &Pointer, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let y = a.h * 0.42;
        let st = TextStyle { size: 15.0, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
        let small = TextStyle { size: 13.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() };
        let (title, words) = if self.on {
            (tr("It has only just begun"), tr("What the PC is busy with is noted from now on. The first minutes show here soon."))
        } else {
            (tr("Nothing is noted"), tr("When it is on, you can go back and see what the PC was busy with, and which apps it was."))
        };
        p.text(title, RectF { y, h: 24.0, ..a }, &st);
        p.text(words, RectF { y: y + 26.0, h: 22.0, ..a }, &small);
        if !self.on {
            let w = p.text_width(tr("Turn it on"), &small).ceil() + 44.0;
            let r = RectF { x: a.x + (a.w - w) / 2.0, y: y + 62.0, w, h: 34.0 };
            widgets::main_button(p, ptr, r, tr("Turn it on"));
            hits.push((r, Hit::TurnOn));
        }
    }

    fn draw_charts(&self, p: &mut Painter, a: RectF, s: &Seen, hits: &mut Vec<(RectF, Hit)>) {
        widgets::card(p, a);
        let plot = RectF { x: a.x + WORDS_W, y: a.y + 8.0, w: a.w - WORDS_W - 14.0, h: a.h - 8.0 - AXIS_H };
        self.plot.set(Some(plot));
        hits.push((plot, Hit::Plot));
        let x_of = |at: i64| plot.x + s.span.part(at).clamp(0.0, 1.0) * plot.w;

        let meant = self.meant().filter(|_| self.of_moment);
        let pill = TextStyle { size: 11.5, weight: 600, color: Rgba(0x1C, 0x1C, 0x1E, 0xFF), align: Align::Center, ..TextStyle::default() };
        let mark = meant.map(|(_, span)| {
            let x = (x_of(span.from) + x_of(span.to)) / 2.0;
            let words = match s.span.long() {
                l if l <= 2 * DAY => clock(span.from),
                l if l <= 8 * DAY => short(span.from),
                _ => local(middle(span)).map(|t| date(t.date(), "d MMM")).unwrap_or_default(),
            };
            let w = p.text_width(&words, &pill).ceil() + 14.0;
            (x, RectF { x: (x - w / 2.0).clamp(plot.x, plot.x + plot.w - w), y: plot.y + plot.h + 2.0, w, h: AXIS_H - 6.0 }, words)
        });

        let small = TextStyle { size: 11.5, color: faint(0x90), align: Align::Center, ..TextStyle::default() };
        let mut free = f32::MIN;
        for (at, words) in ticks(s.span) {
            let x = x_of(at);
            p.round_rect(RectF { x, y: plot.y, w: 1.0, h: plot.h }, 0.0, faint(0x0C));
            let w = p.text_width(&words, &small).ceil() + 8.0;
            let r = RectF { x: x - w / 2.0, y: plot.y + plot.h + 2.0, w, h: AXIS_H - 6.0 };
            let covered = mark.as_ref().is_some_and(|(_, m, _)| r.x < m.x + m.w && r.x + r.w > m.x);
            if r.x >= free && r.x + r.w <= a.x + a.w - 4.0 && !covered {
                p.text(&words, r, &small);
                free = r.x + r.w;
            }
        }

        for g in &s.drawn.gaps {
            let r = RectF { x: x_of(g.span.from), w: x_of(g.span.to) - x_of(g.span.from), ..plot };
            if r.w >= 2.0 {
                hatch(p, r);
            }
        }

        let cols = s.own.as_ref().filter(|(name, _)| self.app.as_ref() == Some(name)).map_or(&s.drawn.cols, |(_, cols)| cols);
        let here = match meant {
            Some((col, _)) => cols[col].clone(),
            None => average(cols),
        };
        let strips = strips(cols);
        let h = plot.h / strips.len() as f32;
        for (i, strip) in strips.iter().enumerate() {
            let r = RectF { y: plot.y + i as f32 * h, h, ..plot };
            let chart = RectF { y: r.y + 6.0, h: h - 7.0, ..r };
            if i > 0 {
                p.round_rect(RectF { x: a.x + 14.0, y: r.y, w: a.w - 28.0, h: 1.0 }, 0.0, faint(0x12));
            }
            strip.draw(p, chart, cols);
            strip.words(p, RectF { x: a.x + 14.0, y: r.y, w: WORDS_W - 24.0, h }, here.as_ref(), meant.is_none());
        }
        if meant.is_none() {
            p.text(tr("On average"), RectF { x: a.x + 14.0, y: plot.y + plot.h + 2.0, w: WORDS_W - 24.0, h: AXIS_H - 6.0 }, &TextStyle { align: Align::Left, ..small.clone() });
        }

        let why = TextStyle { size: 12.0, color: faint(0xC8), align: Align::Center, ..TextStyle::default() };
        for g in &s.drawn.gaps {
            let (from, to) = (x_of(g.span.from), x_of(g.span.to));
            let w = p.text_width(tr(nothing(g.why)), &why).ceil() + 14.0;
            if to - from >= w + 6.0 {
                let r = RectF { x: (from + to - w) / 2.0, y: plot.y + plot.h / 2.0 - 11.0, w, h: 22.0 };
                p.round_rect(r, 11.0, Rgba(0x2B, 0x2B, 0x2B, 0xE8));
                p.text(tr(nothing(g.why)), r, &why);
            }
        }

        if let Some((x, r, words)) = mark {
            p.round_rect(RectF { x: x - 0.75, y: plot.y, w: 1.5, h: plot.h }, 0.0, faint(0xD8));
            p.round_rect(r, r.h / 2.0, faint(0xF0));
            p.text(&words, r, &pill);
        }
    }

    fn apart(&self, s: &Seen) -> bool {
        if self.of_moment {
            return self.then.as_ref().is_none_or(|t| t.apps.iter().all(|b| b.took.disk == 0 || b.took.wrote.is_some()));
        }
        let (disk, untold) = s.takers.iter().fold((0, 0), |(d, u), t| (d + t.took.disk, u + t.took.untold));
        disk == 0 || untold < disk
    }

    fn table(&self, s: &Seen, figures: &[Figure]) -> Vec<Row> {
        if self.of_moment {
            let Some(t) = &self.then else { return Vec::new() };
            let mut all: Vec<_> = t.apps.iter().collect();
            let gpu = |a: &AppUse| if a.gpu == NONE { 0 } else { a.gpu };
            match self.sort {
                Column::Name => all.sort_by_key(|b| b.name.to_lowercase()),
                Column::Cpu => all.sort_by_key(|b| std::cmp::Reverse(b.took.cpu)),
                Column::Memory => all.sort_by_key(|b| std::cmp::Reverse(b.took.mem)),
                Column::Gpu => all.sort_by_key(|b| std::cmp::Reverse(gpu(&b.took))),
                Column::Disk => all.sort_by_key(|b| std::cmp::Reverse(b.took.disk)),
                Column::Read => all.sort_by_key(|b| std::cmp::Reverse(read(b.took.disk, b.took.wrote))),
                Column::Written => all.sort_by_key(|b| std::cmp::Reverse(b.took.wrote)),
            }
            return all.into_iter().map(|b| Row { name: b.name.clone(), path: b.path.clone(), time: String::new(), cells: figures.iter().map(|f| figure(&b.took, f.column, t.memory)).collect() }).collect();
        }
        let mut all: Vec<_> = s.takers.iter().collect();
        match self.sort {
            Column::Name => all.sort_by_key(|b| b.name.to_lowercase()),
            Column::Cpu => all.sort_by(|a, b| b.took.cpu.total_cmp(&a.took.cpu)),
            Column::Memory => all.sort_by_key(|b| std::cmp::Reverse(b.took.mem)),
            Column::Gpu => all.sort_by(|a, b| b.took.gpu.total_cmp(&a.took.gpu)),
            Column::Disk => all.sort_by_key(|b| std::cmp::Reverse(b.took.disk)),
            Column::Read => all.sort_by_key(|b| std::cmp::Reverse(b.took.read())),
            Column::Written => all.sort_by_key(|b| std::cmp::Reverse(b.took.wrote)),
        }
        let most = |of: fn(&Total) -> u64| all.iter().map(|t| of(&t.took)).max().unwrap_or(0).max(1) as f32;
        let (mem, disk) = (most(|t| t.mem), most(|t| t.disk));
        let way = most(|t| t.read().max(t.wrote));
        let share = |v: f64, all: f64, c| {
            let part = if all > 0.0 { v / all } else { 0.0 };
            (percent(decimal(part * 100.0, 1)), part as f32, c)
        };
        let cell = |t: &Total, by: Column| match by {
            Column::Cpu => share(t.cpu, s.all.0, CPU),
            Column::Gpu => share(t.gpu, s.all.1, GRAPHICS),
            Column::Memory => (fmt_mem(t.mem * MIB), t.mem as f32 / mem * 0.4, MEMORY),
            Column::Read | Column::Written if t.untold > 0 && t.untold == t.disk => ("\u{2013}".into(), 0.0, DISK),
            Column::Read => (moved(t.read()), t.read() as f32 / way * 0.4, DISK),
            Column::Written => (moved(t.wrote), t.wrote as f32 / way * 0.4, DISK),
            _ => (moved(t.disk), t.disk as f32 / disk * 0.4, DISK),
        };
        all.into_iter().map(|t| Row { name: t.name.clone(), path: t.path.clone(), time: lasted(t.took.seen as i64), cells: figures.iter().map(|f| cell(&t.took, f.column)).collect() }).collect()
    }

    fn draw_apps(&self, p: &mut Painter, ptr: &Pointer, a: RectF, s: &Seen, hits: &mut Vec<(RectF, Hit)>) {
        widgets::card(p, a);
        let Some((_, span)) = self.meant() else { return };
        let cy = a.y + HEAD_H / 2.0;
        let labels = [tr("In all"), tr("This moment")];
        let mut right = a.x + a.w - 12.0 - widgets::segments_width(p, &labels);
        let segments = widgets::segments(p, ptr, right, cy, &labels, Some(usize::from(self.of_moment)));
        hits.extend(segments.into_iter().enumerate().map(|(i, r)| (r, Hit::Of(i == 1))));
        right -= 8.0;
        let head = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
        let small = TextStyle { size: 12.0, color: faint(0xA0), ..TextStyle::default() };
        let title = if self.of_moment { moment(span) } else { tr("What took the most").into() };
        if self.of_moment && self.closer().is_some() {
            let words = tr("Look closer");
            let room = right - a.x - 16.0 - p.text_width(&title, &head).ceil() - 12.0;
            let w = widgets::button_w(p, words);
            let r = if w <= room { RectF { x: right - w, y: cy - 16.0, w, h: 32.0 } } else { RectF { x: right - 32.0, y: cy - 16.0, w: 32.0, h: 32.0 } };
            widgets::button_in(p, ptr, r, if w <= room { words } else { "" });
            if w > room {
                p.icon('\u{E8A3}', r, 13.0, faint(0xE0));
            }
            hits.push((r, Hit::Closer));
            right = r.x - 8.0;
        }
        let line = RectF { x: a.x + 16.0, y: a.y + 5.0, w: right - a.x - 16.0, h: 20.0 };
        p.text(&title, line, &head);
        let then = self.then.as_ref();
        let figures = figures(a.w, self.apart(s));
        let below = if !self.of_moment {
            let untold: u64 = s.takers.iter().map(|t| t.took.untold).sum();
            let apart = figures.iter().any(|f| f.column == Column::Read);
            match apart {
                false => tr("Share of all the work; memory on average, disk read and written together").to_string(),
                true if untold == 0 => tr("Share of all the work; memory on average").to_string(),
                true => format!("{} \u{00B7} {}", tr("Share of all the work; memory on average"), trf("read or written, not noted which: {}", &[&moved(untold)])),
            }
        } else if let Some(f) = then.and_then(|t| t.frame.as_ref()) {
            let kb = |v: u32| fmt_rate(u64::from(v) * 1024);
            let disk = f.wrote.map_or_else(|| kb(f.disk), |w| trf("{} read, {} written", &[&kb(f.disk.saturating_sub(w)), &kb(w)]));
            let net = format!("\u{2193} {} \u{2191} {}", kb(f.down), kb(f.up));
            let whole = format!("{}: {disk} \u{00B7} {}: {net}", tr("Disk"), tr("Network"));
            if p.text_width(&whole, &small) < line.w { whole } else { format!("{disk} \u{00B7} {net}") }
        } else {
            String::new()
        };
        p.text(&below, RectF { y: a.y + 24.0, h: 17.0, ..line }, &crate::ui::kit::fitting(p, &below, small, line.w, 10.5));

        let names = RectF { x: a.x, y: a.y + HEAD_H, w: a.w - figures.iter().map(|f| f.w).sum::<f32>(), h: 24.0 };
        let list = RectF { y: names.y + names.h, h: a.h - HEAD_H - names.h - 4.0, ..a };
        let rows = self.table(s, &figures);
        self.rows.view.set(Some(list));
        self.rows.all.set(rows.len() as f32 * ROW_H);
        if rows.is_empty() {
            if self.of_moment && then.is_none() {
                return;
            }
            let why = s.drawn.gaps.iter().find(|g| g.span.from < span.to && g.span.to > span.from).map_or(Before::Unknown, |g| g.why);
            let st = TextStyle { size: 13.5, color: faint(0xA0), align: Align::Center, ..TextStyle::default() };
            p.text(tr(nothing(why)), list, &st);
            return;
        }
        let accent = p.theme.accent;
        let title = |on: bool, align| TextStyle { size: 12.0, weight: if on { 600 } else { 400 }, color: if on { accent } else { faint(0xA8) }, align, ..TextStyle::default() };
        let timed = !self.of_moment && names.w - TIME_W >= NAME_LEAST;
        let names_w = names.w - if timed { TIME_W } else { 0.0 };
        p.text(tr("Name"), RectF { x: names.x + 16.0, w: names_w - 20.0, ..names }, &title(self.sort == Column::Name, Align::Left));
        hits.push((names, Hit::Sort(Column::Name)));
        if timed {
            p.text(tr("Busy for"), RectF { x: names.x + names_w, w: TIME_W - 12.0, ..names }, &title(false, Align::Right));
        }
        let mut x = names.x + names.w;
        for f in &figures {
            let r = RectF { x, w: f.w, ..names };
            p.text(tr(f.name), RectF { w: r.w - 12.0, ..r }, &title(self.sort == f.column, Align::Right));
            hits.push((r, Hit::Sort(f.column)));
            x += f.w;
        }
        let name = TextStyle { size: 13.5, color: WHITE, ..TextStyle::default() };
        let value = |quiet: bool| TextStyle { size: 13.0, color: faint(if quiet { 0x9C } else { 0xFF }), align: Align::Right, ..TextStyle::default() };
        p.push_clip(list);
        for (i, row) in rows.into_iter().enumerate() {
            let Some((r, shown)) = self.rows.row(list, i, ROW_H) else { continue };
            let on = self.app.as_ref() == Some(&row.name);
            if on {
                p.round_rect(r, 0.0, Rgba(accent.0, accent.1, accent.2, 0x30));
                p.round_rect(RectF { w: 3.0, ..r }, 0.0, accent);
            } else if ptr.look(shown) != Look::Idle {
                p.round_rect(r, 0.0, faint(0x08));
            }
            let icon = RectF { x: r.x + 14.0, y: r.y + (r.h - 20.0) / 2.0, w: 20.0, h: 20.0 };
            match row.path.as_deref().and_then(app_icons::get) {
                Some(bmp) => p.image(&bmp, icon, 4.0),
                None => p.line_icon(LineIcon::Apps, icon, 16.0, faint(0x90)),
            }
            p.text(&row.name, RectF { x: r.x + 44.0, w: names_w - 50.0, ..r }, &name);
            if timed {
                p.text(&row.time, RectF { x: names.x + names_w, w: TIME_W - 12.0, ..r }, &value(true));
            }
            let mut x = names.x + names.w;
            for (f, (words, part, colour)) in figures.iter().zip(row.cells) {
                let cell = RectF { x, w: f.w, ..r };
                p.round_rect(cell, 0.0, tint(colour, part));
                p.text(&words, RectF { w: cell.w - 12.0, ..cell }, &value(part < 0.0005));
                x += f.w;
            }
            hits.push((shown, Hit::App(row.name)));
        }
        p.pop_clip();
        if self.rows.longer() {
            self.rows.bar(p, list);
        }
    }

    fn draw_items(&self, p: &mut Painter, ptr: &Pointer, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        widgets::card(p, a);
        let head = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
        p.text(tr("What stood out"), RectF { x: a.x + 16.0, y: a.y + 8.0, w: a.w - 28.0, h: 22.0 }, &head);
        let view = RectF { y: a.y + 36.0, h: a.h - 40.0, ..a };
        let items = self.items();
        self.list.view.set(Some(view));
        self.list.all.set(items.len() as f32 * ITEM_H);
        if items.is_empty() {
            let st = TextStyle { size: 13.0, color: faint(0xA0), align: Align::Center, ..TextStyle::default() };
            p.text(tr("Nothing did"), RectF { h: view.h.min(120.0), ..view }, &st);
            return;
        }
        let name = TextStyle { size: 13.0, color: WHITE, ..TextStyle::default() };
        let small = TextStyle { size: 12.0, color: faint(0xA0), ..TextStyle::default() };
        let within = self.seen.as_ref().map(|s| s.span).unwrap_or_default();
        p.push_clip(view);
        for (i, item) in items.iter().enumerate() {
            let Some((r, shown)) = self.list.row(view, i, ITEM_H) else { continue };
            let (from, to) = (item.span.from.max(within.from), item.span.to.min(within.to));
            if ptr.look(shown) != Look::Idle {
                p.round_rect(RectF { x: r.x + 6.0, w: r.w - 12.0, ..r }, 5.0, faint(0x0A));
            }
            p.round_rect(RectF { x: r.x + 14.0, y: r.y + 9.0, w: 3.0, h: r.h - 18.0 }, 1.5, item.colour);
            let line = RectF { x: r.x + 26.0, y: r.y + 5.0, w: r.w - 42.0, h: 19.0 };
            let vw = p.text_width(&item.value, &name).ceil() + 1.0;
            p.text(tr(item.name), RectF { w: line.w - vw - 6.0, ..line }, &name);
            p.text(&item.value, line, &TextStyle { weight: 600, align: Align::Right, color: item.colour, ..name.clone() });
            let when = if within.long() <= DAY { clock(item.span.from) } else { short(item.span.from) };
            let mut words = format!("{when} \u{00B7} {}", lasted(item.span.long()));
            if let Some(app) = &item.app {
                words = format!("{words} \u{00B7} {app}");
            }
            p.text(&words, RectF { y: r.y + 23.0, h: 17.0, ..line }, &small);
            hits.push((shown, Hit::Moment((from + to) / 2)));
        }
        p.pop_clip();
        self.list.bar(p, view);
    }

    pub fn draw_side(&self, p: &mut Painter, ptr: &Pointer, a: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let Some((first, s)) = self.seen.as_ref().and_then(|s| Some((s.first?, s))) else { return };
        let small = TextStyle { size: 12.0, color: faint(0x9A), ..TextStyle::default() };
        let b = RectF { y: a.y + a.h - 30.0, h: 30.0, ..a };
        if clear_confirmed(self.armed, tick_ms()) {
            p.round_rect(b, widgets::R_CONTROL, Rgba(0xC4, 0x2B, 0x1C, 0x50));
            p.text(tr("Delete it?"), b, &TextStyle { size: 13.0, weight: 600, color: DANGER, align: Align::Center, ..TextStyle::default() });
        } else {
            widgets::button_in(p, ptr, b, tr("Delete the history"));
        }
        hits.push((b, Hit::Clear));
        let since = local(first).map(|t| date(t.date(), "d MMMM yyyy")).unwrap_or_default();
        let mb = (s.size as f64 / MIB as f64).ceil().max(1.0) as u64;
        let mut lines = vec![trf("Noted since {}", &[&since]), format!("{} \u{00B7} {}", tr("Stays on this PC"), trf("{} MB", &[&mb]))];
        if !self.on {
            lines.push(tr("Nothing is noted now").into());
        }
        if self.left {
            lines.push(tr("Not all of it could be deleted").into());
        }
        let mut y = b.y - 8.0 - lines.len() as f32 * 18.0;
        if !self.on {
            let on = RectF { y: y - 38.0, h: 30.0, ..a };
            widgets::button_in(p, ptr, on, tr("Turn it on"));
            hits.push((on, Hit::TurnOn));
        }
        for words in lines {
            p.text(&words, RectF { x: a.x + 2.0, y, w: a.w, h: 18.0 }, &small);
            y += 18.0;
        }
    }
}

fn middle(s: Span) -> i64 {
    s.from + s.long() / 2
}

fn average(cols: &[Option<Frame>]) -> Option<Frame> {
    let mut all = Fold::default();
    cols.iter().flatten().for_each(|c| all.add(c));
    let mut one = all.done(1)?;
    if apart(cols) {
        let mut told = Fold::default();
        cols.iter().flatten().filter(|c| c.wrote.is_some()).for_each(|c| told.add(c));
        if let Some(t) = told.done(1) {
            (one.disk, one.wrote) = (t.disk, t.wrote);
        }
    }
    Some(one)
}

fn apart(cols: &[Option<Frame>]) -> bool {
    let sum = |told: bool| cols.iter().flatten().filter(|c| c.wrote.is_some() == told).map(|c| u64::from(c.disk)).sum::<u64>();
    sum(true) >= sum(false)
}

fn nothing(why: Before) -> &'static str {
    match why {
        Before::Slept => k!("Asleep"),
        Before::Off => k!("Switched off"),
        Before::Going | Before::Unknown => k!("Nothing noted"),
    }
}

struct Strip {
    name: &'static str,
    colour: Rgba,
    mean: Box<dyn Fn(&Frame) -> Option<f32>>,
    top: Box<dyn Fn(&Frame) -> Option<f32>>,
    say: Box<dyn Fn(&Frame) -> Option<String>>,
    most: String,
    hot: bool,
    also: Option<(Rgba, Box<dyn Fn(&Frame) -> Option<f32>>)>,
}

fn part(v: u8, full: u8) -> Option<f32> {
    (v != NONE).then(|| f32::from(v.min(full)) / f32::from(full))
}

fn heat(v: u8) -> Option<f32> {
    (v != NONE).then(|| f32::from(v) / HOTTEST)
}

fn strips(cols: &[Option<Frame>]) -> Vec<Strip> {
    let most = |of: fn(&Frame) -> u8| cols.iter().flatten().map(of).filter(|v| *v != NONE).max();
    let own = cols.iter().flatten().any(|f| !f.apps.is_empty());
    let share = |name, colour, mean: fn(&Frame) -> u8, top: fn(&Frame) -> u8, most: u8| {
        let full = if own { FULLS.into_iter().find(|f| *f >= most).unwrap_or(100) } else { 100 };
        let say = move |f: &Frame| match f.apps.first() {
            Some(a) if name == "Processor" => Some(percent(decimal(f64::from(a.cpu) / 10.0, 1))),
            Some(a) if name == "Memory" => Some(fmt_mem(u64::from(a.mem) * MIB)),
            _ => (mean(f) != NONE).then(|| percent(mean(f))),
        };
        let highest = cols.iter().flatten().max_by_key(|f| f.apps.first().map_or(0, |a| if name == "Memory" { a.mem } else { a.cpu.into() }));
        let most = highest.filter(|_| own && name != "Graphics card").and_then(&say).unwrap_or_else(|| percent(most));
        Strip { name, colour, mean: Box::new(move |f| part(mean(f), full)), top: Box::new(move |f| part(top(f), full)), say: Box::new(say), most, also: None, hot: false }
    };
    let mut out = vec![share(k!("Processor"), CPU, |f| f.cpu, |f| f.cpu_top, most(|f| f.cpu_top).unwrap_or(0))];
    if let Some(m) = most(|f| f.gpu_top) {
        out.push(share(k!("Graphics card"), GRAPHICS, |f| f.gpu, |f| f.gpu_top, m));
    }
    out.push(share(k!("Memory"), MEMORY, |f| f.mem, |f| f.mem, most(|f| f.mem).unwrap_or(0)));
    let (cpu, gpu) = (most(|f| f.cpu_temp), most(|f| f.gpu_temp));
    let degrees = |v: u8| format!("{v} °C");
    if let Some(m) = cpu.or(gpu) {
        let own: fn(&Frame) -> u8 = if cpu.is_some() { |f| f.cpu_temp } else { |f| f.gpu_temp };
        out.push(Strip {
            name: k!("Temperature"),
            colour: HEAT,
            mean: Box::new(move |f| heat(own(f))),
            top: Box::new(move |f| heat(own(f))),
            say: Box::new(move |f| {
                let all: Vec<_> = [f.cpu_temp, f.gpu_temp].into_iter().filter(|v| *v != NONE).map(degrees).collect();
                (!all.is_empty()).then(|| all.join(" \u{00B7} "))
            }),
            most: degrees(m.max(gpu.unwrap_or(0))),
            hot: true,
            also: (cpu.is_some() && gpu.is_some()).then(|| (GRAPHICS, Box::new(|f: &Frame| heat(f.gpu_temp)) as Box<dyn Fn(&Frame) -> Option<f32>>)),
        });
    } else {
        let rate = |kb: u32| fmt_rate(u64::from(kb) * 1024);
        let mut one = |name, of: fn(&Frame) -> Option<u32>, full: u32| {
            let most = cols.iter().flatten().filter_map(of).max().unwrap_or(0);
            let part = move |f: &Frame| of(f).map(|v| v as f32 / full.max(1024) as f32);
            out.push(Strip { name, colour: DISK, mean: Box::new(part), top: Box::new(part), say: Box::new(move |f| of(f).map(rate)), most: rate(most), also: None, hot: false });
        };
        let way = cols.iter().flatten().filter_map(|f| Some(f.wrote?.max(read(f.disk, f.wrote)?))).max().filter(|_| apart(cols));
        match way {
            Some(full) => {
                one(k!("Read from disk"), |f| read(f.disk, f.wrote), full);
                one(k!("Written to disk"), |f| f.wrote, full);
            }
            None => one(k!("Disk"), |f| Some(f.disk), cols.iter().flatten().map(|f| f.disk).max().unwrap_or(0)),
        }
    }
    out
}

fn runs(cols: &[Option<Frame>], r: RectF, of: &dyn Fn(&Frame) -> Option<f32>) -> Vec<Vec<Vector2>> {
    let w = r.w / cols.len().max(1) as f32;
    let mut out: Vec<Vec<Vector2>> = vec![Vec::new()];
    for (i, c) in cols.iter().enumerate() {
        let Some(v) = c.as_ref().and_then(of) else {
            if out.last().is_some_and(|l| !l.is_empty()) {
                out.push(Vec::new());
            }
            continue;
        };
        let y = r.y + r.h * (1.0 - v.clamp(0.0, 1.0));
        let line = out.last_mut().expect("one is always there");
        if line.is_empty() {
            line.push(Vector2 { x: r.x + i as f32 * w, y });
        }
        line.push(Vector2 { x: r.x + (i as f32 + 1.0) * w, y });
    }
    out.retain(|l| !l.is_empty());
    out
}

impl Strip {
    fn draw(&self, p: &mut Painter, r: RectF, cols: &[Option<Frame>]) {
        let fill = |p: &mut Painter, of: &dyn Fn(&Frame) -> Option<f32>, alpha: u8| {
            for mut line in runs(cols, r, of) {
                let (first, last) = (line[0].x, line[line.len() - 1].x);
                line.extend([Vector2 { x: last, y: r.y + r.h }, Vector2 { x: first, y: r.y + r.h }]);
                p.fill_polygon(&line, Rgba(self.colour.0, self.colour.1, self.colour.2, alpha));
            }
        };
        fill(p, &self.top, 0x24);
        fill(p, &self.mean, 0x34);
        for line in runs(cols, r, &self.mean) {
            p.fill_polygon(&band(&line), self.colour);
        }
        if let Some((colour, of)) = &self.also {
            for line in runs(cols, r, of) {
                p.fill_polygon(&band(&line), *colour);
            }
        }
    }

    fn words(&self, p: &mut Painter, r: RectF, here: Option<&Frame>, average: bool) {
        let name = TextStyle { size: 12.5, color: faint(0xC0), ..TextStyle::default() };
        let highest = trf("Highest: {}", &[&self.most]);
        let said = here.and_then(|f| (self.say)(f));
        let only = average && self.hot && said.is_some();
        let value = if only { highest.clone() } else { said.unwrap_or_else(|| "\u{2013}".into()) };
        let low = r.h < 62.0;
        let mut st = TextStyle { size: if low { 15.0 } else { 18.0 }, weight: 600, color: self.colour, ..TextStyle::default() };
        while st.size > 12.0 && p.text_width(&value, &st) > r.w {
            st.size -= 1.0;
        }
        let y = r.y + if low { (r.h - 36.0) / 2.0 } else { (r.h - 58.0) / 2.0 };
        p.text(tr(self.name), RectF { y, h: 17.0, ..r }, &name);
        p.text(&value, RectF { y: y + 16.0, h: 23.0, ..r }, &st);
        if !low && !only {
            p.text(&highest, RectF { y: y + 40.0, h: 16.0, ..r }, &TextStyle { size: 11.5, color: faint(0x98), ..TextStyle::default() });
        }
    }
}

fn band(pts: &[Vector2]) -> Vec<Vector2> {
    const HALF: f32 = 0.75;
    let side = |a: Vector2, b: Vector2| {
        let (x, y) = (b.x - a.x, b.y - a.y);
        let long = x.hypot(y).max(1e-3);
        Vector2 { x: -y / long, y: x / long }
    };
    let last = pts.len() - 1;
    let out: Vec<Vector2> = (0..pts.len())
        .map(|i| {
            let (a, b) = (side(pts[i.max(1) - 1], pts[i.max(1)]), side(pts[i.min(last - 1)], pts[i.min(last - 1) + 1]));
            let (x, y) = (a.x + b.x, a.y + b.y);
            let long = x.hypot(y).max(0.7);
            Vector2 { x: x / long * HALF, y: y / long * HALF }
        })
        .collect();
    let of = |k: f32| pts.iter().zip(&out).map(move |(p, o)| Vector2 { x: p.x + o.x * k, y: p.y + o.y * k });
    of(1.0).chain(of(-1.0).rev()).collect()
}

fn hatch(p: &mut Painter, r: RectF) {
    const STEP: f32 = 9.0;
    p.push_clip(r);
    p.round_rect(r, 0.0, faint(0x06));
    let mut x = (r.x / STEP).floor() * STEP - r.h;
    while x < r.x + r.w {
        p.stroke(&[Vector2 { x, y: r.y + r.h }, Vector2 { x: x + r.h, y: r.y }], 1.0, faint(0x14));
        x += STEP;
    }
    p.pop_clip();
}

fn read(disk: u32, wrote: Option<u32>) -> Option<u32> {
    wrote.map(|w| disk.saturating_sub(w))
}

fn figure(a: &AppUse, by: Column, memory: u32) -> (String, f32, Rgba) {
    let rate = |kb: Option<u32>| kb.map_or(("\u{2013}".into(), 0.0, DISK), |kb| (fmt_rate(u64::from(kb) * 1024), kb as f32 * 1024.0 / DISK_FULL, DISK));
    match by {
        Column::Cpu => (percent(decimal(f64::from(a.cpu) / 10.0, 1)), f32::from(a.cpu) / 1000.0, CPU),
        Column::Memory => (fmt_mem(u64::from(a.mem) * MIB), a.mem as f32 / memory.max(1) as f32, MEMORY),
        Column::Gpu if a.gpu == NONE => ("\u{2013}".into(), 0.0, GRAPHICS),
        Column::Gpu => (percent(a.gpu), f32::from(a.gpu) / 100.0, GRAPHICS),
        Column::Read => rate(read(a.disk, a.wrote)),
        Column::Written => rate(a.wrote),
        _ => rate(Some(a.disk)),
    }
}

fn moved(kb: u64) -> String {
    const TB: u64 = 1024 * 1024 * 1024;
    if kb < TB { fmt_mem(kb * 1024) } else { trf("{} TB", &[&decimal(kb as f64 / TB as f64, 1)]) }
}

fn lasted(secs: i64) -> String {
    let minutes = (secs.max(0) as u64 + 30) / 60;
    crate::upkeep::span(if minutes >= 24 * 60 { minutes / 60 * 60 } else { minutes })
}

fn local(at: i64) -> Option<NaiveDateTime> {
    DateTime::from_timestamp(at, 0).map(|t| t.with_timezone(&Local).naive_local())
}

fn utc(t: NaiveDateTime) -> Option<i64> {
    Local.from_local_datetime(&t).earliest().map(|t| t.timestamp())
}

fn date(d: NaiveDate, picture: &str) -> String {
    Day { year: d.year(), month: d.month() as u8, day: d.day() as u8 }.text(picture)
}

fn clock(at: i64) -> String {
    local(at).map(|t| time_of((t.hour() * 60 + t.minute()) as u16)).unwrap_or_default()
}

fn short(at: i64) -> String {
    local(at).map(|t| format!("{}, {}", date(t.date(), "d MMM"), clock(at))).unwrap_or_default()
}

fn stretch(s: Span) -> String {
    let (Some(from), Some(to)) = (local(s.from), local(s.to)) else { return String::new() };
    let picture = if from.year() == to.year() { "d MMMM" } else { "d MMMM yyyy" };
    if s.long() > DAY {
        format!("{} \u{2013} {}", date(from.date(), picture), date(to.date(), picture))
    } else if from.date() == to.date() {
        format!("{}, {} \u{2013} {}", date(from.date(), picture), clock(s.from), clock(s.to))
    } else {
        format!("{}, {} \u{2013} {}, {}", date(from.date(), picture), clock(s.from), date(to.date(), picture), clock(s.to))
    }
}

fn moment(s: Span) -> String {
    let day = |at: i64| local(at).map(|t| date(t.date(), "d MMMM")).unwrap_or_default();
    match s.long() {
        l if l < 10 * 60 => format!("{}, {}", day(s.from), clock(s.from)),
        l if (DAY / 2..DAY * 3 / 2).contains(&l) => day(middle(s)),
        _ => stretch(s),
    }
}

fn ticks(s: Span) -> Vec<(i64, String)> {
    let (Some(from), Some(to)) = (local(s.from), local(s.to)) else { return Vec::new() };
    let midnight = |d: NaiveDate| d.and_hms_opt(0, 0, 0).expect("midnight");
    let mut out = Vec::new();
    let mut add = |t: NaiveDateTime, words: String| {
        if let Some(at) = utc(t).filter(|at| s.holds(*at)) {
            out.push((at, words));
        }
    };
    if s.long() <= 2 * DAY {
        let step = TimeDelta::minutes(if s.long() <= 4 * HOUR { 30 } else { 180 });
        let mut t = midnight(from.date());
        while t < to {
            let words = if t.hour() == 0 && t.minute() == 0 { date(t.date(), "d MMM") } else { time_of((t.hour() * 60 + t.minute()) as u16) };
            add(t, words);
            t += step;
        }
    } else if s.long() <= 60 * DAY {
        let step = if s.long() <= 8 * DAY { 1 } else { 5 };
        let mut d = from.date();
        while d <= to.date() {
            add(midnight(d), date(d, if step == 1 { "ddd d" } else { "d MMM" }));
            d = d + Days::new(step);
        }
    } else {
        let mut d = from.date().with_day(1).expect("the first");
        while d <= to.date() {
            add(midnight(d), date(d, "MMM"));
            d = d + Months::new(1);
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::super::chart::{Chart, Own, Totals};
    use super::super::frame::Names;
    use super::super::watch::{Busy, Taker};
    use super::*;
    use crate::i18n::samples::made_up;

    pub fn lived(now: i64, long: Option<usize>, app: Option<&'static str>) -> Past {
        let first = now - 260 * DAY;
        let span = Span { from: long.map_or(first, |i| now - LENGTHS[i]), to: now };
        let mut names = Names::default();
        let ids: Vec<u32> = ["Game", "Browser", "Photo editor", "Mail", "Music", "Notes"].iter().map(|n| names.of(made_up(n))).collect();
        let mut chart = Chart::new(span, (85, 83));
        let mut last: Vec<Frame> = Vec::new();
        let mut totals = Totals::default();
        let mut own = app.map(|a| Own::new(span, names.of(made_up(a)), 32_600));
        let step = (span.long() / 2160).max(5);
        let mut before = Before::Going;
        for i in 0..2160 {
            let part = i as f32 / 2160.0;
            if (0.30..0.42).contains(&part) {
                before = Before::Slept;
                continue;
            }
            let w = |k: f32, base: f32, swing: f32| (base + swing * ((i as f32 * k).sin() + (i as f32 * k * 2.7).sin() + (i as f32 * 1.9).sin() * 0.4) / 2.0).clamp(0.0, 100.0);
            let (game, film) = ((0.52..0.86).contains(&part), (0.10..0.17).contains(&part));
            let (cpu, gpu) = match (game, film) {
                (true, _) => (w(0.04, 46.0, 14.0), w(0.03, 92.0, 6.0)),
                (_, true) => (w(0.05, 96.0, 3.0), w(0.05, 34.0, 8.0)),
                _ => (w(0.021, 9.0, 8.0), w(0.027, 4.0, 5.0)),
            };
            let app = |n: usize, cpu: f32, mem: u32, gpu: f32, disk: u32| AppUse { name: ids[n], cpu: (cpu * 10.0) as u16, mem, gpu: gpu as u8, disk, wrote: Some(disk / 5) };
            let mut apps = vec![app(1, 3.1, 2560, 2.0, 420), app(3, 0.8, 612, 0.0, 30), app(4, 0.6, 318, 0.0, 0), app(5, 0.1, 84, 0.0, 0)];
            if game {
                apps.push(app(0, cpu * 0.8, 6480, gpu * 0.96, 2150));
            }
            apps.push(app(2, if film { 88.0 } else { 0.4 }, 1890, if film { 30.0 } else { 0.0 }, if film { 48_000 } else { 0 }));
            let at = span.from + i as i64 * step;
            let f = Frame {
                at,
                before: std::mem::take(&mut before),
                cpu: cpu as u8,
                mem: if game { 58 } else { 38 + (part * 6.0) as u8 },
                gpu: gpu as u8,
                cpu_temp: (38.0 + cpu * 0.5) as u8,
                gpu_temp: (36.0 + gpu * 0.38) as u8,
                cpu_top: (cpu + 9.0 + w(0.3, 4.0, 6.0)).min(100.0) as u8,
                gpu_top: (gpu + 3.0).min(100.0) as u8,
                disk: if film { 50_000 } else { 2600 },
                wrote: Some(if film { 9_700 } else { 520 }),
                down: 900,
                up: 110,
                apps,
            };
            chart.add(&f, step);
            totals.add(&f, step);
            if let Some(own) = &mut own {
                own.add(&f, step);
            }
            last.push(f);
        }
        let drawn = chart.done(60);
        let mut p = Past { long, on: true, app: app.map(|a| made_up(a).to_string()), ..Past::default() };
        let (takers, cpu, gpu) = totals.done(60);
        let path = |n: &str| Some(n.to_string());
        let takers = takers.into_iter().map(|took| Taker { name: names.get(took.name).into(), path: path(names.get(took.name)), took }).collect();
        let own = p.app.clone().zip(own.map(Own::done));
        let named = drawn.moments.iter().map(|m| m.app.map(|a| names.get(a).to_string())).collect();
        p.hear(Told::Seen(Box::new(Seen { number: 0, span, drawn, names: named, own, takers, all: (cpu, gpu), first: Some(first), size: 41 * MIB })));
        p.at = Some(span.from + span.long() * 7 / 10);
        p.of_moment = true;
        let of = p.meant().unwrap().1;
        let mut fold = Fold::default();
        last.iter().filter(|f| f.at < of.to && f.at + step > of.from).for_each(|f| fold.add(f));
        let mut frame = fold.done(32_600).unwrap();
        let apps = std::mem::take(&mut frame.apps).into_iter().map(|took| Busy { name: names.get(took.name).into(), path: path(names.get(took.name)), took }).collect();
        p.hear(Told::Then(Box::new(Then { span: of, frame: Some(frame), apps, memory: 32_600 })));
        p
    }

    pub fn empty(on: bool) -> Past {
        let mut p = Past { on, ..Past::default() };
        p.hear(Told::Seen(Box::default()));
        p
    }

    const NOW: i64 = 1_790_622_000;

    #[test]
    fn an_answer_nobody_waits_for_any_more_is_not_shown() {
        let mut p = lived(NOW, Some(0), None);
        let was = p.seen.clone();
        p.asked = 7;
        p.hear(Told::Seen(Box::new(Seen { number: 6, ..Seen::default() })));
        assert_eq!(p.seen, was);
        p.hear(Told::Seen(Box::new(Seen { number: 7, ..Seen::default() })));
        assert!(p.seen != was && p.at.is_none(), "the moment meant isn't in it");
        let mut p = lived(NOW, Some(0), None);
        let was = p.then.clone();
        p.hear(Told::Then(Box::default()));
        assert_eq!(p.then, was);
    }

    #[test]
    fn it_goes_no_further_than_there_is_anything_nor_beyond_now() {
        let mut p = lived(NOW, Some(1), None);
        assert!(p.follows());
        p.shift(DAY, NOW);
        assert!(p.follows());
        p.shift(-DAY, NOW);
        assert_eq!(p.to, Some(NOW - DAY));
        p.shift(-9999 * DAY, NOW);
        assert_eq!(p.to, Some(NOW - 260 * DAY + DAY / 2), "the first look is in the middle");
        p.shift(9999 * DAY, NOW);
        assert!(p.follows());
        for mut p in [empty(true), lived(NOW, None, None)] {
            p.shift(-DAY, NOW);
            assert!(p.follows());
        }
        let mut p = Past { long: Some(1), ..empty(true) };
        p.shift(-DAY, NOW);
        assert!(p.follows());
    }

    #[test]
    fn a_shorter_stretch_is_around_the_moment_that_is_meant() {
        let mut p = lived(NOW, Some(2), None);
        let m = middle(p.meant().unwrap().1);
        p.lengthen(Some(1), NOW);
        assert_eq!((p.span(NOW), p.at), (Some(Span { from: m - DAY / 2, to: m + DAY / 2 }), Some(m)));
        let mut p = lived(NOW, Some(1), None);
        p.at = Some(NOW - HOUR);
        p.lengthen(Some(0), NOW);
        assert_eq!(p.span(NOW).unwrap().to, NOW);
        p.lengthen(None, NOW);
        assert_eq!((p.span(NOW), p.follows()), (None, true));
        assert_eq!(lived(NOW, None, None).closer(), Some(3));
        assert_eq!(lived(NOW, Some(0), None).closer(), None);
    }

    #[test]
    fn the_arrow_keys_go_from_moment_to_moment() {
        let mut p = lived(NOW, Some(0), None);
        let (col, _) = p.meant().unwrap();
        p.step(false);
        assert_eq!(p.meant().unwrap().0, col - 1);
        p.step(true);
        p.step(true);
        assert_eq!(p.meant().unwrap().0, col + 1);
        p.at = None;
        assert_eq!(p.meant().unwrap().0, COLS - 1, "the last there is");
    }

    #[test]
    fn what_stood_out_has_the_gaps_only_in_a_short_stretch() {
        let has = |p: &Past, what: &str| p.items().iter().any(|i| i.name == what);
        let p = lived(NOW, Some(1), None);
        assert!(has(&p, "Asleep") && has(&p, "Processor") && has(&p, "Graphics card"));
        assert!(!has(&lived(NOW, Some(3), None), "Asleep"));
        let game = lived(NOW, Some(1), Some("Game"));
        assert!(has(&game, "Graphics card") && !has(&game, "Processor") && !has(&game, "Asleep"));
        let from: Vec<_> = p.items().iter().map(|i| i.span.from).collect();
        assert!(from.is_sorted_by(|a, b| a >= b), "newest first");
    }

    #[test]
    fn without_a_temperature_the_disk_shows_and_without_a_card_no_chart() {
        let names = |f: Frame| strips(&[Some(f), None]).iter().map(|s| s.name).collect::<Vec<_>>();
        let all = Frame { cpu: 1, cpu_top: 2, mem: 3, gpu: 4, gpu_top: 5, cpu_temp: 50, gpu_temp: 60, ..Frame::default() };
        assert_eq!(names(all.clone()), ["Processor", "Graphics card", "Memory", "Temperature"]);
        assert_eq!(names(Frame { gpu_top: NONE, cpu_temp: NONE, ..all.clone() }), ["Processor", "Memory", "Temperature"]);
        assert_eq!(names(Frame { cpu_temp: NONE, gpu_temp: NONE, ..all.clone() }), ["Processor", "Graphics card", "Memory", "Disk"]);
        let told = Frame { cpu_temp: NONE, gpu_temp: NONE, disk: 50, wrote: Some(20), ..all };
        assert_eq!(names(told.clone())[3..], ["Read from disk", "Written to disk"]);
        assert_eq!((read(told.disk, told.wrote), read(50, None)), (Some(30), None));
        let old = |disk| Some(Frame { disk, wrote: (disk == 0).then_some(0), ..told.clone() });
        let charts = |cols: &[Option<Frame>]| strips(cols)[3..].iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(charts(&[old(900), old(0), None]), ["Disk"]);
        let mixed = [old(20), None, Some(told.clone())];
        assert_eq!(charts(&mixed).len(), 2);
        let mean = average(&mixed).unwrap();
        assert_eq!((mean.disk, mean.wrote), (50, Some(20)), "only of those told apart");
        assert_eq!(average(&[old(900), old(0)]).unwrap().disk, 450);
    }

    #[test]
    fn who_took_the_most_is_told_for_all_of_it_and_for_a_moment() {
        let all = figures(900.0, true);
        let names = |p: &Past| p.table(p.seen.as_ref().unwrap(), &all).into_iter().map(|r| r.name).collect::<Vec<_>>();
        let mut p = lived(NOW, None, None);
        assert_eq!(names(&p)[0], made_up("Game"), "at that moment");
        assert!(p.back(), "of the whole stretch again");
        assert!(!p.of_moment && !p.back());
        assert_eq!(names(&p)[..2], [made_up("Game").to_string(), made_up("Photo editor").to_string()]);
        let shares: f64 = p.seen.as_ref().unwrap().takers.iter().map(|t| t.took.cpu).sum::<f64>() / p.seen.as_ref().unwrap().all.0;
        assert!((0.5..=1.0).contains(&shares), "{shares}");
        p.sort = Column::Name;
        assert!(names(&p).is_sorted_by_key(|n| n.to_lowercase()));
        p.press(Hit::App("x".into()), 0.0);
        assert_eq!(p.app.as_deref(), Some("x"));
        p.press(Hit::App("x".into()), 0.0);
        assert!(p.app.is_none());
    }

    #[test]
    fn a_hole_parts_the_line_and_one_column_alone_shows() {
        let f = |v| Some(Frame { cpu: v, ..Frame::default() });
        let r = RectF { x: 0.0, y: 0.0, w: 50.0, h: 100.0 };
        let lines = runs(&[f(10), f(20), None, f(30), None], r, &|f| part(f.cpu, 100));
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2]);
        assert_eq!((lines[1][0].x, lines[1][1].x, lines[1][0].y), (30.0, 40.0, 70.0));
        assert!(runs(&[None, None], r, &|f| part(f.cpu, 100)).is_empty());
        assert!(band(&lines[0]).len() == 6 && band(&lines[1]).iter().all(|v| v.x.is_finite() && v.y.is_finite()));
    }

    #[test]
    fn the_marks_are_whole_hours_days_or_months() {
        for (i, (least, most)) in [(5, 7), (7, 9), (6, 8), (5, 7), (11, 13)].into_iter().enumerate() {
            let s = Span { from: NOW - LENGTHS[i], to: NOW };
            let all = ticks(s);
            assert!((least..=most).contains(&all.len()), "{i}: {all:?}");
            assert!(all.iter().all(|(at, w)| s.holds(*at) && !w.is_empty()), "{all:?}");
        }
    }
}
