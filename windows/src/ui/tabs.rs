use crate::layout::{RectF, SizeClass, island_size_dip, shoulder_dip};
use crate::panels::PanelId;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::config::{IslandCfg, Rgba, TAB_ICON};
use crate::ui::painter::{Align, Painter, TextStyle};

const BESIDE: f32 = 16.0;
const AROUND: f32 = 11.0;
const OVER_AND_UNDER: f32 = 25.0;
const TAB_R: f32 = 10.0;
const PANEL_INSET: f32 = 14.0;
const UNDER_TABS: f32 = 9.0;

const SIDE: f32 = 12.0;
const GEAR_GAP: f32 = 6.0;

pub fn row_height(icon: f32) -> f32 {
    icon + OVER_AND_UNDER
}

pub fn row_width(icon: f32, tabs: usize) -> f32 {
    2.0 * SIDE + GEAR_GAP + (tabs + 1) as f32 * (icon + BESIDE)
}

const INK: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabNews {
    Count(String),
    Dot,
}

impl From<crate::panels::StripIndicator> for TabNews {
    fn from(i: crate::panels::StripIndicator) -> Self {
        match i.badge {
            Some(n) => TabNews::Count(n),
            None => TabNews::Dot,
        }
    }
}

const NEWS: Rgba = Rgba(0x0A, 0x84, 0xFF, 0xFF);
const NEWS_INK: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const NEWS_H: f32 = 14.0;
const NEWS_TEXT: f32 = 9.5;
const NEWS_DOT: f32 = 3.5;

fn news_place(icon: RectF, w: f32) -> RectF {
    let cx = icon.x + icon.w / 2.0 + 4.0;
    let top = icon.y + 1.0;
    RectF { x: cx, y: top, w: w.max(NEWS_H), h: NEWS_H }
}

fn draw_news(p: &mut Painter, icon: RectF, news: &TabNews) {
    match news {
        TabNews::Count(n) => {
            let st = TextStyle { size: NEWS_TEXT, weight: 700, color: NEWS_INK, align: Align::Center, ..TextStyle::default() };
            let r = news_place(icon, p.text_width(n, &st).ceil() + 8.0);
            p.round_rect(r, NEWS_H / 2.0, NEWS);
            p.text(n, r, &st);
        }
        TabNews::Dot => {
            let r = news_place(icon, NEWS_H);
            p.circle(r.x + NEWS_DOT + 1.0, r.y + NEWS_H / 2.0, NEWS_DOT, NEWS);
        }
    }
}

fn row(full: RectF, tabs: usize, icon: f32) -> (f32, f32) {
    let n = tabs.max(1) as f32;
    let cell = icon + BESIDE;
    let step = ((full.w - 2.0 * SIDE - cell - GEAR_GAP) / n).min(cell);
    (full.x + SIDE, step)
}

const SLIDE_MS: u64 = 180;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    slot: f32,
    stretch: f32,
}

impl Marker {
    fn resting(index: usize) -> Self {
        Self { slot: index as f32, stretch: 0.0 }
    }
}

#[derive(Default)]
pub struct TabSlide {
    slide: Option<(Marker, usize, u64)>,
}

impl TabSlide {
    pub fn start(&mut self, old: usize, new: usize, now: u64) {
        let from = self.frame(now).unwrap_or_else(|| Marker::resting(old));
        self.slide = Some((from, new, now));
    }

    pub fn frame(&mut self, now: u64) -> Option<Marker> {
        let (from, to, start) = self.slide?;
        let elapsed = now.saturating_sub(start);
        if elapsed >= SLIDE_MS {
            self.slide = None;
            return None;
        }
        let t = elapsed as f32 / SLIDE_MS as f32;
        let ease = t * t * (3.0 - 2.0 * t);
        let slot = from.slot + (to as f32 - from.slot) * ease;
        let stretch = (4.0 * t * (1.0 - t)).max(from.stretch * (1.0 - ease));
        Some(Marker { slot, stretch })
    }

    pub fn running(&self) -> bool {
        self.slide.is_some()
    }
}

pub fn content_height(full: f32) -> f32 {
    full - row_height(TAB_ICON) - UNDER_TABS - PANEL_INSET
}

pub fn content_width(island: &IslandCfg) -> f32 {
    let open = SizeClass::Expanded;
    island_size_dip(island, open).0 - 2.0 * (shoulder_dip(island, open) + PANEL_INSET)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_tabs(p: &mut Painter, full: RectF, icon: f32, order: &[PanelId], news: &[Option<TabNews>], active: PanelId, marker: Option<Marker>, hits: &mut Vec<HitRegion>) -> RectF {
    let (mut x, step) = row(full, order.len(), icon);
    let (all, tall) = (row_height(icon), icon + AROUND);
    let y = full.y + (all - 1.0 - tall) / 2.0;
    let theme = p.theme.clone();
    let size = icon.min(step - 8.0);
    if let Some(at) = order.iter().position(|id| *id == active) {
        let m = marker.unwrap_or_else(|| Marker::resting(at));
        let cell = RectF { x: x + m.slot * step + 1.0, y, w: step - 2.0, h: tall };
        let own = active.colour_on(&theme);
        p.round_rect(cell, TAB_R, kit::fade(own, 0x30));
        let w = 11.0 + 10.0 * m.stretch;
        p.round_rect(RectF { x: cell.x + (cell.w - w) / 2.0, y: cell.y + cell.h - 4.0, w, h: 2.0 }, 1.0, own);
    }
    let quiet = kit::fade(theme.text, 0xBC);
    for (index, &id) in order.iter().enumerate() {
        let r = RectF { x, y, w: step, h: tall };
        let selected = id == active;
        let fresh = news.get(index).and_then(Option::as_ref).filter(|_| !selected);
        let own = id.colour_on(&theme);
        let color = if selected { own } else { kit::fade(own, 0xDC) };
        let place = if selected { RectF { y: r.y - 1.0, ..r } } else { r };
        p.line_icon(LineIcon::of(id), place, size, color);
        if !selected {
            p.light_as(RectF { x: r.x + 1.0, w: r.w - 2.0, ..r }, TAB_R);
        }
        if let Some(n) = fresh {
            draw_news(p, r, n);
        }
        hits.push(HitRegion { rect: RectF { y: full.y, h: all, ..r }, action: Action::SelectTab(id), drag: false });
        x += step;
    }
    let cell = icon + BESIDE;
    let gear = RectF { x: full.x + full.w - SIDE - cell, y, w: cell, h: tall };
    p.line_icon(LineIcon::Gear, gear, icon, quiet);
    p.light_as(RectF { x: gear.x + 1.0, w: gear.w - 2.0, ..gear }, TAB_R);
    hits.push(HitRegion { rect: RectF { y: full.y, h: all, ..gear }, action: Action::Settings, drag: false });
    kit::rule(p, full.x + SIDE, full.y + all - 1.0, full.w - 2.0 * SIDE);
    let top = full.y + all + UNDER_TABS;
    RectF { x: full.x + PANEL_INSET, y: top, w: full.w - 2.0 * PANEL_INSET, h: full.y + full.h - PANEL_INSET - top }
}

pub fn draw_edge(p: &mut Painter, full: RectF, radius: f32, shoulders: f32) {
    let c = kit::fade(p.theme.text, 0x17);
    let from = full.y + shoulders;
    p.push_clip(RectF { y: from, h: (full.h - shoulders).max(0.0), ..full });
    let above = 4.0 * radius;
    p.round_rect_stroke(RectF { y: full.y - above, h: full.h + above, ..full }, radius, 1.0, c);
    p.pop_clip();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Tab(PanelId),
    Gear,
}

impl Named {
    pub fn title(self) -> &'static str {
        match self {
            Named::Tab(id) => id.title(),
            Named::Gear => k!("Settings"),
        }
    }
}

pub fn tab_at(hits: &[HitRegion], pointer: Option<(f32, f32)>) -> Option<(Named, RectF)> {
    let (x, y) = pointer?;
    let under = hits.iter().rev().find(|h| h.rect.contains(x, y))?;
    match under.action {
        Action::SelectTab(id) => Some((Named::Tab(id), under.rect)),
        Action::Settings => Some((Named::Gear, under.rect)),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameStep {
    Keep,
    Hide,
    Wait,
    Show,
}

#[derive(Default)]
pub struct TabNames {
    over: Option<Named>,
}

impl TabNames {
    pub fn step(&mut self, over: Option<Named>, shown: bool) -> NameStep {
        if over == self.over {
            return NameStep::Keep;
        }
        self.over = over;
        match over {
            None => NameStep::Hide,
            Some(_) if shown => NameStep::Show,
            Some(_) => NameStep::Wait,
        }
    }
}

const NOTCH: i32 = 120;

#[derive(Default)]
pub struct TabWheel {
    acc: i32,
}

impl TabWheel {
    pub fn turn(&mut self, delta: i32) -> i32 {
        if delta.signum() == -self.acc.signum() {
            self.acc = 0;
        }
        self.acc += delta;
        let steps = self.acc / NOTCH;
        self.acc -= steps * NOTCH;
        steps
    }
}

pub fn step_tab(active: usize, count: usize, step: i32) -> usize {
    (active as i64 + step as i64).clamp(0, count.saturating_sub(1) as i64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tabs_news_sits_on_its_icons_top_right_inside_the_tab() {
        let full = RectF { x: 0.0, y: 0.0, w: 560.0, h: 260.0 };
        let (x, step) = row(full, 15, TAB_ICON);
        let icon = RectF { x, y: 6.5, w: step, h: TAB_ICON + AROUND };
        let one = news_place(icon, 14.0);
        assert!(one.x > icon.x + icon.w / 2.0, "right of the icon's middle");
        assert!(one.y >= 0.0 && one.y + one.h <= icon.y + icon.h, "within the row");
        assert!(one.x + one.w <= icon.x + step + 8.0, "over its own tab, not far into the next");
        let wide = news_place(icon, 22.0);
        assert_eq!((wide.x, wide.w), (one.x, 22.0), "a longer count grows to the right");
        assert_eq!(TabNews::from(crate::panels::StripIndicator { glyph: 'x', color: INK, badge: Some("3".into()) }), TabNews::Count("3".into()));
        assert_eq!(TabNews::from(crate::panels::StripIndicator { glyph: 'x', color: INK, badge: None }), TabNews::Dot);
    }

    #[test]
    fn the_marker_stretches_then_returns_to_rest() {
        let mut slide = TabSlide::default();
        slide.start(1, 5, 100);
        assert_eq!(slide.frame(100), Some(Marker::resting(1)));
        assert_eq!(slide.frame(100 + SLIDE_MS / 2), Some(Marker { slot: 3.0, stretch: 1.0 }));
        assert_eq!(slide.frame(100 + SLIDE_MS), None);
        assert!(!slide.running());
    }

    #[test]
    fn a_quick_reversal_starts_where_the_marker_is() {
        let mut slide = TabSlide::default();
        slide.start(0, 4, 0);
        let now = SLIDE_MS / 2;
        let before = slide.frame(now);
        slide.start(4, 0, now);
        assert_eq!(slide.frame(now), before);
        assert_eq!(slide.frame(now + SLIDE_MS / 2).unwrap().slot, 1.0);
    }

    #[test]
    fn a_tabs_name_waits_for_the_pointer_to_rest_and_then_follows_it() {
        let cell = |x: f32, id| HitRegion { rect: RectF { x, y: 8.0, w: 30.0, h: 32.0 }, action: Action::SelectTab(id), drag: false };
        let hits = [cell(100.0, PanelId::Music), cell(130.0, PanelId::Controls)];
        let (music, controls) = (Named::Tab(PanelId::Music), Named::Tab(PanelId::Controls));
        assert_eq!(tab_at(&hits, Some((135.0, 20.0))), Some((controls, hits[1].rect)));
        assert_eq!(tab_at(&hits, Some((135.0, 60.0))), None);
        assert_eq!(tab_at(&hits, None), None);
        let mut n = TabNames::default();
        assert_eq!(n.step(Some(music), false), NameStep::Wait);
        assert_eq!(n.step(Some(music), true), NameStep::Keep);
        assert_eq!(n.step(Some(controls), true), NameStep::Show, "a name was up: the next one at once");
        assert_eq!(n.step(Some(controls), false), NameStep::Keep);
        assert_eq!(n.step(None, false), NameStep::Hide);
        assert_eq!(n.step(Some(Named::Gear), false), NameStep::Wait);
    }

    #[test]
    fn many_tabs_move_together_and_few_dont_spread() {
        let full = RectF { x: 10.0, y: 0.0, w: 520.0, h: 260.0 };
        let cell = TAB_ICON + BESIDE;
        let (x, step) = row(full, 14, TAB_ICON);
        assert!(step > 28.0 && step < cell && x == 10.0 + SIDE);
        assert!(x + 14.0 * step + GEAR_GAP <= full.x + full.w - SIDE - cell + 0.01, "clear of the gear");
        assert_eq!(row(full, 4, TAB_ICON), (10.0 + SIDE, cell));
        assert_eq!(row(RectF { x: 0.0, y: 0.0, w: 560.0, h: 270.0 }, 13, TAB_ICON).1, cell);
    }

    #[test]
    fn one_wheel_notch_moves_one_tab_and_stops_at_the_ends() {
        let mut w = TabWheel::default();
        assert_eq!(w.turn(120), 1);
        assert_eq!(step_tab(0, 5, 1), 1);
        assert_eq!(step_tab(4, 5, 1), 4);
        assert_eq!(step_tab(0, 5, -1), 0);
        assert_eq!(step_tab(3, 5, -1), 2);
    }

    #[test]
    fn a_touchpad_swipe_moves_as_far_as_the_fingers_go() {
        let mut w = TabWheel::default();
        let moved: i32 = (0..30).map(|_| w.turn(-25)).sum();
        assert_eq!(moved, -6);
        let back: i32 = (0..10).map(|_| w.turn(25)).sum();
        assert_eq!(back, 2);
    }

    #[test]
    fn a_fast_wheel_spin_moves_one_tab_per_notch() {
        let mut w = TabWheel::default();
        let moved: i32 = (0..5).map(|_| w.turn(120)).sum();
        assert_eq!(moved, 5);
        assert_eq!(w.turn(360), 3);
        assert_eq!(w.turn(-120), -1);
        let mut w = TabWheel::default();
        let _: i32 = (0..8).map(|_| w.turn(25)).sum();
        assert_eq!(w.turn(120), 1);
    }

    #[test]
    fn a_small_nudge_moves_no_tab() {
        let mut w = TabWheel::default();
        assert_eq!(w.turn(40) + w.turn(40), 0);
    }
}
