use crate::config::{Dodge, Idle, IslandCfg, OpenOn};
use crate::layout::{RectI, SizeClass};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Presence {
    Hidden,
    FullscreenClock,
    Slim,
    Normal,
}

impl Presence {
    pub fn blocks_island(self) -> bool {
        matches!(self, Presence::Hidden | Presence::FullscreenClock)
    }
}

pub fn presence(fullscreen: bool, maximized: bool, cfg: &IslandCfg) -> Presence {
    if fullscreen {
        if cfg.fullscreen_clock {
            return Presence::FullscreenClock;
        }
        if cfg.hide_in_fullscreen {
            return Presence::Hidden;
        }
    }
    if (fullscreen || (maximized && !cfg.reserve)) && cfg.dodge == Dodge::Slim {
        return Presence::Slim;
    }
    Presence::Normal
}

pub fn out_of_the_way(presence: Presence, carried: bool) -> Presence {
    if carried && presence == Presence::Normal { Presence::Slim } else { presence }
}

pub fn rest_size(presence: Presence, live: bool, idle: Idle, music_line: bool, music_title: bool) -> SizeClass {
    if presence == Presence::FullscreenClock {
        return SizeClass::Idle;
    }
    match (presence, live, idle) {
        (Presence::Slim, _, _) | (_, false, Idle::Line | Idle::Hidden) => SizeClass::Slim,
        (_, true, _) if music_line => SizeClass::Slim,
        (_, true, _) if music_title => SizeClass::Music,
        (_, false, Idle::Clock) => SizeClass::Idle,
        _ => SizeClass::Collapsed,
    }
}

pub fn unseen(size: SizeClass, live: bool, idle: Idle) -> bool {
    size == SizeClass::Slim && !live && idle == Idle::Hidden
}

pub fn opens_on_hover(open_on: OpenOn) -> bool {
    open_on == OpenOn::Hover
}

pub fn closed_click_through(open_on: OpenOn, has_popup: bool, idle_hidden: bool) -> bool {
    idle_hidden || (!has_popup && opens_on_hover(open_on))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToggleDecision {
    Expand,
    Collapse,
    Ignore,
}

pub fn toggle_action(is_open: bool, paused: bool) -> ToggleDecision {
    if paused {
        ToggleDecision::Ignore
    } else if is_open {
        ToggleDecision::Collapse
    } else {
        ToggleDecision::Expand
    }
}

#[derive(Default)]
pub struct HoverDwell {
    since: Option<u64>,
    fired: bool,
    blocked: bool,
}

impl HoverDwell {
    pub fn update(&mut self, inside: bool, now_ms: u64, delay_ms: u32) -> bool {
        if !inside {
            *self = Self::default();
            return false;
        }
        if self.blocked {
            return false;
        }
        let since = *self.since.get_or_insert(now_ms);
        if !self.fired && now_ms - since >= delay_ms as u64 {
            self.fired = true;
            return true;
        }
        false
    }

    pub fn block_until_leave(&mut self) {
        self.blocked = true;
    }
}

pub fn hover_zone(window: RectI, monitor_top: i32) -> RectI {
    RectI { top: monitor_top.min(window.top), ..window }
}

pub fn catch_zone(island: RectI, area_top: i32, monitor_top: i32, clear: i32, catch: i32) -> RectI {
    if area_top <= monitor_top {
        return island;
    }
    RectI { top: area_top - clear, bottom: island.bottom.max(area_top + catch), ..island }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_a_bar_the_closed_island_catches_the_pointer_in_a_taller_strip() {
        let line = RectI { left: 900, top: 53, right: 1020, bottom: 57 };
        assert_eq!(catch_zone(line, 0, 0, 5, 35), line);
        assert_eq!(catch_zone(line, 53, 0, 5, 35), RectI { top: 48, bottom: 88, ..line });
        let tall = RectI { bottom: 120, ..line };
        assert_eq!(catch_zone(tall, 53, 0, 5, 35), RectI { top: 48, ..tall });
    }

    fn cfg(hide: bool, dodge: Dodge) -> IslandCfg {
        IslandCfg { hide_in_fullscreen: hide, dodge, ..IslandCfg::default() }
    }

    #[test]
    fn fullscreen_hides_when_enabled() {
        assert_eq!(presence(true, false, &cfg(true, Dodge::Slim)), Presence::Hidden);
    }

    #[test]
    fn fullscreen_clock_keeps_the_clock_pill_even_when_hidden_in_fullscreen() {
        let c = IslandCfg { hide_in_fullscreen: true, fullscreen_clock: true, dodge: Dodge::Slim, ..IslandCfg::default() };
        assert_eq!(presence(true, false, &c), Presence::FullscreenClock);
        assert_eq!(rest_size(Presence::FullscreenClock, true, Idle::Hidden, true, true), SizeClass::Idle);
        assert!(Presence::FullscreenClock.blocks_island());
        assert!(Presence::Hidden.blocks_island());
        assert!(!Presence::Slim.blocks_island());
        assert!(!Presence::Normal.blocks_island());
    }

    #[test]
    fn fullscreen_without_hide_falls_back_to_dodge() {
        assert_eq!(presence(true, false, &cfg(false, Dodge::Slim)), Presence::Slim);
        assert_eq!(presence(true, false, &cfg(false, Dodge::Off)), Presence::Normal);
    }

    #[test]
    fn a_window_that_is_carried_about_makes_it_a_line() {
        assert_eq!(out_of_the_way(Presence::Normal, true), Presence::Slim);
        assert_eq!(out_of_the_way(Presence::Normal, false), Presence::Normal);
        for p in [Presence::Hidden, Presence::FullscreenClock, Presence::Slim] {
            assert_eq!(out_of_the_way(p, true), p);
        }
        assert_eq!(rest_size(Presence::Slim, true, Idle::Clock, false, true), SizeClass::Slim);
    }

    #[test]
    fn windows_that_begin_below_the_island_dont_make_it_a_line() {
        let room = IslandCfg { reserve: true, ..cfg(false, Dodge::Slim) };
        assert_eq!(presence(false, true, &room), Presence::Normal);
        assert_eq!(presence(true, true, &room), Presence::Slim, "fullscreen covers its strip too");
        assert_eq!(presence(false, true, &cfg(false, Dodge::Slim)), Presence::Slim);
    }

    #[test]
    fn with_nothing_going_on_the_empty_pill_goes() {
        assert_eq!(rest_size(Presence::Normal, false, Idle::Clock, false, false), SizeClass::Idle);
        assert_eq!(rest_size(Presence::Normal, false, Idle::Line, false, false), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, false, Idle::Pill, false, false), SizeClass::Collapsed);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Line, false, false), SizeClass::Collapsed);
        assert_eq!(rest_size(Presence::Slim, true, Idle::Clock, false, false), SizeClass::Slim);
    }

    #[test]
    fn hidden_leaves_nothing_on_the_screen_while_nothing_plays() {
        let seen = |presence, live, music_line| !unseen(rest_size(presence, live, Idle::Hidden, music_line, false), live, Idle::Hidden);
        assert!(!seen(Presence::Normal, false, false));
        assert!(!seen(Presence::Slim, false, false), "over a maximised window too");
        assert!(seen(Presence::Normal, true, false));
        assert!(seen(Presence::Slim, true, false), "the thin line over a maximised window");
        assert!(seen(Presence::Normal, true, true), "the thin line while music plays");
        assert!(!unseen(SizeClass::Expanded, false, Idle::Hidden) && !unseen(SizeClass::Popup, false, Idle::Hidden));
        assert!(!unseen(SizeClass::Slim, false, Idle::Line));
    }

    #[test]
    fn music_can_keep_the_thin_line() {
        assert_eq!(rest_size(Presence::Normal, true, Idle::Line, true, false), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Clock, true, false), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, false, Idle::Clock, true, false), SizeClass::Idle);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Line, false, false), SizeClass::Collapsed);
    }

    #[test]
    fn music_can_show_its_title_on_a_wider_closed_island() {
        assert_eq!(rest_size(Presence::Normal, true, Idle::Clock, false, true), SizeClass::Music);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Pill, false, true), SizeClass::Music);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Clock, true, true), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, false, Idle::Pill, false, true), SizeClass::Collapsed);
        assert_eq!(rest_size(Presence::Slim, true, Idle::Clock, false, true), SizeClass::Slim);
    }

    #[test]
    fn maximized_goes_slim_unless_dodge_off() {
        assert_eq!(presence(false, true, &cfg(true, Dodge::Slim)), Presence::Slim);
        assert_eq!(presence(false, true, &cfg(true, Dodge::Off)), Presence::Normal);
        assert_eq!(presence(false, false, &cfg(true, Dodge::Slim)), Presence::Normal);
    }

    #[test]
    fn pointing_at_the_island_only_opens_it_in_hover_mode() {
        assert!(opens_on_hover(OpenOn::Hover));
        assert!(!opens_on_hover(OpenOn::Click));
    }

    #[test]
    fn only_a_visible_click_target_takes_clicks() {
        for (mode, popup, through) in [
            (OpenOn::Hover, false, true),
            (OpenOn::Hover, true, false),
            (OpenOn::Click, false, false),
            (OpenOn::Click, true, false),
        ] {
            assert_eq!(closed_click_through(mode, popup, false), through);
            assert!(closed_click_through(mode, popup, true), "hidden or paused");
        }
    }

    #[test]
    fn the_key_opens_or_closes_the_island_unless_paused() {
        assert_eq!(toggle_action(false, false), ToggleDecision::Expand);
        assert_eq!(toggle_action(true, false), ToggleDecision::Collapse);
        assert_eq!(toggle_action(false, true), ToggleDecision::Ignore);
        assert_eq!(toggle_action(true, true), ToggleDecision::Ignore);
    }

    #[test]
    fn dwell_fires_once_after_delay_and_resets_on_leave() {
        let mut d = HoverDwell::default();
        assert!(!d.update(true, 1000, 250));
        assert!(!d.update(true, 1200, 250));
        assert!(d.update(true, 1250, 250));
        assert!(!d.update(true, 1400, 250), "fires once per stay");
        assert!(!d.update(false, 1500, 250));
        assert!(!d.update(true, 1600, 250));
        assert!(d.update(true, 1850, 250));
    }

    #[test]
    fn blocked_dwell_needs_a_leave_before_firing_again() {
        let mut d = HoverDwell::default();
        d.block_until_leave();
        assert!(!d.update(true, 0, 0));
        assert!(!d.update(true, 1000, 250), "still blocked while the pointer never left");
        assert!(!d.update(false, 1100, 250));
        assert!(!d.update(true, 1200, 250));
        assert!(d.update(true, 1450, 250));
    }

    #[test]
    fn hover_zone_reaches_the_monitor_top() {
        let w = RectI { left: 600, top: 10, right: 1300, bottom: 335 };
        let z = hover_zone(w, 0);
        assert_eq!(z, RectI { left: 600, top: 0, right: 1300, bottom: 335 });
        assert!(z.contains(900, 3), "pointer on the slim line counts as inside the open island");
    }

    #[test]
    fn zero_delay_fires_immediately() {
        let mut d = HoverDwell::default();
        assert!(d.update(true, 5, 0));
    }
}
