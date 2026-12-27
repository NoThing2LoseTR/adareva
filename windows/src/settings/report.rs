use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::widgets::{self, INSET, Pointer, WHITE, faint};
use crate::config::Config;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::monitors::{self, MonitorInfo};
use crate::sensors::Overview;
use crate::ui::painter::{Painter, TextStyle};
use crate::{crash, log, records, scrub, update, winver};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportHit {
    Write,
    Show,
    Place,
    List,
}

type Details = Vec<(&'static str, String)>;

pub fn details(cfg: &Config, seen: &Overview) -> Details {
    let yes = |on: bool, what: &'static str| on.then(|| tr(what));
    let used = [yes(cfg.taskbar.enabled, k!("Dock")), yes(crate::wallpaper::video::is_on(), k!("Video wallpapers")), yes(cfg.sensors.enabled, k!("Sensor screen"))];
    let mut out = vec![
        (k!("Version"), format!("Adareva {}", env!("ADAREVA_VERSION"))),
        (k!("System"), windows(winver::is_11(), winver::build())),
        (k!("Language"), crate::i18n::current().native_name().to_string()),
        (k!("Screens"), screens(&monitors::enumerate())),
        (k!("Graphics card"), seen.pc.gpu.clone()),
        ("HWiNFO", if seen.hwinfo.is_empty() { String::new() } else { tr(super::pc::state_words(seen.hwinfo)).to_string() }),
        (k!("In use"), used.into_iter().flatten().collect::<Vec<_>>().join(", ")),
        (k!("Closed by mistake"), crash::last().unwrap_or_default()),
    ];
    out.retain(|(_, t)| !t.is_empty());
    out
}

fn windows(eleven: bool, build: u32) -> String {
    format!("Windows {} ({build})", if eleven { 11 } else { 10 })
}

fn screens(all: &[MonitorInfo]) -> String {
    let mut all: Vec<&MonitorInfo> = all.iter().collect();
    all.sort_by_key(|m| m.place());
    let one = |m: &&MonitorInfo| format!("{} × {} ({:.0}%)", m.rect.right - m.rect.left, m.rect.bottom - m.rect.top, m.scale * 100.0);
    all.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn text(details: &Details) -> String {
    details.iter().map(|(what, said)| format!("{}: {said}", tr(what))).collect::<Vec<_>>().join("\n")
}

fn form(page: &str, details: &Details, records: &records::Records, eleven: bool) -> String {
    let system = if eleven { "Windows 11" } else { "Windows 10" };
    scrub::form(page, &[("system", system), ("version", env!("ADAREVA_VERSION"))], &format!("\n\n\n---\n{}", text(details)), records)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Open(String),
    Place(String),
}

static BUSY: AtomicBool = AtomicBool::new(false);
static DONE: Mutex<Option<Done>> = Mutex::new(None);

pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

pub fn done() -> Option<Done> {
    DONE.lock().ok()?.take()
}

pub fn start(hit: ReportHit, details: &Details) -> Option<String> {
    let page = update::page()?;
    if hit == ReportHit::List {
        return Some(format!("{page}/issues"));
    }
    if BUSY.swap(true, Ordering::Relaxed) {
        return None;
    }
    let details = details.clone();
    let work = move || {
        let all = records::all();
        let file = match hit {
            ReportHit::Show | ReportHit::Place => records::write(&records::text(&text(&details), &all)),
            _ => records::doorway(&form(page, &details, &all, winver::is_11())),
        };
        match (file, DONE.lock()) {
            (Ok(file), Ok(mut done)) => {
                let file = file.to_string_lossy().into_owned();
                *done = Some(if hit == ReportHit::Place { Done::Place(file) } else { Done::Open(file) });
            }
            (Err(e), _) => log::debug(&format!("report: {e}")),
            _ => {}
        }
        BUSY.store(false, Ordering::Relaxed);
    };
    if let Err(e) = std::thread::Builder::new().name("report".into()).spawn(work) {
        BUSY.store(false, Ordering::Relaxed);
        log::debug(&format!("report: {e}"));
    }
    None
}

const TOP: f32 = 62.0;
const LINE: f32 = 24.0;
const WORDS_X: f32 = 170.0;
const BUTTONS_H: f32 = 42.0;

pub fn height(details: &Details) -> f32 {
    TOP + details.len() as f32 * LINE + 128.0 + BUTTONS_H
}

pub fn draw(p: &mut Painter, ptr: &Pointer, r: RectF, details: &Details, hits: &mut Vec<(RectF, ReportHit)>) {
    let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
    let label = TextStyle { size: 12.5, color: faint(0xA8), ..TextStyle::default() };
    let words = TextStyle { size: 12.5, color: WHITE, ..TextStyle::default() };
    let mut y = r.y + TOP;
    for (what, said) in details {
        p.text(tr(what), RectF { x, y, w: WORDS_X - 10.0, h: 18.0 }, &label);
        p.text(said, RectF { x: x + WORDS_X, y, w: w - WORDS_X, h: 18.0 }, &words);
        y += LINE;
    }
    y += 10.0;
    let write = if busy() { tr("One moment") } else { tr("Write the report") };
    let form = [(write, ReportHit::Write), (tr("See what others reported"), ReportHit::List)];
    let file = [(tr("Show the records"), ReportHit::Show), (tr("Show the file in its folder"), ReportHit::Place)];
    for (row, buttons) in [form, file].into_iter().enumerate() {
        let mut left = x;
        for (words, hit) in buttons {
            let b = widgets::button(p, ptr, left, y + row as f32 * BUTTONS_H, words);
            hits.push((b, hit));
            left += b.w + 10.0;
        }
    }
    y += BUTTONS_H;
    let note = TextStyle { size: 12.0, color: faint(0x90), ..TextStyle::default() };
    for (i, said) in [tr("Nothing is sent before you send it yourself."), tr("Your name, the PC's name, network addresses and the names of your files are left out."), tr("GitHub asks you to sign in; an account is free. Don't write anything private: everyone can read it.")].into_iter().enumerate() {
        p.text(said, RectF { x, y: y + 42.0 + i as f32 * 18.0, w, h: 18.0 }, &note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::RectI;

    fn screen(primary: bool, left: i32, w: i32, h: i32, scale: f32) -> MonitorInfo {
        MonitorInfo { id: String::new(), rect: RectI { left, top: 0, right: left + w, bottom: h }, scale, primary }
    }

    #[test]
    fn the_details_name_the_pc_and_not_the_person() {
        assert_eq!(screens(&[screen(false, -2560, 2560, 1440, 1.0), screen(true, 0, 3840, 2160, 1.5)]), "3840 × 2160 (150%), 2560 × 1440 (100%)");
        assert_eq!(windows(true, 26100), "Windows 11 (26100)");
        let all = details(&Config::default(), &crate::settings::pc::tests::some_pc());
        let said = text(&all);
        assert!(said.contains(env!("ADAREVA_VERSION")) && said.contains("RTX 4070") && said.contains('\n'), "{said}");
        for private in ["USERNAME", "COMPUTERNAME", "USERPROFILE"] {
            if let Ok(v) = std::env::var(private).map(|v| v.to_lowercase())
                && v.len() > 4
            {
                assert!(!said.to_lowercase().contains(&v), "{private} in {said}");
            }
        }
        assert!(!said.contains("Radiator"), "names of one's own stay here");
    }

    #[test]
    fn the_form_opens_with_its_fields_filled() {
        let all = vec![("Version", "Adareva 1.0".to_string()), ("System", "Windows 11 (26100)".to_string())];
        let records = vec![("Latest records".to_string(), (0..900).map(|i| format!("12-24 19:02:11 taskbar: line {i}\n")).collect())];
        let url = form("https://example.org/p", &all, &records, true);
        assert!(url.starts_with("https://example.org/p/issues/new?template=sorun.yml&system=Windows+11&version="), "{url}");
        assert!(url.contains("&what=%0A%0A%0A---%0A") && url.contains("26100%29%0A%0ALatest+records%0A"), "{url}");
        assert!(url.contains("line+899%0A%60%60%60") && !url.contains("line+0%0A"), "the newest lines");
        assert!(url.is_ascii() && (4000..7600).contains(&url.len()), "{}", url.len());
    }
}
