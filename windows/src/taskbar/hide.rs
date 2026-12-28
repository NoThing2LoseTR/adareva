use crate::config::BarHide;
use crate::layout::RectI;
use crate::monitors::{is_desktop, is_fullscreen};

use super::geometry::Side;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cover {
    #[default]
    Clear,
    Window,
    Fullscreen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    #[default]
    Out,
    Tucked,
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub rect: RectI,
    pub maximised: bool,
    pub snapped: bool,
    pub framed: bool,
    pub class: String,
}

pub fn cover_of(windows: &[Seen], screen: RectI, dock: RectI, mode: BarHide, game: bool) -> Cover {
    let fills = |w: &Seen| is_fullscreen(w.rect, screen, &w.class) && (!w.maximised || (!w.framed && w.rect == screen) || game);
    let windows = windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default();
    if windows.first().is_some_and(fills) {
        return Cover::Fullscreen;
    }
    let touches = |r: RectI| r.left < dock.right && r.right > dock.left && r.top < dock.bottom && r.bottom > dock.top;
    let wants_room = |w: &Seen| w.maximised || fills(w) || (w.snapped && touches(w.rect));
    match mode {
        BarHide::Always => Cover::Window,
        BarHide::Maximized if windows.iter().any(wants_room) => Cover::Window,
        BarHide::Maximized | BarHide::Off => Cover::Clear,
    }
}

const AWAY_LOOKS: u32 = 2;
const FLASH_LOOKS: u32 = 20;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Hiding {
    cover: Cover,
    called: bool,
    away: u32,
    hold: u32,
    panel: bool,
}

impl Hiding {
    pub fn place(&self) -> Place {
        if self.panel {
            return Place::Out;
        }
        match self.cover {
            Cover::Clear => Place::Out,
            Cover::Window | Cover::Fullscreen if self.called => Place::Out,
            Cover::Window => Place::Tucked,
            Cover::Fullscreen => Place::Gone,
        }
    }

    pub fn watching(&self) -> bool {
        self.cover != Cover::Clear && self.called && !self.panel
    }

    pub fn set_cover(self, cover: Cover, busy: bool) -> Hiding {
        if cover == self.cover {
            return self;
        }
        Hiding { cover, called: cover == Cover::Window && busy, away: 0, hold: 0, ..self }
    }

    pub fn set_panel(self, open: bool, busy: bool) -> Hiding {
        if open == self.panel {
            return self;
        }
        let called = if open { self.called } else { self.cover != Cover::Clear && busy };
        Hiding { panel: open, called, away: 0, hold: 0, ..self }
    }

    pub fn call(self) -> Hiding {
        Hiding { called: self.cover == Cover::Window || self.called, away: 0, ..self }
    }

    pub fn flash(self) -> Hiding {
        let over = self.cover == Cover::Window;
        Hiding { hold: if over { FLASH_LOOKS } else { 0 }, ..self.call() }
    }

    pub fn look(self, busy: bool) -> Hiding {
        let away = if busy || self.hold > 0 { 0 } else { self.away + 1 };
        Hiding { away, hold: self.hold.saturating_sub(1), called: self.called && away < AWAY_LOOKS, ..self }
    }
}

pub fn keep_open_strip(dock: RectI, screen: RectI, minimum: i32, side: Side) -> RectI {
    let gap = match side {
        Side::Bottom => screen.bottom - dock.bottom,
        Side::Top => dock.top - screen.top,
        Side::Left => dock.left - screen.left,
        Side::Right => screen.right - dock.right,
    };
    strip_rect(dock, screen, minimum.max(gap), side)
}

pub fn strip_rect(dock: RectI, screen: RectI, t: i32, side: Side) -> RectI {
    match side {
        Side::Left => RectI { left: screen.left, right: screen.left + t, ..dock },
        Side::Right => RectI { left: screen.right - t, right: screen.right, ..dock },
        Side::Top => RectI { top: screen.top, bottom: screen.top + t, ..dock },
        Side::Bottom => RectI { top: screen.bottom - t, ..screen },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    const DOCK: RectI = RectI { left: 0, top: 310, right: 50, bottom: 770 };

    fn win(rect: RectI, maximised: bool, snapped: bool) -> Seen {
        Seen { rect, maximised, snapped, framed: true, class: "App".into() }
    }

    fn cover(windows: &[Seen], mode: BarHide) -> Cover {
        cover_of(windows, SCREEN, DOCK, mode, false)
    }

    #[test]
    fn a_game_windows_says_holds_the_screen_removes_the_dock_even_with_a_frame() {
        let game = win(SCREEN, true, false);
        assert_eq!(cover_of(&[game.clone()], SCREEN, DOCK, BarHide::Maximized, false), Cover::Window);
        assert_eq!(cover_of(&[game.clone()], SCREEN, DOCK, BarHide::Maximized, true), Cover::Fullscreen);
        assert_eq!(cover_of(&[game], SCREEN, DOCK, BarHide::Off, true), Cover::Fullscreen);
        let small = win(RectI { left: 100, top: 100, right: 800, bottom: 600 }, false, false);
        assert_eq!(cover_of(&[small], SCREEN, DOCK, BarHide::Off, true), Cover::Clear);
    }

    #[test]
    fn a_maximised_window_covers_the_dock_even_behind_a_small_one() {
        let max = win(RectI { left: -8, top: -8, right: 1928, bottom: 1088 }, true, false);
        let small = win(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false, false);
        assert_eq!(cover(&[small.clone()], BarHide::Maximized), Cover::Clear);
        assert_eq!(cover(&[small, max.clone()], BarHide::Maximized), Cover::Window);
        assert_eq!(cover(&[max], BarHide::Off), Cover::Clear);
    }

    #[test]
    fn a_borderless_game_maximised_to_exactly_the_screen_removes_the_dock_in_every_mode() {
        let game = Seen { framed: false, ..win(SCREEN, true, false) };
        for mode in [BarHide::Off, BarHide::Maximized, BarHide::Always] {
            assert_eq!(cover(&[game.clone()], mode), Cover::Fullscreen, "{mode:?}");
        }
    }

    #[test]
    fn an_app_drawing_its_own_title_bar_maximised_over_a_tucked_dock_only_wants_room() {
        let code = win(SCREEN, true, false);
        assert_eq!(cover(&[code.clone()], BarHide::Maximized), Cover::Window);
        assert_eq!(cover(&[code], BarHide::Off), Cover::Clear);
    }

    #[test]
    fn a_window_snapped_over_the_dock_covers_it_and_one_beside_it_does_not() {
        let left = win(RectI { left: 0, top: 0, right: 960, bottom: 1080 }, false, true);
        let right = win(RectI { left: 960, top: 0, right: 1920, bottom: 1080 }, false, true);
        assert_eq!(cover(&[left], BarHide::Maximized), Cover::Window);
        assert_eq!(cover(&[right], BarHide::Maximized), Cover::Clear);
    }

    #[test]
    fn a_fullscreen_app_in_front_removes_the_dock_in_every_mode() {
        let full = win(SCREEN, false, false);
        let small = win(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false, false);
        for mode in [BarHide::Off, BarHide::Maximized, BarHide::Always] {
            assert_eq!(cover(&[full.clone(), small.clone()], mode), Cover::Fullscreen);
        }
        assert_eq!(cover(&[small.clone(), full.clone()], BarHide::Off), Cover::Clear);
        assert_eq!(cover(&[small, full], BarHide::Maximized), Cover::Window);
    }

    #[test]
    fn always_covers_an_empty_screen() {
        assert_eq!(cover(&[], BarHide::Always), Cover::Window);
        assert_eq!(cover(&[], BarHide::Maximized), Cover::Clear);
    }

    #[test]
    fn a_covered_dock_tucks_comes_when_called_and_goes_once_left() {
        let h = Hiding::default();
        assert_eq!(h.place(), Place::Out);
        let h = h.set_cover(Cover::Window, false);
        assert_eq!((h.place(), h.watching()), (Place::Tucked, false));
        let h = h.call();
        assert_eq!((h.place(), h.watching()), (Place::Out, true));
        let h = h.look(false).look(true).look(false);
        assert_eq!(h.place(), Place::Out);
        let h = h.look(false);
        assert_eq!((h.place(), h.watching()), (Place::Tucked, false));
        let h = h.call().set_cover(Cover::Clear, false);
        assert_eq!((h.place(), h.watching()), (Place::Out, false));
    }

    #[test]
    fn crossing_the_bottom_gap_never_hides_an_open_dock_while_moving() {
        let out = Hiding::default().set_cover(Cover::Window, false).call();
        for (screen, gap) in [
            (RectI { left: -2560, top: 0, right: 0, bottom: 1440 }, 6),
            (RectI { left: 2560, top: -154, right: 6400, bottom: 2006 }, 9),
        ] {
            let dock = RectI { left: screen.left + 400, top: screen.bottom - gap - 99, right: screen.right - 400, bottom: screen.bottom - gap };
            let strip = keep_open_strip(dock, screen, 2, Side::Bottom);
            let called = strip_rect(dock, screen, 2, Side::Bottom);
            assert_eq!(called.height(), 2);
            assert!(!called.contains(dock.left, dock.bottom));
            for x in [screen.left, dock.left, dock.right, screen.right - 1] {
                for y in dock.bottom..screen.bottom {
                    assert_eq!(out.look(strip.contains(x, y)).look(strip.contains(x, y)).place(), Place::Out);
                }
            }
            for (x, y) in [(screen.left - 1, dock.bottom), (screen.right, dock.bottom), (dock.left, screen.bottom), (screen.left, dock.bottom - 1)] {
                assert_eq!(out.look(strip.contains(x, y)).look(strip.contains(x, y)).place(), Place::Tucked);
            }
        }
    }

    #[test]
    fn the_gap_respects_side_dock_ends_and_flush_docks_keep_their_edge() {
        let left = RectI { left: 8, right: 58, ..DOCK };
        let right = RectI { left: 1862, right: 1912, ..DOCK };
        let top = RectI { left: 500, top: 8, right: 1000, bottom: 58 };
        assert_eq!(keep_open_strip(left, SCREEN, 2, Side::Left), RectI { left: 0, right: 8, ..left });
        assert_eq!(keep_open_strip(right, SCREEN, 2, Side::Right), RectI { left: 1912, right: 1920, ..right });
        assert_eq!(keep_open_strip(top, SCREEN, 2, Side::Top), RectI { top: 0, bottom: 8, ..top });
        assert_eq!(keep_open_strip(DOCK, SCREEN, 2, Side::Left), strip_rect(DOCK, SCREEN, 2, Side::Left));
    }

    #[test]
    fn a_dock_in_use_stays_until_it_is_left_and_window_events_do_not_hurry_it() {
        let h = Hiding::default().set_cover(Cover::Window, true);
        assert_eq!((h.place(), h.watching()), (Place::Out, true));
        assert_eq!(h.set_cover(Cover::Window, false), h);
    }

    #[test]
    fn nothing_behind_the_lifted_desktop_hides_the_dock() {
        let desktop = Seen { class: "WorkerW".into(), ..win(SCREEN, false, false) };
        let game = win(SCREEN, false, false);
        assert_eq!(cover(&[desktop.clone(), game.clone()], BarHide::Maximized), Cover::Clear);
        assert_eq!(cover(&[game, desktop], BarHide::Maximized), Cover::Fullscreen);
    }

    #[test]
    fn a_fullscreen_app_cannot_be_interrupted() {
        let h = Hiding::default().set_cover(Cover::Fullscreen, true);
        assert_eq!((h.place(), h.call().place()), (Place::Gone, Place::Gone));
        assert_eq!(h.set_cover(Cover::Window, false).place(), Place::Tucked);
    }

    #[test]
    fn a_flashing_app_brings_a_tucked_dock_out_for_a_moment() {
        let h = Hiding::default().set_cover(Cover::Window, false).flash();
        assert_eq!((h.place(), h.watching()), (Place::Out, true));
        let held = (0..FLASH_LOOKS).fold(h, |h, _| h.look(false));
        assert_eq!(held.place(), Place::Out);
        assert_eq!((0..AWAY_LOOKS).fold(held, |h, _| h.look(false)).place(), Place::Tucked);
        assert_eq!((0..FLASH_LOOKS * 2).fold(h, |h, _| h.look(true)).place(), Place::Out);
    }

    #[test]
    fn a_flashing_app_never_brings_the_dock_over_a_game_nor_moves_one_that_is_out() {
        let game = Hiding::default().set_cover(Cover::Fullscreen, false);
        assert_eq!(game.flash().place(), Place::Gone);
        assert_eq!(game.flash().set_cover(Cover::Window, false).place(), Place::Tucked);
        let out = Hiding::default().flash();
        assert_eq!((out.place(), out.watching()), (Place::Out, false));
    }

    #[test]
    fn start_or_search_brings_the_dock_out_even_over_a_game() {
        for cover in [Cover::Window, Cover::Fullscreen] {
            let h = Hiding::default().set_cover(cover, false);
            assert_ne!(h.place(), Place::Out, "{cover:?}");
            let open = h.set_panel(true, false);
            assert_eq!(open.place(), Place::Out, "{cover:?}");
            assert_eq!(open.set_cover(Cover::Window, false).place(), Place::Out, "{cover:?}");
            assert_eq!(open.set_panel(false, false).place(), h.place(), "{cover:?}");
        }
    }

    #[test]
    fn closing_start_with_the_pointer_on_the_dock_keeps_it_out_over_a_window() {
        let h = Hiding::default().set_cover(Cover::Window, false).set_panel(true, false);
        let closed = h.set_panel(false, true);
        assert_eq!((closed.place(), closed.watching()), (Place::Out, true));
    }

    #[test]
    fn closing_start_with_the_dock_in_use_keeps_it_out_over_a_game_until_it_is_left() {
        let start = Hiding::default().set_cover(Cover::Fullscreen, false).set_panel(true, false);
        let menu = start.set_panel(false, true);
        assert_eq!((menu.place(), menu.watching()), (Place::Out, true));
        assert_eq!(menu.set_cover(Cover::Fullscreen, true).look(true).place(), Place::Out);
        assert_eq!(menu.flash().place(), Place::Out);
        let left = (0..AWAY_LOOKS).fold(menu, |h, _| h.look(false));
        assert_eq!((left.place(), left.watching()), (Place::Gone, false));
        assert_eq!(left.call().place(), Place::Gone);
    }

    #[test]
    fn the_strip_lies_on_the_screen_edge_beside_the_dock() {
        assert_eq!(strip_rect(DOCK, SCREEN, 2, Side::Left), RectI { right: 2, ..DOCK });
        let right = RectI { left: 1860, top: 310, right: 1910, bottom: 770 };
        assert_eq!(strip_rect(right, SCREEN, 2, Side::Right), RectI { left: 1918, right: 1920, ..right });
        let bottom = RectI { left: 700, top: 1030, right: 1200, bottom: 1080 };
        assert_eq!(strip_rect(bottom, SCREEN, 2, Side::Bottom), RectI { top: 1078, ..SCREEN });
        let top = RectI { left: 700, top: 0, right: 1200, bottom: 50 };
        assert_eq!(strip_rect(top, SCREEN, 2, Side::Top), RectI { bottom: 2, ..top });
    }
}
