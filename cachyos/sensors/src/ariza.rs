use std::process::{Command, Stdio};

use serde_json::Value;

use crate::kayit::{self, Who};
use crate::{adb, bakim, config, dil, guncelle, media, t};

fn said(cmd: &str, args: &[&str]) -> String {
    let out = Command::new("timeout").args(["15", cmd]).args(args).env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE").stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

fn who() -> Who {
    let uid = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(u32::MAX);
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let host = ["/etc/hostname", "/proc/sys/kernel/hostname"].iter().filter_map(|f| std::fs::read_to_string(f).ok());
    let mut names = names_in(&passwd, uid);
    names.extend(std::env::var("USER"));
    Who {
        home: media::home().to_string_lossy().into_owned(),
        places: ["/home", "/run/media", "/media", "/mnt"].map(String::from).to_vec(),
        open: Vec::new(),
        ours: [".config/adareva", ".local/share/adareva", ".cache/adareva", ".local/share/plasma/plasmoids/org.adareva.island", ".local/share/plasma/wallpapers/org.adareva.video"].map(String::from).to_vec(),
        theirs: [".local/share/adareva/videolar"].map(String::from).to_vec(),
        names,
        pcs: host.map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect(),
        keys: adb::phones().map(|all| all.into_iter().map(|(serial, _)| serial).collect()).unwrap_or_default(),
        plain: vec![env!("ADAREVA_VERSION").into()],
    }
}

fn names_in(passwd: &str, uid: u32) -> Vec<String> {
    let Some(f) = passwd.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f.len() > 5 && f[2].parse() == Ok(uid)) else { return Vec::new() };
    let full = f[4].split(',').next().unwrap_or("").trim();
    let mut all = vec![full.to_string(), f[0].to_string()];
    all.extend(full.split_whitespace().map(str::to_string));
    all.retain(|n| !n.is_empty());
    all
}

fn brief(line: &str) -> String {
    let mut f = line.splitn(4, ' ');
    let (Some(time), Some(_), Some(from), Some(rest)) = (f.next(), f.next(), f.next(), f.next()) else { return line.into() };
    if time.len() < 19 || !time.is_ascii() || time.as_bytes()[10] != b'T' {
        return line.into();
    }
    let from = from.trim_end_matches(':').split('[').next().unwrap_or(from);
    let rest = rest.strip_prefix(from).and_then(|r| r.strip_prefix(": ")).unwrap_or(rest);
    format!("{} {from}: {rest}", time[5..19].replace('T', " "))
}

fn last(text: &str, most: usize, wanted: impl Fn(&str) -> bool) -> String {
    let mut out: Vec<(String, usize)> = Vec::new();
    let bare = |l: &str| l.get(15..).unwrap_or(l).to_string();
    for l in text.lines().filter(|l| wanted(l)).map(brief) {
        match out.last_mut() {
            Some((was, n)) if bare(was) == bare(&l) => (*was, *n) = (l, *n + 1),
            _ => out.push((l, 1)),
        }
    }
    let from = out.len().saturating_sub(most);
    out[from..].iter().map(|(l, n)| if *n > 1 { format!("{l} (×{n})") } else { l.clone() }).collect::<Vec<_>>().join("\n")
}

fn is_ours(l: &str) -> bool {
    let l = l.to_lowercase();
    l.contains("adareva")
}

const PROGRAMS: [&str; 5] = ["adareva-sensors", "plasmashell", "qml6", "qml", "kwin_wayland"];

fn settings() -> String {
    let c = config::load();
    let on = |b: bool| if b { "1" } else { "0" };
    format!("port {} · wifi {} · usb {} · updates {} · language {} · names {} · fans {:?}", c.port, on(c.wifi), on(c.usb), on(c.updates), dil::code(), c.own.names.len(), c.fans)
}

fn records(found: &[(String, String)]) -> Vec<(String, String)> {
    let service = said("journalctl", &["--user", "-u", "adareva-sensors.service", "-u", "adareva-guncelle.service", "--no-pager", "-q", "-o", "short-iso", "-n", "600", "--since=-7days"]);
    let plasma = said("journalctl", &["--user", "--no-pager", "-q", "-o", "short-iso", "--since=-3days", "_COMM=plasmashell", "+", "_COMM=qml6", "+", "_COMM=qml"]);
    let dumps = said("coredumpctl", &["list", "--no-pager", "--json=short", "--since=-14days"]);
    let crashed = bakim::isler::crashed(&dumps).into_iter().filter(|c| PROGRAMS.contains(&c.name.as_str())).map(|c| format!("{} ×{}, {}", c.name, c.times, bakim::zaman::date_and_clock(c.last)));
    let unit = |scope: &[&str], name: &str| {
        let v = said("systemctl", &[scope, &["show", name, "--value", "-p", "ActiveState", "-p", "SubState", "-p", "NRestarts"]].concat());
        format!("{name}: {}", v.lines().collect::<Vec<_>>().join(", "))
    };
    let update = std::fs::read_to_string(media::data_dir().join("guncelleme-gunluk.txt")).unwrap_or_default();
    let tail = |t: &str, n: usize| t.lines().rev().take(n).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    vec![
        (t!("Ada ve pencereler").into(), last(&plasma, 200, is_ours)),
        (t!("Adareva'nın servisi").into(), last(&service, 300, |_| true)),
        (t!("Çöken programlar").into(), crashed.collect::<Vec<_>>().join("\n")),
        (t!("Hizmetler").into(), [unit(&["--user"], "adareva-sensors.service"), unit(&[], "adareva-power.service"), settings()].join("\n")),
        (t!("Son güncelleme").into(), tail(&update, 60)),
        (t!("Kullandığı").into(), crate::pay::records()),
        (t!("Sensörler").into(), found.iter().map(|(what, how)| format!("{what}: {how}")).collect::<Vec<_>>().join("\n")),
    ]
}

fn cleaned(found: &[(String, String)]) -> Vec<(String, String)> {
    let who = who();
    records(found).into_iter().map(|(head, text)| (head, kayit::clean(&text, &who))).filter(|(_, t)| !t.trim().is_empty()).collect()
}

pub fn text(details: &str, found: &[(String, String)]) -> String {
    let mut out = format!("{}\n{}\n", t!("Adareva {} · kayıtlar", env!("ADAREVA_VERSION")), t!("Adınız, bilgisayarın adı, ağ adresleri ve dosyalarınızın adları çıkarıldı."));
    if !details.is_empty() {
        out += &format!("\n{}\n", kayit::clean(details, &who()));
    }
    for (head, lines) in cleaned(found) {
        out += &format!("\n==== {head} ====\n{lines}\n");
    }
    out
}

pub fn address(system: &str, details: &str, found: &[(String, String)]) -> Option<String> {
    let page = guncelle::page();
    if page.is_empty() {
        return None;
    }
    let details = kayit::clean(details, &who());
    Some(kayit::form(&page, &[("system", system), ("version", env!("ADAREVA_VERSION"))], &format!("\n\n\n---\n{details}"), &cleaned(found)))
}

pub fn write(text: &str) -> Result<String, String> {
    let path = media::data_dir().join("kayitlar.txt");
    std::fs::create_dir_all(media::data_dir()).and_then(|_| std::fs::write(&path, text)).map_err(|e| t!("Dosya yazılamadı: {}", e))?;
    Ok(path.to_string_lossy().into_owned())
}

pub fn field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").chars().take(2000).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_users_own_line() {
        let passwd = "root:x:0:0::/root:/bin/bash\nada:x:1000:1000:Ada Lovelace,,,:/home/ada:/usr/bin/fish\n";
        assert_eq!(names_in(passwd, 1000), ["Ada Lovelace", "ada", "Ada", "Lovelace"]);
        assert!(names_in(passwd, 1001).is_empty());
        assert_eq!(names_in("ada:x:1000:1000::/home/ada:/bin/sh", 1000), ["ada"]);
    }

    #[test]
    fn a_journals_lines_are_made_short() {
        assert_eq!(brief("2026-12-24T19:02:11+0300 kule adareva-sensors[812]: port 8642: in use"), "12-24 19:02:11 adareva-sensors: port 8642: in use");
        assert_eq!(brief("2026-12-24T19:02:11+0300 kule adareva-sensors[812]: adareva-sensors: x"), "12-24 19:02:11 adareva-sensors: x");
        assert_eq!(brief("-- Boot 0123 --"), "-- Boot 0123 --");
        let log = "2026-12-24T19:02:11+0300 kule a[1]: x\n2026-12-24T19:02:12+0300 kule a[1]: x\n2026-12-24T19:02:13+0300 kule a[1]: y\n";
        assert_eq!(last(log, 9, |_| true), "12-24 19:02:12 a: x (×2)\n12-24 19:02:13 a: y");
        assert_eq!(last(log, 1, |_| true), "12-24 19:02:13 a: y");
        assert_eq!(last(log, 9, |l| l.ends_with('y')), "12-24 19:02:13 a: y");
    }
}
