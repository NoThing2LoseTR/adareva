use super::widgets::{INSET, Look, Pointer, R_CONTROL, WHITE, faint, lit};
use crate::config::{MusicLine, Rgba};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::music::line::{self, Moment};
use crate::ui::painter::{Painter, TextStyle};

const TOP: f32 = 62.0;
const W: f32 = 158.0;
const H: f32 = 84.0;
const GAP: f32 = 12.0;

fn in_row(w: f32) -> usize {
    (((w - 2.0 * INSET + GAP) / (W + GAP)) as usize).clamp(1, MusicLine::ALL.len())
}

pub fn height(w: f32) -> f32 {
    TOP + MusicLine::ALL.len().div_ceil(in_row(w)) as f32 * (H + GAP) - GAP + 20.0
}

pub fn draw(p: &mut Painter, ptr: &Pointer, r: RectF, chosen: MusicLine, m: &Moment) -> Vec<(RectF, MusicLine)> {
    let n = in_row(r.w);
    let w = (r.w - 2.0 * INSET - (n - 1) as f32 * GAP) / n as f32;
    let mut out = Vec::new();
    for (i, kind) in MusicLine::ALL.into_iter().enumerate() {
        let card = RectF { x: r.x + INSET + (i % n) as f32 * (w + GAP), y: r.y + TOP + (i / n) as f32 * (H + GAP), w, h: H };
        let (look, on, a) = (ptr.look(card), kind == chosen, p.theme.accent);
        if on {
            p.round_rect(card, R_CONTROL, Rgba(a.0, a.1, a.2, if look == Look::Pressed { 0x18 } else { 0x22 }));
            p.round_rect_stroke(card, R_CONTROL, 1.5, a);
        } else {
            p.round_rect(card, R_CONTROL, lit(0x0B, look));
            p.round_rect_stroke(card, R_CONTROL, 1.0, faint(if look == Look::Idle { 0x10 } else { 0x20 }));
        }
        let at = RectF { x: card.x + 14.0, y: card.y + 10.0, w: card.w - 28.0, h: 38.0 };
        p.push_clip(card);
        line::draw(p, at, &line::Look { line: kind, played: 0.6, seed: line::seed("Adareva", ""), accent: a, held: false }, m);
        p.pop_clip();
        let st = TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color: if on { WHITE } else { faint(0xDC) }, ..TextStyle::default() };
        let words = RectF { x: card.x + 14.0, y: card.y + H - 28.0, w: card.w - 28.0 - if on { 20.0 } else { 0.0 }, h: 18.0 };
        p.text(tr(kind.title()), words, &st);
        if on {
            p.icon('\u{E73E}', RectF { x: card.x + card.w - 34.0, w: 22.0, ..words }, 12.0, a);
        }
        out.push((card, kind));
    }
    out
}
