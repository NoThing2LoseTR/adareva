use std::time::{Duration, Instant};

use super::{MOST, file, found, has, opens, picture, sorted, toggled, with_suggested};
use crate::config::{AiApp, IslandCfg, Rgba};
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::{OPEN_EXTRA_MOST, RectF};
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::search::shell::Shell;
use crate::search::{AppItem, News};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::reorder::{End, Reorder};
use crate::ui::tabs::{content_height, content_width};

const TILE_MIN: f32 = 190.0;
const TILE_H: f32 = 50.0;
const GAP: f32 = 8.0;
const ROWS: usize = 4;
const BAR_ROOM: f32 = 9.0;
const RADIUS: f32 = kit::CARD_R;
const ICON: f32 = 28.0;
const REMOVE_W: f32 = 28.0;
const HEAD_H: f32 = 30.0;
const ROW_H: f32 = 32.0;
const ROW_ICON: f32 = 20.0;
const ADD_EXTRA: f32 = 130.0;
const EDGE: f32 = 22.0;
const EDGE_SPEED: f32 = 420.0;
const READ_BACK: Duration = Duration::from_secs(3);
const GLYPH_DONE: char = '\u{E73E}';
const GLYPH_TROUBLE: char = '\u{E783}';

#[derive(Clone, Debug, PartialEq)]
pub enum AppAction {
    Open(usize),
    Remove(usize),
    Adding(bool),
    Find,
    Toggle(usize),
    File,
}

pub struct AppsPanel {
    list: Vec<AiApp>,
    start: Option<Vec<AppItem>>,
    shell: Option<Shell>,
    adding: bool,
    field: Field,
    suggest: bool,
    saved: Option<(Vec<AiApp>, Instant)>,
    scroll: f32,
    popups: Vec<PopupKind>,
    order: Reorder,
    area: RectF,
    pointer: (f32, f32),
    edge: Option<Instant>,
    usual: (f32, f32),
}

fn room(island: &IslandCfg) -> (f32, f32) {
    (content_width(island), content_height(island.expanded_h))
}

impl Default for AppsPanel {
    fn default() -> Self {
        AppsPanel {
            list: Vec::new(),
            start: None,
            shell: None,
            adding: false,
            field: Field::default(),
            suggest: false,
            saved: None,
            scroll: 0.0,
            popups: Vec::new(),
            order: Reorder::default(),
            area: RectF::default(),
            pointer: (0.0, 0.0),
            edge: None,
            usual: room(&IslandCfg::default()),
        }
    }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn columns(w: f32) -> usize {
    (((w + GAP) / (TILE_MIN + GAP)).floor() as usize).max(1)
}

fn tile(i: usize, cols: usize, area: RectF, scroll: f32) -> RectF {
    let w = (area.w - GAP * (cols - 1) as f32) / cols as f32;
    RectF { x: area.x + (i % cols) as f32 * (w + GAP), y: area.y + (i / cols) as f32 * (TILE_H + GAP) - scroll, w, h: TILE_H }
}

fn height(n: usize, cols: usize) -> f32 {
    n.div_ceil(cols) as f32 * (TILE_H + GAP) - GAP
}

fn grip(tile: RectF) -> RectF {
    RectF { w: tile.w - REMOVE_W - 4.0, ..tile }
}

fn seen(r: RectF, view: RectF) -> RectF {
    let top = r.y.max(view.y);
    RectF { y: top, h: ((r.y + r.h).min(view.y + view.h) - top).max(0.0), ..r }
}

impl AppsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn tiles(&self) -> usize {
        self.list.len() + usize::from(self.list.len() < MOST)
    }

    fn read_start(&mut self, ctx: &Ctx) {
        self.shell.get_or_insert_with(|| Shell::start(ctx.tx.clone())).apps();
    }

    fn save(&mut self) {
        let toml = crate::ai::apps_toml(&self.list);
        match crate::settings::edit::save_keys("apps", &[("list", &toml), ("suggested", "true")]) {
            Ok(_) => {
                self.saved = Some((self.list.clone(), Instant::now()));
                crate::settings::window::reread();
            }
            Err(e) => log::debug(&format!("keeping the apps failed: {e}")),
        }
    }

    fn open(&self, i: usize, ctx: &mut Ctx) {
        let Some(app) = self.list.get(i) else { return };
        if file::is_file(&app.target) {
            file::open(app.name.clone(), app.target.clone(), ctx.tx.clone());
        } else if !crate::taskbar::pins::invoke_item(&app.target) {
            log::debug("apps: the app did not start");
        }
        ctx.tx.send(AppEvent::CloseIsland);
    }

    fn set_adding(&mut self, on: bool, ctx: &mut Ctx) {
        self.drop_drag();
        self.adding = on;
        self.scroll = 0.0;
        self.field.text.clear();
        if on {
            self.read_start(ctx);
            self.field.focus(ctx.hwnd);
        } else {
            self.field.release();
        }
    }

    fn keys(&self) -> Vec<String> {
        self.list.iter().map(|a| a.target.clone()).collect()
    }

    fn follow(&mut self) {
        let (area, count) = (self.area, self.list.len());
        let cols = columns(area.w);
        let at = (self.pointer.0, self.pointer.1 + self.scroll);
        if let Some((from, to)) = self.order.drag(at, count, RectF { h: height(count, cols), ..area }, |i| tile(i, cols, area, 0.0)) {
            let app = self.list.remove(from);
            self.list.insert(to, app);
        }
    }

    fn scroll_at_the_edge(&mut self) {
        let y = self.pointer.1 - self.area.y;
        let way = if y < EDGE { -1.0 } else if y > self.area.h - EDGE { 1.0 } else { 0.0 };
        if !self.order.dragging() || way == 0.0 {
            self.edge = None;
            return;
        }
        let now = Instant::now();
        if let Some(before) = self.edge.replace(now) {
            self.scroll += way * EDGE_SPEED * (now - before).as_secs_f32().min(0.05);
        }
    }

    fn put_back(&mut self, before: &[String]) {
        self.list.sort_by_key(|a| before.iter().position(|k| *k == a.target).unwrap_or(usize::MAX));
    }

    fn drop_drag(&mut self) {
        if let Some(End::Dropped(before)) = self.order.end() {
            self.put_back(&before);
        }
        self.order = Reorder::default();
    }

    fn draw_tile(&self, p: &mut Painter, r: RectF, lift: f32, i: usize) {
        let theme = p.theme.clone();
        let app = &self.list[i];
        let part = |a: f32| (a * lift).round() as u8;
        if lift > 0.01 {
            p.round_rect(RectF { x: r.x - 1.5, y: r.y + 5.0 * lift, w: r.w + 3.0, h: r.h + 1.0 }, RADIUS + 1.0, Rgba(0, 0, 0, part(28.0)));
            p.round_rect(RectF { y: r.y + 2.0 * lift, ..r }, RADIUS, Rgba(0, 0, 0, part(46.0)));
            p.round_rect(r, RADIUS, faint(theme.tint, part(235.0)));
        }
        p.round_rect(r, RADIUS, faint(theme.text, kit::CARD_FILL + part(16.0)));
        if lift > 0.01 {
            p.round_rect_stroke(r, RADIUS, 1.0, faint(theme.accent, part(130.0)));
        }
        let icon = RectF { x: r.x + 12.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON };
        match crate::ui::app_icons::get(picture(app)) {
            Some(bmp) => p.scaled_image(&bmp, icon),
            None => p.line_icon(LineIcon::Apps, icon, 22.0, theme.subtext),
        }
        let remove = RectF { x: r.x + r.w - REMOVE_W - 4.0, w: REMOVE_W, ..r };
        p.line_icon(LineIcon::Close, remove, 14.0, theme.subtext);
        if !self.order.dragging() {
            p.light_as(RectF { y: r.y + (r.h - REMOVE_W) / 2.0, h: REMOVE_W, ..remove }, kit::ROW_R);
        }
        let name_x = icon.x + ICON + 10.0;
        let st = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
        p.text(&app.name, RectF { x: name_x, w: remove.x - name_x - 2.0, ..r }, &st);
    }

    fn draw_add_tile(&self, p: &mut Painter, r: RectF, view: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.dashed_rect(r, RADIUS, 1.3, faint(theme.text, 0x40));
        p.light_as(r, RADIUS);
        let st = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
        let label = tr("Add an app");
        let w = (p.text_width(label, &st).ceil() + 26.0).min(r.w - 16.0);
        let x = r.x + (r.w - w) / 2.0;
        p.line_icon(LineIcon::Plus, RectF { x, w: 18.0, ..r }, 16.0, theme.accent);
        p.text(label, RectF { x: x + 26.0, w: w - 26.0, ..r }, &st);
        hits.push(HitRegion { rect: seen(r, view), action: Action::App(AppAction::Adding(true)), drag: false });
    }

    fn draw_tiles(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        if self.list.is_empty() {
            self.draw_add_tile(p, RectF { h: TILE_H, ..area }, area, hits);
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.line_icon(LineIcon::Apps, RectF { y: area.y + TILE_H + 26.0, h: 38.0, ..area }, 34.0, faint(theme.subtext, 0x66));
            p.text(tr("Keep the apps you use most here"), RectF { y: area.y + TILE_H + 70.0, h: 20.0, ..area }, &st);
            return;
        }
        let whole = area;
        let count = self.tiles();
        let area = if height(count, columns(area.w)) > area.h + 0.5 { RectF { w: area.w - BAR_ROOM, ..area } } else { area };
        if self.area != area {
            self.drop_drag();
            self.area = area;
        }
        let cols = columns(area.w);
        let all = height(count, cols);
        self.scroll_at_the_edge();
        self.scroll = self.scroll.min(all - area.h).max(0.0);
        if self.order.dragging() {
            self.follow();
        }
        crate::ui::scroll::report(whole, self.scroll, all, false, TILE_H + GAP);
        let tiles = RectF { h: height(self.list.len(), cols), ..area };
        self.order.step(&self.keys(), tiles, |i| tile(i, cols, area, 0.0), crate::ui::hover::animations_on());

        p.push_clip(area);
        if let Some(i) = self.order.gap() {
            p.round_rect_stroke(tile(i, cols, area, self.scroll), RADIUS, 1.25, faint(theme.accent, 0x60));
        }
        let mut above = None;
        for (i, app) in self.list.iter().enumerate() {
            let slot = tile(i, cols, area, 0.0);
            let (at, lift) = self.order.place(&app.target, slot);
            let r = RectF { y: at.y - self.scroll, ..at };
            if self.order.floating() == Some(app.target.as_str()) {
                above = Some((r, lift, i));
            } else if r.y + r.h > area.y && r.y < area.y + area.h {
                self.draw_tile(p, r, lift, i);
            }
            if !self.order.dragging() {
                let r = tile(i, cols, area, self.scroll);
                let open = grip(r);
                hits.push(HitRegion { rect: seen(open, area), action: Action::App(AppAction::Open(i)), drag: false });
                hits.push(HitRegion { rect: seen(RectF { x: open.x + open.w, w: REMOVE_W, ..r }, area), action: Action::App(AppAction::Remove(i)), drag: false });
            }
        }
        if self.list.len() < MOST {
            let r = tile(self.list.len(), cols, area, self.scroll);
            if r.y < area.y + area.h {
                self.draw_add_tile(p, r, area, hits);
            }
        }
        if let Some((r, lift, i)) = above {
            self.draw_tile(p, r, lift, i);
        }
        p.pop_clip();
    }

    fn draw_list(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { h: HEAD_H, ..area };
        let back_w = kit::button_w(p, false, tr("Close"));
        let back = RectF { x: head.x + head.w - back_w, w: back_w, ..head };
        kit::button(p, back, None, tr("Close"));
        hits.push(HitRegion { rect: back, action: Action::App(AppAction::Adding(false)), drag: false });
        let file_w = kit::button_w(p, true, tr("Choose a file"));
        let file = RectF { x: back.x - GAP - file_w, w: file_w, ..head };
        kit::button(p, file, Some(LineIcon::Folder), tr("Choose a file"));
        p.light_as(file, kit::BUTTON_R);
        hits.push(HitRegion { rect: file, action: Action::App(AppAction::File), drag: false });
        let find = RectF { w: file.x - head.x - GAP, ..head };
        kit::field(p, find, self.field.active());
        p.line_icon(LineIcon::Search, RectF { x: find.x + 6.0, w: 20.0, ..find }, 15.0, theme.subtext);
        self.field.draw(p, RectF { x: find.x + 32.0, w: find.w - 42.0, ..find }, tr("Find an app"), 12.5);
        hits.push(HitRegion { rect: find, action: Action::App(AppAction::Find), drag: false });

        let view = RectF { y: area.y + HEAD_H + GAP, h: area.h - HEAD_H - GAP, ..area };
        let say = |p: &mut Painter, words: &str| {
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(words, RectF { h: ROW_H * 2.0, ..view }, &st);
        };
        let Some(start) = &self.start else {
            say(p, "…");
            return;
        };
        let shown = found(start, &self.field.text);
        if shown.is_empty() {
            say(p, tr("No matches"));
            return;
        }
        let all = shown.len() as f32 * ROW_H;
        self.scroll = self.scroll.min(all - view.h).max(0.0);
        crate::ui::scroll::report(view, self.scroll, all, false, ROW_H);
        p.push_clip(view);
        for (k, &i) in shown.iter().enumerate() {
            let row = RectF { y: view.y + k as f32 * ROW_H - self.scroll, h: ROW_H, ..view };
            if row.y + row.h <= view.y || row.y >= view.y + view.h {
                continue;
            }
            let app = &start[i];
            let chosen = has(&self.list, app);
            if chosen {
                p.round_rect(RectF { y: row.y + 1.0, h: row.h - 2.0, ..row }, kit::ROW_R, faint(theme.accent, 0x2E));
            }
            let target = super::entry(app).target;
            let icon = RectF { x: row.x + 10.0, y: row.y + (row.h - ROW_ICON) / 2.0, w: ROW_ICON, h: ROW_ICON };
            match crate::ui::app_icons::get(&target) {
                Some(bmp) => p.scaled_image(&bmp, icon),
                None => p.line_icon(LineIcon::Apps, icon, 17.0, theme.subtext),
            }
            let mark = RectF { x: row.x + row.w - 34.0, w: 30.0, ..row };
            if chosen {
                p.line_icon(LineIcon::Check, mark, 16.0, theme.accent);
            } else {
                p.line_icon(LineIcon::Plus, mark, 16.0, theme.subtext);
            }
            let st = TextStyle { size: 12.5, weight: if chosen { 600 } else { 400 }, color: theme.text, ..TextStyle::default() };
            let name_x = icon.x + ROW_ICON + 12.0;
            p.text(&app.name, RectF { x: name_x, w: mark.x - name_x - 4.0, ..row }, &st);
            hits.push(HitRegion { rect: seen(row, view), action: Action::App(AppAction::Toggle(i)), drag: false });
        }
        p.pop_clip();
    }

    fn take_start(&mut self, apps: &[AppItem]) {
        let apps = sorted(apps.to_vec());
        if std::mem::take(&mut self.suggest) {
            self.list = with_suggested(&self.list, &apps);
            self.save();
        }
        self.start = Some(apps);
    }

    fn press(&mut self, x: f32, y: f32) -> bool {
        if self.adding || self.list.is_empty() || !self.area.contains(x, y) {
            return false;
        }
        let (area, cols) = (self.area, columns(self.area.w));
        let at = (x, y + self.scroll);
        let Some(i) = (0..self.list.len()).find(|&i| grip(tile(i, cols, area, 0.0)).contains(at.0, at.1)) else { return false };
        self.pointer = (x, y);
        self.order.press(self.keys(), i, tile(i, cols, area, 0.0), at);
        true
    }

    fn on_file(&mut self, n: &super::News) -> bool {
        let before = self.list.clone();
        let (glyph, title, detail) = match n {
            super::News::Picked(path) => {
                let (list, name) = file::with_file(&self.list, path, self.start.as_deref().unwrap_or_default());
                self.list = list;
                (GLYPH_DONE, name, tr("It is on the Apps tab now"))
            }
            super::News::NotOpened(name) => (GLYPH_TROUBLE, name.clone(), tr("The file couldn't be opened. Was it moved or deleted?")),
        };
        self.popups.push(PopupKind::Note { glyph, title, detail: detail.into() });
        self.list != before
    }
}

impl Panel for AppsPanel {
    fn id(&self) -> PanelId {
        PanelId::Apps
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        crate::ui::app_icons::start(ctx.tx.clone());
        self.usual = room(&ctx.cfg.island);
        if self.saved.as_ref().is_some_and(|(list, at)| *list != ctx.cfg.apps.list && at.elapsed() < READ_BACK) {
            return;
        }
        self.saved = None;
        self.list = ctx.cfg.apps.list.iter().filter(|a| opens(&a.target)).take(MOST).cloned().collect();
        if !ctx.cfg.apps.suggested {
            self.suggest = true;
            self.read_start(ctx);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.drop_drag();
        self.adding = false;
        self.field.release();
        self.field.text.clear();
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if self.adding {
            self.draw_list(p, area, hits);
        } else {
            self.draw_tiles(p, area, hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::App(a) = a else { return false };
        match a {
            AppAction::Open(i) => self.open(*i, ctx),
            AppAction::Remove(i) => {
                if *i < self.list.len() {
                    self.list.remove(*i);
                    self.save();
                }
            }
            AppAction::Adding(on) => self.set_adding(*on, ctx),
            AppAction::Find => self.field.focus(ctx.hwnd),
            AppAction::File => file::pick(ctx.tx.clone()),
            AppAction::Toggle(i) => {
                if let Some(app) = self.start.as_ref().and_then(|s| s.get(*i)) {
                    self.list = toggled(&self.list, app);
                    self.save();
                }
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Search(News::Apps(apps)) => {
                let before = self.list.len();
                self.take_start(apps);
                self.adding || self.list.len() != before
            }
            AppEvent::Apps(n) => {
                if self.on_file(n) {
                    self.save();
                }
                true
            }
            _ => false,
        }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.adding || !self.field.active() {
            return false;
        }
        match c {
            '\u{1b}' if self.field.text.is_empty() => self.set_adding(false, ctx),
            '\r' => {
                let one = self.start.as_ref().map(|s| found(s, &self.field.text)).filter(|f| f.len() == 1 && !self.field.text.trim().is_empty());
                if let Some(i) = one.and_then(|f| f.first().copied()) {
                    return self.on_action(&Action::App(AppAction::Toggle(i)), ctx);
                }
            }
            c => {
                self.field.on_char(c, ctx.hwnd);
                self.scroll = 0.0;
            }
        }
        true
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard() || self.order.dragging()
    }

    fn tick_ms(&self) -> Option<u32> {
        self.order.moving().then_some(16)
    }

    fn on_press(&mut self, x: f32, y: f32, _ctx: &mut Ctx) -> bool {
        if crate::ui::touch::from_finger() {
            return false;
        }
        self.press(x, y)
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        self.follow();
    }

    fn on_press_end(&mut self, let_go: bool, ctx: &mut Ctx) -> bool {
        match self.order.end() {
            Some(End::Click(i)) => {
                if let_go {
                    self.open(i, ctx);
                }
                false
            }
            Some(End::Dropped(before)) => {
                if !let_go {
                    self.put_back(&before);
                } else if self.keys() != before {
                    self.save();
                }
                true
            }
            None => false,
        }
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * if self.adding { ROW_H } else { TILE_H + GAP };
        true
    }

    fn open_extra(&self) -> f32 {
        if self.adding {
            return ADD_EXTRA;
        }
        let cols = columns(self.usual.0);
        let rows = self.tiles().div_ceil(cols).min(ROWS);
        (height(rows * cols, cols) - self.usual.1).clamp(0.0, OPEN_EXTRA_MOST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_tiles_go_in_a_row_of_the_usual_open_island_and_three_in_a_wide_one() {
        assert_eq!(columns(504.0), 2);
        assert_eq!(columns(644.0), 3);
        assert_eq!(columns(100.0), 1);
        let area = RectF { x: 16.0, y: 46.0, w: 504.0, h: 198.0 };
        let last = tile(3, 2, area, 0.0);
        assert!((last.x + last.w - (area.x + area.w)).abs() < 0.01, "the row fills the width");
        assert_eq!(last.y, area.y + TILE_H + GAP);
        assert_eq!(tile(2, 2, area, 20.0).y, area.y + TILE_H + GAP - 20.0);
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_apps() {
        use crate::i18n::samples::made_up;
        crate::ui::painter::shot::speak();
        let app = |name: &'static str| AppItem { name: made_up(name).into(), id: format!("Example.{}!App", name.replace(' ', "")) };
        let start = sorted(["Calculator", "KDE Connect", "Bitwarden", "Vesktop", "Paint", "Notepad", "Photos", "Settings", "Terminal"].map(app).to_vec());
        let mut a = AppsPanel::new();
        a.list = start.iter().take(9).map(super::super::entry).collect();
        a.start = Some(start);
        a.on_file(&super::super::News::Picked(format!(r"C:\Betikler\{}.vbs", made_up("Start Vesktop"))));
        crate::ui::painter::shot::tab_tall("tab-apps", PanelId::Apps, a.open_extra(), |p, area, hits| a.draw(p, area, hits));
        let area = a.area;
        a.press(area.x + 30.0, area.y + 25.0);
        a.on_press_move(area.x + 210.0, area.y + 70.0);
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(16));
            crate::ui::painter::shot::tab_tall("tab-apps-dragging", PanelId::Apps, a.open_extra(), |p, area, hits| a.draw(p, area, hits));
        }
        a.drop_drag();
        a.adding = true;
        crate::ui::painter::shot::tab_tall("tab-apps-adding", PanelId::Apps, a.open_extra(), |p, area, hits| a.draw(p, area, hits));
    }

    #[test]
    fn the_island_opens_for_four_rows_and_more_of_them_scroll() {
        let with = |n: usize| AppsPanel { list: (0..n).map(|i| AiApp { name: format!("App {i}"), target: format!(r"C:\{i}.exe"), ..AiApp::default() }).collect(), ..AppsPanel::new() };
        let (w, h) = room(&IslandCfg::default());
        assert_eq!(columns(w), 3);
        assert_eq!((with(0).open_extra(), with(5).open_extra(), with(8).open_extra()), (0.0, 0.0, 0.0));
        let extra = with(9).open_extra();
        assert_eq!(h + extra, height(12, 3));
        assert_eq!((with(11).open_extra(), with(20).open_extra()), (extra, extra));
        let area = RectF { x: 14.0, y: 55.0, w, h: h + extra };
        for (n, bar) in [(11, false), (12, true)] {
            let mut a = with(n);
            crate::ui::painter::shot::take("apps-rows", 616, 320, |p| a.draw(p, area, &mut Vec::new()));
            assert_eq!(a.area.w < area.w, bar, "{n}: the scrollbar beside the tiles");
            a.on_wheel(-120 * 9);
            crate::ui::painter::shot::take("apps-rows", 616, 320, |p| a.draw(p, area, &mut Vec::new()));
            assert_eq!(a.scroll > 0.0, bar, "{n}");
        }
        let mut adding = with(9);
        adding.adding = true;
        assert_eq!(adding.open_extra(), ADD_EXTRA);
    }

    fn five() -> AppsPanel {
        let app = |name: &str| AiApp { name: name.into(), target: format!(r"C:\{name}.exe"), ..AiApp::default() };
        AppsPanel { list: ["a", "b", "c", "d", "e"].map(app).to_vec(), ..AppsPanel::new() }
    }

    fn names(a: &AppsPanel) -> String {
        a.list.iter().map(|x| x.name.as_str()).collect()
    }

    #[test]
    fn a_dragged_tile_takes_another_place_and_x_stays_a_click() {
        let area = RectF { x: 16.0, y: 46.0, w: 504.0, h: 200.0 };
        let mut a = five();
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("apps-drag", 536, 260, |p| a.draw(p, area, &mut hits));
        assert_eq!(hits.len(), 11, "five tiles with their ×, and the one to add");
        let x = hits.iter().find(|h| h.action == Action::App(AppAction::Remove(0))).unwrap().rect;
        assert!(!a.press(x.x + 5.0, x.y + 5.0));
        assert!(!a.press(area.x + 252.0, area.y + 10.0), "between two tiles");
        let to = tile(3, 2, area, 0.0);
        assert!(a.press(area.x + 20.0, area.y + 20.0));
        a.on_press_move(area.x + 22.0, area.y + 21.0);
        assert!(!a.holds_open() && names(&a) == "abcde");
        a.on_press_move(to.x + 24.0, to.y + 22.0);
        assert_eq!(names(&a), "bcdae");
        assert!(a.holds_open() && a.tick_ms().is_some());
        hits.clear();
        crate::ui::painter::shot::take("apps-dragged", 536, 260, |p| a.draw(p, area, &mut hits));
        assert_eq!(hits.len(), 1, "nothing to click on a tile meanwhile");
        a.drop_drag();
        assert_eq!(names(&a), "abcde");
        assert!(!a.holds_open());
    }

    #[test]
    fn a_tile_held_at_the_edge_scrolls_the_tab() {
        let area = RectF { x: 16.0, y: 46.0, w: 300.0, h: 110.0 };
        let mut a = five();
        let mut hits = Vec::new();
        let mut draw = |a: &mut AppsPanel| crate::ui::painter::shot::take("apps-edge", 332, 170, |p| a.draw(p, area, &mut hits));
        draw(&mut a);
        assert!(a.press(area.x + 20.0, area.y + 20.0));
        a.on_press_move(area.x + 20.0, area.y + area.h - 4.0);
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(16));
            draw(&mut a);
            if a.scroll > 150.0 {
                break;
            }
        }
        assert!(a.scroll > 150.0, "{}", a.scroll);
        assert_eq!(names(&a), "bcdea", "it went down with the tab");
    }

    #[test]
    fn a_picked_file_goes_on_the_tab_and_says_so() {
        use super::super::News;
        let mut a = AppsPanel::new();
        assert!(a.on_file(&News::Picked(r"C:\Betikler\vesktop.vbs".into())));
        assert_eq!(a.list.iter().map(|x| (x.name.as_str(), x.target.as_str())).collect::<Vec<_>>(), [("vesktop", r"C:\Betikler\vesktop.vbs")]);
        let said = |a: &mut AppsPanel| match a.take_popups().as_slice() {
            [PopupKind::Note { title, detail, .. }] => (title.clone(), detail.clone()),
            other => panic!("{other:?}"),
        };
        assert_eq!(said(&mut a).0, "vesktop");
        assert!(!a.on_file(&News::Picked(r"C:\Betikler\vesktop.vbs".into())));
        assert_eq!(a.list.len(), 1);
        assert_eq!(said(&mut a).0, "vesktop");
        assert!(!a.on_file(&News::NotOpened("vesktop".into())));
        assert!(said(&mut a).1.contains("couldn't be opened"));
        assert_eq!(a.list.len(), 1, "it stays: its disk may only be away");
    }

    #[test]
    fn what_is_scrolled_out_is_not_clicked() {
        let view = RectF { x: 0.0, y: 50.0, w: 100.0, h: 100.0 };
        assert_eq!(seen(RectF { x: 0.0, y: 30.0, w: 100.0, h: 40.0 }, view), RectF { x: 0.0, y: 50.0, w: 100.0, h: 20.0 });
        assert_eq!(seen(RectF { x: 0.0, y: 200.0, w: 100.0, h: 40.0 }, view).h, 0.0);
    }
}
