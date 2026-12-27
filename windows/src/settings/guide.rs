use super::model::{self, Control, Page, Row};
use super::widgets::{self, Pointer, WHITE, faint};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Painter, TextStyle};

pub const BAR_H: f32 = 68.0;
const BUTTON_H: f32 = 34.0;
const BUTTON_W: f32 = 96.0;
const DOT: f32 = 7.0;

fn same(rows: &mut Vec<Row>, table: &str, key: &str) -> Option<Row> {
    let i = rows.iter().position(|r| match r.control {
        Control::Toggle { table: t, key: k, .. } | Control::Choice { table: t, key: k, .. } => (t, k) == (table, key),
        _ => false,
    })?;
    let when = ((table, key) == ("general", "follow")).then_some(model::several as fn(&crate::config::Config) -> bool);
    Some(Row { apart: false, when, ..rows.swap_remove(i) })
}

fn tip(label: &'static str, desc: &'static str) -> Row {
    Row { label, desc, control: Control::Tip, apart: false, when: None }
}

pub fn pages() -> Vec<Page> {
    let mut all: Vec<Row> = model::pages().into_iter().flat_map(|p| p.rows).collect();
    let mut take = |keys: &[(&str, &str)]| keys.iter().filter_map(|(t, k)| same(&mut all, t, k)).collect::<Vec<Row>>();
    let parts = take(&[
        ("general", "start_with_windows"),
        ("taskbar", "enabled"),
        ("general", "follow"),
        ("saver", "enabled"),
        ("saver", "lock_screen"),
        ("sensors", "enabled"),
        ("clipboard", "enabled"),
        ("general", "updates"),
    ]);
    let shape = take(&[("island", "shape")]);
    let mut keys = take(&[("island", "key"), ("search", "key"), ("screenshots", "key")]);
    keys.extend([
        Row { control: Control::Book, apart: true, ..tip(k!("User guide"), k!("Every part of Adareva with pictures and arrows. It opens as a PDF")) },
        tip(k!("Videos as wallpaper"), k!("In the island's Wallpapers tab, one for each screen")),
        tip(k!("Convert a file"), k!("Drag it onto the island and pick a format")),
        tip(k!("Change anything later"), k!("Right-click the island, then Settings")),
    ]);
    let language = Row { label: k!("Language"), desc: k!("Of the words in the island, the dock and Settings"), control: Control::Language, apart: false, when: None };
    let themes = Row { label: k!("Theme"), desc: k!("Colours of the island"), control: Control::Themes, apart: false, when: None };
    vec![
        Page {
            title: k!("Welcome to Adareva"),
            glyph: '\u{E774}',
            subtitle: k!("Four short steps. Everything here can be changed later in Settings."),
            colour: Rgba(0x2F, 0x7F, 0xEA, 0xFF),
            rows: vec![language, tip(k!("The island"), k!("The pill at the top of the screen. Point at it: music, calendar, notes, search and more open."))],
        },
        Page { title: k!("Choose the parts"), glyph: '\u{E8A9}', subtitle: k!("Switch on what you want. The rest stays out of the way."), colour: Rgba(0x13, 0xAF, 0xA8, 0xFF), rows: parts },
        Page {
            title: k!("Pick the colours"),
            glyph: '\u{E790}',
            subtitle: k!("The island changes at once"),
            colour: Rgba(0xC9, 0x4F, 0xE0, 0xFF),
            rows: std::iter::once(themes).chain(shape).collect(),
        },
        Page { title: k!("All set"), glyph: '\u{E73E}', subtitle: k!("The keys, and a few things to try first"), colour: Rgba(0x2E, 0xAD, 0x5B, 0xFF), rows: keys },
    ]
}

pub fn draw_bar(p: &mut Painter, ptr: &Pointer, r: RectF, page: usize, n: usize) -> Vec<(RectF, Option<usize>)> {
    widgets::hairline(p, r.x, r.y, r.w);
    let cy = r.y + r.h / 2.0;
    for i in 0..n {
        let c = if i == page { p.theme.accent } else { faint(if i < page { 0x70 } else { 0x30 }) };
        p.circle(r.x + 32.0 + i as f32 * 2.4 * DOT, cy, DOT / 2.0, c);
    }
    let st = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    let count = RectF { x: r.x + 32.0 + n as f32 * 2.4 * DOT + 6.0, y: cy - 9.0, w: 120.0, h: 18.0 };
    p.text(&trf("{} of {}", &[&(page + 1), &n]), count, &st);
    let last = page + 1 >= n;
    let word = tr(if last { k!("Finish") } else { k!("Next") });
    let wide = |p: &Painter, label: &str| (p.text_width(label, &TextStyle { size: 13.0, weight: 600, color: WHITE, ..TextStyle::default() }).ceil() + 36.0).max(BUTTON_W);
    let w = wide(p, word);
    let go = RectF { x: r.x + r.w - 32.0 - w, y: cy - BUTTON_H / 2.0, w, h: BUTTON_H };
    widgets::main_button(p, ptr, go, word);
    let mut hits = vec![(go, (!last).then_some(page + 1))];
    if page > 0 {
        let w = wide(p, tr("Back"));
        let back = RectF { x: go.x - 10.0 - w, w, ..go };
        widgets::button_in(p, ptr, back, tr("Back"));
        hits.push((back, Some(page - 1)));
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_has_its_rows_and_they_are_those_of_settings() {
        let all = pages();
        assert_eq!(all.len(), 4);
        let feed = usize::from(crate::update::has_feed());
        assert_eq!(all.iter().map(|p| p.rows.len()).collect::<Vec<_>>(), [2, 7 + feed, 2, 7]);
        for page in &all {
            assert!(!page.subtitle.is_empty());
            for r in &page.rows {
                assert!(!r.desc.is_empty(), "{}: a newcomer is told what it does", r.label);
            }
        }
    }
}
