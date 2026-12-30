use std::sync::OnceLock;

use windows::Win32::Globalization::{FoldStringW, MAP_COMPOSITE};
use windows::core::HSTRING;

use super::model::{Control, Page, Row, languages};
use crate::i18n::{Lang, current, fold, tr_in};

const NAME: f32 = 1.0;
const ALSO: f32 = 0.95;
const VALUES: f32 = 0.7;
const PAGE: f32 = 0.6;
const ABOUT: f32 = 0.5;

const MOST: usize = 8;
const MOST_GUIDE: usize = 4;
const NEAR: f32 = 0.55;

const EMPTY: &[&str] = &[
    "nasil", "nedir", "neden", "niye", "nerede", "nereden", "nerde", "nereye", "hangi", "bir", "bu", "su", "ve", "ile", "icin", "mi", "mu", "da", "de", "ki", "ne", "ben", "benim",
    "bana", "beni", "bunu", "istiyorum", "olsun", "olur", "oluyor", "yapilir", "yapabilirim", "yaparim", "yapilabilir", "var", "yok", "gibi", "daha", "cok", "ama", "ya", "veya",
    "how", "to", "do", "does", "did", "the", "an", "is", "are", "can", "my", "me", "of", "in", "on", "at", "it", "its", "and", "or", "what", "where", "when", "why", "with", "for", "be",
    "want", "make", "this", "that", "from", "you", "your", "there",
];

const SAID: &[(&str, &str, &str)] = &[
    ("General", "Start with Windows", k!("autostart,open at startup,when the PC starts")),
    ("General", "Show tray icon", k!("icon by the clock,hide the icon")),
    ("General", "Screen", k!("second monitor,two screens,other monitor")),
    ("General", "The island in fullscreen", k!("hide in games,while watching a film")),
    ("General", "The island over maximised windows", k!("covers the tabs,in the way,browser tabs")),
    ("General", "When nothing is playing", k!("hide the island,make the island disappear,clock at the top")),
    ("General", "Language", k!("change the language")),
    ("General", "Graphics card", k!("gpu,integrated graphics,battery life")),
    ("Appearance", "Theme", k!("colour,dark mode,light mode,black,white")),
    ("Appearance", "Opacity", k!("transparent,see-through,glass")),
    ("Appearance", "Shape", k!("notch,floating island")),
    ("Appearance", "Tab icons", k!("bigger icons,smaller icons,size of the icons")),
    ("Appearance", "Closed width", k!("smaller island,larger island,size of the island")),
    ("Appearance", "Clock size", k!("bigger clock,larger text")),
    ("Behaviour", "Open island", k!("opens by itself,opens by mistake,with a click")),
    ("Behaviour", "Open after hovering", k!("opens too quickly,delay")),
    ("Behaviour", "Close after leaving", k!("closes too quickly")),
    ("Behaviour", "Open island key", k!("shortcut,hotkey")),
    ("Popups", "Heat warning", k!("temperature,overheating,hot")),
    ("Popups", "Saver mode on the battery", k!("power saving,economy mode,game mode,work mode,laptop")),
    ("Taskbar", "Use Adareva's taskbar", k!("dock,turn the dock off,bring back Windows' taskbar,two taskbars")),
    ("Taskbar", "When the dock hides", k!("auto-hide,the taskbar disappears,keep the taskbar in sight,always show")),
    ("Taskbar", "Side", k!("move the taskbar,position")),
    ("Taskbar", "Icons by the clock", k!("hidden icons,system tray,notification area")),
    ("Taskbar", "Size", k!("smaller taskbar,larger taskbar,height")),
    ("Taskbar", "Recycle Bin", k!("trash,deleted files")),
    ("Taskbar", "Network speed always shown", k!("internet speed,download speed")),
    ("Taskbar", "Icon zoom", k!("icons grow,magnify,animation")),
    ("Wallpapers", "Videos as wallpaper", k!("live wallpaper,moving background,animated desktop")),
    ("Wallpapers", "Lock and permission screens", k!("picture on the lock screen")),
    ("Wallpapers", "Play the videos as the screen saver", k!("screensaver,when the PC is idle")),
    ("Tabs", "Search key", k!("shortcut,hotkey")),
    ("Tabs", "Screenshot key", k!("print screen,snipping tool,capture the screen,shortcut")),
    ("Tabs", "New wallpaper every day", k!("background picture")),
    ("Tabs", "Keep screen time", k!("how long an app was used")),
    ("Tabs", "Keep what the PC was busy with", k!("task manager history,what slowed the PC down")),
    ("AI", "Assistants", "ChatGPT,Claude,Gemini,Copilot,Perplexity,Grok,DeepSeek"),
    ("Music", "Synced lyrics", k!("song words,karaoke")),
    ("Music", "Line under the song", k!("equalizer,sound wave,visualizer")),
    ("Music", "Player to follow", "Spotify,YouTube,Apple Music"),
    ("Calendar", "Your calendars", k!("add a calendar,events")),
    ("Clipboard", "Clipboard history", k!("copied text,copy and paste")),
    ("Notifications", "Show notifications", k!("turn notifications off,messages")),
    ("Notifications", "Show what Windows doesn't pop up", k!("notifications appear twice,two notifications")),
    ("Sensor screen", "Phone sensor screen", k!("phone panel,temperatures on the phone,tablet")),
    ("Sensor screen", "Over USB", k!("cable")),
    ("Sensor screen", "This PC", "HWiNFO"),
    ("User guide", "User guide", k!("help,manual,how to use")),
    ("Data & about", "Backup", k!("export,import,move to a new PC,reset Windows")),
    ("Data & about", "Update by itself", k!("automatic update,new version")),
    ("Data & about", "Version", k!("check for updates,what is new")),
    ("Data & about", "What it takes", k!("RAM,memory use,processor use,slow")),
    ("Report a problem", "What goes along", k!("bug,error,crash,records")),
    ("Extra packages", "Filee", k!("file converter,convert files,change the format")),
    ("Extra packages", "FFmpeg", k!("video editor,videos won't open,codec")),
    ("Extra packages", "LibreOffice", k!("open a DOC file,ODT,Office documents")),
    ("Extra packages", "Pandoc", k!("LaTeX,PowerPoint from Word")),
    ("Extra packages", "calibre", k!("Kindle,e-book,MOBI,AZW3")),
    ("Extra packages", "Tesseract", k!("OCR,scanned PDF,text in a picture,DVD subtitles")),
    ("Extra packages", "Ghostscript", k!("EPS,PostScript,print file")),
    ("Extra packages", "WeasyPrint", k!("web page as a PDF,Markdown,e-mail as a PDF")),
    ("Data & about", "Release notes", k!("what's new,what changed,update notes,versions")),
];

fn also(page: &str, label: &str) -> &'static str {
    SAID.iter().find(|(p, l, _)| *p == page && *l == label).map_or("", |s| s.2)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Page(usize),
    Row(usize, usize),
    Guide(usize),
}

fn plain(text: &str) -> String {
    let wide = HSTRING::from(fold(text));
    let mut room = vec![0u16; wide.len() * 4 + 4];
    let n = if wide.is_empty() { 0 } else { unsafe { FoldStringW(MAP_COMPOSITE, &wide, Some(&mut room)) } };
    let apart = if n > 0 { String::from_utf16_lossy(&room[..n as usize]) } else { fold(text) };
    apart.chars().filter(|c| !('\u{300}'..='\u{36F}').contains(c)).map(|c| match c {
        'đ' => 'd',
        'ø' => 'o',
        'ł' => 'l',
        c => c,
    }).collect()
}

fn joins(c: char) -> bool {
    matches!(u32::from(c), 0x0900..=0x0963 | 0x0E31..=0x0E4E | 0x1100..=0x11FF | 0x3099..=0x309A | 0x200C..=0x200D)
}

fn words(text: &str) -> Vec<String> {
    let parts = |t: &str| t.split(|c: char| !c.is_alphanumeric() && !joins(c)).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let text = plain(text);
    let mut all = parts(&text);
    for w in text.split_whitespace().filter(|w| w.contains('-')) {
        all.extend(parts(&w.replace('-', "")));
    }
    all
}

fn unspaced(c: char) -> bool {
    matches!(u32::from(c), 0x0E00..=0x0E7F | 0x3040..=0x30FF | 0x3400..=0x9FFF)
}

fn typed_words(typed: &str) -> Vec<String> {
    let mut all = Vec::new();
    for word in words(typed) {
        let letters: Vec<char> = word.chars().collect();
        for run in letters.chunk_by(|a, b| unspaced(*a) == unspaced(*b)) {
            if unspaced(run[0]) && run.len() > 2 {
                all.extend(run.windows(2).map(String::from_iter));
            } else {
                all.push(String::from_iter(run));
            }
        }
    }
    all.sort();
    all.dedup();
    all
}

fn soft(c: char) -> char {
    match c {
        'k' => 'g',
        't' => 'd',
        'p' => 'b',
        c => c,
    }
}

fn slip(a: &[char], b: &[char]) -> bool {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (&a[start..], &b[start..]);
    let same = |x: &[char], y: &[char]| x == y;
    match ra.len() as i32 - rb.len() as i32 {
        0 => ra.is_empty() || same(&ra[1..], &rb[1..]) || (ra.len() > 1 && ra[0] == rb[1] && ra[1] == rb[0] && same(&ra[2..], &rb[2..])),
        1 => same(&ra[1..], rb),
        -1 => same(ra, &rb[1..]),
        _ => false,
    }
}

fn like(q: &str, w: &str) -> f32 {
    if q == w {
        return 1.0;
    }
    if w.starts_with(q) {
        return if q.chars().count() > 2 || q.chars().any(unspaced) { 0.9 } else { 0.6 };
    }
    if q.chars().any(unspaced) || w.chars().any(unspaced) {
        return if w.contains(q) || (w.chars().count() > 1 && q.contains(w)) { 0.8 } else { 0.0 };
    }
    let (a, b): (Vec<char>, Vec<char>) = (q.chars().collect(), w.chars().collect());
    let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let stem = b.len() >= 3 && a.len() > b.len() && a.len() - b.len() <= 6;
    if stem && (shared == b.len() || (shared == b.len() - 1 && a[shared] == soft(b[shared]))) {
        return 0.8;
    }
    if shared >= 4 && shared * 2 >= a.len() {
        return 0.65;
    }
    if a.len() >= 5 && slip(&a, &b[..b.len().min(a.len())]) || a.len() >= 5 && slip(&a, &b) {
        return 0.5;
    }
    if a.len() >= 4 && w.contains(q) { 0.4 } else { 0.0 }
}

struct Thing {
    place: Place,
    words: Vec<(f32, Vec<String>)>,
}

impl Thing {
    fn score(&self, q: &str) -> f32 {
        let (mut top, mut often) = (0.0, 0);
        for (counts, all) in &self.words {
            for w in all {
                let s = like(q, w);
                top = f32::max(top, counts * s);
                often += u32::from(s >= 0.8);
            }
        }
        if top == 0.0 {
            return 0.0;
        }
        let name = &self.words[0].1;
        let named = name.iter().filter(|w| like(q, w) >= 0.8).count() as f32 / name.len().max(1) as f32;
        top + 0.01 * often.min(10) as f32 + 0.1 * named
    }
}

fn best(things: &[&Thing], typed: &str, most: usize) -> Vec<Place> {
    let mut asked = typed_words(typed);
    if asked.iter().any(|w| !EMPTY.contains(&w.as_str())) {
        asked.retain(|w| !EMPTY.contains(&w.as_str()));
    }
    if asked.iter().all(|w| w.chars().count() < 2 && !w.chars().any(unspaced)) {
        return Vec::new();
    }
    let mut total = vec![0.0; things.len()];
    let mut sum = 0.0;
    for q in &asked {
        let each: Vec<f32> = things.iter().map(|t| t.score(q)).collect();
        let most = each.iter().copied().fold(0.0, f32::max);
        if most == 0.0 {
            continue;
        }
        let found = each.iter().filter(|s| **s >= 0.7 * most).count();
        let says = ((things.len() + 1) as f32 / found as f32).ln().max(0.1);
        sum += says;
        for (t, s) in total.iter_mut().zip(&each) {
            *t += says * s;
        }
    }
    let top = total.iter().copied().fold(0.0, f32::max);
    if sum == 0.0 || top == 0.0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..things.len()).filter(|i| total[*i] >= top * NEAR).collect();
    order.sort_by(|a, b| total[*b].total_cmp(&total[*a]));
    order.into_iter().take(most).map(|i| things[i].place).collect()
}

fn both(lang: Lang, text: &str) -> Vec<String> {
    let mut all = words(tr_in(lang, text));
    all.extend(words(text));
    all
}

fn values(lang: Lang, row: &Row) -> Vec<String> {
    let both = |text| both(lang, text);
    match &row.control {
        Control::Choice { options, .. } => options.iter().flat_map(|(_, name)| both(name)).collect(),
        Control::Language => languages().iter().flat_map(|(_, name)| both(name)).collect(),
        _ => Vec::new(),
    }
}

pub fn settings(pages: &[Page], typed: &str) -> Vec<Place> {
    settings_in(current(), pages, typed)
}

fn settings_in(lang: Lang, pages: &[Page], typed: &str) -> Vec<Place> {
    let both = |text| both(lang, text);
    let things: Vec<Thing> = pages
        .iter()
        .enumerate()
        .flat_map(|(i, page)| {
            let own = Thing { place: Place::Page(i), words: vec![(NAME, both(page.title)), (ABOUT, both(page.subtitle))] };
            let title = both(page.title);
            let rows = page.rows.iter().enumerate().map(move |(j, row)| Thing {
                place: Place::Row(i, j),
                words: vec![(NAME, both(row.label)), (ALSO, both(also(page.title, row.label))), (VALUES, values(lang, row)), (PAGE, title.clone()), (ABOUT, both(row.desc))],
            });
            std::iter::once(own).chain(rows).collect::<Vec<_>>()
        })
        .collect();
    let mut found = best(&things.iter().collect::<Vec<_>>(), typed, MOST);
    let twice = |p: &Place| matches!(p, Place::Row(i, j) if pages[*i].rows[*j].label == pages[*i].title && found.contains(&Place::Page(*i)));
    let drop: Vec<Place> = found.iter().copied().filter(twice).collect();
    found.retain(|p| !drop.contains(p));
    found
}

pub struct GuidePage {
    pub number: u32,
    pub title: &'static str,
    thing: Thing,
}

pub fn guide() -> &'static [GuidePage] {
    guide_in(current())
}

fn guide_in(lang: Lang) -> &'static [GuidePage] {
    static TR: OnceLock<Vec<GuidePage>> = OnceLock::new();
    static EN: OnceLock<Vec<GuidePage>> = OnceLock::new();
    let (all, text) = if lang == Lang::Tr { (&TR, include_str!("../../res/guides/guide-tr.txt")) } else { (&EN, include_str!("../../res/guides/guide-en.txt")) };
    all.get_or_init(|| read(text))
}

fn read(text: &'static str) -> Vec<GuidePage> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.split('\t');
            Some((parts.next()?.parse().ok()?, parts.next()?, parts.next()?))
        })
        .filter(|(_, title, _): &(u32, &str, &str)| !title.contains("CachyOS"))
        .enumerate()
        .map(|(i, (number, title, said))| GuidePage { number, title, thing: Thing { place: Place::Guide(i), words: vec![(NAME, words(title)), (ABOUT, words(said))] } })
        .collect()
}

pub fn in_guide(typed: &str) -> Vec<Place> {
    in_guide_in(current(), typed)
}

fn in_guide_in(lang: Lang, typed: &str) -> Vec<Place> {
    best(&guide_in(lang).iter().map(|p| &p.thing).collect::<Vec<_>>(), typed, MOST_GUIDE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::settings::model::{pages, report_page_as_if, told_on};

    fn shown() -> Vec<Page> {
        let mut c = Config::default();
        c.saver.enabled = true;
        let mut all = told_on(pages(), &c, &[String::from("Main")]);
        if !all.iter().any(|p| p.title == "Report a problem") {
            all.push(report_page_as_if());
        }
        all
    }

    fn name(pages: &[Page], place: Place) -> String {
        match place {
            Place::Page(i) => pages[i].title.into(),
            Place::Row(i, j) => format!("{}/{}", pages[i].title, pages[i].rows[j].label),
            Place::Guide(i) => format!("{i}"),
        }
    }

    fn asks(lang: Lang, questions: &[(&str, &str, usize)]) {
        let pages = shown();
        let mut wrong = Vec::new();
        for (asked, wanted, within) in questions {
            let found: Vec<String> = settings_in(lang, &pages, asked).into_iter().map(|p| name(&pages, p)).collect();
            if !found.iter().take(*within).any(|f| f == wanted) {
                wrong.push(format!("{asked:?}: not {wanted:?} but {found:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_setting_is_found_by_how_people_ask_for_it() {
        asks(Lang::Tr, &[
            ("görev çubuğu gizlemesi nasıl kapanıyor", "Taskbar/When the dock hides", 1),
            ("gorev cubugu gizleme", "Taskbar/When the dock hides", 1),
            ("görev çubuğu kayboluyor", "Taskbar/When the dock hides", 1),
            ("otomatik gizle", "Taskbar/When the dock hides", 1),
            ("eski görev çubuğunu geri getir", "Taskbar/Use Adareva's taskbar", 2),
            ("dili değiştir", "General/Language", 1),
            ("ingilizce yap", "General/Language", 1),
            ("saydamlık", "Appearance/Opacity", 1),
            ("rengini değiştir", "Appearance/Theme", 2),
            ("karanlık mod", "Appearance/Theme", 1),
            ("ada çok çabuk açılıyor", "Behaviour/Open after hovering", 2),
            ("ekran görüntüsü tuşu", "Tabs/Screenshot key", 1),
            ("canlı duvar kağıdı", "Wallpapers/Videos as wallpaper", 2),
            ("ekran koruyucu", "Wallpapers/Play the videos as the screen saver", 2),
            ("şarkı sözleri", "Music/Synced lyrics", 1),
            ("telefonda sıcaklık", "Sensor screen/Phone sensor screen", 2),
            ("yedek al", "Data & about/Backup", 1),
            ("güncelleme", "Data & about/Version", 3),
            ("wifi", "Popups/Wi-Fi", 1),
            ("ram", "Data & about/What it takes", 1),
            ("bilgisayar açılınca başlasın", "General/Start with Windows", 1),
            ("oyunda ada görünmesin", "General/The island in fullscreen", 2),
            ("çöp kutusu", "Taskbar/Recycle Bin", 1),
            ("bildirimleri kapat", "Notifications/Show notifications", 3),
            ("görev çubuğunu küçült", "Taskbar/Size", 2),
            ("chatgpt", "AI/Assistants", 1),
            ("hata bildir", "Report a problem/What goes along", 1),
        ]);
        asks(Lang::En, &[
            ("how do I stop the taskbar from hiding", "Taskbar/When the dock hides", 1),
            ("auto-hide", "Taskbar/When the dock hides", 1),
            ("change language", "General/Language", 1),
            ("transparent", "Appearance/Opacity", 1),
            ("dark mode", "Appearance/Theme", 1),
            ("screenshto key", "Tabs/Screenshot key", 1),
            ("live wallpaper", "Wallpapers/Videos as wallpaper", 1),
            ("lyrics", "Music/Synced lyrics", 2),
            ("backup", "Data & about/Backup", 1),
            ("start with windows", "General/Start with Windows", 1),
        ]);
    }

    #[test]
    fn the_dock_that_hides_is_found_in_every_language() {
        let questions = [
            (Lang::De, "Taskleiste ausblenden"),
            (Lang::Es, "ocultar la barra de tareas"),
            (Lang::Fr, "masquer la barre des tâches"),
            (Lang::PtBr, "esconder a barra de tarefas"),
            (Lang::Ru, "скрыть панель задач"),
            (Lang::Vi, "ẩn thanh tác vụ"),
            (Lang::He, "להסתיר את שורת המשימות"),
            (Lang::Hi, "टास्कबार छिपाएँ"),
            (Lang::Ja, "タスクバーを隠す"),
            (Lang::Ko, "작업 표시줄 숨기기"),
            (Lang::ZhCn, "隐藏任务栏"),
            (Lang::ZhTw, "隱藏工作列"),
        ];
        for (lang, asked) in questions {
            asks(lang, &[(asked, "Taskbar/When the dock hides", if lang == Lang::Vi { 3 } else { 1 })]);
        }
    }

    #[test]
    #[ignore = "prints what is asked"]
    fn ask() {
        let pages = shown();
        for one in std::env::var("NP_ASK").unwrap_or_default().split('|').filter(|o| !o.is_empty()) {
            let (lang, asked) = one.split_once(':').unwrap_or(("tr", one));
            let lang = Lang::from_code(lang).unwrap_or(Lang::En);
            println!("{asked}");
            for p in settings_in(lang, &pages, asked) {
                println!("    {}", name(&pages, p));
            }
            for p in in_guide_in(lang, asked) {
                if let Place::Guide(i) = p {
                    println!("    > {} {}", guide_in(lang)[i].number, guide_in(lang)[i].title);
                }
            }
        }
    }

    #[test]
    fn the_guide_is_found_at_its_page() {
        for (lang, asked) in [(Lang::Tr, ["videoyu nasıl keserim", "görev çubuğu", "telefon gri kaldı", "virüs"]), (Lang::En, ["how do I cut a video", "taskbar", "phone stays grey", "virus"])] {
            let first: Vec<u32> = asked.iter().map(|q| in_guide_in(lang, q).first().map_or(0, |p| if let Place::Guide(i) = p { guide_in(lang)[*i].number } else { 0 })).collect();
            println!("{lang:?} {first:?}");
            assert!(first.iter().all(|n| *n > 2), "{first:?}");
        }
        let all = guide_in(Lang::En);
        assert!(all.len() > 45 && all.windows(2).all(|w| w[0].number < w[1].number), "one line for each page, in their order");
    }

    #[test]
    fn a_question_nobody_can_answer_finds_nothing() {
        let pages = shown();
        for q in ["", " ", "a", "qwxzv", "?!", "nasıl"] {
            assert!(settings(&pages, q).len() <= 2, "{q:?}");
        }
        assert!(settings(&pages, "qwxzv").is_empty() && in_guide("qwxzv").is_empty());
    }

    #[test]
    fn what_people_call_them_is_about_rows_there_are() {
        let all: Vec<Page> = pages().into_iter().chain([report_page_as_if()]).collect();
        for (page, label, words) in SAID {
            let there = *label == "Update by itself" || all.iter().any(|p| p.title == *page && p.rows.iter().any(|r| r.label == *label));
            assert!(there, "{page}/{label}");
            assert!(words.split(',').all(|w| !w.is_empty() && w.trim() == w), "{page}/{label}: {words:?}");
        }
    }

    #[test]
    fn words_are_alike_with_other_endings_and_a_slip() {
        for (q, w) in [("gizlemesi", "gizlensin"), ("rengi", "renk"), ("cubugu", "cubuk"), ("sesi", "ses"), ("taskabr", "taskbar"), ("wallpapr", "wallpaper"), ("壁紙", "動画壁紙")] {
            assert!(like(q, w) >= 0.4, "{q} {w}");
        }
        for (q, w) in [("ekran", "ekle"), ("ses", "sekme"), ("kart", "karsi"), ("ada", "adres")] {
            assert_eq!(like(q, w), 0.0, "{q} {w}");
        }
        assert_eq!(plain("Görev Çubuğu İPUCU ışık é"), "gorev cubugu ipucu isik e");
    }
}
