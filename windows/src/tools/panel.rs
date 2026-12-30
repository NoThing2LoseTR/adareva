use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::capture::{self, SHOWN};
use super::convert::{self, Kind, Outcome};
use super::filee::packs::Pack;
use super::filee::run::How;
use super::filee::{self, Step};
use super::offers::{Lot, What};
use super::window::{WHEEL_STEP, Zone, step_text};
use super::filee::tasks::EDIT;
use super::{News, choose, edit, film};
use crate::controls::system;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{percent, tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::preview::content::size_text;
use crate::render::image::upload_pbgra;
use crate::search::shell::show_in_folder;
use crate::taskbar::icons::{icon_pixels, thumbnail_pixels};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit::{self, BUTTON_H, CAPTION_H, GAP, PAD};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::tabs::content_height;
use crate::{log, net, shelf};

const SHOTS_PART: f32 = 0.5;
const UNDER_HEAD: f32 = 10.0;
const FACE_PX: i32 = 112;

pub const GLYPH_DONE: char = '\u{E73E}';
pub const GLYPH_SHOT: char = '\u{E722}';
pub const GLYPH_TROUBLE: char = '\u{E783}';

#[derive(Clone, Debug, PartialEq)]
pub enum ToolAction {
    Area,
    Screen,
    OpenShot(usize),
    Folder,
    Choose,
    Convert(What),
    Fetch,
    Cancel,
    Show,
    OpenMade,
    Keep,
    Again,
    Clear,
    Small(bool),
}

#[derive(Default)]
pub(super) enum Work {
    #[default]
    Empty,
    Ready(Lot),
    Asking { lot: Lot, what: What, packs: Vec<&'static Pack> },
    Running { job: u64, lot: Lot, what: What, step: Step, part: f32, stop: Arc<AtomicBool> },
    Done { lot: Lot, out: Outcome },
}

pub(super) struct Face {
    pub(super) of: String,
    pub(super) bytes: u64,
    pub(super) picture: Option<ID2D1Bitmap1>,
    pub(super) side: Option<u32>,
}

#[derive(Default)]
pub struct ToolsPanel {
    shots: Vec<(PathBuf, ID2D1Bitmap1, (u32, u32))>,
    key: String,
    pub(super) work: Work,
    window: bool,
    over: Option<Lot>,
    pub(super) zones: Vec<(RectF, Zone)>,
    pub(super) at: (f32, f32),
    pub(super) scroll: f32,
    pub(super) tall: f32,
    usual: f32,
    pub(super) face: Option<Face>,
    pub(super) trouble: Option<String>,
    jobs: u64,
    popups: Vec<PopupKind>,
}

pub fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

pub(super) fn called(files: &[String]) -> String {
    let kind = convert::together(files).filter(|(_, f)| f.len() == files.len()).map(|(k, _)| k);
    match (files, kind) {
        ([one], _) => file_name(one),
        (many, Some(Kind::Picture)) => trf("{} pictures", &[&many.len()]),
        (many, Some(Kind::Sound)) => trf("{} sound files", &[&many.len()]),
        (many, Some(Kind::Video)) => trf("{} videos", &[&many.len()]),
        (many, Some(Kind::Document)) => trf("{} documents", &[&many.len()]),
        (many, Some(Kind::Pdf)) => trf("{} PDFs", &[&many.len()]),
        (many, Some(Kind::Sheet)) => trf("{} spreadsheets", &[&many.len()]),
        (many, Some(Kind::Slides)) => trf("{} presentations", &[&many.len()]),
        (many, None) => trf("{} files", &[&many.len()]),
    }
}

pub(super) fn made_text(made: &[String]) -> String {
    match made {
        [one] => trf("Saved as {}", &[&file_name(one)]),
        many => trf("{} files saved", &[&many.len()]),
    }
}

pub(super) fn rest_text(o: &Outcome) -> String {
    match o.failed.as_slice() {
        [] if o.sizes.0 > 0 && !o.stopped => trf("{} before, {} now", &[&size_text(o.sizes.0), &size_text(o.sizes.1)]),
        [] if o.stopped => tr("Stopped; the rest wasn't converted").into(),
        [] => tr("Next to the original, which is unchanged").into(),
        [one] => trf("Not converted: {}", &[&file_name(one)]),
        many => trf("Not converted: {} and {} more", &[&file_name(&many[0]), &(many.len() - 1)]),
    }
}

fn look(files: Vec<String>, tx: EventSender) {
    net::spawn("convert-look", move || {
        let Some(of) = files.first().cloned() else { return };
        let bytes = files.iter().filter_map(|f| std::fs::metadata(f).ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
        let (size, pixels) = match thumbnail_pixels(&of, FACE_PX).or_else(|_| icon_pixels(&of, FACE_PX)) {
            Ok((w, h, px)) => ((w, h), px),
            Err(e) => {
                log::debug(&format!("convert: no picture: {e}"));
                ((0, 0), Vec::new())
            }
        };
        tx.send(AppEvent::Tool(News::Looked { of: of.clone(), bytes, size, pixels }));
        if convert::kind_of(&of) == Some(Kind::Video) {
            let side = film::side(&files);
            tx.send(AppEvent::Tool(News::Film(film::News::Side { of, side })));
        }
    });
}

impl ToolsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn learn(&mut self, lot: &mut Lot, tx: &EventSender) {
        if lot.files.first() != self.face.as_ref().map(|f| &f.of) {
            self.face = None;
            look(lot.files.clone(), tx.clone());
        } else if let Some(side) = self.face.as_ref().and_then(|f| f.side) {
            lot.side = Some(side);
            lot.look_again();
        }
        filee::run::ask(lot.unknown(), tx.clone());
    }

    fn take_files(&mut self, files: &[String], tx: &EventSender) {
        if matches!(self.work, Work::Running { .. }) {
            self.trouble = Some(tr("Wait for this one first").into());
            return;
        }
        match Lot::of(files) {
            Some(lot) => self.take(lot, tx),
            None => {
                self.trouble = Some(tr("That kind of file can't be converted").into());
                self.work = Work::Empty;
            }
        }
    }

    fn take(&mut self, mut lot: Lot, tx: &EventSender) {
        self.learn(&mut lot, tx);
        self.work = Work::Ready(lot);
        (self.window, self.scroll, self.trouble) = (true, 0.0, None);
    }

    fn convert(&mut self, what: What, tx: &EventSender) {
        let lot = match std::mem::take(&mut self.work) {
            Work::Ready(lot) => lot,
            other => {
                self.work = other;
                return;
            }
        };
        let packs = lot.offer(what).map(|o| o.packs.clone()).unwrap_or_default();
        if packs.is_empty()
            && let (What::Do(t), Some(film)) = (what, lot.files.first())
            && t.id == EDIT
        {
            tx.send(AppEvent::Tool(News::Film(film::News::Open(film.clone()))));
            return;
        }
        self.window = true;
        if packs.is_empty() {
            self.start(lot, what, packs, tx);
        } else {
            self.work = Work::Asking { lot, what, packs };
        }
    }

    fn start(&mut self, lot: Lot, what: What, packs: Vec<&'static Pack>, tx: &EventSender) {
        self.jobs += 1;
        self.trouble = None;
        let (files, tx) = (lot.files.clone(), tx.clone());
        let stop = match (what, convert::together(&lot.files)) {
            (What::Own(to), Some((kind, _))) => filee::job::start_with(self.jobs, packs, tx, move |stop, progress| convert::convert(&files, kind, to, stop, progress)),
            (What::Own(_), None) => {
                self.work = Work::Ready(lot);
                return;
            }
            (What::Do(t), _) => edit::start(self.jobs, files, t, packs, tx),
            (What::Filee(how), _) => filee::job::start(self.jobs, files, how, packs, tx),
        };
        self.work = Work::Running { job: self.jobs, lot, what, step: Step::Converting, part: 0.0, stop };
    }

    fn on_progress(&mut self, of: u64, now: f32, doing: Step) -> bool {
        match &mut self.work {
            Work::Running { job, part, step, .. } if *job == of => {
                (*part, *step) = (now, doing);
                true
            }
            _ => false,
        }
    }

    fn on_converted(&mut self, of: u64, o: &Outcome) -> bool {
        if !matches!(&self.work, Work::Running { job, .. } if *job == of) {
            return false;
        }
        let Work::Running { mut lot, what, .. } = std::mem::take(&mut self.work) else { return false };
        let note = |glyph, title: &str, detail| PopupKind::Note { glyph, title: title.into(), detail };
        self.trouble = None;
        let task = matches!(what, What::Do(_) | What::Filee(How::Task(_)));
        let unmade = if task { tr("That didn't work") } else { tr("Not converted") };
        if !o.made.is_empty() {
            let title = match (o.failed.is_empty(), task) {
                (true, false) => tr("Converted"),
                (true, true) => tr("Done"),
                (false, false) => tr("Not all converted"),
                (false, true) => tr("Not all of them worked"),
            };
            self.popups.push(note(GLYPH_DONE, title, made_text(&o.made)));
            if let Some(lot) = (!o.missing.is_empty() && !o.stopped).then(|| Lot::of(&o.failed)).flatten() {
                self.window = true;
                self.work = Work::Asking { lot, what, packs: o.missing.clone() };
                return true;
            }
            self.work = Work::Done { lot, out: o.clone() };
            return true;
        }
        lot.look_again();
        if !o.missing.is_empty() && !o.stopped {
            self.popups.push(note(GLYPH_TROUBLE, unmade, trf("{} is needed for it", &[&o.missing[0].name])));
            self.window = true;
            self.work = Work::Asking { lot, what, packs: o.missing.clone() };
            return true;
        }
        self.work = Work::Ready(lot);
        if !o.stopped {
            self.popups.push(note(GLYPH_TROUBLE, unmade, o.why.clone()));
            self.trouble = Some(o.why.clone());
        }
        true
    }

    fn dropped(&mut self, files: &[String], tx: &EventSender) {
        let zone = self.zone();
        let lot = self.over.take().filter(|l| !l.offers.is_empty());
        match (zone, lot) {
            (Zone::Keep, _) | (_, None) => tx.send(AppEvent::Shelf(shelf::News::Keep(files.to_vec()))),
            (Zone::All, Some(lot)) => self.take(lot, tx),
            (Zone::Into(what), Some(lot)) => {
                self.take(lot, tx);
                self.convert(what, tx);
            }
        }
    }

    fn made(&self) -> Option<&str> {
        match &self.work {
            Work::Done { out, .. } => out.made.first().map(String::as_str),
            _ => None,
        }
    }

    fn draw_shots(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        head(p, r, LineIcon::Screenshot, tr("Screenshot"));
        let inner = r.inset(PAD);
        let st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        let title = CAPTION_H + 6.0 + kit::caption_w(p, tr("Screenshot")) + 10.0;
        let room = inner.w - 28.0 - title;
        if p.text_width(&self.key, &st) <= room {
            p.text(&self.key, RectF { x: inner.x + title, h: CAPTION_H, w: room, ..inner }, &st);
        }
        corner(p, r, LineIcon::Folder, 17.0, ToolAction::Folder, hits);
        let y = inner.y + CAPTION_H + UNDER_HEAD;
        let w = (inner.w - GAP) / 2.0;
        button(p, RectF { x: inner.x, y, w, h: BUTTON_H }, Some(LineIcon::Area), tr("Area"), ToolAction::Area, hits);
        button(p, RectF { x: inner.x + w + GAP, y, w, h: BUTTON_H }, Some(LineIcon::Screen), tr("Screen"), ToolAction::Screen, hits);
        let row = RectF { y: y + BUTTON_H + UNDER_HEAD, h: inner.y + inner.h - y - BUTTON_H - UNDER_HEAD, ..inner };
        if self.shots.is_empty() {
            let st = TextStyle { size: 12.0, align: Align::Center, ..st };
            p.text(tr("The last ones show here"), row, &st);
            return;
        }
        let tw = (row.w - GAP * (SHOWN as f32 - 1.0)) / SHOWN as f32;
        for (i, (_, bmp, size)) in self.shots.iter().enumerate() {
            let cell = fitted(*size, RectF { x: row.x + i as f32 * (tw + GAP), w: tw, ..row });
            p.image(bmp, cell, 5.0);
            p.round_rect_stroke(cell, 5.0, 1.0, kit::fade(theme.text, 0x24));
            p.light_as(cell, 5.0);
            hits.push(HitRegion { rect: cell, action: Action::Tool(ToolAction::OpenShot(i)), drag: false });
        }
    }

    fn draw_convert(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        head(p, r, LineIcon::Convert, tr("Convert"));
        let all = r.inset(PAD);
        let inner = RectF { y: all.y + CAPTION_H + UNDER_HEAD, h: all.h - CAPTION_H - UNDER_HEAD, ..all };
        let name = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
        let soft = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        let line = |n: f32| RectF { y: inner.y + n, h: 18.0, ..inner };
        let foot = RectF { y: inner.y + inner.h - BUTTON_H, h: BUTTON_H, ..inner };
        let trouble = self.trouble.as_deref();
        match &self.work {
            Work::Running { lot, what, step, part, .. } => {
                hits.push(HitRegion { rect: r, action: Action::Tool(ToolAction::Small(false)), drag: false });
                corner(p, r, LineIcon::Up, 17.0, ToolAction::Small(false), hits);
                p.text(&called(&lot.files), line(0.0), &name);
                let how_far = percent((part * 100.0) as u32);
                let number = trouble.map_or(p.text_width(&how_far, &soft) + 2.0, |_| 0.0);
                p.text(trouble.unwrap_or(&step_text(*step, lot.offer(*what))), RectF { w: inner.w - number - if number > 0.0 { 8.0 } else { 0.0 }, ..line(20.0) }, &soft);
                if number > 0.0 {
                    p.text(&how_far, RectF { x: inner.x + inner.w - number, w: number, ..line(20.0) }, &TextStyle { align: Align::Right, ..soft });
                }
                p.progress(RectF { y: inner.y + 50.0, h: 6.0, ..inner }, *part, theme.accent);
                let (cancel, large) = (tr("Cancel"), tr("Enlarge"));
                let most = (foot.w - GAP) / 2.0;
                let (a, b) = (kit::button_w(p, false, cancel).max(86.0), kit::button_w(p, true, large).max(86.0));
                let (a, b) = if a + GAP + b > foot.w { (most, most) } else { (a, b) };
                button(p, RectF { w: a, ..foot }, None, cancel, ToolAction::Cancel, hits);
                button(p, RectF { x: foot.x + a + GAP, w: b, ..foot }, Some(LineIcon::Up), large, ToolAction::Small(false), hits);
            }
            Work::Done { out, .. } => {
                corner(p, r, LineIcon::Close, 15.0, ToolAction::Clear, hits);
                p.text(&made_text(&out.made), line(0.0), &name);
                p.text(trouble.unwrap_or(&rest_text(out)), line(20.0), &soft);
                let w = (foot.w - GAP) / 2.0;
                button(p, RectF { w, ..foot }, Some(LineIcon::Folder), tr("Show it"), ToolAction::Show, hits);
                button(p, RectF { x: foot.x + w + GAP, w, ..foot }, None, tr("More files"), ToolAction::Choose, hits);
            }
            Work::Empty | Work::Ready(_) | Work::Asking { .. } => {
                p.dashed_rect(inner, kit::CARD_R, 1.5, kit::fade(theme.text, 0x48));
                let mid = TextStyle { align: Align::Center, ellipsis: false, ..soft };
                let words = trouble.unwrap_or(tr("Pictures, sound, video, documents, archives and more. The new file is saved beside the old one."));
                let text = RectF { x: inner.x + 12.0, w: inner.w - 24.0, ..inner };
                let rows = (p.text_width(words, &mid) / text.w * 1.08).ceil().clamp(1.0, 3.0);
                let tall = 18.0 + 4.0 + rows * 16.0 + 8.0 + BUTTON_H;
                let y = inner.y + ((inner.h - tall) / 2.0).max(6.0);
                p.text(tr("Drop files here"), RectF { y, h: 18.0, ..text }, &TextStyle { align: Align::Center, ..name });
                p.text(words, RectF { y: y + 22.0, h: rows * 16.0, ..text }, &mid);
                let label = tr("Choose files");
                let w = kit::button_w(p, true, label).min(text.w);
                button(p, RectF { x: text.x + (text.w - w) / 2.0, y: y + 30.0 + rows * 16.0, w, h: BUTTON_H }, Some(LineIcon::Notes), label, ToolAction::Choose, hits);
            }
        }
    }

    fn is_open(&self) -> bool {
        self.window && !matches!(self.work, Work::Empty)
    }
}

pub fn fitted(px: (u32, u32), r: RectF) -> RectF {
    let (w, h) = (px.0.max(1) as f32, px.1.max(1) as f32);
    let k = (r.w / w).min(r.h / h);
    RectF { x: r.x + (r.w - w * k) / 2.0, y: r.y + (r.h - h * k) / 2.0, w: w * k, h: h * k }
}

fn head(p: &mut Painter, r: RectF, icon: LineIcon, title: &str) {
    kit::card(p, r);
    let inner = r.inset(PAD);
    kit::icon_caption(p, RectF { w: inner.w - 26.0, h: CAPTION_H, ..inner }, icon, title);
}

fn corner(p: &mut Painter, r: RectF, icon: LineIcon, size: f32, a: ToolAction, hits: &mut Vec<HitRegion>) {
    let b = RectF { x: r.x + r.w - PAD - 22.0, y: r.y + PAD - 5.0, w: 26.0, h: 26.0 };
    let color = p.theme.text;
    p.line_icon(icon, b, size, color);
    hits.push(HitRegion { rect: b, action: Action::Tool(a), drag: false });
}

fn button(p: &mut Painter, r: RectF, icon: Option<LineIcon>, label: &str, a: ToolAction, hits: &mut Vec<HitRegion>) {
    kit::button(p, r, icon, label);
    hits.push(HitRegion { rect: r, action: Action::Tool(a), drag: false });
}

impl Panel for ToolsPanel {
    fn id(&self) -> PanelId {
        PanelId::Tools
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let key = ctx.cfg.screenshots.key;
        self.key = if key == Default::default() { String::new() } else { key.to_string() };
        self.usual = content_height(ctx.cfg.island.expanded_h);
        capture::look(ctx.tx.clone());
        if let Work::Ready(lot) = &mut self.work {
            lot.look_again();
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.trouble = None;
        self.over = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if let Some(lot) = self.over.take() {
            self.draw_over(p, area, &lot);
            self.over = Some(lot);
            return;
        }
        if self.is_open() {
            return self.draw_window(p, area, hits);
        }
        let w = ((area.w - GAP) * SHOTS_PART).floor();
        self.draw_shots(p, RectF { w, ..area }, hits);
        self.draw_convert(p, RectF { x: area.x + w + GAP, w: area.w - w - GAP, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Tool(a) = a else { return false };
        match a {
            ToolAction::Area => ctx.tx.send(AppEvent::Screenshot { whole: false }),
            ToolAction::Screen => ctx.tx.send(AppEvent::Screenshot { whole: true }),
            ToolAction::OpenShot(i) => {
                if let Some((file, ..)) = self.shots.get(*i) {
                    system::open(&file.to_string_lossy());
                }
            }
            ToolAction::Folder => {
                let dir = self.shots.first().and_then(|(file, ..)| file.parent().map(Path::to_path_buf)).unwrap_or_else(capture::folder);
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    log::debug(&format!("screenshots folder: {e}"));
                }
                system::open(&dir.to_string_lossy());
            }
            ToolAction::Choose => choose::choose(ctx.tx.clone()),
            ToolAction::Convert(what) => self.convert(*what, ctx.tx),
            ToolAction::Fetch => match std::mem::take(&mut self.work) {
                Work::Asking { lot, what, packs } => self.start(lot, what, packs, ctx.tx),
                other => self.work = other,
            },
            ToolAction::Cancel => {
                if let Work::Running { stop, .. } = &self.work {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            ToolAction::Show => {
                if let Some(f) = self.made() {
                    show_in_folder(f);
                }
            }
            ToolAction::OpenMade => {
                if let Some(f) = self.made() {
                    system::open(f);
                }
            }
            ToolAction::Keep => {
                if let Work::Done { out, .. } = &self.work {
                    ctx.tx.send(AppEvent::Shelf(shelf::News::Keep(out.made.clone())));
                }
                self.work = Work::Empty;
            }
            ToolAction::Again => match std::mem::take(&mut self.work) {
                Work::Asking { lot, .. } | Work::Done { lot, .. } => self.take(lot, ctx.tx),
                other => self.work = other,
            },
            ToolAction::Clear => {
                self.work = Work::Empty;
                self.trouble = None;
            }
            ToolAction::Small(on) => self.window = !*on,
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let news = match e {
            AppEvent::Tool(news) => news,
            AppEvent::Shelf(shelf::News::Over { convert: true, .. }) => return self.over.is_some(),
            AppEvent::Shelf(shelf::News::Left) => return self.over.take().is_some(),
            AppEvent::Shelf(shelf::News::Dropped { files, convert: true, .. }) => {
                self.dropped(files, ctx.tx);
                return true;
            }
            _ => return false,
        };
        match news {
            News::DragIn(files) => {
                let mut lot = Lot::of(files).unwrap_or_default();
                self.learn(&mut lot, ctx.tx);
                self.over = Some(lot);
                true
            }
            News::Files(files) => {
                self.over = None;
                self.take_files(files, ctx.tx);
                true
            }
            News::Known => {
                let mut any = false;
                if let Some(lot) = &mut self.over {
                    lot.look_again();
                    any = true;
                }
                if let Work::Ready(lot) = &mut self.work {
                    lot.look_again();
                    any = true;
                }
                any
            }
            News::Looked { of, bytes, size, pixels } => {
                let picture = (!pixels.is_empty()).then(|| upload_pbgra(ctx.dev, size.0, size.1, pixels).ok()).flatten();
                self.face = Some(Face { of: of.clone(), bytes: *bytes, picture, side: None });
                true
            }
            News::Shot(s) => {
                if s.is_ok() {
                    capture::look(ctx.tx.clone());
                }
                false
            }
            News::Shots(list) => {
                let load = |t: &capture::Thumb| upload_pbgra(ctx.dev, t.size.0, t.size.1, &t.px).ok().map(|b| (t.file.clone(), b, t.size));
                self.shots = list.iter().filter_map(load).collect();
                true
            }
            News::Progress { job, part, step } => self.on_progress(*job, *part, *step),
            News::Converted { job, outcome } => self.on_converted(*job, outcome),
            News::Film(film::News::Side { of, side }) => {
                let known = self.face.as_mut().filter(|f| f.of == *of);
                let Some(face) = known else { return false };
                face.side = *side;
                let ready = if let Work::Ready(lot) = &mut self.work { Some(lot) } else { None };
                for lot in ready.into_iter().chain(&mut self.over).filter(|l| l.files.first() == Some(of)) {
                    lot.side = *side;
                    lot.look_again();
                }
                true
            }
            News::Film(film::News::Open(film)) => {
                if matches!(&self.work, Work::Running { lot, .. } if lot.files.first() == Some(film)) {
                    self.work = Work::Empty;
                }
                true
            }
            News::Film(_) => false,
        }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.at = (x, y);
    }

    fn smooth_wheel(&self) -> bool {
        self.is_open()
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        self.is_open()
    }

    fn takes_over(&self) -> bool {
        self.over.is_some() || self.is_open()
    }

    fn takes_extra(&self) -> f32 {
        if matches!(self.work, Work::Ready(_)) { self.tall - self.usual } else { 0.0 }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::filee::packs::{self, tests::THERE};
    use super::*;
    use crate::tools::convert::To;
    use crate::tools::filee::formats;
    use crate::tools::filee::run::{Answer, How};
    use crate::ui::painter::shot;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn quiet() -> EventSender {
        EventSender::new(Default::default()).0
    }

    fn running() -> ToolsPanel {
        let lot = Lot::of(&s(&["D:\\a.wav"])).unwrap();
        let work = Work::Running { job: 4, lot, what: What::Own(To::Mp3), step: Step::Converting, part: 0.0, stop: Arc::default() };
        ToolsPanel { work, window: true, ..ToolsPanel::new() }
    }

    #[test]
    fn files_are_taken_in_only_when_they_can_be_converted() {
        let (mut t, tx) = (ToolsPanel::new(), quiet());
        t.take_files(&s(&["D:\\a.bilinmez"]), &tx);
        assert!(matches!(t.work, Work::Empty) && t.trouble.is_some() && !t.takes_over());
        t.take_files(&s(&["D:\\a.png", "D:\\b.png"]), &tx);
        assert!(matches!(&t.work, Work::Ready(lot) if lot.files.len() == 2) && t.trouble.is_none());
        assert!(t.takes_over(), "the converter has all of the tab");
        let mut t = running();
        t.take_files(&s(&["D:\\b.png"]), &tx);
        assert!(matches!(t.work, Work::Running { .. }));
    }

    #[test]
    fn a_small_job_can_be_made_large_again() {
        let mut t = ToolsPanel { window: false, ..running() };
        let mut hits = Vec::new();
        shot::take("tools-small", 217, 150, |p| t.draw_convert(p, RectF { x: 0.0, y: 0.0, w: 217.0, h: 150.0 }, &mut hits));
        let at = |x, y| match crate::ui::hit::hit_test(&hits, x, y).map(|h| &h.action) {
            Some(Action::Tool(a)) => a.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!((at(100.0, 60.0), at(200.0, 14.0), at(120.0, 125.0)), (ToolAction::Small(false), ToolAction::Small(false), ToolAction::Small(false)));
        assert_eq!(at(30.0, 125.0), ToolAction::Cancel);
        assert!(!t.is_open());
        t.window = true;
        assert!(t.is_open());
    }

    #[test]
    fn a_finished_job_shows_its_file_and_an_old_one_changes_nothing() {
        let mut t = running();
        assert!(!t.on_progress(3, 0.9, Step::Converting) && t.on_progress(4, 0.5, Step::Unpacking));
        assert!(matches!(t.work, Work::Running { step: Step::Unpacking, .. }));
        assert!(!t.on_converted(3, &Outcome { made: s(&["D:\\x.mp3"]), ..Default::default() }));
        assert!(t.on_converted(4, &Outcome { made: s(&["D:\\a.mp3"]), ..Default::default() }));
        assert!(matches!(&t.work, Work::Done { out, .. } if made_text(&out.made) == "Saved as a.mp3"));
        assert_eq!((t.made(), t.popups.len()), (Some("D:\\a.mp3"), 1));
    }

    #[test]
    fn after_a_failure_the_files_are_still_there() {
        let mut t = running();
        t.on_converted(4, &Outcome { failed: s(&["D:\\a.wav"]), why: "no support".into(), ..Default::default() });
        assert!(matches!(t.work, Work::Ready(_)) && t.trouble.as_deref() == Some("no support"));
        let mut t = running();
        t.on_converted(4, &Outcome { stopped: true, ..Default::default() });
        assert!(matches!(t.work, Work::Ready(_)) && t.trouble.is_none() && t.popups.is_empty());
    }

    #[test]
    fn what_is_missing_is_asked_for_before_it_is_fetched() {
        let (mut t, tx) = (ToolsPanel::new(), quiet());
        filee::run::teach("azw4", filee::run::Answer { now: s(&["pdf"]), later: vec![("mobi".into(), s(&["calibre"]))] });
        t.take_files(&s(&["D:\\a.azw4"]), &tx);
        let mobi = What::Filee(How::To(formats::by_id("mobi").unwrap()));
        t.convert(mobi, &tx);
        assert!(matches!(&t.work, Work::Asking { packs, what, .. } if packs.iter().map(|p| p.id).eq(["filee", "calibre"]) && *what == mobi));
        let mut t = running();
        t.on_converted(4, &Outcome { failed: s(&["D:\\a.wav"]), missing: vec![packs::by_id("libreoffice").unwrap()], ..Default::default() });
        assert!(matches!(&t.work, Work::Asking { packs, .. } if packs.len() == 1));
        let missing = vec![packs::by_id("ffmpeg").unwrap()];
        let mut t = running();
        t.on_converted(4, &Outcome { failed: s(&["D:\\a.wav"]), missing: missing.clone(), stopped: true, ..Default::default() });
        assert!(matches!(t.work, Work::Ready(_)) && t.popups.is_empty());
        let mut t = running();
        t.on_converted(4, &Outcome { made: s(&["D:\\a.mp3"]), failed: s(&["D:\\b.wav"]), missing, ..Default::default() });
        assert!(matches!(&t.work, Work::Asking { lot, packs, .. } if packs.len() == 1 && lot.files == ["D:\\b.wav"]));
        assert_eq!(t.popups.len(), 1);
    }

    #[test]
    fn several_files_are_counted() {
        assert_eq!(called(&s(&["D:\\a.png"])), "a.png");
        assert_eq!(called(&s(&["a.mp4", "b.mp4"])), "2 videos");
        assert_eq!(called(&s(&["a.mp4", "b.zip"])), "2 files");
        assert_eq!(made_text(&s(&["a", "b", "c"])), "3 files saved");
        let o = |failed: &[&str], stopped| rest_text(&Outcome { made: s(&["a"]), failed: s(failed), stopped, ..Default::default() });
        assert_eq!(o(&["D:\\x.png", "D:\\y.png"], false), "Not converted: x.png and 1 more");
        assert!(o(&[], true).starts_with("Stopped"));
    }

    const AREA: RectF = RectF { x: 0.0, y: 0.0, w: 588.0, h: 330.0 };

    fn dragged(t: &mut ToolsPanel, at: (f32, f32)) -> Zone {
        t.at = at;
        shot::take("tools-over", 588, 330, |p| t.draw(p, AREA, &mut Vec::new()));
        t.zone()
    }

    #[test]
    fn files_are_dropped_on_what_they_should_become() {
        let mut t = ToolsPanel { over: Lot::of(&s(&["D:\\a.png"])), ..ToolsPanel::new() };
        assert!(t.takes_over());
        dragged(&mut t, (0.0, 0.0));
        let (first, what) = t.zones.iter().find_map(|(r, z)| matches!(z, Zone::Into(_)).then_some((*r, *z))).unwrap();
        assert_eq!(what, Zone::Into(What::Own(To::Jpg)));
        assert_eq!(dragged(&mut t, (first.x + 5.0, first.y + 5.0)), what);
        assert_eq!(dragged(&mut t, (580.0, 100.0)), Zone::Keep);
        assert_eq!(dragged(&mut t, (40.0, 10.0)), Zone::All, "beside the places: here, to choose");
        for (i, (a, _)) in t.zones.iter().enumerate() {
            assert!(a.x >= 0.0 && a.x + a.w <= AREA.w + 0.01 && a.y + a.h <= AREA.h + 0.01, "{a:?}");
            assert!(t.zones[i + 1..].iter().all(|(b, _)| b.x >= a.x + a.w || b.x + b.w <= a.x || b.y >= a.y + a.h || b.y + b.h <= a.y));
        }
        t.at = (40.0, 10.0);
        t.dropped(&s(&["D:\\a.png"]), &quiet());
        assert!(matches!(t.work, Work::Ready(_)) && t.over.is_none());
    }

    #[test]
    fn all_formats_can_be_reached_and_only_what_is_seen_is_pressed() {
        let mut t = ToolsPanel { work: Work::Ready(many()), window: true, usual: 200.0, ..ToolsPanel::new() };
        let low = RectF { h: 220.0, ..AREA };
        let drawn = |t: &mut ToolsPanel| {
            let mut hits = Vec::new();
            shot::take("tools-window", 588, 220, |p| t.draw(p, low, &mut hits));
            hits
        };
        let hits = drawn(&mut t);
        assert!(hits.iter().all(|h| h.rect.y >= 0.0 && h.rect.y + h.rect.h <= low.h));
        assert!(t.takes_extra() > 100.0, "it asks for more room: {}", t.takes_extra());
        let last = t_offers(&t).last().unwrap().what;
        let has = |hits: &[HitRegion], w: What| hits.iter().any(|h| h.action == Action::Tool(ToolAction::Convert(w)));
        assert!(!has(&hits, last));
        assert!(t.smooth_wheel() && t.on_wheel(-120));
        drawn(&mut t);
        assert_eq!(t.scroll, WHEEL_STEP);
        t.set_scroll(10_000.0);
        assert!(has(&drawn(&mut t), last) || t.scroll > 0.0 && { let h = drawn(&mut t); has(&h, last) });
    }

    fn t_offers(t: &ToolsPanel) -> Vec<crate::tools::offers::Offer> {
        match &t.work {
            Work::Ready(lot) => {
                let mut all: Vec<_> = lot.offers.iter().filter(|o| o.wanted).cloned().collect();
                for f in formats::Family::ALL {
                    all.extend(lot.offers.iter().filter(|o| !o.wanted && o.family == f).cloned());
                }
                all
            }
            _ => Vec::new(),
        }
    }

    fn many() -> Lot {
        let now = "jpg webp tiff bmp gif ico avif jxl jp2 psd psb tga ppm icns apng qoi dds pcx cur xpm sgi miff xcf pdn vtf svg svgz emf wmf pdf docx hwpx txt html epub cbz zip";
        let answer = Answer {
            now: now.split(' ').map(String::from).collect(),
            later: vec![("heic".into(), s(&["ffmpeg"])), ("mp4".into(), s(&["ffmpeg"])), ("eps".into(), s(&["ghostscript"]))],
        };
        crate::tools::filee::run::teach("png", answer);
        THERE.set(&["filee"]);
        Lot::of(&s(&[crate::i18n::samples::made_up("D:\\Holiday\\Beach.png")])).unwrap()
    }

    pub(crate) fn filled(p: &mut Painter) -> ToolsPanel {
        let mut t = ToolsPanel { key: "Ctrl+Print Screen".into(), ..ToolsPanel::new() };
        t.shots = (1..3).map(|i| (PathBuf::from(format!("{i}.png")), shot::landscape(p, 320, 180, i), (1920, 1080))).collect();
        t
    }

    fn face(p: &mut Painter) -> Option<Face> {
        Some(Face { of: crate::i18n::samples::made_up("D:\\Holiday\\Beach.png").into(), bytes: 2_516_582, picture: Some(shot::landscape(p, 112, 76, 1)), side: None })
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_tools() {
        shot::tab(PanelId::Tools, |p, area, hits| filled(p).draw(p, area, hits));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_convert() {
        shot::speak();
        let extra = 143.0;
        let png = formats::by_id("webp").unwrap();
        shot::tab_tall("convert-over", PanelId::Tools, extra, |p, area, hits| {
            let mut t = ToolsPanel { over: Some(many()), face: face(p), ..ToolsPanel::new() };
            t.draw_over(p, area, &many());
            t.at = t.zones.iter().find(|(_, z)| *z == Zone::Into(What::Filee(How::To(png)))).map(|(r, _)| (r.x + 9.0, r.y + 9.0)).unwrap();
            let ground = p.theme.tint;
            p.round_rect(area, 0.0, ground);
            t.draw(p, area, hits);
        });
        let film = Lot::of(&s(&["D:\\Videolar\\Yaz tatili.mkv"])).unwrap();
        let webm = What::Filee(How::To(formats::by_id("webm").unwrap()));
        let ffmpeg = vec![packs::by_id("ffmpeg").unwrap()];
        let made = Outcome { made: s(&[crate::i18n::samples::made_up("D:\\Holiday\\Beach.webp")]), ..Default::default() };
        type Make = Box<dyn Fn() -> Work>;
        let works: Vec<(&str, Make)> = vec![
            ("ready", Box::new(|| Work::Ready(many()))),
            ("asking", Box::new(move || Work::Asking { lot: film.clone(), what: webm, packs: ffmpeg.clone() })),
            ("getting", Box::new(move || Work::Running { job: 1, lot: many(), what: What::Filee(How::To(png)), step: Step::Getting("Filee", 180), part: 0.42, stop: Arc::default() })),
            ("running", Box::new(move || Work::Running { job: 1, lot: many(), what: What::Filee(How::To(png)), step: Step::Converting, part: 0.7, stop: Arc::default() })),
            ("done", Box::new(move || Work::Done { lot: many(), out: made.clone() })),
        ];
        for (name, work) in works {
            let extra = if name == "ready" { 220.0 } else { extra };
            shot::tab_tall(&format!("convert-{name}"), PanelId::Tools, extra, |p, area, hits| {
                let mut t = ToolsPanel { work: work(), window: true, face: face(p), ..ToolsPanel::new() };
                t.draw(p, area, hits);
            });
        }
        for (name, over) in [("convert-film", false), ("convert-film-over", true)] {
            shot::tab_tall(name, PanelId::Tools, 220.0, |p, area, hits| {
                let lot = Lot { side: Some(2160), ..Lot::of(&s(&[crate::i18n::samples::made_up("D:\\Holiday\\Beach.mp4")])).unwrap() };
                let mut t = ToolsPanel { window: true, face: face(p), ..ToolsPanel::new() };
                if over { t.over = Some(lot) } else { t.work = Work::Ready(lot) }
                t.draw(p, area, hits);
            });
        }
        shot::tab_tall("convert-small", PanelId::Tools, 0.0, |p, area, hits| {
            let lot = many();
            let work = Work::Running { job: 1, lot, what: What::Filee(How::To(png)), step: Step::Converting, part: 0.7, stop: Arc::default() };
            ToolsPanel { work, ..filled(p) }.draw(p, area, hits);
        });
    }
}
