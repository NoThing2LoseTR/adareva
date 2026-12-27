use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::ai::panel::Spring;
use crate::layout::RectF;

const START: f32 = 6.0;
const OVER: f32 = 8.0;
const DEEP: f32 = 2.0;

const FOLLOW: f32 = 55.0;
const DROP: f32 = 24.0;
const GLIDE: f32 = 22.0;
const LIFT: f32 = 26.0;

struct Motion {
    x: Spring,
    y: Spring,
    lift: Spring,
}

impl Motion {
    fn at(r: RectF) -> Self {
        Self { x: Spring::at(r.x), y: Spring::at(r.y), lift: Spring::at(0.0) }
    }
}

struct Drag {
    key: String,
    index: usize,
    before: Vec<String>,
    origin: (f32, f32),
    grab: (f32, f32),
    at: (f32, f32),
    on: bool,
}

#[derive(Debug, PartialEq)]
pub enum End {
    Click(usize),
    Dropped(Vec<String>),
}

#[derive(Default)]
pub struct Reorder {
    drag: Option<Drag>,
    floating: Option<String>,
    motion: HashMap<String, Motion>,
    stepped: Option<Instant>,
    moving: bool,
}

fn middle(r: RectF) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn place_at(x: f32, y: f32, now: usize, count: usize, area: RectF, slot: &impl Fn(usize) -> RectF) -> usize {
    if let Some(i) = (0..count).find(|&i| slot(i).inset(DEEP).contains(x, y)) {
        return i;
    }
    let last = slot(count.saturating_sub(1));
    if y >= last.y && x >= last.x + last.w {
        return count.saturating_sub(1);
    }
    if area.contains(x, y) {
        return now;
    }
    let far = |i: usize| {
        let (mx, my) = middle(slot(i));
        (mx - x).powi(2) + (my - y).powi(2)
    };
    (0..count).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(now)
}

impl Reorder {
    pub fn press(&mut self, keys: Vec<String>, index: usize, slot: RectF, at: (f32, f32)) {
        let Some(key) = keys.get(index).cloned() else { return };
        let (rect, _) = self.place(&key, slot);
        self.drag = Some(Drag { key, index, before: keys, origin: at, grab: (at.0 - rect.x, at.1 - rect.y), at, on: false });
    }

    pub fn pressed(&self) -> bool {
        self.drag.is_some()
    }

    pub fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.on)
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    pub fn floating(&self) -> Option<&str> {
        self.floating.as_deref()
    }

    pub fn gap(&self) -> Option<usize> {
        self.drag.as_ref().filter(|d| d.on).map(|d| d.index)
    }

    fn top_left(d: &Drag, size: RectF, area: RectF) -> (f32, f32) {
        let within = |v: f32, from: f32, room: f32, size: f32| v.clamp(from - OVER, (from + room - size + OVER).max(from - OVER));
        (within(d.at.0 - d.grab.0, area.x, area.w, size.w), within(d.at.1 - d.grab.1, area.y, area.h, size.h))
    }

    pub fn drag(&mut self, at: (f32, f32), count: usize, area: RectF, slot: impl Fn(usize) -> RectF) -> Option<(usize, usize)> {
        let d = self.drag.as_mut()?;
        d.at = at;
        if !d.on {
            if (at.0 - d.origin.0).hypot(at.1 - d.origin.1) < START {
                return None;
            }
            d.on = true;
            for (i, key) in d.before.iter().enumerate() {
                self.motion.entry(key.clone()).or_insert_with(|| Motion::at(slot(i)));
            }
            self.floating = Some(d.key.clone());
            self.stepped = Some(Instant::now());
            self.moving = true;
        }
        let size = slot(0);
        let (x, y) = Self::top_left(d, size, area);
        let to = place_at(x + size.w / 2.0, y + size.h / 2.0, d.index, count, area, &slot);
        if to == d.index || d.index >= count {
            return None;
        }
        Some((std::mem::replace(&mut d.index, to), to))
    }

    pub fn end(&mut self) -> Option<End> {
        let d = self.drag.take()?;
        if !d.on {
            return Some(End::Click(d.index));
        }
        self.moving = true;
        Some(End::Dropped(d.before))
    }

    pub fn step(&mut self, keys: &[String], area: RectF, slot: impl Fn(usize) -> RectF, animate: bool) {
        let since = self.stepped.map_or(Duration::ZERO, |t| t.elapsed());
        self.step_by(keys, area, slot, animate, since.as_secs_f32());
        self.stepped = self.moving.then(Instant::now);
    }

    fn step_by(&mut self, keys: &[String], area: RectF, slot: impl Fn(usize) -> RectF, animate: bool, dt: f32) {
        if self.motion.is_empty() || keys.is_empty() {
            self.rest();
            return;
        }
        let dragged = self.drag.as_ref().filter(|d| d.on);
        let mut moving = dragged.is_some();
        for (i, key) in keys.iter().enumerate() {
            let r = slot(i);
            let (to, lift, pace) = match dragged {
                Some(d) if d.key == *key => (Self::top_left(d, r, area), 1.0, FOLLOW),
                _ if self.floating.as_deref() == Some(key.as_str()) => ((r.x, r.y), 0.0, DROP),
                _ => ((r.x, r.y), 0.0, GLIDE),
            };
            let m = self.motion.entry(key.clone()).or_insert_with(|| Motion::at(r));
            if animate {
                moving |= m.x.step(to.0, pace, dt, 0.15, 3.0);
                moving |= m.y.step(to.1, pace, dt, 0.15, 3.0);
                moving |= m.lift.step(lift, LIFT, dt, 0.005, 0.05);
            } else {
                m.x.snap(to.0);
                m.y.snap(to.1);
                m.lift.snap(lift);
            }
        }
        self.motion.retain(|key, _| keys.contains(key));
        self.moving = moving;
        if !moving {
            self.rest();
        }
    }

    fn rest(&mut self) {
        self.floating = None;
        self.motion.clear();
        self.stepped = None;
        self.moving = false;
    }

    pub fn place(&self, key: &str, slot: RectF) -> (RectF, f32) {
        self.motion.get(key).map_or((slot, 0.0), |m| (RectF { x: m.x.pos, y: m.y.pos, ..slot }, m.lift.pos.clamp(0.0, 1.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RectF = RectF { x: 10.0, y: 20.0, w: 310.0, h: 130.0 };

    fn slot(i: usize) -> RectF {
        RectF { x: 10.0 + (i % 2) as f32 * 160.0, y: 20.0 + (i / 2) as f32 * 40.0, w: 150.0, h: 30.0 }
    }

    fn keys() -> Vec<String> {
        ["a", "b", "c", "d", "e"].map(String::from).to_vec()
    }

    fn moved(list: &mut Vec<String>, m: Option<(usize, usize)>) {
        if let Some((from, to)) = m {
            let k = list.remove(from);
            list.insert(to, k);
        }
    }

    #[test]
    fn a_press_that_doesnt_move_is_a_click() {
        let mut r = Reorder::default();
        r.press(keys(), 3, slot(3), (200.0, 70.0));
        assert_eq!(r.drag((203.0, 71.0), 5, AREA, slot), None);
        assert!(r.pressed() && !r.dragging());
        assert_eq!(r.end(), Some(End::Click(3)));
        assert_eq!(r.end(), None);
        assert!(!r.moving());
    }

    #[test]
    fn a_dragged_tile_takes_the_place_it_is_over_and_the_others_make_room() {
        let mut list = keys();
        let mut r = Reorder::default();
        r.press(list.clone(), 0, slot(0), (15.0, 25.0));
        let m = r.drag((slot(3).x + 6.0, slot(3).y + 4.0), 5, AREA, slot);
        assert_eq!(m, Some((0, 3)));
        moved(&mut list, m);
        assert_eq!(list, ["b", "c", "d", "a", "e"]);
        assert!(r.dragging() && r.moving());
        assert_eq!((r.gap(), r.floating()), (Some(3), Some("a")));
        assert_eq!(r.drag((slot(3).x + 12.0, slot(3).y + 4.0), 5, AREA, slot), None);
        r.step_by(&list, AREA, slot, true, 0.016);
        let (b, lift) = r.place("b", slot(0));
        assert!(b.x > slot(0).x && b.x < slot(1).x, "on its way: {b:?}");
        assert_eq!(lift, 0.0);
        assert!(r.place("a", slot(3)).1 > 0.0);
        assert_eq!(r.end(), Some(End::Dropped(keys())));
        for _ in 0..120 {
            r.step_by(&list, AREA, slot, true, 0.016);
        }
        assert!(!r.moving() && r.floating().is_none());
        assert_eq!(r.place("a", slot(3)), (slot(3), 0.0));
    }

    #[test]
    fn outside_the_list_the_nearest_place_counts_and_between_two_the_old_one() {
        let at = |x: f32, y: f32, now: usize| place_at(x, y, now, 5, AREA, &slot);
        assert_eq!(at(-300.0, 0.0, 2), 0);
        assert_eq!(at(1000.0, 30.0, 2), 1);
        assert_eq!(at(1000.0, 1000.0, 2), 4, "the last row has one tile");
        assert_eq!(at(165.0, 35.0, 1), 1, "between a and b");
        assert_eq!(at(165.0, 35.0, 0), 0);
        assert_eq!(at(250.0, 115.0, 1), 4, "beside the last one");
    }

    #[test]
    fn without_animations_everything_is_in_its_place_at_once() {
        let mut list = keys();
        let mut r = Reorder::default();
        r.press(list.clone(), 4, slot(4), (20.0, 110.0));
        moved(&mut list, r.drag((20.0, 30.0), 5, AREA, slot));
        assert_eq!(list, ["e", "a", "b", "c", "d"]);
        r.step_by(&list, AREA, slot, false, 0.0);
        assert_eq!(r.place("a", slot(1)).0, slot(1));
        assert!(r.moving(), "it follows the pointer");
        r.end();
        r.step_by(&list, AREA, slot, false, 0.0);
        assert!(!r.moving());
    }
}
