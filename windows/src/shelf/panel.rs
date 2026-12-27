use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE};

use super::{Item, News, Shelf, look, same, with, without_moved};
use crate::clipboard::dragout::{self, DragPayload};
use crate::config::{Rgba, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::image::upload_pbgra;
use crate::search::shell::show_in_folder;
use crate::tools::panel::fitted;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit::{self, CAPTION_H, PAD};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::{kept, log};

pub const CARD_H: f32 = 2.0 * PAD + HEAD + 8.0 + TILE_H;
const EMPTY_H: f32 = 2.0 * PAD + CAPTION_H + 6.0 + 18.0;
const HEAD: f32 = 26.0;
const TILE_H: f32 = 81.0;
const TILE_MIN: f32 = 80.0;
const GAP: f32 = 6.0;
const PICTURE: f32 = 44.0;
const SWITCH_W: f32 = 112.0;
const MOVED_AFTER: Duration = Duration::from_millis(1500);

const GLYPH_FILE: char = '\u{E7C3}';

#[derive(Clone, Debug, PartialEq)]
pub enum ShelfAction {
    Show(String),
    Drag(String),
    Remove(String),
    All,
    DragAll,
    Moves(bool),
    Clear,
}

#[derive(Default)]
pub struct ShelfPanel {
    items: Vec<Item>,
    moves: bool,
    file: Option<PathBuf>,
    pictures: HashMap<String, ID2D1Bitmap1>,
    gone: HashSet<String>,
    dragged: bool,
    scroll: f32,
    trouble: Option<&'static str>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn switch_w(p: &Painter) -> f32 {
    let st = TextStyle { size: 12.0, weight: 600, ..TextStyle::default() };
    let words = [tr("Copy"), tr("Move")].map(|w| p.text_width(w, &st).ceil() + 16.0);
    (2.0 * words[0].max(words[1])).max(SWITCH_W)
}

fn sign(p: &mut Painter, r: RectF, icon: LineIcon, color: Rgba, title: &str, detail: &str) {
    let theme = p.theme.clone();
    let mid = r.y + r.h / 2.0;
    p.line_icon(icon, RectF { y: mid - 45.0, h: 33.0, ..r }, 32.0, color);
    let st = TextStyle { size: 14.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    p.text(title, RectF { y: mid - 4.0, h: 20.0, ..r }, &st);
    p.text(detail, RectF { y: mid + 17.0, h: 18.0, ..r }, &TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..st });
}

impl ShelfPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn load(&mut self, file: PathBuf) {
        if self.file.is_none() {
            Shelf { items: self.items, moves: self.moves } = kept::load(&file);
            self.file = Some(file);
        }
    }

    fn set(&mut self, items: Vec<Item>) {
        if items == self.items {
            return;
        }
        self.items = items;
        self.pictures.retain(|p, _| self.items.iter().any(|i| i.path == *p));
        self.save();
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &Shelf { items: self.items.clone(), moves: self.moves }) {
            log::debug(&format!("keeping the shelf failed: {e}"));
        }
    }

    fn look(&self, wait: Duration, tx: &EventSender) {
        if self.items.is_empty() {
            return;
        }
        let all: Vec<String> = self.items.iter().map(|i| i.path.clone()).collect();
        let bare = all.iter().filter(|p| !self.pictures.contains_key(*p)).cloned().collect();
        look(all, bare, wait, tx.clone());
    }

    fn take(&mut self, files: &[String]) {
        let (items, all) = with(&self.items, files);
        self.trouble = (!all).then_some(k!("The shelf is full"));
        self.gone.retain(|g| !files.contains(g));
        self.set(items);
    }

    fn drag(&mut self, files: Vec<String>, tx: &EventSender) {
        let files: Vec<String> = files.into_iter().filter(|f| !self.gone.contains(f)).collect();
        if files.is_empty() {
            return;
        }
        self.trouble = None;
        let ours = |i: &Item| files.iter().any(|f| same(f, &i.path));
        match dragout::drag(DragPayload::Files(&files), if self.moves { dragout::MOVE } else { DROPEFFECT_COPY }) {
            Ok(Some(DROPEFFECT_NONE)) => {
                let items = self.items.iter().map(|i| Item { out: i.out || ours(i), ..i.clone() }).collect();
                self.set(items);
                self.look(MOVED_AFTER, tx);
            }
            Ok(None) => {}
            Ok(_) if !self.moves => {}
            Ok(Some(_)) => {
                let items = self.items.iter().filter(|i| !ours(i)).cloned().collect();
                self.set(items);
            }
            Err(e) => log::debug(&format!("drag out of the shelf failed: {e}")),
        }
    }

    fn draw_place(&self, p: &mut Painter, r: RectF) {
        let accent = p.theme.accent;
        p.round_rect(r, kit::CARD_R, faint(accent, 0x2E));
        p.dashed_rect(r, kit::CARD_R, 1.5, accent);
        sign(p, r, LineIcon::Shelf, accent, tr("Keep on the shelf"), tr("To drag out again anywhere"));
    }

    fn draw_head(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let mut right = r.x + r.w;
        let mut push = |p: &mut Painter, label: &str, a: ShelfAction| {
            let w = kit::button_w(p, false, label);
            let b = RectF { x: right - w, w, ..r };
            kit::button(p, b, None, label);
            hits.push(HitRegion { rect: b, action: Action::Shelf(a), drag: false });
            right = b.x - GAP;
        };
        push(p, tr("Clear"), ShelfAction::Clear);
        if self.items.len() > 1 {
            push(p, tr("Drag all"), ShelfAction::All);
        }
        self.draw_switch(p, RectF { w: right - r.x, ..r }, hits);
        right -= switch_w(p) + GAP;
        let left = RectF { w: right - r.x, ..r };
        match self.trouble {
            Some(t) => p.text(tr(t), left, &TextStyle { size: 12.5, color: theme.text, ..TextStyle::default() }),
            None => kit::icon_caption(p, left, LineIcon::Shelf, &format!("{} \u{00B7} {}", tr("File shelf"), self.items.len())),
        }
    }

    fn draw_switch(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let sw = switch_w(p);
        let whole = RectF { x: r.x + r.w - sw, w: sw, ..r };
        kit::face(p, whole, false);
        let w = sw / 2.0;
        for (i, (label, moves)) in [(tr("Copy"), false), (tr("Move"), true)].into_iter().enumerate() {
            let half = RectF { x: whole.x + i as f32 * w, w, ..whole };
            let on = self.moves == moves;
            let (mark, radius) = (half.inset(2.0), kit::BUTTON_R - 1.0);
            if on {
                p.round_rect(mark, radius, faint(theme.accent, 0x40));
            }
            p.light_as(mark, radius);
            let color = if on { theme.text } else { theme.subtext };
            p.text(label, half, &TextStyle { size: 12.0, weight: 600, color, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: half, action: Action::Shelf(ShelfAction::Moves(moves)), drag: false });
        }
    }

    fn draw_tile(&self, p: &mut Painter, r: RectF, i: &Item, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let gone = self.gone.contains(&i.path);
        p.round_rect(r, kit::ROW_R, faint(theme.text, if gone { 0x06 } else { 0x0E }));
        let place = RectF { x: r.x + (r.w - PICTURE) / 2.0, y: r.y + 9.0, w: PICTURE, h: PICTURE };
        match self.pictures.get(&i.path).filter(|_| !gone) {
            Some(b) => {
                let px = unsafe { b.GetPixelSize() };
                p.image(b, fitted((px.width, px.height), place), 4.0);
            }
            None => p.icon(GLYPH_FILE, place, 26.0, theme.subtext),
        }
        let st = TextStyle { size: 11.0, color: if gone { theme.subtext } else { theme.text }, align: Align::Center, ..TextStyle::default() };
        let words = if gone { tr("Not there now").into() } else { i.name() };
        p.text(&words, RectF { x: r.x + 6.0, y: r.y + r.h - 24.0, w: r.w - 12.0, h: 18.0 }, &st);
        hits.push(HitRegion { rect: r, action: Action::Shelf(ShelfAction::Show(i.path.clone())), drag: false });
        let x = RectF { x: r.x + r.w - 21.0, y: r.y + 1.0, w: 20.0, h: 20.0 };
        p.line_icon(LineIcon::Close, x, 13.0, theme.subtext);
        hits.push(HitRegion { rect: x, action: Action::Shelf(ShelfAction::Remove(i.path.clone())), drag: false });
    }

    fn draw_tiles(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let across = (((r.w + GAP) / (TILE_MIN + GAP)) as usize).max(1);
        let w = (r.w + GAP) / across as f32 - GAP;
        let rows = self.items.len().div_ceil(across) as f32;
        self.scroll = self.scroll.min(rows * (TILE_H + GAP) - GAP - r.h).max(0.0);
        crate::ui::scroll::report(r, self.scroll, rows * (TILE_H + GAP) - GAP, false, TILE_H + GAP);
        p.push_clip(r);
        let mut mine = Vec::new();
        for (n, i) in self.items.iter().enumerate() {
            let (col, row) = ((n % across) as f32, (n / across) as f32);
            let t = RectF { x: r.x + col * (w + GAP), y: r.y + row * (TILE_H + GAP) - self.scroll, w, h: TILE_H };
            if t.y + t.h > r.y && t.y < r.y + r.h {
                self.draw_tile(p, t, i, &mut mine);
            }
        }
        p.pop_clip();
        hits.extend(mine.into_iter().filter_map(|h| {
            let top = h.rect.y.max(r.y);
            let low = (h.rect.y + h.rect.h).min(r.y + r.h);
            (low > top).then_some(HitRegion { rect: RectF { y: top, h: low - top, ..h.rect }, ..h })
        }));
    }
}

impl Panel for ShelfPanel {
    fn id(&self) -> PanelId {
        PanelId::Shelf
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.load(data_dir().join("shelf.json"));
        self.look(Duration::ZERO, ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.dragged = false;
        self.trouble = None;
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if self.dragged {
            return self.draw_place(p, area);
        }
        kit::card(p, area);
        let inner = area.inset(PAD);
        if self.items.is_empty() {
            let st = TextStyle { size: 12.5, color: p.theme.subtext, ..TextStyle::default() };
            kit::icon_caption(p, RectF { h: CAPTION_H, ..inner }, LineIcon::Shelf, tr("File shelf"));
            p.text(tr("Drag files over the island to keep them here, then drag them out anywhere"), RectF { y: inner.y + CAPTION_H + 6.0, h: 18.0, ..inner }, &st);
            return;
        }
        self.draw_head(p, RectF { h: HEAD, ..inner }, hits);
        self.draw_tiles(p, RectF { y: inner.y + HEAD + 8.0, h: inner.h - HEAD - 8.0, ..inner }, hits);
    }

    fn part_height(&self) -> Option<f32> {
        Some(if self.items.is_empty() && !self.dragged { EMPTY_H } else { CARD_H })
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Shelf(a) = a else { return false };
        match a {
            ShelfAction::Show(path) => {
                if !self.gone.contains(path) {
                    show_in_folder(path);
                }
            }
            ShelfAction::Drag(path) => self.drag(vec![path.clone()], ctx.tx),
            ShelfAction::DragAll => self.drag(self.items.iter().map(|i| i.path.clone()).collect(), ctx.tx),
            ShelfAction::Remove(path) => {
                let items = self.items.iter().filter(|i| i.path != *path).cloned().collect();
                self.trouble = None;
                self.set(items);
            }
            ShelfAction::Moves(on) => {
                self.moves = *on;
                self.trouble = None;
                self.save();
            }
            ShelfAction::All => self.trouble = Some(k!("Hold it down and drag")),
            ShelfAction::Clear => {
                self.trouble = None;
                self.set(Vec::new());
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let AppEvent::Shelf(news) = e else { return false };
        match news {
            News::Over { convert, .. } => return !std::mem::replace(&mut self.dragged, !convert) && !convert,
            News::Left => return std::mem::take(&mut self.dragged),
            News::Dropped { convert: true, .. } => return false,
            News::Dropped { files, .. } | News::Keep(files) => {
                self.dragged = false;
                self.load(data_dir().join("shelf.json"));
                self.take(files);
                self.look(Duration::ZERO, ctx.tx);
            }
            News::Looked(looked) => {
                self.gone = looked.iter().filter(|(_, there)| !there).map(|(p, _)| p.clone()).collect();
                let items = without_moved(&self.items, looked);
                self.set(items);
            }
            News::Picture { of, size, pixels } => match upload_pbgra(ctx.dev, size.0, size.1, pixels) {
                Ok(b) => {
                    self.pictures.insert(of.clone(), b);
                }
                Err(e) => log::debug(&format!("shelf picture failed: {e}")),
            },
        }
        true
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * (TILE_H + GAP);
        true
    }

    fn takes_over(&self) -> bool {
        self.dragged
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ui::painter::shot;

    #[test]
    fn what_is_dropped_is_there_again_next_time() {
        let file = kept::test_file("shelf");
        let mut s = ShelfPanel::new();
        s.load(file.clone());
        assert!(!s.moves, "files are only moved once that was chosen");
        s.moves = true;
        s.take(&["D:/a.txt".into(), "D:/b".into()]);
        let mut again = ShelfPanel::new();
        again.load(file.clone());
        assert_eq!(again.items, s.items);
        assert_eq!((again.items.len(), again.moves), (2, true));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn copy_and_move_light_up_in_the_shape_of_the_chosen_one() {
        let area = RectF { x: 0.0, y: 0.0, w: 500.0, h: 200.0 };
        shot::take("shelf-light", 500, 200, |p| {
            for moves in [false, true] {
                let s = ShelfPanel { moves, ..ShelfPanel::default() };
                let mut hits = Vec::new();
                p.keep_shapes();
                s.draw_switch(p, RectF { h: HEAD, ..area }, &mut hits);
                let shapes = p.take_shapes();
                for h in &hits {
                    let (x, y) = (h.rect.x + h.rect.w / 2.0, h.rect.y + h.rect.h / 2.0);
                    let light = crate::ui::hover::target(&hits, &shapes, area, x, y);
                    assert_eq!(light, Some((h.rect.inset(2.0), kit::BUTTON_R - 1.0)), "{:?}", h.action);
                }
            }
        });
    }

    pub(crate) fn filled(p: &mut Painter) -> ShelfPanel {
        let mut s = ShelfPanel::new();
        let names = ["Holiday photo.jpg", "Report 2026.docx", "Budget.xlsx", "Song.mp3", "Sunset.png", "Trip plan.pdf", "Project", "A very long name of a file.txt"].map(crate::i18n::samples::made_up);
        s.items = names.iter().map(|n| Item { path: format!("D:/{n}"), out: false }).collect();
        let looks = [
            (1, '\u{E8A5}', Rgba(0x2B, 0x7C, 0xD3, 0xFF)),
            (2, '\u{E80A}', Rgba(0x21, 0x8C, 0x5A, 0xFF)),
            (3, '\u{E8D6}', Rgba(0xE0, 0x5A, 0x8A, 0xFF)),
            (5, '\u{EA90}', Rgba(0xD2, 0x3B, 0x3B, 0xFF)),
            (6, '\u{E8B7}', Rgba(0xE8, 0xA8, 0x38, 0xFF)),
            (7, '\u{E8A5}', Rgba(0x6C, 0x74, 0x80, 0xFF)),
        ];
        for (i, glyph, c) in looks {
            let icon = shot::app_icon(p, 88, glyph, c);
            s.pictures.insert(s.items[i].path.clone(), icon);
        }
        for (i, kind) in [(0, 1), (4, 3)] {
            let photo = shot::landscape(p, 112, 76, kind);
            s.pictures.insert(s.items[i].path.clone(), photo);
        }
        s
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_shelf() {
        shot::tab(PanelId::Shelf, |p, area, hits| filled(p).draw(p, area, hits));
    }

    #[test]
    #[ignore = "for scripts/film.py"]
    fn film_shelf() {
        let mut over = ShelfPanel { dragged: true, ..ShelfPanel::default() };
        shot::tab_as("film-shelf-000", PanelId::Shelf, |p, area, hits| over.draw(p, area, hits));
        shot::tab_as("film-shelf-001", PanelId::Shelf, |p, area, hits| {
            let mut s = filled(p);
            s.items.truncate(1);
            s.draw(p, area, hits);
        });
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn look_shelf() {
        let small = std::env::var("NP_WIDTH").is_ok_and(|w| w == "520");
        let mut s = ShelfPanel { dragged: !small, ..ShelfPanel::default() };
        shot::tab(PanelId::Shelf, |p, area, hits| s.draw(p, area, hits));
    }
}
