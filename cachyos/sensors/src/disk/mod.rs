use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::bakim::virus::grouped;
use crate::bakim::{kos, zaman};
use crate::{drives, media, t, trash};
use kind::Kind;
use scan::lock;
use tree::{ALL, Part, Tree, What};

pub mod kind;
pub mod map;
pub mod place;
pub mod scan;
pub mod tree;

const KEPT: &str = "disk-alani.json";
const TELL: Duration = Duration::from_millis(500);
const GONE: Duration = Duration::from_secs(20);
const OLD: i64 = 3600;
const MOST_FILES: usize = 20_000;
const MOST_PARTS: usize = 300;
const MOST_ROWS: usize = 400;
const GAP: u64 = 1 << 30;

struct Look {
    tree: Mutex<Tree>,
    stop: AtomicBool,
    over: AtomicBool,
    news: AtomicU64,
    disks: Vec<(String, u64, u64)>,
    binned: AtomicU64,
}

impl Look {
    fn new() -> Look {
        let disks = place::disks().into_iter().filter_map(|(at, name)| Some((name, drives::space(&at)?.1, drives::used(&at)?))).collect();
        Look { tree: Mutex::new(Tree::new()), stop: AtomicBool::new(false), over: AtomicBool::new(false), news: AtomicU64::new(1), disks, binned: AtomicU64::new(0) }
    }

    fn over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }

    fn tell(&self) {
        self.news.fetch_add(1, Ordering::AcqRel);
    }

    fn full(&self) -> u64 {
        self.disks.iter().map(|(_, _, used)| used).sum()
    }
}

#[derive(Default)]
struct Shown {
    of: Option<(u64, u32, bool, u32, u32)>,
    files: Vec<u32>,
    rest: u64,
    parts: Vec<Part>,
    kinds: Vec<Kind>,
    tiles: Vec<map::Tile>,
    may_go: bool,
    games: bool,
}

#[derive(Default)]
struct Page {
    look: Option<Arc<Look>>,
    seen: i64,
    folders: bool,
    at: u32,
    back: Vec<String>,
    pick: Option<u32>,
    shown: Shown,
}

static PAGE: Mutex<Option<Page>> = Mutex::new(None);

impl Page {
    fn again(&mut self) {
        if let Some(l) = &self.look {
            if self.back.is_empty() {
                self.back = lock(&l.tree).way(self.at).into_iter().map(String::from).collect();
            }
            l.stop.store(true, Ordering::Release);
        }
        let look = Arc::new(Look::new());
        (self.look, self.seen, self.at, self.pick, self.shown) = (Some(look.clone()), 0, ALL, None, Shown::default());
        std::thread::spawn(move || go(&look));
    }

    fn hear(&mut self) {
        let Some(look) = &self.look else { return };
        if look.over() && self.seen == 0 {
            self.seen = zaman::now();
        }
        let t = lock(&look.tree);
        if !self.back.is_empty() {
            if let Some(d) = t.find(&self.back) {
                (self.at, self.back) = (d, Vec::new());
            } else if look.over() {
                self.back.clear();
            }
        }
        while self.at != ALL && t.a_dir(self.at).is_none_or(|d| d.size == 0) {
            self.at = t.a_dir(self.at).map_or(ALL, |d| d.up);
        }
        if self.pick.is_some_and(|f| t.a_file(f).is_none_or(|f| f.size == 0)) {
            self.pick = None;
        }
    }

    fn fill(&mut self, map: (u32, u32)) {
        let Some(look) = &self.look else { return };
        let of = Some((look.news.load(Ordering::Acquire), self.at, self.folders, map.0, map.1));
        if self.shown.of == of {
            return;
        }
        let t = lock(&look.tree);
        let mut s = Shown { of, may_go: t.whole_may_go(self.at), games: t.holds_games(self.at), ..Shown::default() };
        if self.folders {
            s.parts = t.parts(&[self.at], MOST_PARTS).remove(0);
            s.kinds = t.kinds_of(&s.parts);
            s.tiles = map::tiles(&t, &s.parts, [0.0, 0.0, f64::from(map.0), f64::from(map.1)]);
        } else {
            (s.files, s.rest) = t.largest(self.at, MOST_FILES);
        }
        self.shown = s;
    }

    fn chosen(&self) -> What {
        self.pick.map_or(What::Dir(self.at), What::File)
    }

    fn json(&self, from: usize, many: usize) -> Value {
        let Some(look) = &self.look else { return json!({"haber": 0}) };
        let (t, s) = (lock(&look.tree), &self.shown);
        let whole = t.a_dir(self.at).map_or(0, |d| d.size);
        let mut v = json!({
            "haber": look.news.load(Ordering::Acquire), "bitti": look.over(), "klasorler": self.folders, "yer": self.at, "sec": self.pick,
            "oran": if look.over() { 1.0 } else { (found(&t) as f64 / look.full().max(1) as f64).min(0.99) },
            "soz": self.words(look, &t),
            "yol": std::iter::once(ALL).chain(t.steps(self.at)).map(|d| json!({"no": d, "ad": dir_name(&t, d)})).collect::<Vec<_>>(),
            "alt": self.foot(look, &t),
        });
        if self.folders {
            let most = s.parts.iter().map(|p| p.size).max().unwrap_or(1).max(1) as f64;
            v["parcalar"] = s.parts.iter().zip(&s.kinds).map(|(p, k)| {
                let share = p.size as f64 / whole.max(1) as f64 * 100.0;
                with(p.what, json!({"ad": name_of(&t, p.what), "boyut": size(p.size), "pay": percent(share.round() as u64), "oran": p.size as f64 / most, "renk": colour(*k)}))
            }).collect();
            v["harita"] = s.tiles.iter().map(|b| {
                let [x, y, w, h] = b.at;
                with(b.what, json!({"x": x, "y": y, "w": w, "h": h, "ad": name_of(&t, b.what), "boyut": size(b.size), "renk": colour(b.kind), "tutar": b.holds}))
            }).collect();
        } else {
            let (here, now) = (t.steps(self.at).len(), zaman::now());
            let rows = s.files.iter().skip(from).take(many.min(MOST_ROWS)).filter_map(|&i| {
                let f = t.a_file(i)?;
                let names: Vec<String> = t.steps(f.dir).into_iter().skip(here).map(|d| dir_name(&t, d)).collect();
                let at = if names.is_empty() { t!("Bu klasörde").into() } else { names.join(" › ") };
                Some(json!({"no": i, "ad": t.file_name(i), "yer": at, "zaman": if f.changed > 0 { zaman::ago(f.changed, now) } else { String::new() }, "boyut": size(f.size), "renk": colour(t.kind_of(i))}))
            });
            v["satirlar"] = json!({"hepsi": s.files.len(), "bas": from, "liste": rows.collect::<Vec<_>>()});
            let mut ends = Vec::new();
            if s.rest > 0 && !s.files.is_empty() {
                ends.push(t!("Geri kalan daha küçük dosyalar, hepsi: {}", size(s.rest)));
            }
            if look.over() && self.at == ALL {
                let gap = look.full().saturating_sub(found(&t) + t.gone);
                if gap > GAP {
                    ends.push(t!("İçine bakılamayan yerler: {}", size(gap)));
                }
            }
            v["sonlar"] = json!(ends);
        }
        v
    }

    fn words(&self, look: &Look, t: &Tree) -> String {
        if !look.over() {
            let part = (found(t) * 100 / look.full().max(1)).min(99);
            return t!("Diskler taranıyor: {} · {} dosya", percent(part), grouped(t.count));
        }
        let mut all: Vec<String> = look.disks.iter().map(|(at, free, _)| t!("{}: {} boş", drives::name_for(at, ""), size(*free))).collect();
        all.push(t!("{} dosya", grouped(t.count)));
        if self.seen > 0 {
            all.push(t!("Tarama: {}", zaman::clock(self.seen)));
        }
        all.join(" · ")
    }

    fn foot(&self, look: &Look, t: &Tree) -> Value {
        let what = self.chosen();
        let (note, act) = self.about(look, t, what);
        let binned = look.binned.load(Ordering::Acquire);
        let (note, act) = if what == What::Dir(ALL) && binned > 0 { (t!("Çöp kutusuna giden: {}. Çöp kutusu boşalınca yer açılır.", size(binned)), Some(("bakim", "cop"))) } else { (note.to_string(), act) };
        let much = match what {
            What::Dir(d) => t.a_dir(d).map_or(0, |d| d.size),
            What::File(f) => t.a_file(f).map_or(0, |f| f.size),
            What::Rest => 0,
        };
        let mut v = with(what, json!({"ad": name_of(t, what), "boyut": size(much), "not": note, "goster": path_of(t, what)}));
        if let Some((kind, id)) = act {
            v["is"] = json!({"tur": kind, "id": id});
        }
        v
    }

    fn about(&self, look: &Look, t: &Tree, what: What) -> (&'static str, Option<(&'static str, &'static str)>) {
        let (kind, dir) = match what {
            What::Dir(ALL) => return (if self.folders { t!("İçine bakmak için bir klasöre bas.") } else { t!("Neler yapılabileceğini görmek için bir dosyaya bas.") }, None),
            What::Dir(d) => (t.a_dir(d).map_or(Kind::Other, |d| d.kind), d),
            What::File(f) => (t.kind_of(f), t.a_file(f).map_or(ALL, |f| f.dir)),
            What::Rest => return ("", None),
        };
        let way = t.way(dir);
        if matches!(what, What::Dir(_)) && way.len() == 1 {
            return (t!("Diskin tamamı. İçine bakmak için bir klasöre bas."), None);
        }
        if let Some(job) = place::job(&way) {
            return (t!("Bakım'da burayı doğru biçimde temizleyen bir iş var."), Some(("bakim", job)));
        }
        match kind {
            Kind::Whole | Kind::System | Kind::Bin => return (t!("Sistem kullanıyor, bu yüzden buradan silinmez."), None),
            Kind::Package => return (t!("Bir programın dosyası, program kaldırılınca gider."), None),
            _ => {}
        }
        if let What::Dir(d) = what {
            if t.a_dir(d).is_some_and(|d| d.fixed) {
                return (t!("Klasörün kendisi kalmalı; içindekiler silinebilir."), None);
            }
            if !look.over() {
                return (t!("Tarama bitince silinebilir."), None);
            }
            if !self.shown.may_go {
                return (t!("İçinde sisteme ait bir şey var, bu yüzden bütün olarak silinmez."), None);
            }
        }
        let note = match kind {
            Kind::Cache => t!("Önbellek: gerekince program yeniden yapar."),
            _ if self.shown.games && matches!(what, What::Dir(_)) => t!("İçinde oyun var: silersen o oyunlar çalışmaz."),
            Kind::Game => t!("Bir oyuna ait: silersen o oyun çalışmaz."),
            Kind::Program => t!("Bir programa ait: silersen o program çalışmayabilir."),
            Kind::Data => t!("Bir programın verisi: silersen ayarları ve kaydettikleri gidebilir."),
            Kind::Cloud => t!("Buluttaki bir klasörde: buradan silersen öbür cihazlarından da silinir."),
            _ => t!("Silersen çöp kutusuna gider, oradan geri alabilirsin."),
        };
        (note, Some(("cop", "")))
    }

    fn bin(&mut self, what: What) -> Result<(), String> {
        let Some(look) = self.look.clone() else { return Ok(()) };
        self.fill((0, 0));
        let mut t = lock(&look.tree);
        if what != self.chosen() || !matches!(self.about(&look, &t, what).1, Some(("cop", _))) {
            return Err(t!("Bu buradan silinemez").into());
        }
        let Some(path) = path_of(&t, what) else { return Err(t!("Bu buradan silinemez").into()) };
        let there = !std::fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        if there {
            trash::put(Path::new(&path))?;
        }
        let was = t.gone;
        match what {
            What::Dir(d) => t.drop_dir(d),
            What::File(f) => t.drop_file(f),
            What::Rest => {}
        }
        if there {
            look.binned.fetch_add(t.gone - was, Ordering::AcqRel);
        }
        look.tell();
        if there { Ok(()) } else { Err(t!("Artık yerinde değil; listeden de çıktı.").into()) }
    }
}

fn go(look: &Arc<Look>) {
    let disks = place::disks();
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        let teller = s.spawn(|| {
            while !done.load(Ordering::Acquire) {
                std::thread::park_timeout(TELL);
                look.tell();
                if closed() {
                    look.stop.store(true, Ordering::Release);
                }
            }
        });
        scan::run(&look.tree, &look.stop, disks, || Duration::ZERO);
        if !look.stop.load(Ordering::Acquire) {
            keep(&lock(&look.tree));
        }
        done.store(true, Ordering::Release);
        teller.thread().unpark();
    });
    look.over.store(true, Ordering::Release);
    look.tell();
    while !closed() {
        std::thread::sleep(Duration::from_secs(2));
        if !lock(&PAGE).as_ref().is_some_and(|p| p.look.as_ref().is_some_and(|l| Arc::ptr_eq(l, look))) {
            return;
        }
    }
    let gone = lock(&PAGE).take_if(|p| p.look.as_ref().is_some_and(|l| Arc::ptr_eq(l, look)));
    drop(gone);
    unsafe extern "C" {
        fn malloc_trim(keep: usize) -> i32;
    }
    unsafe { malloc_trim(0) };
}

fn closed() -> bool {
    kos::window_asked().is_none_or(|t| t.elapsed() > GONE)
}

pub fn json(query: &str) -> Value {
    let number = |k: &str| crate::api::param(query, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) as u64;
    let mut page = lock(&PAGE);
    let Some(page) = page.as_mut() else { return json!({"haber": 0}) };
    page.hear();
    if page.look.as_ref().is_some_and(|l| l.news.load(Ordering::Acquire) == number("haber")) {
        return json!({"ayni": true});
    }
    page.fill((number("gen").min(8000) as u32, number("yuk").min(8000) as u32));
    page.json(number("bas") as usize, number("say") as usize)
}

pub fn press(body: &Value) -> Result<(), String> {
    let no = body.get("no").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let mut page = lock(&PAGE);
    let page = page.get_or_insert_default();
    match (body.get("is").and_then(Value::as_str).unwrap_or(""), no) {
        ("gir", _) => {
            page.hear();
            if page.look.is_none() || (page.seen > 0 && zaman::now() - page.seen >= OLD) {
                page.again();
            }
        }
        ("tara", _) => page.again(),
        ("dur", _) => {
            if let Some(l) = &page.look {
                l.stop.store(true, Ordering::Release);
            }
        }
        ("dosyalar", _) => page.folders = false,
        ("klasorler", _) => page.folders = true,
        ("yer", Some(d)) => {
            page.back.clear();
            (page.at, page.pick) = (d, None);
        }
        ("sec", Some(f)) => page.pick = Some(f),
        ("cop-dosya", Some(f)) => return page.bin(What::File(f)),
        ("cop-klasor", Some(d)) => return page.bin(What::Dir(d)),
        _ => return Err(t!("Bilinmeyen iş").into()),
    }
    Ok(())
}

fn keep(t: &Tree) {
    let Some(of) = t.find(&["/".into()]) else { return };
    let kinds: Map<String, Value> = t.by_kind(of).into_iter().map(|(k, size)| (k.code().to_string(), size.into())).collect();
    let _ = std::fs::create_dir_all(media::data_dir()).and_then(|()| std::fs::write(media::data_dir().join(KEPT), Value::from(kinds).to_string()));
}

pub fn kept() -> Vec<Value> {
    let root = Path::new("/");
    let (Some((_, free)), Some(used)) = (drives::space(root), drives::used(root)) else { return Vec::new() };
    shares(&std::fs::read_to_string(media::data_dir().join(KEPT)).unwrap_or_default(), used + free, free)
}

fn shares(text: &str, all: u64, free: u64) -> Vec<Value> {
    let kinds: Map<String, Value> = serde_json::from_str(text).unwrap_or_default();
    let mut sums: Vec<([u8; 3], u64)> = Vec::new();
    for (k, size) in kinds.iter().filter_map(|(k, v)| Some((Kind::of_code(k)?, v.as_u64()?))) {
        match sums.iter_mut().find(|(c, _)| *c == k.colour()) {
            Some((_, sum)) => *sum += size,
            None => sums.push((k.colour(), size)),
        }
    }
    sums.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    let (full, was) = (all.saturating_sub(free) as f64 / all.max(1) as f64, sums.iter().map(|(_, s)| s).sum::<u64>().max(1) as f64);
    sums.iter().filter(|(_, s)| *s > 0).map(|(c, s)| json!({"renk": hex(*c), "oran": *s as f64 / was * full})).collect()
}

fn found(t: &Tree) -> u64 {
    t.a_dir(ALL).map_or(0, |d| d.size)
}

fn path_of(t: &Tree, what: What) -> Option<String> {
    match what {
        What::Dir(d) if d != ALL => Some(place::path(&t.way(d))),
        What::File(f) => {
            let mut way = t.way(t.a_file(f)?.dir);
            way.push(t.file_name(f));
            Some(place::path(&way))
        }
        _ => None,
    }
}

fn with(what: What, mut v: Value) -> Value {
    let (kind, no) = match what {
        What::Dir(d) => ("klasor", Some(d)),
        What::File(f) => ("dosya", Some(f)),
        What::Rest => ("", None),
    };
    (v["tur"], v["no"]) = (kind.into(), no.into());
    v
}

fn name_of(t: &Tree, what: What) -> String {
    match what {
        What::Dir(d) => dir_name(t, d),
        What::File(f) => t.file_name(f).to_string(),
        What::Rest => t!("Küçük dosyalar").into(),
    }
}

fn dir_name(t: &Tree, d: u32) -> String {
    match (d, t.a_dir(d).map(|d| d.up)) {
        (ALL, _) => t!("Bütün diskler").into(),
        (_, Some(ALL)) => drives::name_for(t.dir_name(d), ""),
        _ => t.dir_name(d).into(),
    }
}

fn colour(k: Kind) -> String {
    hex(k.colour())
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn size(bytes: u64) -> String {
    const GB: f64 = (1u64 << 30) as f64;
    match bytes as f64 / GB {
        n if n >= 1024.0 => format!("{:.2} TB", n / 1024.0).replace('.', if crate::dil::turkish() { "," } else { "." }),
        n if n >= 99.95 => format!("{n:.0} GB"),
        _ => crate::bakim::size(bytes),
    }
}

fn percent(n: u64) -> String {
    if crate::dil::turkish() { format!("%{n}") } else { format!("{n}%") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    fn page() -> Page {
        let look = Look { disks: vec![("/".into(), 100 * GB, 400 * GB)], ..Look::new() };
        {
            let mut t = lock(&look.tree);
            let mut put = |path: &str, name: &str, gb: u64| {
                let dir = path.split('/').fold(ALL, |up, n| {
                    let mut way: Vec<String> = t.way(up).into_iter().map(String::from).collect();
                    way.push(if n.is_empty() { "/".into() } else { n.into() });
                    t.find(&way).unwrap_or_else(|| t.dir(up, way.last().unwrap()))
                });
                t.file(dir, name, gb * GB, 1_700_000_000);
                t.grow(dir, gb * GB);
                t.count += 1;
            };
            put("/home/ada/Videos/eski", "film.mkv", 40);
            put("/home/ada/Videos", "gezi.mp4", 9);
            put("/home/ada/.local/share/Steam/steamapps/common/Kale", "veri.pak", 60);
            put("/home/ada/.cache/zen", "x", 2);
            put("/usr/lib", "kernel", 5);
        }
        look.over.store(true, Ordering::Release);
        Page { look: Some(Arc::new(look)), seen: 1, ..Page::default() }
    }

    fn at(p: &Page, way: &[&str]) -> u32 {
        lock(&p.look.as_ref().unwrap().tree).find(&way.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn files_come_a_part_at_a_time_from_the_largest_down() {
        let mut p = page();
        p.fill((0, 0));
        let v = p.json(1, 2);
        let names: Vec<&str> = v["satirlar"]["liste"].as_array().unwrap().iter().map(|r| r["ad"].as_str().unwrap()).collect();
        assert_eq!((names, v["satirlar"]["hepsi"].as_u64(), v["satirlar"]["bas"].as_u64()), (vec!["film.mkv", "gezi.mp4"], Some(5), Some(1)));
        assert_eq!(v["satirlar"]["liste"][0]["yer"], "CachyOS › home › ada › Videos › eski");
        assert_eq!(v["satirlar"]["liste"][0]["boyut"], "40,0 GB");
        assert_eq!(v["sonlar"], json!(["İçine bakılamayan yerler: 284 GB"]));
        assert!(v.get("harita").is_none() && v["bitti"] == true);
        assert_eq!(v["alt"]["not"], "Neler yapılabileceğini görmek için bir dosyaya bas.");
    }

    #[test]
    fn each_folder_says_what_can_be_done_with_it() {
        let mut p = page();
        p.folders = true;
        let mut say = |way: &[&str]| {
            p.at = at(&p, way);
            p.fill((600, 400));
            let v = p.json(0, 0);
            (v["alt"]["is"]["tur"].as_str().unwrap_or("").to_string(), v["alt"]["goster"].as_str().unwrap_or("").to_string(), v["parcalar"].as_array().unwrap().len(), v["harita"].as_array().unwrap().len())
        };
        let s = String::from;
        assert_eq!(say(&["/", "home", "ada", "Videos", "eski"]), (s("cop"), s("/home/ada/Videos/eski"), 1, 1));
        assert_eq!(say(&["/", "home", "ada", "Videos"]), (s(""), s("/home/ada/Videos"), 2, 3));
        assert_eq!(say(&["/", "home", "ada", ".cache", "zen"]).0, "cop");
        assert_eq!((say(&["/"]).0, say(&["/", "usr"]).0, say(&["/", "home", "ada", ".local", "share", "Steam"]).0), (s(""), s(""), s("cop")));
        let mut told = |way: &[&str]| {
            p.at = at(&p, way);
            p.fill((0, 0));
            p.json(0, 0)["alt"]["not"].as_str().unwrap().to_string()
        };
        assert_eq!(told(&["/", "home", "ada", ".local", "share", "Steam", "steamapps"]), "Bir oyuna ait: silersen o oyun çalışmaz.");
        assert_eq!(told(&["/", "home", "ada", ".local", "share", "Steam"]), "İçinde oyun var: silersen o oyunlar çalışmaz.");
    }

    #[test]
    fn only_what_is_chosen_and_free_goes_into_the_trash() {
        let mut p = page();
        p.fill((0, 0));
        let v = p.json(0, 9);
        let no = |name: &str| v["satirlar"]["liste"].as_array().unwrap().iter().find(|r| r["ad"] == name).unwrap()["no"].as_u64().unwrap() as u32;
        p.pick = Some(no("kernel"));
        assert!(p.bin(What::File(no("kernel"))).is_err_and(|e| e == "Bu buradan silinemez"), "the system's");
        p.pick = Some(no("film.mkv"));
        assert!(p.bin(What::File(no("gezi.mp4"))).is_err(), "another one was meant");
        assert!(p.bin(What::File(no("film.mkv"))).is_err());
        p.hear();
        p.fill((0, 0));
        let v = p.json(0, 9);
        assert_eq!((&v["satirlar"]["hepsi"], &v["sonlar"][0]), (&json!(4), &json!("İçine bakılamayan yerler: 284 GB")));
        assert!(v["alt"].get("is").is_none(), "nothing went into the trash");
    }

    #[test]
    fn what_was_kept_becomes_shares_of_the_disk() {
        let v = shares(r#"{"video": 40, "own": 10, "other": 10, "elf": 9}"#, 1000, 400);
        let read: Vec<(&str, u64)> = v.iter().map(|s| (s["renk"].as_str().unwrap(), (s["oran"].as_f64().unwrap() * 100.0).round() as u64)).collect();
        assert_eq!(read, [("#7c4db8", 40), ("#5b5b66", 20)]);
        assert!(shares("", 10, 5).is_empty() && shares("[]", 10, 5).is_empty());
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!((grouped(7), grouped(1_912_345), percent(45)), ("7".into(), "1.912.345".into(), "%45".into()));
        assert_eq!((size(212 * GB), size(8 * GB + GB / 10), size(3 << 40)), ("212 GB".into(), "8,1 GB".into(), "3,00 TB".into()));
    }
}
