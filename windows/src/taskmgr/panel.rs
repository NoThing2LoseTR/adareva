use std::collections::VecDeque;

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::apps::heat;
use super::calc::{AppRow, ProcId};
use super::endtask::{self, EndEvent, EndState, FORCE_AFTER_MS, end_step};
use super::sampler::{Sampler, SystemSample};
use super::window::{CPU, DISK, GRAPHICS, MEMORY, NETWORK, NPU};
use crate::config::{IslandCfg, Rgba, SortBy};
use crate::events::AppEvent;
use crate::i18n::{decimal, percent, tr, trf};
use crate::layout::{OPEN_EXTRA_MOST, RectF};
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::app_icons;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit::{self, fade};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::tabs::content_height;

#[derive(Clone, Debug, PartialEq)]
pub enum TaskAction {
    SortBy(SortBy),
    End(String),
    ConfirmEnd,
    ForceEnd,
    Cancel,
    Window,
    Find,
}

pub const MIB: u64 = 1024 * 1024;
pub const HISTORY: usize = 60;
const CARDS_W: f32 = 184.0;
const SIDES_GAP: f32 = 14.0;
const CARD_H: f32 = 48.0;
const CARD_GAP: f32 = 5.0;
const BUTTON_H: f32 = 30.0;
const LIST_HEAD_H: f32 = 24.0;
const ROW_H: f32 = 24.0;
const ICON: f32 = 16.0;
const END_W: f32 = 26.0;
const CPU_W: f32 = 56.0;
const MEM_W: f32 = 62.0;
const GPU_W: f32 = 48.0;
const FIGURE_PAD: f32 = 7.0;
const CURVE_H: f32 = 13.0;
const ROWS: usize = 40;
const RATE_FLOOR: f32 = 256.0 * 1024.0;

const C_DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const VALUE: f32 = 13.0;
const FIND_LEAST: f32 = 84.0;

pub fn fmt_mem(bytes: u64) -> String {
    if bytes < 1024 * MIB {
        trf("{} MB", &[&(bytes / MIB)])
    } else {
        trf("{} GB", &[&decimal(bytes as f64 / (1024 * MIB) as f64, 1)])
    }
}

pub fn fmt_rate(bps: u64) -> String {
    if bps < MIB {
        trf("{} KB/s", &[&(bps / 1024)])
    } else if bps < 1024 * MIB {
        trf("{} MB/s", &[&decimal(bps as f64 / MIB as f64, 1)])
    } else {
        trf("{} GB/s", &[&decimal(bps as f64 / (1024 * MIB) as f64, 1)])
    }
}

pub fn measured(values: &[(Option<f64>, &str)]) -> String {
    let one = |(v, unit): &(Option<f64>, &str)| v.map(|v| format!("{} {unit}", decimal(v, usize::from(v < 100.0))));
    values.iter().filter_map(one).collect::<Vec<_>>().join(" \u{00B7} ")
}

#[derive(Default)]
pub struct History(VecDeque<f32>);

impl History {
    pub fn push(&mut self, v: f32) {
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }

    pub fn parts(&self, full: f32) -> Vec<f32> {
        let top = self.0.iter().copied().fold(full, f32::max).max(f32::MIN_POSITIVE);
        self.0.iter().map(|v| v / top).collect()
    }
}

const WHEEL_STEP: f32 = ROW_H * 2.0;

pub fn rows_from(scroll: f32, total: usize, visible: usize) -> (usize, f32, f32) {
    let end = (total.saturating_sub(visible)) as f32 * ROW_H;
    let scroll = scroll.clamp(0.0, end);
    let first = (scroll / ROW_H) as usize;
    (first, scroll - first as f32 * ROW_H, scroll)
}

pub fn rows_that_fit(height: f32, cap: usize) -> usize {
    ((height / ROW_H).floor().max(0.0) as usize).min(cap)
}

fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

#[derive(Default)]
pub struct Histories {
    pub cpu: History,
    pub mem: History,
    pub gpu: History,
    pub npu: History,
    pub disk: History,
    pub net: History,
}

impl Histories {
    pub fn record(&mut self, s: &SystemSample) {
        if !s.reading {
            return;
        }
        self.cpu.push(s.cpu / 100.0);
        self.mem.push(s.mem_part());
        self.gpu.push(s.gpu.unwrap_or(0.0) / 100.0);
        self.npu.push(s.npu.unwrap_or(0.0) / 100.0);
        self.disk.push(s.disk_bps as f32);
        self.net.push((s.down_bps + s.up_bps) as f32);
    }
}

pub struct TaskPanel {
    sampler: Option<Sampler>,
    sample: Option<SystemSample>,
    hist: Histories,
    sort: Option<SortBy>,
    end: EndState,
    end_procs: Vec<ProcId>,
    scroll: f32,
    find: Field,
    usual: f32,
}

impl TaskPanel {
    pub fn new() -> TaskPanel {
        TaskPanel {
            sampler: None,
            sample: None,
            hist: Histories::default(),
            sort: None,
            end: EndState::Idle,
            end_procs: Vec::new(),
            scroll: 0.0,
            find: Field::default(),
            usual: content_height(IslandCfg::default().expanded_h),
        }
    }

    fn take_sample(&mut self, s: &SystemSample) {
        self.hist.record(s);
        self.sample = Some(s.clone());
        self.advance_end();
    }

    fn advance_end(&mut self) {
        let ev = match &self.end {
            EndState::Closing { .. } | EndState::OfferForce { .. } if !endtask::any_alive(&self.end_procs) => {
                EndEvent::AllExited
            }
            _ => EndEvent::Tick,
        };
        self.end = end_step(&self.end, ev, now_ms());
    }

    fn row(&self, key: &str) -> Option<&AppRow> {
        self.sample.as_ref()?.apps.iter().find(|r| r.key == key)
    }

    fn act(&mut self, a: &TaskAction) {
        let now = now_ms();
        match a {
            TaskAction::SortBy(s) => {
                self.sort = Some(*s);
                if let Some(smp) = &self.sampler {
                    smp.set_sort(*s);
                }
            }
            TaskAction::End(key) => {
                self.end_procs = self.row(key).map(|r| r.procs.clone()).unwrap_or_default();
                self.end = end_step(&self.end, EndEvent::Request(key.clone()), now);
            }
            TaskAction::ConfirmEnd => {
                self.end = end_step(&self.end, EndEvent::Confirm, now);
                if endtask::polite_close(&self.end_procs) == 0 {
                    self.end = end_step(&self.end, EndEvent::Tick, now + FORCE_AFTER_MS);
                }
            }
            TaskAction::ForceEnd => {
                endtask::force_end(&self.end_procs);
                self.end = end_step(&self.end, EndEvent::Force, now);
            }
            TaskAction::Cancel => self.end = end_step(&self.end, EndEvent::Cancel, now),
            TaskAction::Window | TaskAction::Find => {}
        }
    }

    fn search(&mut self) {
        self.scroll = 0.0;
        if let Some(s) = &self.sampler {
            s.find(&self.find.text);
        }
    }
}

struct Card {
    label: &'static str,
    value: String,
    note: String,
    colour: Rgba,
    curve: Vec<f32>,
}

fn draw_card(p: &mut Painter, r: RectF, c: &Card) {
    let theme = p.theme.clone();
    p.round_rect(r, kit::ROW_R, fade(theme.text, kit::CARD_FILL));
    let curve = RectF { x: r.x + 3.0, y: r.y + r.h - CURVE_H - 1.5, w: r.w - 6.0, h: CURVE_H };
    p.push_clip(RectF { y: curve.y - 1.0, h: curve.h + 1.5, ..curve });
    p.area_chart(&c.curve, HISTORY, curve, c.colour);
    p.pop_clip();
    let line = RectF { x: r.x + 9.0, y: r.y + 5.0, w: r.w - 18.0, h: 17.0 };
    kit::caption(p, line, c.label);
    let room = line.w - kit::caption_w(p, c.label) - 6.0;
    let value = kit::fitting(p, &c.value, TextStyle { size: VALUE, weight: 700, color: theme.text, align: Align::Right, ..TextStyle::default() }, room, 9.0);
    p.text(&c.value, line, &value);
    let note = kit::fitting(p, &c.note, TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() }, line.w, 9.5);
    p.text(&c.note, RectF { y: r.y + 20.0, h: 15.0, ..line }, &note);
}

struct Figure {
    by: SortBy,
    name: &'static str,
    w: f32,
}

fn figures(p: &Painter, gpu: bool) -> Vec<Figure> {
    let mut all = vec![(SortBy::Cpu, k!("Processor"), CPU_W), (SortBy::Memory, k!("Memory"), MEM_W)];
    if gpu {
        all.push((SortBy::Gpu, k!("Graphics"), GPU_W));
    }
    all.into_iter().map(|(by, name, w)| Figure { by, name, w: w.max(kit::caption_w(p, tr(name)) + 2.0 * FIGURE_PAD) }).collect()
}

pub fn tint(c: Rgba, part: f32) -> Rgba {
    Rgba(c.0, c.1, c.2, (heat(part) * 120.0) as u8)
}

impl TaskPanel {
    fn cards(&self, s: &SystemSample) -> Vec<Card> {
        let h = &self.hist;
        let x = &s.sensors;
        let card = |label, value, note, colour, curve| Card { label, value, note, colour, curve };
        let gib = (1024 * MIB) as f64;
        let whole = |v: f32| percent(format!("{v:.0}"));
        let mut cards = vec![
            card(k!("Processor"), whole(s.cpu), measured(&[(x.cpu_temp, "°C"), (x.cpu_power, "W"), (x.cpu_clock, "GHz")]), CPU, h.cpu.parts(1.0)),
            card(
                k!("Memory"),
                fmt_mem(s.mem_used),
                trf("{} of {} GB", &[&percent((s.mem_part() * 100.0).round() as u32), &decimal((s.mem_total as f64 / gib).ceil(), 0)]),
                MEMORY,
                h.mem.parts(1.0),
            ),
        ];
        let vram = x.gpu_memory.map_or(String::new(), |v| trf("{} GB memory", &[&decimal(v, 1)]));
        let heat = measured(&[(x.gpu_temp.or(s.gpu_temp_c.map(f64::from)), "°C"), (x.gpu_power, "W")]);
        let note = [heat, vram].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" \u{00B7} ");
        cards.push(card(k!("Graphics card"), s.gpu.map_or("\u{2013}".into(), whole), note, GRAPHICS, h.gpu.parts(1.0)));
        if let Some(npu) = s.npu {
            cards.push(card(k!("NPU"), whole(npu), String::new(), NPU, h.npu.parts(1.0)));
        }
        let disks = x.disks.iter().map(|(n, t)| format!("{n}: {}", measured(&[(Some(*t), "°C")])));
        cards.push(card(k!("Disk"), fmt_rate(s.disk_bps), disks.collect::<Vec<_>>().join(" \u{00B7} "), DISK, h.disk.parts(RATE_FLOOR)));
        cards.push(card(k!("Network"), format!("\u{2193} {}", fmt_rate(s.down_bps)), format!("\u{2191} {}", fmt_rate(s.up_bps)), NETWORK, h.net.parts(RATE_FLOOR)));
        for c in &mut cards {
            c.label = tr(c.label);
        }
        cards
    }

    fn draw_list_head(&self, p: &mut Painter, r: RectF, apps: usize, columns: &[Figure], hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let sort = self.sort.unwrap_or_default();
        let mut x = r.x + r.w - END_W;
        for f in columns.iter().rev() {
            let label = tr(f.name);
            let own = kit::caption_w(p, label);
            let st = TextStyle { color: if sort == f.by { theme.accent } else { theme.subtext }, align: Align::Right, ..kit::caption_style(&theme) };
            p.text(&kit::capitals(label), RectF { x: x - f.w, w: f.w - FIGURE_PAD, ..r }, &st);
            let lit = RectF { x: x - FIGURE_PAD - own - 5.0, w: own + 10.0, ..r };
            p.light_as(lit, kit::BUTTON_R);
            hits.push(HitRegion { rect: lit, action: Action::Task(TaskAction::SortBy(f.by)), drag: false });
            x -= f.w;
        }
        let words = format!("{} \u{00B7} {apps}", kit::capitals(tr("Apps")));
        let st = kit::caption_style(&theme);
        let used = p.text_width(&words, &st).ceil() + 10.0;
        let both = x - r.x - used - 6.0 >= FIND_LEAST;
        if both {
            p.text(&words, r, &st);
        }
        let from = if both { r.x + used } else { r.x };
        let find = RectF { x: from, w: x - from - 6.0, ..r };
        let shade = if self.find.active() { 0x2A } else { kit::CARD_FILL };
        p.round_rect(find, r.h / 2.0, fade(theme.text, shade));
        p.line_icon(LineIcon::Search, RectF { x: find.x + 5.0, w: 16.0, ..find }, 13.0, theme.subtext);
        self.find.draw(p, RectF { x: find.x + 24.0, w: find.w - 32.0, ..find }, tr("Find an app"), 11.5);
        hits.push(HitRegion { rect: find, action: Action::Task(TaskAction::Find), drag: false });
    }

    fn draw_row(&self, p: &mut Painter, r: RectF, row: &AppRow, columns: &[Figure], mem_total: u64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let ending = endtask::target(&self.end) == Some(row.key.as_str());
        if ending {
            p.round_rect(r, kit::ROW_R, fade(C_DANGER, 0x26));
        }
        let icon = RectF { x: r.x + 4.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON };
        match row.exe_path.as_deref().and_then(app_icons::get) {
            Some(bmp) => p.image(&bmp, icon, 3.0),
            None => p.line_icon(LineIcon::Apps, icon, 14.0, theme.subtext),
        }
        let right = r.x + r.w;
        let taken = if ending { 156.0 } else { END_W + columns.iter().map(|f| f.w).sum::<f32>() + 6.0 };
        let name = RectF { x: r.x + 28.0, w: r.w - 28.0 - taken, ..r };
        let st = TextStyle { size: 12.5, color: theme.text, ..TextStyle::default() };
        let many = (row.procs.len() > 1).then(|| format!("({})", row.procs.len()));
        let small = TextStyle { size: 11.5, color: theme.subtext, ..st };
        let many_w = many.as_ref().map_or(0.0, |m| p.text_width(m, &small).ceil() + 8.0);
        let w = (p.text_width(&row.display, &st).ceil() + 1.0).min(name.w - many_w);
        p.text(&row.display, RectF { w, ..name }, &st);
        if let Some(m) = many {
            p.text(&m, RectF { x: name.x + w + 6.0, w: many_w, ..name }, &small);
        }
        if ending {
            self.draw_end_controls(p, RectF { x: right - 154.0, w: 152.0, ..r }, hits);
            return;
        }
        let mut x = right - END_W;
        for f in columns.iter().rev() {
            let (words, part, colour) = match f.by {
                SortBy::Cpu => (percent(decimal(f64::from(row.cpu), 1)), row.cpu / 100.0, CPU),
                SortBy::Memory => (fmt_mem(row.mem), row.mem as f32 / mem_total.max(1) as f32, MEMORY),
                SortBy::Gpu => (row.gpu.map_or("\u{2013}".into(), |g| percent(format!("{g:.0}"))), row.gpu.unwrap_or(0.0) / 100.0, GRAPHICS),
            };
            let cell = RectF { x: x - f.w, w: f.w, ..r };
            p.round_rect(cell, 0.0, tint(colour, part));
            let num = TextStyle { size: 12.0, color: if part < 0.0005 { theme.subtext } else { theme.text }, align: Align::Right, ..TextStyle::default() };
            p.text(&words, RectF { w: cell.w - FIGURE_PAD, ..cell }, &num);
            x -= f.w;
        }
        let end = RectF { x: right - END_W + 2.0, y: r.y + 1.0, w: END_W - 2.0, h: r.h - 2.0 };
        if row.admin {
            p.line_icon(LineIcon::Lock, end, 12.0, fade(theme.subtext, 0x70));
        } else if !row.protected {
            kit::icon_button(p, end, LineIcon::Close, 14.0, theme.subtext);
            hits.push(HitRegion { rect: end, action: Action::Task(TaskAction::End(row.key.clone())), drag: false });
        }
    }

    fn draw_end_controls(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let pill_st = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
        let fit = |p: &Painter, label: &str, least: f32| (p.text_width(label, &pill_st).ceil() + 20.0).max(least);
        let cancel_w = fit(p, tr("Cancel"), 54.0);
        let cancel = RectF { x: r.x + r.w - cancel_w, y: r.y + 2.0, w: cancel_w, h: r.h - 4.0 };
        let pill = |p: &mut Painter, rect: RectF, label: &str, bg: Rgba, fg: Rgba| {
            p.round_rect(rect, kit::BUTTON_R, bg);
            let st = TextStyle { size: 11.0, weight: 600, color: fg, align: Align::Center, ..TextStyle::default() };
            p.text(label, rect, &st);
        };
        pill(p, cancel, tr("Cancel"), fade(theme.text, 0x1C), theme.text);
        hits.push(HitRegion { rect: cancel, action: Action::Task(TaskAction::Cancel), drag: false });
        let main = |w: f32| RectF { x: cancel.x - 6.0 - w, w, ..cancel };
        match &self.end {
            EndState::Confirm { .. } => {
                let b = main(fit(p, tr("End"), 48.0));
                pill(p, b, tr("End"), C_DANGER, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
                hits.push(HitRegion { rect: b, action: Action::Task(TaskAction::ConfirmEnd), drag: false });
            }
            EndState::OfferForce { .. } => {
                let b = main(fit(p, tr("Force end"), 78.0));
                pill(p, b, tr("Force end"), C_DANGER, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
                hits.push(HitRegion { rect: b, action: Action::Task(TaskAction::ForceEnd), drag: false });
            }
            _ => {
                let st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
                p.text(tr("Closing…"), main(78.0), &st);
            }
        }
    }
}

impl Panel for TaskPanel {
    fn id(&self) -> PanelId {
        PanelId::TaskMgr
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let cfg = &ctx.cfg.taskmgr;
        self.usual = content_height(ctx.cfg.island.expanded_h);
        app_icons::start(ctx.tx.clone());
        let sort = *self.sort.get_or_insert(cfg.sort);
        if self.sampler.is_none() {
            self.sampler = Some(Sampler::start(ctx.tx.clone(), cfg.rows.max(ROWS), sort));
        }
    }

    fn open_extra(&self) -> f32 {
        let npu = self.sample.as_ref().is_some_and(|s| s.npu.is_some());
        (cards_height(5 + usize::from(npu)) + 8.0 + BUTTON_H - self.usual).clamp(0.0, OPEN_EXTRA_MOST)
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.find.release();
        self.find.text.clear();
        if let Some(s) = self.sampler.take() {
            s.stop();
        }
        if !matches!(self.end, EndState::Closing { .. }) {
            self.end = EndState::Idle;
        }
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let Some(s) = self.sample.clone() else {
            let st = TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Measuring…"), area, &st);
            return;
        };
        let left = RectF { w: CARDS_W, ..area };
        for (i, c) in self.cards(&s).iter().enumerate() {
            let r = RectF { y: left.y + i as f32 * (CARD_H + CARD_GAP), h: CARD_H, ..left };
            if r.y + r.h > left.y + left.h - BUTTON_H - 7.0 {
                break;
            }
            draw_card(p, r, c);
        }
        let own = RectF { y: left.y + left.h - BUTTON_H, h: BUTTON_H, ..left };
        kit::button(p, own, Some(LineIcon::Open), tr("Open in a window"));
        hits.push(HitRegion { rect: own, action: Action::Task(TaskAction::Window), drag: false });

        let right = RectF { x: area.x + CARDS_W + SIDES_GAP, w: area.w - CARDS_W - SIDES_GAP, ..area };
        let columns = figures(p, s.gpu.is_some());
        self.draw_list_head(p, RectF { y: right.y - 3.0, h: LIST_HEAD_H, ..right }, s.apps.len(), &columns, hits);
        let top = right.y + LIST_HEAD_H;
        if s.apps.is_empty() && !self.find.text.trim().is_empty() {
            let st = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("No app matches"), RectF { y: top, h: ROW_H * 2.0, ..right }, &st);
        }
        let n = rows_that_fit(right.y + right.h - top, s.apps.len());
        let list = RectF { x: right.x - 4.0, y: top, w: right.w + 4.0, h: n as f32 * ROW_H };
        let (first, into, scroll) = rows_from(self.scroll, s.apps.len(), n);
        self.scroll = scroll;
        crate::ui::scroll::report(RectF { w: list.w + 9.0, ..list }, scroll, s.apps.len() as f32 * ROW_H, false, WHEEL_STEP);
        p.push_clip(list);
        for (i, row) in s.apps.iter().skip(first).take(n + 1).enumerate() {
            let r = RectF { y: top + i as f32 * ROW_H - into, h: ROW_H, ..list };
            let before = hits.len();
            self.draw_row(p, r, row, &columns, s.mem_total, hits);
            for h in &mut hits[before..] {
                let (top, bottom) = (h.rect.y.max(list.y), (h.rect.y + h.rect.h).min(list.y + list.h));
                h.rect = RectF { y: top, h: (bottom - top).max(0.0), ..h.rect };
            }
        }
        p.pop_clip();
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        match a {
            Action::Task(TaskAction::Find) => {
                self.find.focus(ctx.hwnd);
                true
            }
            Action::Task(TaskAction::Window) => {
                super::window::open(ctx.dev, ctx.cfg, ctx.tx);
                ctx.tx.send(AppEvent::CloseIsland);
                true
            }
            Action::Task(t) => {
                self.act(t);
                true
            }
            _ => false,
        }
    }

    fn field(&mut self) -> Option<&mut Field> {
        Some(&mut self.find)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.find.active() {
            return false;
        }
        match c {
            '\u{1b}' if self.find.text.is_empty() => self.find.release(),
            '\u{1b}' => self.find.text.clear(),
            '\r' => {}
            c => self.find.on_char(c, ctx.hwnd),
        }
        self.search();
        true
    }

    fn holds_open(&self) -> bool {
        self.find.has_keyboard()
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        self.scroll = offset;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll = (self.scroll - delta as f32 / 120.0 * WHEEL_STEP).max(0.0);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::TaskSample(s) if self.sampler.is_some() && !s.wide => {
                self.take_sample(s);
                true
            }
            _ => false,
        }
    }
}

fn cards_height(n: usize) -> f32 {
    n as f32 * (CARD_H + CARD_GAP) - CARD_GAP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskmgr::sampler::Sensors;

    #[test]
    fn a_cards_line_has_only_what_is_measured() {
        assert_eq!(measured(&[(Some(38.04), "°C"), (None, "W"), (Some(5.5), "GHz")]), "38.0 °C \u{00B7} 5.5 GHz");
        assert_eq!(measured(&[(Some(254.6), "W")]), "255 W");
        assert_eq!(measured(&[(None, "W")]), "");
    }

    #[test]
    fn the_cards_say_what_there_is() {
        let t = TaskPanel::new();
        let s = SystemSample { cpu: 12.4, mem_used: 6 * 1024 * MIB, mem_total: 48 * 1024 * MIB - 200 * MIB, gpu_temp_c: Some(42), down_bps: 2 * MIB, ..SystemSample::default() };
        let cards = t.cards(&s);
        let got: Vec<(&str, &str, &str)> = cards.iter().map(|c| (c.label, c.value.as_str(), c.note.as_str())).collect();
        assert_eq!(
            got,
            [
                ("Processor", "12%", ""),
                ("Memory", "6.0 GB", "13% of 48 GB"),
                ("Graphics card", "\u{2013}", "42.0 °C"),
                ("Disk", "0 KB/s", ""),
                ("Network", "\u{2193} 2.0 MB/s", "\u{2191} 0 KB/s"),
            ]
        );
        assert!((s.mem_part() - 0.1255).abs() < 0.001, "{}", s.mem_part());
        let hot = SystemSample { sensors: Sensors { gpu_temp: Some(50.2), gpu_memory: Some(2.6), disks: vec![("C".into(), 41.0)], ..Sensors::default() }, gpu: Some(40.0), npu: Some(1.0), ..s };
        let cards = t.cards(&hot);
        assert_eq!(cards.len(), 6);
        assert_eq!((cards[2].value.as_str(), cards[2].note.as_str()), ("40%", "50.2 °C \u{00B7} 2.6 GB memory"), "HWiNFO's own reading first");
        assert_eq!(cards[4].note, "C: 41.0 °C");
    }

    #[test]
    fn memory_reads_like_task_manager() {
        assert_eq!(fmt_mem(0), "0 MB");
        assert_eq!(fmt_mem(350 * MIB), "350 MB");
        assert_eq!(fmt_mem(1536 * MIB), "1.5 GB");
    }

    #[test]
    fn rates_pick_a_unit() {
        assert_eq!(fmt_rate(0), "0 KB/s");
        assert_eq!(fmt_rate(500 * 1024), "500 KB/s");
        assert_eq!(fmt_rate(12 * MIB + MIB / 2), "12.5 MB/s");
    }

    #[test]
    fn a_rates_curve_reaches_up_to_the_minutes_highest_with_a_floor() {
        let mut h = History::default();
        assert!(h.parts(100.0).is_empty(), "nothing read yet");
        h.push(10.0);
        assert_eq!(h.parts(100.0), [0.1], "peak below the floor uses the floor");
        h.push(400.0);
        h.push(100.0);
        assert_eq!(h.parts(100.0), [0.025, 1.0, 0.25]);
        (0..HISTORY).for_each(|_| h.push(50.0));
        assert_eq!(h.parts(100.0), [0.5; HISTORY]);
        let mut none = History::default();
        none.push(0.0);
        assert_eq!(none.parts(0.0), [0.0], "nothing at all is no fraction of itself");
    }

    #[test]
    fn rows_sent_again_for_a_search_never_move_the_curves() {
        let mut h = Histories::default();
        let reading = |disk_bps| SystemSample { disk_bps, reading: true, ..SystemSample::default() };
        h.record(&reading(MIB));
        h.record(&reading(MIB / 2));
        for _ in 0..HISTORY {
            h.record(&SystemSample { disk_bps: MIB / 2, reading: false, ..SystemSample::default() });
        }
        assert_eq!(h.disk.parts(1.0), [1.0, 0.5], "the peak is still there");
    }

    #[test]
    fn the_list_scrolls_by_the_pixel_and_stops_at_the_ends() {
        assert_eq!(rows_from(0.0, 12, 5), (0, 0.0, 0.0));
        assert_eq!(rows_from(ROW_H * 2.5, 12, 5), (2, ROW_H * 0.5, ROW_H * 2.5));
        assert_eq!(rows_from(-30.0, 12, 5), (0, 0.0, 0.0));
        assert_eq!(rows_from(ROW_H * 99.0, 12, 5), (7, 0.0, ROW_H * 7.0));
        assert_eq!(rows_from(ROW_H * 3.0, 4, 5), (0, 0.0, 0.0));
    }

    #[test]
    fn rows_fit_the_space_and_respect_the_cap() {
        assert_eq!(rows_that_fit(6.4 * ROW_H, 8), 6);
        assert_eq!(rows_that_fit(6.4 * ROW_H, 3), 3);
        assert_eq!(rows_that_fit(10.0, 8), 0);
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_tasks() {
        use crate::ui::painter::shot;
        shot::speak();
        use crate::i18n::samples::made_up;
        let row = |i: u32, name: &str, cpu, mem: u64| AppRow {
            key: name.to_lowercase(),
            display: name.into(),
            exe_path: Some(name.into()),
            procs: (0..=(mem / 300)).map(|n| ProcId { pid: i * 100 + n as u32, create_time: 0 }).collect(),
            cpu,
            mem: mem * MIB,
            ..AppRow::default()
        };
        let mut apps = vec![row(1, made_up("Browser"), 6.2, 2560), row(2, made_up("Photo editor"), 3.8, 910), row(3, made_up("Music"), 0.9, 310), row(4, made_up("Mail"), 0.4, 220), row(5, made_up("Notes"), 0.1, 84)];
        apps.push(AppRow { admin: true, ..row(6, "HWiNFO", 0.1, 36) });
        apps.extend((7..24).map(|i| row(i, &format!("{} {i}", made_up("App")), 0.0, u64::from(80 - i))));
        apps[1].cpu = 61.0;
        for (i, a) in apps.iter_mut().enumerate() {
            a.gpu = Some([3.0, 38.0, 0.0, 1.0].get(i).copied().unwrap_or(0.0));
        }
        let mut t = TaskPanel::new();
        for i in 0..60 {
            let w = |k: f32, base: f32, swing: f32| base + swing * ((i as f32 * k).sin() + (i as f32 * k * 2.3).sin());
            t.hist.cpu.push(w(0.35, 0.23, 0.06));
            t.hist.mem.push(0.46);
            t.hist.gpu.push(w(0.5, 0.17, 0.05));
            t.hist.disk.push(w(0.9, 3.0e6, 1.4e6));
            t.hist.net.push(w(0.6, 2.0e6, 0.9e6));
        }
        t.sample = Some(SystemSample { cpu: 23.0, mem_used: 7500 * MIB, mem_total: 16384 * MIB, gpu: Some(17.0), gpu_temp_c: Some(51), npu: None, disk_bps: 3 * MIB, down_bps: 2 * MIB, up_bps: 80 * 1024, apps, reading: true, ..SystemSample::default() });
        t.sample.as_mut().unwrap().sensors = Sensors { cpu_temp: Some(38.0), cpu_power: Some(54.8), cpu_clock: Some(5.5), gpu_temp: Some(42.2), gpu_power: Some(25.2), gpu_memory: Some(2.6), disks: vec![("C".into(), 41.0), ("D".into(), 44.0)] };
        t.end = EndState::Confirm { key: made_up("Mail").to_lowercase() };
        shot::tab_tall("tab-taskmgr", PanelId::TaskMgr, t.open_extra(), |p, area, hits| {
            for (name, glyph, c) in [
                ("Browser", '\u{E774}', Rgba(0x3B, 0x82, 0xF6, 0xFF)),
                ("Photo editor", '\u{E91B}', Rgba(0xA8, 0x55, 0xF7, 0xFF)),
                ("Music", '\u{E8D6}', Rgba(0xF9, 0x73, 0x55, 0xFF)),
                ("Mail", '\u{E715}', Rgba(0x0E, 0xA5, 0xA5, 0xFF)),
                ("Notes", '\u{E70B}', Rgba(0xEA, 0xB3, 0x08, 0xFF)),
            ] {
                app_icons::put(made_up(name), shot::app_icon(p, 40, glyph, c));
            }
            t.draw(p, area, hits);
        });
    }
}
