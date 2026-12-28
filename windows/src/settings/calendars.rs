use crate::calendar::feeds::{self, Check, Feed};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use super::widgets::{self, Pointer, faint};
use crate::ui::painter::{Align, Painter, TextStyle};

pub struct Provider {
    pub name: &'static str,
    pub page: &'static str,
    pub steps: [&'static str; 3],
}

pub const PROVIDERS: [Provider; 3] = [
    Provider {
        name: "Google",
        page: "https://calendar.google.com/calendar/r/settings",
        steps: [
            k!("Open Google Calendar's settings with the button below."),
            k!("On the left, under \u{201C}Settings for my calendars\u{201D}, pick a calendar."),
            k!("Copy \u{201C}Secret address in iCal format\u{201D}, then press Paste link."),
        ],
    },
    Provider {
        name: "Outlook",
        page: "https://outlook.live.com/calendar/0/options/calendar/SharedCalendars",
        steps: [
            k!("Open Outlook's shared calendar settings with the button below."),
            k!("Under \u{201C}Publish a calendar\u{201D}, pick a calendar and \u{201C}Can view all details\u{201D}, then Publish."),
            k!("Copy the ICS link, then press Paste link."),
        ],
    },
    Provider {
        name: "Todoist",
        page: "https://app.todoist.com/app/settings/integrations",
        steps: [
            k!("Open Todoist's integration settings with the button below."),
            k!("Find \u{201C}Calendar Subscription URL\u{201D} (or a project's \u{201C}Project calendar feed\u{201D})."),
            k!("Copy the link, then press Paste link."),
        ],
    },
];

const OUTLOOK_APP: &str = "microsoft.outlookforwindows_";
const OUTLOOK: usize = 1;
const IN_THE_APP: &str = k!("Open Outlook: Settings (the gear), Calendar, Shared calendars. Not there? Then in the browser.");

pub fn program(chosen: usize) -> Option<String> {
    if chosen == OUTLOOK { super::apps::installed(OUTLOOK_APP) } else { None }
}

const GOOD: Rgba = Rgba(0x5E, 0xD6, 0x7E, 0xFF);
const TROUBLE: Rgba = Rgba(0xFF, 0xC4, 0x4D, 0xFF);
const LINE_H: f32 = 20.0;
const FEED_H: f32 = 30.0;
const FIRST: f32 = 62.0;
const ABOVE_LIST: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CalHit {
    Provider(usize),
    Open(usize),
    Program,
    Paste,
    Remove(usize),
}

pub fn height(feeds: usize) -> f32 {
    ABOVE_LIST + feeds as f32 * FEED_H + 12.0
}

pub fn words(c: &Check) -> (String, Option<Rgba>) {
    match c {
        Check::Idle => (tr("Only read: Adareva never changes your calendar.").into(), None),
        Check::Checking => (tr("Checking the link\u{2026}").into(), None),
        Check::Found { name, events } => (if *events == 1 { trf("Found 1 event in {} \u{2713}", &[name]) } else { trf("Found {} events in {} \u{2713}", &[events, name]) }, Some(GOOD)),
        Check::NotALink => (tr("That isn't a calendar link: copy the link first, then press Paste link.").into(), Some(TROUBLE)),
        Check::NotCalendar => (tr("That link gives a web page, not a calendar: copy the secret (iCal) address.").into(), Some(TROUBLE)),
        Check::NoAnswer => (tr("The link didn't answer: check the internet connection, or copy it again.").into(), Some(TROUBLE)),
        Check::Already => (tr("That calendar is here already.").into(), None),
        Check::TooMany => (tr("Up to 8 calendars can be followed.").into(), Some(TROUBLE)),
    }
}

fn state_of(f: &Feed) -> String {
    match f.count {
        Some(1) => tr("1 event").into(),
        Some(n) => trf("{} events", &[&n]),
        None => tr("Not read yet").into(),
    }
}

fn on_window(c: Rgba) -> Rgba {
    if !super::widgets::is_light() {
        return c;
    }
    let dim = |v: u8| (u16::from(v) * 11 / 20) as u8;
    Rgba(dim(c.0), dim(c.1), dim(c.2), c.3)
}

pub fn draw(p: &mut Painter, ptr: &Pointer, r: RectF, chosen: usize, hits: &mut Vec<(RectF, CalHit)>) {
    let x0 = r.x + widgets::INSET;
    let y = r.y + FIRST;
    let names = PROVIDERS.map(|pr| pr.name);
    let segs = widgets::segments(p, ptr, x0, y + 14.0, &names, Some(chosen));
    hits.extend(segs.into_iter().enumerate().map(|(i, s)| (s, CalHit::Provider(i))));
    let pr = &PROVIDERS[chosen.min(PROVIDERS.len() - 1)];
    let step = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let program = program(chosen).is_some();
    for (k, s) in pr.steps.iter().enumerate() {
        let s = if program && k == 0 { IN_THE_APP } else { s };
        p.text(&format!("{}.  {}", k + 1, tr(s)), RectF { x: x0, y: y + 40.0 + k as f32 * LINE_H, w: r.w - 36.0, h: LINE_H }, &step);
    }
    let by = y + 40.0 + 3.0 * LINE_H + 8.0;
    let mut x = x0;
    let mut button = |p: &mut Painter, words: &str, hit: CalHit| {
        let b = widgets::button(p, ptr, x, by, words);
        x = b.x + b.w + 10.0;
        hits.push((b, hit));
    };
    if program {
        button(p, &trf("Open the {} app", &[&pr.name]), CalHit::Program);
        button(p, tr("In the browser"), CalHit::Open(chosen));
    } else {
        button(p, &trf("Open {}", &[&pr.name]), CalHit::Open(chosen));
    }
    button(p, tr("Paste link"), CalHit::Paste);
    let (said, colour) = words(&feeds::check());
    let st = TextStyle { size: 12.0, weight: if colour.is_some() { 600 } else { 400 }, color: colour.map_or_else(|| faint(0x88), on_window), ..TextStyle::default() };
    p.text(&said, RectF { x: x0, y: by + 40.0, w: r.w - 36.0, h: LINE_H }, &st);
    let mut fy = r.y + ABOVE_LIST;
    for (i, f) in feeds::feeds().iter().enumerate() {
        let line = RectF { x: x0, y: fy, w: r.w - 36.0, h: FEED_H };
        p.circle(line.x + 5.0, line.y + FEED_H / 2.0, 4.0, f.colour);
        let name = TextStyle { size: 12.5, weight: 600, color: faint(0xFF), ellipsis: true, ..TextStyle::default() };
        p.text(&f.name, RectF { x: line.x + 18.0, w: line.w * 0.5, ..line }, &name);
        let soft = TextStyle { size: 12.0, color: faint(0x88), align: Align::Right, ..TextStyle::default() };
        p.text(&state_of(f), RectF { x: line.x + line.w * 0.5, w: line.w * 0.5 - 36.0, ..line }, &soft);
        let x = RectF { x: line.x + line.w - 28.0, w: 28.0, ..line };
        widgets::cross(p, ptr, x, 10.0);
        hits.push((x, CalHit::Remove(i)));
        fy += FEED_H;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "pictures to look at"]
    fn look_calendars() {
        let ev = |start: i64| crate::calendar::ics::Event { title: "".into(), start, end: start, all_day: false };
        feeds::pretend(&["Work", "Todoist"], vec![(0, ev(0)), (0, ev(1)), (1, ev(2))]);
        crate::ui::painter::shot::take("settings-calendars", 640, height(2) as u32, |p| {
            let mut hits = Vec::new();
            draw(p, &Pointer::default(), RectF { x: 0.0, y: 0.0, w: 640.0, h: height(2) }, 0, &mut hits);
        });
        crate::settings::apps::pretend(&[("Outlook", &format!("{OUTLOOK_APP}8wekyb3d8bbwe!Microsoft.OutlookforWindows"))]);
        crate::i18n::set(crate::i18n::Lang::Tr);
        crate::ui::painter::shot::take("settings-calendars-outlook", 640, height(2) as u32, |p| {
            draw(p, &Pointer::default(), RectF { x: 0.0, y: 0.0, w: 640.0, h: height(2) }, OUTLOOK, &mut Vec::new());
        });
    }

    #[test]
    fn each_provider_opens_its_own_settings_over_https() {
        for p in &PROVIDERS {
            assert!(p.page.starts_with("https://"), "{}", p.name);
            assert!(p.steps.iter().all(|s| !s.is_empty()));
        }
        assert!(PROVIDERS[2].steps[1].contains("Calendar Subscription URL"));
    }

    #[test]
    fn outlook_opens_as_a_program_where_it_is_one() {
        assert_eq!(PROVIDERS[OUTLOOK].name, "Outlook");
        let hits = |chosen: usize| {
            let mut hits = Vec::new();
            crate::ui::painter::shot::take("settings-any", 640, height(0) as u32, |p| draw(p, &Pointer::default(), RectF { x: 0.0, y: 0.0, w: 640.0, h: height(0) }, chosen, &mut hits));
            let all: Vec<CalHit> = hits.iter().map(|(_, h)| *h).filter(|h| !matches!(h, CalHit::Provider(_))).collect();
            assert!(hits.windows(2).all(|w| w[1].0.y != w[0].0.y || w[1].0.x >= w[0].0.x + w[0].0.w), "beside each other");
            all
        };
        let id = "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows";
        crate::settings::apps::pretend(&[("Outlook (classic)", "Microsoft.Office.OUTLOOK.EXE.15")]);
        assert_eq!(hits(OUTLOOK), [CalHit::Open(OUTLOOK), CalHit::Paste], "the old one shows no link");
        crate::settings::apps::pretend(&[("Outlook (classic)", "Microsoft.Office.OUTLOOK.EXE.15"), ("Outlook", id)]);
        assert_eq!((program(OUTLOOK).as_deref(), program(0)), (Some(id), None));
        assert_eq!(hits(OUTLOOK), [CalHit::Program, CalHit::Open(OUTLOOK), CalHit::Paste]);
        assert_eq!(hits(0), [CalHit::Open(0), CalHit::Paste]);
        assert!(crate::taskbar::pins::valid_app_id(id));
    }

    #[test]
    fn what_a_link_came_to_is_said_plainly() {
        assert_eq!(words(&Check::Found { name: "Work".into(), events: 12 }), ("Found 12 events in Work \u{2713}".to_string(), Some(GOOD)));
        assert!(words(&Check::Found { name: "W".into(), events: 1 }).0.contains("1 event in"));
        assert_eq!(words(&Check::NotCalendar).1, Some(TROUBLE));
        assert_eq!(words(&Check::Idle).1, None);
        assert_eq!(height(0) + 2.0 * FEED_H, height(2));
    }
}
