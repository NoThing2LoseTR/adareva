mod ada;
mod adb;
mod anahtar;
#[cfg(test)]
mod bent;
mod api;
mod apps;
mod ariza;
mod bakim;
mod brand;
mod config;
mod convert;
mod dil;
mod disk;
mod drives;
mod duvar;
mod edit;
mod filee;
mod film;
mod gpu;
mod guests;
mod heat;
mod isi;
mod kip;
mod pay;
mod guncelle;
mod kilavuz;
mod jobs;
mod kablosuz;
mod kayit;
mod kisayol;
mod kwin;
mod linux;
mod marks;
mod media;
mod names;
mod news;
mod offers;
mod okuma;
mod paket;
mod past;
mod page;
mod pc;
mod pencere;
mod pil;
mod power;
mod procs;
mod resimler;
mod server;
mod ses;
mod sleep;
mod smbios;
mod son;
mod tasima;
mod trash;
mod usb;
mod watts;
mod yedek;

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use linux::{Linux, Roots};

pub fn log(msg: &str) {
    eprintln!("adareva-sensors: {msg}");
}

pub fn snapshot_json() -> String {
    Some(okuma::with(|n| n.panel.to_string())).filter(|t| !t.is_empty()).unwrap_or_else(|| "{}".into())
}

pub fn things() -> Vec<linux::Thing> {
    okuma::with(|n| n.things.clone())
}

pub fn parts_json() -> serde_json::Value {
    okuma::with(|n| n.parts.clone())
}

pub fn lan_ip() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
        _ => None,
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn usb_says() -> (&'static str, String) {
    match usb::state() {
        usb::State::Off if config::load().usb => ("bakiliyor", t!("Bakılıyor…").to_string()),
        usb::State::Off => ("kapali", t!("Kapalı").to_string()),
        usb::State::NoAdb => ("adb-yok", t!("Bunun için Google'ın adb aracı gerekiyor; Adareva Ayarları → Telefon paneli'ndeki Kur düğmesi kurar.").to_string()),
        usb::State::NoPhone => ("telefon-yok", t!("Telefon bekleniyor (USB hata ayıklama açık olmalı)").to_string()),
        usb::State::Unauthorized => ("izin", t!("Telefonda \"USB hata ayıklamaya izin ver\" sorusuna Evet deyin").to_string()),
        usb::State::Showing(m) => ("gosteriyor", t!("Gösteriyor: {}", m.join(", "))),
    }
}

pub fn setup_page() -> String {
    let found = okuma::with(|n| n.found.clone());
    let cfg = config::load();
    let mut rows = String::new();
    for f in &found {
        let (mark, class, note) = match (&f.value, &f.from) {
            (Some(v), from) => ("✓", "ok", format!("<b>{}</b> <small>{}</small>", escape(v), escape(from.as_deref().unwrap_or("")))),
            (None, _) => ("–", "no", format!("<small>{}</small>", escape(f.hint))),
        };
        rows.push_str(&format!("<tr class=\"{class}\"><td>{mark}</td><td>{}</td><td>{note}</td></tr>\n", escape(&f.what)));
    }
    let usb = usb_says().1;
    let wifi = if cfg.wifi { lan_ip().map(|ip| format!("http://{ip}:{}/", panel_port())).unwrap_or_else(|| t!("Ağ adresi bulunamadı").into()) } else { t!("Kapalı").into() };
    format!(
        "<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Adareva · {}</title>
<style>body{{margin:0;padding:24px;background:#05060c;color:#e8eaf6;font:15px/1.5 system-ui,sans-serif}}h1{{font-size:22px;margin:0 0 4px}}p{{color:#9aa0c0;margin:0 0 18px}}
table{{border-collapse:collapse;width:100%;max-width:980px}}td{{padding:8px 10px;border-bottom:1px solid #1c2040;vertical-align:top}}td:first-child{{width:22px;font-weight:700}}
tr.ok td:first-child{{color:#4ade80}}tr.no td:first-child{{color:#f59e0b}}small{{color:#9aa0c0}}.box{{background:#0d1030;border-radius:12px;padding:12px 16px;margin:0 0 18px;max-width:950px}}a{{color:#8ab4ff}}</style></head><body>
<h1>Adareva · {} (CachyOS)</h1><p>{} Panel: <a href=\"/\">/</a></p>
<div class=\"box\">USB: {}<br>{}: {}</div>
<table>{rows}</table></body></html>",
        dil::code(),
        t!("kurulum"),
        t!("telefon paneli"),
        escape(t!("Değerler Linux'un kendi sensörlerinden okunur; bulunamayanlar panelde \"--\" görünür ya da hiç yer almaz.")),
        escape(&usb),
        t!("Wi-Fi adresi"),
        escape(&wifi)
    )
}

pub fn found_plain() -> Vec<(String, String)> {
    let found = okuma::with(|n| n.found.clone());
    let bare = |what: &str| what.split_once(": ").filter(|(kind, _)| matches!(*kind, "Fan" | "Disk")).map_or(what, |(kind, _)| kind).to_string();
    let how = |f: &linux::Found| match (&f.value, &f.from) {
        (Some(v), Some(from)) => format!("{v} ← {from}"),
        (Some(v), None) => v.clone(),
        (None, from) => [from.as_deref().unwrap_or(""), "–"].join(" ").trim().to_string(),
    };
    found.iter().map(|f| (bare(&f.what), how(f))).collect()
}

fn print_records() {
    let of_service = ask_service("GET", "/api/ariza", &serde_json::Value::Null).and_then(|v| v["metin"].as_str().map(str::to_string));
    println!("{}", of_service.unwrap_or_else(|| ariza::text("", &[])));
}

fn check() {
    let mut linux = Linux::new(Roots::real(), &config::load(), gpu::start());
    let _ = linux.read(Instant::now());
    std::thread::sleep(Duration::from_millis(2500));
    let found = linux.read(Instant::now()).found;
    let mut missing: Vec<(&str, Vec<&str>)> = Vec::new();
    for f in &found {
        match (&f.value, if f.hint.is_empty() { t!("yok") } else { f.hint }) {
            (Some(v), _) => println!("  ✓ {}: {v}", f.what),
            (None, why) => match missing.iter_mut().find(|(w, _)| *w == why) {
                Some((_, all)) => all.push(&f.what),
                None => missing.push((why, vec![&f.what])),
            },
        }
    }
    for (why, all) in missing {
        println!("  – {}: {why}", all.join(", "));
    }
}

fn keep_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = media::data_dir();
    let done = std::fs::create_dir_all(&dir).and_then(|_| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)));
    if let Err(e) = done {
        log(&format!("{}: {e}", dir.display()));
    }
}

static PANEL: AtomicU16 = AtomicU16::new(0);

pub fn panel_port() -> u16 {
    PANEL.load(Ordering::SeqCst)
}

fn door(port: u16, open: impl Fn(u16) -> std::io::Result<server::Server>) -> Option<(u16, server::Server)> {
    let until = Instant::now() + Duration::from_secs(6);
    let e = loop {
        match open(port) {
            Ok(s) => return Some((port, s)),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && Instant::now() < until => std::thread::sleep(Duration::from_millis(400)),
            Err(e) => break e,
        }
    };
    log(&format!("port {port}: {e}"));
    (2..40).filter_map(|n| port.checked_add(n)).find_map(|p| Some((p, open(p).ok()?)))
}

fn serve() {
    keep_to_the_user();
    let cfg = config::load();
    okuma::start(&cfg);
    anahtar::drop_old();
    let Some((mine, island)) = door(anahtar::port(cfg.port), server::start_island) else { std::process::exit(1) };
    anahtar::tell_doors(mine, cfg.port);
    anahtar::begin();
    let panel = door(cfg.port, |port| server::start(port, cfg.wifi));
    let at = panel.as_ref().map_or(0, |(port, _)| *port);
    PANEL.store(at, Ordering::SeqCst);
    anahtar::tell_doors(mine, at);
    filee::job::start();
    bakim::kos::resume();
    bakim::gecmis::watch_month();
    guncelle::start();
    isi::start(&cfg);
    kip::start();
    past::watch::start(&cfg);
    son::start();
    let usb = (cfg.usb && at > 0).then(|| usb::start(at));
    if cfg.usb || cfg.wifi {
        sleep::start();
    }
    log(&format!("serving on port {at}{}, the island on {mine}", if cfg.wifi { " (home network too, with a code)" } else { "" }));
    let _keep = (island, panel, usb);
    loop {
        std::thread::park();
    }
}

pub fn restart() {
    use std::os::unix::process::CommandExt;
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(300));
        past::watch::save_now();
        let exe = std::env::current_exe().ok().filter(|p| p.is_file()).unwrap_or_else(|| "/usr/local/bin/adareva-sensors".into());
        let e = std::process::Command::new(exe).exec();
        log(&format!("restart: {e}"));
        std::process::exit(3);
    });
}

fn open_window(what: &str, name: &str) {
    let islands = |v: &serde_json::Value| v["adalar"].as_u64().unwrap_or(0) > 0;
    let problem = match ask_service("POST", "/api/ada", &serde_json::json!({"sekme": what, "ekran": ""})) {
        Some(v) if islands(&v) => return,
        Some(_) => {
            for _ in 0..24 {
                std::thread::sleep(Duration::from_millis(500));
                if ask_service("GET", "/api/ada", &serde_json::Value::Null).is_some_and(|v| islands(&v)) {
                    return;
                }
            }
            t!("Adareva bulunamadı. Düzen kurulu değilse kurulum klasöründe: bash kur.sh --sadece-duzen")
        }
        None => t!("Adareva servisi çalışmıyor: systemctl --user restart adareva-sensors"),
    };
    eprintln!("{}: {problem}", t!("{} açılamadı", name));
    notify("configure", &t!("{} açılamadı", name), problem);
    std::process::exit(1);
}

pub fn notify(icon: &str, summary: &str, body: &str) {
    let _ = std::process::Command::new("busctl")
        .args(["--user", "--", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", "susssasa{sv}i", "Adareva", "0", icon, summary, body, "0", "0", "8000"])
        .output();
}

fn ask_island(tab: Option<&String>) {
    let Some(tab) = tab.filter(|t| ada::valid_tab(t)) else {
        eprintln!("{}", t!("kullanım: adareva-sensors --ada SEKME   (ör. ara, takvim, gorev)"));
        std::process::exit(2);
    };
    if ask_service("POST", "/api/ada", &serde_json::json!({"sekme": tab, "ekran": ada::active_screen()})).is_none() {
        eprintln!("{}", t!("Adareva servisine ulaşılamadı (systemctl --user status adareva-sensors)"));
        notify("dialog-warning", &t!("{} açılamadı", t!("Adareva")), t!("Adareva servisi çalışmıyor: systemctl --user restart adareva-sensors"));
        std::process::exit(1);
    }
}

fn ask_mode(mode: Option<&String>) {
    if mode.and_then(|m| kip::Mode::from_id(m)).is_none() {
        eprintln!("{}", t!("kullanım: adareva-sensors --mod dengeli|oyun|is|ekonomi"));
        std::process::exit(2);
    }
    if ask_service("POST", "/api/mod", &serde_json::json!({"mod": mode})).is_none() {
        eprintln!("{}", t!("Adareva servisine ulaşılamadı (systemctl --user status adareva-sensors)"));
        std::process::exit(1);
    }
}

fn ask_service(method: &str, path: &str, body: &serde_json::Value) -> Option<serde_json::Value> {
    use std::io::{Read, Write};
    let body = body.to_string();
    let port = anahtar::doors().map_or_else(|| anahtar::port(config::load().port), |(island, _)| island);
    let key = anahtar::read()?;
    let sent = std::net::TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(2)).and_then(|mut s| {
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        write!(s, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Adareva: {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
        let mut answer = String::new();
        s.read_to_string(&mut answer)?;
        Ok(answer)
    });
    let answer = sent.ok().filter(|a| a.starts_with("HTTP/1.1 200"))?;
    serde_json::from_str(answer.split_once("\r\n\r\n")?.1).ok()
}

fn state_for_installer() {
    let ask = |path| ask_service("GET", path, &serde_json::Value::Null);
    let (Some(who), Some(islands)) = (ask("/api/oturum"), ask("/api/ada")) else { std::process::exit(1) };
    let number = |k: &str| islands.get(k).and_then(serde_json::Value::as_u64);
    println!("{} {} {}", who.get("surum").and_then(serde_json::Value::as_str).unwrap_or("?"), number("adalar").unwrap_or(0), number("acilali").map_or("-".to_string(), |ms| ms.to_string()));
}

fn screens_for_installer() {
    let all = media::screens();
    let main = media::main_screen(&all);
    for (i, s) in all.iter().enumerate() {
        println!("{} {} {} {} {} {}", if Some(i) == main { "ana" } else { "yan" }, s.x, s.y, s.w, s.h, s.name);
    }
}

fn prepare_for_installer(args: &[String]) {
    let (Some(src), Some(w), Some(h)) = (args.first(), args.get(1).and_then(|v| v.parse().ok()), args.get(2).and_then(|v| v.parse().ok())) else {
        eprintln!("{}", t!("kullanım: adareva-sensors --video-hazirla KAYNAK GENİŞLİK YÜKSEKLİK"));
        std::process::exit(2);
    };
    match media::prepare_video(std::path::Path::new(src), (w, h), &jobs::Progress::quiet()) {
        Ok(out) => {
            eprintln!();
            println!("{out}");
        }
        Err(e) => {
            eprintln!("\n{e}");
            std::process::exit(1);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--power") => power::run(),
        Some("--guncelle-kok") => std::process::exit(guncelle::as_root(&args[2..])),
        Some("--rest") => usb::rest_now(),
        Some("--check") => check(),
        Some("--ekranlar") => screens_for_installer(),
        Some("--durum") => state_for_installer(),
        Some("--ayarlar") => open_window("ayarlar", t!("Adareva Ayarları")),
        Some("--bakim") => open_window("bakim-penceresi", t!("Adareva Bakım")),
        Some("--disk-alani") => open_window(bakim::kos::DISK, t!("Disk alanı")),
        Some("--gecmis") => open_window("gecmis", t!("Geçmiş")),
        Some("--kilavuz") => kilavuz::open(args.get(2).and_then(|p| p.parse().ok())),
        Some("--rehber") => open_window("rehber", t!("İlk adımlar")),
        Some("--yenilikler") => {
            let _ = ask_service("POST", "/api/ada", &serde_json::json!({"sekme": "yenilikler", "ekran": ""}));
        }
        Some(bakim::isci::WORKER) => std::process::exit(bakim::isci::main(&args[2..])),
        Some(bakim::saat::BACK) => bakim::saat::back(std::path::Path::new(bakim::saat::RECORD)),
        Some(bakim::kisi::PERSONAL) => std::process::exit(bakim::kisi::main(&args[2..])),
        Some("--video-hazirla") => prepare_for_installer(&args[2..]),
        Some("--depolar") => std::process::exit(bakim::depo::main(&args[2..])),
        Some("--ada") => ask_island(args.get(2)),
        Some("--mod") => ask_mode(args.get(2)),
        Some("--kayitlar") => print_records(),
        Some("--ayar-penceresi") => {
            let why = pencere::run(args.get(2).map_or("", String::as_str), args.get(3).map_or("8642", String::as_str), args.get(4).map(String::as_str));
            eprintln!("{}", t!("Pencere açılamadı: {}", why));
            std::process::exit(1);
        }
        Some("--kisayollari-kaldir") => {
            let exe = std::env::current_exe().unwrap_or_else(|_| "/usr/local/bin/adareva-sensors".into());
            kisayol::apply(&[], &exe);
        }
        Some("--version") => println!("adareva-sensors {}", env!("ADAREVA_VERSION")),
        Some(other) if other != "--serve" => {
            eprintln!("{}", t!("adareva-sensors: bilinmeyen seçenek {}", other));
            std::process::exit(2);
        }
        _ => serve(),
    }
}
