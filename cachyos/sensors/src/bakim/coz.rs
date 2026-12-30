use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::isci::{State, Work, write_whole};
use super::isler::{boot_quiet, secure_boot_on, signed_words, snapper_configs, unsigned_in};
use super::silinen::About;
use super::zaman::{self, DAY};
use super::{listed, some_of};
use crate::dil;
use crate::tn;
use crate::t;
use crate::jobs::which;

pub struct Fix {
    pub id: &'static str,
    pub about: &'static str,
    pub jobs: &'static [&'static str],
}

const fn fix(id: &'static str, about: &'static str, jobs: &'static [&'static str]) -> Fix {
    Fix { id, about, jobs }
}

pub const ONLY_HERE: [&str; 8] = ["imzala", "anlik-onar", "birlestir", "program-onar", "kapanma-bak", "kullanici-hizmet", "smart-kur", "karantina-al"];

pub static FIXES: [Fix; 19] = [
    fix("imza", tn!("Önyükleyici ve çekirdekler kendi anahtarınla (sbctl) yeniden imzalanır, sonra denetlenir"), &["imzala"]),
    fix("anlik", tn!("Silinmeyi engelleyen geri dönüş noktası bulunur, eskiler yeniden silinir"), &["anlik-onar"]),
    fix("ayar-dosya", tn!("Yenilikler senin ayarlarınla birleşir; ikisi de değişmişse seninki kalır, eski hâlleri saklanır"), &["birlestir"]),
    fix("cokme", tn!("Programların paketi denetlenir, bozuksa yeniden kurulur; önbellekleri temizlenir"), &["program-onar"]),
    fix("kapanma", tn!("Dosya sistemi hata var mı diye denetlenir; bu kapanmalar bir daha sayılmaz"), &["kapanma-bak"]),
    fix("hizmet", tn!("Çöken hizmetler yeniden başlatılır"), &["hizmet"]),
    fix("kullanici-hizmet", tn!("Çöken hizmetler yeniden başlatılır"), &["kullanici-hizmet"]),
    fix("yer", tn!("Eski paketler, günlükler, önbellekler ve eski geri dönüş noktaları silinir"), &["paket", "aur", "gunluk", "tarayici", "uygulama", "kucuk", "flatpak-artik", "anlik"]),
    fix("disk", tn!("Disk baştan sona okunur, düzeltilebilen hatalar düzeltilir"), &["btrfs"]),
    fix("smart", tn!("Disklerin sağlığını okuyan program (smartmontools) kurulur"), &["smart-kur"]),
    fix("ag", tn!("Ağ bağlantısı yeniden başlatılır; birkaç saniye kopar"), &["ag"]),
    fix("depo", tn!("Depolar, sunucular ve boşalan ayarlar eski hâline getirilir; şimdikiler saklanır"), &["depo"]),
    fix("kilit", tn!("Takılı kilit kaldırılır, güncelleme yeniden denenir"), &["kilit", "guncelle"]),
    fix("anahtar", tn!("Paket imza anahtarları yenilenir, güncelleme yeniden denenir"), &["anahtar", "guncelle"]),
    fix("yansi", tn!("En hızlı indirme sunucuları seçilir, güncelleme yeniden denenir"), &["yansi", "guncelle"]),
    fix("yer-guncelle", tn!("Önce yer açılır, sonra güncelleme yeniden denenir"), &["paket", "aur", "gunluk", "tarayici", "uygulama", "anlik", "guncelle"]),
    fix("karantina", tn!("Şüpheli dosyalar karantinaya alınır: açılamaz ve çalışamaz, ama silinmez; yanlış alarmsa geri konur"), &["karantina-al"]),
    fix("virus-kur", tn!("Önce sistem güncellenir, sonra ClamAV kurulup tarama yeniden başlar"), &["guncelle", "virus"]),
    fix("eksik-dosya", tn!("Önce sistem güncellenir, sonra eksik dosyalı paketler yeniden kurulur"), &["guncelle", "dosya"]),
];

pub const SLUG: &str = "duzeltme";

pub fn fix_of(id: &str) -> Option<&'static Fix> {
    FIXES.iter().find(|f| f.id == id)
}

pub fn jobs_of(ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for j in ids.iter().filter_map(|id| fix_of(id)).flat_map(|f| f.jobs) {
        if !out.iter().any(|o| o == j) {
            out.push(j.to_string());
        }
    }
    out
}

pub fn still_open(before: &State, jobs: &[&str]) -> Vec<(String, String)> {
    let fix_for = |text: &String| before.fixes.iter().find(|(_, t)| t == text).map_or(String::new(), |(id, _)| id.clone());
    let found = before.warnings.iter().chain(&before.advice).map(|t| (fix_for(t), t.clone()));
    found.chain(before.left.iter().cloned()).filter(|(id, _)| !fix_of(id).is_some_and(|f| f.jobs.iter().all(|j| jobs.contains(j)))).collect()
}

pub fn with_fixes<'a>(list: impl IntoIterator<Item = &'a String>, fixes: &[(String, String)], about: &BTreeMap<String, About>) -> Value {
    let now = zaman::now();
    list.into_iter()
        .map(|text| {
            let fix = fixes.iter().find(|(_, of)| of == text).and_then(|(id, _)| fix_of(id));
            let last = about.get(text).map(|a| a.at).filter(|at| *at > 0).map_or(String::new(), |at| format!("{} {}", zaman::day_name(at, now), zaman::clock(at)));
            json!({"metin": text, "cozum": fix.map_or("", |f| f.id), "nasil": fix.map_or("", |f| dil::word(f.about)), "son": last, "silinir": fix.is_none_or(|f| f.id != "imza")})
        })
        .collect()
}

fn seen_file(base: &Path) -> PathBuf {
    base.join("gorulen.json")
}

pub fn since(w: &Work, what: &str) -> i64 {
    (zaman::now() - 30 * DAY).max(seen(w)[what].as_i64().unwrap_or(0)).max(w.gone.since(what))
}

pub fn left_out(w: &Work) -> bool {
    let month = zaman::now() - 30 * DAY;
    seen(w).as_object().is_some_and(|o| o.values().any(|t| t.as_i64().is_some_and(|t| t > month))) || w.gone.record_after(month)
}

fn seen(w: &Work) -> Value {
    std::fs::read_to_string(seen_file(&w.base)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn dealt_with(w: &Work, what: &str) {
    let path = seen_file(&w.base);
    let mut v: Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    v[what] = zaman::now().into();
    let _ = write_whole(&path, &v.to_string());
}

pub fn gone_in(verify: &str) -> Vec<String> {
    verify.lines().filter(|l| l.contains("does not exist")).filter_map(|l| l.split_whitespace().find(|p| p.starts_with('/'))).map(str::to_string).collect()
}

fn verify(w: &mut Work) -> String {
    let out = w.run("sbctl", &["verify"]);
    let text = format!("{}\n{}", out.out, out.err);
    w.report("imza.txt", &signed_words(&text));
    text
}

pub fn sign(w: &mut Work) -> bool {
    if !secure_boot_on() || which("sbctl").is_none() {
        w.did(t!("Secure Boot kapalı ya da sbctl kurulu değil; önyükleyicinin imzaya ihtiyacı yok."));
        return true;
    }
    let _still = boot_quiet(w);
    let before = verify(w);
    for p in gone_in(&before) {
        w.run("sbctl", &["remove-file", &p]);
    }
    let bad = unsigned_in(&before);
    let mut why = String::new();
    for p in &bad {
        let out = w.run("sbctl", &["sign", "-s", p]);
        if !out.ok {
            why = out.why();
        }
    }
    let all = w.run("sbctl", &["sign-all"]);
    if !all.ok && why.is_empty() {
        why = all.why();
    }
    let still = unsigned_in(&verify(w));
    if !still.is_empty() {
        w.warn_fix(t!("Önyükleyici imzalanamadı: {}{}. Bu düzelmeden bilgisayarı yeniden başlatma.", listed(&still), if why.is_empty() { String::new() } else { format!(" ({why})") }), "imza");
        w.stay = Some(t!("önyükleyicinin imzası doğrulanamadı.").into());
        return false;
    }
    w.did(if bad.is_empty() { t!("Önyükleyici zaten imzalıydı; yeniden başlatmak güvenli.").to_string() } else { t!("Önyükleyici imzalandı ve denetlendi: {}. Yeniden başlatmak güvenli.", listed(&bad)) });
    true
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Point {
    pub n: u32,
    pub by: String,
    pub important: bool,
    pub used: bool,
    pub at: i64,
}

pub fn points(csv: &str) -> Vec<Point> {
    csv.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(6, ',').map(str::trim).collect();
            let at = |i: usize| f.get(i).copied().unwrap_or("");
            let yes = |i: usize| at(i) == "yes";
            Some(Point { n: at(0).parse().ok()?, by: at(1).into(), important: at(5).contains("important=yes"), used: yes(2) || yes(3), at: zaman::from_iso(at(4)).unwrap_or(0) })
        })
        .filter(|p| p.n > 0)
        .collect()
}

pub fn setting<'a>(csv: &'a str, name: &str) -> Option<&'a str> {
    csv.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(',')).map(|v| v.trim().trim_matches('"'))
}

pub fn over_limit(all: &[Point], config: &str, now: i64) -> Vec<u32> {
    let most = |name: &str, usual: usize| setting(config, name).and_then(|v| v.rsplit('-').next()?.trim().parse().ok()).unwrap_or(usual);
    let (plain, important) = (most("NUMBER_LIMIT", 50), most("NUMBER_LIMIT_IMPORTANT", 10));
    let young = setting(config, "NUMBER_MIN_AGE").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1800);
    let (mut plain_n, mut important_n) = (0, 0);
    let mut out: Vec<u32> = Vec::new();
    for p in all.iter().rev().filter(|p| p.by == "number") {
        let (n, most) = if p.important { (&mut important_n, important) } else { (&mut plain_n, plain) };
        *n += 1;
        if *n > most && !p.used && p.at > 0 && now - p.at >= young {
            out.push(p.n);
        }
    }
    out.reverse();
    out
}

pub fn inner(list: &str, n: u32) -> Vec<String> {
    let before = format!(".snapshots/{n}/snapshot/");
    list.lines().filter_map(|l| Some(l.split_once(" path ")?.1.split_once(&before)?.1.trim().to_string())).filter(|p| !p.is_empty()).collect()
}

fn inside(w: &mut Work, picture: &Path, n: u32) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    let mut open = vec![picture.to_path_buf()];
    while let Some(at) = open.pop() {
        for p in inner(&w.run("btrfs", &["subvolume", "list", "-o", &at.to_string_lossy()]).out, n) {
            let p = picture.join(p);
            if !all.contains(&p) && all.len() < 200 {
                all.push(p.clone());
                open.push(p);
            }
        }
    }
    all.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    all
}

pub fn mend_snapshots(w: &mut Work) -> bool {
    let configs = snapper_configs(Path::new("/etc/snapper/configs"));
    if which("snapper").is_none() || configs.is_empty() {
        w.did(t!("Geri dönüş noktası kullanılmıyor; silinecek bir şey yok."));
        return true;
    }
    w.run("systemctl", &["stop", "snapperd.service"]);
    let (mut gone, mut stuck, mut left) = (0, Vec::new(), Vec::new());
    for c in &configs {
        let config = w.run("snapper", &["--no-dbus", "-c", c, "--csvout", "get-config"]).out;
        let Some(sub) = setting(&config, "SUBVOLUME").filter(|s| s.starts_with('/')) else {
            left.push(t!("{} ayarı okunamadı", c));
            continue;
        };
        let dir = Path::new(sub).join(".snapshots");
        let list = |w: &mut Work| points(&w.run("snapper", &["--no-dbus", "-c", c, "--csvout", "--iso", "list", "--columns", "number,cleanup,default,active,date,userdata"]).out);
        let before = list(w).len();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) && !p.join("snapshot").exists() {
                let _ = std::fs::remove_file(p.join("info.xml"));
                let _ = std::fs::remove_dir(&p);
            }
        }
        let clean = |w: &mut Work, how: &str| w.run("snapper", &["--no-dbus", "-c", c, "cleanup", how]);
        let mut tried: Vec<u32> = Vec::new();
        loop {
            let out = clean(w, "number");
            if out.ok {
                break;
            }
            let all = list(w);
            let Some(n) = over_limit(&all, &config, zaman::now()).into_iter().find(|n| !tried.contains(n)) else {
                if tried.is_empty() {
                    left.push(format!("{c}: {}", out.why()));
                }
                break;
            };
            tried.push(n);
            let picture = dir.join(n.to_string()).join("snapshot");
            let nested = inside(w, &picture, n);
            if !nested.is_empty() {
                w.run("btrfs", &["property", "set", "-f", &picture.to_string_lossy(), "ro", "false"]);
                for s in nested {
                    w.run("btrfs", &["subvolume", "delete", &s.to_string_lossy()]);
                }
            }
            let deleted = w.run("snapper", &["--no-dbus", "-c", c, "delete", &n.to_string()]);
            if !deleted.ok {
                w.run("snapper", &["--no-dbus", "-c", c, "modify", "-c", "", &n.to_string()]);
                stuck.push(format!("{n} ({})", deleted.why()));
            }
        }
        for how in ["timeline", "empty-pre-post"] {
            let out = clean(w, how);
            if !out.ok {
                left.push(format!("{c}: {}", out.why()));
            }
        }
        gone += before.saturating_sub(list(w).len());
    }
    if gone > 0 {
        w.did(t!("Birikmiş {} eski geri dönüş noktası silindi.", gone));
    } else if stuck.is_empty() && left.is_empty() {
        w.did(t!("Geri dönüş noktaları yerinde; silinecek eskisi kalmamış."));
    }
    if !stuck.is_empty() {
        w.advise(t!("Silinemeyen geri dönüş noktası temizliğin dışında bırakıldı, öbürlerini artık engellemez: {}.", some_of(&stuck, 3, t!("nokta"))));
    }
    if !left.is_empty() {
        w.warn(t!("Geri dönüş noktaları temizlenemedi: {}", left.join("; ")));
    }
    left.is_empty()
}

pub fn damaged(qkk: &str) -> Vec<String> {
    qkk.lines()
        .filter_map(|l| {
            let l = l.trim_start_matches("warning: ");
            let (at, why) = l.rsplit_once(" (")?;
            let path = at.split_whitespace().find(|p| p.starts_with('/'))?;
            (!path.starts_with("/etc/") && ["Size mismatch", "SHA256 checksum mismatch", "MD5 checksum mismatch", "No such file", "Type mismatch"].iter().any(|k| why.contains(k))).then(|| path.to_string())
        })
        .collect()
}

pub fn mend_programs(w: &mut Work) -> bool {
    let from = format!("--since=@{}", since(w, "cokme"));
    let dumps = w.run("coredumpctl", &["list", "--no-pager", "--json=short", &from]);
    let all = super::isler::crashed(&dumps.out);
    if all.is_empty() {
        w.did(t!("Çöken program kaydı yok."));
        dealt_with(w, "cokme");
        return true;
    }
    let (mut fine, mut again, mut bad) = (Vec::new(), Vec::new(), Vec::new());
    let mut packages: Vec<String> = Vec::new();
    for c in all.iter().take(12) {
        w.say(&t!("{} denetleniyor", c.name));
        let info = w.run("coredumpctl", &["info", "--no-pager", "-1", &c.path]);
        w.report("cokme.txt", &info.out.lines().take(90).collect::<Vec<_>>().join("\n"));
        let owner = w.run("pacman", &["-Qoq", &c.path]).out.trim().to_string();
        if owner.is_empty() || packages.contains(&owner) {
            if owner.is_empty() {
                fine.push(c.name.clone());
            }
            continue;
        }
        packages.push(owner.clone());
        if damaged(&w.run("pacman", &["-Qkk", &owner]).out).is_empty() {
            fine.push(c.name.clone());
        } else if super::isler::packages_free(w) && w.run("pacman", &["-Si", &owner]).ok && w.run("pacman", &["-S", "--noconfirm", &owner]).ok {
            again.push(owner);
        } else {
            bad.push(owner);
        }
    }
    w.as_user(&["program", &all.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(",")]);
    if !again.is_empty() {
        w.did(t!("Dosyaları bozulmuş paket yeniden kuruldu: {}.", listed(&again)));
    }
    if !fine.is_empty() {
        w.did(t!("Çöken programların paketleri sağlam: {}. Bundan sonra yalnız yeni çökmeler sayılır.", some_of(&fine, 5, t!("program"))));
    }
    if all.iter().any(|c| c.name == "kscreen-doctor") {
        w.did(t!("kscreen-doctor'ı Adareva'nın eski sürümü çökertiyordu: ekranları oturumun bilgisi olmadan soruyordu. Bu sürümde düzeldi."));
    }
    if !bad.is_empty() {
        w.warn(t!("Bu paketlerin dosyaları bozuk ama yeniden kurulamadı: {}.", listed(&bad)));
    }
    dealt_with(w, "cokme");
    bad.is_empty()
}

pub fn look_after_cuts(w: &mut Work) -> bool {
    let mut errors = Vec::new();
    for place in super::isler::btrfs_places(w) {
        errors.extend(super::isler::btrfs_errors(&w.run("btrfs", &["device", "stats", &place]).out));
    }
    if errors.is_empty() {
        w.did(t!("Ani kapanmalar dosya sisteminde iz bırakmamış. Bundan sonra yalnız yenileri sayılır."));
    } else {
        w.warn_fix(t!("Dosya sistemi hata saymış: {}.", listed(&errors)), "disk");
    }
    dealt_with(w, "kapanma");
    true
}

pub fn user_services(w: &mut Work) -> bool {
    w.as_user(&["hizmet-onar"]);
    true
}

pub fn get_smartctl(w: &mut Work) -> bool {
    if which("smartctl").is_some() {
        w.did(t!("Disklerin sağlığını okuyan program zaten kurulu."));
        return true;
    }
    if !super::isler::packages_free(w) {
        return false;
    }
    let out = w.run("pacman", &["-S", "--needed", "--noconfirm", "smartmontools"]);
    if out.ok {
        w.did(t!("smartmontools kuruldu; disklerin sağlığı bundan sonraki raporda."));
    } else {
        w.warn(t!("smartmontools kurulamadı: {}", out.why()));
    }
    out.ok
}

pub fn restart_waits_still(before: &State) -> bool {
    let up: f64 = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next()?.parse().ok()).unwrap_or(0.0);
    before.reboot && before.ended > zaman::now() - up as i64
}

#[cfg(test)]
mod tests {
    use super::super::{UNDO, isler, job_of};
    use super::*;

    #[test]
    fn what_a_fix_doesnt_touch_stays_on_the_list() {
        let pair = |id: &str, text: &str| (id.to_string(), text.to_string());
        let before = State {
            warnings: vec!["çöktü".into(), "imzasız".into(), "bellek".into()],
            advice: vec!["ayar".into()],
            fixes: vec![pair("cokme", "çöktü"), pair("imza", "imzasız"), pair("ayar-dosya", "ayar")],
            left: vec![pair("ag", "ağ"), pair("", "eski")],
            ..State::default()
        };
        assert_eq!(still_open(&before, &["imzala"]), [pair("cokme", "çöktü"), pair("", "bellek"), pair("ayar-dosya", "ayar"), pair("ag", "ağ"), pair("", "eski")]);
        let locked = State { warnings: vec!["kilit".into()], fixes: vec![pair("kilit", "kilit")], ..State::default() };
        assert_eq!(still_open(&locked, &["guncelle"]).len(), 1);
        assert!(still_open(&locked, &["guncelle", "kilit"]).is_empty());
        assert_eq!(still_open(&before, &["imzala", "birlestir", "program-onar", "ag"]), [pair("", "bellek"), pair("", "eski")]);
    }

    #[test]
    fn every_fix_has_jobs_that_can_be_done() {
        for (i, f) in FIXES.iter().enumerate() {
            assert!(!FIXES[..i].iter().any(|o| o.id == f.id), "{} twice", f.id);
            assert!(!f.jobs.is_empty() && !f.about.ends_with('.'));
            for j in f.jobs {
                assert!(job_of(j).is_some() || ONLY_HERE.contains(j), "{j}");
                assert!(isler::PLAN.iter().any(|s| s.jobs.contains(j)), "{j} is in a step");
            }
        }
        assert!(FIXES.iter().flat_map(|f| f.jobs).all(|j| !["cop", "sahipsiz", UNDO].contains(j)));
        let ids = ["kilit", "anahtar", "yok"].map(String::from);
        assert_eq!(jobs_of(&ids), ["kilit", "guncelle", "anahtar"]);
    }

    #[test]
    fn the_window_gets_the_fix_beside_its_warning() {
        let list = ["a", "b"].map(String::from);
        let at = zaman::from_iso("2026-12-08 23:18:05").unwrap();
        let v = with_fixes(&list, &[("imza".into(), "b".into()), ("yok".into(), "a".into())], &[("a".to_string(), About { at, ..About::default() })].into());
        assert_eq!((v[0]["cozum"].as_str(), v[1]["cozum"].as_str()), (Some(""), Some("imza")));
        assert!(v[1]["nasil"].as_str().unwrap().contains("sbctl"));
        assert!(v[0]["son"].as_str().unwrap().starts_with("8 Aralık") && v[0]["son"].as_str().unwrap().ends_with("23.18") && v[1]["son"] == "");
        assert_eq!((&v[0]["silinir"], &v[1]["silinir"]), (&json!(true), &json!(false)), "it can't be got rid of so");
    }

    #[test]
    fn what_sbctl_and_snapper_say_is_read() {
        let verify = "Verifying file database and EFI images in /boot...\n✓ /boot/EFI/limine/limine_x64.efi is signed\n‼ /boot/5ba6/linux-cachyos/vmlinuz-linux-cachyos does not exist\n✗ /boot/x is not signed\n";
        assert_eq!(gone_in(verify), ["/boot/5ba6/linux-cachyos/vmlinuz-linux-cachyos"]);
        let csv = "number,cleanup,default,active,date,userdata\n0,,no,no,,\n1,number,no,no,2026-12-01 10:00:00,important=yes\n2,number,no,no,2026-12-01 11:00:00,\n3,number,yes,no,2026-12-01 12:00:00,\n4,number,no,no,2026-12-02 10:00:00,\"a=1,b=2\"\n5,timeline,no,no,2026-12-02 11:00:00,\n6,number,no,no,2026-12-03 10:00:00,\n7,number,no,no,2026-12-03 11:00:00,\n8,,no,no,2026-12-03 11:00:00,\n";
        let all = points(csv);
        assert_eq!(all.len(), 8);
        assert!(all[0].important && all[2].used && all[3].by == "number" && !all[3].important);
        let config = |limit: &str| format!("KEY,VALUE\nNUMBER_LIMIT,{limit}\nNUMBER_LIMIT_IMPORTANT,2\nNUMBER_MIN_AGE,1800\nSUBVOLUME,/\n");
        let later = zaman::from_iso("2026-12-03 11:10:00").unwrap();
        assert_eq!(over_limit(&all, &config("2"), later), [2, 4]);
        assert_eq!(over_limit(&all, &config("2-3"), later), [2]);
        assert_eq!(over_limit(&all, &config("0"), later), [2, 4, 6]);
        assert_eq!((setting(&config("5"), "SUBVOLUME"), setting("SUBVOLUME,\"/\"\n", "SUBVOLUME")), (Some("/"), Some("/")));
        let list = "ID 266 gen 17 top level 261 path @/.snapshots/5/snapshot/ic\nID 267 gen 17 top level 266 path @/.snapshots/5/snapshot/var/lib/x\nID 9 gen 1 top level 5 path @home\n";
        assert_eq!(inner(list, 5), ["ic", "var/lib/x"]);
        assert!(inner(list, 6).is_empty());
        assert_eq!(damaged("warning: vesktop: /opt/vesktop/x (Size mismatch)\nwarning: vesktop: /etc/x.conf (Size mismatch)\nbackup file: a: /etc/b (Modification time mismatch)\nvesktop: 90 total files, 1 altered file\n"), ["/opt/vesktop/x"]);
    }

    #[test]
    fn what_was_dealt_with_counts_from_then_on() {
        let mut w = super::super::isci::tests::a_work("gorulen", &[]);
        let month = zaman::now() - 30 * DAY;
        assert!((since(&w, "cokme") - month).abs() < 3 && !left_out(&w));
        w.gone = super::super::silinen::Gone::read(&json!({"satirlar": [{"ne": "kapanma", "zaman": month + 500, "is": "cokme"}]}));
        assert!(since(&w, "kapanma") == month + 501 && left_out(&w));
        w.gone = super::super::silinen::Gone::read(&json!({"satirlar": [{"ne": "kapanma", "zaman": month - 500, "is": "cokme"}]}));
        assert!(!left_out(&w), "long ago");
        dealt_with(&w, "cokme");
        assert!(zaman::now() - since(&w, "cokme") < 3);
        assert!((since(&w, "kapanma") - month).abs() < 3 && left_out(&w), "the other isn't");
        let _ = std::fs::remove_dir_all(&w.base);
    }
}
