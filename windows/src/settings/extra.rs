use std::cell::Cell;
use std::time::{Duration, Instant};

use super::widgets::{self, INSET, Pointer, faint};
use crate::config::Rgba;
use crate::events::EventSender;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::tools::filee::Step;
use crate::tools::filee::packs::{self, Pack, State};
use crate::ui::painter::{Painter, TextStyle};

#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub state: State,
    pub asked: bool,
    pub trouble: Option<String>,
}

pub fn look() -> Vec<Seen> {
    packs::ALL.iter().map(|p| Seen { state: packs::state(p), asked: packs::is_asked(p), trouble: packs::trouble(p) }).collect()
}

pub fn busy(all: &[Seen]) -> bool {
    all.iter().any(|s| matches!(s.state, State::Waiting | State::Getting(..) | State::Leaving | State::Removing))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Get,
    Cancel,
    Remove,
}

fn button(s: &Seen) -> Option<(Do, &'static str)> {
    match s.state {
        State::Away => Some((Do::Get, tr("Download"))),
        State::Waiting | State::Getting(..) if s.asked => Some((Do::Cancel, tr("Cancel"))),
        State::Leaving => Some((Do::Cancel, tr("Cancel"))),
        State::Here => Some((Do::Remove, tr("Remove"))),
        _ => None,
    }
}

pub fn control_w(p: &Painter) -> f32 {
    [tr("Download"), tr("Cancel"), tr("Remove")].iter().map(|l| widgets::button_w(p, l)).fold(0.0, f32::max)
}

pub const LINE_H: f32 = 24.0;

pub fn draw(p: &mut Painter, ptr: &Pointer, r: RectF, pack: &Pack, seen: Option<&Seen>, name_w: f32, trouble: Rgba, hits: &mut Vec<(RectF, Do)>) {
    let room = r.w - 2.0 * INSET - control_w(p) - 16.0;
    let x = r.x + INSET + name_w + 8.0;
    p.text(tr(pack.title), RectF { x, y: r.y + 12.0, w: r.x + INSET + room - x, h: 20.0 }, &TextStyle { size: 12.5, color: faint(0x90), ellipsis: true, ..TextStyle::default() });
    let Some(s) = seen else { return };
    let room = r.w - 2.0 * INSET;
    let line = RectF { x: r.x + INSET, y: r.y + r.h - 12.0 - 18.0, w: room, h: 18.0 };
    let words = packs::words(pack, s.state);
    let soft = TextStyle { size: 12.0, color: faint(0xD8), ellipsis: true, ..TextStyle::default() };
    match (s.state, &s.trouble) {
        (State::Getting(step, part), _) => {
            let w = p.text_width(&words, &soft).ceil() + 1.0;
            p.text(&words, RectF { w: w.min(room), ..line }, &soft);
            let bar = RectF { x: line.x + w + 12.0, y: line.y + 6.0, w: (room - w - 12.0).min(220.0), h: 6.0 };
            if bar.w > 40.0 {
                let accent = p.theme.accent;
                p.progress(bar, if step == Step::Unpacking { part.max(0.02) } else { part }, accent);
            }
        }
        (State::Away | State::Here, Some(why)) => p.text(why, line, &TextStyle { color: trouble, ..soft }),
        (State::Here | State::Theirs, _) => {
            p.circle(line.x + 4.0, line.y + 9.0, 3.5, Rgba(0x3F, 0xB9, 0x6A, 0xFF));
            p.text(&words, RectF { x: line.x + 14.0, w: room - 14.0, ..line }, &soft);
        }
        _ => p.text(&words, line, &soft),
    }
    if let Some((what, label)) = button(s) {
        let b = widgets::button_at(p, ptr, r.x + r.w - INSET, r.y + r.h / 2.0, label);
        hits.push((b, what));
    }
}

pub fn press(id: &str, what: Do, tx: &EventSender) {
    const TWICE: Duration = Duration::from_millis(600);
    thread_local! {
        static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    if LAST.get().is_some_and(|at| at.elapsed() < TWICE) {
        return;
    }
    LAST.set(Some(Instant::now()));
    let Some(p) = packs::by_id(id) else { return };
    match what {
        Do::Get => packs::begin(p, tx.clone()),
        Do::Cancel => packs::cancel(p),
        Do::Remove => packs::remove(p, tx.clone()),
    }
}
