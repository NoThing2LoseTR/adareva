use std::cell::Cell;
use std::path::PathBuf;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;

use super::{Coming, Format, Keeps};
use super::crop::{self, Part, SHAPES, moment};
use super::into::{self, As};
use super::plan::{ALL_OF_IT, Goal, Own, SIDES, Wish, side_name};
use super::sight::STRIP;
use super::window::Kinds;
use crate::config::Rgba;
use crate::i18n::{percent, tr, trf};
use crate::layout::RectF;
use crate::preview::content::size_text;
use crate::settings::widgets::{self, Look, Pointer, WHITE, faint, lit};
use crate::tools::filee::Step;
use crate::tools::filee::packs::{self, Pack};
use crate::tools::window::step_text;
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const SIDE_W: f32 = 344.0;
const PAD: f32 = 18.0;
const GAP: f32 = 12.0;
const STRIP_H: f32 = 54.0;
const ROW_H: f32 = 32.0;
const GRIP: f32 = 11.0;
const REACH: f32 = 11.0;
const STAGE_PAD: f32 = 16.0;
const DRAGGED: f32 = 5.0;
const SHORTEST: f64 = 0.2;
const CHIP_H: f32 = 28.0;
const BUTTON_H: f32 = 32.0;

const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);
const STAGE: Rgba = Rgba(0x10, 0x12, 0x14, 0xFF);
const TROUBLE: Rgba = Rgba(0xF7, 0xC9, 0x66, 0xFF);
const DONE: Rgba = Rgba(0x6C, 0xD9, 0x8A, 0xFF);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Play,
    Begin,
    End,
    Goal(Goal),
    Side(Option<u32>),
    Shape(usize),
    Turn(bool),
    Mirror,
    Sound,
    Exact,
    Into(&'static Format),
    Reset,
    Save,
    Stop,
    Folder,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    Frame { way: (i8, i8), inside: bool, from: (f32, f32), was: Part, moved: bool },
    First(f32),
    Last(f32),
    Place,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Nothing,
    Show,
    Seek,
    Toggle,
}

pub struct View {
    pub name: String,
    pub own: Option<Own>,
    pub trouble: Option<String>,
    pub from: f64,
    pub to: f64,
    pub turn: u8,
    pub mirror: bool,
    pub part: Part,
    pub shape: usize,
    pub silent: bool,
    pub goal: Goal,
    pub side: Option<u32>,
    pub exact: bool,
    pub kinds: Kinds,
    pub into: Option<&'static Format>,
    pub coming: Option<Coming>,
    pub at: f64,
    pub playing: bool,
    pub blind: bool,
    pub frame: Option<ID2D1Bitmap1>,
    pub strip: [Option<ID2D1Bitmap1>; STRIP],
    pub job: Option<(Step, f32)>,
    pub made: Option<(PathBuf, (u64, u64))>,
    pub failed: Option<String>,
    pub scroll: f32,
    pub ptr: Pointer,
    pub raw: Option<(f32, f32)>,
    pub grab: Option<Grab>,
    pub size: (f32, f32),
    pic: Cell<RectF>,
    film: Cell<RectF>,
    tall: Cell<f32>,
    list: Cell<RectF>,
}

fn holds(r: RectF, (x, y): (f32, f32)) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

impl View {
    pub fn new(name: String) -> View {
        View {
            name,
            own: None,
            trouble: None,
            from: 0.0,
            to: 0.0,
            turn: 0,
            mirror: false,
            part: ALL_OF_IT,
            shape: 0,
            silent: false,
            goal: Goal::Source,
            side: None,
            exact: false,
            kinds: Kinds::default(),
            into: None,
            coming: None,
            at: 0.0,
            playing: false,
            blind: false,
            frame: None,
            strip: Default::default(),
            job: None,
            made: None,
            failed: None,
            scroll: 0.0,
            ptr: Pointer::default(),
            raw: None,
            grab: None,
            size: (0.0, 0.0),
            pic: Cell::default(),
            film: Cell::default(),
            tall: Cell::new(0.0),
            list: Cell::default(),
        }
    }

    pub fn take(&mut self, own: Own) {
        self.to = own.seconds;
        self.own = Some(own);
    }

    fn seconds(&self) -> f64 {
        self.own.as_ref().map_or(0.0, |o| o.seconds)
    }

    fn cut(&self) -> bool {
        self.from > 0.02 || self.to < self.seconds() - 0.02
    }

    pub fn wish(&self) -> Wish {
        Wish {
            time: self.cut().then_some((self.from, self.to)),
            turn: self.turn,
            mirror: self.mirror,
            part: self.part,
            silent: self.silent,
            goal: self.goal,
            side: self.side,
            exact: self.exact,
            common: false,
        }
    }

    pub fn touched(&self) -> bool {
        self.wish() != Wish { exact: self.exact, ..Wish::default() } || self.into.is_some()
    }

    pub fn save_as(&self) -> Option<As> {
        self.into.map(|format| As { format, at: self.at })
    }

    fn needs(&self) -> &[&'static Pack] {
        let need = |f: &Format| self.kinds.need.iter().find(|(of, _)| *of == f);
        self.into.and_then(need).map_or(&[], |(_, packs)| packs)
    }

    pub fn seen(&self) -> (u32, u32) {
        self.own.as_ref().map_or((16, 9), |o| o.turned(self.turn))
    }

    fn ratio(&self) -> f64 {
        let (w, h) = self.seen();
        SHAPES[self.shape].1 * f64::from(h) / f64::from(w.max(1))
    }

    fn allowed(&self, side: u32) -> bool {
        let own = self.own.as_ref().map_or(0, |o| o.w.min(o.h));
        self.goal.mb().is_none() || side <= own && self.goal.most().is_none_or(|m| side <= m)
    }

    pub fn can_save(&self) -> bool {
        self.own.is_some() && self.job.is_none() && self.coming.as_ref().is_some_and(|c| !c.there && !c.long)
    }

    fn changed(&mut self) {
        (self.made, self.failed) = (None, None);
    }

    pub fn set_goal(&mut self, goal: Goal) {
        self.goal = goal;
        self.side = self.side.filter(|s| self.allowed(*s));
        if goal != Goal::Source {
            self.into = None;
        }
        self.changed();
    }

    pub fn set_into(&mut self, f: &'static Format) {
        self.into = (f.id != "mp4").then_some(f);
        if self.into.is_some() {
            self.goal = Goal::Source;
        }
        self.changed();
    }

    pub fn set_side(&mut self, side: Option<u32>) {
        self.side = side;
        self.changed();
    }

    pub fn set_shape(&mut self, shape: usize) {
        self.shape = shape;
        self.part = crop::fitting(SHAPES[shape].1, self.seen(), self.part);
        self.changed();
    }

    pub fn turn_to(&mut self, right: bool) {
        self.part = crop::turned(self.part, right);
        let turned = if self.shape > 0 { 1.0 / SHAPES[self.shape].1 } else { 0.0 };
        self.shape = SHAPES.iter().position(|(_, s)| *s > 0.0 && (s - turned).abs() < 0.001).unwrap_or(0);
        self.turn = (self.turn + if right != self.mirror { 1 } else { 3 }) % 4;
        self.changed();
    }

    pub fn flip(&mut self) {
        self.part = crop::mirrored(self.part);
        self.mirror = !self.mirror;
        self.changed();
    }

    pub fn set_silent(&mut self) {
        self.silent = !self.silent;
        self.changed();
    }

    pub fn set_exact(&mut self) {
        self.exact = !self.exact;
        self.changed();
    }

    pub fn begin_here(&mut self) {
        self.from = self.at.min(self.to - SHORTEST).max(0.0);
        self.changed();
    }

    pub fn end_here(&mut self) {
        self.to = self.at.max(self.from + SHORTEST).min(self.seconds());
        self.changed();
    }

    pub fn reset(&mut self) {
        (self.turn, self.mirror, self.part, self.shape) = (0, false, ALL_OF_IT, 0);
        (self.silent, self.goal, self.side, self.exact, self.into) = (false, Goal::Source, None, false, None);
        (self.from, self.to) = (0.0, self.seconds());
        self.changed();
    }

    pub fn go_to(&mut self, at: f64) {
        self.at = at.min(self.seconds() - 0.02).max(0.0);
    }

    fn place(&self, s: f64) -> f32 {
        let r = self.film.get();
        r.x + GRIP + (r.w - 2.0 * GRIP) * (s / self.seconds().max(0.001)).clamp(0.0, 1.0) as f32
    }

    fn time_at(&self, x: f32) -> f64 {
        let r = self.film.get();
        f64::from((x - r.x - GRIP) / (r.w - 2.0 * GRIP).max(1.0)) * self.seconds()
    }

    fn frame_rect(&self) -> RectF {
        let r = self.pic.get();
        let [x, y, w, h] = self.part.map(|v| v as f32);
        RectF { x: r.x + x * r.w, y: r.y + y * r.h, w: w * r.w, h: h * r.h }
    }

    fn under(&self, at: (f32, f32)) -> Option<Grab> {
        let strip = self.film.get();
        if self.own.is_none() || self.job.is_some() {
            return None;
        }
        let grip = |x: f32| holds(RectF { x: x - 4.0, y: strip.y, w: GRIP + 8.0, h: strip.h }, at);
        let (first, last) = (self.place(self.from), self.place(self.to));
        if grip(last) {
            return Some(Grab::Last(at.0 - last));
        }
        if grip(first - GRIP) {
            return Some(Grab::First(at.0 - first));
        }
        if holds(strip, at) {
            return Some(Grab::Place);
        }
        if !holds(self.pic.get().inset(-REACH), at) {
            return None;
        }
        let f = self.frame_rect();
        let (x, y) = at;
        let near = |v: f32, edge: f32, long: f32| (v - edge).abs() <= REACH.min(long / 4.0 + 4.0);
        let along = |v: f32, from: f32, long: f32| v > from - REACH && v < from + long + REACH;
        let side = |v: f32, from: f32, long: f32, beside: bool| match () {
            () if beside && near(v, from, long) => -1,
            () if beside && near(v, from + long, long) => 1,
            () => 0,
        };
        let way = (side(x, f.x, f.w, along(y, f.y, f.h)), side(y, f.y, f.h, along(x, f.x, f.w)));
        Some(Grab::Frame { way, inside: holds(f, at), from: at, was: self.part, moved: false })
    }

    pub fn arrows(&self) -> Option<(i8, i8)> {
        match self.grab.or_else(|| self.under(self.raw?))? {
            Grab::First(_) | Grab::Last(_) => Some((1, 0)),
            Grab::Frame { way: (0, 0), inside, .. } => (inside && !crop::is_all(self.part)).then_some((0, 0)),
            Grab::Frame { way, .. } => Some(way),
            Grab::Place => None,
        }
    }

    pub fn press(&mut self, at: (f32, f32)) -> Option<Do> {
        self.grab = self.under(at);
        match self.grab? {
            Grab::Place => Some(self.drag(at)),
            _ => Some(Do::Show),
        }
    }

    pub fn drag(&mut self, at: (f32, f32)) -> Do {
        let least = SHORTEST.min(self.seconds());
        match self.grab {
            Some(Grab::Place) => {
                self.go_to(self.time_at(at.0));
                Do::Seek
            }
            Some(Grab::First(on)) => {
                self.from = self.time_at(at.0 - on).min(self.to - least).max(0.0);
                self.changed();
                self.go_to(self.from);
                Do::Seek
            }
            Some(Grab::Last(on)) => {
                self.to = self.time_at(at.0 - on).max(self.from + least).min(self.seconds());
                self.changed();
                self.go_to(self.to);
                Do::Seek
            }
            Some(Grab::Frame { way, inside, from, was, moved }) => {
                if !moved && (at.0 - from.0).abs() + (at.1 - from.1).abs() < DRAGGED {
                    return Do::Nothing;
                }
                self.grab = Some(Grab::Frame { way, inside, from, was, moved: true });
                let pic = self.pic.get();
                let (dx, dy) = (f64::from((at.0 - from.0) / pic.w.max(1.0)), f64::from((at.1 - from.1) / pic.h.max(1.0)));
                let part = if way != (0, 0) {
                    let x = if way.0 < 0 { was[0] } else { was[0] + was[2] } + dx;
                    let y = if way.1 < 0 { was[1] } else { was[1] + was[3] } + dy;
                    crop::dragged(was, way, (x, y), self.ratio())
                } else if inside {
                    crop::moved(was, dx, dy)
                } else {
                    was
                };
                if part == self.part {
                    return Do::Nothing;
                }
                self.part = part;
                self.changed();
                Do::Show
            }
            None => Do::Nothing,
        }
    }

    pub fn release(&mut self) -> Do {
        match self.grab.take() {
            Some(Grab::Frame { moved: false, .. }) => Do::Toggle,
            Some(_) => Do::Show,
            None => Do::Nothing,
        }
    }

    pub fn clamp_scroll(&mut self) -> bool {
        let to = self.scroll.clamp(0.0, (self.tall.get() - self.list.get().h).max(0.0));
        std::mem::replace(&mut self.scroll, to) != to
    }

    pub fn wanted(&self, scale: f32, most: f32) -> (u32, u32) {
        let Some(own) = &self.own else { return (2, 2) };
        let (w, h) = (own.w as f32, own.h as f32);
        let r = self.pic.get();
        let (rw, rh) = if self.turn % 2 == 1 { (r.h, r.w) } else { (r.w, r.h) };
        let k = (rw * scale / w).max(rh * scale / h).min(most / w.max(h)).min(1.0);
        let even = |v: f32| ((v / 2.0).round() as u32 * 2).max(2);
        (even(w * k), even(h * k))
    }

    pub fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        if self.own.is_none() {
            let st = TextStyle { size: 14.0, color: faint(0xB4), align: Align::Center, ellipsis: false, ..TextStyle::default() };
            p.text(self.trouble.as_deref().unwrap_or(tr("Reading the video…")), RectF { x: 40.0, y: 0.0, w: w - 80.0, h }, &st);
            return;
        }
        let left = RectF { x: PAD, y: PAD, w: w - SIDE_W - 2.0 * PAD, h: h - 2.0 * PAD };
        let row = left.y + left.h - ROW_H;
        let strip = row - GAP - STRIP_H;
        self.draw_stage(p, RectF { h: strip - GAP - left.y, ..left });
        let b = RectF { x: left.x, y: strip + (STRIP_H - 40.0) / 2.0, w: 40.0, h: 40.0 };
        self.round_button(p, b, if self.playing { LineIcon::Pause } else { LineIcon::Play });
        self.press_at(hits, b, Hit::Play);
        self.draw_strip(p, RectF { x: left.x + 40.0 + GAP, y: strip, w: left.w - 40.0 - GAP, h: STRIP_H });
        self.draw_times(p, RectF { y: row, h: ROW_H, ..left }, hits);
        self.draw_side(p, RectF { x: w - SIDE_W, y: 0.0, w: SIDE_W, h }, hits);
    }

    fn press_at(&self, hits: &mut Vec<(RectF, Hit)>, r: RectF, hit: Hit) {
        if self.job.is_none() {
            hits.push((r, hit));
        }
    }

    fn look(&self, r: RectF) -> Look {
        if self.job.is_some() { Look::Idle } else { self.ptr.look(r) }
    }

    fn round_button(&self, p: &mut Painter, r: RectF, icon: LineIcon) {
        p.round_rect(r, r.h / 2.0, lit(0x12, self.look(r)));
        p.line_icon(icon, r, 20.0, WHITE);
    }

    fn draw_stage(&self, p: &mut Painter, r: RectF) {
        p.upright(r, |p, r| {
            p.round_rect(r, 8.0, STAGE);
            let (w, h) = self.seen();
            let (w, h) = (w as f32, h as f32);
            let k = ((r.w - 2.0 * STAGE_PAD) / w).min((r.h - 2.0 * STAGE_PAD) / h).max(0.0);
            let (w, h) = ((w * k).max(1.0), (h * k).max(1.0));
            let pic = RectF { x: r.x + (r.w - w) / 2.0, y: r.y + (r.h - h) / 2.0, w, h };
            self.pic.set(pic);
            if let Some(b) = &self.frame {
                p.turned_image(b, pic, self.turn, self.mirror);
            } else if self.blind {
                let st = TextStyle { size: 13.0, color: faint(0xC0), align: Align::Center, ellipsis: false, ..TextStyle::default() };
                p.text(tr("No preview for this video; it can still be made."), r.inset(30.0), &st);
            }
            self.draw_frame(p, pic);
        });
    }

    fn draw_frame(&self, p: &mut Painter, pic: RectF) {
        const DARK: Rgba = Rgba(0, 0, 0, 0xA0);
        let f = self.frame_rect();
        let cropped = !crop::is_all(self.part);
        if cropped {
            let (right, bottom) = (pic.x + pic.w, pic.y + pic.h);
            for r in [
                RectF { h: f.y - pic.y, ..pic },
                RectF { y: f.y + f.h, h: bottom - f.y - f.h, ..pic },
                RectF { x: pic.x, y: f.y, w: f.x - pic.x, h: f.h },
                RectF { x: f.x + f.w, y: f.y, w: right - f.x - f.w, h: f.h },
            ] {
                if r.w > 0.01 && r.h > 0.01 {
                    p.round_rect(r, 0.0, DARK);
                }
            }
        }
        let held = matches!(self.grab, Some(Grab::Frame { moved: true, .. }));
        let over = self.raw.is_some_and(|at| holds(pic.inset(-REACH), at)) && self.job.is_none();
        let line = if cropped || held || over { WHITE } else { faint(0x90) };
        if held {
            for i in 1..3 {
                let part = i as f32 / 3.0;
                p.round_rect(RectF { x: f.x + f.w * part, w: 1.0, ..f }, 0.0, faint(0x70));
                p.round_rect(RectF { y: f.y + f.h * part, h: 1.0, ..f }, 0.0, faint(0x70));
            }
        }
        p.round_rect_stroke(f, 0.0, 1.5, line);
        let (w, h) = (20.0f32.min(f.w / 3.0), 20.0f32.min(f.h / 3.0));
        for (right, below) in [(false, false), (true, false), (false, true), (true, true)] {
            let x = if right { f.x + f.w - w } else { f.x };
            let y = if below { f.y + f.h - h } else { f.y };
            p.round_rect(RectF { x, y: if below { y + h - 3.5 } else { y }, w, h: 3.5 }, 0.0, line);
            p.round_rect(RectF { x: if right { x + w - 3.5 } else { x }, y, w: 3.5, h }, 0.0, line);
        }
    }

    fn draw_strip(&self, p: &mut Painter, r: RectF) {
        p.upright(r, |p, r| {
            self.film.set(r);
            let accent = p.theme.accent;
            let inner = RectF { x: r.x + GRIP, w: r.w - 2.0 * GRIP, ..r };
            let each = inner.w / STRIP as f32;
            p.round_rect(inner, 0.0, faint(0x14));
            p.push_clip(inner);
            for (i, b) in self.strip.iter().enumerate() {
                if let Some(b) = b {
                    p.image(b, RectF { x: inner.x + i as f32 * each, w: each + 0.5, ..inner }, 0.0);
                }
            }
            p.pop_clip();
            let (first, last) = (self.place(self.from), self.place(self.to));
            const DARK: Rgba = Rgba(0, 0, 0, 0xB0);
            if first > inner.x {
                p.round_rect(RectF { w: first - inner.x, ..inner }, 0.0, DARK);
            }
            if last < inner.x + inner.w {
                p.round_rect(RectF { x: last, w: inner.x + inner.w - last, ..inner }, 0.0, DARK);
            }
            p.round_rect_stroke(RectF { x: first - GRIP, w: last - first + 2.0 * GRIP, ..r }, 4.0, 2.5, accent);
            for x in [first - GRIP, last] {
                p.round_rect(RectF { x, w: GRIP, ..r }, 4.0, accent);
                p.round_rect(RectF { x: x + GRIP / 2.0 - 1.0, y: r.y + r.h * 0.33, w: 2.0, h: r.h * 0.34 }, 1.0, WHITE);
            }
            let now = RectF { x: self.place(self.at) - 1.25, y: r.y - 4.0, w: 2.5, h: r.h + 8.0 };
            p.round_rect(now.inset(-0.75), 1.5, Rgba(0, 0, 0, 0x80));
            p.round_rect(now, 1.0, WHITE);
        });
    }

    fn draw_times(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let st = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
        let long = p.text_width(&moment(self.seconds()), &st).ceil() + 10.0;
        p.text(&moment(self.at), RectF { w: long, ..r }, &st);
        let mut x = r.x + long.max(52.0) + 2.0;
        for (label, hit) in [(tr("Start here"), Hit::Begin), (tr("End here"), Hit::End)] {
            let b = RectF { x, w: widgets::button_w(p, label), ..r };
            widgets::button_in(p, &self.pointer(), b, label);
            self.press_at(hits, b, hit);
            x += b.w + 8.0;
        }
        let words = trf("Kept: {} - {} ({})", &[&moment(self.from), &moment(self.to), &moment(self.to - self.from)]);
        let rest = RectF { x: x + 8.0, w: r.x + r.w - x - 8.0, ..r };
        let st = TextStyle { size: 13.0, color: faint(0xBE), align: Align::Right, ..TextStyle::default() };
        let st = kit::fitting(p, &words, st, rest.w, 10.5);
        p.text(&words, rest, &st);
    }

    fn pointer(&self) -> Pointer {
        if self.job.is_some() { Pointer::default() } else { self.ptr }
    }

    fn draw_side(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        p.round_rect(r, 0.0, faint(0x07));
        p.round_rect(RectF { w: 1.0, ..r }, 0.0, faint(0x12));
        let inner = RectF { x: r.x + PAD, w: r.w - 2.0 * PAD, ..r };
        let tall = self.draw_foot(p, inner, None, hits);
        let top = r.h - tall - PAD;
        let list = RectF { h: top - PAD * 0.75, ..r };
        self.list.set(list);
        p.push_clip(list);
        let mut own = Vec::new();
        self.draw_choices(p, inner, &mut own);
        p.pop_clip();
        for (b, hit) in own {
            let below = (b.y + b.h).min(list.h);
            if below - b.y > 2.0 && b.y >= list.y - b.h {
                self.press_at(hits, RectF { y: b.y.max(0.0), h: below - b.y.max(0.0), ..b }, hit);
            }
        }
        if self.job.is_some() {
            p.round_rect(RectF { x: list.x + 1.0, w: list.w - 1.0, ..list }, 0.0, Rgba(SOLID.0, SOLID.1, SOLID.2, 0x90));
        }
        let all = self.tall.get();
        if all > list.h + 1.0 {
            let h = (list.h * list.h / all).max(28.0);
            let y = (list.h - h) * (self.scroll / (all - list.h)).clamp(0.0, 1.0);
            p.round_rect(RectF { x: r.x + r.w - 6.0, y, w: 3.0, h }, 1.5, faint(0x48));
        }
        widgets::hairline(p, r.x, list.h, r.w);
        self.draw_foot(p, inner, Some(top), hits);
    }

    fn draw_choices(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let mut y = PAD - self.scroll;
        let head = |p: &mut Painter, y: &mut f32, words: &str| {
            kit::caption(p, RectF { y: *y, h: 16.0, ..r }, words);
            *y += 24.0;
        };
        head(p, &mut y, tr("Where it goes"));
        for (goal, icon, name, note) in [
            (Goal::Source, LineIcon::Film, tr("Source quality"), tr("the picture stays as good").to_string()),
            (Goal::YouTube, LineIcon::PlayBox, "YouTube", tr("the way YouTube asks for it").into()),
            (Goal::WhatsApp, LineIcon::Phone, "WhatsApp", tr("720p, 64 MB at most").into()),
            (Goal::Discord, LineIcon::Chat, "Discord", trf("{} MB at most", &[&20])),
            (Goal::Mail, LineIcon::Mail, tr("E-mail"), trf("{} MB at most", &[&18])),
        ] {
            let b = RectF { y, h: 44.0, ..r };
            self.cell(p, b, 8.0, self.goal == goal, true);
            let c = p.theme.accent;
            p.line_icon(icon, RectF { x: b.x + 11.0, w: 20.0, ..b }, 20.0, c);
            let words = RectF { x: b.x + 42.0, w: b.w - 50.0, ..b };
            p.text(name, RectF { y: b.y + 5.0, h: 18.0, ..words }, &TextStyle { size: 13.5, weight: 600, color: WHITE, ..TextStyle::default() });
            let st = kit::fitting(p, &note, TextStyle { size: 11.5, color: faint(0xA6), ..TextStyle::default() }, words.w, 10.0);
            p.text(&note, RectF { y: b.y + 23.0, h: 15.0, ..words }, &st);
            hits.push((b, Hit::Goal(goal)));
            y += 50.0;
        }

        y += 12.0;
        head(p, &mut y, tr("Resolution"));
        let own = self.own.as_ref().map_or(0, |o| o.w.min(o.h));
        let mut chips = vec![(if self.goal.mb().is_some() { tr("As it fits").to_string() } else { trf("Its own ({})", &[&side_name(own)]) }, self.side.is_none(), true, Hit::Side(None))];
        let sides = SIDES.iter().filter(|(s, _)| *s != own || !crop::is_all(self.part));
        chips.extend(sides.map(|(s, name)| (name.to_string(), self.side == Some(*s), self.allowed(*s), Hit::Side(Some(*s)))));
        self.draw_chips(p, r, &mut y, chips, hits);
        let small = TextStyle { size: 12.0, color: faint(0xA6), ellipsis: false, ..TextStyle::default() };
        if self.side.is_some_and(|s| s > own) {
            y += 8.0 + words_at(p, tr("Bigger than it is: it fills the screen but gets no sharper."), RectF { y: y + 8.0, ..r }, &small, true);
        }

        y += 18.0;
        head(p, &mut y, tr("Crop"));
        let chips = SHAPES.iter().enumerate().map(|(i, (name, _))| (if i == 0 { tr("Free").to_string() } else { name.to_string() }, self.shape == i, true, Hit::Shape(i))).collect();
        self.draw_chips(p, r, &mut y, chips, hits);
        y += 8.0 + words_at(p, tr("Drag the picture's edges and corners."), RectF { y: y + 8.0, ..r }, &small, true);

        y += 18.0;
        head(p, &mut y, tr("Rotate and sound"));
        let mut buttons = vec![
            (LineIcon::TurnLeft, tr("Turn left"), false, Hit::Turn(false)),
            (LineIcon::TurnRight, tr("Turn right"), false, Hit::Turn(true)),
            (LineIcon::Mirror, tr("Mirror"), self.mirror, Hit::Mirror),
        ];
        if self.own.as_ref().is_some_and(|o| o.sound.is_some()) {
            let (icon, words) = if self.silent { (LineIcon::SpeakerOff, tr("Put the sound back")) } else { (LineIcon::Speaker, tr("Remove the sound")) };
            buttons.push((icon, words, self.silent, Hit::Sound));
        }
        let w = (r.w - 8.0) / 2.0;
        for (i, (icon, words, on, hit)) in buttons.into_iter().enumerate() {
            let b = RectF { x: r.x + (i % 2) as f32 * (w + 8.0), y: y + (i / 2) as f32 * 44.0, w, h: 38.0 };
            self.cell(p, b, 8.0, on, true);
            p.line_icon(icon, RectF { x: b.x + 9.0, w: 18.0, ..b }, 18.0, if on { p.theme.accent } else { WHITE });
            let place = RectF { x: b.x + 34.0, w: b.w - 40.0, ..b };
            let st = kit::fitting(p, words, TextStyle { size: 12.5, color: WHITE, ..TextStyle::default() }, place.w, 9.5);
            p.text(words, place, &st);
            hits.push((b, hit));
        }
        y += 82.0;

        if self.kinds.all.iter().any(|(_, these)| these.len() > 1) {
            y += 18.0;
            head(p, &mut y, tr("File type"));
            for (family, these) in &self.kinds.all {
                p.text(family.name(), RectF { y, h: 16.0, ..r }, &TextStyle { ellipsis: true, ..small });
                y += 21.0;
                let on = |f: &Format| self.into.map_or("mp4", |i| i.id) == f.id;
                let chips = these.iter().map(|f| (f.label(), on(f), true, Hit::Into(f))).collect();
                self.draw_chips(p, r, &mut y, chips, hits);
                y += 12.0;
            }
            y -= 12.0;
        }
        self.tall.set(y + PAD + self.scroll);
    }

    fn cell(&self, p: &mut Painter, r: RectF, radius: f32, on: bool, open: bool) {
        let a = p.theme.accent;
        let look = if open { self.look(r) } else { Look::Idle };
        p.round_rect(r, radius, if on { Rgba(a.0, a.1, a.2, 0x38) } else { lit(if open { 0x0F } else { 0x07 }, look) });
        if on {
            p.round_rect_stroke(r, radius, 1.5, a);
        }
    }

    fn draw_chips(&self, p: &mut Painter, r: RectF, y: &mut f32, chips: Vec<(String, bool, bool, Hit)>, hits: &mut Vec<(RectF, Hit)>) {
        let st = TextStyle { size: 12.5, color: WHITE, align: Align::Center, ..TextStyle::default() };
        let widths: Vec<f32> = chips.iter().map(|(name, ..)| (p.text_width(name, &st).ceil() + 24.0).min(r.w)).collect();
        let places = kit::flow(&widths, r.w, 6.0);
        for (((name, on, open, hit), w), (x, row)) in chips.iter().zip(&widths).zip(&places) {
            let b = RectF { x: r.x + x, y: *y + *row as f32 * (CHIP_H + 6.0), w: *w, h: CHIP_H };
            self.cell(p, b, CHIP_H / 2.0, *on, *open);
            p.text(name, b, &TextStyle { color: if *open { WHITE } else { faint(0x58) }, ..st });
            if *open {
                hits.push((b, *hit));
            }
        }
        *y += (places.last().map_or(0, |(_, row)| *row) + 1) as f32 * (CHIP_H + 6.0) - 6.0;
    }

    fn draw_foot(&self, p: &mut Painter, r: RectF, top: Option<f32>, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        let from = top.unwrap_or(0.0);
        let show = top.is_some();
        let mut y = from;
        let small = TextStyle { size: 12.5, color: faint(0xC0), ellipsis: false, ..TextStyle::default() };
        let mut line = |p: &mut Painter, words: &str, st: &TextStyle| {
            y += words_at(p, words, RectF { y, ..r }, st, show) + 8.0;
        };
        let c = self.coming.as_ref();
        let earlier = c.filter(|c| c.copy && self.cut() && (c.span.0 - self.from).abs() > 0.05).map(|c| c.span.0);
        let keeps = self.into.map(into::keeps);
        if let Some(c) = c.filter(|c| !c.long) {
            let about = match (c.bytes, self.goal.mb()) {
                (Some(b), _) => format!("  \u{00B7}  \u{2248} {}", size_text(b)),
                (None, Some(mb)) => format!("  \u{00B7}  {}", trf("{} MB at most", &[&mb])),
                _ => String::new(),
            };
            let (size, long) = (format!("{} \u{00D7} {}", c.size.0, c.size.1), moment(c.span.1 - c.span.0));
            let words = match keeps {
                None | Some(Keeps::Film) => format!("{size}  \u{00B7}  {long}{about}"),
                Some(Keeps::Still) => size,
                Some(Keeps::Sound | Keeps::Moving) => long,
                Some(Keeps::Words) => String::new(),
            };
            let words = self.into.map(|f| f.name.to_string()).into_iter().chain((!words.is_empty()).then_some(words)).collect::<Vec<_>>().join("  \u{00B7}  ");
            line(p, &words, &TextStyle { size: 14.0, weight: 600, color: WHITE, ellipsis: false, ..TextStyle::default() });
        }
        let idle = self.job.is_none() && self.made.is_none();
        if let Some((file, (was, is))) = &self.made {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            line(p, &trf("Saved: {}", &[&name]), &TextStyle { color: DONE, ..small });
            line(p, &trf("{} before, {} now", &[&size_text(*was), &size_text(*is)]), &small);
        } else if let (true, Some(why)) = (idle, &self.failed) {
            line(p, why, &TextStyle { color: TROUBLE, ..small });
        } else if let (true, Some(c)) = (idle, c) {
            let other = match keeps {
                None => None,
                Some(Keeps::Film) => (!c.there && !c.copy).then(|| tr("The picture is written anew for this type.")),
                Some(Keeps::Sound) => Some(tr("Only the sound is saved, without the picture.")),
                Some(Keeps::Moving) => Some(tr("A moving picture without sound. It is made smaller, as such files get big.")),
                Some(Keeps::Still) => Some(tr("One picture is saved: the one you see now.")),
                Some(Keeps::Words) => Some(tr("The subtitles inside the video are saved.")),
            };
            let words = match (self.goal, self.goal.mb()) {
                _ if other.is_some() => other.unwrap_or_default().into(),
                (_, Some(mb)) if c.long => trf("Too long to fit in {} MB: choose a part of it.", &[&mb]),
                (Goal::Source, _) if c.there => tr("Nothing has been changed yet.").into(),
                _ if c.there => tr("The video is fine already, send it as it is.").into(),
                _ if c.copy => tr("The picture is taken over as it is: lossless and quick.").into(),
                (_, Some(_)) => tr("Made as sharp as fits.").into(),
                _ => tr("The picture is written anew, with no difference you can see.").into(),
            };
            line(p, &words, &small);
            if let packs @ [_, ..] = self.needs() {
                line(p, &trf("{} is downloaded first, only this once ({} MB).", &[&packs::names(packs), &packs::mb(packs)]), &TextStyle { color: WHITE, ..small });
            }
            if let Some(at) = earlier {
                line(p, &trf("To stay lossless, it starts at {}.", &[&moment(at)]), &small);
            }
        }
        if idle && matches!(keeps, None | Some(Keeps::Film)) && self.cut() && self.from > 0.0 && (earlier.is_some() || self.exact) {
            let b = RectF { y, h: 26.0, ..r };
            if show {
                let words = RectF { w: b.w - 52.0, ..b };
                let st = kit::fitting(p, tr("Start exactly where I chose"), TextStyle { ellipsis: true, color: WHITE, ..small }, words.w, 10.5);
                p.text(tr("Start exactly where I chose"), words, &st);
                widgets::switch_at(p, b.x + b.w, b.y + 13.0, if self.exact { 1.0 } else { 0.0 }, self.look(b));
                hits.push((b, Hit::Exact));
            }
            y += 34.0;
        }
        let half = (r.w - 8.0) / 2.0;
        if self.made.is_some() {
            if show {
                for (i, (words, hit)) in [(tr("Show in its folder"), Hit::Folder), (tr("Open"), Hit::Open)].into_iter().enumerate() {
                    let b = RectF { x: r.x + i as f32 * (half + 8.0), y, w: half, h: BUTTON_H };
                    widgets::button_in(p, &self.ptr, b, words);
                    hits.push((b, hit));
                }
            }
            y += BUTTON_H + 10.0;
        }
        if let Some((step, part)) = self.job {
            if step != Step::Converting {
                y += words_at(p, &step_text(step, None), RectF { y, ..r }, &TextStyle { color: WHITE, ..small }, show) + 6.0;
            }
            if show {
                let accent = p.theme.accent;
                p.progress(RectF { y: y + 6.0, h: 6.0, w: r.w - 52.0, ..r }, part, accent);
                let st = TextStyle { size: 12.5, color: WHITE, align: Align::Right, ..TextStyle::default() };
                p.text(&percent((part * 100.0) as u32), RectF { x: r.x + r.w - 48.0, y, w: 48.0, h: 18.0 }, &st);
            }
            y += 26.0;
            y += words_at(p, tr("You can close the window; you'll be told when it's done."), RectF { y, ..r }, &small, show) + 10.0;
        }
        y += 2.0;
        if show {
            if self.job.is_some() {
                let b = RectF { y, h: BUTTON_H, ..r };
                widgets::button_in(p, &self.ptr, b, tr("Stop"));
                hits.push((b, Hit::Stop));
            } else {
                let w = widgets::button_w(p, tr("Reset")).min(half);
                let b = RectF { y, w, h: BUTTON_H, ..r };
                self.button_or_not(p, b, tr("Reset"), self.touched(), false, Hit::Reset, hits);
                let b = RectF { x: r.x + w + 8.0, y, w: r.w - w - 8.0, h: BUTTON_H };
                let words = if self.needs().is_empty() { tr("Save") } else { tr("Download and save") };
                self.button_or_not(p, b, words, self.can_save(), true, Hit::Save, hits);
            }
        }
        y + BUTTON_H - from
    }

    #[allow(clippy::too_many_arguments)]
    fn button_or_not(&self, p: &mut Painter, b: RectF, words: &str, can: bool, main: bool, hit: Hit, hits: &mut Vec<(RectF, Hit)>) {
        if !can {
            p.round_rect(b, widgets::R_CONTROL, faint(0x0A));
            p.text(words, b, &TextStyle { size: 13.0, color: faint(0x5C), align: Align::Center, ..TextStyle::default() });
            return;
        }
        if main {
            widgets::main_button(p, &self.ptr, b, words);
        } else {
            widgets::button_in(p, &self.ptr, b, words);
        }
        hits.push((b, hit));
    }
}

fn words_at(p: &mut Painter, words: &str, r: RectF, st: &TextStyle, show: bool) -> f32 {
    let Some(l) = p.lines(words, r.w, st) else { return 0.0 };
    let mut m = DWRITE_TEXT_METRICS::default();
    if unsafe { l.GetMetrics(&mut m) }.is_err() {
        return 0.0;
    }
    if show {
        p.draw_lines(&l, r.x, r.y, st.color);
    }
    m.height.ceil()
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
