use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GUI_INMOVESIZE, GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect};

const FAR: i32 = 8;
const LOOSE: i32 = 3;

#[derive(Clone, Copy, Debug)]
struct Seen {
    pointer: (i32, i32),
    window: isize,
    corner: (i32, i32),
    moved: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Carried {
    No,
    Held,
    Yes,
}

#[derive(Default)]
pub struct Watch {
    start: Option<Seen>,
    carried: bool,
}

impl Watch {
    pub fn look(&mut self) -> Carried {
        self.step(seen())
    }

    fn step(&mut self, seen: Option<Seen>) -> Carried {
        let Some(now) = seen else {
            *self = Self::default();
            return Carried::No;
        };
        if self.start.is_none_or(|s| s.window != now.window) && !self.carried {
            self.start = Some(now);
        }
        let start = self.start.unwrap_or(now);
        let went = |a: (i32, i32), b: (i32, i32)| (b.0 - a.0, b.1 - a.1);
        let (pointer, corner) = (went(start.pointer, now.pointer), went(start.corner, now.corner));
        let far = pointer.0.abs().max(pointer.1.abs()) >= FAR;
        let along = (pointer.0 - corner.0).abs() <= LOOSE && (pointer.1 - corner.1).abs() <= LOOSE;
        self.carried |= far && (now.moved || along);
        match (self.carried, now.moved) {
            (true, _) => Carried::Yes,
            (_, true) => Carried::Held,
            _ => Carried::No,
        }
    }
}

fn seen() -> Option<Seen> {
    let down = [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
    if !down {
        return None;
    }
    let (mut p, mut r) = (POINT::default(), RECT::default());
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe {
        GetCursorPos(&mut p).ok()?;
        let window = GetForegroundWindow();
        GetWindowRect(window, &mut r).ok()?;
        let moved = GetGUIThreadInfo(0, &mut info).is_ok() && info.flags.contains(GUI_INMOVESIZE);
        Some(Seen { pointer: (p.x, p.y), window: window.0 as isize, corner: (r.left, r.top), moved })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pointer: (i32, i32), corner: (i32, i32), moved: bool) -> Option<Seen> {
        Some(Seen { pointer, window: 7, corner, moved })
    }

    #[test]
    fn a_window_moved_by_its_title_bar_is_carried_until_it_is_let_go() {
        let mut w = Watch::default();
        assert_eq!(w.step(None), Carried::No);
        assert_eq!(w.step(at((500, 300), (100, 290), true)), Carried::Held, "only taken hold of");
        assert_eq!(w.step(at((504, 300), (104, 290), true)), Carried::Held, "a click that trembles");
        assert_eq!(w.step(at((520, 200), (120, 190), true)), Carried::Yes);
        assert_eq!(w.step(at((500, 300), (100, 290), true)), Carried::Yes);
        assert_eq!(w.step(None), Carried::No);
        assert_eq!(w.step(at((500, 0), (0, 0), false)), Carried::No, "and it begins anew");
    }

    #[test]
    fn a_maximised_one_that_shrinks_under_the_pointer_is_carried_too() {
        let mut w = Watch::default();
        w.step(at((900, 10), (0, 0), true));
        assert_eq!(w.step(at((900, 60), (500, 50), true)), Carried::Yes);
    }

    #[test]
    fn a_window_that_moves_itself_goes_with_the_pointer() {
        let mut w = Watch::default();
        assert_eq!(w.step(at((500, 300), (100, 290), false)), Carried::No);
        assert_eq!(w.step(at((560, 200), (159, 191), false)), Carried::Yes);
        assert_eq!(w.step(at((560, 0), (159, 0), false)), Carried::Yes, "whatever holds it back");
    }

    #[test]
    fn a_file_a_slider_or_marked_text_carries_no_window() {
        let mut w = Watch::default();
        assert_eq!(w.step(at((500, 300), (100, 290), false)), Carried::No);
        for y in [250, 100, 0] {
            assert_eq!(w.step(at((500, y), (100, 290), false)), Carried::No);
        }
    }

    #[test]
    fn another_window_that_comes_to_the_front_was_not_carried_there() {
        let mut w = Watch::default();
        w.step(at((500, 300), (100, 290), false));
        let other = Some(Seen { pointer: (540, 300), window: 8, corner: (140, 290), moved: false });
        assert_eq!(w.step(other), Carried::No);
    }

    #[test]
    #[ignore = "looks at the real mouse"]
    fn what_is_carried_now() {
        let (mut w, mut last) = (Watch::default(), None);
        for _ in 0..80 {
            let now = w.look();
            if last != Some(now) {
                println!("{now:?} {:?}", seen());
                last = Some(now);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn with_no_button_down_nothing_is_carried() {
        assert_eq!(Watch::default().look(), Carried::No);
    }
}
