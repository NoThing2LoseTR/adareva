use crate::config::{BarEdge, TaskbarCfg};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Bottom,
    Top,
    Left,
    Right,
}

impl Side {
    pub fn is_vertical(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

pub fn side_from_abe(edge: u32) -> Option<Side> {
    match edge {
        0 => Some(Side::Left),
        1 => Some(Side::Top),
        2 => Some(Side::Right),
        3 => Some(Side::Bottom),
        _ => None,
    }
}

pub fn resolve_side(edge: BarEdge, windows: Option<Side>) -> Side {
    match edge {
        BarEdge::Auto => windows.unwrap_or(Side::Bottom),
        BarEdge::Bottom => Side::Bottom,
        BarEdge::Top => Side::Top,
        BarEdge::Left => Side::Left,
        BarEdge::Right => Side::Right,
    }
}

pub fn bar_rect(monitor: RectI, scale: f32, thickness_dip: f32, side: Side) -> RectI {
    let t = (thickness_dip * scale).round() as i32;
    match side {
        Side::Bottom => RectI { top: monitor.bottom - t, ..monitor },
        Side::Top => RectI { bottom: monitor.top + t, ..monitor },
        Side::Left => RectI { right: monitor.left + t, ..monitor },
        Side::Right => RectI { left: monitor.right - t, ..monitor },
    }
}

pub fn reserve_rect(monitor: RectI, scale: f32, thick_dip: f32, gap_dip: f32, side: Side) -> RectI {
    bar_rect(monitor, scale, thick_dip + 2.0 * gap_dip, side)
}

pub fn dock_rect(area: RectI, scale: f32, thick_dip: f32, gap_dip: f32, len_dip: f32, side: Side, top: bool) -> RectI {
    let px = |d: f32| (d * scale).round() as i32;
    let (t, g) = (px(thick_dip), px(gap_dip));
    let span = if side.is_vertical() { area.bottom - area.top } else { area.right - area.left };
    let len = px(len_dip).min(span);
    let a = if side.is_vertical() && top {
        area.top + g
    } else {
        (if side.is_vertical() { area.top } else { area.left }) + (span - len) / 2
    };
    match side {
        Side::Bottom => RectI { left: a, top: area.bottom - g - t, right: a + len, bottom: area.bottom - g },
        Side::Top => RectI { left: a, top: area.top + g, right: a + len, bottom: area.top + g + t },
        Side::Left => RectI { left: area.left + g, top: a, right: area.left + g + t, bottom: a + len },
        Side::Right => RectI { left: area.right - g - t, top: a, right: area.right - g, bottom: a + len },
    }
}

pub fn pointer_anchor(dock: RectI, x: i32, y: i32, vertical: bool) -> RectI {
    if vertical {
        RectI { top: y, bottom: y + 1, ..dock }
    } else {
        RectI { left: x, right: x + 1, ..dock }
    }
}

pub fn wanted_monitors(all: &[MonitorInfo], cfg: &TaskbarCfg) -> Vec<MonitorInfo> {
    let wanted: Vec<MonitorInfo> = all.iter().enumerate().filter(|(i, _)| cfg.on_screen(*i, all.len()).is_some()).map(|(_, m)| m.clone()).collect();
    if wanted.is_empty() { all.first().cloned().into_iter().collect() } else { wanted }
}

pub fn reconcile(existing: &[String], wanted: &[MonitorInfo]) -> (Vec<MonitorInfo>, Vec<String>) {
    let create = wanted.iter().filter(|m| !existing.contains(&m.id)).cloned().collect();
    let remove = existing.iter().filter(|id| !wanted.iter().any(|m| &m.id == *id)).cloned().collect();
    (create, remove)
}

pub fn flyout_rect(anchor: RectI, w: i32, h: i32, monitor: RectI, gap: i32, side: Side) -> RectI {
    let fit_x = |x: i32| x.min(monitor.right - w).max(monitor.left);
    let fit_y = |y: i32| y.min(monitor.bottom - h).max(monitor.top);
    let (left, top) = match side {
        Side::Bottom => (fit_x(anchor.right - w), (anchor.top - gap - h).max(monitor.top)),
        Side::Top => (fit_x(anchor.right - w), fit_y(anchor.bottom + gap)),
        Side::Left => (fit_x(anchor.right + gap), fit_y(anchor.bottom - h)),
        Side::Right => (fit_x(anchor.left - gap - w), fit_y(anchor.bottom - h)),
    };
    RectI { left, top, right: left + w, bottom: top + h }
}

pub fn beside(anchor: RectI, w: i32, h: i32, screen: RectI, gap: i32, side: Side) -> RectI {
    let mid = if side.is_vertical() {
        let y = (anchor.top + anchor.bottom + h) / 2;
        RectI { top: y, bottom: y, ..anchor }
    } else {
        let x = (anchor.left + anchor.right + w) / 2;
        RectI { left: x, right: x, ..anchor }
    };
    let inner = RectI { left: screen.left + gap, top: screen.top + gap, right: screen.right - gap, bottom: screen.bottom - gap };
    flyout_rect(mid, w, h, inner, gap, side)
}

pub fn clear_of(panel: RectI, area: RectI, screen: RectI, side: Side, gap: i32) -> Option<(i32, i32)> {
    let across = |a0: i32, a1: i32, b0: i32, b1: i32| a0 < b1 && b0 < a1;
    let (w, h) = (panel.right - panel.left, panel.bottom - panel.top);
    let (x, y) = (panel.left, panel.top);
    let spot = match side {
        Side::Bottom if across(panel.left, panel.right, area.left, area.right) => (x, y.min(area.top - gap - h).max(screen.top)),
        Side::Top if across(panel.left, panel.right, area.left, area.right) => (x, y.max(area.bottom + gap).min(screen.bottom - h).max(screen.top)),
        Side::Left if across(panel.top, panel.bottom, area.top, area.bottom) => (x.max(area.right + gap).min(screen.right - w).max(screen.left), y),
        Side::Right if across(panel.top, panel.bottom, area.top, area.bottom) => (x.min(area.left - gap - w).max(screen.left), y),
        _ => (x, y),
    };
    (spot != (x, y)).then_some(spot)
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_is_lifted_just_clear_of_the_dock_and_left_alone_when_clear() {
        use super::{Side, clear_of};
        use crate::layout::RectI;
        let r = |left, top, right, bottom| RectI { left, top, right, bottom };
        let search = r(0, 142, 1000, 1080);
        let screen = r(0, 0, 1920, 1080);
        assert_eq!(clear_of(search, r(0, 1010, 1920, 1080), screen, Side::Bottom, 10), Some((0, 62)));
        assert_eq!(clear_of(r(0, 62, 1000, 1000), r(0, 1010, 1920, 1080), screen, Side::Bottom, 10), None);
        assert_eq!(clear_of(search, r(1200, 1010, 1900, 1080), screen, Side::Bottom, 10), None);
        assert_eq!(clear_of(search, r(0, 0, 1920, 60), screen, Side::Top, 10), None, "below a top dock already");
        assert_eq!(clear_of(r(0, 0, 1000, 938), r(0, 0, 1920, 60), screen, Side::Top, 10), Some((0, 70)));
        assert_eq!(clear_of(search, r(0, 0, 60, 1080), screen, Side::Left, 10), Some((70, 142)));
        assert_eq!(clear_of(r(1000, 142, 1920, 1080), r(1860, 0, 1920, 1080), screen, Side::Right, 10), Some((930, 142)));

        let right = r(1860, 0, 1920, 1080);
        assert_eq!(clear_of(r(0, 0, 1920, 1080), right, screen, Side::Right, 10), None);
        assert_eq!(clear_of(r(-70, 0, 1850, 1080), right, screen, Side::Right, 10), Some((0, 0)));
        assert_eq!(clear_of(r(0, 0, 1920, 1080), r(0, 0, 60, 1080), screen, Side::Left, 10), None);
    }

    use super::*;
    use crate::config::BarMonitors;
    use crate::layout::RectI;
    use crate::monitors::MonitorInfo;

    #[test]
    fn a_dock_menu_anchors_at_the_pointer_across_the_whole_dock() {
        let dock = RectI { left: 0, top: 300, right: 60, bottom: 800 };
        assert_eq!(pointer_anchor(dock, 1830, 412, true), RectI { left: 0, top: 412, right: 60, bottom: 413 });
        let bottom = RectI { left: 500, top: 1020, right: 1400, bottom: 1080 };
        assert_eq!(pointer_anchor(bottom, 700, 1050, false), RectI { left: 700, top: 1020, right: 701, bottom: 1080 });
    }

    fn mon(id: &str, left: i32, primary: bool) -> MonitorInfo {
        MonitorInfo { id: id.into(), rect: RectI { left, top: 0, right: left + 1920, bottom: 1080 }, scale: 1.0, primary }
    }

    #[test]
    fn bar_rect_is_a_bottom_strip_scaled_by_dpi() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert_eq!(bar_rect(m, 1.25, 48.0, Side::Bottom), RectI { left: 0, top: 1020, right: 1920, bottom: 1080 });
    }

    #[test]
    fn bar_rect_hugs_the_chosen_side() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert_eq!(bar_rect(m, 1.25, 48.0, Side::Left), RectI { left: 0, top: 0, right: 60, bottom: 1080 });
        assert_eq!(bar_rect(m, 1.25, 48.0, Side::Right), RectI { left: 1860, top: 0, right: 1920, bottom: 1080 });
        assert_eq!(bar_rect(m, 1.25, 48.0, Side::Top), RectI { left: 0, top: 0, right: 1920, bottom: 60 });
    }

    #[test]
    fn auto_edge_follows_windows_and_falls_back_to_the_bottom() {
        assert_eq!(resolve_side(BarEdge::Auto, side_from_abe(0)), Side::Left);
        assert_eq!(resolve_side(BarEdge::Auto, None), Side::Bottom);
        assert_eq!(resolve_side(BarEdge::Right, Some(Side::Left)), Side::Right);
    }

    #[test]
    fn dock_floats_in_the_middle_of_its_bottom_and_at_the_top_of_its_side_when_asked() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert_eq!(dock_rect(m, 1.25, 48.0, 8.0, 400.0, Side::Bottom, true), RectI { left: 710, top: 1010, right: 1210, bottom: 1070 });
        assert_eq!(dock_rect(m, 1.25, 48.0, 8.0, 400.0, Side::Left, true), RectI { left: 10, top: 10, right: 70, bottom: 510 });
        assert_eq!(dock_rect(m, 1.25, 48.0, 8.0, 400.0, Side::Left, false), RectI { left: 10, top: 290, right: 70, bottom: 790 });
    }

    #[test]
    fn reserved_strip_is_the_dock_plus_both_gaps() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert_eq!(reserve_rect(m, 1.25, 48.0, 8.0, Side::Left), RectI { left: 0, top: 0, right: 80, bottom: 1080 });
    }

    #[test]
    fn flyout_opens_beside_a_left_bar() {
        let mon = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let anchor = RectI { left: 0, top: 900, right: 60, bottom: 1000 };
        assert_eq!(flyout_rect(anchor, 400, 300, mon, 12, Side::Left), RectI { left: 72, top: 700, right: 472, bottom: 1000 });
    }

    #[test]
    fn a_buttons_popup_is_centred_on_it_and_stays_on_screen() {
        const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let button = RectI { left: 0, top: 500, right: 45, bottom: 545 };
        let r = beside(button, 280, 200, SCREEN, 10, Side::Left);
        assert_eq!((r.left, (r.top + r.bottom) / 2), (55, 522));
        let low = RectI { top: 1030, bottom: 1075, ..button };
        assert_eq!(beside(low, 280, 200, SCREEN, 10, Side::Left).bottom, 1070);
        let below = RectI { left: 900, top: 1035, right: 945, bottom: 1080 };
        let r = beside(below, 280, 200, SCREEN, 10, Side::Bottom);
        assert_eq!((r.bottom, (r.left + r.right) / 2), (1025, 922));
    }

    #[test]
    fn primary_mode_keeps_only_the_primary_monitor() {
        let all = vec![mon("B", 1920, true), mon("A", 0, false)];
        let primary = TaskbarCfg { monitors: BarMonitors::Primary, ..TaskbarCfg::default() };
        assert_eq!(wanted_monitors(&all, &primary), vec![mon("B", 1920, true)]);
        assert_eq!(wanted_monitors(&all, &TaskbarCfg::default()), all);
        let none_primary = vec![mon("A", 0, false)];
        assert_eq!(wanted_monitors(&none_primary, &primary), none_primary);
        let on = |screens: &[&str]| TaskbarCfg { screens: screens.iter().map(|s| s.to_string()).collect(), ..TaskbarCfg::default() };
        assert_eq!(wanted_monitors(&all, &on(&["none"])), vec![mon("A", 0, false)]);
        assert_eq!(wanted_monitors(&all, &on(&["none", "none"])), vec![mon("B", 1920, true)], "never without one");
    }

    #[test]
    fn reconcile_creates_new_and_removes_unplugged_monitors() {
        let (create, remove) = reconcile(&["A".to_string(), "B".to_string()], &[mon("B", 0, true), mon("C", 1920, false)]);
        assert_eq!(create, vec![mon("C", 1920, false)]);
        assert_eq!(remove, vec!["A".to_string()]);
    }

    #[test]
    fn flyout_sits_above_its_anchor_and_stays_on_screen() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let anchor = RectI { left: 1800, top: 1032, right: 1900, bottom: 1080 };
        assert_eq!(flyout_rect(anchor, 400, 300, m, 12, Side::Bottom), RectI { left: 1500, top: 720, right: 1900, bottom: 1020 });
        let left = RectI { left: 10, top: 1032, right: 50, bottom: 1080 };
        assert_eq!(flyout_rect(left, 400, 300, m, 12, Side::Bottom).left, 0);
        let tall = flyout_rect(anchor, 400, 2000, m, 12, Side::Bottom);
        assert_eq!(tall.top, 0);
    }
}
