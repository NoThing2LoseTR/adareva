use crate::config::{Rgba, Theme};
use crate::i18n::Lang;
use crate::layout::RectF;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const CARD_R: f32 = 10.0;
pub const ROW_R: f32 = 7.0;
pub const BUTTON_R: f32 = 6.0;
pub const GAP: f32 = 8.0;
pub const PAD: f32 = 12.0;
pub const CAPTION_H: f32 = 16.0;
const CAPTION: f32 = 11.0;
pub const BUTTON_H: f32 = 30.0;
const BUTTON_TEXT: f32 = 12.5;

pub const CARD_FILL: u8 = 0x10;
pub const LIT_FILL: u8 = 0x1C;

pub fn fade(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub fn card(p: &mut Painter, r: RectF) {
    let c = fade(p.theme.text, CARD_FILL);
    p.round_rect(r, CARD_R, c);
}

pub fn capitals(s: &str) -> String {
    capitals_in(s, crate::i18n::current())
}

fn capitals_in(s: &str, lang: Lang) -> String {
    if lang == Lang::Tr { s.replace('i', "İ").to_uppercase() } else { s.to_uppercase() }
}

pub fn caption_style(theme: &Theme) -> TextStyle {
    TextStyle { size: CAPTION, weight: 700, color: theme.subtext, ..TextStyle::default() }
}

pub fn caption(p: &mut Painter, r: RectF, words: &str) {
    let st = caption_style(p.theme);
    p.text(&capitals(words), r, &st);
}

pub fn caption_w(p: &Painter, words: &str) -> f32 {
    p.text_width(&capitals(words), &caption_style(p.theme)).ceil() + 1.0
}

pub fn icon_caption(p: &mut Painter, r: RectF, icon: LineIcon, words: &str) {
    let c = p.theme.subtext;
    p.line_icon(icon, RectF { w: CAPTION_H, ..r }, 15.0, c);
    caption(p, RectF { x: r.x + CAPTION_H + 6.0, w: r.w - CAPTION_H - 6.0, ..r }, words);
}

pub fn button_style(theme: &Theme) -> TextStyle {
    TextStyle { size: BUTTON_TEXT, weight: 500, color: theme.text, align: Align::Left, ..TextStyle::default() }
}

pub fn button_w(p: &Painter, icon: bool, label: &str) -> f32 {
    p.text_width(label, &button_style(p.theme)).ceil() + 24.0 + if icon { 22.0 } else { 0.0 }
}

pub fn face(p: &mut Painter, r: RectF, on: bool) {
    let (fill, edge) = if on { (fade(p.theme.accent, 0x38), p.theme.accent) } else { (p.theme.face(), p.theme.edge()) };
    let radius = BUTTON_R.min(r.h / 2.0);
    p.round_rect(r, radius, fill);
    p.round_rect_stroke(r, radius, 1.0, edge);
}

pub fn button(p: &mut Painter, r: RectF, icon: Option<LineIcon>, label: &str) {
    face(p, r, false);
    face_words(p, r, icon, label);
}

pub fn face_words(p: &mut Painter, r: RectF, icon: Option<LineIcon>, label: &str) {
    let st = button_style(p.theme);
    let sign = if icon.is_some() { 21.0 } else { 0.0 };
    let words = p.text_width(label, &st).ceil() + 1.0;
    let room = (r.w - 14.0).max(0.0);
    let w = (sign + words).min(room);
    let x = r.x + (r.w - w) / 2.0;
    if let Some(i) = icon {
        let c = p.theme.text;
        p.line_icon(i, RectF { x, w: 16.0, ..r }, 16.0, c);
    }
    p.text(label, RectF { x: x + sign, w: (w - sign).max(0.0), ..r }, &st);
}

pub const CHIP_H: f32 = 28.0;
const CHIP_TEXT: f32 = 12.0;
const CHIP_ICON: f32 = 15.0;
const CHIP_PAD: f32 = 10.0;

fn chip_style(theme: &Theme) -> TextStyle {
    TextStyle { size: CHIP_TEXT, color: theme.text, ..TextStyle::default() }
}

pub fn chip_w(p: &Painter, icon: bool, label: &str) -> f32 {
    p.text_width(label, &chip_style(p.theme)).ceil() + 1.0 + 2.0 * CHIP_PAD + if icon { CHIP_ICON + 5.0 } else { 0.0 }
}

pub fn chip(p: &mut Painter, r: RectF, icon: Option<LineIcon>, label: &str, on: bool) {
    let theme = p.theme.clone();
    let (fill, ink) = if on { (fade(theme.accent, 0x38), theme.accent) } else { (fade(theme.text, CARD_FILL), theme.text) };
    p.round_rect(r, r.h / 2.0, fill);
    let mut x = r.x + CHIP_PAD;
    if let Some(i) = icon {
        p.line_icon(i, RectF { x, w: CHIP_ICON, ..r }, CHIP_ICON, ink);
        x += CHIP_ICON + 5.0;
    }
    p.text(label, RectF { x, w: (r.x + r.w - CHIP_PAD + 2.0 - x).max(0.0), ..r }, &chip_style(&theme));
}

pub fn choice(p: &mut Painter, r: RectF, label: &str, on: bool, st: &TextStyle) {
    let theme = p.theme.clone();
    if on {
        p.round_rect(r, r.h / 2.0, fade(theme.accent, 0x38));
    }
    p.light_as(r, r.h / 2.0);
    p.text(label, r, &TextStyle { color: if on { theme.text } else { theme.subtext }, align: Align::Center, ..*st });
}

pub fn sure(p: &mut Painter, r: RectF, label: &str, c: Rgba) {
    p.round_rect(r, BUTTON_R.min(r.h / 2.0), fade(c, 0x33));
    p.text(label, r, &TextStyle { size: 12.0, weight: 600, color: c, align: Align::Center, ..TextStyle::default() });
}

pub fn flow(widths: &[f32], w: f32, gap: f32) -> Vec<(f32, usize)> {
    let (mut x, mut row) = (0.0, 0);
    widths
        .iter()
        .map(|own| {
            if x > 0.0 && x + own > w {
                (x, row) = (0.0, row + 1);
            }
            let at = (x, row);
            x += own + gap;
            at
        })
        .collect()
}

pub fn icon_button(p: &mut Painter, r: RectF, icon: LineIcon, size: f32, c: Rgba) {
    p.line_icon(icon, r, size, c);
    p.light_as(r, ROW_R);
}

pub const SWITCH_W: f32 = 38.0;
pub const SWITCH_H: f32 = 20.0;

pub fn switch(p: &mut Painter, r: RectF, on: bool) {
    let theme = p.theme.clone();
    let knob = r.h / 2.0 - 3.5;
    let (fill, x) = if on { (theme.accent, r.x + r.w - r.h / 2.0) } else { (fade(theme.text, 0x30), r.x + r.h / 2.0) };
    p.round_rect(r, r.h / 2.0, fill);
    p.circle(x, r.y + r.h / 2.0, knob, if on { theme.knob() } else { theme.text });
}

pub fn field(p: &mut Painter, r: RectF, active: bool) {
    let theme = p.theme.clone();
    let radius = BUTTON_R.min(r.h / 2.0);
    p.round_rect(r, radius, fade(theme.text, if active { LIT_FILL } else { 0x0C }));
    p.round_rect_stroke(r, radius, 1.0, if active { theme.accent } else { theme.edge() });
}

pub fn tick(p: &mut Painter, r: RectF, on: bool) {
    let theme = p.theme.clone();
    let side = 15.0;
    let b = RectF { x: r.x + (r.w - side) / 2.0, y: r.y + (r.h - side) / 2.0, w: side, h: side };
    if on {
        p.round_rect(b, 4.0, theme.accent);
        p.line_icon(LineIcon::Check, b, 13.0, theme.knob());
    } else {
        p.round_rect_stroke(b, 4.0, 1.3, fade(theme.text, 0xA0));
    }
}

pub const ROW_FILL: u8 = 0x0B;

pub fn tops(heights: &[f32], gap: f32) -> (Vec<f32>, f32) {
    let mut y = 0.0;
    let tops = heights.iter().map(|h| (y, y += h + gap).0).collect();
    (tops, (y - gap).max(0.0))
}

pub fn fitting(p: &Painter, words: &str, st: TextStyle, w: f32, least: f32) -> TextStyle {
    let wide = p.text_width(words, &st).ceil() + 1.0;
    if wide <= w { st } else { TextStyle { size: ((st.size * w / wide * 2.0).floor() / 2.0).max(least), ..st } }
}

pub fn rule(p: &mut Painter, x: f32, y: f32, w: f32) {
    let c = fade(p.theme.text, 0x1F);
    p.round_rect(RectF { x, y, w, h: 1.0 }, 0.5, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals_keep_the_turkish_dot() {
        assert_eq!(capitals_in("Bildirimler", Lang::Tr), "BİLDİRİMLER");
        assert_eq!(capitals_in("Ekran görüntüsü", Lang::Tr), "EKRAN GÖRÜNTÜSÜ");
        assert_eq!(capitals_in("Yazıcılar", Lang::Tr), "YAZICILAR");
        assert_eq!(capitals_in("Shelf", Lang::En), "SHELF");
        assert_eq!(capitals_in("画面", Lang::Ja), "画面");
    }

    #[test]
    fn rows_of_any_height_follow_each_other() {
        assert_eq!(tops(&[30.0, 40.0, 30.0], 2.0), (vec![0.0, 32.0, 74.0], 104.0));
        assert_eq!(tops(&[], 2.0), (vec![], 0.0));
    }

    #[test]
    fn a_row_that_is_full_goes_on_below() {
        assert_eq!(flow(&[60.0, 40.0, 50.0, 30.0], 110.0, 6.0), [(0.0, 0), (66.0, 0), (0.0, 1), (56.0, 1)]);
        assert_eq!(flow(&[200.0, 20.0], 110.0, 6.0), [(0.0, 0), (0.0, 1)]);
        assert!(flow(&[], 110.0, 6.0).is_empty());
    }
}
