use super::filee::Step;
use super::filee::formats::{Family, Pack};
use super::names;
use super::offers::{Lot, Offer, What};
use super::panel::{ToolAction, ToolsPanel, Work, called, file_name, fitted, made_text, rest_text};
use crate::i18n::{percent, tr, trf};
use crate::layout::RectF;
use crate::preview::content::size_text;
use crate::shelf::panel::ShelfAction;
use crate::ui::hit::{Action, HitRegion, clip_hits};
use crate::ui::kit::{self, BUTTON_H, CAPTION_H, GAP, fade};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 44.0;
const TILE_H: f32 = 44.0;
const TILE_LEAST: f32 = 96.0;
const TASK_LEAST: f32 = 132.0;
const TILE_MOST: f32 = 60.0;
const KEEP_PART: f32 = 0.27;
const KEEP_LEAST: f32 = 128.0;
const FOOT_H: f32 = 18.0;
const CHIP_GAP: f32 = 6.0;
const WHEEL_STEP: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Keep,
    Into(What),
    All,
}

fn grid(w: f32, least: f32) -> (usize, f32) {
    let n = (((w + GAP) / (least + GAP)) as usize).max(1);
    (n, (w + GAP) / n as f32 - GAP)
}

fn cell(i: usize, across: usize, w: f32, h: f32, at: RectF) -> RectF {
    let (col, row) = ((i % across) as f32, (i / across) as f32);
    RectF { x: at.x + col * (w + GAP), y: at.y + row * (h + GAP), w, h }
}

fn sign_of(family: Family) -> LineIcon {
    match family {
        Family::Pictures => LineIcon::Picture,
        Family::Video => LineIcon::Film,
        Family::Sound => LineIcon::Music,
        Family::Archives => LineIcon::Shelf,
        _ => LineIcon::Notes,
    }
}

fn kinds(lot: &Lot) -> String {
    const MOST: usize = 4;
    let names: Vec<String> = lot.formats.iter().take(MOST).map(|f| f.id.to_uppercase()).collect();
    let more = if lot.formats.len() > MOST { ", …" } else { "" };
    format!("{}{more}", names.join(", "))
}

fn tile(p: &mut Painter, r: RectF, label: &str, ending: Option<&str>, fetched: bool, lit: bool) {
    let theme = p.theme.clone();
    p.round_rect(r, kit::ROW_R, if lit { fade(theme.accent, 0x4A) } else { fade(theme.text, kit::CARD_FILL) });
    if lit {
        p.round_rect_stroke(r, kit::ROW_R, 1.5, theme.accent);
    }
    let st = TextStyle { size: 13.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let words = RectF { x: r.x + 6.0, w: r.w - 12.0, ..r };
    let st = kit::fitting(p, label, st, words.w, 10.0);
    match ending {
        Some(e) => {
            let mid = r.y + r.h / 2.0;
            p.text(label, RectF { y: mid - 16.0, h: 18.0, ..words }, &st);
            p.text(&format!(".{e}"), RectF { y: mid + 2.0, h: 13.0, ..words }, &TextStyle { size: 10.5, weight: 400, color: theme.subtext, ..st });
        }
        None => p.text(label, words, &st),
    }
    if fetched {
        p.line_icon(LineIcon::Download, RectF { x: r.x + r.w - 17.0, y: r.y + 4.0, w: 13.0, h: 13.0 }, 12.0, theme.subtext);
    }
}

fn task_tile(p: &mut Painter, r: RectF, o: &Offer, lit: bool) {
    const PIC: f32 = 18.0;
    let Some(t) = o.task else { return tile(p, r, &o.label, o.ending, !o.packs.is_empty(), lit) };
    let theme = p.theme.clone();
    p.round_rect(r, kit::ROW_R, if lit { fade(theme.accent, 0x4A) } else { fade(theme.text, kit::CARD_FILL) });
    if lit {
        p.round_rect_stroke(r, kit::ROW_R, 1.5, theme.accent);
    }
    p.line_icon(names::icon(t), RectF { x: r.x + 9.0, w: PIC, ..r }, PIC, theme.accent);
    let x = r.x + 9.0 + PIC + 8.0;
    let words = RectF { x, w: r.x + r.w - 7.0 - x, ..r };
    let mid = r.y + r.h / 2.0;
    let st = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
    let note = names::note(t);
    let arrow = if note.is_some() && !o.packs.is_empty() { 9.0 } else { 0.0 };
    let small = kit::fitting(p, &o.label, st, words.w - arrow, 10.5);
    if let Some(note) = note {
        p.text(&o.label, RectF { y: mid - 16.0, h: 18.0, w: words.w - arrow, ..words }, &small);
        p.text(&note, RectF { y: mid + 2.0, h: 13.0, ..words }, &TextStyle { size: 10.5, weight: 400, color: theme.subtext, ..st });
    } else if p.text_width(&o.label, &small) <= words.w {
        p.text(&o.label, words, &small);
    } else {
        let two = TextStyle { size: 11.0, ellipsis: false, ..st };
        p.text(&o.label, RectF { y: mid - 15.0, h: 30.0, ..words }, &two);
    }
    if !o.packs.is_empty() {
        p.line_icon(LineIcon::Download, RectF { x: r.x + r.w - 16.0, y: r.y + 3.0, w: 13.0, h: 13.0 }, 11.0, theme.subtext);
    }
}

impl ToolsPanel {
    fn draw_files(&self, p: &mut Painter, r: RectF, lot: &Lot) {
        let theme = p.theme.clone();
        let first = lot.files.first().map(String::as_str).unwrap_or_default();
        let face = self.face.as_ref().filter(|f| f.of == first);
        let place = RectF { w: r.h, h: r.h, ..r };
        match face.and_then(|f| f.picture.as_ref()) {
            Some(b) => {
                let px = unsafe { b.GetPixelSize() };
                p.image(b, fitted((px.width, px.height), place), 5.0);
            }
            None => {
                p.round_rect(place, kit::ROW_R, fade(theme.text, kit::CARD_FILL));
                let family = lot.formats.first().map_or(Family::Others, |f| f.group.family());
                p.line_icon(sign_of(family), place, 24.0, theme.subtext);
            }
        }
        let x = place.x + place.w + 11.0;
        let line = |y: f32, h: f32| RectF { x, y: r.y + y, w: r.x + r.w - x, h };
        p.text(&called(&lot.files), line(4.0, 20.0), &TextStyle { size: 14.5, weight: 700, color: theme.text, ..TextStyle::default() });
        let mut facts = vec![kinds(lot)];
        facts.extend(face.filter(|f| f.bytes > 0).map(|f| size_text(f.bytes)));
        p.text(&facts.join("  \u{00B7}  "), line(24.0, 16.0), &TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() });
    }

    pub(super) fn zone(&self) -> Zone {
        let (x, y) = self.at;
        self.zones.iter().find(|(r, _)| r.contains(x, y)).map_or(Zone::All, |(_, z)| *z)
    }

    pub(super) fn draw_over(&mut self, p: &mut Painter, area: RectF, lot: &Lot) {
        let theme = p.theme.clone();
        let keep_w = (area.w * KEEP_PART).max(KEEP_LEAST).round();
        let left = RectF { w: area.w - keep_w - GAP - 4.0, ..area };
        let keep = RectF { x: area.x + area.w - keep_w, w: keep_w, ..area };
        self.zones = vec![(keep, Zone::Keep)];
        self.draw_files(p, RectF { h: HEAD_H, ..left }, lot);
        let mut y = left.y + HEAD_H + 12.0;
        if lot.offers.is_empty() {
            let st = TextStyle { size: 12.5, color: theme.subtext, ..TextStyle::default() };
            p.text(tr("That kind of file can't be converted"), RectF { y, h: 18.0, ..left }, &st);
        } else {
            kit::caption(p, RectF { y, h: CAPTION_H, ..left }, tr("Drop it on what it should become"));
            y += CAPTION_H + 8.0;
            let room = RectF { y, h: left.y + left.h - y, ..left };
            let (across, w) = grid(room.w, TILE_LEAST);
            let rows = (((room.h + GAP) / (TILE_H + GAP)) as usize).max(1);
            let (beside, task_w) = grid(room.w, TASK_LEAST);
            let for_tasks = match rows {
                0..=1 => 0,
                2..=3 => 1,
                _ => 2,
            };
            let tasks: Vec<&Offer> = lot.offers.iter().filter(|o| o.wanted && o.task.is_some()).take(beside * for_tasks).collect();
            let task_rows = tasks.len().div_ceil(beside);
            let shown: Vec<&Offer> = lot.offers.iter().filter(|o| o.wanted && o.task.is_none()).take(across * (rows - task_rows) - 1).collect();
            let format_rows = (shown.len() + 1).div_ceil(across).max(1);
            let h = ((room.h + GAP) / (format_rows + task_rows) as f32 - GAP).clamp(TILE_H, TILE_MOST);
            let below = RectF { y: room.y + format_rows as f32 * (h + GAP), ..room };
            self.zones.extend(shown.iter().enumerate().map(|(i, o)| (cell(i, across, w, h, room), Zone::Into(o.what))));
            self.zones.push((cell(shown.len(), across, w, h, room), Zone::All));
            self.zones.extend(tasks.iter().enumerate().map(|(i, o)| (cell(i, beside, task_w, h, below), Zone::Into(o.what))));
            let at = self.zone();
            for (i, o) in shown.iter().enumerate() {
                tile(p, cell(i, across, w, h, room), &o.label, o.ending, !o.packs.is_empty(), at == Zone::Into(o.what));
            }
            let all = cell(shown.len(), across, w, h, room);
            tile(p, all, &trf("All {}", &[&lot.offers.len()]), None, false, at == Zone::All);
            for (i, o) in tasks.iter().enumerate() {
                task_tile(p, cell(i, beside, task_w, h, below), o, at == Zone::Into(o.what));
            }
        }
        let on = self.zone() == Zone::Keep || lot.offers.is_empty();
        p.round_rect(keep, kit::CARD_R, if on { fade(theme.accent, 0x2E) } else { fade(theme.text, kit::CARD_FILL) });
        p.dashed_rect(keep, kit::CARD_R, 1.5, if on { theme.accent } else { fade(theme.text, 0x48) });
        let mid = keep.y + keep.h / 2.0;
        let inner = RectF { x: keep.x + 8.0, w: keep.w - 16.0, ..keep };
        p.line_icon(LineIcon::Shelf, RectF { y: mid - 48.0, h: 33.0, ..inner }, 30.0, if on { theme.accent } else { theme.subtext });
        let st = TextStyle { size: 13.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        let title = tr("Keep on the shelf");
        let fit = kit::fitting(p, title, st, inner.w, 10.5);
        p.text(title, RectF { y: mid - 7.0, h: 20.0, ..inner }, &fit);
        let soft = TextStyle { size: 11.5, weight: 400, color: theme.subtext, ellipsis: false, ..st };
        let words = tr("To drag out again anywhere");
        let lines = (p.text_width(words, &soft) / inner.w * 1.1).ceil().clamp(1.0, 4.0);
        p.text(words, RectF { y: mid + 16.0, h: lines * 15.0, ..inner }, &soft);
    }

    pub(super) fn draw_window(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let work = std::mem::take(&mut self.work);
        let lot = match &work {
            Work::Empty => return,
            Work::Ready(lot) | Work::Asking { lot, .. } | Work::Running { lot, .. } | Work::Done { lot, .. } => lot,
        };
        let running = matches!(work, Work::Running { .. });
        let (icon, act) = if running { (LineIcon::Down, ToolAction::Small(true)) } else { (LineIcon::Close, ToolAction::Clear) };
        let close = RectF { x: area.x + area.w - 28.0, y: area.y, w: 28.0, h: 28.0 };
        let mut right = close.x - 6.0;
        if matches!(work, Work::Ready(_)) {
            let label = tr("Other files");
            let w = kit::button_w(p, true, label);
            let b = RectF { x: right - w, w, ..close };
            button(p, b, Some(LineIcon::Folder), label, ToolAction::Choose, hits);
            right = b.x - 8.0;
        }
        self.draw_files(p, RectF { w: right - area.x, h: HEAD_H, ..area }, lot);
        let c = p.theme.text;
        kit::icon_button(p, close, icon, 17.0, c);
        hits.push(HitRegion { rect: close, action: Action::Tool(act), drag: false });
        let body = RectF { y: area.y + HEAD_H + 12.0, h: area.h - HEAD_H - 12.0, ..area };
        match &work {
            Work::Empty => {}
            Work::Ready(lot) => self.draw_offers(p, body, lot, hits),
            Work::Asking { lot, what, packs } => draw_asking(p, body, lot.offer(*what), packs, hits),
            Work::Running { lot, what, step, part, .. } => draw_running(p, body, lot, *what, *step, *part, hits),
            Work::Done { out, .. } => draw_done(p, body, out, hits),
        }
        self.work = work;
    }

    fn draw_offers(&mut self, p: &mut Painter, r: RectF, lot: &Lot, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let foot = RectF { y: r.y + r.h - FOOT_H, h: FOOT_H, ..r };
        let soft = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        let fetched = lot.offers.iter().any(|o| !o.packs.is_empty());
        let hint = match &self.trouble {
            Some(t) => t.clone(),
            None if !super::filee::engine::ready() && lot.offers.iter().any(|o| matches!(o.what, What::Filee(_))) => {
                trf("The first time, the converter is downloaded once: {} MB", &[&super::filee::engine::MB])
            }
            None => tr("The new file is saved beside the old one, which stays as it is").into(),
        };
        let st = TextStyle { color: if self.trouble.is_some() { theme.text } else { theme.subtext }, ..soft };
        let mut left = foot;
        if fetched && self.trouble.is_none() {
            let words = tr("needs one more download");
            let w = p.text_width(words, &soft).ceil() + 1.0;
            let x = foot.x + foot.w - w;
            p.text(words, RectF { x, w, ..foot }, &soft);
            p.line_icon(LineIcon::Download, RectF { x: x - 18.0, w: 14.0, ..foot }, 12.0, theme.subtext);
            left.w = x - 26.0 - foot.x;
        }
        p.text(&hint, left, &st);

        let view = RectF { h: foot.y - 8.0 - r.y, ..r };
        let first_hit = hits.len();
        p.push_clip(view);
        let mut y = view.y - self.scroll;
        let (across, w) = grid(view.w, TILE_LEAST);
        let (beside, task_w) = grid(view.w, TASK_LEAST);
        let (tasks, formats): (Vec<&Offer>, Vec<&Offer>) = lot.offers.iter().partition(|o| o.task.is_some());
        let heading = |p: &mut Painter, y: &mut f32, words: &str| {
            kit::caption(p, RectF { y: *y, h: CAPTION_H, ..view }, words);
            *y += CAPTION_H + 7.0;
        };
        let usual = |all: &[&'_ Offer]| all.iter().filter(|o| o.wanted).count();
        for (all, least, w, words) in [(&formats, across, w, tr("Turn into")), (&tasks, beside, task_w, tr("Or do this"))] {
            let n = usual(all);
            if n == 0 {
                continue;
            }
            if !tasks.is_empty() {
                heading(p, &mut y, words);
            }
            for (i, o) in all.iter().filter(|o| o.wanted).enumerate() {
                let c = cell(i, least, w, TILE_H, RectF { y, ..view });
                task_tile(p, c, o, false);
                p.light_as(c, kit::ROW_R);
                hits.push(HitRegion { rect: c, action: Action::Tool(ToolAction::Convert(o.what)), drag: false });
            }
            y += n.div_ceil(least) as f32 * (TILE_H + GAP) + 6.0;
        }
        let headings = std::iter::once((None, &tasks)).chain(Family::ALL.into_iter().map(|f| (Some(f), &formats)));
        for (family, all) in headings {
            let these: Vec<(&Offer, String)> = all.iter().filter(|o| !o.wanted && family.is_none_or(|f| o.family == f)).map(|o| (*o, o.whole())).collect();
            if these.is_empty() {
                continue;
            }
            match family {
                Some(f) => heading(p, &mut y, f.name()),
                None if usual(all) == 0 => heading(p, &mut y, tr("Or do this")),
                None => {}
            }
            let widths: Vec<f32> = these.iter().map(|(o, label)| kit::chip_w(p, !o.packs.is_empty(), label)).collect();
            let places = kit::flow(&widths, view.w, CHIP_GAP);
            for (((o, label), w), (x, row)) in these.iter().zip(&widths).zip(&places) {
                let c = RectF { x: view.x + x, y: y + *row as f32 * (kit::CHIP_H + CHIP_GAP), w: *w, h: kit::CHIP_H };
                kit::chip(p, c, (!o.packs.is_empty()).then_some(LineIcon::Download), label, false);
                p.light_as(c, c.h / 2.0);
                hits.push(HitRegion { rect: c, action: Action::Tool(ToolAction::Convert(o.what)), drag: false });
            }
            y += places.last().map_or(0, |(_, row)| row + 1) as f32 * (kit::CHIP_H + CHIP_GAP) + 8.0;
        }
        p.pop_clip();
        clip_hits(hits, first_hit, view);
        let all = y + self.scroll - view.y - 8.0;
        self.scroll = self.scroll.min(all - view.h).max(0.0);
        crate::ui::scroll::report(view, self.scroll, all, false, WHEEL_STEP);
        self.tall = all + (r.h - view.h) + HEAD_H + 12.0;
    }
}

fn button(p: &mut Painter, r: RectF, icon: Option<LineIcon>, label: &str, a: ToolAction, hits: &mut Vec<HitRegion>) {
    kit::button(p, r, icon, label);
    hits.push(HitRegion { rect: r, action: Action::Tool(a), drag: false });
}

fn buttons(p: &mut Painter, r: RectF, all: &[(Option<LineIcon>, &str, Action)], hits: &mut Vec<HitRegion>) {
    let widths: Vec<f32> = all.iter().map(|(icon, label, _)| kit::button_w(p, icon.is_some(), label)).collect();
    let whole = widths.iter().sum::<f32>() + GAP * all.len().saturating_sub(1) as f32;
    let mut x = r.x + ((r.w - whole) / 2.0).max(0.0);
    for ((icon, label, action), w) in all.iter().zip(widths) {
        let b = RectF { x, w, h: BUTTON_H, ..r };
        kit::button(p, b, *icon, label);
        hits.push(HitRegion { rect: b, action: action.clone(), drag: false });
        x += w + GAP;
    }
}

fn middle(p: &mut Painter, r: RectF, icon: Option<LineIcon>, title: &str, detail: &str, under: f32) -> f32 {
    let theme = p.theme.clone();
    let st = TextStyle { size: 15.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let soft = TextStyle { size: 12.5, weight: 400, color: theme.subtext, ellipsis: false, ..st };
    let words = RectF { x: r.x + 24.0, w: r.w - 48.0, ..r };
    let lines = (p.text_width(detail, &soft) / words.w * 1.08).ceil().clamp(1.0, 3.0);
    let sign = if icon.is_some() { 40.0 } else { 0.0 };
    let mut y = r.y + ((r.h - (sign + 24.0 + lines * 17.0 + under)) / 2.0).max(0.0);
    if let Some(i) = icon {
        p.line_icon(i, RectF { y, h: 32.0, ..r }, 30.0, theme.accent);
        y += sign;
    }
    p.text(title, RectF { y, h: 20.0, ..words }, &st);
    p.text(detail, RectF { y: y + 24.0, h: lines * 17.0, ..words }, &soft);
    y + 24.0 + lines * 17.0
}

fn draw_asking(p: &mut Painter, r: RectF, offer: Option<&Offer>, packs: &[&'static Pack], hits: &mut Vec<HitRegion>) {
    let names: Vec<&str> = packs.iter().map(|k| k.name).collect();
    let mb: u32 = packs.iter().map(|k| k.mb).sum();
    let what = offer.map(|o| o.label.clone()).unwrap_or_default();
    let task = offer.is_some_and(|o| o.task.is_some());
    let title = trf("{} needs {}", &[&what, &names.join(" + ")]);
    let y = middle(p, r, Some(LineIcon::Download), &title, &trf("It is downloaded once ({} MB); after that it is there.", &[&mb]), 14.0 + BUTTON_H);
    let all = [
        (Some(LineIcon::Download), if task { tr("Download and go on") } else { tr("Download and convert") }, Action::Tool(ToolAction::Fetch)),
        (None, if task { tr("Do something else") } else { tr("Something else") }, Action::Tool(ToolAction::Again)),
    ];
    buttons(p, RectF { y: y + 14.0, ..r }, &all, hits);
}

pub(super) fn step_text(step: Step, offer: Option<&Offer>) -> String {
    match step {
        Step::Converting if offer.is_some_and(Offer::unpacks) => tr("Unpacking the archive").into(),
        Step::Converting if offer.is_some_and(|o| o.task.is_some()) => offer.map(|o| o.label.clone()).unwrap_or_default(),
        Step::Converting => trf("Converting: {}", &[&offer.map(Offer::whole).unwrap_or_default()]),
        Step::Getting("Filee", mb) => trf("Getting the converter, only this once ({} MB)", &[&mb]),
        Step::Getting(name, mb) => trf("Getting {}, only this once ({} MB)", &[&name, &mb]),
        Step::Unpacking => tr("Unpacking the converter").into(),
    }
}

fn draw_running(p: &mut Painter, r: RectF, lot: &Lot, what: What, step: Step, part: f32, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let title = step_text(step, lot.offer(what));
    let detail = if step == Step::Unpacking { "…".to_string() } else { percent((part * 100.0) as u32) };
    let y = middle(p, r, None, &title, &detail, 10.0 + 6.0 + 18.0 + BUTTON_H);
    let bar = RectF { x: r.x + r.w * 0.16, y: y + 10.0, w: r.w * 0.68, h: 6.0 };
    p.progress(bar, if step == Step::Unpacking { 1.0 } else { part }, theme.accent);
    buttons(p, RectF { y: bar.y + 24.0, ..r }, &[(None, tr("Cancel"), Action::Tool(ToolAction::Cancel))], hits);
}

fn draw_done(p: &mut Painter, r: RectF, out: &super::convert::Outcome, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let made = out.made.first().cloned().unwrap_or_default();
    let card_h = 56.0;
    let title = made_text(&out.made);
    let y = middle(p, r, Some(LineIcon::Check), &title, &rest_text(out), 14.0 + card_h + 12.0 + BUTTON_H);
    let card = RectF { x: r.x + r.w * 0.16, y: y + 14.0, w: r.w * 0.68, h: card_h };
    kit::card(p, card);
    let pic = RectF { x: card.x + 10.0, y: card.y + 10.0, w: 36.0, h: 36.0 };
    match crate::ui::app_icons::get(&made) {
        Some(b) => p.scaled_image(&b, pic),
        None => p.line_icon(LineIcon::Notes, pic, 22.0, theme.subtext),
    }
    let x = pic.x + pic.w + 10.0;
    let words = RectF { x, w: card.x + card.w - 10.0 - x, ..card };
    p.text(&file_name(&made), RectF { y: card.y + 10.0, h: 18.0, ..words }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
    p.text(tr("Hold it and drag it where you want it"), RectF { y: card.y + 29.0, h: 16.0, ..words }, &TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() });
    hits.push(HitRegion { rect: card, action: Action::Shelf(ShelfAction::Show(made)), drag: false });
    let all = [
        (Some(LineIcon::Open), tr("Open"), Action::Tool(ToolAction::OpenMade)),
        (Some(LineIcon::Folder), tr("Show it"), Action::Tool(ToolAction::Show)),
        (Some(LineIcon::Shelf), tr("Keep on the shelf"), Action::Tool(ToolAction::Keep)),
        (Some(LineIcon::Convert), tr("Another format"), Action::Tool(ToolAction::Again)),
    ];
    let mut n = all.len();
    while n > 2 && all[..n].iter().map(|(_, label, _)| kit::button_w(p, true, label) + GAP).sum::<f32>() - GAP > r.w {
        n -= 1;
    }
    buttons(p, RectF { y: card.y + card_h + 12.0, ..r }, &all[..n], hits);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_share_the_width() {
        let (n, w) = grid(588.0, TILE_LEAST);
        assert_eq!(n, 5);
        assert!((w * 5.0 + GAP * 4.0 - 588.0).abs() < 0.01 && w >= TILE_LEAST);
        assert_eq!(grid(50.0, TILE_LEAST).0, 1);
        let at = RectF { x: 10.0, y: 20.0, w: 588.0, h: 200.0 };
        let c = cell(6, n, w, TILE_H, at);
        assert_eq!((c.x, c.y), (10.0 + w + GAP, 20.0 + TILE_H + GAP));
    }

    #[test]
    fn each_step_says_what_it_is() {
        let offer = |file: &str, which: fn(&Offer) -> bool| Lot::of(&[file.to_string()]).unwrap().offers.into_iter().find(which);
        let (picture, folder) = (offer("D:\\a.png", |o| o.label == "WEBP"), offer("D:\\a.zip", Offer::unpacks));
        assert!(picture.is_some() && folder.is_some());
        assert_eq!(step_text(Step::Converting, picture.as_ref()), "Converting: WEBP");
        assert_eq!(step_text(Step::Converting, folder.as_ref()), "Unpacking the archive");
        assert_eq!(step_text(Step::Getting("Filee", 180), None), "Getting the converter, only this once (180 MB)");
        assert_eq!(step_text(Step::Getting("FFmpeg", 105), None), "Getting FFmpeg, only this once (105 MB)");
    }
}
