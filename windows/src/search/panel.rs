use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::index::Files;
use super::recent::Recent;
use super::shell::{Shell, show_in_folder};
use super::running::{Open, Opening, app_keys, launch_in_background, opening, windows_of};
use super::{AppItem, Found, News, Target, pages, rank, with_windows};
use crate::ai::{self, Face, Tile};
use crate::clipboard::watch::{Payload, write};
use crate::config::{Rgba, data_dir};
use crate::controls::system;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::net::url_encode;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::render::image::upload_pbgra;
use crate::taskbar::{pins, winwatch};
use crate::ui::app_icons;
use crate::ui::brand::Brands;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::tabs::TabWheel;

const FIELD_H: f32 = 34.0;
const FIELD_GAP: f32 = 8.0;
const ROW_H: f32 = 30.0;
const RECENT_HEAD: f32 = 22.0;
const RECENT_ROW: f32 = 26.0;
const COLUMNS: usize = 2;
const COLUMN_GAP: f32 = 12.0;
const FORGET_W: f32 = 24.0;
const ICON: f32 = 18.0;
const ICON_PX: i32 = 32;
const MOST_ICONS: usize = 300;
const DETAIL_W: f32 = 190.0;
const SHOW_W: f32 = 26.0;
const MOST_TYPED: usize = 1024;
const WEB: &str = "https://www.google.com/search?q=";
const WEB_NAME: &str = "Google";
const ASKED_ICON: f32 = 16.0;
const ASKED_NAME: f32 = 92.0;
const CHOICES: usize = 5;
const CHOICE_H: f32 = 34.0;

const GLYPH_APP: char = '\u{ECAA}';
const GLYPH_SETTINGS: char = '\u{E713}';
const GLYPH_FILE: char = '\u{E8A5}';
const GLYPH_WEB: char = '\u{E774}';
const GLYPH_FORGET: char = '\u{E711}';
const GLYPH_FOLDER: char = '\u{E838}';
const GLYPH_SUM: char = '\u{E8EF}';
const GLYPH_WINDOW: char = '\u{E737}';
const GLYPH_COPIED: char = '\u{E8C8}';
const GLYPH_NEW: char = '\u{E710}';
const WINDOW_IN: f32 = 28.0;

#[derive(Clone, Debug, PartialEq)]
pub enum SearchAction {
    Focus,
    Open(usize),
    Show(usize),
    Forget(usize),
    ForgetAll,
    Choices,
    Ask(usize),
}

#[derive(Default)]
pub struct SearchPanel {
    field: Field,
    apps: Vec<AppItem>,
    files: Vec<String>,
    no_files: bool,
    asked: u64,
    found: Vec<Found>,
    recent: Recent,
    selected: usize,
    web_meant: bool,
    failed: bool,
    scroll: f32,
    room: f32,
    seen: usize,
    wheel: TabWheel,
    rows: usize,
    icons: HashMap<String, ID2D1Bitmap1>,
    icons_asked: HashSet<String>,
    windows: HashMap<String, Open>,
    windows_asked: HashSet<String>,
    many: Vec<String>,
    shell: Option<Shell>,
    index: Option<Files>,
    assistants: Vec<Tile>,
    ask: String,
    choosing: bool,
    brands: RefCell<Brands>,
    popups: Vec<PopupKind>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn recent_fit(room: f32) -> (usize, f32) {
    let rows = ((room / RECENT_ROW).floor() as usize).max(1);
    (rows, room.max(RECENT_ROW) / rows as f32)
}

const WHEEL_STEP: f32 = ROW_H * 2.0;

fn scroll_to_show(scroll: f32, selected: usize, room: f32) -> f32 {
    let (top, bottom) = (selected as f32 * ROW_H, (selected + 1) as f32 * ROW_H);
    if top < scroll {
        top
    } else if bottom > scroll + room {
        bottom - room
    } else {
        scroll
    }
}

fn whole_rows(scroll: f32, room: f32) -> (usize, usize) {
    let first = (scroll / ROW_H - 0.001).ceil().max(0.0) as usize;
    let end = ((scroll + room) / ROW_H + 0.001).floor() as usize;
    (first, end.saturating_sub(1).max(first))
}

fn moved(selected: usize, key: VIRTUAL_KEY, rows: usize, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match key {
        VK_DOWN => (selected + 1).min(last),
        VK_UP => selected.saturating_sub(1),
        VK_NEXT => (selected + rows.max(1)).min(last),
        VK_PRIOR => selected.saturating_sub(rows.max(1)),
        _ => return None,
    })
}

fn moved_across(selected: usize, key: VIRTUAL_KEY, rows: usize, count: usize) -> Option<usize> {
    match key {
        VK_RIGHT => Some(if selected + rows < count { selected + rows } else { selected }),
        VK_LEFT => Some(if selected >= rows { selected - rows } else { selected }),
        _ => moved(selected, key, rows, count),
    }
}

fn icon_of(t: &Target) -> Option<String> {
    match t {
        Target::App(id) => Some(format!("shell:AppsFolder\\{id}")),
        Target::File(path) => Some(path.clone()),
        Target::Page(_) | Target::Web(_) | Target::Ask(_) | Target::Answer(_) | Target::Window(_) => None,
    }
}

fn glyph_of(t: &Target) -> char {
    match t {
        Target::App(_) => GLYPH_APP,
        Target::Page(_) => GLYPH_SETTINGS,
        Target::File(_) => GLYPH_FILE,
        Target::Web(_) | Target::Ask(_) => GLYPH_WEB,
        Target::Answer(_) => GLYPH_SUM,
        Target::Window(_) => GLYPH_WINDOW,
    }
}

fn open_app(id: &str, name: &str, new: bool, many: &[String]) -> bool {
    if !pins::valid_app_id(id) {
        return false;
    }
    let (id, name, many) = (id.to_string(), name.to_string(), many.to_vec());
    launch_in_background(move || {
        let running = if new { Vec::new() } else { winwatch::enum_tasks() };
        match opening(&windows_of(&running, &app_keys(&id), &name), new, &many) {
            Opening::Activate(hwnd) => winwatch::activate(hwnd),
            Opening::Launch if !pins::launch_app(&id) => log::debug(&format!("search app launch failed: {id}")),
            Opening::Launch => {}
        }
    })
}

fn open(t: &Target, name: &str, new: bool, many: &[String]) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    match t {
        Target::App(id) => return open_app(id, name, new, many),
        Target::Window(h) => {
            if !winwatch::is_open(*h) {
                return false;
            }
            winwatch::activate(*h);
        }
        Target::File(path) => return pins::launch(path),
        Target::Page(pages::GUIDE) => crate::guides::open(),
        Target::Page(address) => system::open(&pages::tool_path(address).unwrap_or_else(|| address.to_string())),
        Target::Web(words) => system::open(&format!("{WEB}{}", url_encode(words))),
        Target::Answer(_) | Target::Ask(_) => return false,
    }
    true
}

fn copy_answer(answer: &str, hwnd: windows::Win32::Foundation::HWND) -> bool {
    match write(hwnd, Payload::Text(answer), false) {
        Ok(()) => true,
        Err(e) => {
            log::debug(&format!("copying the answer failed: {e}"));
            false
        }
    }
}

impl SearchPanel {
    pub fn new() -> Self {
        Self { field: Field::with_room(MOST_TYPED), ..Self::default() }
    }

    fn look(&mut self) {
        self.asked += 1;
        if let Some(i) = &self.index {
            i.ask(self.asked, &self.field.text);
        }
        let text = self.field.text.clone();
        self.files.retain(|p| super::score(super::split_path(p).0, &text).is_some());
        self.selected = 0;
        self.web_meant = false;
        self.refresh();
    }

    fn refresh(&mut self) {
        self.failed = false;
        let was = self.found.get(self.selected).filter(|_| self.selected > 0).cloned();
        self.found = if self.shows_recent() { self.recent.list().to_vec() } else { with_windows(rank(&self.apps, &self.files, &self.field.text), &self.windows) };
        let web = matches!(self.found.last(), Some(f) if matches!(f.target, Target::Web(_)));
        if let Some(who) = self.asked_one().filter(|_| web && !self.shows_recent()) {
            let words = self.field.text.trim();
            let row = Found { name: trf("Ask {}: “{}”", &[&who.name, &words]), detail: String::new(), target: Target::Ask(words.into()) };
            self.found.insert(self.found.len() - 1, row);
        }
        self.selected = was.and_then(|w| self.found.iter().position(|f| *f == w)).unwrap_or(0);
        self.seen = usize::MAX;
        self.want_windows();
        self.want_icons();
    }

    fn want_windows(&mut self) {
        let Some(shell) = self.shell.as_ref().filter(|_| !self.shows_recent()) else { return };
        let mut ask = Vec::new();
        for f in &self.found {
            if let Target::App(id) = &f.target
                && self.windows_asked.insert(id.clone())
            {
                ask.push(AppItem { name: f.name.clone(), id: id.clone() });
            }
        }
        if !ask.is_empty() {
            shell.windows(ask, &self.many);
        }
    }

    fn forget_windows(&mut self) {
        self.windows.clear();
        self.windows_asked.clear();
    }

    fn is_running(&self, t: &Target) -> bool {
        matches!(t, Target::App(id) if self.windows.get(id).is_some_and(|o| o.running))
    }

    fn shows_recent(&self) -> bool {
        self.field.text.trim().is_empty()
    }

    fn want_icons(&mut self) {
        let Some(shell) = &self.shell else { return };
        if self.icons.len() > MOST_ICONS {
            self.icons.clear();
            self.icons_asked.clear();
        }
        for of in self.found.iter().filter_map(|f| icon_of(&f.target)) {
            if self.icons_asked.insert(of.clone()) {
                shell.icon(&of, ICON_PX);
            }
        }
    }

    fn asked_one(&self) -> Option<&Tile> {
        self.assistants.iter().find(|t| t.key == self.ask)
    }

    fn put(&self, words: &str) -> bool {
        let Some(who) = self.asked_one() else { return false };
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        if ai::is_site(&who.target) {
            system::open(&ai::asked(&who.target, words));
            return true;
        }
        ai::opens(&who.target) && pins::invoke_item(&who.target)
    }

    fn choose(&mut self, i: usize, ctx: &Ctx) {
        self.ask = i.checked_sub(1).and_then(|i| self.assistants.get(i)).map(|t| t.key.clone()).unwrap_or_default();
        self.choosing = false;
        self.selected = 0;
        self.web_meant = false;
        self.refresh();
        self.field.focus(ctx.hwnd);
        match crate::settings::edit::save_key("search", "ask", &crate::settings::edit::toml_string(&self.ask)) {
            Ok(_) => {
                crate::settings::window::reread();
                ctx.tx.send(AppEvent::ConfigChanged);
            }
            Err(e) => log::debug(&e.to_string()),
        }
    }

    fn run(&mut self, i: usize, show: bool, ctx: &Ctx) {
        let Some(f) = self.found.get(i).cloned() else { return };
        let mut copied = false;
        let opened = match &f.target {
            Target::File(path) if show => {
                show_in_folder(path);
                true
            }
            Target::Answer(answer) => copy_answer(answer, ctx.hwnd),
            Target::Ask(words) => {
                copied = copy_answer(words, ctx.hwnd);
                self.put(words)
            }
            Target::Page(pages::DISK) => {
                crate::upkeep::window::open_disk(ctx.dev, ctx.cfg, ctx.tx);
                true
            }
            t => open(t, &f.name, show, &self.many),
        };
        self.selected = i;
        self.failed = !opened;
        if opened {
            if let Some(kept) = self.found[..=i].iter().rev().find(|f| !matches!(f.target, Target::Window(_))) {
                self.recent.add(kept);
            }
            self.field.let_go();
            ctx.tx.send(AppEvent::CloseIsland);
            if copied {
                ctx.tx.send(AppEvent::Search(News::Asked));
            }
        }
    }

    fn enter(&mut self, show: bool, ctx: &Ctx) {
        if self.waits_for_word() {
            self.web_meant = true;
        } else {
            self.run(self.selected, show, ctx);
        }
    }

    fn waits_for_word(&self) -> bool {
        !self.web_meant && self.found.get(self.selected).is_some_and(|f| matches!(f.target, Target::Web(_) | Target::Ask(_)))
    }

    fn draw_row(&self, p: &mut Painter, r: RectF, i: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let f = &self.found[i];
        let here = i == self.selected && !self.waits_for_word();
        if here {
            p.round_rect(r, kit::ROW_R, faint(theme.accent, 0x2E));
        }
        let inner = if matches!(f.target, Target::Window(_)) { RectF { x: r.x + WINDOW_IN, w: r.w - WINDOW_IN, ..r } } else { r };
        let x = self.draw_icon(p, inner, f);
        hits.push(HitRegion { rect: r, action: Action::Search(SearchAction::Open(i)), drag: false });
        let mut right = r.x + r.w - 10.0;
        let button = match f.target {
            Target::File(_) if here => Some((GLYPH_FOLDER, 13.0)),
            _ => self.is_running(&f.target).then_some((GLYPH_NEW, 11.0)),
        };
        if let Some((glyph, size)) = button {
            let b = RectF { x: right - SHOW_W + 4.0, y: r.y, w: SHOW_W, h: r.h };
            p.icon(glyph, b, size, theme.text);
            hits.push(HitRegion { rect: b, action: Action::Search(SearchAction::Show(i)), drag: false });
            right = b.x - 4.0;
        }
        let name_st = TextStyle { size: 13.0, weight: if here { 600 } else { 400 }, color: theme.text, ..TextStyle::default() };
        let name_w = if f.detail.is_empty() { right - x } else { (right - x - DETAIL_W).max(120.0).max((p.text_width(f.shown_name(), &name_st) + 2.0).min(right - x - 60.0)) };
        p.text(f.shown_name(), RectF { x, y: r.y, w: name_w, h: r.h }, &name_st);
        let dx = x + name_w + 10.0;
        let detail = if here && self.failed { tr("Couldn't be opened") } else { f.shown_detail() };
        if !detail.is_empty() && right > dx {
            let st = TextStyle { size: 11.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
            p.text(detail, RectF { x: dx, y: r.y, w: right - dx, h: r.h }, &st);
        }
    }

    fn draw_recent(&self, p: &mut Painter, list: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { x: list.x + 2.0, w: list.w - 11.0, h: RECENT_HEAD, ..list };
        kit::caption(p, head, tr("Recent"));
        let st = TextStyle { size: 11.5, weight: 600, color: theme.text, ..TextStyle::default() };
        p.text(tr("Clear"), head, &TextStyle { align: Align::Right, ..st });
        let clear_w = p.text_width(tr("Clear"), &st).ceil() + 18.0;
        let clear = RectF { x: head.x + head.w - clear_w + 9.0, w: clear_w, ..head };
        p.light_as(clear, kit::BUTTON_R);
        hits.push(HitRegion { rect: clear, action: Action::Search(SearchAction::ForgetAll), drag: false });
        let w = (list.w - COLUMN_GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
        let (_, row_h) = recent_fit(list.h - RECENT_HEAD);
        for i in 0..self.found.len().min(self.rows * COLUMNS) {
            let (column, row) = (i / self.rows, i % self.rows);
            let r = RectF { x: list.x + column as f32 * (w + COLUMN_GAP), y: list.y + RECENT_HEAD + row as f32 * row_h, w, h: row_h };
            self.draw_recent_row(p, r, i, hits);
        }
    }

    fn draw_recent_row(&self, p: &mut Painter, r: RectF, i: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let f = &self.found[i];
        let here = i == self.selected && !self.waits_for_word();
        if here {
            p.round_rect(r, kit::ROW_R, faint(theme.accent, 0x2E));
        }
        let x = self.draw_icon(p, r, f);
        let forget = RectF { x: r.x + r.w - FORGET_W - 4.0, w: FORGET_W, ..r };
        p.icon(GLYPH_FORGET, forget, 9.0, theme.subtext);
        let st = TextStyle { size: 13.0, color: theme.text, ..TextStyle::default() };
        let name = if here && self.failed { tr("Couldn't be opened") } else { f.shown_name() };
        p.text(name, RectF { x, w: forget.x - x - 4.0, ..r }, &st);
        hits.push(HitRegion { rect: r, action: Action::Search(SearchAction::Open(i)), drag: false });
        hits.push(HitRegion { rect: forget, action: Action::Search(SearchAction::Forget(i)), drag: false });
    }

    fn draw_icon(&self, p: &mut Painter, r: RectF, f: &Found) -> f32 {
        let icon = RectF { x: r.x + 9.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON };
        let color = p.theme.subtext;
        if let (Target::Ask(_), Some(who)) = (&f.target, self.asked_one()) {
            self.draw_face(p, Some(who), icon);
            return icon.x + ICON + 10.0;
        }
        match icon_of(&f.target).and_then(|of| self.icons.get(&of)) {
            Some(bmp) => p.scaled_image(bmp, icon),
            None => p.icon(glyph_of(&f.target), icon, 14.0, color),
        }
        icon.x + ICON + 10.0
    }

    fn draw_face(&self, p: &mut Painter, who: Option<&Tile>, r: RectF) {
        let color = p.theme.subtext;
        match who.map(|t| &t.face) {
            Some(Face::Brand(b)) => self.brands.borrow_mut().draw(p, *b, r),
            Some(Face::App(source)) => match app_icons::get(source) {
                Some(bmp) => p.scaled_image(&bmp, r),
                None => p.icon(GLYPH_APP, r, r.h * 0.8, color),
            },
            Some(Face::Site) | None => p.icon(GLYPH_WEB, r, r.h * 0.85, color),
        }
    }

    fn draw_asked(&self, p: &mut Painter, bar: RectF, hits: &mut Vec<HitRegion>) -> f32 {
        let theme = p.theme.clone();
        let who = self.asked_one();
        let name = who.map_or(WEB_NAME, |t| t.name.as_str());
        let st = TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() };
        let text_w = (p.text_width(name, &st).ceil() + 1.0).min(ASKED_NAME);
        let w = 8.0 + ASKED_ICON + 6.0 + text_w + 4.0 + 12.0 + 8.0;
        let b = RectF { x: bar.x + bar.w - w - 3.0, y: bar.y + 3.0, w, h: bar.h - 6.0 };
        p.round_rect(b, kit::BUTTON_R - 2.0, faint(theme.text, if self.choosing { 0x24 } else { 0x12 }));
        p.light_as(b, kit::BUTTON_R - 2.0);
        self.draw_face(p, who, RectF { x: b.x + 8.0, y: b.y + (b.h - ASKED_ICON) / 2.0, w: ASKED_ICON, h: ASKED_ICON });
        p.text(name, RectF { x: b.x + 14.0 + ASKED_ICON, w: text_w, ..b }, &st);
        let arrow = if self.choosing { LineIcon::Up } else { LineIcon::Down };
        p.line_icon(arrow, RectF { x: b.x + b.w - 20.0, w: 12.0, ..b }, 12.0, theme.subtext);
        hits.push(HitRegion { rect: b, action: Action::Search(SearchAction::Choices), drag: false });
        w + 3.0
    }

    fn draw_choices(&self, p: &mut Painter, list: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let count = self.assistants.len() + 1;
        let rows = count.div_ceil(CHOICES);
        let (w, h) = (list.w / CHOICES as f32, (list.h / rows as f32).min(CHOICE_H));
        let now = self.assistants.iter().position(|t| t.key == self.ask).map_or(0, |i| i + 1);
        for i in 0..count {
            let r = RectF { x: list.x + (i % CHOICES) as f32 * w, y: list.y + (i / CHOICES) as f32 * h, w, h }.inset(1.0);
            let who = i.checked_sub(1).and_then(|i| self.assistants.get(i));
            if i == now {
                p.round_rect(r, kit::ROW_R, faint(theme.accent, 0x2E));
            }
            p.light_as(r, kit::ROW_R);
            self.draw_face(p, who, RectF { x: r.x + 8.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON });
            let st = TextStyle { size: 12.5, weight: if i == now { 600 } else { 400 }, color: theme.text, ..TextStyle::default() };
            let (name, room) = (who.map_or(WEB_NAME, |t| t.name.as_str()), r.w - 16.0 - ICON);
            let st = kit::fitting(p, name, st, room, 10.0);
            p.text(name, RectF { x: r.x + 14.0 + ICON, w: room, ..r }, &st);
            hits.push(HitRegion { rect: r, action: Action::Search(SearchAction::Ask(i)), drag: false });
        }
    }

    fn draw_hint(&self, p: &mut Painter, r: RectF) {
        let theme = p.theme.clone();
        let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        let y = r.y + r.h / 2.0 - 22.0;
        p.text(tr("Apps, Windows settings and your files, by name"), RectF { y, h: 20.0, ..r }, &st);
        let keys = if self.no_files { tr("Windows' search isn't running, so files are left out") } else { tr("Enter opens  ·  Ctrl+Enter shows the folder  ·  Esc closes") };
        p.text(keys, RectF { y: y + 22.0, h: 20.0, ..r }, &TextStyle { size: 11.5, ..st });
    }
}

impl Panel for SearchPanel {
    fn id(&self) -> PanelId {
        PanelId::Search
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let shell = self.shell.get_or_insert_with(|| Shell::start(ctx.tx.clone()));
        shell.apps();
        self.many = ctx.cfg.search.new_window.clone();
        self.assistants = ai::tiles(&ctx.cfg.ai);
        self.ask = ctx.cfg.search.ask.clone();
        self.choosing = false;
        self.forget_windows();
        self.index.get_or_insert_with(|| Files::start(ctx.tx.clone()));
        if !self.recent.is_loaded() {
            self.recent = Recent::load(data_dir().join("search.json"));
        }
        self.refresh();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.field.text.clear();
        self.files.clear();
        self.found.clear();
        self.forget_windows();
        self.selected = 0;
        self.scroll = 0.0;
        self.seen = 0;
        self.asked += 1;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let bar = RectF { h: FIELD_H, ..area };
        kit::field(p, bar, self.field.active());
        p.line_icon(LineIcon::Search, RectF { x: bar.x + 6.0, w: 26.0, ..bar }, 17.0, theme.subtext);
        hits.push(HitRegion { rect: bar, action: Action::Search(SearchAction::Focus), drag: false });
        let taken = if self.assistants.is_empty() { 0.0 } else { self.draw_asked(p, bar, hits) };
        self.field.draw(p, RectF { x: bar.x + 38.0, w: bar.w - 50.0 - taken, ..bar }, tr("App, file, setting or sum (e.g. 12*7+3)"), 13.5);
        let list = RectF { y: area.y + FIELD_H + FIELD_GAP, h: area.h - FIELD_H - FIELD_GAP, ..area };
        if self.choosing {
            self.draw_choices(p, list, hits);
            return;
        }
        if self.shows_recent() && !self.found.is_empty() {
            self.rows = recent_fit(list.h - RECENT_HEAD).0;
            self.draw_recent(p, list, hits);
            return;
        }
        self.rows = ((list.h / ROW_H).floor() as usize).max(1);
        if self.found.is_empty() {
            self.draw_hint(p, list);
            return;
        }
        let content = self.found.len() as f32 * ROW_H;
        self.room = list.h;
        if self.seen != self.selected {
            self.scroll = scroll_to_show(self.scroll, self.selected, list.h);
            self.seen = self.selected;
        }
        self.scroll = self.scroll.clamp(0.0, (content - list.h).max(0.0));
        crate::ui::scroll::report(list, self.scroll, content, false, WHEEL_STEP);
        let first = (self.scroll / ROW_H) as usize;
        let into = self.scroll - first as f32 * ROW_H;
        p.push_clip(list);
        for (k, i) in (first..self.found.len()).take(self.rows + 2).enumerate() {
            let at = RectF { y: list.y + k as f32 * ROW_H - into, h: ROW_H, ..list };
            let before = hits.len();
            self.draw_row(p, at, i, hits);
            for h in &mut hits[before..] {
                let (top, bottom) = (h.rect.y.max(list.y), (h.rect.y + h.rect.h).min(list.y + list.h));
                h.rect = RectF { y: top, h: (bottom - top).max(0.0), ..h.rect };
            }
        }
        p.pop_clip();
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Search(a) = a else { return false };
        match a {
            SearchAction::Focus => self.field.focus(ctx.hwnd),
            SearchAction::Open(i) => self.run(*i, false, ctx),
            SearchAction::Show(i) => self.run(*i, true, ctx),
            SearchAction::Forget(i) => {
                if let Some(f) = self.found.get(*i) {
                    self.recent.forget(&f.target);
                    self.refresh();
                }
            }
            SearchAction::ForgetAll => {
                self.recent.clear();
                self.refresh();
            }
            SearchAction::Choices => {
                self.choosing = !self.choosing;
                self.field.focus(ctx.hwnd);
            }
            SearchAction::Ask(i) => self.choose(*i, ctx),
        }
        true
    }

    fn field(&mut self) -> Option<&mut Field> {
        Some(&mut self.field)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        let chose = std::mem::take(&mut self.choosing);
        if chose && matches!(c, '\r' | '\n' | '\u{1b}') {
            return true;
        }
        match c {
            '\r' => self.enter(false, ctx),
            '\n' => self.enter(true, ctx),
            '\u{1b}' if self.field.text.is_empty() => ctx.tx.send(AppEvent::CloseIsland),
            _ => {
                let (before, chosen) = (self.field.text.clone(), self.field.all_selected());
                self.field.on_char(c, ctx.hwnd);
                if self.field.text == before {
                    return chose || self.field.all_selected() != chosen;
                }
                self.look();
            }
        }
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        if self.choosing {
            return false;
        }
        let key = match key {
            VK_LEFT if crate::i18n::rtl() => VK_RIGHT,
            VK_RIGHT if crate::i18n::rtl() => VK_LEFT,
            other => other,
        };
        let to = if self.shows_recent() { moved_across(self.selected, key, self.rows, self.found.len()) } else { moved(self.selected, key, self.rows, self.found.len()) };
        let Some(to) = to else { return false };
        self.selected = to;
        (self.web_meant, self.failed) = (true, false);
        true
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        self.scroll = offset;
        if self.found.is_empty() {
            return;
        }
        let (first, last) = whole_rows(offset, self.room);
        let to = self.selected.clamp(first, last.min(self.found.len() - 1));
        if to != self.selected {
            self.selected = to;
            (self.web_meant, self.failed) = (true, false);
        }
        self.seen = self.selected;
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if self.choosing {
            return false;
        }
        let rows = self.wheel.turn(delta);
        let key = if rows > 0 { VK_UP } else { VK_DOWN };
        let was = self.selected;
        for _ in 0..rows.unsigned_abs() {
            self.selected = moved(self.selected, key, self.rows, self.found.len()).unwrap_or(self.selected);
        }
        let changed = self.selected != was;
        if changed {
            (self.web_meant, self.failed) = (true, false);
        }
        changed
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let AppEvent::Search(news) = e else { return false };
        match news {
            News::Asked => {
                let detail = tr("If the page opens empty, paste it with Ctrl+V").into();
                self.popups.push(PopupKind::Note { glyph: GLYPH_COPIED, title: tr("Your question is copied").into(), detail });
                return false;
            }
            News::Apps(list) => {
                self.apps = list.clone();
                self.refresh();
            }
            News::Files { asked, paths } => {
                if *asked != self.asked {
                    return false;
                }
                self.no_files = paths.is_none();
                self.files = paths.clone().unwrap_or_default();
                self.refresh();
            }
            News::Windows(list) => {
                self.windows.extend(list.iter().filter(|(id, _)| self.windows_asked.contains(id)).cloned());
                self.refresh();
            }
            News::Icon { of, size, pixels } => match upload_pbgra(ctx.dev, size.0, size.1, pixels) {
                Ok(bmp) => {
                    self.icons.insert(of.clone(), bmp);
                }
                Err(e) => log::debug(&format!("search icon failed: {e}")),
            },
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_long_path_fits_in_the_field_whole() {
        let path = format!("C:/{}report.pdf", "a long folder name/".repeat(12));
        let mut s = SearchPanel::new();
        assert!(s.field.paste(&path));
        assert_eq!(s.field.text, path);
    }

    #[test]
    fn recent_fits_five_rows_at_the_default_height_and_fills_the_list() {
        let room = 260.0 - 40.0 - 6.0 - 16.0 - FIELD_H - FIELD_GAP - RECENT_HEAD;
        let (rows, h) = recent_fit(room);
        assert_eq!(rows, 5);
        assert!((rows as f32 * h - room).abs() < 0.01, "no gap under the last row");
        assert_eq!(recent_fit(10.0).0, 1, "always one row");
    }

    #[test]
    fn the_selected_row_is_always_on_view() {
        assert_eq!(scroll_to_show(0.0, 0, 90.0), 0.0);
        assert_eq!(scroll_to_show(0.0, 2, 90.0), 0.0);
        assert_eq!(scroll_to_show(0.0, 5, 90.0), 90.0);
        assert_eq!(scroll_to_show(120.0, 1, 90.0), 30.0);
        assert_eq!(scroll_to_show(30.0, 2, 90.0), 30.0);
        assert_eq!(whole_rows(0.0, 90.0), (0, 2));
        assert_eq!(whole_rows(45.0, 90.0), (2, 3));
    }

    #[test]
    fn keys_move_the_selection_and_stop_at_the_ends() {
        assert_eq!(moved(0, VK_DOWN, 5, 3), Some(1));
        assert_eq!(moved(2, VK_DOWN, 5, 3), Some(2));
        assert_eq!(moved(0, VK_UP, 5, 3), Some(0));
        assert_eq!(moved(1, VK_NEXT, 5, 12), Some(6));
        assert_eq!(moved(0, VK_DOWN, 5, 0), None);
        assert_eq!(moved(0, VIRTUAL_KEY(0x41), 5, 3), None);
    }

    #[test]
    fn left_and_right_go_to_the_other_column_if_there_is_a_row() {
        assert_eq!(moved_across(1, VK_RIGHT, 5, 10), Some(6));
        assert_eq!(moved_across(6, VK_LEFT, 5, 10), Some(1));
        assert_eq!(moved_across(3, VK_RIGHT, 5, 7), Some(3));
        assert_eq!(moved_across(1, VK_LEFT, 5, 7), Some(1));
        assert_eq!(moved_across(4, VK_DOWN, 5, 7), Some(5));
    }

    pub(crate) fn opened(names: &[&str]) -> SearchPanel {
        let mut s = SearchPanel::new();
        s.assistants = ai::tiles(&Default::default());
        for n in names.iter().rev() {
            s.recent.add(&Found { name: n.to_string(), detail: String::new(), target: Target::File(format!("D:\\{n}")) });
        }
        s.refresh();
        s
    }

    #[test]
    fn what_was_opened_shows_until_something_is_typed() {
        let mut s = opened(&["b.txt", "a.txt"]);
        assert_eq!(s.found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["b.txt", "a.txt"]);
        s.field.text = "bluetooth".into();
        s.look();
        assert!(s.found.iter().all(|f| f.name != "b.txt"));
        s.field.text.clear();
        s.look();
        assert_eq!(s.found.len(), 2);
    }

    #[test]
    fn ten_fit_and_each_can_be_opened_or_taken_off() {
        let names = ["Holiday plan.docx", "A file with quite a long name that has to be cut somewhere.pdf", "Budget.xlsx", "Photos", "Song.mp3", "Notes.txt", "Invoice.pdf", "Report.docx", "Slides.pptx", "Plan.png"];
        let mut s = opened(&names);
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("search-recent", 528, 198, |p| s.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 198.0 }, &mut hits));
        let has = |a: SearchAction| hits.iter().any(|h| matches!(&h.action, Action::Search(b) if *b == a));
        assert!(has(SearchAction::Open(9)) && has(SearchAction::Forget(9)) && has(SearchAction::ForgetAll));
        assert!(hits.iter().all(|h| h.rect.y + h.rect.h <= 198.0));
    }

    #[test]
    fn the_web_row_is_only_meant_when_gone_to() {
        let mut s = SearchPanel::new();
        s.field.text = "my salary".into();
        s.look();
        assert!(s.found.len() == 1 && s.waits_for_word());
        s.web_meant = true;
        assert!(!s.waits_for_word());
        s.look();
        assert!(s.waits_for_word());
        s.files = vec!["D:\\my salary.xlsx".into()];
        s.refresh();
        assert!(!s.waits_for_word());
    }

    #[test]
    fn the_assistant_chosen_on_the_field_can_be_asked() {
        let mut s = SearchPanel::new();
        s.assistants = ai::tiles(&Default::default());
        s.field.text = " how far is the moon ".into();
        s.look();
        assert!(matches!(s.found.as_slice(), [Found { target: Target::Web(_), .. }]), "the web alone, as it comes");
        s.ask = "claude".into();
        s.look();
        let [ask, web] = s.found.as_slice() else { panic!("{:?}", s.found) };
        assert_eq!((&ask.target, &web.target), (&Target::Ask("how far is the moon".into()), &Target::Web("how far is the moon".into())));
        assert!(ask.name.contains("Claude") && s.waits_for_word(), "nothing goes out at the first Enter");
        let area = RectF { x: 0.0, y: 0.0, w: 528.0, h: 198.0 };
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("search-ask", 528, 198, |p| s.draw(p, area, &mut hits));
        let at = |hits: &[HitRegion], a: SearchAction| hits.iter().position(|h| h.action == Action::Search(a.clone()));
        assert!(at(&hits, SearchAction::Choices) > at(&hits, SearchAction::Focus), "the button is on top of the field");
        s.choosing = true;
        hits.clear();
        crate::ui::painter::shot::take("search-choices", 528, 198, |p| s.draw(p, area, &mut hits));
        for i in 0..=s.assistants.len() {
            let r = hits[at(&hits, SearchAction::Ask(i)).unwrap()].rect;
            assert!(r.x + r.w <= area.w && r.y + r.h <= area.h && r.h > 24.0, "{i}");
        }
        s.choosing = false;
        s.field.text = "D:\\salary.pdf".into();
        s.look();
        assert!(s.found.is_empty(), "{:?}", s.found);
        s.files = vec!["D:\\salary.pdf".into()];
        s.refresh();
        assert!(matches!(s.found.as_slice(), [Found { target: Target::File(_), .. }]), "{:?}", s.found);
        s.field.text = "x".into();
        s.assistants.retain(|t| t.key != "claude");
        s.look();
        assert_eq!(s.found.len(), 1);
        s.recent.add(&Found { name: "x".into(), detail: String::new(), target: Target::Ask("x".into()) });
        assert!(s.recent.list().is_empty(), "questions aren't kept");
    }

    #[test]
    fn a_touchpads_small_steps_add_up_to_a_row() {
        let mut s = opened(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
        s.rows = 1;
        for _ in 0..8 {
            assert!(!s.on_wheel(-14));
        }
        assert!(s.on_wheel(-14) && s.selected == 1);
        assert!(s.on_wheel(-240) && s.selected == 3, "a mouse's wheel, two notches");
        assert!(!s.on_wheel(30), "the other way begins anew");
        assert!(s.on_wheel(90) && s.selected == 2);
    }

    #[test]
    fn typing_finds_at_once_and_late_answers_are_dropped() {
        let mut s = SearchPanel::new();
        s.apps = vec![AppItem { name: "Notepad".into(), id: "n".into() }];
        s.field.text = "note".into();
        s.look();
        assert_eq!(s.found[0].name, "Notepad");
        s.files = vec!["D:\\notes.txt".into(), "D:\\other.txt".into()];
        s.look();
        assert_eq!(s.files, ["D:\\notes.txt"]);
        assert_eq!(s.asked, 2);
    }

    #[test]
    fn a_running_app_lists_its_windows_and_offers_a_new_one() {
        let mut s = SearchPanel::new();
        s.apps = vec![AppItem { name: "Visual Studio Code".into(), id: "code".into() }, AppItem { name: "Visual Studio".into(), id: "vs".into() }];
        s.windows.insert("code".into(), Open { running: true, listed: vec![(7, "main.rs - Adareva".into()), (8, String::new())] });
        s.field.text = "visual".into();
        s.look();
        let at = s.found.iter().position(|f| f.target == Target::App("code".into())).unwrap();
        assert_eq!(s.found[at + 1].target, Target::Window(7));
        assert_eq!((s.selected, s.found.len()), (0, 5), "two apps, two windows and the web");
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("search-windows", 528, 198, |p| s.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 198.0 }, &mut hits));
        let plus = |i| hits.iter().any(|h| matches!(h.action, Action::Search(SearchAction::Show(n)) if n == i));
        assert!(plus(at) && !plus(at + 1) && !plus(if at == 0 { 3 } else { 0 }), "only the app that runs");
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_search() {
        let mut s = opened(&["Holiday plan.docx", "Budget.xlsx", "Photos", "Evening.mp3", "Notes.txt", "Invoice.pdf", "Report.docx", "Slides.pptx"]);
        crate::ui::painter::shot::tab(PanelId::Search, |p, area, hits| s.draw(p, area, hits));
    }
}
