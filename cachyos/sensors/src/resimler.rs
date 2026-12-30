use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

use crate::bakim::zaman;
use crate::jobs::{self, Progress};
use crate::{media, t};

const BING: &str = "https://www.bing.com";
const BING_PAGES: [&str; 2] = ["idx=0&n=8", "idx=7&n=8"];
const WALLHAVEN: &str = "https://wallhaven.cc/api/v1/search";
const PICSUM: &str = "https://picsum.photos";
const PHOTOS: i64 = 24;
const DAYS: i64 = 30;
const THUMB: (u32, u32) = (320, 180);
const ENOUGH: (u32, u32) = (3840, 2160);
const FRESH_SECS: i64 = 2 * 60 * 60;
const KEPT: usize = 30;
const LIST_MOST: &str = "4194304";
const PICTURE_MOST: &str = "83886080";

fn search(section: &str) -> Option<(&'static str, &'static str)> {
    Some(match section {
        "calm" => ("010", "landscape%20-women"),
        "anime" => ("010", "anime%20-women"),
        "ghibli" => ("010", "studio%20ghibli"),
        "nature" => ("100", "nature%20landscape%20-women"),
        "space" => ("100", "space%20-women"),
        "city" => ("100", "cityscape%20-women"),
        "minimal" => ("100", "minimalism%20-women"),
        _ => return None,
    })
}

fn known(section: &str) -> bool {
    search(section).is_some() || matches!(section, "today" | "photos")
}

#[derive(Clone, Debug, PartialEq)]
struct Picture {
    id: String,
    title: String,
}

fn safe_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let known = ["OHR.", "wh-", "ps-"].iter().any(|p| id.starts_with(p));
    known && id.len() <= 120 && id.chars().all(plain) && !id.contains("..")
}

fn picture(id: String, title: &str) -> Option<Picture> {
    let plain = |c: &char| !c.is_control() && !matches!(c, '<' | '>');
    safe_id(&id).then(|| Picture { id, title: title.trim().chars().filter(plain).take(200).collect() })
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn parse_bing(v: &Value) -> Vec<Picture> {
    list(v, "images").filter_map(|i| picture(text(i, "urlbase").strip_prefix("/th?id=")?.to_string(), text(i, "title"))).collect()
}

fn parse_wallhaven(v: &Value) -> (Vec<Picture>, i64) {
    let one = |i: &Value| {
        let ext = match text(i, "file_type") {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => return None,
        };
        let id = text(i, "id");
        let plain = id.len() >= 4 && id.chars().all(|c| c.is_ascii_alphanumeric());
        (plain && text(i, "purity") == "sfw").then(|| picture(format!("wh-{id}-{ext}"), ""))?
    };
    let pages = v.pointer("/meta/last_page").and_then(Value::as_i64).unwrap_or(1);
    (list(v, "data").filter_map(one).collect(), pages.clamp(1, DAYS))
}

fn parse_picsum(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        let wide = i.get("width")?.as_u64()? > i.get("height")?.as_u64()?;
        let id: u32 = text(i, "id").parse().ok()?;
        wide.then(|| picture(format!("ps-{id}"), &t!("Fotoğraf: {}", text(i, "author"))))?
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}

fn once_each(all: Vec<Picture>) -> Vec<Picture> {
    let mut out: Vec<Picture> = Vec::new();
    for p in all {
        if !out.iter().any(|o| o.id == p.id) {
            out.push(p);
        }
    }
    out
}

fn page_of(day: i64, pages: i64) -> (i64, usize) {
    (1 + day.rem_euclid(pages), day.div_euclid(pages).max(0) as usize)
}

fn ratio((w, h): (u32, u32)) -> &'static str {
    match w as f32 / h.max(1) as f32 {
        r if r < 1.0 => "9x16",
        r if r > 2.0 => "21x9",
        _ => "16x9",
    }
}

fn wallhaven_search(kind: &str, query: &str, page: i64, size: (u32, u32)) -> String {
    let (w, h) = (size.0.min(ENOUGH.0), size.1.min(ENOUGH.1));
    format!("{WALLHAVEN}?q={query}&categories={kind}&purity=100&sorting=favorites&atleast={w}x{h}&ratios={}&page={page}", ratio(size))
}

fn address(id: &str, (w, h): (u32, u32), small: bool) -> Option<String> {
    if !safe_id(id) {
        return None;
    }
    let (w, h) = if small { THUMB } else { (w, h) };
    if let Some(rest) = id.strip_prefix("wh-") {
        let (name, ext) = rest.split_once('-')?;
        let folder = name.get(..2)?;
        return Some(match small {
            true => format!("https://th.wallhaven.cc/lg/{folder}/{name}.jpg"),
            false => format!("https://w.wallhaven.cc/full/{folder}/wallhaven-{name}.{ext}"),
        });
    }
    if let Some(n) = id.strip_prefix("ps-") {
        return Some(format!("{PICSUM}/id/{n}/{w}/{h}.jpg"));
    }
    Some(format!("{BING}/th?id={id}_UHD.jpg&w={w}&h={h}&rs=1&c=4"))
}

fn is_picture(bytes: &[u8]) -> bool {
    bytes.len() > 1024 && (bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
}

fn curl(url: &str, most: &str, secs: &str) -> Result<Command, String> {
    let mut cmd = Command::new(jobs::which("curl").ok_or(t!("curl bulunamadı: sudo pacman -S curl"))?);
    cmd.args(["-fsSL", "--connect-timeout", "10", "--max-time", secs, "--max-filesize", most, "--proto", "=https", "--proto-redir", "=https"]).arg(url);
    Ok(cmd)
}

fn offline() -> String {
    t!("Resimlere ulaşılamadı, internet bağlantına bak.").into()
}

fn ask(url: &str) -> Result<Value, String> {
    let said = jobs::run(curl(url, LIST_MOST, "20")?, &Progress::quiet(), Duration::from_secs(25)).map_err(|_| offline())?;
    serde_json::from_str(&said).map_err(|_| offline())
}

fn fetch(section: &str, day: i64, size: (u32, u32), ask: &dyn Fn(&str) -> Result<Value, String>) -> Result<Vec<Picture>, String> {
    if let Some((kind, query)) = search(section) {
        let get = |page| Ok::<_, String>(parse_wallhaven(&ask(&wallhaven_search(kind, query, page, size))?));
        let (page, mut round) = page_of(day, DAYS);
        let (mut pictures, pages) = get(page)?;
        if pages < DAYS {
            let (right, r) = page_of(day, pages);
            round = r;
            if right != page {
                pictures = get(right)?.0;
            }
        }
        let n = pictures.len().max(1);
        pictures.rotate_left(round % n);
        return Ok(once_each(pictures));
    }
    if section == "photos" {
        return Ok(parse_picsum(&ask(&format!("{PICSUM}/v2/list?page={}&limit={PHOTOS}", page_of(day, DAYS).0))?));
    }
    let mut all = Vec::new();
    for page in BING_PAGES {
        all.extend(parse_bing(&ask(&format!("{BING}/HPImageArchive.aspx?format=js&{page}&mkt=en-US"))?));
    }
    Ok(once_each(all))
}

fn small_dir() -> PathBuf {
    media::cache_dir().join("duvar")
}

fn large_dir() -> PathBuf {
    media::data_dir().join("duvar-kagitlari")
}

pub fn list_json(section: &str, size: (u32, u32)) -> Option<Value> {
    if !known(section) {
        return None;
    }
    let now = zaman::now();
    let file = small_dir().join(format!("{section}.json"));
    let shape = ratio(size);
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let had: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let same = had["bicim"] == shape && had["resimler"].as_array().is_some_and(|l| !l.is_empty());
    let at = had["an"].as_i64().unwrap_or(0);
    if same && zaman::local_day(at) == zaman::local_day(now) && (section != "today" || (0..FRESH_SECS).contains(&(now - at))) {
        return Some(json!({"resimler": had["resimler"], "hata": null}));
    }
    Some(match fetch(section, zaman::local_day(now), size, &ask) {
        Ok(got) if !got.is_empty() => {
            let all: Vec<Value> = got.iter().map(|p| json!({"id": p.id, "ad": p.title})).collect();
            let v = json!({"an": now, "bicim": shape, "resimler": all});
            let _ = std::fs::create_dir_all(small_dir());
            let _ = std::fs::write(&file, v.to_string());
            tidy(&small_dir(), "jpg", 600);
            json!({"resimler": v["resimler"], "hata": null})
        }
        e => json!({"resimler": if same { had["resimler"].clone() } else { json!([]) }, "hata": e.err().unwrap_or_else(offline)}),
    })
}

fn tidy(dir: &Path, ending: &str, keep: usize) {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| media::ending(p) == ending && p.file_name().is_some_and(|n| safe_id(&n.to_string_lossy())))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in all.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p);
    }
}

fn get(url: &str, to: &Path, most: &str, secs: u64, progress: &Progress) -> Result<(), String> {
    static NTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = to.parent().ok_or("klasör")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".{}-{}.indiriliyor", std::process::id(), NTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut cmd = curl(url, most, &secs.to_string())?;
    cmd.arg("-o").arg(&tmp);
    let got = jobs::run(cmd, progress, Duration::from_secs(secs + 5));
    let fine = got.is_ok() && std::fs::read(&tmp).is_ok_and(|b| is_picture(&b));
    if !fine {
        let _ = std::fs::remove_file(&tmp);
        return Err(got.err().map_or_else(|| t!("İndirilen dosya bir resim değil").into(), |_| offline()));
    }
    std::fs::rename(&tmp, to).map_err(|e| e.to_string())
}

pub fn small(id: &str) -> Result<Vec<u8>, String> {
    let url = address(id, THUMB, true).ok_or(t!("Resim bulunamadı"))?;
    let file = small_dir().join(format!("{id}.jpg"));
    if !file.is_file() {
        get(&url, &file, LIST_MOST, 20, &Progress::quiet())?;
    }
    std::fs::read(file).map_err(|e| e.to_string())
}

pub fn is_ours(id: &str) -> bool {
    safe_id(id)
}

pub fn large(id: &str, size: (u32, u32), progress: &Progress) -> Result<String, String> {
    let url = address(id, size, false).ok_or(t!("Resim bulunamadı"))?;
    let ending = if id.ends_with("-png") { "png" } else { "jpg" };
    let file = large_dir().join(format!("{id}_{}x{}.{ending}", size.0, size.1));
    if file.is_file() {
        let _ = std::fs::File::options().append(true).open(&file).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    } else {
        get(&url, &file, PICTURE_MOST, 120, progress)?;
    }
    for ending in ["jpg", "png"] {
        tidy(&large_dir(), ending, KEPT);
    }
    Ok(file.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: (u32, u32) = (1920, 1080);

    #[test]
    fn a_strange_list_does_no_harm() {
        let sample = r#"{"images":[{"urlbase":"/th?id=OHR.OldTown_EN-US123","title":"An old town"}],"meta":{"last_page":12},"data":[{"id":"ly9qzq","file_type":"image/jpeg","purity":"sfw"}]}"#;
        crate::bent::json(sample, 3000, |v| drop((parse_bing(v), parse_wallhaven(v), parse_picsum(v))));
        crate::bent::json(r#"[{"id":"12","author":"A B","width":5000,"height":3333}]"#, 2000, |v| drop(parse_picsum(v)));
    }

    #[test]
    fn each_services_list_is_read_and_what_cannot_be_used_skipped() {
        let got = parse_bing(&json!({ "images": [
            { "urlbase": "/th?id=OHR.OldTown_EN-US123", "title": " An <b>old</b>\n town " },
            { "urlbase": "/th?id=OHR.../../evil", "title": "x" },
            { "urlbase": "https://elsewhere/OHR.A_1" },
        ]}));
        assert_eq!(got, [Picture { id: "OHR.OldTown_EN-US123".into(), title: "An bold/b town".into() }], "never a tag");
        let (got, pages) = parse_wallhaven(&json!({ "meta": { "last_page": 12 }, "data": [
            { "id": "ly9qzq", "file_type": "image/jpeg", "purity": "sfw" },
            { "id": "9mjoy1", "file_type": "image/png", "purity": "sfw" },
            { "id": "aaaaaa", "file_type": "image/png", "purity": "sketchy" },
            { "id": "../../x", "file_type": "image/png", "purity": "sfw" },
        ]}));
        assert_eq!((got.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), pages), (vec!["wh-ly9qzq-jpg", "wh-9mjoy1-png"], 12));
        let got = parse_picsum(&json!([
            { "id": "1015", "author": "Someone", "width": 6000, "height": 4000 },
            { "id": "7", "author": "Other", "width": 3000, "height": 4000 },
            { "id": "x/..", "author": "Other", "width": 6000, "height": 4000 },
        ]));
        assert_eq!(got.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["ps-1015"]);
    }

    #[test]
    fn every_day_has_another_page_until_all_were_shown() {
        let asked = std::cell::RefCell::new(Vec::new());
        let few = |url: &str| {
            asked.borrow_mut().push(url.rsplit_once("page=").unwrap().1.to_string());
            Ok(json!({"meta": {"last_page": 3}, "data": [{"id": "aaaa", "file_type": "image/png", "purity": "sfw"}, {"id": "bbbb", "file_type": "image/png", "purity": "sfw"}]}))
        };
        let first = |day| fetch("calm", day, HD, &few).unwrap()[0].id.clone();
        assert_ne!(first(30_000), first(30_003));
        assert_eq!(*asked.borrow(), ["1", "4", "1"], "only a page that there is");
        assert_eq!(fetch("today", 1, HD, &|_| Err("yok".into())), Err("yok".into()));
    }

    #[test]
    fn addresses_stay_on_the_services_own_hosts() {
        assert_eq!(address("wh-ly9qzq-png", HD, false).unwrap(), "https://w.wallhaven.cc/full/ly/wallhaven-ly9qzq.png");
        assert_eq!(address("wh-ly9qzq-png", HD, true).unwrap(), "https://th.wallhaven.cc/lg/ly/ly9qzq.jpg");
        assert_eq!(address("ps-1015", HD, false).unwrap(), "https://picsum.photos/id/1015/1920/1080.jpg");
        assert!(address("OHR.A_1", HD, true).unwrap().starts_with("https://www.bing.com/th?id=OHR.A_1_UHD.jpg&w=320&h=180"));
        for bad in ["wh-ly", "x-1", "OHR.a/../b", "OHR.a&url=evil", "../../etc/passwd", ""] {
            assert_eq!(address(bad, HD, false), None, "{bad}");
        }
        for s in ["calm", "anime", "ghibli", "nature", "space", "city", "minimal"] {
            let (kind, q) = search(s).unwrap();
            let url = wallhaven_search(kind, q, 3, HD);
            assert!(known(s) && url.contains("purity=100&") && url.contains("atleast=1920x1080") && url.contains("ratios=16x9") && !url.contains(' '), "{url}");
        }
        assert!(list_json("../x", HD).is_none());
    }

    #[test]
    fn only_its_own_pictures_are_tidied_away() {
        let dir = std::env::temp_dir().join(format!("adareva-resimler-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["ps-1_10x10.jpg", "ps-2_10x10.jpg", "ps-3_10x10.jpg", "tatil.jpg"] {
            std::fs::write(dir.join(n), "x").unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        tidy(&dir, "jpg", 2);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["ps-2_10x10.jpg", "ps-3_10x10.jpg", "tatil.jpg"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
