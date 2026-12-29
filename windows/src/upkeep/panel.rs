use std::time::{Duration, Instant};

use super::disk::{self, kind::Kind};
use super::facts::{self, Facts};
use super::history::{self, Last, Past};
use super::run::{self, Run, Stage};
use super::window::{self, leaves_in, shell_open};
use super::{News, Preset, size};
use crate::config::Rgba;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{percent, tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::popups::PopupKind;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit::{self, fade};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::tabs::TabNews;

const DISK: &str = k!("Windows' disk");
const BAR_H: f32 = 5.0;
const BAR_ROOM: f32 = 11.0;
const LAST: &str = k!("Last maintenance");
const GLYPH: char = '\u{E90F}';
const GLYPH_DONE: char = '\u{E73E}';
const GLYPH_TROUBLE: char = '\u{E783}';
const MIND: Rgba = Rgba(0xFC, 0xD1, 0x16, 0xFF);
const LINE_H: f32 = 22.0;
const ROW_H: f32 = 25.0;
const COUNT_MS: u32 = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UpkeepAction {
    Window,
    Preset(Preset),
    Stop,
    Past,
    Disk,
    Seen,
}

#[derive(Default)]
pub struct UpkeepPanel {
    past: Option<Past>,
    last: Last,
    remind: bool,
    facts: Facts,
    filled: Vec<(Kind, u64)>,
    run: Run,
    open: bool,
    popups: Vec<PopupKind>,
    read: Option<Instant>,
}

impl UpkeepPanel {
    pub fn new(tx: &EventSender) -> Self {
        run::resume(tx);
        history::watch_month(tx);
        Self { remind: true, ..Self::default() }
    }

    fn hear(&mut self) {
        (self.facts, self.run, self.last) = (facts::now(), run::now(), history::last());
    }

    fn read_past(&mut self) {
        let running = self.run.active().then(|| std::path::PathBuf::from(&self.run.progress.klasor));
        self.past = history::past(running.as_deref());
        self.read = Some(Instant::now());
    }

    fn waits(&self) -> bool {
        let once = crate::brand::ALL_ON || self.last.of(Preset::Full).is_some();
        self.remind && once && self.facts.known && self.last.late(Preset::Full, chrono::Local::now().timestamp())
    }

    fn button(p: &mut Painter, x: f32, r: RectF, icon: Option<LineIcon>, label: &str, a: UpkeepAction, hits: &mut Vec<HitRegion>) -> f32 {
        let b = RectF { x, w: kit::button_w(p, icon.is_some(), label), ..r };
        kit::button(p, b, icon, label);
        p.light_as(b, kit::BUTTON_R);
        hits.push(HitRegion { rect: b, action: Action::Upkeep(a), drag: false });
        b.x + b.w + kit::GAP
    }

    fn draw_presets(&self, p: &mut Painter, c: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        kit::card(p, c);
        let inner = RectF { x: c.x + kit::PAD, y: c.y + kit::PAD, w: c.w - 2.0 * kit::PAD, h: c.h - 2.0 * kit::PAD };
        let head = RectF { h: kit::CAPTION_H, ..inner };
        kit::icon_caption(p, head, LineIcon::Wrench, tr("Ready choices"));
        p.text(tr("Last done"), head, &TextStyle { size: 11.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() });
        let now = chrono::Local::now().timestamp();
        let top = inner.y + kit::CAPTION_H + 5.0;
        let step = ((c.y + c.h - 7.0 - top) / Preset::ALL.len() as f32).min(ROW_H + 4.0);
        for (i, preset) in Preset::ALL.into_iter().enumerate() {
            let row = RectF { x: inner.x - 6.0, y: top + i as f32 * step, w: inner.w + 12.0, h: step.min(ROW_H) };
            let at = self.facts.last_done(&self.last, preset);
            let late = preset != Preset::Settings && at.map_or(preset == Preset::Full && crate::brand::ALL_ON, |t| now - t >= history::MONTH);
            let words = at.map_or(tr("Never done").into(), |t| history::ago(t, now));
            let right = TextStyle { size: 12.5, color: if late { MIND } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
            let w = p.text_width(&words, &right).ceil() + 1.0;
            let text = RectF { x: inner.x, w: inner.w, ..row };
            p.text(&words, text, &right);
            p.icon(preset.glyph(), RectF { w: 16.0, ..text }, 13.0, fade(theme.text, 0xB4));
            let st = TextStyle { size: 13.0, color: theme.text, ..TextStyle::default() };
            p.text(preset.name(), RectF { x: text.x + 25.0, w: text.w - 25.0 - w - 8.0, ..text }, &st);
            p.light_as(row, kit::ROW_R);
            hits.push(HitRegion { rect: row, action: Action::Upkeep(UpkeepAction::Preset(preset)), drag: false });
        }
    }

    fn draw_state(&self, p: &mut Painter, c: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        kit::card(p, c);
        let inner = RectF { x: c.x + kit::PAD, y: c.y + kit::PAD, w: c.w - 2.0 * kit::PAD, h: c.h - 2.0 * kit::PAD };
        kit::icon_caption(p, RectF { h: kit::CAPTION_H, ..inner }, LineIcon::Pulse, tr("Now"));
        let bottom = RectF { y: inner.y + inner.h - kit::BUTTON_H, h: kit::BUTTON_H, ..inner };
        Self::button(p, inner.x, bottom, Some(LineIcon::Open), tr("Open the Maintenance window"), UpkeepAction::Window, hits);
        let f = &self.facts;
        let mut rows: Vec<(&str, String, bool)> = Vec::new();
        if let Some(last) = &self.past {
            let (words, mind) = match &last.counts {
                Some(n) if n.warnings > 0 => (trf("Warnings: {}", &[&n.warnings]), true),
                Some(_) => (tr("No problems").to_string(), false),
                None => (tr("Broken off").into(), true),
            };
            rows.push((LAST, words, mind));
        }
        if let Some((free, all)) = f.drive {
            rows.push((DISK, trf("{} free", &[&size(free)]), free < all / 10));
        }
        rows.push((k!("Temporary files"), f.temp.map_or("…".into(), size), f.temp.is_some_and(|b| b > 5 << 30)));
        if f.reboot_pending {
            rows.push((k!("Restart"), tr("An update is waiting").into(), true));
        } else if let Some((n, b)) = f.bin {
            rows.push((k!("Recycle Bin"), if n == 0 { tr("Empty").into() } else { size(b) }, false));
        }
        let next = self.last.next(chrono::Local::now().timestamp());
        rows.push(match next {
            _ if !self.remind => (k!("Monthly reminder"), tr("Off").into(), false),
            Some(day) => (k!("Monthly reminder"), day, false),
            None if !crate::brand::ALL_ON && self.last.of(Preset::Full).is_none() => (k!("Monthly reminder"), tr("After the first one").into(), false),
            None => (k!("Monthly maintenance"), tr("It is time").into(), true),
        });
        let mut y = inner.y + kit::CAPTION_H + 6.0;
        let mut left = rows.len();
        for (name, words, mind) in rows {
            let row = RectF { y, h: LINE_H, ..inner };
            if row.y + row.h > bottom.y {
                break;
            }
            let st = TextStyle { size: 12.5, color: theme.subtext, ..TextStyle::default() };
            let nw = p.text_width(tr(name), &st).ceil() + 8.0;
            p.text(tr(name), row, &st);
            let right = TextStyle { size: 12.5, weight: 500, color: if mind { MIND } else { theme.text }, align: Align::Right, ..TextStyle::default() };
            p.text(&words, RectF { x: row.x + nw, w: row.w - nw, ..row }, &right);
            let bar = name == DISK && y + LINE_H * left as f32 + BAR_ROOM <= bottom.y;
            if bar && let Some((free, all)) = f.drive {
                self.draw_disk(p, RectF { y: y + LINE_H + 1.0, h: BAR_H, ..inner }, free, all);
            }
            let tall = if bar { LINE_H + BAR_ROOM } else { LINE_H };
            left -= 1;
            if let Some(a) = [(LAST, UpkeepAction::Past), (DISK, UpkeepAction::Disk)].into_iter().find(|(n, _)| *n == name).map(|(_, a)| a) {
                let lit = RectF { x: row.x - 6.0, w: row.w + 12.0, h: tall, ..row };
                p.light_as(lit, kit::ROW_R);
                hits.push(HitRegion { rect: lit, action: Action::Upkeep(a), drag: false });
            }
            y += tall;
        }
    }

    fn draw_disk(&self, p: &mut Painter, r: RectF, free: u64, all: u64) {
        let used = all.saturating_sub(free);
        p.round_rect(r, BAR_H / 2.0, fade(p.theme.text, 0x1E));
        let w = r.w * used as f32 / all.max(1) as f32;
        let known: u64 = self.filled.iter().map(|(_, size)| size).sum();
        if known == 0 {
            p.round_rect(RectF { w: w.max(BAR_H), ..r }, BAR_H / 2.0, p.theme.accent);
            return;
        }
        let mut colours: Vec<([u8; 3], u64)> = Vec::new();
        for (k, size) in &self.filled {
            let c = k.colour();
            match colours.iter_mut().find(|(o, _)| *o == c) {
                Some((_, sum)) => *sum += size,
                None => colours.push((c, *size)),
            }
        }
        let mut x = r.x;
        for (c, size) in colours {
            let part = w * size as f32 / known as f32;
            if part >= 2.0 {
                let [r_, g, b] = c.map(|c| c + ((255 - c) as f32 * 0.28) as u8);
                p.round_rect(RectF { x, w: part - 1.0, ..r }, 1.5, Rgba(r_, g, b, 0xFF));
            }
            x += part;
        }
    }

    fn draw_run(&self, p: &mut Painter, c: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        kit::card(p, c);
        let inner = RectF { x: c.x + kit::PAD + 2.0, y: c.y + kit::PAD, w: c.w - 2.0 * kit::PAD - 4.0, h: c.h - 2.0 * kit::PAD };
        let g = &self.run.progress;
        let n = g.adimlar.len();
        let (caption, title, text) = match &self.run.stage {
            Stage::Asking => (tr("The maintenance is starting"), tr("Windows asks for permission").to_string(), tr("With Yes it starts.").to_string()),
            Stage::Running => {
                let step = if g.step().is_empty() { tr("Getting ready") } else { g.step() };
                (g.name(), self.run.percent.map_or(step.to_string(), |v| format!("{step}, {}", percent(v))), if self.run.stopping { tr("It stops when the job it is at is done.").into() } else { g.satir.clone() })
            }
            Stage::Counting(s) => (
                tr("The maintenance is done"),
                leaves_in(*s, g.bitis == "kapat"),
                if self.run.stopping { tr("Calling it off…").into() } else { tr("Save your open files, or call it off.").into() },
            ),
            Stage::Over => (
                tr("The maintenance is done"),
                format!("{}: {}", g.name(), self.run.counts().words()),
                if !g.hata.is_empty() { g.hata.clone() } else if g.yeniden_baslat && g.bitis != "kapat" { tr("Some changes need a restart.").into() } else { self.run.found().first().map(|l| l.text.clone()).unwrap_or_default() },
            ),
            Stage::Broken => (tr("The maintenance was broken off"), trf("Last job: {}", &[&g.step()]), tr("The PC went off, or the maintenance was ended from outside.").into()),
            Stage::Refused(why) => (tr("The maintenance didn't start"), why.clone(), String::new()),
            Stage::Idle => return,
        };
        kit::icon_caption(p, RectF { h: kit::CAPTION_H, ..inner }, LineIcon::Wrench, caption);
        if matches!(self.run.stage, Stage::Running) && n > 0 {
            let st = TextStyle { size: 12.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
            p.text(&format!("{} / {n}", g.adim), RectF { h: kit::CAPTION_H, ..inner }, &st);
        }
        let bottom = RectF { y: inner.y + inner.h - kit::BUTTON_H, h: kit::BUTTON_H, ..inner };
        let block = 24.0 + 14.0 + 20.0;
        let top = inner.y + kit::CAPTION_H;
        let y = top + ((bottom.y - top - block) / 2.0).max(6.0);
        let strong = kit::fitting(p, &title, TextStyle { size: 16.0, weight: 600, color: theme.text, ..TextStyle::default() }, inner.w, 12.0);
        p.text(&title, RectF { y, h: 24.0, ..inner }, &strong);
        let track = RectF { y: y + 30.0, h: 5.0, ..inner };
        if matches!(self.run.stage, Stage::Running | Stage::Asking) {
            p.round_rect(track, 2.5, fade(theme.text, 0x22));
            if n > 0 {
                p.round_rect(RectF { w: (track.w * self.run.fraction()).max(5.0), ..track }, 2.5, theme.accent);
            }
        }
        p.text(&text, RectF { y: y + 40.0, h: 20.0, ..inner }, &TextStyle { size: 12.5, color: theme.subtext, ..TextStyle::default() });

        let x = match &self.run.stage {
            Stage::Running if !self.run.stopping => Self::button(p, inner.x, bottom, None, tr("Stop"), UpkeepAction::Stop, hits),
            Stage::Counting(_) if !self.run.stopping => Self::button(p, inner.x, bottom, None, tr("Call it off, stay on"), UpkeepAction::Stop, hits),
            Stage::Over | Stage::Broken | Stage::Refused(_) => Self::button(p, inner.x, bottom, None, tr("OK"), UpkeepAction::Seen, hits),
            _ => inner.x,
        };
        let label = if matches!(self.run.stage, Stage::Over) { tr("Show the result") } else { tr("Open the window") };
        Self::button(p, x, bottom, Some(LineIcon::Open), label, UpkeepAction::Window, hits);
    }

    fn act(&mut self, a: UpkeepAction, ctx: &mut Ctx) {
        match a {
            UpkeepAction::Window => window::open(ctx.dev, None, ctx.cfg, ctx.tx),
            UpkeepAction::Disk => window::open_disk(ctx.dev, ctx.cfg, ctx.tx),
            UpkeepAction::Preset(c) => window::open(ctx.dev, Some(c), ctx.cfg, ctx.tx),
            UpkeepAction::Past => {
                let Some(p) = &self.past else { return };
                let there = p.report.is_dir() || super::history::is_text(&p.report) && p.report.exists();
                let to = if there { p.report.clone() } else { super::history::reports() };
                shell_open(&to.to_string_lossy(), "");
            }
            UpkeepAction::Stop => {
                run::stop();
                self.hear();
                return;
            }
            UpkeepAction::Seen => {
                run::dismiss();
                self.hear();
                self.read_past();
                window::refresh();
                return;
            }
        }
        ctx.tx.send(AppEvent::CloseIsland);
    }
}

impl Panel for UpkeepPanel {
    fn id(&self) -> PanelId {
        PanelId::Upkeep
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.open = true;
        self.remind = ctx.cfg.upkeep.remind;
        self.hear();
        self.read_past();
        self.filled = disk::kept();
        facts::look(false, ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.open = false;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if !matches!(self.run.stage, Stage::Idle) {
            self.draw_run(p, area, hits);
            return;
        }
        let left = RectF { w: ((area.w - kit::GAP) * 0.53).floor(), ..area };
        self.draw_presets(p, left, hits);
        self.draw_state(p, RectF { x: left.x + left.w + kit::GAP, w: area.w - left.w - kit::GAP, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Upkeep(a) = a else { return false };
        self.act(*a, ctx);
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        if self.remind != ctx.cfg.upkeep.remind {
            self.remind = ctx.cfg.upkeep.remind;
            window::set_remind(self.remind);
        }
        let AppEvent::Upkeep(news) = e else { return false };
        let was = self.run.active();
        self.hear();
        match news {
            News::Facts | News::Disk => {}
            News::Run if self.open && self.read.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) => self.read_past(),
            News::Run => {}
            News::Due => {
                let now = chrono::Local::now().timestamp();
                if self.remind && self.last.due(now) {
                    history::said(now);
                    self.last = history::last();
                    self.popups.push(PopupKind::Upkeep { glyph: GLYPH, title: tr("Time for the monthly maintenance").into(), detail: history::due_words(&self.last, now) });
                }
            }
            News::Counting => {
                let what = leaves_in(120, self.run.progress.bitis == "kapat");
                self.popups.push(PopupKind::Upkeep { glyph: GLYPH, title: tr("The maintenance is done").into(), detail: what });
            }
            News::Ended { title, detail, trouble } => {
                self.read_past();
                self.popups.push(PopupKind::Upkeep { glyph: if *trouble { GLYPH_TROUBLE } else { GLYPH_DONE }, title: title.clone(), detail: detail.clone() });
            }
        }
        self.open || was != self.run.active()
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn tick_ms(&self) -> Option<u32> {
        matches!(self.run.stage, Stage::Counting(_)).then_some(COUNT_MS)
    }

    fn countdown(&self) -> Option<String> {
        let Stage::Counting(s) = self.run.stage else { return None };
        Some(format!("{}:{:02}", s / 60, s % 60))
    }

    fn strip_indicator(&self) -> Option<StripIndicator> {
        self.run.active().then_some(StripIndicator { glyph: GLYPH, color: MIND, badge: None })
    }

    fn news(&self) -> Option<TabNews> {
        (self.run.active() || self.waits()).then_some(TabNews::Dot)
    }
}

#[cfg(test)]
mod tests {
    use super::super::facts::Scan;
    use super::super::history::Counts;
    use super::super::run::{Line, Progress};
    use super::*;
    use crate::ui::painter::shot;

    fn panel() -> UpkeepPanel {
        let ago = |days: i64| chrono::Local::now().timestamp() - days * 86_400;
        UpkeepPanel {
            remind: true,
            past: Some(Past { report: std::path::PathBuf::new(), counts: Some(Counts { done: 14, warnings: 2, advice: 3 }) }),
            last: Last::of_presets(&[(Preset::Full, ago(11)), (Preset::Quick, ago(1)), (Preset::Repair, ago(11)), (Preset::Reports, ago(75)), (Preset::Settings, ago(75))]),
            facts: Facts {
                known: true,
                drive: Some((38 << 30, 476 << 30)),
                temp: Some(3_400_000_000),
                bin: Some((14, 1_300_000_000)),
                scan: Some(Some(Scan { ended: Some(chrono::Local::now().timestamp() - 11 * 86_400), broken: false })),
                reboot_pending: true,
                ..Facts::default()
            },
            ..UpkeepPanel::default()
        }
    }

    fn running(stage: Stage) -> Run {
        let progress = Progress {
            ad: "tam-bakim".into(),
            adimlar: (0..18).map(|i| if i == 6 { "Windows görüntüsü onarımı (DISM)".into() } else { format!("{i}") }).collect(),
            adim: 7,
            satir: "Windows görüntüsü denetlenip onarılıyor (10-30 dk). Yüzde göstergesi uzun süre aynı yerde durabilir; bu normaldir.".into(),
            bitis: "kapat".into(),
            yapilanlar: vec!["a".into(); 14],
            uyarilar: vec![Line { text: "Aygıt Yöneticisinde sorunlu bir aygıt var: Bilinmeyen aygıt (kod 28).".into(), ..Line::default() }],
            ..Progress::default()
        };
        Run { stage, progress, percent: Some(45), ..Run::default() }
    }

    fn drawn(name: &str, mut panel: UpkeepPanel) -> Vec<Action> {
        let mut all = Vec::new();
        shot::tab_as(name, PanelId::Upkeep, |p, area, hits| {
            let from = hits.len();
            panel.draw(p, area, hits);
            for h in &hits[from..] {
                assert!(h.rect.x >= area.x - 8.0 && h.rect.x + h.rect.w <= area.x + area.w + 8.0 && h.rect.y + h.rect.h <= area.y + area.h + 0.5, "{:?} is out of the tab", h.action);
                all.push(h.action.clone());
            }
        });
        all
    }

    #[test]
    #[ignore = "draws pictures"]
    fn picture_upkeep_tab() {
        let hits = drawn("tab-upkeep", panel());
        for p in Preset::ALL {
            assert!(hits.contains(&Action::Upkeep(UpkeepAction::Preset(p))), "{} fits", p.name());
        }
        assert!(hits.contains(&Action::Upkeep(UpkeepAction::Disk)));
        let mut p = panel();
        p.filled = vec![(Kind::Game, 136 << 30), (Kind::System, 63 << 30), (Kind::Video, 46 << 30), (Kind::Program, 21 << 30), (Kind::Data, 20 << 30), (Kind::Download, 14 << 30)];
        assert_eq!(drawn("tab-upkeep-disk", p).len(), hits.len());
        assert!(hits.contains(&Action::Upkeep(UpkeepAction::Window)) && hits.contains(&Action::Upkeep(UpkeepAction::Past)));
        drawn("tab-upkeep-first", UpkeepPanel { past: None, last: Last::default(), facts: Facts { reboot_pending: false, scan: Some(None), ..panel().facts }, ..panel() });
        let hits = drawn("tab-upkeep-running", UpkeepPanel { run: running(Stage::Running), ..panel() });
        assert_eq!(hits, [Action::Upkeep(UpkeepAction::Stop), Action::Upkeep(UpkeepAction::Window)]);
        let hits = drawn("tab-upkeep-counting", UpkeepPanel { run: running(Stage::Counting(105)), ..panel() });
        assert_eq!(hits[0], Action::Upkeep(UpkeepAction::Stop));
        drawn("tab-upkeep-over", UpkeepPanel { run: running(Stage::Over), ..panel() });
        drawn("tab-upkeep-asking", UpkeepPanel { run: running(Stage::Asking), ..panel() });
        drawn("tab-upkeep-refused", UpkeepPanel { run: running(Stage::Refused("Yönetici izni verilmedi, hiçbir şey yapılmadı.".into())), ..panel() });
    }

    #[test]
    fn the_closed_island_counts_down_and_marks_one_that_runs() {
        let p = UpkeepPanel { run: running(Stage::Counting(65)), ..panel() };
        assert_eq!(p.countdown().as_deref(), Some("1:05"));
        assert!(p.strip_indicator().is_some() && p.tick_ms().is_some());
        assert_eq!(p.news(), Some(TabNews::Dot));
        let p = panel();
        assert!(p.countdown().is_none() && p.strip_indicator().is_none() && p.tick_ms().is_none() && p.news().is_none());
        let p = UpkeepPanel { last: Last::default(), ..panel() };
        assert!(p.strip_indicator().is_none() && p.news() == crate::brand::ALL_ON.then_some(TabNews::Dot));
        assert!(UpkeepPanel { remind: false, ..p }.news().is_none());
    }
}
