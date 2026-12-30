use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Value, json};

use crate::jobs;
use crate::filee::packs;
use crate::{ada, anahtar, apps, ariza, bakim, config, convert, dil, disk, drives, duvar, film, guests, guncelle, kablosuz, kip, kisayol, media, offers, paket, past, pencere, procs, resimler, tasima, yedek, t};

pub struct Request<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub query: &'a str,
    pub body: &'a [u8],
    pub known: bool,
}

pub struct Reply {
    pub status: &'static str,
    pub kind: &'static str,
    pub body: Vec<u8>,
    pub restart: bool,
}

fn json_reply(v: Value) -> Reply {
    Reply { status: "200 OK", kind: "application/json; charset=utf-8", body: v.to_string().into_bytes(), restart: false }
}

fn problem(status: &'static str, why: &str) -> Reply {
    Reply { status, kind: "application/json; charset=utf-8", body: json!({"hata": why}).to_string().into_bytes(), restart: false }
}

pub fn token() -> &'static str {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN.get_or_init(|| anahtar::random::<16>().map(|b| anahtar::hex(&b)).unwrap_or_default())
}

pub fn param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| decode(v))
    })
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn files_of_key(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).take(200).collect()
}

fn files_of(v: &Value) -> Vec<PathBuf> {
    v.get("dosyalar").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute()).take(200).collect()
}

pub fn user_dir(key: &str, fallback: &str) -> PathBuf {
    let home = media::home();
    std::fs::read_to_string(home.join(".config/user-dirs.dirs"))
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix(&format!("{key}=")).map(|v| v.trim_matches('"').replace("$HOME", &home.to_string_lossy()))))
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(fallback))
}

pub fn screenshot_dir() -> PathBuf {
    let home = media::home();
    let set = std::fs::read_to_string(home.join(".config/spectaclerc")).ok().and_then(|t| {
        let mut group = String::new();
        t.lines().find_map(|l| {
            let l = l.trim();
            if l.starts_with('[') {
                group = l.to_string();
                return None;
            }
            let v = l.strip_prefix("imageSaveLocation=")?;
            (group == "[ImageSave]" || group == "[General]").then(|| v.strip_prefix("file://").unwrap_or(v).to_string())
        })
    });
    if let Some(dir) = set.map(PathBuf::from).filter(|d| d.is_dir()) {
        return dir;
    }
    let pictures = user_dir("XDG_PICTURES_DIR", "Pictures");
    let shots = pictures.join("Screenshots");
    if shots.is_dir() { shots } else { pictures }
}

fn newest(dir: &Path, endings: &[&str], most: usize) -> Vec<PathBuf> {
    let mut all: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && endings.contains(&media::ending(p).as_str()))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().take(most).map(|(_, p)| p).collect()
}

fn deletable_video(path: &Path) -> bool {
    let Ok(real) = std::fs::canonicalize(path) else { return false };
    let folders = [media::data_dir().join("videolar"), user_dir("XDG_VIDEOS_DIR", "Videos")];
    real.is_file()
        && media::VIDEO_ENDINGS.contains(&media::ending(&real).as_str())
        && folders.iter().filter_map(|f| std::fs::canonicalize(f).ok()).any(|f| real.parent() == Some(f.as_path()))
}

fn trash_videos(paths: &[String]) -> Value {
    let mut gone = 0;
    let mut kept = Vec::new();
    for p in paths.iter().take(200) {
        let path = PathBuf::from(p);
        if !path.is_absolute() || !deletable_video(&path) {
            kept.push(json!({"yol": p, "neden": t!("Bu dosya buradan silinemez")}));
            continue;
        }
        match crate::trash::put(&path) {
            Ok(_) => gone += 1,
            Err(e) => kept.push(json!({"yol": p, "neden": e})),
        }
    }
    json!({"tasindi": gone, "olmadi": kept})
}

pub const KEPT_NAMES: [&str; 8] = ["notlar", "yapilacaklar", "raf", "ekran-suresi", "ekran-suresi-eski", "yapay-zeka", "hava", "duvar"];
const MOST_KEPT: usize = 2 * 1024 * 1024;

fn kept_file(name: &str) -> Option<PathBuf> {
    KEPT_NAMES.contains(&name).then(|| media::data_dir().join("veri").join(format!("{name}.json")))
}

pub fn read_kept(name: &str) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(kept_file(name)?).ok()?).ok()
}

pub fn write_kept(name: &str, v: &Value) -> Result<(), String> {
    let path = kept_file(name).ok_or(t!("Bilinmeyen veri"))?;
    let text = v.to_string();
    if text.len() > MOST_KEPT {
        return Err(t!("Çok büyük").into());
    }
    let dir = path.parent().ok_or("klasör")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.yeni");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| e.to_string())
}

pub fn forget_kept(name: &str) {
    if let Some(path) = kept_file(name) {
        let _ = std::fs::remove_file(path);
    }
}

pub fn settings_json() -> Value {
    let c = config::load();
    let mut names: Vec<Value> = Vec::new();
    let mut rest: Vec<&(String, String)> = c.own.names.iter().collect();
    for t in crate::things() {
        let mine = |of: &str| of.eq_ignore_ascii_case(&t.of) || (of.len() > 3 && !of.starts_with("fan") && !of.starts_with("dimm") && t.of.to_lowercase().contains(&of.to_lowercase()));
        let at = rest.iter().position(|(of, _)| mine(of));
        let (of, name) = at.map(|i| rest.remove(i).clone()).unwrap_or((t.of, String::new()));
        names.push(json!({"ne": of, "asil": t.plain, "simdi": t.now, "ad": name, "tur": t.kind.name(), "yer": at.is_some(), "sigmadi": t.left_out}));
    }
    let kind = |of: &str| if of.contains("fan") { "fan" } else if of.starts_with("dimm") { "bellek" } else { "disk" };
    names.extend(rest.into_iter().filter(|(_, name)| !name.is_empty()).map(|(of, name)| json!({"ne": of, "asil": of, "simdi": "", "ad": name, "tur": kind(of), "yer": true, "sigmadi": false})));
    json!({
        "port": c.port, "kapi": crate::panel_port(), "wifi": c.wifi, "usb": c.usb, "isi": c.heat, "pil_sor": c.ask_saver, "gecmis": c.past.name(), "adlar": names, "dosya": config::file().to_string_lossy(),
        "guc": c.own.psu, "islemci": c.own.cpu_max, "ekran": c.own.gpu_max, "bellek": memory_speed(&c.own.ram), "isik": c.own.light, "olagan": LIGHT,
        "dil": c.language.name(), "bulunan": crate::parts_json(), "pil": crate::pil::now().portable,
    })
}

fn memory_speed(set: &str) -> u32 {
    set.trim().chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

pub const LIGHT: [u32; 2] = [70, 85];

fn devices_json() -> Value {
    let (state, says) = crate::usb_says();
    json!({"usb": {"durum": state, "metin": says}, "duvar": duvar::state(), "cihazlar": guests::devices_json(), "kod": guests::code().map(|(digits, secs)| json!({"rakamlar": digits, "saniye": secs})), "karekod": guests::ticket_left()})
}

pub fn save_settings(v: &Value) -> Result<(), String> {
    let mut c = config::load();
    if let Some(p) = v.get("port").and_then(Value::as_u64) {
        c.port = u16::try_from(p).ok().filter(|p| *p >= 1024).ok_or(t!("Port 1024 ile 65535 arasında olmalı"))?;
    }
    if let Some(b) = v.get("wifi").and_then(Value::as_bool) {
        c.wifi = b;
    }
    if let Some(b) = v.get("usb").and_then(Value::as_bool) {
        c.usb = b;
    }
    if let Some(b) = v.get("isi").and_then(Value::as_bool) {
        c.heat = b;
    }
    if let Some(b) = v.get("pil_sor").and_then(Value::as_bool) {
        c.ask_saver = b;
    }
    let again = |n: &str| if n == "ac" { Some(past::watch::again()) } else { config::PastTime::from_name(n) };
    if let Some(p) = v.get("gecmis").and_then(Value::as_str).and_then(again) {
        c.past = p;
    }
    if let Some(all) = v.get("adlar").and_then(Value::as_array) {
        let line = |s: &str| s.replace(['\n', '\r'], " ").trim().to_string();
        let text = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).map(line).unwrap_or_default();
        c.own.names = all.iter().map(|x| (text(x, "ne"), text(x, "ad"))).filter(|(of, name)| !of.is_empty() && name.chars().count() <= 40 && !of.contains(" : ")).take(60).collect();
    }
    let watts = |k: &str, was: u32| v.get(k).map_or(was, |w| w.as_u64().and_then(|w| u32::try_from(w).ok()).filter(|w| *w <= 3000).unwrap_or(0));
    (c.own.psu, c.own.cpu_max, c.own.gpu_max) = (watts("guc", c.own.psu), watts("islemci", c.own.cpu_max), watts("ekran", c.own.gpu_max));
    if let Some(mts) = v.get("bellek").and_then(Value::as_u64).filter(|n| *n != u64::from(memory_speed(&c.own.ram))) {
        c.own.ram = if (200..=20_000).contains(&mts) { format!("{mts} MT/s") } else { String::new() };
    }
    if let Some(light) = v.get("isik") {
        let at = |i: usize| light.get(i).and_then(Value::as_u64).filter(|t| *t > 0).map_or(LIGHT[i], |t| (t as u32).clamp(20, 120));
        let set = [at(0).min(at(1)), at(0).max(at(1))];
        c.own.light = (light.is_array() && set != LIGHT).then_some(set);
    }
    if let Some(l) = v.get("dil").and_then(Value::as_str).and_then(dil::Choice::from_name) {
        c.language = l;
    }
    config::save(&c).map_err(|e| e.to_string())
}

pub fn handle(r: &Request) -> Reply {
    if matches!(r.path, "/api/kucuk" | "/api/kare" | "/api/resim") {
        if token().is_empty() || !anahtar::same(param(r.query, "jeton").unwrap_or_default().as_bytes(), token().as_bytes()) {
            return problem("403 Forbidden", "jeton");
        }
        if r.path == "/api/resim" {
            return match resimler::small(&param(r.query, "ad").unwrap_or_default()) {
                Ok(bytes) => Reply { status: "200 OK", kind: "image/jpeg", body: bytes, restart: false },
                Err(e) => problem("404 Not Found", &e),
            };
        }
        let Some(path) = param(r.query, "yol").map(PathBuf::from) else { return problem("400 Bad Request", "yol") };
        let e = media::ending(&path);
        if !path.is_absolute() || !(media::VIDEO_ENDINGS.contains(&e.as_str()) || media::PICTURE_ENDINGS.contains(&e.as_str())) {
            return problem("400 Bad Request", t!("Resim ya da video değil"));
        }
        if r.path == "/api/kare" {
            let at = param(r.query, "an").and_then(|a| a.parse().ok()).unwrap_or(f64::NAN);
            return match film::is_film(&path).then(|| film::picture(&path, at)) {
                Some(Ok(bytes)) => Reply { status: "200 OK", kind: "image/jpeg", body: bytes, restart: false },
                _ => problem("404 Not Found", t!("Resim bulunamadı")),
            };
        }
        return match media::thumbnail(&path).and_then(|p| std::fs::read(p).map_err(|e| e.to_string())) {
            Ok(bytes) => Reply { status: "200 OK", kind: "image/jpeg", body: bytes, restart: false },
            Err(e) => problem("404 Not Found", &e),
        };
    }
    if !r.known {
        return problem("403 Forbidden", "X-Adareva");
    }
    let body: Value = if r.body.is_empty() { json!({}) } else { serde_json::from_slice(r.body).unwrap_or(json!({})) };
    match (r.method, r.path) {
        ("GET", "/api/oturum") => json_reply(json!({"surum": env!("ADAREVA_VERSION"), "jeton": token(), "dil": dil::code()})),
        ("GET", "/api/kullanim") => json_reply(crate::pay::json()),
        ("GET", "/api/surecler") => json_reply(procs::list_json()),
        ("GET", "/api/gecmis") => json_reply(past::seen(r.query)),
        ("GET", "/api/gecmis/an") => past::then(r.query).map_or_else(|| problem("400 Bad Request", "bas, son"), json_reply),
        ("GET" | "POST", "/api/gecmis/pencere") => json_reply(past::window(r.method == "POST")),
        ("POST", "/api/gecmis/sil") => json_reply(past::cleared()),
        ("GET", "/api/uygulamalar") => json_reply(apps::list_json()),
        ("POST", "/api/uygulamalar/dosya") => apps::file_json(&body).map_or_else(|e| problem("400 Bad Request", &e), json_reply),
        ("POST", "/api/ada") => {
            let tab = body.get("sekme").and_then(Value::as_str).unwrap_or("");
            if !ada::valid_tab(tab) {
                return problem("400 Bad Request", "sekme");
            }
            let (no, target) = ada::post(tab, body.get("ekran").and_then(Value::as_str).unwrap_or(""));
            json_reply(json!({"no": no, "hedef": target, "adalar": ada::islands()}))
        }
        ("POST", "/api/ada/tasima") => {
            tasima::say(&body);
            json_reply(json!({}))
        }
        ("GET", "/api/ada") => json_reply(json!({"adalar": ada::islands(), "acilali": ada::came_up()})),
        ("GET", "/api/ada-bekle") => {
            let after = param(r.query, "son").and_then(|s| s.parse().ok());
            let screen = param(r.query, "ekran").unwrap_or_default();
            tasima::watch(after.is_none());
            json_reply(ada::wait_json(after, &screen, Duration::from_secs(25)))
        }
        ("POST", "/api/ayar-penceresi" | "/api/ayar-penceresi/guncel" | "/api/ayar-penceresi/yaz") => {
            let Some(settings) = body.get("ayarlar").and_then(Value::as_object).cloned() else { return problem("400 Bad Request", "ayarlar") };
            let open = match r.path {
                "/api/ayar-penceresi" => pencere::open(settings, body.get("surum").and_then(Value::as_str).unwrap_or("")),
                "/api/ayar-penceresi/yaz" => {
                    pencere::write(settings);
                    true
                }
                _ => {
                    pencere::update(settings);
                    true
                }
            };
            json_reply(json!({"acik": open}))
        }
        ("GET", "/api/ayar-penceresi") => json_reply(pencere::wait_json(param(r.query, "son").and_then(|s| s.parse().ok()), Duration::from_secs(25))),
        ("GET", "/api/wifi") => json_reply(kablosuz::list(param(r.query, "bak").as_deref() == Some("1"))),
        ("POST", "/api/wifi") => {
            let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("");
            let yes = |k: &str| body.get(k).and_then(Value::as_bool).unwrap_or(false);
            let done = if yes("kes") { kablosuz::leave() } else { kablosuz::join(text("ad"), yes("kilitli"), text("sifre")) };
            json_reply(done.map_or_else(|e| json!({"tamam": false, "hata": e}), |_| json!({"tamam": true})))
        }
        ("POST", "/api/kisayollar") => {
            let wants: Vec<kisayol::Want> = body
                .get("liste")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|w| {
                    let tab = w.get("sekme")?.as_str()?;
                    let keys = w.get("tus")?.as_str()?;
                    let title = w.get("ad").and_then(Value::as_str).unwrap_or(tab);
                    (ada::valid_tab(tab) && !keys.is_empty()).then(|| kisayol::Want { tab: tab.into(), title: title.chars().take(60).collect(), keys: keys.into() })
                })
                .take(40)
                .collect();
            let exe = std::env::current_exe().ok().filter(|p| p.is_file()).unwrap_or_else(|| "/usr/local/bin/adareva-sensors".into());
            let done = kisayol::apply(&wants, &exe);
            let failed: Vec<String> = done.iter().filter(|d| d.state != "tamam").map(|d| format!("{}: {}", d.keys, d.note)).collect();
            if body.get("ilk").and_then(Value::as_bool) == Some(true) && !failed.is_empty() {
                crate::notify("configure-shortcuts", t!("Adareva kısayolu kurulamadı"), &t!("{}. Adareva Ayarları → Kısayollar'dan başka bir tuş seçebilirsiniz.", failed.join("; ")));
            }
            json_reply(json!({"sonuclar": done.iter().map(|d| json!({"sekme": d.tab, "tus": d.keys, "durum": d.state, "not": d.note})).collect::<Vec<_>>()}))
        }
        ("POST", "/api/surecler/kapat") => {
            let pids: Vec<i32> = body.get("pidler").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).filter_map(|p| i32::try_from(p).ok()).collect();
            let force = body.get("zorla").and_then(Value::as_bool).unwrap_or(false);
            let sent = procs::end(&pids, force);
            json_reply(json!({"gonderilen": sent}))
        }
        ("POST", "/api/surecler/canli") => {
            let pids: Vec<i32> = body.get("pidler").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).filter_map(|p| i32::try_from(p).ok()).collect();
            json_reply(json!({"kalan": procs::alive(&pids)}))
        }
        ("GET", "/api/diskler") => json_reply(drives::list_json()),
        ("POST", "/api/donusturme/teklif") => json_reply(offers::answer(&files_of(&body))),
        ("POST", "/api/donusturme") => {
            let files = files_of(&body);
            let Some(to) = body.get("hedef").and_then(Value::as_str).and_then(offers::What::from_key) else { return problem("400 Bad Request", "hedef") };
            if files.is_empty() {
                return problem("400 Bad Request", t!("Dosya yok"));
            }
            let also = offers::packs(&body["gerek"]);
            json_reply(json!({"no": jobs::start(move |p| offers::make(&files, to, &also, p))}))
        }
        ("POST", "/api/film" | "/api/film/sonuc" | "/api/film/yap") => {
            let Some(file) = body.get("yol").and_then(Value::as_str).map(PathBuf::from).filter(|f| film::is_film(f)) else { return problem("400 Bad Request", t!("Bu dosya okunamadı")) };
            let (wish, to) = (film::wish(&body["istek"]), film::save_as(&body["istek"]));
            let said = match r.path {
                "/api/film" => film::look(&file),
                "/api/film/sonuc" => film::outcome(&file, &wish, to),
                _ => Ok(json!({"no": jobs::start(move |p| film::job(&file, &wish, to, p))})),
            };
            said.map_or_else(|why| problem("400 Bad Request", &why), json_reply)
        }
        ("POST", "/api/film/fare") => {
            film::fare::say(body);
            json_reply(json!({}))
        }
        ("GET", "/api/film/fare") => json_reply(film::fare::wait_json(param(r.query, "son").and_then(|s| s.parse().ok()), Duration::from_secs(25))),
        ("GET", "/api/is") => match param(r.query, "no").and_then(|n| n.parse().ok()).and_then(jobs::status) {
            Some(mut v) => {
                v["eksik"] = offers::lacking(&v["eksik"]);
                json_reply(v)
            }
            None => problem("404 Not Found", t!("Böyle bir iş yok")),
        },
        ("POST", "/api/is/durdur") => json_reply(json!({"tamam": body.get("no").and_then(Value::as_u64).is_some_and(jobs::stop)})),
        ("POST", "/api/video") => {
            let Some(path) = body.get("yol").and_then(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute()) else { return problem("400 Bad Request", "yol") };
            let size = (body.get("genislik").and_then(Value::as_u64), body.get("yukseklik").and_then(Value::as_u64));
            let (Some(w), Some(h)) = size else { return problem("400 Bad Request", "boyut") };
            let (w, h) = ((w as u32).clamp(64, 7680), (h as u32).clamp(64, 7680));
            json_reply(json!({"no": jobs::start(move |p| media::prepare_video(&path, (w, h), p).map(|out| vec![out]))}))
        }
        ("GET", "/api/ekranlar") => {
            let all = media::screens();
            let main = media::main_screen(&all);
            json_reply(json!({"ekranlar": all.iter().enumerate().map(|(i, s)| json!({"ad": s.name, "x": s.x, "y": s.y, "genislik": s.w, "yukseklik": s.h, "ana": Some(i) == main})).collect::<Vec<_>>()}))
        }
        ("GET", "/api/ekran-goruntuleri") => {
            let dir = screenshot_dir();
            let files = newest(&dir, &["png", "jpg", "jpeg", "webp"], 8);
            json_reply(json!({"klasor": dir.to_string_lossy(), "dosyalar": files.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>()}))
        }
        ("GET", "/api/videolar") => {
            let mut list: Vec<Value> = Vec::new();
            for (dir, own) in [(media::data_dir().join("videolar"), true), (user_dir("XDG_VIDEOS_DIR", "Videos"), false)] {
                for p in newest(&dir, &media::VIDEO_ENDINGS, 60) {
                    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    list.push(json!({"yol": p.to_string_lossy(), "ad": p.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default(), "boyut": size, "hazir": own}));
                }
            }
            json_reply(json!({"videolar": list, "klasor": user_dir("XDG_VIDEOS_DIR", "Videos").to_string_lossy()}))
        }
        ("GET", "/api/resimler") => {
            let size = |name, most| param(r.query, name).and_then(|n| n.parse::<u32>().ok()).unwrap_or(most).clamp(320, 7680);
            resimler::list_json(&param(r.query, "bolum").unwrap_or_default(), (size("en", 1920), size("boy", 1080))).map_or_else(|| problem("400 Bad Request", "bolum"), json_reply)
        }
        ("POST", "/api/duvar-kagidi") => {
            let id = body.get("resim").and_then(Value::as_str).unwrap_or("").to_string();
            if !resimler::is_ours(&id) {
                return problem("400 Bad Request", t!("Resim bulunamadı"));
            }
            let size = |name, most| body.get(name).and_then(Value::as_u64).unwrap_or(most).clamp(320, 7680) as u32;
            let size = (size("en", 1920), size("boy", 1080));
            json_reply(json!({"no": jobs::start(move |p| resimler::large(&id, size, p).map(|out| vec![out]))}))
        }
        ("POST", "/api/cop") => json_reply(trash_videos(&files_of_key(&body, "yollar"))),
        ("GET", "/api/ayarlar") => json_reply(settings_json()),
        ("GET", "/api/ariza") => json_reply(json!({"metin": ariza::text("", &crate::found_plain())})),
        ("POST", "/api/ariza") => match ariza::address(&ariza::field(&body, "sistem"), &ariza::field(&body, "ayrintilar"), &crate::found_plain()) {
            Some(address) => json_reply(json!({"adres": address})),
            None => problem("400 Bad Request", t!("Bu kopyanın yayın sayfası yok")),
        },
        ("POST", "/api/ariza/yaz") => match ariza::write(&ariza::text(&ariza::field(&body, "ayrintilar"), &crate::found_plain())) {
            Ok(path) => json_reply(json!({"yol": path})),
            Err(e) => problem("500 Internal Server Error", &e),
        },
        ("GET", "/api/cihazlar") => json_reply(devices_json()),
        ("POST", "/api/karekod") => match body.get("ag").and_then(Value::as_str).and_then(|ip| ip.parse().ok()).and_then(|ip| guests::picture(ip, crate::panel_port())) {
            Some(picture) => json_reply(picture),
            None => problem("400 Bad Request", t!("Bu bilgisayarın evdeki ağda adresi yok")),
        },
        ("POST", "/api/karekod/kapat") => {
            guests::drop_ticket();
            json_reply(devices_json())
        }
        ("GET", "/api/ek-paketler") => json_reply(packs::json()),
        ("POST", "/api/ek-paketler") => {
            let word = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("");
            packs::act(word("id"), word("is")).map_or_else(|e| problem("400 Bad Request", &e), |()| json_reply(packs::json()))
        }
        ("GET", "/api/paket") => json_reply(paket::json()),
        ("POST", "/api/paket") => paket::install(&files_of_key(&body, "paketler")).map_or_else(|e| problem("400 Bad Request", &e), |()| json_reply(paket::json())),
        ("POST", "/api/duvar") => duvar::let_in().map_or_else(|e| problem("400 Bad Request", &e), |()| json_reply(paket::json())),
        ("POST", "/api/cihazlar/unut") => {
            guests::forget(body.get("anahtar").and_then(Value::as_str).unwrap_or(""));
            json_reply(devices_json())
        }
        ("POST", "/api/ayarlar") => {
            let was = config::load().port;
            match save_settings(&body) {
                Ok(()) => {
                    let port = config::load().port;
                    if port != was {
                        ada::post_settings(json!({"port": port}).as_object().cloned().unwrap_or_default());
                    }
                    Reply { restart: true, ..json_reply(json!({"tamam": true})) }
                }
                Err(e) => problem("400 Bad Request", &e),
            }
        }
        ("GET", "/api/bakim") => json_reply(bakim::kos::json(param(r.query, "pencere").as_deref() == Some("1"))),
        ("GET", "/api/bakim/kisa") => json_reply(bakim::kos::short()),
        ("GET", "/api/bakim/rapor") => bakim::kos::report_text().map_or_else(|| problem("404 Not Found", t!("Rapor bulunamadı")), |t| json_reply(json!({"metin": t}))),
        ("POST", "/api/bakim/baslat") => {
            let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("");
            bakim::kos::start(&files_of_key(&body, "isler"), text("bitis"), text("ad")).map_or_else(|e| problem("400 Bad Request", &e), |_| json_reply(json!({"tamam": true})))
        }
        ("POST", "/api/bakim/duzelt") => bakim::kos::mend(&files_of_key(&body, "cozumler")).map_or_else(|e| problem("400 Bad Request", &e), |_| json_reply(json!({"tamam": true}))),
        ("POST", "/api/bakim/sil") => bakim::kos::delete(&files_of_key(&body, "satirlar")).map_or_else(|e| problem("400 Bad Request", &e), |_| json_reply(json!({"tamam": true}))),
        ("POST", "/api/bakim/geri-getir") => {
            bakim::kos::put_back(body.get("hepsi").and_then(Value::as_bool).unwrap_or(false));
            json_reply(json!({"tamam": true}))
        }
        ("POST", "/api/bakim/durdur") => {
            bakim::kos::stop();
            json_reply(json!({"tamam": true}))
        }
        ("POST", "/api/bakim/tamam") => {
            bakim::kos::dismiss();
            json_reply(json!({"tamam": true}))
        }
        ("POST", "/api/bakim/hatirlat") => {
            bakim::gecmis::set_remind(body.get("acik").and_then(Value::as_bool).unwrap_or(true));
            json_reply(json!({"tamam": true}))
        }
        ("POST", "/api/bakim/pencere") => json_reply(json!({"acik": bakim::kos::call_window(body.get("hazir").and_then(Value::as_str).unwrap_or(""))})),
        ("GET", "/api/disk") => json_reply(disk::json(r.query)),
        ("POST", "/api/disk") => disk::press(&body).map_or_else(|e| problem("400 Bad Request", &e), |()| json_reply(disk::json(body.get("sor").and_then(Value::as_str).unwrap_or("")))),
        ("GET", "/api/guncelleme") => json_reply(guncelle::json()),
        ("GET", "/api/mod") => json_reply(json!({"mod": kip::now().id()})),
        ("POST", "/api/mod") => match body.get("mod").and_then(Value::as_str).and_then(kip::Mode::from_id) {
            Some(mode) => {
                kip::take(mode);
                json_reply(json!({"tamam": true, "mod": kip::now().id()}))
            }
            None => problem("400 Bad Request", t!("Bilinmeyen veri")),
        },
        ("GET", "/api/yenilikler") => json_reply(guncelle::news_json()),
        ("GET", "/api/surum-notlari") => json_reply(guncelle::notes_json()),
        ("POST", "/api/yenilikler") => {
            guncelle::news_told();
            json_reply(json!({"tamam": true}))
        }
        ("POST", "/api/guncelleme") => guncelle::ask(body.get("is").and_then(Value::as_str).unwrap_or("")).map_or_else(|e| problem("400 Bad Request", &e), |_| json_reply(json!({"tamam": true}))),
        ("POST", "/api/guncelleme/ayar") => {
            let mut c = config::load();
            c.updates = body.get("kendisi").and_then(Value::as_bool).unwrap_or(c.updates);
            match config::save(&c) {
                Ok(()) => json_reply(json!({"tamam": true})),
                Err(e) => problem("500 Internal Server Error", &e.to_string()),
            }
        }
        ("GET", "/api/indirilenler") => json_reply(json!({"klasor": convert::downloads().to_string_lossy()})),
        ("GET", "/api/veri") => match param(r.query, "ad") {
            Some(name) if kept_file(&name).is_some() => json_reply(json!({"veri": read_kept(&name)})),
            _ => problem("400 Bad Request", t!("Bilinmeyen veri")),
        },
        ("POST", "/api/veri") => {
            let name = body.get("ad").and_then(Value::as_str).unwrap_or("");
            match write_kept(name, body.get("veri").unwrap_or(&Value::Null)) {
                Ok(()) => json_reply(json!({"tamam": true})),
                Err(e) => problem("400 Bad Request", &e),
            }
        }
        ("POST", "/api/yedek" | "/api/yedek/bak" | "/api/yedek/yukle") => {
            let Some(path) = body.get("yol").and_then(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute()) else { return problem("400 Bad Request", "yol") };
            let settings = body.get("ayarlar").unwrap_or(&Value::Null);
            let done = match r.path {
                "/api/yedek" => yedek::save(&path, settings).map(|p| json_reply(json!({"yol": p.to_string_lossy()}))),
                "/api/yedek/bak" => yedek::look(&path).map(json_reply),
                _ => yedek::restore(&path, settings).map(|d| Reply { restart: d.restart, ..json_reply(json!({"ayarlar": d.settings, "onceki": d.before.to_string_lossy()})) }),
            };
            done.unwrap_or_else(|e| problem("400 Bad Request", &e))
        }
        _ => problem("404 Not Found", t!("Bilinmeyen istek")),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn ask(method: &str, path: &str, query: &str, body: &str, known: bool) -> (String, Value) {
        let r = handle(&Request { method, path, query, body: body.as_bytes(), known });
        (r.status.to_string(), serde_json::from_slice(&r.body).unwrap_or(Value::Null))
    }

    #[test]
    fn only_who_has_the_key_is_answered() {
        assert_eq!(ask("GET", "/api/oturum", "", "", false).0, "403 Forbidden");
        let (status, v) = ask("GET", "/api/oturum", "", "", true);
        assert_eq!(status, "200 OK");
        assert_eq!(v["jeton"].as_str(), Some(token()));
        assert_eq!(token().len(), 32);
    }

    #[test]
    fn small_pictures_need_the_token() {
        assert_eq!(ask("GET", "/api/kucuk", "yol=%2Ftmp%2Fa.mp4&jeton=yanlis", "", false).0, "403 Forbidden");
        let q = format!("yol=%2Fetc%2Fpasswd&jeton={}", token());
        assert_eq!(ask("GET", "/api/kucuk", &q, "", false).0, "400 Bad Request");
    }

    #[test]
    fn queries_are_decoded() {
        assert_eq!(param("a=1&yol=%2Fhome%2Fb%20c%C4%B1.mp4", "yol").as_deref(), Some("/home/b cı.mp4"));
        assert_eq!(param("yol=a+b", "yol").as_deref(), Some("a b"));
        assert_eq!(param("x=1", "yol"), None);
        assert_eq!(decode("%zz%4"), "%zz%4");
    }

    #[test]
    fn only_the_wallpaper_sources_pictures_are_given() {
        assert_eq!(ask("GET", "/api/resim", "ad=ps-1&jeton=yanlis", "", false).0, "403 Forbidden");
        assert_eq!(ask("GET", "/api/resim", &format!("ad=..%2F..%2Fetc%2Fpasswd&jeton={}", token()), "", false).0, "404 Not Found");
        assert_eq!(ask("GET", "/api/resimler", "bolum=..%2Fx", "", true).0, "400 Bad Request");
        assert_eq!(ask("POST", "/api/duvar-kagidi", "", r#"{"resim":"https://evil.example/x.jpg"}"#, true).0, "400 Bad Request");
    }

    #[test]
    fn kept_things_are_read_back_and_only_known_names_kept() {
        let _one = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!("adareva-veri-{}", std::process::id()));
        unsafe { std::env::set_var("XDG_DATA_HOME", &home) };
        let (s, _) = ask("POST", "/api/veri", "", r#"{"ad":"notlar","veri":[{"metin":"Süt al","zaman":1}]}"#, true);
        assert_eq!(s, "200 OK");
        let (_, v) = ask("GET", "/api/veri", "ad=notlar", "", true);
        assert_eq!(v["veri"][0]["metin"], "Süt al");
        assert_eq!(ask("POST", "/api/veri", "", r#"{"ad":"../etc","veri":1}"#, true).0, "400 Bad Request");
        assert_eq!(ask("GET", "/api/veri", "ad=yapilacaklar", "", true).1["veri"], Value::Null);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_conversion_needs_a_target() {
        assert_eq!(ask("POST", "/api/donusturme", "", r#"{"dosyalar":["/tmp/a.wav"]}"#, true).0, "400 Bad Request");
        assert_eq!(ask("POST", "/api/donusturme", "", r#"{"dosyalar":["/tmp/a.wav"],"hedef":"filee:yok"}"#, true).0, "400 Bad Request");
        let (_, v) = ask("POST", "/api/donusturme/teklif", "", r#"{"dosyalar":["/tmp/a.bilinmez"]}"#, true);
        assert_eq!((v["secenekler"].as_array().map(Vec::len), v["ad"].as_str()), (Some(0), Some("a.bilinmez")));
        let (_, v) = ask("POST", "/api/donusturme/teklif", "", r#"{"dosyalar":["/tmp/yok/a.zip"]}"#, true);
        let first = &v["secenekler"][0];
        assert_eq!((first["ad"].as_str(), first["hedef"].as_str(), first["onde"].as_bool()), (Some("Klasöre çıkar"), Some("filee:folder"), Some(true)));
        assert_eq!((v["bicim"].as_str(), v["simge"].as_str()), (Some("ZIP"), Some("raf")));
        assert_eq!(ask("GET", "/api/is", "no=999999", "", true).0, "404 Not Found");
        let (_, v) = ask("POST", "/api/cop", "", r#"{"yollar":["/etc/passwd","/tmp/x.mp4","goreli.mp4"]}"#, true);
        assert_eq!(v["tasindi"], 0);
        assert_eq!(v["olmadi"].as_array().map(Vec::len), Some(3));
    }
}
