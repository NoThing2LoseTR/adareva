use std::path::PathBuf;

use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use super::{MOST, Note, tidied};
use crate::clipboard::panel::{clear_confirmed, now_unix_ms, relative_time, tick_ms};
use crate::config::{Rgba, data_dir};
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit::{self, CAPTION_H, PAD, ROW_R, fade};
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::textbox::{Clicked, TextBox};

const HEAD_H: f32 = 28.0;
const ROW_H: f32 = 30.0;
const TWO_LINES_H: f32 = 42.0;
const ROW_GAP: f32 = 3.0;
const TEXT: f32 = 13.5;
const WHEEL_STEP: f32 = 33.0;
const SAVE_MS: u64 = 1000;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum NoteAction {
    New,
    Open(usize),
    List,
    Delete,
}

#[derive(Default)]
pub struct NotesPanel {
    notes: Vec<Note>,
    open: usize,
    writing: bool,
    text: TextBox,
    file: Option<PathBuf>,
    dirty: bool,
    saved_at: u64,
    saver: kept::Saver,
    delete_armed: Option<u64>,
    scroll: f32,
    list: RectF,
    over_list: bool,
}

impl NotesPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn load(&mut self, file: PathBuf) {
        self.notes = tidied(&kept::load::<Vec<Note>>(&file));
        self.file = Some(file);
        self.open_note(0);
    }

    fn open_note(&mut self, i: usize) {
        if self.notes.is_empty() {
            self.notes.push(Note { text: String::new(), at_ms: now_unix_ms() });
        }
        self.open = i.min(self.notes.len() - 1);
        self.text.set(&self.notes[self.open].text);
        self.delete_armed = None;
    }

    fn written(&mut self) {
        let Some(n) = self.notes.get_mut(self.open) else { return };
        if n.text != self.text.text() {
            *n = Note { text: self.text.text().to_string(), at_ms: now_unix_ms() };
            self.dirty = true;
        }
    }

    fn save(&mut self, at_once: bool) {
        let last = if at_once { self.saver.wait() } else { self.saver.result() };
        self.saved(last);
        if !self.dirty || (!at_once && (self.saver.busy() || tick_ms().saturating_sub(self.saved_at) < SAVE_MS)) {
            return;
        }
        let Some(file) = self.file.clone() else { return };
        self.saved_at = tick_ms();
        self.dirty = false;
        let notes = self.notes.clone();
        let save = move || kept::save(&file, &tidied(&notes));
        let begun = if at_once { save() } else { self.saver.start(save) };
        self.saved(begun);
    }

    fn saved(&mut self, how: std::io::Result<()>) {
        if let Err(e) = how {
            self.dirty = true;
            log::debug(&format!("keeping the notes failed: {e}"));
        }
    }

    fn unsaved(&self) -> bool {
        self.dirty || self.saver.busy()
    }

    fn new_note(&mut self) {
        if self.notes.iter().filter(|n| !n.is_blank()).count() >= MOST {
            return;
        }
        self.notes.retain(|n| !n.is_blank());
        self.notes.insert(0, Note { text: String::new(), at_ms: now_unix_ms() });
        self.scroll = 0.0;
        self.open_note(0);
        self.writing = true;
    }

    fn close_note(&mut self) {
        self.text.keys.release();
        self.save(true);
        self.writing = false;
        self.notes = tidied(&self.notes);
        self.open_note(0);
    }

    fn delete(&mut self) {
        if !clear_confirmed(self.delete_armed, tick_ms()) {
            self.delete_armed = Some(tick_ms());
            return;
        }
        self.notes.remove(self.open);
        self.dirty = true;
        self.open_note(self.open);
        self.close_note();
    }

    fn draw_list(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let written: Vec<usize> = (0..self.notes.len()).filter(|i| !self.notes[*i].is_blank()).collect();
        let head = RectF { y: r.y - 6.0, h: HEAD_H, ..r };
        let full = written.len() >= MOST;
        let words = if full { tr("No more fit") } else { tr("New note") };
        let new = RectF { x: r.x + r.w - kit::button_w(p, true, words), w: kit::button_w(p, true, words), y: head.y + 1.0, h: HEAD_H - 2.0 };
        let title = if written.is_empty() { tr("Notes").to_string() } else { format!("{} \u{00B7} {}", tr("Notes"), written.len()) };
        kit::icon_caption(p, RectF { w: new.x - r.x - 8.0, h: CAPTION_H, ..r }, LineIcon::Notes, &title);
        kit::button(p, new, Some(LineIcon::Plus), words);
        hits.push(HitRegion { rect: new, action: Action::Note(NoteAction::New), drag: false });

        let top = head.y + HEAD_H + 6.0;
        let list = RectF { y: top, h: r.y + r.h - top + 4.0, ..r };
        self.list = list;
        if written.is_empty() {
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Write something down…"), list, &st);
            hits.push(HitRegion { rect: list, action: Action::Note(NoteAction::New), drag: false });
            return;
        }
        let seconds: Vec<Option<&str>> = written.iter().map(|i| self.notes[*i].second()).collect();
        let heights: Vec<f32> = seconds.iter().map(|s| if s.is_some() { TWO_LINES_H } else { ROW_H }).collect();
        let (tops, all) = kit::tops(&heights, ROW_GAP);
        self.scroll = self.scroll.min(all - list.h).max(0.0);
        crate::ui::scroll::report(RectF { w: list.w + 9.0, ..list }, self.scroll, all, false, WHEEL_STEP);
        p.push_clip(list);
        let now = now_unix_ms();
        for (((i, second), top), h) in written.iter().zip(&seconds).zip(&tops).zip(&heights) {
            let row = RectF { y: list.y + top - self.scroll, h: *h, ..list };
            if row.y + row.h <= list.y || row.y >= list.y + list.h {
                continue;
            }
            let n = &self.notes[*i];
            p.round_rect(row, ROW_R, fade(theme.text, kit::ROW_FILL));
            let first = RectF { x: row.x + 10.0, y: if second.is_some() { row.y + 4.0 } else { row.y }, w: row.w - 18.0, h: if second.is_some() { 18.0 } else { row.h } };
            let small = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            let ago = relative_time(now, n.at_ms);
            let ago_w = p.text_width(&ago, &small).ceil() + 1.0;
            p.text(&ago, first, &TextStyle { align: Align::Right, ..small });
            p.text(n.title(), RectF { w: first.w - ago_w - 8.0, ..first }, &TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() });
            if let Some(s) = second {
                p.text(s, RectF { y: row.y + 21.0, h: 16.0, ..first }, &TextStyle { size: 11.5, ..small });
            }
            let top = row.y.max(list.y);
            let seen = RectF { y: top, h: (row.y + row.h).min(list.y + list.h) - top, ..row };
            hits.push(HitRegion { rect: seen, action: Action::Note(NoteAction::Open(*i)), drag: false });
        }
        p.pop_clip();
    }

    fn draw_note(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { y: r.y - 6.0, h: HEAD_H, ..r };
        let name = tr("Notes");
        let back = RectF { x: r.x - 6.0, w: 30.0 + kit::caption_w(p, name) + 8.0, ..head };
        p.line_icon(LineIcon::Back, RectF { w: 28.0, ..back }, 16.0, theme.text);
        kit::caption(p, RectF { x: back.x + 30.0, w: back.w - 30.0, ..back }, name);
        p.light_as(back, ROW_R);
        hits.push(HitRegion { rect: back, action: Action::Note(NoteAction::List), drag: false });

        let field = RectF { y: head.y + HEAD_H + 6.0, h: r.y + r.h - head.y - HEAD_H - 6.0 + 4.0, ..r };
        kit::field(p, field, self.text.keys.active());
        self.text.draw(p, RectF { x: field.x + 10.0, y: field.y + 8.0, w: field.w - 20.0, h: field.h - 14.0 }, tr("Write something down…"), TEXT);
        let Some(n) = self.notes.get(self.open).filter(|n| !n.is_blank()) else { return };
        let small = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        let right = r.x + r.w + 4.0;
        let from = back.x + back.w + 4.0;
        let bin = if clear_confirmed(self.delete_armed, tick_ms()) {
            let words = tr("Delete it?");
            let st = TextStyle { size: 12.0, weight: 600, color: DANGER, align: Align::Center, ..TextStyle::default() };
            let w = p.text_width(words, &st).ceil() + 20.0;
            let b = RectF { x: right - w - 4.0, y: head.y + 1.0, w, h: HEAD_H - 2.0 };
            p.round_rect(b, kit::BUTTON_R, fade(DANGER, 0x33));
            p.text(words, b, &st);
            b
        } else {
            let b = RectF { x: right - 28.0, w: 28.0, ..head };
            kit::icon_button(p, b, LineIcon::Trash, 16.0, theme.text);
            b
        };
        hits.push(HitRegion { rect: bin, action: Action::Note(NoteAction::Delete), drag: false });
        let now = now_unix_ms();
        let words = if now - n.at_ms < 60_000 { tr("Saved just now").to_string() } else { trf("Saved {} ago", &[&relative_time(now, n.at_ms)]) };
        p.text(if self.dirty { "…" } else { &words }, RectF { x: from, w: bin.x - from - 6.0, ..head }, &small);
    }
}

impl Panel for NotesPanel {
    fn id(&self) -> PanelId {
        PanelId::Notes
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        if self.file.is_none() {
            self.load(data_dir().join("notes.json"));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.text.keys.release();
        self.written();
        self.save(true);
        let same = self.notes.get(self.open).cloned();
        self.notes = tidied(&self.notes);
        self.open = same.and_then(|s| self.notes.iter().position(|n| *n == s)).unwrap_or(0);
        self.open_note(self.open);
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.save(false);
        self.delete_armed = self.delete_armed.filter(|t| clear_confirmed(Some(*t), tick_ms()));
        kit::card(p, area);
        if self.writing {
            self.draw_note(p, area.inset(PAD), hits);
        } else {
            self.draw_list(p, area.inset(PAD), hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Note(a) = a else { return false };
        self.written();
        match a {
            NoteAction::New => {
                self.new_note();
                self.text.keys.focus(ctx.hwnd);
            }
            NoteAction::Open(i) => {
                self.open_note(*i);
                self.writing = true;
                self.text.keys.focus(ctx.hwnd);
            }
            NoteAction::List => self.close_note(),
            NoteAction::Delete => self.delete(),
        }
        true
    }

    fn on_event(&mut self, _e: &AppEvent, _ctx: &mut Ctx) -> bool {
        false
    }

    fn tick_ms(&self) -> Option<u32> {
        (self.unsaved() || self.delete_armed.is_some()).then_some(500)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.text.keys.active() {
            return false;
        }
        if c == '\u{1b}' {
            self.close_note();
            return true;
        }
        self.text.on_char(c, ctx.hwnd);
        self.written();
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        let meant = self.text.keys.active() && self.text.on_key(key);
        self.written();
        meant
    }

    fn on_press(&mut self, x: f32, y: f32, ctx: &mut Ctx) -> bool {
        if !self.writing || !self.text.press(x, y) {
            return false;
        }
        self.text.keys.focus(ctx.hwnd);
        true
    }

    fn on_right_click(&mut self, x: f32, y: f32, ctx: &mut Ctx) -> Option<Clicked> {
        let on = self.text.right_click(x, y)?;
        self.text.keys.focus(ctx.hwnd);
        Some(on)
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        self.text.drag(x, y);
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_list = !self.writing && self.list.contains(x, y);
    }

    fn holds_open(&self) -> bool {
        self.text.keys.has_keyboard()
    }

    fn let_go_keys(&mut self) {
        self.text.keys.hand_over();
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if self.over_list {
            self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        } else if self.writing {
            self.text.on_wheel(delta);
        }
        self.over_list || self.writing
    }
}

impl Drop for NotesPanel {
    fn drop(&mut self) {
        self.written();
        self.save(true);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use windows::Win32::Foundation::HWND;

    fn panel(name: &str) -> NotesPanel {
        let mut n = NotesPanel::new();
        n.load(kept::test_file(name));
        n
    }

    fn write(n: &mut NotesPanel, s: &str) {
        s.chars().for_each(|c| n.text.on_char(c, HWND::default()));
        n.written();
    }

    fn titles(n: &NotesPanel) -> Vec<&str> {
        n.notes.iter().map(Note::title).collect()
    }

    #[test]
    fn what_is_written_is_there_again_next_time() {
        let mut n = panel("notes-again");
        write(&mut n, "Milk");
        n.new_note();
        write(&mut n, "Call\nthe bank");
        drop(n);
        let n = panel("notes-again");
        assert_eq!(titles(&n).len(), 2);
        assert!(titles(&n).contains(&"Call") && titles(&n).contains(&"Milk"));
        std::fs::remove_file(kept::test_file("notes-again")).unwrap();
    }

    #[test]
    fn typing_goes_on_while_the_notes_are_saved_and_all_of_it_is_kept() {
        let mut n = panel("notes-background");
        let (go, wait) = std::sync::mpsc::channel::<()>();
        n.saver.start(move || wait.recv().map_err(std::io::Error::other)).unwrap();
        write(&mut n, "Mil");
        n.save(false);
        assert!(n.dirty && n.unsaved(), "one at a time");
        write(&mut n, "k");
        go.send(()).unwrap();
        n.save(true);
        assert!(!n.unsaved());
        assert_eq!(kept::load::<Vec<Note>>(&kept::test_file("notes-background"))[0].text, "Milk");
        std::fs::remove_file(kept::test_file("notes-background")).unwrap();
    }

    #[test]
    fn a_save_that_failed_is_tried_again() {
        let mut n = panel("notes-failed");
        write(&mut n, "a");
        n.dirty = false;
        n.saver.start(|| Err(std::io::Error::other("full"))).unwrap();
        while n.saver.busy() {
            std::thread::yield_now();
        }
        n.saved_at = tick_ms();
        n.save(false);
        assert!(n.dirty);
        n.save(true);
        assert!(!n.unsaved());
        std::fs::remove_file(kept::test_file("notes-failed")).unwrap();
    }

    #[test]
    fn new_ones_dont_pile_up_while_blank() {
        let mut n = panel("notes-blank");
        n.new_note();
        n.new_note();
        assert_eq!(n.notes.len(), 1);
        write(&mut n, "a");
        n.new_note();
        assert_eq!((n.notes.len(), n.open), (2, 0));
        n.dirty = false;
    }

    #[test]
    fn deleting_asks_first_and_goes_back_to_the_list() {
        let mut n = panel("notes-delete");
        write(&mut n, "a");
        n.new_note();
        write(&mut n, "b");
        n.delete();
        assert!(n.notes.len() == 2 && n.writing);
        n.delete();
        assert!(titles(&n) == ["a"] && !n.writing);
        n.writing = true;
        n.delete();
        n.delete();
        assert_eq!((n.notes.len(), n.text.text()), (1, ""), "a blank one to write in");
        std::fs::remove_file(kept::test_file("notes-delete")).unwrap();
    }

    #[test]
    fn going_back_keeps_what_was_written_and_drops_a_blank_one() {
        let mut n = panel("notes-back");
        assert!(!n.writing, "the list comes first");
        n.new_note();
        assert!(n.writing);
        write(&mut n, "Milk");
        n.close_note();
        n.new_note();
        n.close_note();
        assert!(titles(&n) == ["Milk"] && !n.writing);
        drop(n);
        assert_eq!(titles(&panel("notes-back")), ["Milk"]);
        std::fs::remove_file(kept::test_file("notes-back")).unwrap();
    }

    pub(crate) fn filled(open: bool) -> NotesPanel {
        let ago = |text: &'static str, m: i64| Note { text: crate::i18n::samples::made_up(text).into(), at_ms: now_unix_ms() - m * 60_000 };
        let mut n = NotesPanel::new();
        n.notes = vec![
            ago("Trip to the hills\n\nTickets: coach B, seats 14 and 15\nTake: torch, rain jacket, charger\n\nAsk Mira about the guest house", 2),
            ago("Shopping", 90),
            ago("Books to read", 60 * 26),
            ago("Wi-Fi at the café is slow before noon", 60 * 50),
        ];
        n.open_note(0);
        n.writing = open;
        n
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_notes() {
        let mut n = filled(true);
        crate::ui::painter::shot::tab(PanelId::Notes, |p, area, hits| n.draw(p, area, hits));
    }
}
