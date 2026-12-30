use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT};

use super::edit::toml_string;
use super::widgets::{self, INSET, Pointer, R_CONTROL, ink, faint};
use crate::config::{OwnName, PcCfg};
use crate::helpers::{self, Getting, Helper};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::sensors::arrange::{self, Gap, State, Why};
use crate::sensors::guests::Device;
use crate::sensors::{Overview, Thing, ThingKind};
use crate::ui::edit::Text;
use crate::ui::painter::{Painter, TextStyle};

pub const TABLE: &str = "sensors.pc";

#[derive(Clone, Debug, PartialEq)]
pub enum PcHit {
    Field(Entry),
    Move(String, bool),
    Hwinfo,
    GetHwinfo,
    StartHwinfo,
    SetHwinfo,
    BackHwinfo,
    Guide,
    Forget(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Name(String),
    Number(Number),
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    Psu,
    CpuMax,
    GpuMax,
    Ram,
    Yellow,
    Red,
}

impl Number {
    const ALL: [Number; 6] = [Number::CpuMax, Number::GpuMax, Number::Ram, Number::Psu, Number::Yellow, Number::Red];

    fn label(self) -> &'static str {
        match self {
            Number::Psu => k!("Power supply"),
            Number::CpuMax => k!("Processor, at most"),
            Number::GpuMax => k!("Graphics card, at most"),
            Number::Ram => k!("Memory speed"),
            Number::Yellow => k!("Yellow light from"),
            Number::Red => k!("Red light from"),
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Number::Yellow | Number::Red => "°C",
            Number::Ram => "MT/s",
            _ => "W",
        }
    }

    fn set(self, cfg: &PcCfg) -> u32 {
        let light = |i: usize| if cfg.light.len() == 2 { cfg.light[i] } else { 0 };
        match self {
            Number::Psu => cfg.psu,
            Number::CpuMax => cfg.cpu_max,
            Number::GpuMax => cfg.gpu_max,
            Number::Ram => cfg.ram.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0),
            Number::Yellow => light(0),
            Number::Red => light(1),
        }
    }

    fn usual(self, seen: &Overview) -> Option<u32> {
        match self {
            Number::CpuMax => seen.cpu_max.map(|w| w.round() as u32),
            Number::GpuMax => seen.pc.gpu_max.map(|w| w.round() as u32),
            Number::Ram => crate::sensors::smbios::speed(&seen.pc.sticks),
            Number::Yellow => Some(LIGHT[0]),
            Number::Red => Some(LIGHT[1]),
            Number::Psu => None,
        }
    }
}

const LIGHT: [u32; 2] = [70, 85];
const NAME_MOST: usize = 40;
const NUMBER_MOST: usize = 5;
const SEARCH_MOST: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Changed,
    Keep,
    Leave,
    Next,
    Copy,
    Cut,
    Paste,
}

#[derive(Clone, Debug)]
pub struct Typing {
    pub entry: Entry,
    pub text: Text,
    places: RefCell<Vec<(usize, f32)>>,
}

impl Typing {
    pub fn start(entry: Entry, text: &str) -> Typing {
        let mut text = Text::new(text);
        text.select_all();
        Typing { entry, text, places: RefCell::default() }
    }

    pub fn point(&mut self, x: f32, select: bool) {
        let near = self.places.borrow().iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map(|p| p.0);
        if let Some(at) = near {
            self.text.go_to(at, select);
        }
    }

    fn takes(&self, c: char) -> bool {
        let left = self.text.as_str().chars().count() - self.text.selected().chars().count();
        match self.entry {
            Entry::Name(_) => !c.is_control() && left < NAME_MOST,
            Entry::Number(_) => c.is_ascii_digit() && left < NUMBER_MOST,
            Entry::Search => !c.is_control() && left < SEARCH_MOST,
        }
    }

    pub fn char(&mut self, c: char) -> Step {
        match c {
            '\r' => return Step::Keep,
            '\u{1b}' => return Step::Leave,
            '\t' => return Step::Next,
            '\u{1}' => self.text.select_all(),
            '\u{3}' => return Step::Copy,
            '\u{18}' => return Step::Cut,
            '\u{16}' => return Step::Paste,
            '\u{1a}' => {
                self.text.undo();
            }
            '\u{8}' => self.text.backspace(false),
            '\u{7f}' => self.text.backspace(true),
            c if self.takes(c) => self.text.type_char(c),
            _ => return Step::Nothing,
        }
        Step::Changed
    }

    pub fn key(&mut self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> Step {
        match key {
            VK_LEFT => self.text.left(ctrl, shift),
            VK_RIGHT => self.text.right(ctrl, shift),
            VK_HOME => self.text.go_to(0, shift),
            VK_END => self.text.go_to(self.text.as_str().len(), shift),
            VK_DELETE => self.text.delete(ctrl),
            _ => return Step::Nothing,
        }
        Step::Changed
    }

    pub fn paste(&mut self, s: &str) {
        let line = s.lines().next().unwrap_or_default().trim();
        for c in line.chars() {
            if self.takes(c) {
                self.text.type_char(c);
            }
        }
    }
}

fn entries(seen: &Overview) -> Vec<Entry> {
    seen.things.iter().map(|t| Entry::Name(t.of.clone())).chain(Number::ALL.map(Entry::Number)).collect()
}

pub fn beside(entry: &Entry, seen: &Overview, back: bool) -> Option<Entry> {
    let all = entries(seen);
    let i = all.iter().position(|e| e == entry)?;
    all.get(if back { i.checked_sub(1)? } else { i + 1 }).cloned()
}

pub fn text_of(entry: &Entry, seen: &Overview, cfg: &PcCfg) -> String {
    match entry {
        Entry::Name(of) => seen.things.iter().find(|t| t.of == *of).map(|t| t.own.clone()).unwrap_or_default(),
        Entry::Number(n) => Some(n.set(cfg)).filter(|v| *v > 0).map(|v| v.to_string()).unwrap_or_default(),
        Entry::Search => String::new(),
    }
}

pub fn change(entry: &Entry, typed: &str, seen: &Overview, cfg: &PcCfg) -> Option<(&'static str, String)> {
    let typed = typed.trim();
    if typed == text_of(entry, seen, cfg) {
        return None;
    }
    match entry {
        Entry::Name(of) => Some(("names", names_toml(&renamed(&cfg.names, &seen.things, of, typed)))),
        Entry::Number(n) => {
            let v: u32 = typed.parse().unwrap_or(0);
            let key = match n {
                Number::Psu => "psu",
                Number::CpuMax => "cpu_max",
                Number::GpuMax => "gpu_max",
                Number::Ram => return Some(("ram", toml_string(&if v == 0 { String::new() } else { format!("{v} MT/s") }))),
                Number::Yellow | Number::Red => {
                    let mut light = if cfg.light.len() == 2 { [cfg.light[0], cfg.light[1]] } else { LIGHT };
                    let i = usize::from(*n == Number::Red);
                    light[i] = if v == 0 { LIGHT[i] } else { v.clamp(20, 120) };
                    if light[0] > light[1] {
                        light[1 - i] = light[i];
                    }
                    let value = if light == LIGHT { "[]".to_string() } else { format!("[{}, {}]", light[0], light[1]) };
                    return Some(("light", value));
                }
            };
            Some((key, v.to_string()))
        }
        Entry::Search => None,
    }
}

fn same(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.trim().trim_end_matches(':').to_lowercase();
    bare(a) == bare(b)
}

fn listed(was: &[OwnName], shown: &[Thing]) -> Vec<OwnName> {
    let mut all: Vec<OwnName> = shown.iter().map(|t| OwnName { of: t.of.clone(), name: t.own.clone() }).collect();
    let known = |n: &OwnName| shown.iter().any(|t| same(&t.of, &n.of) || (t.kind == ThingKind::Memory && t.of.to_lowercase().contains(&n.of.trim().to_lowercase())));
    all.extend(was.iter().filter(|n| !known(n)).cloned());
    all
}

fn renamed(was: &[OwnName], shown: &[Thing], of: &str, name: &str) -> Vec<OwnName> {
    let mut all = listed(was, shown);
    if let Some(n) = all.iter_mut().find(|n| n.of == of) {
        n.name = name.to_string();
    }
    all
}

pub fn name_here(seen: &mut Overview, entry: &Entry, typed: &str) {
    if let Entry::Name(of) = entry
        && let Some(t) = seen.things.iter_mut().find(|t| t.of == *of)
    {
        t.own = typed.trim().to_string();
    }
}

pub fn moved(shown: &[Thing], of: &str, up: bool) -> Vec<Thing> {
    let mut all = shown.to_vec();
    if let Some(i) = all.iter().position(|t| t.of == of)
        && let Some(j) = if up { i.checked_sub(1) } else { Some(i + 1) }
        && all.get(j).is_some_and(|t| t.kind == all[i].kind)
    {
        all.swap(i, j);
        let (a, b) = (all[i].left_out, all[j].left_out);
        (all[i].left_out, all[j].left_out) = (b, a);
    }
    all
}

pub fn order_toml(was: &[OwnName], shown: &[Thing]) -> String {
    names_toml(&listed(was, shown))
}

fn names_toml(names: &[OwnName]) -> String {
    let one = |n: &OwnName| format!("{{ of = {}, name = {} }}", toml_string(&n.of), toml_string(&n.name));
    format!("[{}]", names.iter().map(one).collect::<Vec<_>>().join(", "))
}

static SEEN: Mutex<Option<(PcCfg, Overview)>> = Mutex::new(None);
static LOOKING: AtomicBool = AtomicBool::new(false);

pub fn look(own: &PcCfg) {
    if LOOKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let own = own.clone();
    let begun = std::thread::Builder::new().name("settings-pc".into()).spawn(move || {
        let now = crate::sensors::overview(&own);
        if crate::sensors::on_wifi() {
            crate::setup::wall::look();
        }
        if let Ok(mut seen) = SEEN.lock() {
            *seen = Some((own, now));
        }
        LOOKING.store(false, Ordering::SeqCst);
    });
    if begun.is_err() {
        LOOKING.store(false, Ordering::SeqCst);
    }
}

pub fn seen(own: &PcCfg) -> Option<Overview> {
    SEEN.lock().ok()?.as_ref().filter(|(with, _)| with == own).map(|(_, seen)| seen.clone())
}

const LINE: f32 = 24.0;
const WORDS_X: f32 = 150.0;
pub const FIELD_H: f32 = 32.0;
const NAME_W: f32 = 230.0;
const NAME_STEP: f32 = 42.0;
const HEAD_STEP: f32 = 30.0;
const ARROW: f32 = 28.0;
const NUMBER_W: f32 = 84.0;
const NUMBER_CELL: f32 = 196.0;
const NUMBER_STEP: f32 = 66.0;
const LABEL_STEP: f32 = 21.0;
const BLOCK_TOP: f32 = 58.0;

fn found(seen: &Overview) -> Vec<(&'static str, String)> {
    let pc = &seen.pc;
    let join = |parts: Vec<Option<String>>| parts.into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let gb = |v: f64| format!("{v:.0} GB");
    let slots = pc.sticks.iter().enumerate().map(|(i, s)| s.name(i + 1)).collect::<Vec<_>>().join(", ");
    let of = |kind: ThingKind| seen.things.iter().filter(move |t| t.kind == kind);
    let disks: Vec<String> = pc.drives.iter().map(crate::sensors::disks::Drive::shown).collect();
    let fans = of(ThingKind::Fan).count();
    let mut out = vec![
        (k!("Processor"), join(vec![Some(pc.cpu.clone()), seen.cpu_max.filter(|_| !pc.cpu.is_empty()).map(|w| trf("up to {} W", &[&w.round()]))])),
        (k!("Graphics card"), join(vec![Some(pc.gpu.clone()), pc.vram.map(gb), pc.gpu_max.map(|w| trf("up to {} W", &[&w.round()]))])),
        (k!("Memory"), join(vec![pc.ram.map(|v| format!("{} {}", gb(v), pc.sticks.first().map_or("", |s| &s.ddr)).trim_end().to_string()), Some(pc.ram_speed()), Some(crate::sensors::smbios::models(&pc.sticks)), Some(slots)])),
        (k!("Disks"), disks.join(", ")),
        (k!("Fans"), if fans > 0 { fans.to_string() } else { String::new() }),
    ];
    out.retain(|(_, t)| !t.is_empty());
    out.push(("HWiNFO", tr(state_words(seen.hwinfo)).to_string()));
    out
}

pub fn state_words(state: &str) -> &'static str {
    match state {
        "ok" => k!("Sends its readings"),
        "waiting" => k!("Runs, but sends nothing"),
        "stale" => k!("Has stopped sending"),
        "closed" => k!("Closed"),
        "none" => k!("Not on this PC"),
        _ => k!("Looking…"),
    }
}

const ADVICE_H: f32 = 118.0;

pub fn found_height(seen: &Overview) -> f32 {
    BLOCK_TOP + found(seen).len() as f32 * LINE + ADVICE_H
}

pub fn draw_found(p: &mut Painter, ptr: &Pointer, r: RectF, seen: &Overview, hits: &mut Vec<(RectF, PcHit)>) {
    let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
    let label = TextStyle { size: 12.5, color: faint(0xA8), ..TextStyle::default() };
    let words = TextStyle { size: 12.5, color: ink(), ..TextStyle::default() };
    let mut y = r.y + BLOCK_TOP;
    for (what, said) in found(seen) {
        p.text(tr(what), RectF { x, y, w: WORDS_X - 10.0, h: 18.0 }, &label);
        p.text(&said, RectF { x: x + WORDS_X, y, w: w - WORDS_X, h: 18.0 }, &words);
        y += LINE;
    }
    let (words, buttons) = advice(seen, &helpers::state(Helper::Hwinfo), arrange::state(), helpers::hwinfo().is_some());
    let note = TextStyle { size: 12.0, color: faint(0xA8), ellipsis: false, ..TextStyle::default() };
    p.text(&words, RectF { x, y: y + 4.0, w, h: 52.0 }, &note);
    let mut x = x;
    for (label, hit) in buttons {
        let b = widgets::button(p, ptr, x, y + 64.0, tr(label));
        x += b.w + 10.0;
        hits.push((b, hit));
    }
}

fn advice(seen: &Overview, getting: &Getting, setting: State, here: bool) -> (String, Vec<(&'static str, PcHit)>) {
    if *getting == Getting::Now {
        return (tr("Installing… Windows may ask for permission.").into(), Vec::new());
    }
    if let State::Now(step) = setting {
        let (n, words) = step.words();
        return (if n == 0 { tr(words).into() } else { format!("{n}/4 · {}", tr(words)) }, Vec::new());
    }
    let state = seen.hwinfo;
    let set = if here { (k!("Set HWiNFO up"), PcHit::SetHwinfo) } else { (k!("Install and set up HWiNFO"), PcHit::GetHwinfo) };
    let start = (here && matches!(state, "none" | "closed") && seen.set_up.count > 0).then_some((k!("Start HWiNFO"), PcHit::StartHwinfo));
    let back = (seen.set_up.before && state == "ok").then_some((k!("As it was before"), PcHit::BackHwinfo));
    let page = (!here).then_some((k!("HWiNFO's page"), PcHit::Hwinfo));
    let buttons = start.into_iter().chain([set, (k!("Guide"), PcHit::Guide)]).chain(back).chain(page).collect();
    let words = match (getting, setting) {
        (Getting::Failed(why), _) if !here => why.clone(),
        (_, State::Failed(why)) if !seen.set_up.reason.is_empty() && !matches!(why, Why::Refused | Why::NotHere) => format!("{} ({})", tr(why.words()), seen.set_up.reason),
        (_, State::Failed(why)) => tr(why.words()).into(),
        (_, State::PutBack) => tr("HWiNFO is as it was before Adareva set it up.").into(),
        (_, State::Done) if state != "ok" => tr("HWiNFO is set up; its values come in a moment.").into(),
        _ => match state {
            "ok" if seen.set_up.count > 0 => told(seen),
            "ok" => tr("The button ticks what the panel shows and nothing else, so HWiNFO sends no more than that. How it was before can come back.").into(),
            "waiting" => tr(gap_words(seen.gap)).into(),
            "stale" => tr("HWiNFO has sent nothing new for a while. The button starts it again.").into(),
            "" => String::new(),
            _ => tr("Without it the panel shows what Windows tells. It adds the processor's temperature, the fans, voltages and the frame rate.").into(),
        },
    };
    (words, buttons)
}

fn told(seen: &Overview) -> String {
    let missing: Vec<&str> = crate::sensors::panel::RULES.iter().filter(|r| seen.set_up.missing.iter().any(|m| m == r.field)).map(|r| if crate::i18n::is_turkish() { r.what.0 } else { r.what.1 }).collect();
    if seen.sends + 2 < seen.set_up.count as usize {
        return trf("HWiNFO sends {} of the {} values chosen for the panel. After an update of HWiNFO the button chooses them again.", &[&seen.sends, &seen.set_up.count]);
    }
    let came = trf("{} values come from HWiNFO, chosen by Adareva. It starts with Windows by itself.", &[&seen.set_up.count]);
    if missing.is_empty() { came } else { format!("{came} {}", trf("This PC doesn't measure: {}.", &[&missing.join(", ")])) }
}

pub fn gap_words(gap: Option<Gap>) -> &'static str {
    match gap {
        Some(Gap::NoTicks) => k!("HWiNFO runs, but no value is ticked in it for sending. The button ticks what the panel needs."),
        Some(Gap::Off) => k!("HWiNFO runs, but “Enable reporting to Gadget” is off in it. The button turns it on."),
        _ => k!("HWiNFO runs, but its Sensors window isn't open, or it waits for an answer. The button puts all that right."),
    }
}

const KINDS: [(ThingKind, &str); 3] = [(ThingKind::Fan, k!("Fans")), (ThingKind::Disk, k!("Disks")), (ThingKind::Memory, k!("Memory"))];

enum Line<'a> {
    Head(&'static str),
    Thing(&'a Thing, bool, bool),
}

fn lines(seen: &Overview) -> (Vec<(f32, Line<'_>)>, f32) {
    let (mut out, mut y) = (Vec::new(), BLOCK_TOP);
    for (kind, title) in KINDS {
        let all: Vec<&Thing> = seen.things.iter().filter(|t| t.kind == kind).collect();
        if all.is_empty() {
            continue;
        }
        out.push((y, Line::Head(title)));
        y += HEAD_STEP;
        let moves = kind != ThingKind::Memory;
        for (i, t) in all.iter().enumerate() {
            out.push((y, Line::Thing(t, moves && i > 0, moves && i + 1 < all.len())));
            y += NAME_STEP;
        }
    }
    (out, y)
}

pub fn names_height(seen: &Overview) -> f32 {
    let (lines, end) = lines(seen);
    end + if lines.is_empty() { LINE } else { 0.0 } + 10.0
}

pub fn field_top(entry: &Entry, seen: &Overview, w: f32) -> f32 {
    match entry {
        Entry::Name(of) => lines(seen).0.iter().find(|(_, l)| matches!(l, Line::Thing(t, ..) if t.of == *of)).map_or(0.0, |(y, _)| *y),
        Entry::Number(n) => number_place(Number::ALL.iter().position(|x| x == n).unwrap_or(0), w).1 + LABEL_STEP,
        Entry::Search => 0.0,
    }
}

pub fn draw_names(p: &mut Painter, ptr: &Pointer, r: RectF, seen: &Overview, typing: Option<&Typing>, hits: &mut Vec<(RectF, PcHit)>) {
    let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
    let (lines, end) = lines(seen);
    if lines.is_empty() {
        let st = TextStyle { size: 12.0, color: faint(0x9E), ..TextStyle::default() };
        p.text(tr("They appear here once something reads them."), RectF { x, y: r.y + end, w, h: 18.0 }, &st);
    }
    let head = TextStyle { size: 12.5, weight: 600, color: faint(0xC8), ..TextStyle::default() };
    for (top, line) in lines {
        let y = r.y + top;
        match line {
            Line::Head(title) => p.text(tr(title), RectF { x, y: y + 2.0, w, h: 18.0 }, &head),
            Line::Thing(t, up, down) => {
                draw_thing(p, ptr, RectF { x, y, w, h: FIELD_H }, t, typing, hits);
                for (goes_up, there, glyph) in [(true, up, '\u{E70E}'), (false, down, '\u{E70D}')] {
                    if !there {
                        continue;
                    }
                    let b = RectF { x: x + w - if goes_up { 2.0 * ARROW + 2.0 } else { ARROW }, y: y + 2.0, w: ARROW, h: ARROW };
                    let look = ptr.look(b);
                    if look != widgets::Look::Idle {
                        p.round_rect(b, R_CONTROL, widgets::lit(0x10, look));
                    }
                    p.icon(glyph, b, 11.0, faint(if look == widgets::Look::Idle { 0xA8 } else { 0xFF }));
                    hits.push((b, PcHit::Move(t.of.clone(), goes_up)));
                }
            }
        }
    }
}

fn draw_thing(p: &mut Painter, ptr: &Pointer, r: RectF, t: &Thing, typing: Option<&Typing>, hits: &mut Vec<(RectF, PcHit)>) {
    let field = RectF { x: r.x + r.w - 2.0 * ARROW - 14.0 - NAME_W, w: NAME_W, ..r };
    let words = RectF { w: field.x - r.x - 16.0, ..r };
    let (name, now) = (TextStyle { size: 13.0, color: if t.left_out { faint(0x80) } else { ink() }, ..TextStyle::default() }, TextStyle { size: 11.5, color: faint(0x8C), ..TextStyle::default() });
    let what = if t.what.is_empty() || t.what == t.plain { t.plain.clone() } else { format!("{} · {}", t.plain, t.what) };
    let reads = match t.kind {
        ThingKind::Fan => trf("{} rpm", &[&t.now]),
        _ => t.now.clone(),
    };
    let reads = if t.left_out { format!("{reads} · {}", tr("no room for it on the panel")) } else { reads };
    p.text(&what, RectF { y: r.y - 1.0, h: 18.0, ..words }, &name);
    p.text(&reads, RectF { y: r.y + 16.0, h: 16.0, ..words }, &now);
    let entry = Entry::Name(t.of.clone());
    draw_field(p, ptr, field, &t.own, &t.plain, typing.filter(|x| x.entry == entry));
    hits.push((field, PcHit::Field(entry)));
}

const DEVICE_STEP: f32 = 34.0;

pub fn devices_height(devices: &[Device]) -> f32 {
    BLOCK_TOP + devices.len().max(1) as f32 * DEVICE_STEP + 6.0
}

pub fn draw_devices(p: &mut Painter, ptr: &Pointer, r: RectF, devices: &[Device], hits: &mut Vec<(RectF, PcHit)>) {
    let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
    let mut y = r.y + BLOCK_TOP;
    let small = TextStyle { size: 12.0, color: faint(0x9E), ..TextStyle::default() };
    if devices.is_empty() {
        p.text(tr("None yet. Open the Wi-Fi address on a phone or tablet."), RectF { x, y, w, h: 18.0 }, &small);
        return;
    }
    for d in devices.iter().rev() {
        let row = RectF { x, y, w, h: 28.0 };
        p.icon('\u{E8EA}', RectF { w: 18.0, ..row }, 14.0, faint(0xA8));
        p.text(&d.name, RectF { x: x + 28.0, w: w * 0.55, ..row }, &TextStyle { size: 13.0, color: ink(), ..TextStyle::default() });
        let since = chrono::DateTime::from_timestamp(d.since, 0).map(|t| t.with_timezone(&chrono::Local).date_naive());
        if let Some(day) = since {
            use chrono::Datelike;
            let day = crate::calendar::dates::Day { year: day.year(), month: day.month() as u8, day: day.day() as u8 };
            p.text(&trf("since {}", &[&day.text("d MMMM yyyy")]), RectF { x: x + w * 0.55 + 36.0, w: w * 0.45 - 76.0, ..row }, &TextStyle { align: crate::ui::painter::Align::Right, ..small });
        }
        let b = RectF { x: x + w - 28.0, w: 28.0, ..row };
        widgets::cross(p, ptr, b, 10.0);
        hits.push((b, PcHit::Forget(d.key.clone())));
        y += DEVICE_STEP;
    }
}

fn numbers_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET) / NUMBER_CELL).max(1.0) as usize
}

fn number_place(i: usize, w: f32) -> (f32, f32) {
    let per = numbers_in_row(w);
    (INSET + (i % per) as f32 * NUMBER_CELL, BLOCK_TOP + (i / per) as f32 * NUMBER_STEP)
}

pub fn numbers_height(w: f32) -> f32 {
    BLOCK_TOP + Number::ALL.len().div_ceil(numbers_in_row(w)) as f32 * NUMBER_STEP + 8.0
}

pub fn draw_numbers(p: &mut Painter, ptr: &Pointer, r: RectF, seen: &Overview, cfg: &PcCfg, typing: Option<&Typing>, hits: &mut Vec<(RectF, PcHit)>) {
    let label = TextStyle { size: 12.0, color: faint(0xC8), ..TextStyle::default() };
    for (i, n) in Number::ALL.into_iter().enumerate() {
        let (x, y) = number_place(i, r.w);
        let (x, y) = (r.x + x, r.y + y);
        p.text(tr(n.label()), RectF { x, y, w: NUMBER_CELL - 12.0, h: 17.0 }, &label);
        let entry = Entry::Number(n);
        let field = RectF { x, y: y + LABEL_STEP, w: NUMBER_W, h: FIELD_H };
        let hint = n.usual(seen).map(|v| v.to_string()).unwrap_or_default();
        draw_field(p, ptr, field, &text_of(&entry, seen, cfg), &hint, typing.filter(|t| t.entry == entry));
        p.text(n.unit(), RectF { x: field.x + field.w + 8.0, y: field.y, w: 40.0, h: FIELD_H }, &label);
        hits.push((field, PcHit::Field(entry)));
    }
}

fn draw_field(p: &mut Painter, ptr: &Pointer, r: RectF, text: &str, hint: &str, typing: Option<&Typing>) {
    draw_field_in(p, ptr, r, RectF { x: r.x + 10.0, w: r.w - 20.0, ..r }, text, hint, typing);
}

pub fn draw_field_in(p: &mut Painter, ptr: &Pointer, r: RectF, inner: RectF, text: &str, hint: &str, typing: Option<&Typing>) {
    let st = TextStyle { size: 13.0, color: ink(), ..TextStyle::default() };
    let Some(t) = typing else {
        p.round_rect(r, R_CONTROL, widgets::lit(0x0F, ptr.look(r)));
        p.round_rect_stroke(r, R_CONTROL, 1.0, faint(0x18));
        let (said, color) = if text.is_empty() { (hint, faint(0x70)) } else { (text, ink()) };
        p.text(said, inner, &TextStyle { color, ..st });
        return;
    };
    p.round_rect(r, R_CONTROL, if widgets::is_light() { crate::config::Rgba(0xFF, 0xFF, 0xFF, 0xF0) } else { crate::config::Rgba(0x1A, 0x1A, 0x1A, 0xE0) });
    p.round_rect_stroke(r, R_CONTROL, 1.5, p.theme.accent);
    let now = t.text.as_str();
    let to = |p: &Painter, at: usize| if at == 0 { 0.0 } else { width(p, &now[..at], &st) };
    let caret = to(p, t.text.caret());
    let shift = (caret - inner.w + 2.0).max(0.0);
    let ends = now.char_indices().map(|(at, _)| at).chain([now.len()]);
    *t.places.borrow_mut() = ends.map(|at| (at, inner.x - shift + to(p, at))).collect();
    p.push_clip(inner);
    let chosen = t.text.selection();
    if !chosen.is_empty() {
        let (a, b) = (to(p, chosen.start), to(p, chosen.end));
        let c = p.theme.accent;
        p.round_rect(RectF { x: inner.x - shift + a, y: r.y + 7.0, w: b - a, h: r.h - 14.0 }, 2.0, crate::config::Rgba(c.0, c.1, c.2, 0x80));
    }
    if now.is_empty() {
        p.text(hint, inner, &TextStyle { color: faint(0x50), ..st });
    } else {
        let w = width(p, now, &st) + 4.0;
        p.text(now, RectF { x: inner.x - shift, w: w.max(inner.w), ..inner }, &st);
    }
    p.round_rect(RectF { x: inner.x - shift + caret, y: r.y + 8.0, w: 1.5, h: r.h - 16.0 }, 0.75, ink());
    p.pop_clip();
}

fn width(p: &Painter, s: &str, st: &TextStyle) -> f32 {
    p.text_width(&format!("{s}|"), st) - p.text_width("|", st)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::sensors::arrange::Step as SetStep;
    use crate::sensors::disks::Drive;
    use crate::sensors::pc::Pc;
    use crate::sensors::smbios::Stick;

    fn thing(kind: ThingKind, of: &str, plain: &str, own: &str, what: &str, now: &str) -> Thing {
        Thing { of: of.into(), kind, plain: plain.into(), own: own.into(), what: what.into(), now: now.into(), left_out: false }
    }

    pub fn some_pc() -> Overview {
        let d = |letter, model: &str, label: &str| Drive { letter, model: model.into(), label: label.into(), system: letter == 'C', spins: false };
        let stick = |slot: &str| Stick { slot: slot.into(), gb: 16.0, speed: 6000, ddr: "DDR5".into(), model: "G.Skill F5-6000J3038F16G".into() };
        Overview {
            pc: Pc {
                cpu: "AMD Ryzen 7 7800X3D".into(),
                gpu: "NVIDIA GeForce RTX 4070".into(),
                ram: Some(32.0),
                vram: Some(12.0),
                gpu_max: Some(200.0),
                sticks: vec![stick("A2"), stick("B2")],
                drives: vec![d('C', "Samsung SSD 990 PRO 2TB", ""), d('D', "WDC WD10EZEX-08WN4A0", "Films")],
                ..Pc::default()
            },
            hwinfo: "ok",
            sends: 38,
            gap: None,
            set_up: Default::default(),
            cpu_max: Some(162.0),
            things: vec![
                thing(ThingKind::Fan, "Pump", "Pump", "", "Pump", "2650"),
                thing(ThingKind::Fan, "CPU", "CPU", "Radiator", "CPU", "1180"),
                thing(ThingKind::Fan, "Chassis1", "Case 1", "", "Chassis1", "950"),
                thing(ThingKind::Disk, "C", "C: Windows", "", "Samsung SSD 990 PRO 2TB", "41°"),
                thing(ThingKind::Disk, "D", "D: Films", "", "WDC WD10EZEX-08WN4A0", "33°"),
                thing(ThingKind::Memory, "DIMM [#1]", "DIMM A2", "", "G.Skill F5-6000J3038F16G · 16 GB", "44°"),
            ],
        }
    }

    fn own(of: &str, name: &str) -> OwnName {
        OwnName { of: of.into(), name: name.into() }
    }

    #[test]
    fn a_name_moves_nothing_and_forgets_nothing() {
        let seen = some_pc();
        let cfg = PcCfg { names: vec![own("cpu", "Radiator"), own("Z:", "Backup"), own("#1", "")], ..PcCfg::default() };
        let (key, value) = change(&Entry::Name("Chassis1".into()), " Rear \"fan\" ", &seen, &cfg).unwrap();
        assert_eq!(key, "names");
        let text = crate::settings::edit::set_value("", TABLE, key, &value);
        let now = crate::config::parse(&text).unwrap().sensors.pc.names;
        assert_eq!(now, [own("Pump", ""), own("CPU", "Radiator"), own("Chassis1", "Rear \"fan\""), own("C", ""), own("D", ""), own("DIMM [#1]", ""), own("Z:", "Backup")]);
        assert_eq!(change(&Entry::Name("CPU".into()), "Radiator ", &seen, &cfg), None, "nothing new");
        assert!(change(&Entry::Name("CPU".into()), "", &seen, &cfg).unwrap().1.contains(r#"{ of = "CPU", name = "" }"#));
    }

    #[test]
    fn a_thing_goes_up_and_down_among_its_kind() {
        let seen = some_pc();
        let order = |all: &[Thing]| all.iter().map(|t| t.of.clone()).collect::<Vec<_>>();
        assert_eq!(order(&moved(&seen.things, "Chassis1", true))[..3], ["Pump", "Chassis1", "CPU"]);
        assert_eq!(order(&moved(&seen.things, "Chassis1", false)), order(&seen.things), "the last fan doesn't go among the disks");
        assert_eq!(order(&moved(&seen.things, "Pump", true)), order(&seen.things));
        let mut many = seen.things.clone();
        many[2].left_out = true;
        let now = moved(&many, "Chassis1", true);
        assert_eq!((now[1].of.as_str(), now[1].left_out, now[2].left_out), ("Chassis1", false, true));
        assert!(order_toml(&[], &now).starts_with(r#"[{ of = "Pump", name = "" }, { of = "Chassis1", name = "" }, { of = "CPU", name = "Radiator" }"#));
    }

    #[test]
    fn numbers_are_written_and_the_lights_stay_in_order() {
        let (seen, cfg) = (some_pc(), PcCfg::default());
        let to = |n: Number, typed: &str, cfg: &PcCfg| change(&Entry::Number(n), typed, &seen, cfg);
        assert_eq!(to(Number::Psu, "750", &cfg), Some(("psu", "750".into())));
        assert_eq!(to(Number::Psu, "", &cfg), None);
        assert_eq!(to(Number::Psu, "", &PcCfg { psu: 750, ..PcCfg::default() }), Some(("psu", "0".into())));
        assert_eq!(to(Number::Ram, "6400", &cfg), Some(("ram", "\"6400 MT/s\"".into())));
        let fast = PcCfg { ram: "6400 MT/s".into(), ..PcCfg::default() };
        assert_eq!((to(Number::Ram, "6400", &fast), to(Number::Ram, "", &fast)), (None, Some(("ram", "\"\"".into()))));
        assert_eq!((Number::CpuMax.usual(&seen), Number::GpuMax.usual(&seen), Number::Ram.usual(&seen), Number::Psu.usual(&seen)), (Some(162), Some(200), Some(6000), None), "found by itself, in grey");
        assert_eq!(to(Number::Yellow, "55", &cfg), Some(("light", "[55, 85]".into())));
        let low = PcCfg { light: vec![55, 65], ..PcCfg::default() };
        assert_eq!(to(Number::Yellow, "80", &low), Some(("light", "[80, 80]".into())));
        assert_eq!(to(Number::Red, "50", &low), Some(("light", "[50, 50]".into())));
        assert_eq!(to(Number::Red, "", &PcCfg { light: vec![70, 65], ..PcCfg::default() }), Some(("light", "[]".into())), "as without a setting");
        let text = crate::settings::edit::set_value("", TABLE, "light", "[55, 65]");
        assert_eq!(crate::config::parse(&text).unwrap().sensors.pc.light, [55, 65]);
    }

    #[test]
    fn a_field_takes_what_belongs_in_it() {
        let mut t = Typing::start(Entry::Number(Number::Psu), "750");
        assert_eq!((t.char('8'), t.char('x'), t.char('5'), t.char('0')), (Step::Changed, Step::Nothing, Step::Changed, Step::Changed));
        assert_eq!(t.text.as_str(), "850", "typing takes the place of what was chosen");
        assert_eq!((t.char('1'), t.char('2'), t.char('3')), (Step::Changed, Step::Changed, Step::Nothing), "no more than five digits");
        let mut t = Typing::start(Entry::Name("CPU".into()), "");
        "Ön üst fan".chars().for_each(|c| assert_eq!(t.char(c), Step::Changed));
        t.key(VK_HOME, false, false);
        t.key(VK_DELETE, false, false);
        t.char('ö');
        assert_eq!(t.text.as_str(), "ön üst fan");
        t.char('\u{1}');
        t.paste("  Rear\r\nother line");
        assert_eq!(t.text.as_str(), "Rear");
        t.paste(&"x".repeat(100));
        assert_eq!(t.text.as_str().chars().count(), NAME_MOST);
        assert_eq!((t.char('\r'), t.char('\u{1b}'), t.char('\t'), t.char('\u{16}')), (Step::Keep, Step::Leave, Step::Next, Step::Paste));
        let seen = some_pc();
        assert_eq!(beside(&Entry::Name("DIMM [#1]".into()), &seen, false), Some(Entry::Number(Number::CpuMax)));
        assert_eq!(beside(&Entry::Number(Number::CpuMax), &seen, true), Some(Entry::Name("DIMM [#1]".into())));
        assert_eq!((beside(&Entry::Number(Number::Red), &seen, false), beside(&Entry::Name("Pump".into()), &seen, true)), (None, None));
    }

    #[test]
    fn the_mouse_puts_the_caret_between_letters() {
        let mut t = Typing::start(Entry::Name("CPU".into()), "Fan");
        *t.places.borrow_mut() = vec![(0, 100.0), (1, 108.0), (2, 116.0), (3, 124.0)];
        t.point(109.0, false);
        assert_eq!((t.text.caret(), t.text.selected()), (1, ""));
        t.point(500.0, true);
        assert_eq!(t.text.selected(), "an");
    }

    #[test]
    fn hwinfos_next_step_is_one_button() {
        let ways = |state: &'static str, count: u32, getting: Getting, setting: State, here: bool| {
            let seen = Overview { hwinfo: state, set_up: arrange::Found { count, before: count > 0, missing: vec!["gpu.v12".into()], ..Default::default() }, gap: Some(Gap::NoTicks), ..some_pc() };
            let (words, buttons) = advice(&seen, &getting, setting, here);
            assert!(!words.is_empty(), "{state}");
            (words, buttons.into_iter().map(|(_, h)| h).collect::<Vec<_>>())
        };
        let of = |state, count, here| ways(state, count, Getting::No, State::No, here).1;
        assert_eq!(of("none", 0, false), [PcHit::GetHwinfo, PcHit::Guide, PcHit::Hwinfo]);
        assert_eq!(of("none", 0, true), [PcHit::SetHwinfo, PcHit::Guide], "it is there and has never run");
        assert_eq!(of("closed", 38, true), [PcHit::StartHwinfo, PcHit::SetHwinfo, PcHit::Guide]);
        assert_eq!(of("waiting", 0, true), [PcHit::SetHwinfo, PcHit::Guide]);
        assert_eq!(of("ok", 0, true), [PcHit::SetHwinfo, PcHit::Guide]);
        assert_eq!(of("ok", 38, true), [PcHit::SetHwinfo, PcHit::Guide, PcHit::BackHwinfo]);
        assert_eq!(ways("ok", 38, Getting::No, State::Done, true).0, "38 values come from HWiNFO, chosen by Adareva. It starts with Windows by itself. This PC doesn't measure: GPU 12 V input.");
        assert!(ways("ok", 45, Getting::No, State::No, true).0.starts_with("HWiNFO sends 38 of the 45 values"), "an update calls some otherwise");
        assert_eq!(ways("none", 0, Getting::Failed("no".into()), State::No, false), ("no".into(), vec![PcHit::GetHwinfo, PcHit::Guide, PcHit::Hwinfo]), "once more");
        assert!(ways("none", 0, Getting::Now, State::No, false).1.is_empty());
        assert_eq!(ways("waiting", 0, Getting::Done, State::Now(SetStep::Looking), true), ("2/4 · Looking at what this PC measures. It takes a minute…".into(), vec![]));
        assert_eq!(ways("waiting", 0, Getting::Done, State::Failed(Why::Silent), true).1, [PcHit::SetHwinfo, PcHit::Guide]);
        let odd = Overview { set_up: arrange::Found { reason: "2/4: no".into(), ..Default::default() }, ..some_pc() };
        let words = |why| advice(&odd, &Getting::No, State::Failed(why), true).0;
        assert!(words(Why::Odd).ends_with("(2/4: no)") && words(Why::Silent).contains("2/4") && !words(Why::Refused).contains("2/4"), "why it was, for whoever is asked for help");
    }

    #[test]
    fn what_was_found_is_told_with_its_numbers() {
        let seen = some_pc();
        let all: Vec<String> = found(&seen).into_iter().map(|(l, t)| format!("{l}: {t}")).collect();
        assert!(all.contains(&"Memory: 32 GB DDR5 · 6000 MT/s · 2 × G.Skill F5-6000J3038F16G · DIMM A2, DIMM B2".to_string()), "{all:?}");
        assert!(all.contains(&"Processor: AMD Ryzen 7 7800X3D · up to 162 W".to_string()), "{all:?}");
        assert!(all.contains(&"Graphics card: NVIDIA GeForce RTX 4070 · 12 GB · up to 200 W".to_string()) && all.contains(&"Fans: 3".to_string()));
        assert_eq!(found(&Overview::default()).len(), 1, "nothing is known yet: only that it looks");
    }
}
