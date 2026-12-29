use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::kind::Kind;
use super::scan::lock;
use super::tree::{ALL, Part, Tree, What};
use super::{Look as Scan, map, place};
use crate::config::Rgba;
use crate::events::EventSender;
use crate::i18n::{count, decimal, percent, tr, trf};
use crate::layout::RectF;
use crate::settings::widgets::{self, Look, Pointer, R_CONTROL, WHITE, faint, lit};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::upkeep::history;

const WAY_Y: f32 = 94.0;
const WAY_H: f32 = 34.0;
pub const TOP: f32 = WAY_Y + WAY_H + 12.0;
const BELOW: f32 = 12.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 36.0;
const DIR_H: f32 = 48.0;
const END_H: f32 = 30.0;
const ROOM: f32 = 16.0;
const DOT: f32 = 10.0;
const MOST_FILES: usize = 20_000;
const MOST_PARTS: usize = 300;
const OLD: i64 = 3600;
const MEANT: Duration = Duration::from_millis(600);
const GAP: u64 = 1 << 30;

const RED: Rgba = Rgba(0x7A, 0x26, 0x20, 0xFF);
const RED_SURE: Rgba = Rgba(0xD9, 0x2D, 0x20, 0xFF);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    View(bool),
    Enter(u32),
    Pick(u32),
    Again,
    Stop,
    Show(What),
    Bin(What, bool),
    Job(&'static str),
    Apps,
    Slide,
}

pub struct Frame<'a> {
    pub ptr: &'a Pointer,
    pub scroll: f32,
    pub now: i64,
    pub size: (f32, f32),
    pub bar: RectF,
}

#[derive(Default)]
struct Shown {
    of: Option<(u64, u32, bool, i32, i32)>,
    files: Vec<u32>,
    rest: u64,
    parts: Vec<Part>,
    kinds: Vec<Kind>,
    tiles: Vec<map::Tile>,
    may_go: bool,
    games: bool,
}

#[derive(Default)]
pub struct Disk {
    look: Option<Arc<Scan>>,
    seen: i64,
    folders: bool,
    at: u32,
    back: Vec<String>,
    pick: Option<u32>,
    asked: Option<Instant>,
    shown: RefCell<Shown>,
}

impl Drop for Disk {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Disk {
    pub fn enter(&mut self, tx: &EventSender) {
        self.asked = None;
        let fresh = self.look.as_ref().is_some_and(|l| !l.over() || self.seen == 0 || chrono::Local::now().timestamp() - self.seen < OLD);
        if !fresh {
            self.again(tx);
        }
    }

    fn again(&mut self, tx: &EventSender) {
        if let Some(l) = &self.look {
            let t = lock(&l.tree);
            if self.back.is_empty() {
                self.back = t.way(self.at).into_iter().map(String::from).collect();
            }
        }
        self.leave();
        (self.look, self.seen, self.at, self.pick) = (Some(super::begin(tx)), 0, ALL, None);
        *self.shown.borrow_mut() = Shown::default();
    }

    fn leave(&mut self) {
        if let Some(l) = self.look.take() {
            l.stop();
        }
    }

    pub fn hear(&mut self) {
        let Some(look) = &self.look else { return };
        if look.over() && self.seen == 0 {
            self.seen = chrono::Local::now().timestamp();
        }
        let t = lock(&look.tree);
        if !self.back.is_empty() {
            if let Some(d) = t.find(&self.back) {
                (self.at, self.back) = (d, Vec::new());
            } else if look.over() {
                self.back.clear();
            }
        }
        while self.at != ALL && t.a_dir(self.at).is_none_or(|d| d.size == 0) {
            self.at = t.a_dir(self.at).map_or(ALL, |d| d.up);
        }
        if self.pick.is_some_and(|f| t.a_file(f).is_none_or(|f| f.size == 0)) {
            self.pick = None;
        }
    }

    pub fn press(&mut self, hit: Hit, tx: &EventSender) -> bool {
        let asked = self.asked.take();
        match hit {
            Hit::View(folders) => {
                let other = self.folders != folders;
                self.folders = folders;
                other
            }
            Hit::Enter(d) => {
                self.back.clear();
                (self.at, self.pick) = (d, None);
                true
            }
            Hit::Pick(f) => {
                self.pick = Some(f);
                false
            }
            Hit::Again => {
                self.again(tx);
                true
            }
            Hit::Stop => {
                if let Some(l) = &self.look {
                    l.stop();
                }
                false
            }
            Hit::Show(what) => {
                self.show(what);
                false
            }
            Hit::Bin(_, false) => {
                self.asked = Some(Instant::now());
                false
            }
            Hit::Bin(what, true) => {
                match (asked, &self.look) {
                    (Some(at), Some(look)) if at.elapsed() >= MEANT => _ = super::recycle(look, what, tx),
                    _ => self.asked = asked,
                }
                false
            }
            Hit::Job(_) | Hit::Apps | Hit::Slide => false,
        }
    }

    fn show(&self, what: What) {
        let Some(look) = &self.look else { return };
        let path = super::path(&lock(&look.tree), what);
        match (what, path) {
            (What::File(_), Some(p)) => crate::search::shell::show_in_folder(&p),
            (_, Some(p)) => crate::upkeep::window::shell_open(&p, ""),
            _ => {}
        }
    }

    fn rows(&self, a: RectF, bar: f32) -> RectF {
        let top = TOP + if self.folders { 6.0 } else { HEAD_H };
        RectF { y: top, h: (bar - BELOW - top - if self.folders { 6.0 } else { 0.0 }).max(0.0), ..a }
    }

    pub fn room(&self, bar: f32) -> f32 {
        self.rows(RectF { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, bar).h
    }

    pub fn slid(&self, y: f32, all: f32, bar: f32) -> f32 {
        let r = self.rows(RectF { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, bar);
        let h = thumb(r.h, all);
        ((y - r.y - h / 2.0) / (r.h - h).max(1.0)).clamp(0.0, 1.0) * (all - r.h).max(0.0)
    }

    fn fill(&self, look: &Scan, map: RectF) {
        let of = Some((look.news(), self.at, self.folders, map.w as i32, map.h as i32));
        let mut s = self.shown.borrow_mut();
        if s.of == of {
            return;
        }
        let t = lock(&look.tree);
        *s = Shown { of, may_go: t.whole_may_go(self.at), games: t.holds_games(self.at), ..Shown::default() };
        if self.folders {
            s.parts = t.parts(&[self.at], MOST_PARTS).remove(0);
            s.kinds = t.kinds_of(&s.parts);
            s.tiles = map::tiles(&t, &s.parts, [map.x, map.y, map.w, map.h].map(f64::from));
        } else {
            (s.files, s.rest) = t.largest(self.at, MOST_FILES);
        }
    }

    pub fn draw(&self, p: &mut Painter, a: RectF, f: &Frame, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        let Some(look) = &self.look else { return 0.0 };
        let list = RectF { y: TOP, h: (f.bar.y - BELOW - TOP).max(0.0), ..a };
        let side = RectF { w: (a.w * 0.36).clamp(216.0, 330.0).round(), ..list };
        let map = RectF { x: side.x + side.w + 12.0, w: a.w - side.w - 12.0, ..list };
        self.fill(look, map);
        self.draw_head(p, a, look, f, hits);
        let s = self.shown.borrow();
        let t = lock(&look.tree);
        self.draw_way(p, a, &t, f, hits);
        let rows = self.rows(if self.folders { side } else { a }, f.bar.y);
        let all = if self.folders {
            widgets::card(p, side);
            p.round_rect(map, R_CONTROL, Rgba(0, 0, 0, 0x40));
            self.draw_map(p, &t, &s, f, hits);
            self.draw_dirs(p, rows, &t, &s, f, hits)
        } else {
            widgets::card(p, list);
            self.draw_files(p, rows, look, &t, &s, f, hits)
        };
        if all > rows.h {
            slider(p, rows, all, f, hits);
        }
        if if self.folders { s.parts.is_empty() } else { s.files.is_empty() } {
            let words = if !look.over() { tr("Looking…") } else { tr("No file larger than 1 MB here") };
            p.text(words, RectF { h: rows.h.min(90.0), ..rows }, &TextStyle { size: 13.0, color: faint(0x96), align: Align::Center, ..TextStyle::default() });
        }
        self.draw_foot(p, look, &t, &s, f, hits);
        all
    }

    fn draw_head(&self, p: &mut Painter, a: RectF, look: &Scan, f: &Frame, hits: &mut Vec<(RectF, Hit)>) {
        let over = look.over();
        let (label, hit) = if over { (tr("Scan again"), Hit::Again) } else { (tr("Stop"), Hit::Stop) };
        let b = widgets::button_at(p, f.ptr, a.x + a.w, 47.0, label);
        hits.push((b, hit));
        let head = RectF { w: b.x - a.x - ROOM, ..a };
        p.text(tr("Disk space"), RectF { y: 26.0, h: 38.0, ..head }, &TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() });
        let (found, files) = {
            let t = lock(&look.tree);
            (t.a_dir(ALL).map_or(0, |d| d.size), t.count)
        };
        let words = if over {
            let mut all: Vec<String> = look.disks.iter().map(|d| trf("{}: {} free", &[&d.name.trim_end_matches(':'), &size(d.free)])).collect();
            all.push(trf("Files: {}", &[&count(files)]));
            if self.seen > 0 {
                all.push(trf("Scanned: {}", &[&history::clock(self.seen)]));
            }
            all.join(" · ")
        } else {
            let part = (found * 100 / look.full().max(1)).min(99);
            trf("Looking through the disks: {} · Files: {}", &[&percent(part), &count(files)])
        };
        p.text(&words, RectF { y: 64.0, h: 20.0, ..a }, &TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() });
        if !over {
            let track = RectF { y: 87.0, h: 3.0, ..a };
            p.progress(track, (found as f32 / look.full().max(1) as f32).min(0.99), p.theme.accent);
        }
    }

    fn draw_way(&self, p: &mut Painter, a: RectF, t: &Tree, f: &Frame, hits: &mut Vec<(RectF, Hit)>) {
        let cy = WAY_Y + WAY_H / 2.0;
        let names = [tr("Files"), tr("Folders")];
        let w = widgets::segments_width(p, &names);
        let segs = widgets::segments(p, f.ptr, a.x + a.w - w, cy, &names, Some(usize::from(self.folders)));
        hits.extend(segs.into_iter().zip([false, true]).map(|(r, folders)| (r, Hit::View(folders))));

        let accent = p.theme.accent;
        let st = |last: bool| TextStyle { size: 13.5, weight: if last { 600 } else { 400 }, color: if last { WHITE } else { accent }, align: Align::Center, ..TextStyle::default() };
        let (here, link) = (st(true), st(false));
        let mut steps = vec![ALL];
        steps.extend(t.steps(self.at));
        let words: Vec<String> = steps.iter().map(|&d| dir_name(t, d)).collect();
        let widths: Vec<f32> = words.iter().enumerate().map(|(i, n)| p.text_width(n, if i + 1 == words.len() { &here } else { &link }).ceil() + 14.0).collect();
        const BETWEEN: f32 = 14.0;
        let room = a.w - w - ROOM;
        let mut from = 1.min(words.len());
        let wide = |from: usize| widths[0] + widths[from..].iter().map(|w| w + BETWEEN).sum::<f32>() + if from > 1 { 24.0 + BETWEEN } else { 0.0 };
        while from + 1 < words.len() && wide(from) > room {
            from += 1;
        }
        let mut x = a.x - 7.0;
        let end = a.x + room;
        for i in std::iter::once(0).chain(from..words.len()) {
            if i > 0 {
                p.text("›", RectF { x, y: WAY_Y, w: BETWEEN, h: WAY_H }, &TextStyle { size: 13.5, color: faint(0x8C), align: Align::Center, ..TextStyle::default() });
                x += BETWEEN;
            }
            if i > 1 && i == from {
                p.text("…", RectF { x, y: WAY_Y, w: 24.0, h: WAY_H }, &TextStyle { size: 13.5, color: faint(0x8C), align: Align::Center, ..TextStyle::default() });
                x += 24.0;
                p.text("›", RectF { x, y: WAY_Y, w: BETWEEN, h: WAY_H }, &TextStyle { size: 13.5, color: faint(0x8C), align: Align::Center, ..TextStyle::default() });
                x += BETWEEN;
            }
            let r = RectF { x, y: cy - 14.0, w: widths[i].min(end - x).max(20.0), h: 28.0 };
            let last = i + 1 == words.len();
            if !last {
                let look = f.ptr.look(r);
                if look != Look::Idle {
                    p.round_rect(r, R_CONTROL, lit(0x00, look));
                }
                hits.push((r, Hit::Enter(steps[i])));
            }
            p.text(&words[i], r, if last { &here } else { &link });
            x += widths[i];
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_files(&self, p: &mut Painter, rows: RectF, look: &Scan, t: &Tree, s: &Shown, f: &Frame, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        let c = Columns::of(rows);
        let head = TextStyle { size: 12.0, weight: 600, color: faint(0x96), ..TextStyle::default() };
        let line = RectF { y: rows.y - HEAD_H, h: HEAD_H, ..rows };
        p.text(tr("File"), c.name.on(line), &head);
        p.text(tr("Where"), c.place.on(line), &head);
        if let Some(when) = c.when {
            p.text(tr("Last changed"), when.on(line), &head);
        }
        p.text(tr("Size"), c.size.on(line), &TextStyle { color: WHITE, align: Align::Right, ..head });
        widgets::hairline(p, rows.x + 1.0, rows.y - 1.0, rows.w - 2.0);

        let mut ends = Vec::new();
        if s.rest > 0 && !s.files.is_empty() {
            ends.push(trf("All the smaller files together: {}", &[&size(s.rest)]));
        }
        if look.over() && self.at == ALL {
            let gap = look.unseen(t);
            if gap > GAP {
                ends.push(trf("What couldn't be looked into: {}", &[&size(gap)]));
            }
        }
        let tall = s.files.len() as f32 * ROW_H;
        p.push_clip(rows);
        let first = (f.scroll / ROW_H).max(0.0) as usize;
        let many = (rows.h / ROW_H) as usize + 2;
        let here = t.way(self.at).len();
        let (name, dim) = (TextStyle { size: 13.5, weight: 500, color: WHITE, ..TextStyle::default() }, TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() });
        for (i, &file) in s.files.iter().enumerate().skip(first).take(many) {
            let Some(it) = t.a_file(file) else { continue };
            let r = RectF { y: rows.y + i as f32 * ROW_H - f.scroll, h: ROW_H, ..rows };
            let hot = clip(r, rows);
            let on = self.pick == Some(file);
            if on || f.ptr.look(hot) != Look::Idle {
                p.round_rect(RectF { x: r.x + 1.0, w: r.w - 2.0, ..r }, 0.0, faint(if on { 0x18 } else { 0x0C }));
            }
            dot(p, c.name.x, r, t.kind_of(file));
            p.text(t.file_name(file), RectF { x: c.name.x + DOT + 10.0, w: c.name.w - DOT - 10.0, ..r }, &name);
            let names: Vec<String> = t.steps(it.dir).into_iter().skip(here).map(|d| dir_name(t, d)).collect();
            let at = if names.is_empty() { tr("In this folder").to_string() } else { short(&names, |s| p.text_width(s, &dim) <= c.place.w) };
            p.text(&at, c.place.on(r), &dim);
            if let Some(when) = c.when.filter(|_| it.changed > 0) {
                p.text(&history::ago(it.changed, f.now), when.on(r), &dim);
            }
            p.text(&size(it.size), c.size.on(r), &TextStyle { weight: 600, align: Align::Right, ..name });
            if hot.h > 0.0 {
                hits.push((hot, Hit::Pick(file)));
            }
        }
        for (i, words) in ends.iter().enumerate() {
            p.text(words, RectF { x: c.name.x, y: rows.y + tall + 4.0 + i as f32 * END_H - f.scroll, w: rows.w - 2.0 * ROOM, h: END_H }, &dim);
        }
        p.pop_clip();
        if s.files.is_empty() { 0.0 } else { tall + ends.len() as f32 * END_H + 8.0 }
    }

    fn draw_dirs(&self, p: &mut Painter, rows: RectF, t: &Tree, s: &Shown, f: &Frame, hits: &mut Vec<(RectF, Hit)>) -> f32 {
        let all = t.a_dir(self.at).map_or(0, |d| d.size).max(1);
        let most = s.parts.iter().map(|p| p.size).max().unwrap_or(1).max(1);
        let accent = p.theme.accent;
        p.push_clip(rows);
        for (i, part) in s.parts.iter().enumerate() {
            let r = RectF { x: rows.x + 6.0, y: rows.y + i as f32 * DIR_H - f.scroll, w: rows.w - 12.0, h: DIR_H - 2.0 };
            let hot = clip(r, rows);
            if hot.h <= 0.0 {
                continue;
            }
            let hit = press_of(part.what);
            let on = matches!((part.what, self.pick), (What::File(a), Some(b)) if a == b);
            if on || (hit.is_some() && f.ptr.look(hot) != Look::Idle) {
                p.round_rect(r, R_CONTROL, faint(if on { 0x18 } else { 0x0C }));
            }
            let inner = RectF { x: r.x + 10.0, w: r.w - 20.0 - 8.0, ..r };
            let much = TextStyle { size: 13.0, weight: 600, color: WHITE, align: Align::Right, ..TextStyle::default() };
            let words = size(part.size);
            let w = p.text_width(&words, &much).ceil() + 2.0;
            let top = RectF { y: r.y + 7.0, h: 20.0, ..inner };
            p.text(&words, top, &much);
            dot(p, inner.x, top, s.kinds[i]);
            p.text(&name_of(t, part.what), RectF { x: top.x + DOT + 8.0, w: top.w - DOT - 16.0 - w, ..top }, &TextStyle { size: 13.5, color: WHITE, ..TextStyle::default() });
            let share = percent((part.size as f64 / all as f64 * 100.0).round() as u64);
            p.text(&share, RectF { y: r.y + 28.0, h: 14.0, ..inner }, &TextStyle { size: 12.0, color: faint(0xA8), align: Align::Right, ..TextStyle::default() });
            let track = RectF { y: r.y + 33.0, h: 4.0, w: inner.w - 42.0, ..inner };
            p.round_rect(track, 2.0, faint(0x14));
            p.round_rect(RectF { w: (track.w * (part.size as f32 / most as f32)).max(3.0), ..track }, 2.0, accent);
            hits.extend(hit.map(|h| (hot, h)));
        }
        p.pop_clip();
        s.parts.len() as f32 * DIR_H
    }

    fn draw_map(&self, p: &mut Painter, t: &Tree, s: &Shown, f: &Frame, hits: &mut Vec<(RectF, Hit)>) {
        let boxes: Vec<RectF> = s.tiles.iter().map(|b| RectF { x: b.at[0] as f32 + 1.0, y: b.at[1] as f32 + 1.0, w: b.at[2] as f32 - 2.0, h: b.at[3] as f32 - 2.0 }).collect();
        let under = f.ptr.at.and_then(|(x, y)| boxes.iter().rposition(|r| r.contains(x, y)));
        for (i, (b, &r)) in s.tiles.iter().zip(&boxes).enumerate() {
            let hit = press_of(b.what);
            let [r_, g, bl] = b.kind.colour();
            let fill = if b.holds { Rgba(0x2F, 0x2F, 0x32, 0xFF) } else { Rgba(r_, g, bl, 0xFF) };
            p.round_rect(r, 3.0, fill);
            if hit.is_some() && under == Some(i) {
                p.round_rect(r, 3.0, faint(0x20));
            }
            if matches!((b.what, self.pick), (What::File(a), Some(c)) if a == c) {
                p.round_rect_stroke(r, 3.0, 2.0, WHITE);
            }
            let st = TextStyle { size: 13.0, weight: 500, color: WHITE, ..TextStyle::default() };
            let inner = RectF { x: r.x + 7.0, y: r.y + 4.0, w: r.w - 12.0, h: 18.0 };
            if r.w > 46.0 && r.h > 25.0 {
                p.text(&name_of(t, b.what), inner, &st);
            }
            if !b.holds && r.w > 58.0 && r.h > 43.0 {
                p.text(&size(b.size), RectF { y: inner.y + 18.0, h: 16.0, ..inner }, &TextStyle { size: 12.0, weight: 400, ..st });
            }
            hits.extend(hit.map(|h| (r, h)));
        }
    }

    fn draw_foot(&self, p: &mut Painter, look: &Scan, t: &Tree, s: &Shown, f: &Frame, hits: &mut Vec<(RectF, Hit)>) {
        let what = self.pick.map_or(What::Dir(self.at), What::File);
        let sure = self.asked.is_some();
        let (note, act) = self.about(look, t, s, what, sure);
        let binned = (what == What::Dir(ALL) && look.binned() > 0 && !look.binning()).then(|| trf("Sent to the Recycle Bin: {}. Emptying it frees the room.", &[&size(look.binned())]));
        let act = if binned.is_some() { Some((tr("Choose that job"), Hit::Job("cop"))) } else { act };
        let note = binned.as_deref().unwrap_or(note);
        let bar = f.bar;
        let mut right = bar.x + bar.w;
        let y = bar.y + (bar.h - 34.0) / 2.0;
        if let Some((label, hit)) = act {
            let st = TextStyle { size: 13.0, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
            let r = RectF { x: right - p.text_width(label, &st).ceil() - 36.0, y, w: p.text_width(label, &st).ceil() + 36.0, h: 34.0 };
            if matches!(hit, Hit::Bin(..)) {
                let look = f.ptr.look(r);
                p.round_rect(r, R_CONTROL, if sure { RED_SURE } else { RED });
                p.round_rect(r, R_CONTROL, if look == Look::Hover { faint(0x14) } else { faint(0x00) });
                p.text(label, r, &st);
            } else {
                widgets::button_in(p, f.ptr, r, label);
            }
            hits.push((r, hit));
            right = r.x - 10.0;
        }
        if what != What::Dir(ALL) {
            let label = if self.pick.is_some() { tr("Show in its folder") } else { tr("Open the folder") };
            let w = widgets::button_w(p, label);
            let r = RectF { x: right - w, y, w, h: 34.0 };
            widgets::button_in(p, f.ptr, r, label);
            hits.push((r, Hit::Show(what)));
            right = r.x - 14.0;
        }
        let much = match what {
            What::Dir(d) => t.a_dir(d).map_or(0, |d| d.size),
            What::File(f) => t.a_file(f).map_or(0, |f| f.size),
            What::Rest => 0,
        };
        let words = RectF { x: bar.x, w: right - bar.x, ..bar };
        let small = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
        let (l, h) = crate::upkeep::window::lines(p, note, words.w, &small);
        #[cfg(test)]
        assert!(h <= 34.0 && words.w > 120.0, "{note} has {h} of 34, {} wide", words.w);
        let top = bar.y + ((bar.h - 19.0 - h) / 2.0).max(2.0);
        let st = TextStyle { size: 13.5, weight: 600, color: WHITE, ..TextStyle::default() };
        let much = size(much);
        let mw = p.text_width(&much, &st).ceil() + 2.0;
        let name = name_of(t, what);
        let nw = (p.text_width(&name, &st).ceil() + 2.0).min((words.w - mw - 10.0).max(40.0));
        p.text(&name, RectF { y: top, h: 19.0, w: nw, ..words }, &st);
        p.text(&much, RectF { x: words.x + nw + 10.0, y: top, h: 19.0, w: mw }, &TextStyle { color: faint(0xC8), ..st });
        if let Some(l) = l {
            p.draw_lines(&l, words.x, top + 19.0, small.color);
        }
    }

    fn about(&self, look: &Scan, t: &Tree, s: &Shown, what: What, sure: bool) -> (&'static str, Option<(&'static str, Hit)>) {
        let (kind, dir) = match what {
            What::Dir(ALL) => return (if self.folders { tr("Press a folder to look into it.") } else { tr("Press a file to see what can be done with it.") }, None),
            What::Dir(d) => (t.a_dir(d).map_or(Kind::Other, |d| d.kind), Some(d)),
            What::File(f) => (t.kind_of(f), None),
            What::Rest => (Kind::Other, None),
        };
        if look.binning() {
            return (tr("It is being put into the Recycle Bin…"), None);
        }
        let way = t.way(dir.unwrap_or_else(|| self.pick.and_then(|f| t.a_file(f)).map_or(ALL, |f| f.dir)));
        if let Some(job) = place::job(&way) {
            return (tr("Maintenance has a job that clears this place the right way."), Some((tr("Choose that job"), Hit::Job(job))));
        }
        match kind {
            Kind::Whole => return (tr("A whole disk. Press a folder to look into it."), None),
            Kind::System | Kind::Bin => return (tr("Windows uses it, so it isn't deleted from here."), None),
            Kind::Package => return (tr("It belongs to a program and goes when that is uninstalled."), Some((tr("Installed apps"), Hit::Apps))),
            _ => {}
        }
        if let Some(d) = dir {
            if t.a_dir(d).is_some_and(|d| d.fixed) {
                return (tr("The folder itself has to stay; what is in it can be deleted."), None);
            }
            if !look.over() {
                return (tr("It can be deleted once the scan is done."), None);
            }
            if !s.may_go {
                return (tr("Something in it belongs to Windows, so it isn't deleted as a whole."), None);
            }
        }
        if sure {
            return (tr("You can take it back out of the Recycle Bin."), Some((tr("Yes, into the Recycle Bin"), Hit::Bin(what, true))));
        }
        let note = match kind {
            Kind::Cache => tr("A cache: the program makes it anew when it needs it."),
            _ if dir.is_some() && s.games => tr("There are games in it, which won't work without it."),
            Kind::Game => tr("It belongs to a game, which won't work without it."),
            Kind::Program => tr("It belongs to a program, which may stop working without it."),
            Kind::Data => tr("A program's data: its settings and what it saved may go with it."),
            Kind::Cloud => tr("It is in OneDrive: deleted here, it is gone on your other devices too."),
            _ => tr("When you delete it, it goes into the Recycle Bin."),
        };
        (note, Some((tr("Into the Recycle Bin"), Hit::Bin(what, false))))
    }
}

struct Columns {
    name: Span,
    place: Span,
    when: Option<Span>,
    size: Span,
}

#[derive(Clone, Copy)]
struct Span {
    x: f32,
    w: f32,
}

impl Span {
    fn on(self, r: RectF) -> RectF {
        RectF { x: self.x, w: self.w, ..r }
    }
}

impl Columns {
    fn of(r: RectF) -> Columns {
        const SIZE: f32 = 82.0;
        const WHEN: f32 = 118.0;
        const BETWEEN: f32 = 14.0;
        let end = r.x + r.w - ROOM - 6.0;
        let size = Span { x: end - SIZE, w: SIZE };
        let when = (r.w >= 640.0).then(|| Span { x: size.x - BETWEEN - WHEN, w: WHEN });
        let x = r.x + ROOM;
        let room = when.map_or(size.x, |w| w.x) - BETWEEN - x;
        let name = Span { x, w: (room * 0.52).floor() };
        let place = Span { x: x + name.w + BETWEEN, w: room - name.w - BETWEEN };
        Columns { name, place, when, size }
    }
}

fn dot(p: &mut Painter, x: f32, line: RectF, kind: Kind) {
    let [r, g, b] = kind.colour();
    p.round_rect(RectF { x, y: line.y + (line.h - DOT) / 2.0, w: DOT, h: DOT }, 3.0, Rgba(r, g, b, 0xFF));
}

fn press_of(what: What) -> Option<Hit> {
    match what {
        What::Dir(d) => Some(Hit::Enter(d)),
        What::File(f) => Some(Hit::Pick(f)),
        What::Rest => None,
    }
}

fn size(bytes: u64) -> String {
    const GB: f64 = (1u64 << 30) as f64;
    match bytes as f64 / GB {
        n if n >= 1024.0 => format!("{} TB", decimal(n / 1024.0, 2)),
        n if n >= 99.95 => format!("{} GB", decimal(n, 0)),
        _ => crate::upkeep::size(bytes),
    }
}

fn name_of(t: &Tree, what: What) -> String {
    match what {
        What::Dir(d) => dir_name(t, d),
        What::File(f) => t.file_name(f).to_string(),
        What::Rest => tr("Smaller files").to_string(),
    }
}

fn dir_name(t: &Tree, d: u32) -> String {
    let name = t.dir_name(d);
    if d == ALL {
        return tr("All disks").into();
    }
    let depth = t.steps(d).len();
    if depth == 1 {
        return trf("Disk {}", &[&name.trim_end_matches(':')]);
    }
    if !t.a_dir(d).is_some_and(|d| d.fixed) {
        return name.into();
    }
    match (depth, name) {
        (2, "Users") => tr("Users"),
        (4, "Desktop") => tr("Desktop"),
        (4, "Documents") => tr("Documents"),
        (4, "Downloads") => tr("Downloads"),
        (4, "Pictures") => tr("Pictures"),
        (4, "Videos") => tr("Videos"),
        _ => name,
    }
    .into()
}

fn short(names: &[String], fits: impl Fn(&str) -> bool) -> String {
    let whole = names.join(" › ");
    if names.len() < 3 || fits(&whole) {
        return whole;
    }
    let mut out = String::new();
    for from in 2..names.len() {
        out = format!("{} › … › {}", names[0], names[from..].join(" › "));
        if fits(&out) {
            break;
        }
    }
    out
}

fn clip(r: RectF, to: RectF) -> RectF {
    let y = r.y.max(to.y);
    RectF { y, h: ((r.y + r.h).min(to.y + to.h) - y).max(0.0), ..r }
}

fn thumb(room: f32, all: f32) -> f32 {
    (room * room / all.max(1.0)).clamp(28.0f32.min(room), room)
}

fn slider(p: &mut Painter, rows: RectF, all: f32, f: &Frame, hits: &mut Vec<(RectF, Hit)>) {
    let track = RectF { x: rows.x + rows.w - 14.0, w: 14.0, ..rows };
    let h = thumb(rows.h, all);
    let y = rows.y + (rows.h - h) * (f.scroll / (all - rows.h)).clamp(0.0, 1.0);
    let wide = if f.ptr.look(track) == Look::Idle { 4.0 } else { 7.0 };
    p.round_rect(RectF { x: rows.x + rows.w - 4.0 - wide, y: y + 2.0, w: wide, h: h - 4.0 }, wide / 2.0, faint(if wide > 4.0 { 0x70 } else { 0x48 }));
    hits.push((track, Hit::Slide));
}

#[cfg(test)]
pub mod samples {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU64};

    use super::super::Space;
    use super::*;
    use crate::i18n::samples::in_english as en;

    const GB: u64 = 1 << 30;

    pub fn tree(now: i64) -> Tree {
        let mut t = Tree::new();
        let mut put = |path: &str, name: &str, gb: f64, days: i64| {
            let dir = path.split('/').fold(ALL, |up, n| {
                let mut way: Vec<String> = t.way(up).into_iter().map(String::from).collect();
                way.push(n.into());
                t.find(&way).unwrap_or_else(|| t.dir(up, n))
            });
            let size = (gb * GB as f64) as u64;
            if !name.is_empty() {
                t.file(dir, name, size, now - days * 86_400);
            }
            t.grow(dir, size);
            t.count += 1;
        };
        let (backups, films, records, ship) = (en("Yedekler", "Backups"), en("Filmler", "Films"), en("Ekran kayıtları", "Recordings"), en("Uzay gemisi", "Spaceship"));
        put(&format!("D:/{backups}/{}", en("Bilgisayar", "PC")), "yedek-2026-12.img", 212.0, 1);
        put(&format!("D:/{backups}/{}", en("Bilgisayar", "PC")), "yedek-2026-09.img", 168.0, 95);
        put(&format!("D:/{backups}/{}", en("Telefon", "Phone")), "telefon-yedek.zip", 74.0, 160);
        put(&format!("D:/SteamLibrary/steamapps/common/{ship}"), "veri.pak", 84.0, 70);
        put(&format!("D:/SteamLibrary/steamapps/common/{}", en("Ada", "Island")), "harita.pak", 57.0, 220);
        put(&format!("D:/{films}"), "film-01.mkv", 46.0, 400);
        put(&format!("D:/{films}"), "film-02.mkv", 39.0, 800);
        put(&format!("D:/{films}"), "aile-videolari.mp4", 29.0, 900);
        put("C:/Program Files (x86)/Steam/steamapps/common/Kale", "veri-01.pak", 62.0, 4);
        put("C:/Program Files (x86)/Steam/steamapps/common/Kale", "veri-02.pak", 41.0, 4);
        put("C:/Program Files (x86)/Steam/steamapps/common/Orman", "icerik.pak", 33.0, 66);
        put("C:/Program Files/Video Editor", "engine.dll", 1.4, 200);
        put("C:/Program Files/Video Editor", "", 11.0, 200);
        put("C:/Program Files/Blender", "", 9.0, 200);
        put("C:/Program Files/WindowsApps/Player", "", 0.3, 40);
        put(&format!("C:/Users/ada/Videos/{records}"), "ekran-kaydi-14-kasim.mp4", 21.0, 45);
        put(&format!("C:/Users/ada/Videos/{records}"), "ekran-kaydi-2-aralik.mp4", 18.0, 27);
        put("C:/Users/ada/Videos", "tatil.mov", 7.4, 130);
        put("C:/Users/ada/Downloads", "sistem-kurulumu.iso", 6.2, 240);
        put("C:/Users/ada/Downloads", "fotograflar-2024.zip", 8.1, 330);
        put("C:/Users/ada/Pictures/2025", "", 14.0, 100);
        put("C:/Users/ada/OneDrive", "sunum.pptx", 0.4, 10);
        put("C:/Users/ada/AppData/Local/Packages/Linux/LocalState", "ext4.vhdx", 9.8, 1);
        put("C:/Users/ada/AppData/Local/Microsoft/Outlook", "posta.ost", 4.6, 0);
        put("C:/Users/ada/AppData/Local/Browser/User Data/Default/Cache", "data_3", 3.4, 0);
        put("C:/Users/ada/AppData/Local/CrashDumps", "oyun.exe.4120.dmp", 0.9, 35);
        put("C:/Users/ada/AppData/Local/Temp", "kurulum.tmp", 1.2, 3);
        put("C:/Windows/System32", "", 16.0, 9);
        put("C:/Windows/WinSxS", "", 14.0, 9);
        put("C:/Windows/SoftwareDistribution/Download", "paket.cab", 3.9, 14);
        put("C:/ProgramData/Package Cache", "", 5.0, 14);
        put("C:", "pagefile.sys", 16.0, 0);
        put("C:", "hiberfil.sys", 12.7, 0);
        t.count = 1_912_345;
        t
    }

    pub fn disk(tree: Tree, over: bool, now: i64) -> Disk {
        let disks = vec![Space { name: "C:".into(), free: 189 * GB, all: 931 * GB / 2 }, Space { name: "D:".into(), free: 623 * GB, all: 1400 * GB }];
        let look = Scan { tree: Mutex::new(tree), stop: AtomicBool::new(false), over: AtomicBool::new(over), news: AtomicU64::new(1), disks, binning: AtomicBool::new(false), binned: AtomicU64::new(0) };
        let mut d = Disk::default();
        (d.look, d.seen) = (Some(Arc::new(look)), if over { now } else { 0 });
        d
    }

    impl Disk {
        pub fn go(&mut self, path: &str) -> &mut Disk {
            let way: Vec<String> = path.split('/').filter(|n| !n.is_empty()).map(String::from).collect();
            self.at = lock(&self.look.as_ref().unwrap().tree).find(&way).unwrap();
            (self.pick, self.asked) = (None, None);
            self
        }

        pub fn choose(&mut self, name: &str) -> &mut Disk {
            let t = lock(&self.look.as_ref().unwrap().tree);
            self.pick = (0..1000).find(|&i| t.file_name(i) == name);
            assert!(self.pick.is_some(), "{name}");
            drop(t);
            self
        }

        pub fn view(&mut self, folders: bool) -> &mut Disk {
            self.folders = folders;
            self
        }

        pub fn binned(&mut self, much: u64) -> &mut Disk {
            self.look.as_ref().unwrap().binned.store(much, std::sync::atomic::Ordering::Release);
            self
        }

        pub fn sure(&mut self) -> &mut Disk {
            self.asked = Some(Instant::now());
            self
        }

        pub fn said(&self) -> (&'static str, Option<Hit>) {
            let look = self.look.as_ref().unwrap();
            self.fill(look, RectF { x: 0.0, y: 0.0, w: 500.0, h: 500.0 });
            let what = self.pick.map_or(What::Dir(self.at), What::File);
            let (note, act) = self.about(look, &lock(&look.tree), &self.shown.borrow(), what, self.asked.is_some());
            (note, act.map(|(_, hit)| hit))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_500_000;

    #[test]
    fn all_but_windows_own_has_a_button_for_the_bin() {
        let mut d = samples::disk(samples::tree(NOW), true, NOW);
        let bin = |d: &Disk| matches!(d.said().1, Some(Hit::Bin(..)));
        for (file, may) in [
            ("yedek-2026-12.img", true),
            ("film-01.mkv", true),
            ("tatil.mov", true),
            ("sistem-kurulumu.iso", true),
            ("sunum.pptx", true),
            ("data_3", true),
            ("oyun.exe.4120.dmp", true),
            ("veri.pak", true),
            ("engine.dll", true),
            ("posta.ost", true),
            ("ext4.vhdx", true),
            ("pagefile.sys", false),
            ("paket.cab", false),
            ("kurulum.tmp", false),
        ] {
            d.choose(file);
            assert_eq!(bin(&d), may, "{file}: {:?}", d.said());
        }
        for (dir, may) in [("D:/Yedekler", true), ("D:/Filmler", true), ("C:/Users/ada/Videos/Ekran kayıtları", true), ("C:/Users/ada/Videos", false), ("C:/Users/ada", false), ("D:/SteamLibrary", true), ("C:/Program Files", false), ("C:/Program Files/Blender", true), ("C:/Windows/WinSxS", false), ("D:", false), ("", false)] {
            d.go(dir);
            assert_eq!(bin(&d), may, "{dir}: {:?}", d.said());
        }
        assert_eq!([d.go("D:/SteamLibrary").said().0, d.go("C:/Program Files (x86)/Steam").said().0], [tr("There are games in it, which won't work without it."); 2]);
        assert_eq!(d.go("D:/SteamLibrary/steamapps").said().0, tr("It belongs to a game, which won't work without it."));
        assert_eq!(d.go("C:/Program Files/Blender").said().0, tr("It belongs to a program, which may stop working without it."));
        assert_eq!(d.go("C:/Program Files/WindowsApps/Player").said().1, Some(Hit::Apps));
        assert_eq!(d.choose("paket.cab").said().1, Some(Hit::Job("update-onbellek")));
        assert_eq!(d.choose("kurulum.tmp").said().1, Some(Hit::Job("gecici")));
        let mut d = samples::disk(samples::tree(NOW), false, NOW);
        assert!(!bin(d.go("D:/Filmler")) && bin(d.choose("film-01.mkv")));
    }

    #[test]
    fn the_bin_takes_two_presses_and_a_double_click_is_one() {
        let (tx, _rx) = EventSender::new(Default::default());
        let mut d = samples::disk(samples::tree(NOW), true, NOW);
        let Some(first) = d.choose("film-01.mkv").said().1 else { panic!() };
        d.press(first, &tx);
        let Some(second) = d.said().1 else { panic!() };
        assert!(matches!((first, second), (Hit::Bin(a, false), Hit::Bin(b, true)) if a == b));
        d.press(second, &tx);
        assert!(d.asked.is_some() && !d.look.as_ref().unwrap().binning(), "too soon to be meant");
        d.press(Hit::View(false), &tx);
        assert!(d.asked.is_none());
    }

    #[test]
    fn what_is_gone_is_left_behind() {
        let mut d = samples::disk(samples::tree(NOW), true, NOW);
        d.go("D:/Filmler").choose("film-01.mkv");
        let (dir, file) = (d.at, d.pick.unwrap());
        lock(&d.look.as_ref().unwrap().tree).drop_file(file);
        d.hear();
        assert_eq!((d.at, d.pick), (dir, None));
        lock(&d.look.as_ref().unwrap().tree).drop_dir(dir);
        d.hear();
        let t = lock(&d.look.as_ref().unwrap().tree);
        assert_eq!(t.dir_name(d.at), "D:");
    }

    #[test]
    fn a_long_way_keeps_its_ends() {
        let names = ["C diski", "Users", "ada", "AppData", "Local"].map(String::from);
        assert_eq!(short(&names, |_| true), "C diski › Users › ada › AppData › Local");
        assert_eq!(short(&names, |s| s.chars().count() < 30), "C diski › … › AppData › Local");
        assert_eq!(short(&names, |_| false), "C diski › … › Local");
    }

    #[test]
    fn the_slider_reaches_both_ends() {
        let mut d = samples::disk(samples::tree(NOW), true, NOW);
        for folders in [false, true] {
            d.view(folders);
            let room = d.room(600.0);
            assert_eq!((d.slid(0.0, 5000.0, 600.0), d.slid(900.0, 5000.0, 600.0)), (0.0, 5000.0 - room));
            assert_eq!(d.slid(300.0, 10.0, 600.0), 0.0, "nothing to scroll");
        }
    }
}
