use std::cell::RefCell;

use windows::Foundation::Numerics::Vector2;

use super::widgets::{self, INSET, Look, Pointer, faint, ink, lit};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::update::news::{self, News};
use crate::upkeep::window::lines;

const LINE_H: f32 = 34.0;
const TOP: f32 = 58.0;
const SAID: TextStyle = TextStyle { size: 12.5, weight: 400, color: widgets::WHITE, align: Align::Left, ellipsis: false, mono: false };

pub struct Notes {
    turkish: bool,
    all: Vec<News>,
    open: Option<usize>,
    tall: RefCell<(f32, Vec<f32>)>,
}

impl Notes {
    pub fn new() -> Notes {
        let turkish = crate::i18n::is_turkish();
        Notes { turkish, all: news::all(env!("ADAREVA_VERSION"), turkish, crate::update::feed::compare), open: Some(0), tall: RefCell::default() }
    }

    pub fn keep_up(&mut self) {
        if self.turkish != crate::i18n::is_turkish() {
            *self = Notes { open: self.open, ..Notes::new() };
        }
    }

    pub fn toggle(&mut self, i: usize) {
        self.open = (self.open != Some(i)).then_some(i);
    }

    pub fn measure(&self, p: &Painter, w: f32) {
        let mut tall = self.tall.borrow_mut();
        if tall.0 != w || tall.1.len() != self.all.len() {
            *tall = (w, self.all.iter().map(|n| walk(p, n, w - 2.0 * INSET, &mut |_, _| {})).collect());
        }
    }

    pub fn height(&self) -> f32 {
        let open = self.open.and_then(|i| self.tall.borrow().1.get(i).copied()).unwrap_or(0.0);
        TOP + self.all.len() as f32 * LINE_H + open + 10.0
    }

    pub fn draw(&self, p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, usize)>) {
        let mut y = r.y + TOP;
        for (i, n) in self.all.iter().enumerate() {
            let on = self.open == Some(i);
            let line = RectF { x: r.x + INSET - 10.0, y, w: r.w - 2.0 * INSET + 20.0, h: LINE_H - 2.0 };
            let look = ptr.look(line);
            if on || look != Look::Idle {
                p.round_rect(line, widgets::R_CONTROL, lit(if on { 0x0C } else { 0x06 }, look));
            }
            let inner = RectF { x: line.x + 10.0, w: line.w - 20.0, ..line };
            p.text(&n.version, inner, &TextStyle { size: 13.5, weight: 600, color: ink(), ..TextStyle::default() });
            let mut parts = Vec::new();
            if !n.new.is_empty() {
                parts.push(trf("{} new", &[&n.new.len()]));
            }
            if !n.fixed.is_empty() {
                parts.push(trf("{} fixed", &[&n.fixed.len()]));
            }
            p.text(&parts.join(" · "), RectF { w: inner.w - 24.0, ..inner }, &TextStyle { size: 12.0, color: faint(0x9C), align: Align::Right, ..TextStyle::default() });
            let (cx, cy, d) = (inner.x + inner.w - 6.0, inner.y + inner.h / 2.0, if on { -1.0 } else { 1.0 });
            p.stroke(&[(-4.5, -2.2), (0.0, 2.2), (4.5, -2.2)].map(|(dx, dy)| Vector2 { x: cx + dx, y: cy + dy * d }), 1.5, faint(0xB0));
            hits.push((line, i));
            y += LINE_H;
            if on {
                let accent = p.theme.accent;
                let (x, top, w) = (r.x + INSET, y, r.w - 2.0 * INSET);
                let mut said: Vec<(Said, f32)> = Vec::new();
                y += walk(p, n, w, &mut |s, at| said.push((s, at)));
                for (s, at) in said {
                    match s {
                        Said::Part(name) => p.text(name, RectF { x, y: top + at, w, h: 18.0 }, &TextStyle { size: 12.5, weight: 600, color: accent, ..TextStyle::default() }),
                        Said::Line(words) => {
                            p.circle(x + 4.0, top + at + 8.5, 2.2, accent);
                            if let (Some(l), _) = lines(p, &words, w - 16.0, &SAID) {
                                p.draw_lines(&l, x + 16.0, top + at, faint(0xDC));
                            }
                        }
                    }
                }
            }
        }
    }
}

enum Said {
    Part(&'static str),
    Line(String),
}

fn walk(p: &Painter, n: &News, w: f32, tell: &mut dyn FnMut(Said, f32)) -> f32 {
    let mut y = 6.0;
    for (name, said) in [(tr("New"), &n.new), (tr("Fixed"), &n.fixed)] {
        if said.is_empty() {
            continue;
        }
        tell(Said::Part(name), y);
        y += 23.0;
        for s in said {
            tell(Said::Line(s.clone()), y);
            y += lines(p, s, w - 16.0, &SAID).1 + 6.0;
        }
        y += 6.0;
    }
    y + 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    #[test]
    fn one_version_is_open_at_a_time_and_it_is_as_tall_as_it_is_drawn() {
        let mut n = Notes::new();
        assert!(n.all.len() >= 3, "every version up to this one");
        let newer = |w: &[News]| crate::update::feed::compare(&w[0].version, &w[1].version) == Some(std::cmp::Ordering::Greater);
        assert!(n.all.windows(2).all(newer), "the newest first");
        let mut hits = Vec::new();
        shot::take("settings-notes", 640, 1400, |p| {
            n.measure(p, 640.0);
            n.draw(p, &Pointer::default(), RectF { x: 0.0, y: 0.0, w: 640.0, h: n.height() }, &mut hits);
        });
        assert_eq!(hits.len(), n.all.len());
        let gap = |i: usize| hits[i + 1].0.y - hits[i].0.y;
        assert!(gap(0) > 100.0 && (gap(1) - LINE_H).abs() < 0.1, "only the first says what it brought");
        let end = hits.last().unwrap().0;
        assert!((end.y + LINE_H + 10.0 - n.height()).abs() < 0.1, "{end:?} {}", n.height());
        n.toggle(1);
        assert_eq!(n.open, Some(1));
        n.toggle(1);
        assert_eq!(n.open, None);
        assert_eq!(n.height(), TOP + n.all.len() as f32 * LINE_H + 10.0);
    }
}
