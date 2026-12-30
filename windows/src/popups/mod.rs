pub mod osd;
pub mod sources;
pub mod volume_keys;

use std::cell::Cell;
use std::collections::VecDeque;
use std::mem::discriminant;

use crate::i18n::{percent, tr, trf};
use crate::config::Rgba;
use crate::layout::{RectF, SizeClass};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

#[derive(Clone, Debug, PartialEq)]
pub enum PopupKind {
    Volume { level: f32, muted: bool },
    Mic(bool),
    Caps(bool),
    Brightness(u8),
    Bluetooth { name: String, battery: Option<u8> },
    BluetoothGone { name: String },
    Wifi { name: String, connected: bool },
    Error(String),
    Timer { minutes: u32 },
    Reminder { what: String, when: String },
    Notification { app: String, title: String, body: String, aumid: String },
    Upkeep { glyph: char, title: String, detail: String },
    Heat { card: bool, most: u32, red: u32 },
    Note { glyph: char, title: String, detail: String },
    Update { version: String, by_itself: bool },
    Code { digits: Option<String>, device: String },
    Saver,
}

const ERROR_MS: u64 = 5000;
const TIMER_MS: u64 = 8000;
const REMINDER_MS: u64 = 12_000;
const LONG_MS: u64 = 3000;
const CODE_MS: u64 = 45_000;
const ASK_MS: u64 = 25_000;
const BUTTON_GAP: f32 = 6.0;

thread_local! {
    static ANSWERS: Cell<[RectF; 2]> = const { Cell::new([RectF { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }; 2]) };
}

pub fn answer_at(x: f32, y: f32) -> Option<bool> {
    let [yes, no] = ANSWERS.get();
    if yes.contains(x, y) { Some(true) } else { no.contains(x, y).then_some(false) }
}

impl PopupKind {
    fn duration(&self, configured: u64) -> u64 {
        match self {
            PopupKind::Error(_) => ERROR_MS,
            PopupKind::Timer { .. } => TIMER_MS,
            PopupKind::Code { digits: Some(_), .. } => CODE_MS,
            PopupKind::Code { digits: None, .. } => TIMER_MS,
            PopupKind::Saver => ASK_MS,
            PopupKind::Reminder { .. } | PopupKind::Upkeep { .. } | PopupKind::Heat { .. } | PopupKind::Update { .. } => REMINDER_MS,
            PopupKind::Bluetooth { .. } | PopupKind::BluetoothGone { .. } | PopupKind::Wifi { .. } | PopupKind::Notification { .. } | PopupKind::Note { .. } => LONG_MS,
            _ => configured,
        }
    }

    pub fn size(&self) -> SizeClass {
        match self {
            PopupKind::Volume { .. } | PopupKind::Brightness(_) | PopupKind::Mic(_) | PopupKind::Caps(_) => SizeClass::Level,
            PopupKind::Bluetooth { .. } | PopupKind::BluetoothGone { .. } | PopupKind::Wifi { .. } | PopupKind::Error(_) | PopupKind::Timer { .. } | PopupKind::Reminder { .. } | PopupKind::Notification { .. } | PopupKind::Upkeep { .. } | PopupKind::Heat { .. } | PopupKind::Note { .. } | PopupKind::Update { .. } | PopupKind::Code { .. } | PopupKind::Saver => {
                SizeClass::Popup
            },
        }
    }

    pub fn doubles_windows(&self) -> bool {
        matches!(self, PopupKind::Volume { .. } | PopupKind::Brightness(_))
    }

    pub fn can_wait(&self) -> bool {
        matches!(self, PopupKind::Reminder { .. } | PopupKind::Upkeep { .. } | PopupKind::Heat { .. } | PopupKind::Update { .. } | PopupKind::Code { .. } | PopupKind::Saver)
    }

    fn same_variant(&self, other: &PopupKind) -> bool {
        discriminant(self) == discriminant(other) && (!self.can_wait() || self == other || matches!(self, PopupKind::Code { .. }))
    }
}

#[derive(Default)]
pub struct PopupQueue {
    showing: Option<(PopupKind, u64)>,
    waiting: VecDeque<(PopupKind, u64)>,
}

impl PopupQueue {
    pub fn push(&mut self, k: PopupKind, now_ms: u64, duration_ms: u64) {
        let dur = k.duration(duration_ms);
        if let Some((cur, deadline)) = &mut self.showing {
            if cur.same_variant(&k) {
                *cur = k;
                *deadline = now_ms + dur;
                return;
            }
        } else {
            self.showing = Some((k, now_ms + dur));
            return;
        }
        if let Some(slot) = self.waiting.iter_mut().find(|(w, _)| w.same_variant(&k)) {
            *slot = (k, dur);
        } else {
            self.waiting.push_back((k, dur));
        }
    }

    pub fn current(&mut self, now_ms: u64) -> Option<&PopupKind> {
        self.current_allowed(now_ms, |_| true)
    }

    pub fn current_allowed(&mut self, now_ms: u64, mut allow: impl FnMut(&PopupKind) -> bool) -> Option<&PopupKind> {
        while let Some((_, deadline)) = self.showing {
            if now_ms < deadline {
                break;
            }
            while self.waiting.front().is_some_and(|(k, _)| !allow(k)) {
                self.waiting.pop_front();
            }
            self.showing = self.waiting.pop_front().map(|(k, d)| (k, deadline + d));
        }
        self.showing()
    }

    pub fn showing(&self) -> Option<&PopupKind> {
        self.showing.as_ref().map(|(k, _)| k)
    }

    pub fn deadline(&self) -> Option<u64> {
        self.showing.as_ref().map(|(_, d)| *d)
    }

    pub fn clear(&mut self) -> Vec<PopupKind> {
        self.showing = None;
        self.waiting.drain(..).map(|(k, _)| k).filter(PopupKind::can_wait).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PopupContent {
    pub glyph: char,
    pub title: String,
    pub detail: String,
    pub level: Option<f32>,
    pub muted: bool,
}

fn on_off(b: bool) -> String {
    if b { tr("On").into() } else { tr("Off").into() }
}

fn notification_lines(app: &str, title: &str, body: &str) -> (String, String) {
    let said = body.lines().map(str::trim).find(|l| !l.is_empty());
    match said {
        None => (app.into(), title.into()),
        Some(said) if title.is_empty() || title == app => (app.into(), said.into()),
        Some(said) => (format!("{app} · {title}"), said.into()),
    }
}

pub fn popup_content(k: &PopupKind) -> PopupContent {
    let (glyph, title, detail, level) = match k {
        PopupKind::Volume { level, muted } => {
            let glyph = match (*muted, *level) {
                (true, _) => '\u{E74F}',
                (_, l) if l < 0.01 => '\u{E992}',
                (_, l) if l < 0.34 => '\u{E993}',
                (_, l) if l < 0.67 => '\u{E994}',
                _ => '\u{E995}',
            };
            let detail = if *muted { tr("Muted").into() } else { percent((level * 100.0).round() as u32) };
            (glyph, tr("Volume").into(), detail, Some(*level))
        }
        PopupKind::Mic(muted) => {
            let glyph = if *muted { '\u{EC54}' } else { '\u{E720}' };
            (glyph, tr("Microphone").into(), if *muted { tr("Muted").into() } else { tr("On").into() }, None)
        }
        PopupKind::Caps(on) => ('\u{E765}', tr("Caps Lock").into(), on_off(*on), None),
        PopupKind::Brightness(b) => ('\u{E706}', tr("Brightness").into(), percent(b), Some(*b as f32 / 100.0)),
        PopupKind::Bluetooth { name, battery } => {
            let detail = match battery {
                Some(b) => format!("{} · {}", tr("Connected"), percent(b)),
                None => tr("Connected").into(),
            };
            ('\u{E702}', name.clone(), detail, None)
        }
        PopupKind::BluetoothGone { name } => ('\u{E702}', name.clone(), tr("Disconnected").into(), None),
        PopupKind::Wifi { name, connected } => {
            let word = if *connected { tr("Connected") } else { tr("Disconnected") };
            ('\u{E701}', name.clone(), word.into(), None)
        }
        PopupKind::Error(msg) => ('\u{E783}', tr("Settings error").into(), msg.clone(), None),
        PopupKind::Timer { minutes } => ('\u{E916}', tr("Time's up").into(), trf("Your {} minute timer", &[minutes]), None),
        PopupKind::Reminder { what, when } => ('\u{E787}', what.clone(), when.clone(), None),
        PopupKind::Notification { app, title, body, .. } => {
            let (head, line) = notification_lines(app, title, body);
            ('\u{EA8F}', head, line, None)
        }
        PopupKind::Note { glyph, title, detail } | PopupKind::Upkeep { glyph, title, detail } => (*glyph, title.clone(), detail.clone(), None),
        PopupKind::Update { version, by_itself } => {
            let how = if *by_itself { trf("Goes in once you are away for {} minutes. Click: now", &[&crate::update::QUIET_MIN]) } else { tr("Click to put it in place").into() };
            ('\u{E896}', trf("Adareva {} is ready", &[version]), how, None)
        }
        PopupKind::Heat { card, most, red } => {
            let what = if *card { trf("The graphics card is very hot: {} °C", &[most]) } else { trf("The processor is very hot: {} °C", &[most]) };
            ('\u{E7BA}', what, trf("Over its red limit ({} °C) for a minute", &[red]), None)
        }
        PopupKind::Code { digits: Some(_), device } => ('\u{E8EA}', tr("Code for the sensor screen").into(), trf("For {} on Wi-Fi", &[device]), None),
        PopupKind::Saver => ('\u{EC0A}', tr("On the battery").into(), tr("Turn Saver mode on?").into(), None),
        PopupKind::Code { digits: None, device } => ('\u{E8EA}', tr("A new device sees the sensor screen").into(), device.clone(), None),
    };
    let muted = matches!(k, PopupKind::Volume { muted: true, .. });
    PopupContent { glyph, title, detail, level, muted }
}

fn line_icon(k: &PopupKind) -> Option<LineIcon> {
    Some(match k {
        PopupKind::Volume { level, muted } => crate::controls::panel::volume_icon(*level, *muted),
        PopupKind::Mic(muted) => if *muted { LineIcon::MicOff } else { LineIcon::Mic },
        PopupKind::Brightness(_) => LineIcon::Sun,
        PopupKind::Bluetooth { .. } | PopupKind::BluetoothGone { .. } => LineIcon::Bluetooth,
        PopupKind::Wifi { .. } => LineIcon::Wifi,
        PopupKind::Timer { .. } => LineIcon::Hourglass,
        PopupKind::Reminder { .. } => LineIcon::Calendar,
        PopupKind::Upkeep { .. } => LineIcon::Wrench,
        PopupKind::Notification { .. } => LineIcon::Bell,
        PopupKind::Saver => LineIcon::Leaf,
        PopupKind::Caps(_) | PopupKind::Error(_) | PopupKind::Heat { .. } | PopupKind::Note { .. } | PopupKind::Update { .. } | PopupKind::Code { .. } => return None,
    })
}

fn draw_small(p: &mut Painter, r: RectF, line: Option<LineIcon>, c: &PopupContent) {
    let theme = p.theme.clone();
    let icon = RectF { x: r.x + 12.0, y: r.y, w: 20.0, h: r.h };
    match line {
        Some(line) => p.line_icon(line, icon, 19.0, theme.text),
        None => p.icon(c.glyph, icon, 15.0, theme.text),
    }
    let word = TextStyle { size: 12.5, weight: 600, color: theme.text, align: Align::Right, ..TextStyle::default() };
    let (left, right) = (icon.x + icon.w + 10.0, r.x + r.w - 16.0);
    let word_w = (p.text_width(&c.detail, &word).ceil() + 2.0).clamp(46.0, (right - left) / 2.0);
    p.text(&c.detail, RectF { x: right - word_w, y: r.y, w: word_w, h: r.h }, &word);
    let rest = RectF { x: left, y: r.y, w: right - word_w - 8.0 - left, h: r.h };
    match c.level {
        Some(level) => {
            let color = if c.muted { theme.subtext } else { theme.accent };
            p.progress(RectF { y: r.y + (r.h - 5.0) / 2.0, h: 5.0, ..rest }, level, color);
        }
        None => p.text(&c.title, rest, &TextStyle { align: Align::Left, ..word }),
    }
}

fn draw_answers(p: &mut Painter, r: RectF, words: [&str; 2]) -> f32 {
    let w = words.map(|t| kit::button_w(p, false, t));
    let all = w[0] + BUTTON_GAP + w[1];
    let yes = RectF { x: r.x + r.w - 14.0 - all, y: r.y + (r.h - kit::BUTTON_H) / 2.0, w: w[0], h: kit::BUTTON_H };
    let no = RectF { x: yes.x + yes.w + BUTTON_GAP, w: w[1], ..yes };
    kit::face(p, yes, true);
    kit::face_words(p, yes, None, words[0]);
    kit::button(p, no, None, words[1]);
    ANSWERS.set([yes, no]);
    all
}

pub fn draw(p: &mut Painter, r: RectF, k: &PopupKind) {
    let c = popup_content(k);
    if k.size() == SizeClass::Level {
        return draw_small(p, r, line_icon(k), &c);
    }
    let theme = p.theme.clone();
    let accent = if matches!(k, PopupKind::Error(_)) { Rgba(0xFF, 0x6B, 0x6B, 0xFF) } else { theme.accent };
    let tile = RectF { x: r.x + 12.0, y: r.y + (r.h - 40.0) / 2.0, w: 40.0, h: 40.0 };
    let app = match k {
        PopupKind::Notification { aumid, .. } => crate::ui::app_icons::get(aumid),
        _ => None,
    };
    match app {
        Some(bmp) => p.scaled_image(&bmp, RectF { x: tile.x + 4.0, y: tile.y + 4.0, w: 32.0, h: 32.0 }),
        None => {
            p.round_rect(tile, kit::CARD_R, kit::fade(accent, 0x2E));
            match line_icon(k) {
                Some(line) => p.line_icon(line, tile, 22.0, accent),
                None => p.icon(c.glyph, tile, 18.0, accent),
            }
        }
    }

    let text_x = tile.x + tile.w + 12.0;
    let mut text_w = r.x + r.w - 16.0 - text_x;
    if let PopupKind::Code { digits: Some(digits), .. } = k {
        let big = TextStyle { size: 22.0, weight: 600, color: accent, align: Align::Right, ..TextStyle::default() };
        let w = p.text_width(digits, &big).ceil() + 2.0;
        p.text(digits, RectF { x: r.x + r.w - 18.0 - w, y: r.y, w, h: r.h }, &big);
        text_w -= w + 14.0;
    }
    if *k == PopupKind::Saver {
        text_w -= draw_answers(p, r, [tr("Turn on"), tr("Not now")]) + 10.0;
    }
    let title = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
    let sub = TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..TextStyle::default() };
    let (title, sub) = if *k == PopupKind::Saver { (kit::fitting(p, &c.title, title, text_w, 10.0), kit::fitting(p, &c.detail, sub, text_w, 10.0)) } else { (title, sub) };
    p.text(&c.title, RectF { x: text_x, y: r.y + 10.0, w: text_w, h: 20.0 }, &title);
    p.text(&c.detail, RectF { x: text_x, y: r.y + 30.0, w: text_w, h: 18.0 }, &sub);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_says_who_it_is_from_and_what() {
        let lines = |title, body| {
            let (a, b) = notification_lines("QQ", title, body);
            format!("{a}|{b}")
        };
        assert_eq!(lines("My phone", "123"), "QQ · My phone|123");
        assert_eq!(lines("My phone", "\n first \nsecond"), "QQ · My phone|first");
        assert_eq!(lines("My phone", ""), "QQ|My phone");
        assert_eq!(lines("QQ", "123"), "QQ|123");
        assert_eq!(lines("", "123"), "QQ|123");
    }

    #[test]
    fn a_new_version_waits_until_the_island_can_say_it() {
        let ready = |by_itself| PopupKind::Update { version: "9.0.0".into(), by_itself };
        assert!(ready(true).can_wait() && ready(true).size() == SizeClass::Popup);
        let said = popup_content(&ready(true));
        assert_eq!((said.title.as_str(), said.detail.as_str()), ("Adareva 9.0.0 is ready", "Goes in once you are away for 6 minutes. Click: now"));
        assert_eq!(popup_content(&ready(false)).detail, "Click to put it in place");
    }

    #[test]
    fn a_code_waits_and_gives_way_to_what_comes_of_it() {
        let code = |d: &str| PopupKind::Code { digits: Some(d.into()), device: "iPad · Safari".into() };
        let let_in = PopupKind::Code { digits: None, device: "iPad · Safari".into() };
        assert!(code("482 913").can_wait() && let_in.can_wait() && code("1").size() == SizeClass::Popup);
        assert_eq!(popup_content(&code("482 913")).detail, "For iPad · Safari on Wi-Fi");
        let mut q = PopupQueue::default();
        q.push(code("482 913"), 0, 1500);
        assert_eq!(q.deadline(), Some(CODE_MS));
        q.push(let_in.clone(), 10_000, 1500);
        assert_eq!(q.current(10_000), Some(&let_in));
        assert_eq!(q.deadline(), Some(10_000 + TIMER_MS));
    }

    #[test]
    fn the_question_waits_and_each_answer_has_its_button_in_every_language() {
        let ask = PopupKind::Saver;
        assert!(ask.can_wait() && ask.size() == SizeClass::Popup && ask.duration(0) == ASK_MS);
        let r = RectF { x: 0.0, y: 0.0, w: 380.0, h: 60.0 };
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            crate::ui::painter::shot::take("popup-saver", 380, 60, |p| {
                draw(p, r, &ask);
                let c = popup_content(&ask);
                let [yes, no] = ANSWERS.get();
                let room = yes.x - 10.0 - 64.0;
                let wide = |t: &str, size, weight| p.text_width(t, &TextStyle { size, weight, ..TextStyle::default() });
                assert!(wide(&c.title, 10.0, 600) <= room && wide(&c.detail, 10.0, 400) <= room, "{lang:?}: {room}, {}, {}", wide(&c.title, 10.0, 600), wide(&c.detail, 10.0, 400));
                assert!(no.x + no.w <= r.w && yes.y >= 0.0);
                assert_eq!((answer_at(yes.x + 3.0, yes.y + 3.0), answer_at(no.x + 3.0, no.y + 3.0)), (Some(true), Some(false)));
                assert_eq!(answer_at(100.0, 30.0), None, "the words are no answer");
            });
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_update_popup() {
        use crate::i18n::Lang;
        for lang in [Lang::En, Lang::Tr, Lang::De, Lang::Ru] {
            crate::i18n::set(lang);
            for (by_itself, which) in [(true, "ready"), (false, "click")] {
                let k = PopupKind::Update { version: "9.0.0".into(), by_itself };
                crate::ui::painter::shot::clear(&format!("popup-update-{which}-{lang:?}"), 380, 60, |p| draw(p, RectF { x: 0.0, y: 0.0, w: 380.0, h: 60.0 }, &k));
            }
            crate::ui::painter::shot::clear(&format!("popup-saver-{lang:?}"), 380, 60, |p| draw(p, RectF { x: 0.0, y: 0.0, w: 380.0, h: 60.0 }, &PopupKind::Saver));
        }
        crate::i18n::set(Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_code_popup() {
        for (lang, name) in [(crate::i18n::Lang::En, "en"), (crate::i18n::Lang::Tr, "tr")] {
            crate::i18n::set(lang);
            for (digits, which) in [(Some("482 913".to_string()), "code"), (None, "in")] {
                let k = PopupKind::Code { digits, device: "SM-X000F · Samsung Internet".into() };
                crate::ui::painter::shot::clear(&format!("popup-{which}-{name}"), 380, 60, |p| draw(p, RectF { x: 0.0, y: 0.0, w: 380.0, h: 60.0 }, &k));
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn volume_content_shows_percent_and_mute_glyph() {
        let c = popup_content(&PopupKind::Volume { level: 0.42, muted: false });
        assert_eq!((c.title.as_str(), c.detail.as_str(), c.level), ("Volume", "42%", Some(0.42)));
        let m = popup_content(&PopupKind::Volume { level: 0.42, muted: true });
        assert_eq!((m.glyph, m.detail.as_str()), ('\u{E74F}', "Muted"));
    }

    #[test]
    fn a_device_or_network_that_goes_away_says_disconnected() {
        let b = popup_content(&PopupKind::BluetoothGone { name: "Buds".into() });
        assert_eq!((b.glyph, b.title.as_str(), b.detail.as_str()), ('\u{E702}', "Buds", "Disconnected"));
        let on = popup_content(&PopupKind::Wifi { name: "Home".into(), connected: true });
        assert_eq!((on.title.as_str(), on.detail.as_str()), ("Home", "Connected"));
        let off = popup_content(&PopupKind::Wifi { name: "Home".into(), connected: false });
        assert_eq!(off.detail, "Disconnected");
        for k in [PopupKind::BluetoothGone { name: "x".into() }, PopupKind::Wifi { name: "x".into(), connected: true }] {
            assert_eq!(k.size(), SizeClass::Popup);
        }
    }

    #[test]
    fn bluetooth_content_shows_battery_when_known() {
        let c = popup_content(&PopupKind::Bluetooth { name: "Buds".into(), battery: Some(80) });
        assert_eq!((c.title.as_str(), c.detail.as_str(), c.level), ("Buds", "Connected · 80%", None));
        let n = popup_content(&PopupKind::Bluetooth { name: "Mouse".into(), battery: None });
        assert_eq!(n.detail, "Connected");
    }

    #[test]
    fn caps_and_mic_content() {
        assert_eq!(popup_content(&PopupKind::Caps(true)).detail, "On");
        assert_eq!(popup_content(&PopupKind::Mic(true)).glyph, '\u{EC54}');
        assert_eq!(popup_content(&PopupKind::Brightness(70)).level, Some(0.7));
    }

    #[test]
    fn same_kind_replaces_and_extends() {
        let mut q = PopupQueue::default();
        q.push(PopupKind::Volume { level: 0.2, muted: false }, 0, 1500);
        q.push(PopupKind::Volume { level: 0.4, muted: false }, 1000, 1500);
        assert_eq!(q.current(2400), Some(&PopupKind::Volume { level: 0.4, muted: false }));
        assert_eq!(q.current(2600), None);
    }

    #[test]
    fn different_kind_queues_fifo() {
        let mut q = PopupQueue::default();
        q.push(PopupKind::Caps(true), 0, 1500);
        q.push(PopupKind::Mic(true), 100, 1500);
        assert_eq!(q.current(200), Some(&PopupKind::Caps(true)));
        assert_eq!(q.current(1600), Some(&PopupKind::Mic(true)));
        assert_eq!(q.current(3200), None);
    }

    #[test]
    fn two_reminders_for_the_same_time_both_show() {
        let r = |what: &str| PopupKind::Reminder { what: what.into(), when: "Today, 18:00".into() };
        let mut q = PopupQueue::default();
        q.push(r("a"), 0, 1000);
        q.push(r("b"), 0, 1000);
        q.push(r("c"), 0, 1000);
        assert_eq!(q.current(REMINDER_MS - 1), Some(&r("a")));
        assert_eq!(q.current(REMINDER_MS + 1), Some(&r("b")));
        assert_eq!(q.current(2 * REMINDER_MS + 1), Some(&r("c")));
    }

    #[test]
    fn opening_the_island_keeps_the_reminders_not_shown_yet() {
        let r = |what: &str| PopupKind::Reminder { what: what.into(), when: "Today, 18:00".into() };
        let mut q = PopupQueue::default();
        q.push(r("seen"), 0, 1000);
        q.push(PopupKind::Timer { minutes: 5 }, 0, 1000);
        q.push(r("next"), 0, 1000);
        assert_eq!(q.clear(), [r("next")]);
        assert_eq!(q.current(0), None);
    }

    #[test]
    fn expired_popup_advances() {
        let mut q = PopupQueue::default();
        q.push(PopupKind::Brightness(50), 0, 1000);
        q.push(PopupKind::Caps(false), 0, 1000);
        assert_eq!(q.current(1001), Some(&PopupKind::Caps(false)));
        assert!(q.deadline().is_some());
    }

    #[test]
    fn error_uses_5000ms() {
        let mut q = PopupQueue::default();
        q.push(PopupKind::Error("bad".into()), 0, 1500);
        assert!(q.current(4999).is_some());
        assert!(q.current(5001).is_none());
    }

    #[test]
    fn bluetooth_and_notification_use_3000ms() {
        let mut q = PopupQueue::default();
        q.push(PopupKind::Bluetooth { name: "Buds".into(), battery: Some(80) }, 0, 1500);
        assert!(q.current(2999).is_some());
        assert!(q.current(3001).is_none());
    }

    #[test]
    fn same_kind_waiting_in_queue_is_updated_in_place() {
        let mut q = PopupQueue::default();
        q.push(PopupKind::Caps(true), 0, 1000);
        q.push(PopupKind::Volume { level: 0.1, muted: false }, 0, 1000);
        q.push(PopupKind::Volume { level: 0.9, muted: false }, 10, 1000);
        assert_eq!(q.current(1001), Some(&PopupKind::Volume { level: 0.9, muted: false }));
    }

    #[test]
    fn waiting_notification_is_dropped_when_dnd_turns_on_while_reminders_stay() {
        let notice = PopupKind::Notification { app: "Mail".into(), title: "Private".into(), body: "Body".into(), aumid: "a.b".into() };
        let reminder = PopupKind::Reminder { what: "Stand up".into(), when: "10:00".into() };
        let mut q = PopupQueue::default();
        q.push(PopupKind::Volume { level: 0.5, muted: false }, 0, 1000);
        q.push(notice, 100, 1000);
        q.push(reminder.clone(), 200, 1000);

        let no_notices = |k: &PopupKind| !matches!(k, PopupKind::Notification { .. });
        assert_eq!(q.current_allowed(999, no_notices), Some(&PopupKind::Volume { level: 0.5, muted: false }));
        assert_eq!(q.current_allowed(1000, no_notices), Some(&reminder));
        assert_eq!(q.deadline(), Some(1000 + REMINDER_MS));
    }

    #[test]
    fn waiting_notification_shows_when_dnd_stays_off_and_does_not_recheck_every_frame() {
        let notice = PopupKind::Notification { app: "Mail".into(), title: "Hello".into(), body: String::new(), aumid: "a.b".into() };
        let mut q = PopupQueue::default();
        q.push(PopupKind::Caps(true), 0, 1000);
        q.push(notice.clone(), 100, 1000);

        let mut checks = 0;
        assert_eq!(q.current_allowed(1000, |_| { checks += 1; true }), Some(&notice));
        assert_eq!(checks, 1);
        assert_eq!(q.deadline(), Some(1000 + LONG_MS));
        for t in [1016, 1500, 1000 + LONG_MS - 1] {
            assert_eq!(q.current_allowed(t, |_| { checks += 1; false }), Some(&notice));
        }
        assert_eq!(checks, 1);
    }

    #[test]
    fn waiting_notification_alone_leaves_queue_empty_when_suppressed() {
        let notice = PopupKind::Notification { app: "Mail".into(), title: "Private".into(), body: String::new(), aumid: "a.b".into() };
        let mut q = PopupQueue::default();
        q.push(PopupKind::Caps(true), 0, 1000);
        q.push(notice, 100, 1000);
        assert_eq!(q.current_allowed(1000, |k| !matches!(k, PopupKind::Notification { .. })), None);
        assert_eq!(q.deadline(), None);
    }
}
