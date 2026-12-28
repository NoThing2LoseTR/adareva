use std::cell::Cell;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const BLACK: Rgba = Rgba(0, 0, 0, 0xFF);

thread_local! {
    static LIGHT: Cell<bool> = const { Cell::new(false) };
}

pub fn set_light(on: bool) {
    LIGHT.set(on);
}

pub fn is_light() -> bool {
    LIGHT.get()
}

pub fn ink() -> Rgba {
    if is_light() { Rgba(0x1C, 0x1C, 0x1E, 0xFF) } else { WHITE }
}

pub fn faint(a: u8) -> Rgba {
    let Rgba(r, g, b, _) = if is_light() { BLACK } else { WHITE };
    Rgba(r, g, b, a)
}

pub fn window_accent(c: Rgba) -> Rgba {
    let c = Rgba(c.0, c.1, c.2, 0xFF);
    if is_light() { blend(c, BLACK, 0.4) } else { c }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Look {
    #[default]
    Idle,
    Hover,
    Pressed,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pointer {
    pub at: Option<(f32, f32)>,
    pub down: bool,
}

impl Pointer {
    pub fn look(&self, r: RectF) -> Look {
        match self.at {
            Some((x, y)) if x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h => {
                if self.down { Look::Pressed } else { Look::Hover }
            }
            _ => Look::Idle,
        }
    }
}

pub const R_CARD: f32 = 6.0;
pub const R_CONTROL: f32 = 4.0;
pub const R_INNER: f32 = 3.0;
pub const INSET: f32 = 18.0;

const CARD_FILL: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x0D);
const CARD_EDGE: Rgba = Rgba(0, 0, 0, 0x38);
const CARD_FILL_LIGHT: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xB3);
const CARD_EDGE_LIGHT: Rgba = Rgba(0, 0, 0, 0x14);
const INK: Rgba = Rgba(0, 0, 0, 0xFF);
const THUMB: Rgba = Rgba(0x45, 0x45, 0x45, 0xFF);

pub fn lit(a: u8, look: Look) -> Rgba {
    faint(match look {
        Look::Idle => a,
        Look::Hover => a.saturating_add(0x0A),
        Look::Pressed => a.saturating_add(0x04),
    })
}

pub fn card(p: &mut Painter, r: RectF) {
    p.round_rect(r, R_CARD, if is_light() { CARD_FILL_LIGHT } else { CARD_FILL });
    p.round_rect_stroke(r, R_CARD, 1.0, if is_light() { CARD_EDGE_LIGHT } else { CARD_EDGE });
}

pub fn card_lit(p: &mut Painter, r: RectF, look: Look) {
    if look != Look::Idle {
        p.round_rect(r, R_CARD, faint(0x06));
    }
}

pub fn hairline(p: &mut Painter, x: f32, y: f32, w: f32) {
    p.round_rect(RectF { x, y, w, h: 1.0 }, 0.0, faint(0x10));
}

pub fn tile(p: &mut Painter, r: RectF, colour: Rgba, glyph: char) {
    let radius = r.h * 0.3;
    p.round_rect(r, radius, colour);
    p.sheen(r, radius, WHITE, 0x40);
    p.icon(glyph, r, r.h * 0.54, WHITE);
}

pub const SWITCH_W: f32 = 40.0;
const SWITCH_H: f32 = 20.0;

pub fn switch(p: &mut Painter, right: f32, cy: f32, on: bool) -> RectF {
    switch_as(p, right, cy, on, Look::Idle)
}

pub const SWITCH_MS: u64 = 180;

pub fn slide(ms: u64) -> f32 {
    let t = (ms as f32 / SWITCH_MS as f32).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

fn mid(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let c = |x: u8, y: u8| mid(x as f32, y as f32, t).round() as u8;
    Rgba(c(a.0, b.0), c(a.1, b.1), c(a.2, b.2), c(a.3, b.3))
}

fn fade(c: Rgba, t: f32) -> Rgba {
    Rgba(c.0, c.1, c.2, (c.3 as f32 * t).round() as u8)
}

pub fn switch_as(p: &mut Painter, right: f32, cy: f32, on: bool, look: Look) -> RectF {
    switch_at(p, right, cy, if on { 1.0 } else { 0.0 }, look)
}

pub fn switch_at(p: &mut Painter, right: f32, cy: f32, on: f32, look: Look) -> RectF {
    let on = on.clamp(0.0, 1.0);
    let t = RectF { x: right - SWITCH_W, y: cy - SWITCH_H / 2.0, w: SWITCH_W, h: SWITCH_H };
    let r = SWITCH_H / 2.0;
    if on < 1.0 {
        let fill = match look {
            Look::Idle => 0x06,
            Look::Hover => 0x0F,
            Look::Pressed => 0x0A,
        };
        p.round_rect(t, r, fade(faint(fill), 1.0 - on));
        p.round_rect_stroke(t, r, 1.0, fade(faint(if look == Look::Idle { 0x9E } else { 0xC5 }), 1.0 - on));
    }
    if on > 0.0 {
        let accent = p.theme.accent;
        let fill = match look {
            Look::Idle => accent,
            Look::Hover => blend(accent, WHITE, 0.1),
            Look::Pressed => blend(accent, Rgba(0, 0, 0, 0xFF), 0.2),
        };
        p.round_rect(t, r, fade(fill, on));
    }
    let (k, kr) = knob(t, on, look);
    let off = faint(if look == Look::Idle { 0xC5 } else { 0xE6 });
    p.round_rect(k, kr, blend(off, if is_light() { WHITE } else { INK }, on));
    t
}

pub fn switch_words(p: &mut Painter, right: f32, cy: f32, words: &str) {
    let st = TextStyle { size: 14.0, color: ink(), align: Align::Right, ..TextStyle::default() };
    let w = p.text_width(words, &st).ceil() + 1.0;
    p.text(words, RectF { x: right - SWITCH_W - SWITCH_WORDS_GAP - w, y: cy - 10.0, w, h: 20.0 }, &st);
}

pub const SWITCH_WORDS_GAP: f32 = 12.0;

fn knob(track: RectF, on: f32, look: Look) -> (RectF, f32) {
    let r = track.h / 2.0;
    let kr = if look == Look::Idle { 6.0 } else { 7.0 };
    let stretch = if look == Look::Pressed { 3.0 } else { 0.0 };
    let left = track.x + r - kr;
    let right = track.x + track.w - r - kr - stretch;
    let cy = track.y + r;
    (RectF { x: mid(left, right, on), y: cy - kr, w: 2.0 * kr + stretch, h: 2.0 * kr }, kr)
}

const SEG_H: f32 = 34.0;
const SEG_PAD: f32 = 3.0;
const SEG_ROOM: f32 = 14.0;

fn seg_style(on: bool) -> TextStyle {
    TextStyle { size: 13.0, weight: if on { 600 } else { 400 }, color: if on { ink() } else { faint(0xC8) }, align: Align::Center, ..TextStyle::default() }
}

fn segment_widths(p: &Painter, labels: &[&str]) -> Vec<f32> {
    labels.iter().map(|l| p.text_width(l, &seg_style(true)).ceil() + 2.0 * SEG_ROOM).collect()
}

pub fn segments_width(p: &Painter, labels: &[&str]) -> f32 {
    segment_widths(p, labels).iter().sum::<f32>() + 2.0 * SEG_PAD
}

pub fn segments(p: &mut Painter, ptr: &Pointer, x: f32, cy: f32, labels: &[&str], chosen: Option<usize>) -> Vec<RectF> {
    let widths = segment_widths(p, labels);
    let bg = RectF { x, y: cy - SEG_H / 2.0, w: widths.iter().sum::<f32>() + 2.0 * SEG_PAD, h: SEG_H };
    p.round_rect(bg, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(bg, R_CONTROL, 1.0, faint(0x12));
    let mut sx = bg.x + SEG_PAD;
    let mut out = Vec::with_capacity(labels.len());
    for (i, (label, w)) in labels.iter().zip(widths).enumerate() {
        let s = RectF { x: sx, y: bg.y + SEG_PAD, w, h: SEG_H - 2.0 * SEG_PAD };
        let on = chosen == Some(i);
        let look = ptr.look(s);
        if on {
            raised(p, s, look);
        } else if look != Look::Idle {
            p.round_rect(s, R_INNER, lit(0x00, look));
        }
        p.text(label, RectF { y: s.y - SEG_LIFT, ..s }, &seg_style(on));
        out.push(s);
        sx += w;
    }
    out
}

fn raised(p: &mut Painter, s: RectF, look: Look) {
    let fill = match look {
        Look::Idle => 0x12,
        Look::Hover => 0x18,
        Look::Pressed => 0x0C,
    };
    p.round_rect(s, R_INNER, faint(fill));
    let bar = RectF { x: s.x + (s.w - SEG_BAR_W) / 2.0, y: s.y + s.h - SEG_BAR_H - 1.0, w: SEG_BAR_W, h: SEG_BAR_H };
    p.round_rect(bar, SEG_BAR_H / 2.0, p.theme.accent);
}

const SEG_BAR_W: f32 = 16.0;
const SEG_BAR_H: f32 = 3.0;
const SEG_LIFT: f32 = 2.0;

const THUMB_R: f32 = 10.0;

pub fn slider(p: &mut Painter, track: RectF, frac: f32, look: Look) {
    let accent = p.theme.accent;
    let cy = track.y + track.h / 2.0;
    let bar = RectF { x: track.x, y: cy - 2.0, w: track.w, h: 4.0 };
    p.round_rect(bar, 2.0, faint(0x60));
    let x = track.x + track.w * frac.clamp(0.0, 1.0);
    p.round_rect(RectF { w: (x - track.x).max(4.0), ..bar }, 2.0, accent);
    p.circle(x, cy, THUMB_R, if is_light() { WHITE } else { THUMB });
    let ring = RectF { x: x - THUMB_R, y: cy - THUMB_R, w: 2.0 * THUMB_R, h: 2.0 * THUMB_R };
    p.round_rect_stroke(ring, THUMB_R, 1.0, faint(0x14));
    let dot = match look {
        Look::Idle => 5.0,
        Look::Hover => 6.0,
        Look::Pressed => 4.0,
    };
    p.circle(x, cy, dot, accent);
}

const BUTTON_H: f32 = 30.0;
const BUTTON_ROOM: f32 = 16.0;

pub fn button_w(p: &Painter, label: &str) -> f32 {
    let st = TextStyle { size: 13.0, color: WHITE, align: Align::Center, ..TextStyle::default() };
    p.text_width(label, &st).ceil() + 2.0 * BUTTON_ROOM
}

pub fn button(p: &mut Painter, ptr: &Pointer, x: f32, y: f32, label: &str) -> RectF {
    let b = RectF { x, y, w: button_w(p, label), h: BUTTON_H };
    button_in(p, ptr, b, label);
    b
}

pub fn button_at(p: &mut Painter, ptr: &Pointer, right: f32, cy: f32, label: &str) -> RectF {
    button(p, ptr, right - button_w(p, label), cy - BUTTON_H / 2.0, label)
}

pub fn button_in(p: &mut Painter, ptr: &Pointer, b: RectF, label: &str) {
    let st = TextStyle { size: 13.0, color: ink(), align: Align::Center, ..TextStyle::default() };
    let look = ptr.look(b);
    let fill = match look {
        Look::Idle => 0x0F,
        Look::Hover => 0x15,
        Look::Pressed => 0x08,
    };
    p.round_rect(b, R_CONTROL, faint(fill));
    p.round_rect_stroke(b, R_CONTROL, 1.0, faint(0x12));
    let words = if look == Look::Pressed { TextStyle { color: faint(0xC8), ..st } } else { st };
    p.text(label, b, &words);
}

pub fn main_button(p: &mut Painter, ptr: &Pointer, b: RectF, label: &str) {
    let a = p.theme.accent;
    let fill = match ptr.look(b) {
        Look::Idle => a,
        Look::Hover => Rgba(a.0, a.1, a.2, 0xE6),
        Look::Pressed => Rgba(a.0, a.1, a.2, 0xC8),
    };
    p.round_rect(b, R_CONTROL, fill);
    let light = (u32::from(a.0) * 299 + u32::from(a.1) * 587 + u32::from(a.2) * 114) / 1000 > 130;
    let color = if light { Rgba(0x10, 0x10, 0x14, 0xFF) } else { WHITE };
    p.text(label, b, &TextStyle { size: 13.0, weight: 600, color, align: Align::Center, ..TextStyle::default() });
}

pub const PICTURE: f32 = 18.0;

pub const OWN: Rgba = Rgba(0x8A, 0x6C, 0xF0, 0xFF);

pub fn chip(p: &mut Painter, ptr: &Pointer, r: RectF, name: &str, sub: Option<&str>, on: bool) {
    chip_as(p, ptr, r, 0.0, name, sub, on.then_some(p.theme.accent), on)
}

pub fn own_chip(p: &mut Painter, ptr: &Pointer, r: RectF, name: &str, sub: Option<&str>) {
    chip_as(p, ptr, r, 0.0, name, sub, Some(OWN), false)
}

pub fn picture_chip(p: &mut Painter, ptr: &Pointer, r: RectF, picture: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>, name: &str, sub: Option<&str>, on: bool) {
    chip_as(p, ptr, r, PICTURE + 8.0, name, sub, on.then_some(p.theme.accent), on);
    if let Some(b) = picture {
        p.crisp_image(b, RectF { x: r.x + 12.0, y: r.y + (r.h - PICTURE) / 2.0, w: PICTURE, h: PICTURE });
    }
}

#[allow(clippy::too_many_arguments)]
fn chip_as(p: &mut Painter, ptr: &Pointer, r: RectF, lead: f32, name: &str, sub: Option<&str>, tone: Option<Rgba>, tick: bool) {
    let look = ptr.look(r);
    let marked = tone.is_some();
    match tone {
        Some(t) => {
            p.round_rect(r, R_CONTROL, Rgba(t.0, t.1, t.2, if look == Look::Pressed { 0x20 } else { 0x2C }));
            p.round_rect_stroke(r, R_CONTROL, 1.5, t);
        }
        None => {
            p.round_rect(r, R_CONTROL, lit(0x0B, look));
            p.round_rect_stroke(r, R_CONTROL, 1.0, faint(if look == Look::Idle { 0x10 } else { 0x20 }));
        }
    }
    let check = if tick { 22.0 } else { 0.0 };
    let words = RectF { x: r.x + 12.0 + lead, w: r.w - 24.0 - lead, ..r };
    let short = RectF { w: words.w - check, ..words };
    let st = TextStyle { size: 12.5, weight: if marked { 600 } else { 400 }, color: if marked { ink() } else { faint(0xDC) }, ..TextStyle::default() };
    match sub {
        Some(sub) => {
            p.text(name, RectF { y: r.y + r.h / 2.0 - 16.0, h: 17.0, ..short }, &st);
            let small = TextStyle { size: 11.0, color: faint(0x96), ..TextStyle::default() };
            let line = RectF { y: r.y + r.h / 2.0 + 1.0, h: 15.0, ..short };
            p.text(sub, line, &small);
        }
        None => p.text(name, short, &st),
    }
    if tick
        && let Some(t) = tone
    {
        p.icon('\u{E73E}', tick_cell(r), 12.0, t);
    }
}

fn tick_cell(r: RectF) -> RectF {
    RectF { x: r.x + r.w - 30.0, w: 22.0, ..r }
}

pub fn cross(p: &mut Painter, ptr: &Pointer, r: RectF, size: f32) {
    let look = ptr.look(r);
    if look != Look::Idle {
        p.circle(r.x + r.w / 2.0, r.y + r.h / 2.0, r.h.min(r.w) / 2.0 - 3.0, lit(0x10, look));
    }
    p.icon('\u{E711}', r, size, faint(if look == Look::Idle { 0xA8 } else { 0xFF }));
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: RectF = RectF { x: 10.0, y: 10.0, w: 40.0, h: 20.0 };

    #[test]
    fn a_switch_slides_quickly_then_eases_into_place() {
        assert_eq!(slide(0), 0.0);
        assert_eq!(slide(SWITCH_MS), 1.0);
        assert_eq!(slide(SWITCH_MS * 4), 1.0);
        assert!(slide(SWITCH_MS / 2) > 0.7, "most of the way by halfway");
        let steps: Vec<f32> = (0..=SWITCH_MS).map(slide).collect();
        assert!(steps.windows(2).all(|w| w[1] >= w[0]), "never slides back");
    }

    #[test]
    fn a_switch_knob_travels_from_the_left_end_to_the_right() {
        let track = RectF { x: 0.0, y: 0.0, w: SWITCH_W, h: SWITCH_H };
        let (off, _) = knob(track, 0.0, Look::Idle);
        let (on, kr) = knob(track, 1.0, Look::Idle);
        let (half, _) = knob(track, 0.5, Look::Idle);
        let r = SWITCH_H / 2.0;
        assert_eq!(off.x, r - off.w / 2.0, "off: centred on the left end");
        assert_eq!(on.x + on.w, SWITCH_W - r + kr, "on: centred on the right end");
        assert!(off.x < half.x && half.x < on.x);
        assert_eq!(off.w, on.w);
        assert!(knob(track, 0.0, Look::Hover).0.w > off.w);
    }

    #[test]
    fn a_chosen_cards_tick_sits_halfway_down_at_its_end() {
        let card = RectF { x: 0.0, y: 100.0, w: 240.0, h: 48.0 };
        let t = tick_cell(card);
        assert_eq!(t.y + t.h / 2.0, card.y + card.h / 2.0);
        assert!(t.x + t.w <= card.x + card.w);
    }

    #[test]
    fn a_control_lights_under_the_pointer_and_dims_while_pressed() {
        assert_eq!(Pointer::default().look(R), Look::Idle);
        assert_eq!(Pointer { at: Some((5.0, 15.0)), down: false }.look(R), Look::Idle);
        assert_eq!(Pointer { at: Some((5.0, 15.0)), down: true }.look(R), Look::Idle);
        assert_eq!(Pointer { at: Some((30.0, 15.0)), down: false }.look(R), Look::Hover);
        assert_eq!(Pointer { at: Some((30.0, 15.0)), down: true }.look(R), Look::Pressed);
        assert_eq!(Pointer { at: Some((50.0, 30.0)), down: false }.look(R), Look::Hover);
    }
}
