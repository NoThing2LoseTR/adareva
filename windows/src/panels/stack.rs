use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use super::{Ctx, Live, Panel, PanelId, StripIndicator};
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::popups::PopupKind;
use crate::ui::glide::Request;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;
use crate::ui::scroll::{self, ScrollInfo};

pub const GAP: f32 = 10.0;
const GAP_BESIDE: f32 = crate::ui::kit::GAP;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    Usual,
    Fixed(f32),
    Own,
}

pub struct Part {
    panel: Box<dyn Panel>,
    room: Room,
}

impl Part {
    pub fn new(panel: Box<dyn Panel>, room: Room) -> Part {
        Part { panel, room }
    }

    fn height(&self) -> Option<f32> {
        match self.room {
            Room::Usual => None,
            Room::Fixed(h) => Some(h.max(0.0)),
            Room::Own => Some(self.panel.part_height().unwrap_or(0.0).max(0.0)),
        }
    }
}

pub struct Stack {
    id: PanelId,
    parts: Vec<Part>,
    beside: Option<f32>,
    rooms: Vec<RectF>,
    at: Option<(f32, f32)>,
    scrolled: Option<usize>,
    pressed: Option<usize>,
}

fn extra(heights: &[Option<f32>]) -> f32 {
    let shown = heights.iter().filter(|h| h.is_none_or(|h| h > 0.0)).count();
    heights.iter().flatten().filter(|h| **h > 0.0).sum::<f32>() + GAP * shown.saturating_sub(1) as f32
}

fn rooms(heights: &[Option<f32>], area: RectF) -> Vec<RectF> {
    let usual = heights.iter().filter(|h| h.is_none()).count().max(1);
    let each = ((area.h - extra(heights)) / usual as f32).max(0.0);
    let mut y = area.y;
    heights
        .iter()
        .map(|h| match h {
            Some(h) if *h <= 0.0 => RectF { y, h: 0.0, ..area },
            h => {
                let r = RectF { y, h: h.unwrap_or(each), ..area };
                y += r.h + GAP;
                r
            }
        })
        .collect()
}

fn columns(n: usize, area: RectF) -> Vec<RectF> {
    let w = (area.w - GAP_BESIDE * n.saturating_sub(1) as f32) / n.max(1) as f32;
    (0..n).map(|i| RectF { x: area.x + i as f32 * (w + GAP_BESIDE), w, ..area }).collect()
}

fn kept(reports: &[Option<ScrollInfo>], at: Option<(f32, f32)>, before: Option<usize>) -> Option<usize> {
    let under = at.and_then(|(x, y)| reports.iter().position(|r| r.is_some_and(|r| r.over(x, y))));
    under.or(before.filter(|i| reports.get(*i).is_some_and(Option::is_some))).or_else(|| reports.iter().position(Option::is_some))
}

impl Stack {
    pub fn new(id: PanelId, parts: Vec<Part>) -> Stack {
        Stack { id, parts, beside: None, rooms: Vec::new(), at: None, scrolled: None, pressed: None }
    }

    pub fn beside(id: PanelId, parts: Vec<Box<dyn Panel>>, extra: f32) -> Stack {
        let parts = parts.into_iter().map(|p| Part::new(p, Room::Usual)).collect();
        Stack { beside: Some(extra), ..Stack::new(id, parts) }
    }

    fn heights(&self) -> Vec<Option<f32>> {
        self.parts.iter().map(Part::height).collect()
    }

    fn under(&self, x: f32, y: f32) -> Option<usize> {
        self.rooms.iter().position(|r| r.h > 0.0 && r.contains(x, y))
    }

    fn keyboards(&self) -> Vec<bool> {
        self.parts.iter().map(|p| p.panel.holds_open()).collect()
    }

    fn keys_moved(&mut self, before: &[bool]) {
        let Some(took) = self.parts.iter().zip(before).position(|(p, had)| !had && p.panel.holds_open()) else { return };
        for (i, p) in self.parts.iter_mut().enumerate() {
            if i != took {
                p.panel.let_go_keys();
            }
        }
    }

    fn typing_order(&self) -> Vec<usize> {
        let typing = self.keyboards();
        let (first, rest): (Vec<usize>, Vec<usize>) = (0..self.parts.len()).partition(|i| typing[*i]);
        first.into_iter().chain(rest).collect()
    }
}

impl Panel for Stack {
    fn id(&self) -> PanelId {
        self.id
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        for p in &mut self.parts {
            p.panel.on_open(ctx);
        }
    }

    fn on_close(&mut self, ctx: &mut Ctx) {
        for p in &mut self.parts {
            p.panel.on_close(ctx);
        }
        (self.at, self.scrolled, self.pressed) = (None, None, None);
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let all = self.parts.iter().position(|part| part.panel.takes_over());
        self.rooms = match all {
            Some(i) => (0..self.parts.len()).map(|k| if k == i { area } else { RectF { h: 0.0, ..area } }).collect(),
            None if self.beside.is_some() => columns(self.parts.len(), area),
            None => rooms(&self.heights(), area),
        };
        let mut reports = Vec::with_capacity(self.parts.len());
        for (part, room) in self.parts.iter_mut().zip(&self.rooms) {
            if room.h <= 0.0 {
                reports.push(None);
                continue;
            }
            let _ = scroll::take();
            part.panel.draw(p, *room, hits);
            reports.push(scroll::take());
        }
        self.scrolled = kept(&reports, self.at, self.scrolled);
        if let Some(info) = self.scrolled.and_then(|i| reports[i]) {
            scroll::put(info);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let before = self.keyboards();
        let mut changed = false;
        for p in &mut self.parts {
            changed |= p.panel.on_action(a, ctx);
        }
        self.keys_moved(&before);
        changed
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let mut changed = false;
        for p in &mut self.parts {
            changed |= p.panel.on_event(e, ctx);
        }
        changed
    }

    fn strip_indicator(&self) -> Option<StripIndicator> {
        self.parts.iter().find_map(|p| p.panel.strip_indicator())
    }

    fn tick_ms(&self) -> Option<u32> {
        self.parts.iter().filter_map(|p| p.panel.tick_ms()).min()
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        self.typing_order().into_iter().any(|i| self.parts[i].panel.on_char(c, ctx))
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, ctx: &mut Ctx) -> bool {
        self.typing_order().into_iter().any(|i| self.parts[i].panel.on_key(key, ctx))
    }

    fn on_press(&mut self, x: f32, y: f32, ctx: &mut Ctx) -> bool {
        let Some(i) = self.under(x, y) else { return false };
        let before = self.keyboards();
        let took = self.parts[i].panel.on_press(x, y, ctx);
        self.pressed = took.then_some(i);
        self.keys_moved(&before);
        took
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        if let Some(i) = self.pressed {
            self.parts[i].panel.on_press_move(x, y);
        }
    }

    fn on_press_end(&mut self, let_go: bool, ctx: &mut Ctx) -> bool {
        self.pressed.take().is_some_and(|i| self.parts[i].panel.on_press_end(let_go, ctx))
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.at = Some((x, y));
        for p in &mut self.parts {
            p.panel.on_hover(x, y);
        }
    }

    fn holds_open(&self) -> bool {
        self.parts.iter().any(|p| p.panel.holds_open())
    }

    fn smooth_wheel(&self) -> bool {
        self.scrolled.is_some_and(|i| self.parts[i].panel.smooth_wheel())
    }

    fn set_scroll(&mut self, offset: f32) {
        if let Some(i) = self.scrolled {
            self.parts[i].panel.set_scroll(offset);
        }
    }

    fn glide_request(&mut self) -> Option<Request> {
        self.parts.iter_mut().filter_map(|p| p.panel.glide_request()).next()
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        let Some(i) = self.at.and_then(|(x, y)| self.under(x, y)).or(self.scrolled) else { return false };
        self.parts[i].panel.on_wheel(delta)
    }

    fn on_visibility(&mut self, visible: bool) {
        for p in &mut self.parts {
            p.panel.on_visibility(visible);
        }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        self.parts.iter_mut().flat_map(|p| p.panel.take_popups()).collect()
    }

    fn countdown(&self) -> Option<String> {
        self.parts.iter().find_map(|p| p.panel.countdown())
    }

    fn live(&self) -> Option<Live> {
        self.parts.iter().find_map(|p| p.panel.live())
    }

    fn open_extra(&self) -> f32 {
        let usual = self.beside.unwrap_or_else(|| extra(&self.heights()));
        let alone = self.parts.iter().find(|p| p.panel.takes_over()).map_or(0.0, |p| p.panel.takes_extra());
        usual.max(alone)
    }

    fn holds(&self, id: PanelId) -> bool {
        self.id == id || self.parts.iter().any(|p| p.panel.holds(id))
    }

    fn let_go_keys(&mut self) {
        for p in &mut self.parts {
            p.panel.let_go_keys();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RectF = RectF { x: 16.0, y: 46.0, w: 500.0, h: 198.0 + 130.0 };

    #[test]
    fn the_usual_part_keeps_its_room_and_the_island_grows_by_the_others() {
        let heights = [Some(120.0), None];
        assert_eq!(extra(&heights), 120.0 + GAP);
        let r = rooms(&heights, AREA);
        assert_eq!((r[0].y, r[0].h), (46.0, 120.0));
        assert_eq!((r[1].y, r[1].h), (46.0 + 120.0 + GAP, 198.0));
        assert_eq!((r[1].x, r[1].w), (AREA.x, AREA.w), "the parts are as wide as the tab");
    }

    #[test]
    fn a_part_that_asks_for_nothing_has_no_room_and_no_gap() {
        let heights = [Some(0.0), None];
        assert_eq!(extra(&heights), 0.0);
        let area = RectF { h: 198.0, ..AREA };
        let r = rooms(&heights, area);
        assert_eq!(r[0].h, 0.0);
        assert_eq!((r[1].y, r[1].h), (area.y, area.h));
    }

    #[test]
    fn a_part_below_the_usual_one_starts_after_it() {
        let r = rooms(&[None, Some(110.0)], RectF { h: 198.0 + 110.0 + GAP, ..AREA });
        assert_eq!((r[0].y, r[0].h), (46.0, 198.0));
        assert_eq!((r[1].y, r[1].h), (46.0 + 198.0 + GAP, 110.0));
    }

    #[test]
    fn parts_side_by_side_share_the_width() {
        let c = columns(2, AREA);
        assert_eq!((c[0].x, c[0].w), (AREA.x, (AREA.w - GAP_BESIDE) / 2.0));
        assert_eq!(c[1].x, c[0].x + c[0].w + GAP_BESIDE);
        assert!(c.iter().all(|r| (r.y, r.h) == (AREA.y, AREA.h)));
        let notes = Stack::beside(PanelId::Notes, vec![Box::new(Blank(PanelId::Todo)), Box::new(Blank(PanelId::Notes))], 60.0);
        assert_eq!(notes.open_extra(), 60.0);
        assert!(notes.holds(PanelId::Todo) && notes.id() == PanelId::Notes);
    }

    struct Blank(PanelId);

    impl Panel for Blank {
        fn id(&self) -> PanelId {
            self.0
        }
        fn on_open(&mut self, _ctx: &mut Ctx) {}
        fn on_close(&mut self, _ctx: &mut Ctx) {}
        fn draw(&mut self, _p: &mut Painter, _area: RectF, _hits: &mut Vec<HitRegion>) {}
        fn on_action(&mut self, _a: &Action, _ctx: &mut Ctx) -> bool {
            false
        }
        fn on_event(&mut self, _e: &AppEvent, _ctx: &mut Ctx) -> bool {
            false
        }
    }

    #[test]
    fn a_tab_is_its_parts_too_and_grows_by_the_ones_below_or_above() {
        let parts = vec![Part::new(Box::new(Blank(PanelId::Tools)), Room::Usual), Part::new(Box::new(Blank(PanelId::Shelf)), Room::Fixed(116.0))];
        let files = Stack::new(PanelId::Tools, parts);
        assert_eq!(files.id(), PanelId::Tools);
        assert!(files.holds(PanelId::Shelf) && files.holds(PanelId::Tools));
        assert!(!files.holds(PanelId::Notes));
        assert_eq!(files.open_extra(), 116.0 + GAP);
        let search = Stack::new(PanelId::Search, vec![Part::new(Box::new(Blank(PanelId::Ai)), Room::Own), Part::new(Box::new(Blank(PanelId::Search)), Room::Usual)]);
        assert_eq!(search.open_extra(), 0.0);
    }

    fn info(y: f32, h: f32) -> Option<ScrollInfo> {
        Some(ScrollInfo { view: RectF { x: 0.0, y, w: 100.0, h }, offset: 0.0, content: 2.0 * h, horizontal: false, step: 30.0, bar: true })
    }

    #[test]
    fn the_island_scrolls_the_list_under_the_pointer() {
        let reports = [info(0.0, 100.0), info(110.0, 100.0)];
        assert_eq!(kept(&reports, Some((50.0, 150.0)), Some(0)), Some(1));
        assert_eq!(kept(&reports, Some((50.0, 50.0)), Some(1)), Some(0));
        assert_eq!(kept(&reports, None, Some(1)), Some(1));
        assert_eq!(kept(&reports, None, None), Some(0));
        assert_eq!(kept(&[None, info(110.0, 100.0)], None, Some(0)), Some(1));
        assert_eq!(kept(&[None, None], Some((5.0, 5.0)), Some(0)), None);
    }
}
