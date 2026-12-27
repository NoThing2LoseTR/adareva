use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::isci::write_whole;
use super::name_of;
use super::zaman::{self, date_and_clock, local};
use crate::dil;
use crate::tn;

use crate::t;

const PLACE: &str = "raporlar";
const KEPT: &str = "gecmis.json";
const SUMMARY: &str = "ozet.txt";
const TRACE: &str = "adareva.json";
pub const LOG: &str = "gunluk.txt";

const PARTS: [(&str, &str); 9] = [
    ("guncelleme.txt", tn!("GÜNCELLENEN PAKETLER")),
    ("saglik.txt", tn!("SAĞLIK RAPORU")),
    ("cokme.txt", tn!("ÇÖKME ANALİZİ")),
    ("imza.txt", tn!("ÖNYÜKLEYİCİNİN İMZASI")),
    ("ayar-dosyalari.txt", tn!("AYAR DOSYALARI")),
    ("paket-dosyalari.txt", tn!("EKSİK DOSYASI OLAN PAKETLER")),
    ("disk-denetimi.txt", tn!("DİSK DENETİMİ")),
    ("virus.txt", tn!("VİRÜS TARAMASI")),
    ("aur.txt", tn!("AUR PAKETLERİ")),
];
const LOG_HEADING: &str = tn!("İŞLEM GÜNLÜĞÜ");

fn heading(name: &str) -> String {
    format!("\n\n==================== {name} ====================\n\n")
}

pub fn place(base: &Path) -> PathBuf {
    base.join(PLACE)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub whole: bool,
    pub jobs: Vec<String>,
    pub counts: Option<(u32, u32, u32)>,
    pub file: String,
}

impl Kept {
    pub fn trace(&self) -> Value {
        json!({"tamam": self.whole, "isler": self.jobs})
    }

    fn read(v: &Value) -> Kept {
        let n = |i: usize| v["sayi"][i].as_u64().map(|n| n as u32);
        Kept {
            whole: v["tamam"].as_bool().unwrap_or(false),
            jobs: v["isler"].as_array().into_iter().flatten().filter_map(|j| j.as_str().map(str::to_string)).collect(),
            counts: n(0).zip(n(1)).zip(n(2)).map(|((d, w), a)| (d, w, a)),
            file: v["rapor"].as_str().unwrap_or("").into(),
        }
    }

    fn json(&self) -> Value {
        let mut v = self.trace();
        v["rapor"] = self.file.as_str().into();
        if let Some((d, w, a)) = self.counts {
            v["sayi"] = json!([d, w, a]);
        }
        v
    }
}

pub fn kept(base: &Path) -> BTreeMap<String, Kept> {
    let v: Value = std::fs::read_to_string(base.join(KEPT)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    v.as_object().into_iter().flatten().map(|(name, k)| (name.clone(), Kept::read(k))).collect()
}

pub fn in_folder(dir: &Path) -> Option<Kept> {
    let v = std::fs::read_to_string(dir.join(TRACE)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())?;
    Some(Kept { counts: std::fs::read_to_string(dir.join(SUMMARY)).ok().as_deref().and_then(counts), ..Kept::read(&v) })
}

pub fn counts(summary: &str) -> Option<(u32, u32, u32)> {
    let one = |head: &str| summary.lines().find_map(|l| l.trim().strip_prefix(head)?.trim().strip_prefix('(')?.strip_suffix(')')?.parse().ok());
    let of = |head: &'static str| dil::both(head).into_iter().find_map(one);
    Some((of(tn!("YAPILANLAR"))?, of(tn!("UYARILAR")).unwrap_or(0), of(tn!("ÖNERİLER")).unwrap_or(0)))
}

fn file_name(at: i64, slug: &str, nth: u32) -> String {
    let l = local(at);
    let more = if nth > 1 { format!(" ({nth})") } else { String::new() };
    format!("{:04}-{:02}-{:02} {:02}.{:02} {}{more}.txt", l.year, l.month, l.day, l.hour, l.minute, name_of(slug))
}

fn parts(dir: &Path) -> String {
    let text = |name: &str| std::fs::read(dir.join(name)).map(|b| String::from_utf8_lossy(&b).trim_end().to_string()).unwrap_or_default();
    let mut rest: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    rest.retain(|n| n.ends_with(".txt") && n != LOG && n != SUMMARY && !PARTS.iter().any(|(p, _)| p == n));
    rest.sort();
    let mut out = String::new();
    let more = rest.iter().map(|n| (n.as_str(), n.trim_end_matches(".txt")));
    for (name, head) in PARTS.into_iter().map(|(n, head)| (n, dil::word(head))).chain(more).chain([(LOG, dil::word(LOG_HEADING))]) {
        let t = text(name);
        if !t.is_empty() {
            out += &heading(head);
            out += &t;
        }
    }
    out + "\n"
}

pub fn put_together(base: &Path, dir: &Path, head: &str, mut what: Kept) -> io::Result<PathBuf> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let (at, slug) = zaman::stamped(name).ok_or(io::ErrorKind::InvalidInput)?;
    let place = place(base);
    std::fs::create_dir_all(&place)?;
    let path = (1..100).map(|n| place.join(file_name(at, slug, n))).find(|p| !p.exists()).ok_or(io::ErrorKind::AlreadyExists)?;
    write_whole(&path, &format!("{}{}", head.trim_end(), parts(dir)))?;
    what.file = path.file_name().and_then(|n| n.to_str()).unwrap_or("").into();
    let mut all = kept(base);
    all.insert(name.into(), what);
    let all: serde_json::Map<String, Value> = all.iter().map(|(n, k)| (n.clone(), k.json())).collect();
    write_whole(&base.join(KEPT), &Value::Object(all).to_string())?;
    let _ = std::fs::remove_dir_all(dir);
    Ok(path)
}

pub fn change_head(path: &Path, was: &str, is: &str) -> io::Result<()> {
    let text = std::fs::read_to_string(path)?;
    let rest = text.strip_prefix(was.trim_end()).ok_or(io::ErrorKind::InvalidData)?;
    write_whole(path, &format!("{}{rest}", is.trim_end()))
}

pub fn without_log(text: &str) -> &str {
    dil::both(LOG_HEADING).into_iter().find_map(|h| text.split_once(&heading(h))).map_or(text, |(before, _)| before).trim_end()
}

pub fn take_in(base: &Path) {
    for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
        let dir = e.path();
        let name = e.file_name();
        let Some((at, slug)) = name.to_str().and_then(zaman::stamped).filter(|_| e.file_type().is_ok_and(|t| t.is_dir())) else { continue };
        let what = in_folder(&dir).unwrap_or_default();
        let head = match std::fs::read_to_string(dir.join(SUMMARY)) {
            Ok(t) => t.lines().filter(|l| !l.starts_with("Ayrıntılı raporlar ve işlem günlüğü:")).collect::<Vec<_>>().join("\n"),
            Err(_) => t!("Adareva Bakım - {}\nİşlem: {}\nBu bakım yarıda kaldı: bilgisayar kapanmış ya da bakım dışarıdan sonlandırılmış.\n", date_and_clock(at), name_of(slug)),
        };
        let _ = put_together(base, &dir, &head, what);
    }
}

#[cfg(test)]
mod tests {
    use super::super::zaman::tests::at;
    use super::*;

    fn base(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("adareva-rapor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn folder(base: &Path, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (f, text) in files {
            std::fs::write(dir.join(f), text).unwrap();
        }
        dir
    }

    #[test]
    fn all_of_it_is_one_text() {
        let base = base("tek");
        let files = [("gunluk.txt", "[02.23] $ pacman -Syu\n"), ("cokme.txt", "plasmashell: 3 kez\n\n"), ("saglik.txt", "Disk: sağlam\n"), ("baska.txt", "x"), ("adareva.json", "{}")];
        let dir = folder(&base, "2026-12-24_02-23-41_tam-bakim", &files);
        let what = Kept { whole: true, jobs: vec!["saglik".into()], counts: Some((2, 1, 0)), file: String::new() };
        let path = put_together(&base, &dir, "Adareva Bakım\nUYARILAR (1)\n  ! x\n", what.clone()).unwrap();
        assert_eq!(path, base.join("raporlar/2026-12-24 02.23 Tam bakım.txt"));
        let text = std::fs::read_to_string(&path).unwrap();
        let order: Vec<usize> = ["Adareva Bakım", "SAĞLIK RAPORU", "Disk: sağlam", "ÇÖKME ANALİZİ", "plasmashell", "baska", "İŞLEM GÜNLÜĞÜ", "pacman -Syu"].iter().map(|s| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"))).collect();
        assert!(order.is_sorted(), "{text}");
        assert!(!dir.exists(), "its parts are in the text now");
        assert_eq!(kept(&base), [("2026-12-24_02-23-41_tam-bakim".to_string(), Kept { file: "2026-12-24 02.23 Tam bakım.txt".into(), ..what })].into());
        assert!(without_log(&text).ends_with('x') && !without_log(&text).contains("pacman"));
        change_head(&path, "Adareva Bakım\nUYARILAR (1)\n  ! x\n", "Adareva Bakım\nVazgeçildi.\n").unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.starts_with("Adareva Bakım\nVazgeçildi.\n\n====") && after.ends_with("pacman -Syu\n"), "{after}");
        assert!(change_head(&path, "başka", "x").is_err());
        let dir = folder(&base, "2026-12-24_02-23-55_tam-bakim", &[("gunluk.txt", "y")]);
        assert!(put_together(&base, &dir, "Z", Kept::default()).unwrap().ends_with("2026-12-24 02.23 Tam bakım (2).txt"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn folders_of_an_earlier_adareva_become_texts() {
        let base = base("eski");
        let old = [("ozet.txt", "Adareva Bakım - 1\nYAPILANLAR (2)\nUYARILAR (1)\n\nAyrıntılı raporlar ve işlem günlüğü: /var/log/adareva-bakim/x\n"), ("adareva.json", r#"{"tamam":true,"isler":["saglik","paket"]}"#), ("gunluk.txt", "eski günlük")];
        folder(&base, "2026-12-23_22-10-05_tam-bakim", &old);
        folder(&base, "2026-12-20_10-00-00_hizli-temizlik", &[("gunluk.txt", "yarıda"), ("adareva.json", r#"{"tamam":false,"isler":["paket"]}"#)]);
        folder(&base, "raporlar", &[]);
        folder(&base, "baska-klasor", &[("onemli", "x")]);
        std::fs::write(base.join("durum.json"), "{}").unwrap();
        take_in(&base);
        let all = kept(&base);
        assert_eq!(all["2026-12-23_22-10-05_tam-bakim"], Kept { whole: true, jobs: vec!["saglik".into(), "paket".into()], counts: Some((2, 1, 0)), file: "2026-12-23 22.10 Tam bakım.txt".into() });
        assert_eq!(all["2026-12-20_10-00-00_hizli-temizlik"], Kept { whole: false, jobs: vec!["paket".into()], counts: None, file: "2026-12-20 10.00 Hızlı temizlik.txt".into() });
        let text = |f: &str| std::fs::read_to_string(base.join("raporlar").join(f)).unwrap();
        assert!(!text("2026-12-23 22.10 Tam bakım.txt").contains("Ayrıntılı raporlar") && text("2026-12-23 22.10 Tam bakım.txt").contains("eski günlük"));
        assert!(text("2026-12-20 10.00 Hızlı temizlik.txt").contains("yarıda kaldı"));
        let mut left: Vec<String> = std::fs::read_dir(&base).unwrap().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
        left.sort();
        assert_eq!(left, ["baska-klasor", "durum.json", "gecmis.json", "raporlar"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_text_is_called_by_its_day_and_kind() {
        assert_eq!(file_name(at(2026, 1, 5, 9, 7), "duzeltme", 1), "2026-01-05 09.07 Düzeltmeler.txt");
        assert_eq!(file_name(at(2026, 1, 5, 9, 7), "bilinmeyen", 3), "2026-01-05 09.07 Seçilen işler (3).txt");
    }
}
