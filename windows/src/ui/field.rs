use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use super::edit::word_start;
use super::textbox::{CTRL_A, CTRL_C, CTRL_V, CTRL_X, Clicked};
use crate::clipboard::watch::{self, Payload};
use crate::layout::RectF;
use crate::log;
use crate::ui::painter::{Painter, TextStyle};

pub const MAX_TEXT: usize = 64;
const CTRL_BACKSPACE: char = '\u{7f}';
const CARET_H: f32 = 14.0;

thread_local! {
    static BEFORE: Cell<Option<isize>> = const { Cell::new(None) };
}

#[derive(Default)]
pub struct Keyboard {
    active: bool,
    own: isize,
}

impl Keyboard {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn focus(&mut self, hwnd: HWND) {
        if self.has_keyboard() {
            return;
        }
        self.active = true;
        self.own = hwnd.0 as isize;
        let prev = unsafe { GetForegroundWindow() };
        if prev != hwnd {
            BEFORE.with(|b| b.set(Some(prev.0 as isize)));
        }
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    }

    pub fn has_keyboard(&self) -> bool {
        self.active && unsafe { GetForegroundWindow() }.0 as isize == self.own
    }

    pub fn let_go(&mut self) {
        self.active = false;
        BEFORE.with(|b| b.set(None));
    }

    pub fn hand_over(&mut self) {
        self.active = false;
    }

    pub fn release(&mut self) {
        let ours = self.has_keyboard();
        self.active = false;
        if ours && let Some(h) = BEFORE.with(Cell::take) {
            unsafe {
                let _ = SetForegroundWindow(HWND(h as *mut _));
            }
        }
    }
}

pub struct Field {
    pub text: String,
    keys: Keyboard,
    selected: bool,
    most: usize,
}

impl Default for Field {
    fn default() -> Self {
        Field::with_room(MAX_TEXT)
    }
}

impl Field {
    pub fn with_room(most: usize) -> Field {
        Field { text: String::new(), keys: Keyboard::default(), selected: false, most }
    }

    #[cfg(test)]
    pub fn typed(text: &str) -> Field {
        Field { text: text.into(), keys: Keyboard { active: true, ..Keyboard::default() }, ..Field::default() }
    }

    pub fn active(&self) -> bool {
        self.keys.active()
    }

    pub fn focus(&mut self, hwnd: HWND) {
        self.keys.focus(hwnd);
    }

    pub fn has_keyboard(&self) -> bool {
        self.keys.has_keyboard()
    }

    pub fn let_go(&mut self) {
        self.keys.let_go();
    }

    pub fn release(&mut self) {
        self.keys.release();
    }

    pub fn hand_over(&mut self) {
        self.keys.hand_over();
    }

    pub fn on_char(&mut self, c: char, hwnd: HWND) {
        let put = |t: &str| watch::write(hwnd, Payload::Text(t), false).inspect_err(|e| log::debug(&format!("copying from a field failed: {e}"))).is_ok();
        self.with_clipboard(c, || watch::read_text(hwnd), put);
    }

    fn with_clipboard(&mut self, c: char, get: impl FnOnce() -> Option<String>, put: impl FnOnce(&str) -> bool) {
        match c {
            CTRL_V => {
                if let Some(t) = get() {
                    self.paste(&t);
                }
            }
            CTRL_C | CTRL_X => {
                if self.all_selected() && put(&self.text) && c == CTRL_X {
                    self.text.clear();
                    self.selected = false;
                }
            }
            c => self.type_char(c),
        }
    }

    pub fn clicked(&self) -> Clicked {
        Clicked { selected: self.all_selected(), any: !self.text.is_empty() }
    }

    fn type_char(&mut self, c: char) {
        if c == CTRL_A {
            self.selected = !self.text.is_empty();
            return;
        }
        let was = std::mem::take(&mut self.selected);
        self.text = match c {
            '\u{8}' | CTRL_BACKSPACE if was => String::new(),
            c if was && !c.is_control() => edited("", c, self.most),
            c => edited(&self.text, c, self.most),
        };
    }

    pub fn paste(&mut self, text: &str) -> bool {
        let before = if self.all_selected() { "" } else { self.text.as_str() };
        let room = self.most.saturating_sub(before.chars().count());
        let line: String = text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(room).collect();
        if line.is_empty() {
            return false;
        }
        self.text = format!("{before}{line}");
        self.selected = false;
        true
    }

    pub fn all_selected(&self) -> bool {
        self.selected && !self.text.is_empty()
    }

    pub fn draw(&self, p: &mut Painter, r: RectF, hint: &str, size: f32) {
        let hinting = self.text.is_empty() && !self.active();
        let (text, color) = if hinting { (hint, p.theme.subtext) } else { (self.text.as_str(), p.theme.text) };
        let st = TextStyle { size, color, ..TextStyle::default() };
        let tw = p.text_width(text, &st).ceil();
        let over = if self.active() { (tw + 3.0 - r.w).max(0.0) } else { 0.0 };
        if self.active() && self.all_selected() {
            let a = p.theme.accent;
            let mark = RectF { x: r.x - 2.0, y: r.y + (r.h - CARET_H - 4.0) / 2.0, w: (tw + 4.0).min(r.w + 2.0), h: CARET_H + 4.0 };
            p.round_rect(mark, 3.0, crate::config::Rgba(a.0, a.1, a.2, 0x70));
        }
        let ltr_in_rtl = p.mirrored().is_some() && !crate::ui::painter::right_to_left(text);
        if over > 0.0 {
            p.push_clip(r);
            let shift = if ltr_in_rtl { 0.0 } else { over };
            p.text(text, RectF { x: r.x - shift, w: tw + 2.0, ..r }, &st);
            p.pop_clip();
        } else {
            p.text(text, r, &st);
        }
        if self.active() {
            let x = if ltr_in_rtl { r.x - 1.0 } else { caret_x(r.x, r.w, tw) };
            let caret = RectF { x, y: r.y + (r.h - CARET_H) / 2.0, w: 1.5, h: CARET_H };
            let c = p.theme.text;
            p.round_rect(caret, 0.75, c);
        }
    }
}

fn edited(text: &str, c: char, most: usize) -> String {
    match c {
        '\u{8}' => {
            let mut s = text.to_string();
            s.pop();
            s
        }
        CTRL_BACKSPACE => text[..word_start(text, text.len())].to_string(),
        '\u{1b}' => String::new(),
        c if c.is_control() || text.chars().count() >= most => text.to_string(),
        c => format!("{text}{c}"),
    }
}

fn caret_x(field_x: f32, field_w: f32, text_w: f32) -> f32 {
    field_x + text_w.min(field_w - 2.0) + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_sits_after_the_text_and_never_past_the_field() {
        assert_eq!(caret_x(100.0, 80.0, 0.0), 101.0);
        assert_eq!(caret_x(100.0, 80.0, 30.0), 131.0);
        assert_eq!(caret_x(100.0, 80.0, 500.0), 179.0);
    }

    #[test]
    fn typing_edits_the_text() {
        assert_eq!(edited("ab", 'c', MAX_TEXT), "abc");
        assert_eq!(edited("abc", '\u{8}', MAX_TEXT), "ab");
        assert_eq!(edited("", '\u{8}', MAX_TEXT), "");
        assert_eq!(edited("abc", '\u{1b}', MAX_TEXT), "");
        assert_eq!(edited("ab", '\r', MAX_TEXT), "ab");
        assert_eq!(edited("ab", 'é', MAX_TEXT), "abé");
        let long = "x".repeat(MAX_TEXT);
        assert_eq!(edited(&long, 'y', MAX_TEXT), long);
    }

    #[test]
    fn what_is_pasted_is_one_line_at_the_end_or_in_place_of_the_chosen() {
        let mut f = Field::typed("a ");
        assert!(f.paste(" b\r\nc\r\n"));
        assert_eq!(f.text, "a b  c");
        f.type_char(CTRL_A);
        assert!(f.paste("new") && !f.all_selected());
        assert_eq!(f.text, "new");
        assert!(!f.paste("\r\n"), "nothing to add");
    }

    #[test]
    fn a_field_takes_no_more_than_it_has_room_for() {
        let mut f = Field::with_room(100);
        assert!(f.paste(&"x".repeat(500)));
        f.type_char('y');
        assert_eq!(f.text, "x".repeat(100));
        assert!(!f.paste("z"));
        let mut usual = Field::default();
        usual.paste(&"x".repeat(500));
        assert_eq!(usual.text.len(), MAX_TEXT);
    }

    #[test]
    fn ctrl_a_selects_everything_and_the_next_key_replaces_it() {
        let mut f = Field::typed("chrome");
        f.type_char(CTRL_A);
        assert!(f.all_selected() && f.text == "chrome");
        f.type_char('x');
        assert!(!f.all_selected());
        assert_eq!(f.text, "x");
        f.type_char(CTRL_A);
        f.type_char('\u{8}');
        assert_eq!(f.text, "", "Backspace clears what is selected");
        f.type_char(CTRL_A);
        assert!(!f.all_selected());
    }

    #[test]
    fn ctrl_c_x_and_v_copy_cut_and_paste() {
        let press = |f: &mut Field, c, on: Option<&str>, works: bool| {
            let mut put = None;
            f.with_clipboard(c, || on.map(str::to_string), |t| {
                put = Some(t.to_string());
                works
            });
            put
        };
        let mut f = Field::typed("pay ");
        assert_eq!(press(&mut f, CTRL_V, Some("rent\r\n"), true), None);
        assert_eq!(f.text, "pay rent");
        press(&mut f, CTRL_V, None, true);
        assert_eq!(f.text, "pay rent", "no text to paste");
        assert_eq!((press(&mut f, CTRL_C, None, true), press(&mut f, CTRL_X, None, true)), (None, None));
        press(&mut f, CTRL_A, None, true);
        assert_eq!(press(&mut f, CTRL_C, None, true).as_deref(), Some("pay rent"));
        assert!(f.all_selected() && f.clicked() == Clicked { selected: true, any: true }, "still chosen after copying");
        assert_eq!(press(&mut f, CTRL_X, None, false).as_deref(), Some("pay rent"));
        assert_eq!(f.text, "pay rent", "not copied, so not taken away");
        press(&mut f, CTRL_X, None, true);
        assert_eq!((f.text.as_str(), f.clicked()), ("", Clicked { selected: false, any: false }));
    }

    #[test]
    fn ctrl_backspace_takes_the_last_word_away() {
        let after = |s: &str| {
            let mut f = Field::typed(s);
            f.type_char(CTRL_BACKSPACE);
            f.text
        };
        assert_eq!(after("open google chrome"), "open google ");
        assert_eq!(after("open google  "), "open ", "with the spaces after it");
        assert_eq!(after("chrome"), "");
        assert_eq!(after("été à Genève"), "été à ");
        assert_eq!(after(""), "");
        let mut f = Field::typed("two words");
        f.type_char(CTRL_A);
        f.type_char(CTRL_BACKSPACE);
        assert_eq!(f.text, "", "all of it when all is selected");
    }
}
