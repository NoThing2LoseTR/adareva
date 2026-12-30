use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::isci::{Heard, Out, Work, free_room, write_whole};
use super::silinen::Kind;
use super::zaman::{self, DAY};
use super::{UNDO, aur, birlestir, coz, depo, karantina, listed, size, some_of, virus};
use crate::dil;
use crate::tn;
use crate::t;
use crate::jobs::which;

pub struct Step {
    pub jobs: &'static [&'static str],
    pub name: &'static str,
    pub run: fn(&mut Work) -> bool,
}

const CHANGES: [&str; 3] = ["guncelle", "dosya", "sahipsiz"];

impl Step {
    pub fn wanted(&self, chosen: &[&str]) -> bool {
        let of = if self.jobs.is_empty() { &CHANGES[..] } else { self.jobs };
        of.iter().any(|j| chosen.contains(j))
    }
}

const fn step(name: &'static str, jobs: &'static [&'static str], run: fn(&mut Work) -> bool) -> Step {
    Step { jobs, name, run }
}

pub static PLAN: [Step; 45] = [
    step(tn!("Ayarları geri alma"), &[UNDO], undo),
    step(tn!("Geri dönüş noktası"), &[], snapshot),
    step(tn!("Sağlık raporu (bakım öncesi durum)"), &["saglik"], health),
    step(tn!("Çökme analizi"), &["cokme"], crashes),
    step(tn!("İnternet denetimi"), &["internet"], internet),
    step(tn!("AUR paketlerinin denetimi"), &["aur-denetim"], aur::look),
    step(tn!("Paket kilidi"), &["kilit"], package_lock),
    step(tn!("Paket imza anahtarları"), &["anahtar"], keyring),
    step(tn!("Paket depoları"), &["depo"], depo::run),
    step(tn!("İndirme sunucuları"), &["yansi"], mirrors),
    step(tn!("Sistem güncellemesi"), &["guncelle"], upgrade),
    step(tn!("Flatpak uygulamaları"), &["flatpak"], flatpak),
    step(tn!("Paket dosyalarının denetimi"), &["dosya"], package_files),
    step(tn!("Çöken programlar"), &["program-onar"], coz::mend_programs),
    step(tn!("Ayar dosyaları"), &["birlestir"], birlestir::run),
    step(tn!("Disk sağlığı programı"), &["smart-kur"], coz::get_smartctl),
    step(tn!("Sahipsiz paketler"), &["sahipsiz"], orphans),
    step(tn!("Eski paket dosyaları"), &["paket"], package_cache),
    step(tn!("AUR derleme kalıntıları"), &["aur"], |w| personal(w, "aur")),
    step(tn!("Sistem günlükleri ve çökme dökümleri"), &["gunluk"], logs),
    step(tn!("Tarayıcı önbellekleri"), &["tarayici"], |w| personal(w, "tarayici")),
    step(tn!("Discord, Steam ve uygulama önbellekleri"), &["uygulama"], |w| personal(w, "uygulama")),
    step(tn!("Dosya önizlemeleri"), &["kucuk"], |w| personal(w, "kucuk")),
    step(tn!("Kullanılmayan Flatpak parçaları"), &["flatpak-artik"], flatpak_unused),
    step(tn!("Eski geri dönüş noktaları"), &["anlik"], old_snapshots),
    step(tn!("Takılmış geri dönüş noktaları"), &["anlik-onar"], coz::mend_snapshots),
    step(tn!("Çöp kutusu"), &["cop"], |w| personal(w, "cop")),
    step(tn!("Hizmetler ve saat"), &["hizmet"], services_and_clock),
    step(tn!("Kullanıcı hizmetleri"), &["kullanici-hizmet"], coz::user_services),
    step(tn!("Ani kapanmalar"), &["kapanma-bak"], coz::look_after_cuts),
    step(tn!("Önyükleyicinin imzası"), &["imzala"], coz::sign),
    step(tn!("Performans güç profili"), &["guc"], power_profile),
    step(tn!("Fare ivmesi"), &["fare"], mouse),
    step(tn!("Haftalık SSD bakımı"), &["haftalik-trim"], |w| timer(w, "fstrim.timer", "haftalik-trim", tn!("Haftalık SSD bakımı (TRIM) açıldı."))),
    step(tn!("Haftalık paket temizliği"), &["haftalik-paket"], |w| timer(w, "paccache.timer", "haftalik-paket", tn!("Haftalık paket temizliği açıldı."))),
    step(tn!("Gölgelendirici önbelleği"), &["golge"], |w| personal(w, "golge")),
    step(tn!("KDE önbellekleri"), &["kde"], |w| personal(w, "kde")),
    step(tn!("Yazıcı kuyruğu"), &["yazici"], printers),
    step(tn!("Ağ bağlantısı"), &["ag"], network),
    step(tn!("SSD bakımı (TRIM)"), &["trim"], trim),
    step(tn!("Disk denetimi (btrfs scrub)"), &["btrfs"], scrub),
    step(tn!("Virüs taraması"), &["virus", "virus-tam"], virus::run),
    step(tn!("Karantina"), &["karantina-al"], karantina::take),
    step(tn!("Karantinadakileri geri koyma"), &["karantina-geri"], karantina::give_back),
    step(tn!("Karantinayı boşaltma"), &["karantina-sil"], karantina::empty),
];

fn personal(w: &mut Work, job: &str) -> bool {
    w.as_user(&[job]);
    true
}

fn snapshot(w: &mut Work) -> bool {
    let configs = snapper_configs(Path::new("/etc/snapper/configs"));
    if which("snapper").is_none() || !configs.iter().any(|c| c == "root") {
        w.say(t!("snapper kurulu ya da ayarlı değil; paketler geri dönüş noktası olmadan değişiyor."));
        return false;
    }
    if w.run("pacman", &["-Q", "snap-pac"]).ok {
        w.say(t!("snap-pac her paket işleminden önce kendisi geri dönüş noktası alıyor."));
        return true;
    }
    let made = w.run("snapper", &["-c", "root", "create", "-c", "number", "-d", t!("Adareva bakımı öncesi")]);
    if made.ok {
        w.did(t!("Geri dönüş noktası alındı (snapper)."));
    } else {
        w.warn(t!("Geri dönüş noktası alınamadı: {}", made.why()));
    }
    made.ok
}

pub fn snapper_configs(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))).collect();
    all.sort();
    all
}

fn health(w: &mut Work) -> bool {
    w.say(t!("Disklere bakılıyor"));
    let disks = disks(w);
    w.say(t!("Hizmetlere ve ayar dosyalarına bakılıyor"));
    let failed = failed_units(&w.run("systemctl", FAILED).out);
    if !failed.is_empty() && !w.has("hizmet") {
        w.warn_fix(t!("Çökmüş sistem hizmeti var: {}.", listed(&failed)), "hizmet");
    }
    let own = w.as_user(&["hizmet-bak"]);
    if !own.is_empty() {
        w.warn_fix(t!("Çökmüş kullanıcı hizmeti var: {}.", listed(&own)), "kullanici-hizmet");
    }
    let left: Vec<String> = birlestir::to_merge(Path::new("/etc")).iter().map(|p| p.with_extension("").to_string_lossy().into_owned()).collect();
    if !left.is_empty() {
        w.advise_fix(t!("Güncellemeyle yenisi gelmiş ayar dosyaları birleştirilmeyi bekliyor: {}.", some_of(&left, 4, t!("dosya"))), "ayar-dosya");
    }
    let packages = depo::look();
    if packages.any() && !packages.sure() {
        w.advise_fix(t!("CachyOS'un paket depoları ayarda yok. Sen çıkarmadıysan geri getirilebilir."), "depo");
    } else if packages.any() && !w.has("depo") && !w.has("guncelle") {
        if packages.packages() {
            w.warn_fix(t!("Paket ayarı bozulmuş: {}. Böyleyken program kurulamaz, sistem güncellenemez.", packages.words()), "depo");
        } else {
            w.warn_fix(t!("Bazı ayar dosyaları paketin ilk hâline dönmüş: {}.", packages.words()), "depo");
        }
    }
    if let Some(bad) = unsigned(w) {
        w.warn_fix(unsigned_words(&bad), "imza");
    }
    if restart_waits() {
        w.wants_restart();
        w.warn(t!("Çekirdek güncellenmiş ama bilgisayar yeniden başlatılmamış; yeni takılan aygıtlar çalışmayabilir."));
    }
    boot_time(w);
    w.say(t!("Aygıt yazılımlarına bakılıyor"));
    firmware(w);
    w.say(t!("AUR paketlerine bakılıyor"));
    let aur = w.as_user(&["aur-bak"]);
    if !aur.is_empty() {
        w.advise(t!("AUR'dan kurulmuş {} paketin yenisi var: {}. Bakım penceresinde Araçlar > AUR paketlerini güncelle.", aur.len(), some_of(&aur, 5, t!("paket"))));
    }
    w.did(t!("Sağlık raporu hazırlandı ({} disk, hizmetler, ayar dosyaları, imzalar).", disks));
    true
}

const FAILED: &[&str] = &["list-units", "--failed", "--plain", "--no-legend", "--no-pager", "--full"];

pub fn failed_units(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.trim_start_matches(['●', '×', ' ']).split_whitespace().next()).map(str::to_string).collect()
}

fn disks(w: &mut Work) -> usize {
    let df = w.run("df", &["-B1", "--output=target,fstype,size,avail", "-x", "tmpfs", "-x", "devtmpfs", "-x", "efivarfs", "-x", "overlay", "-x", "squashfs"]);
    w.report("saglik.txt", &t!("Disklerde yer:\n{}", room_words(&df.out)));
    for (place, free, all) in full_disks(&df.out) {
        let ours = place == "/" || place == "/home";
        let (free, all) = (size(free), size(all));
        let text = if place == "/" { t!("CachyOS diskinde yer azalmış: {} boş ({} içinde).", free, all) } else { t!("{} diskinde yer azalmış: {} boş ({} içinde).", place, free, all) };
        if ours && !w.has("paket") { w.warn_fix(text, "yer") } else { w.warn(text) }
    }
    let list = w.run("lsblk", &["-J", "-b", "-d", "-o", "NAME,TYPE,RM,MODEL,SIZE"]);
    let disks = disk_names(&list.out);
    if which("smartctl").is_none() {
        w.advise_fix(t!("Disklerin kendi sağlık kaydı okunamadı: smartmontools kurulu değil."), "smart");
    } else {
        let mut lines = Vec::new();
        for (name, model) in &disks {
            let out = w.run("smartctl", &["-j", "-H", "-A", &format!("/dev/{name}")]);
            let Ok(v) = serde_json::from_str::<Value>(&out.out) else { continue };
            let (words, troubles) = smart_words(&v);
            lines.push(format!("  {model} (/dev/{name}): {words}"));
            for t in troubles {
                w.tell(format!("{model}: {t}"), false, "", Kind::EachTime);
            }
        }
        if !lines.is_empty() {
            w.report("saglik.txt", &t!("Disklerin kendi sağlık kaydı:\n{}", lines.join("\n")));
        }
    }
    for place in btrfs_places(w) {
        let stats = w.run("btrfs", &["device", "stats", &place]);
        let errors = btrfs_errors(&stats.out);
        w.report("saglik.txt", &t!("Dosya sisteminin saydığı hatalar ({}): {}", place, if errors.is_empty() { t!("yok").into() } else { listed(&errors) }));
        if !errors.is_empty() {
            w.warn_fix(t!("btrfs bu diskte hata saymış: {}. Sayı büyürse diski yedekle.", listed(&errors)), "disk");
        }
    }
    disks.len()
}

fn rooms(df: &str) -> Vec<(String, String, u64, u64)> {
    let mut out: Vec<(String, String, u64, u64)> = Vec::new();
    for l in df.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        let [place @ .., kind, all, free] = f.as_slice() else { continue };
        let (Ok(all), Ok(free)) = (all.parse::<u64>(), free.parse::<u64>()) else { continue };
        if !out.iter().any(|(_, _, f, a)| (*f, *a) == (free, all)) {
            out.push((place.join(" "), kind.to_string(), free, all));
        }
    }
    out
}

fn room_words(df: &str) -> String {
    rooms(df).iter().map(|(place, kind, free, all)| t!("  {} ({}): {}, {} boş", place, kind, size(*all), size(*free))).collect::<Vec<_>>().join("\n")
}

pub fn full_disks(df: &str) -> Vec<(String, u64, u64)> {
    rooms(df).into_iter().filter(|(_, _, free, all)| *all >= 4 << 30 && *free < all / 10).map(|(place, _, free, all)| (place, free, all)).collect()
}

pub fn disk_names(lsblk: &str) -> Vec<(String, String)> {
    let v: Value = serde_json::from_str(lsblk).unwrap_or(Value::Null);
    let yes = |v: &Value| v.as_bool().unwrap_or(false) || v.as_str() == Some("1");
    v["blockdevices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["type"] == "disk" && !yes(&d["rm"]))
        .filter_map(|d| Some((d["name"].as_str()?.to_string(), d["model"].as_str().unwrap_or("").trim().to_string())))
        .filter(|(n, _)| !n.starts_with("zram") && !n.starts_with("loop"))
        .map(|(n, m)| if m.is_empty() { (n.clone(), n) } else { (n, m) })
        .collect()
}

pub fn smart_words(v: &Value) -> (String, Vec<String>) {
    let mut bad = Vec::new();
    let passed = v["smart_status"]["passed"].as_bool();
    if passed == Some(false) {
        bad.push(t!("disk kendi sağlık denetiminden geçemiyor; içindekileri hemen yedekle.").to_string());
    }
    let mut words = vec![match passed {
        Some(true) => t!("sağlam").to_string(),
        Some(false) => t!("ARIZALI").into(),
        None => t!("sağlık kaydı okunamadı").into(),
    }];
    if let Some(t) = v["temperature"]["current"].as_i64() {
        words.push(format!("{t} °C"));
        if t >= 70 {
            bad.push(t!("çok sıcak ({} °C).", t));
        }
    }
    let nvme = &v["nvme_smart_health_information_log"];
    if let Some(used) = nvme["percentage_used"].as_u64() {
        words.push(t!("%{} yıpranmış", used));
        if used >= 90 {
            bad.push(t!("ömrünün %{} kadarı kullanılmış; yedeğini al.", used));
        }
    }
    if let Some(n) = nvme["media_errors"].as_u64().filter(|n| *n > 0) {
        bad.push(t!("{} kez okuma hatası saymış.", n));
    }
    for a in v["ata_smart_attributes"]["table"].as_array().into_iter().flatten() {
        let (id, value) = (a["id"].as_u64().unwrap_or(0), a["value"].as_u64().unwrap_or(100));
        let raw = a["raw"]["value"].as_u64().unwrap_or(0) & 0xFFFF_FFFF;
        match id {
            5 if raw > 0 => bad.push(t!("{} bozuk bölüm yedekleriyle değiştirilmiş; sayı büyüyorsa diski yedekle.", raw)),
            197 if raw > 0 => bad.push(t!("{} bölüm okunamıyor olabilir (bekleyen); diski yedekle.", raw)),
            198 if raw > 0 => bad.push(t!("{} bölüm okunamıyor; diski yedekle.", raw)),
            177 | 202 | 231 | 233 if value <= 10 => bad.push(t!("SSD ömrünün sonuna yaklaşmış (%{} kalmış); yedeğini al.", value)),
            _ => {}
        }
    }
    (words.join(", "), bad)
}

pub const FIND_BTRFS: [&str; 5] = ["-rn", "-t", "btrfs", "-o", "SOURCE,TARGET,FSTYPE"];

pub fn btrfs_places(w: &mut Work) -> Vec<String> {
    btrfs_mounts(&w.run("findmnt", &FIND_BTRFS).out)
}

pub fn btrfs_mounts(mounts: &str) -> Vec<String> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for l in mounts.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        let Some(disk) = f.first().and_then(|d| d.split('[').next()) else { continue };
        if f.len() > 2 && f[2] == "btrfs" && !seen.contains(&disk) && !f[1].starts_with("/run/media/") {
            seen.push(disk);
            out.push(f[1].replace("\\040", " ").replace("\\x20", " "));
        }
    }
    out
}

pub fn btrfs_errors(stats: &str) -> Vec<String> {
    const WORDS: [(&str, &str); 5] = [("write_io_errs", tn!("yazma")), ("read_io_errs", tn!("okuma")), ("flush_io_errs", tn!("boşaltma")), ("corruption_errs", tn!("bozulma")), ("generation_errs", tn!("eski kalma"))];
    stats
        .lines()
        .filter_map(|l| {
            let (dev, rest) = l.strip_prefix('[')?.split_once("].")?;
            let mut f = rest.split_whitespace();
            let (name, n) = (f.next()?, f.next()?.parse::<u64>().ok().filter(|n| *n > 0)?);
            Some(t!("{}: {} {} hatası", dev, n, WORDS.iter().find(|(k, _)| *k == name).map_or(name, |(_, w)| dil::word(w))))
        })
        .collect()
}

pub fn secure_boot_on() -> bool {
    std::fs::read("/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c").is_ok_and(|b| b.get(4) == Some(&1))
}

fn unsigned_words(bad: &[String]) -> String {
    t!("Secure Boot açık ama önyükleyicide imzasız dosya var: {}. Düzeltmeden yeniden başlatma, bilgisayar açılmayabilir.", listed(bad))
}

const BOOT_LOCK: &str = "/run/lock/boot-partition.lock";
const BOOT_WAIT: Duration = Duration::from_secs(330);

pub fn boot_still(lock: &Path, most: Duration, mut stop: impl FnMut() -> bool) -> Result<Option<File>, ()> {
    let Ok(file) = File::options().read(true).custom_flags(karantina::NOFOLLOW | karantina::NONBLOCK).open(lock) else { return Ok(None) };
    let begun = Instant::now();
    loop {
        match file.try_lock_shared() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(_)) => return Ok(None),
            Err(TryLockError::WouldBlock) if begun.elapsed() >= most || stop() => return Err(()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

pub fn boot_quiet(w: &mut Work) -> Result<Option<File>, ()> {
    let once = boot_still(Path::new(BOOT_LOCK), Duration::ZERO, || false);
    if once.is_ok() {
        return once;
    }
    w.say(t!("Geri dönüş noktaları önyükleyiciye yazılıyor, bitmesi bekleniyor"));
    w.now.catch_up(Duration::ZERO);
    let stop = w.stop_file();
    boot_still(Path::new(BOOT_LOCK), BOOT_WAIT, || super::isci::stop_asked(&stop))
}

fn unsigned(w: &mut Work) -> Option<Vec<String>> {
    if !secure_boot_on() || which("sbctl").is_none() {
        return None;
    }
    let still = boot_quiet(w);
    let out = w.run("sbctl", &["verify"]);
    drop(still);
    let text = format!("{}\n{}", out.out, out.err);
    let words = signed_words(&text);
    if w.signed.as_ref() != Some(&words) {
        let when = if w.signed.is_none() { t!("Önyükleyicinin imzası (Secure Boot açık):\n{}", words) } else { t!("Önyükleyicinin imzası, bakımdan sonra:\n{}", words) };
        w.report("saglik.txt", &when);
        w.signed = Some(words);
    }
    Some(unsigned_in(&text)).filter(|b| !b.is_empty())
}

pub fn boot_check(w: &mut Work) {
    let bad = unsigned(w);
    w.take_back("imza");
    w.stay = None;
    if let Some(bad) = bad {
        w.warn_fix(unsigned_words(&bad), "imza");
        w.stay = Some(t!("önyükleyicinin imzası doğrulanamadı.").into());
    }
}

pub fn signed_words(verify: &str) -> String {
    verify
        .lines()
        .filter_map(|l| {
            let path = l.split_whitespace().find(|p| p.starts_with('/'))?;
            Some(match l.trim().chars().next()? {
                _ if l.contains("does not exist") => t!("  {}: böyle bir dosya artık yok (zararsız, eski kayıt)", path),
                '✓' => t!("  {}: imzalı", path),
                '✗' if path.to_lowercase().contains("/microsoft/") => t!("  {}: Windows'un dosyası, Microsoft imzalı", path),
                '✗' => t!("  {}: imzasız", path),
                _ => return None,
            })
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn unsigned_in(verify: &str) -> Vec<String> {
    let ours = |p: &str| {
        let p = p.to_lowercase();
        let name = p.rsplit('/').next().unwrap_or("");
        !p.contains("/microsoft/") && (p.contains("limine") || p.ends_with("/efi/boot/bootx64.efi") || name.starts_with("vmlinuz") || p.contains("/efi/linux/"))
    };
    verify.lines().filter_map(|l| l.trim().strip_prefix('✗')).filter_map(|l| l.split_whitespace().find(|p| p.starts_with('/'))).filter(|p| ours(p)).map(str::to_string).collect()
}

pub fn restart_waits() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    !release.trim().is_empty() && Path::new("/usr/lib/modules").is_dir() && !Path::new("/usr/lib/modules").join(release.trim()).exists()
}

pub fn seconds(s: &str) -> f64 {
    s.split_whitespace()
        .filter_map(|p| {
            let at = p.find(|c: char| c.is_ascii_alphabetic())?;
            let n: f64 = p[..at].parse().ok()?;
            Some(match &p[at..] {
                "h" => n * 3600.0,
                "min" => n * 60.0,
                "s" => n,
                "ms" => n / 1000.0,
                _ => 0.0,
            })
        })
        .sum()
}

fn boot_time(w: &mut Work) {
    let time = w.run("systemd-analyze", &["time"]);
    if let Some(words) = start_words(&time.out) {
        w.report("saglik.txt", &words);
    }
    let Some(user) = time.out.lines().next().and_then(|l| l.split(" + ").find(|p| p.contains("(userspace)"))) else { return };
    let user = seconds(user.split('(').next().unwrap_or(""));
    if user < 30.0 {
        return;
    }
    let blame = w.run("systemd-analyze", &["blame", "--no-pager"]);
    let slow: Vec<String> = blame.out.lines().filter_map(|l| l.trim().rsplit_once(' ')).filter(|(t, u)| seconds(t) >= 5.0 && u.ends_with(".service")).take(3).map(|(t, u)| t!("{} ({} sn)", u, format!("{:.0}", seconds(t)))).collect();
    if !slow.is_empty() {
        w.advise(t!("Açılış {} saniye sürüyor; en çok bekletenler: {}.", format!("{user:.0}"), listed(&slow)));
    }
}

fn start_words(time: &str) -> Option<String> {
    let (parts, all) = time.lines().next()?.strip_prefix("Startup finished in ")?.split_once(" = ")?;
    let words: Vec<String> = parts
        .split(" + ")
        .filter_map(|p| {
            let (t, name) = p.split_once(" (")?;
            let name = name.trim_end_matches(')');
            Some(format!("{} {:.0}", match name { "firmware" => "BIOS", "loader" => t!("önyükleyici"), "kernel" => t!("çekirdek"), "initrd" => t!("ilk sistem"), "userspace" => t!("hizmetler"), n => n }, seconds(t)))
        })
        .collect();
    Some(t!("Son açılış {} saniye sürdü: {}.", format!("{:.0}", seconds(all)), listed(&words)))
}

fn firmware(w: &mut Work) {
    if which("fwupdmgr").is_none() {
        return;
    }
    w.run("timeout", &["60", "fwupdmgr", "refresh"]);
    let out = w.run("timeout", &["60", "fwupdmgr", "get-updates", "--json"]);
    let news = firmware_news(&out.out);
    if !news.is_empty() {
        w.advise(t!("Yeni BIOS ya da aygıt yazılımı var: {}. Adareva bunu kurmaz; hazır olunca Konsole'da: sudo fwupdmgr update", listed(&news)));
    }
}

pub fn firmware_news(json: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    v["Devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let new = d["Releases"][0]["Version"].as_str()?;
            Some(format!("{} ({} → {new})", d["Name"].as_str()?, d["Version"].as_str().unwrap_or("?")))
        })
        .collect()
}

fn crashes(w: &mut Work) -> bool {
    w.say(t!("Son 30 günün kayıtlarına bakılıyor"));
    let from = format!("--since=@{}", coz::since(w, "cokme"));
    let dumps = w.run("coredumpctl", &["list", "--no-pager", "--json=short", &from]);
    let gone = crashed(&dumps.out);
    let mut found = 0;
    if !gone.is_empty() {
        found += 1;
        let now = zaman::now();
        let words: Vec<String> = gone.iter().map(|c| t!("{} ({} kez{})", c.name, c.times, if c.last > 0 { t!(", son {} {}", zaman::day_name(c.last, now), zaman::clock(c.last)) } else { String::new() })).collect();
        w.report("cokme.txt", &t!("Son 30 günde beklenmedik kapanan programlar:\n{}", words.join("\n")));
        let often = gone.iter().any(|c| c.times >= 3);
        let text = t!("Son 30 günde beklenmedik kapanan programlar: {}.{}", some_of(&words, 4, t!("program")), if often { "" } else { t!(" Arada bir olması olağandır.") });
        let last = gone.iter().map(|c| c.last).max().unwrap_or(0);
        w.tell(text, !often, if often { "cokme" } else { "" }, Kind::Record("cokme", last));
    }
    let kernel = w.run("journalctl", &["--no-pager", "-q", "-o", "short-iso", "--since=-30days", "-g", "NVRM: Xid|Hardware Error|Out of memory: Killed process|BTRFS error|I/O error, dev|GPU has fallen off the bus|hard resetting link", "_TRANSPORT=kernel"]);
    if !kernel.out.trim().is_empty() {
        w.report("cokme.txt", &t!("Çekirdeğin günlüğündeki hatalar:\n{}", kernel.out));
    }
    for t in kernel_troubles(&kernel.out, |kind| w.gone.since(kind)) {
        found += 1;
        w.tell(t.text, false, if t.kind == "btrfs" { "disk" } else { "" }, Kind::Record(t.kind, t.last));
    }
    let boots = w.run("journalctl", &["--list-boots", "--no-pager", "-o", "json"]);
    let cuts = cut_off(w, &boots.out);
    if let Some(last) = cuts.iter().max() {
        found += 1;
        w.report("cokme.txt", &t!("Düzgün kapanmadan giden açılış: {}, sonuncusu {}", cuts.len(), zaman::date_and_clock(*last)));
        w.tell(t!("Son 30 günde bilgisayar {} kez düzgün kapanmadan gitmiş (elektrik kesilmesi, donma ya da düğmeden kapatma).", cuts.len()), false, "kapanma", Kind::Record("kapanma", *last));
    }
    w.did(match found {
        0 if coz::left_out(w) => t!("Çökme analizi: yeni iz yok (düzeltilenler ve silinenler sayılmadı)."),
        0 => t!("Çökme analizi: son 30 günde iz yok."),
        _ => t!("Çökme analizi hazırlandı."),
    });
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct Crashed {
    pub name: String,
    pub path: String,
    pub times: usize,
    pub last: i64,
}

pub fn crashed(json: &str) -> Vec<Crashed> {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let mut all: Vec<Crashed> = Vec::new();
    for e in v.as_array().into_iter().flatten() {
        let Some(path) = e["exe"].as_str() else { continue };
        let name = path.rsplit('/').next().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let at = e["time"].as_i64().unwrap_or(0) / 1_000_000;
        match all.iter_mut().find(|c| c.name == name) {
            Some(c) => (c.times, c.last) = (c.times + 1, c.last.max(at)),
            None => all.push(Crashed { name: name.into(), path: path.into(), times: 1, last: at }),
        }
    }
    all.sort_by(|a, b| b.times.cmp(&a.times).then(a.name.cmp(&b.name)));
    all
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub kind: &'static str,
    pub text: String,
    pub last: i64,
}

pub fn kernel_troubles(journal: &str, since: impl Fn(&str) -> i64) -> Vec<Trouble> {
    let at = |l: &str| l.get(..19).and_then(zaman::from_iso).unwrap_or(0);
    let lines = |kind: &str, what: fn(&str) -> bool| {
        let from = since(kind);
        journal.lines().filter(|l| what(l) && at(l) >= from).collect::<Vec<&str>>()
    };
    let mut out = Vec::new();
    let mut found = |kind: &'static str, lines: &[&str], text: String| out.push(Trouble { kind, text, last: lines.iter().map(|l| at(l)).max().unwrap_or(0) });
    fn xid(l: &str) -> Option<u32> {
        l.split_once("NVRM: Xid")?.1.split_once("): ")?.1.split([',', ' ']).next()?.parse().ok()
    }
    let lost = lines("xid79", |l| xid(l) == Some(79) || l.contains("GPU has fallen off the bus"));
    if !lost.is_empty() {
        found("xid79", &lost, t!("Ekran kartıyla bağlantı kopmuş (Xid 79): güç kablosunu, sıcaklığı ve varsa hız aşırtmayı denetle.").into());
    }
    let driver = lines("xid", |l| xid(l).is_some_and(|c| c != 79));
    if !driver.is_empty() {
        let mut codes: BTreeMap<u32, usize> = BTreeMap::new();
        for c in driver.iter().filter_map(|l| xid(l)) {
            *codes.entry(c).or_default() += 1;
        }
        let codes: Vec<String> = codes.iter().map(|(c, n)| t!("{} ({} kez)", c, n)).collect();
        found("xid", &driver, t!("Ekran kartı sürücüsü hata vermiş; NVIDIA'nın kodları (Xid): {}. Oyunlar takılıyor ya da kapanıyorsa sebebi bu olabilir.", listed(&codes)));
    }
    let hardware = lines("donanim", |l| l.contains("[Hardware Error]"));
    if !hardware.is_empty() {
        found("donanim", &hardware, t!("İşlemci ya da bellek donanım hatası bildirmiş ({} satır). BIOS'un güncel olduğuna bak; hız aşırtma varsa kapatıp dene.", hardware.len()));
    }
    fn killed(l: &str) -> Option<&str> {
        Some(l.split_once("Out of memory: Killed process")?.1.split_once('(')?.1.split_once(')')?.0)
    }
    let memory = lines("bellek", |l| killed(l).is_some());
    if !memory.is_empty() {
        let mut names: Vec<String> = memory.iter().filter_map(|l| killed(l)).map(str::to_string).collect();
        names.sort();
        names.dedup();
        found("bellek", &memory, t!("Bellek yetmediği için kapatılan programlar olmuş: {}.", listed(&names)));
    }
    let btrfs = lines("btrfs", |l| l.contains("BTRFS error"));
    if !btrfs.is_empty() {
        found("btrfs", &btrfs, t!("Dosya sistemi (btrfs) {} kez hata bildirmiş; \"Disk denetimi\" işini çalıştır.", btrfs.len()));
    }
    fn device(l: &str) -> Option<&str> {
        l.split_once("I/O error, dev ")?.1.split([',', ' ']).next()
    }
    let broken = lines("okuma", |l| device(l).is_some());
    let cable = lines("sata", |l| l.contains("hard resetting link"));
    if !broken.is_empty() {
        let mut names: Vec<String> = broken.iter().filter_map(|l| device(l)).map(str::to_string).collect();
        names.sort();
        names.dedup();
        found("okuma", &broken, t!("Okuma ya da yazma hatası veren disk var: {}. Kablosunu denetle ve yedeğini al.", listed(&names)));
    } else if cable.len() >= 3 {
        found("sata", &cable, t!("Bir SATA diskin bağlantısı ara sıra kopuyor; kablosunu denetle.").into());
    }
    out
}

const GOES_OFF: &str = "Journal stopped|The system will (power off|reboot|halt|kexec|soft-reboot) now|System is (powering down|rebooting|halting)|Stopped target .*(Graphical Interface|Multi-User System|Basic System|System Initialization)|Stopping .*Flush Journal to Persistent Storage|Reached target .*(Power Off|Reboot|Halt|Shutdown|Unmount All Filesystems)";

const GOES_OFF_BY: [&str; 5] = ["_PID=1", "+", "_SYSTEMD_UNIT=systemd-logind.service", "+", "_SYSTEMD_UNIT=systemd-journald.service"];

fn cut_off(w: &mut Work, boots: &str) -> Vec<i64> {
    let v: Value = serde_json::from_str(boots).unwrap_or(Value::Null);
    let from = coz::since(w, "kapanma") as u64 * 1_000_000;
    let earlier: Vec<(String, u64)> = v.as_array().into_iter().flatten().filter(|b| b["index"].as_i64() != Some(0)).filter_map(|b| Some((b["boot_id"].as_str()?.to_string(), b["last_entry"].as_u64().filter(|t| *t > from)?))).collect();
    earlier.iter().rev().take(60).filter(|(id, last)| {
        let mut args = vec!["--no-pager", "-q", "-o", "short-unix", "-n", "1", "-g", GOES_OFF, "-b", id.as_str()];
        args.extend(GOES_OFF_BY);
        let end = w.run("journalctl", &args);
        end.err.trim().is_empty() && !went_off(&end.out, *last)
    }).map(|(_, last)| (*last / 1_000_000) as i64).collect()
}

fn went_off(line: &str, last: u64) -> bool {
    line.split_whitespace().next().and_then(|t| t.parse::<f64>().ok()).is_some_and(|t| last as f64 / 1e6 - t < 300.0)
}

fn internet(w: &mut Work) -> bool {
    let route = w.run("ip", &["-4", "route", "show", "default"]);
    let gate = route.out.split_whitespace().skip_while(|s| *s != "via").nth(1).unwrap_or("").to_string();
    if gate.is_empty() {
        w.warn(t!("Bilgisayar bir ağa bağlı değil."));
        return true;
    }
    let near = w.run("ping", &["-c", "3", "-W", "2", "-q", &gate]);
    let names = w.run("timeout", &["10", "getent", "ahostsv4", "archlinux.org"]);
    let web = w.run("curl", &["-sS", "-o", "/dev/null", "-m", "12", "-w", "%{http_code}", "https://archlinux.org/"]);
    let fine = web.ok && web.out.trim().starts_with(['2', '3']);
    if fine {
        let ms = near.out.lines().find_map(|l| l.split_once("= ")?.1.split('/').nth(1)?.parse::<f64>().ok()).map_or(String::new(), |m| t!(" (modem {} ms)", format!("{m:.0}")));
        w.did(t!("İnternet çalışıyor{}.", ms));
    } else if !near.ok {
        w.warn_fix(t!("Modeme ulaşılamıyor: kabloyu ya da Wi-Fi'ı denetle, modemi kapatıp aç."), "ag");
    } else if !names.ok {
        w.warn_fix(t!("Modeme ulaşılıyor ama site adları bulunamıyor (DNS)."), "ag");
    } else {
        w.warn(t!("Modeme ulaşılıyor ama web'e çıkılamıyor; sorun internet sağlayıcısında olabilir."));
    }
    true
}

const LOCK: &str = "/var/lib/pacman/db.lck";
const PACMAN_LOG: &str = "/var/log/pacman.log";

fn package_program() -> Option<String> {
    const NAMES: [&str; 11] = ["pacman", "paru", "yay", "pamac", "pamac-daemon", "octopi", "octopi-helper", "makepkg", "packagekitd", "pikaur", "cachyos-hello"];
    std::fs::read_dir("/proc").ok()?.flatten().find_map(|e| {
        let comm = std::fs::read_to_string(e.path().join("comm")).ok()?;
        let name = comm.trim();
        (NAMES.contains(&name) && (Path::new(LOCK).exists() || matches!(name, "pacman" | "makepkg"))).then(|| name.to_string())
    })
}

pub fn packages_free(w: &mut Work) -> bool {
    if let Some(who) = package_program() {
        w.warn(t!("Paketleri şu anda başka bir program değiştiriyor ({}); bu iş atlandı.", who));
        return false;
    }
    if Path::new(LOCK).exists() {
        w.warn_fix(t!("Paket veritabanı kilitli kalmış; bu iş atlandı."), "kilit");
        return false;
    }
    true
}

fn package_lock(w: &mut Work) -> bool {
    if !Path::new(LOCK).exists() {
        w.did(t!("Paket kilidi takılı değil; bir şey yapmaya gerek yok."));
        return true;
    }
    if let Some(who) = package_program() {
        w.warn(t!("Kilit kullanımda ({} çalışıyor); kaldırılmadı.", who));
        return false;
    }
    let gone = std::fs::remove_file(LOCK).is_ok();
    if gone {
        w.did(t!("Takılı kalan paket kilidi kaldırıldı."));
    }
    gone
}

fn keyring(w: &mut Work) -> bool {
    if !packages_free(w) {
        return false;
    }
    let rings: Vec<String> = ["archlinux", "cachyos"].iter().filter(|r| Path::new("/usr/share/pacman/keyrings").join(format!("{r}.gpg")).exists()).map(|r| r.to_string()).collect();
    let names: Vec<&str> = rings.iter().map(String::as_str).collect();
    w.say(t!("Paket imza anahtarları yenileniyor"));
    w.run("pacman-key", &["--init"]);
    let done = w.run("pacman-key", &[&["--populate"], names.as_slice()].concat());
    if done.ok {
        w.did(t!("Paketlerin imza anahtarları yenilendi."));
    } else {
        w.warn(t!("İmza anahtarları yenilenemedi: {}", done.why()));
    }
    done.ok
}

pub fn has_server(list: &str) -> bool {
    list.lines().any(|l| l.trim_start().strip_prefix("Server").is_some_and(|r| r.trim_start().starts_with('=')))
}

fn server_lists(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("mirrorlist")))
        .filter_map(|p| Some((p.clone(), std::fs::read_to_string(p).ok()?)))
        .filter(|(_, text)| has_server(text))
        .collect();
    out.sort();
    out
}

fn lists_back(had: &[(PathBuf, String)]) -> usize {
    let mut back = 0;
    for (p, text) in had {
        if !std::fs::read_to_string(p).is_ok_and(|now| has_server(&now)) && std::fs::write(p, text).is_ok() {
            back += 1;
        }
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644));
    }
    back
}

fn mirrors(w: &mut Work) -> bool {
    let cmd = if which("cachyos-rate-mirrors").is_some() { "cachyos-rate-mirrors" } else { "" };
    if cmd.is_empty() {
        w.warn(t!("Sunucu seçme aracı (cachyos-rate-mirrors) kurulu değil."));
        return false;
    }
    let had = server_lists(Path::new("/etc/pacman.d"));
    w.say(t!("Sunucuların hızı ölçülüyor"));
    let done = w.watch(cmd, &[], |now, h| {
        if let Heard::Line(l) = h {
            now.say(l);
        }
        true
    });
    let back = lists_back(&had);
    let left = depo::look();
    if back > 0 {
        w.warn(t!("Sunucu seçme aracı listeyi boş bıraktı; önceki liste geri kondu."));
    } else if left.packages() {
        w.warn_fix(t!("Paket ayarı bozulmuş: {}. Böyleyken program kurulamaz, sistem güncellenemez.", left.words()), "depo");
    } else if done.ok {
        w.did(t!("En hızlı indirme sunucuları seçildi."));
    } else {
        w.warn(t!("İndirme sunucuları seçilemedi: {}", done.why()));
    }
    done.ok && back == 0 && !left.packages()
}

#[derive(Default)]
pub struct Pacman {
    all: usize,
    loaded: usize,
    put: usize,
}

impl Pacman {
    pub fn hear(&mut self, line: &str) -> Option<(u8, String)> {
        let l = line.trim();
        if let Some(n) = l.strip_prefix("Packages (").and_then(|r| r.split(')').next()?.parse().ok()) {
            self.all = n;
            return Some((1, t!("{} paket güncellenecek", n)));
        }
        let of = |n: usize, all: usize, from: f32, to: f32| (from + (to - from) * n.min(all) as f32 / all.max(1) as f32) as u8;
        if let Some(name) = l.strip_suffix(" downloading...") {
            if self.all == 0 {
                return Some((0, t!("Paket listesi alınıyor: {}", name)));
            }
            self.loaded += 1;
            return Some((of(self.loaded, self.all, 1.0, 45.0), t!("İndiriliyor: {}", name)));
        }
        for verb in ["upgrading ", "installing ", "reinstalling ", "downgrading ", "removing "] {
            if let Some(name) = l.strip_prefix(verb).and_then(|r| r.strip_suffix("...")) {
                self.put += 1;
                return Some((of(self.put, self.all, 45.0, 92.0), t!("Kuruluyor: {}", name)));
            }
        }
        let (n, rest) = l.strip_prefix('(')?.split_once(')')?;
        let (a, b) = n.split_once('/')?;
        let (a, b): (usize, usize) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        (self.put > 0).then(|| (of(a, b, 92.0, 100.0), rest.trim().trim_end_matches("...").to_string()))
    }
}

pub fn changed_in(log: &str) -> Vec<(String, String, String)> {
    log.lines()
        .filter_map(|l| {
            let rest = l.split_once("[ALPM] upgraded ")?.1;
            let (name, v) = rest.split_once(" (")?;
            let (old, new) = v.trim_end_matches(')').split_once(" -> ")?;
            Some((name.to_string(), old.to_string(), new.to_string()))
        })
        .collect()
}

fn log_length() -> u64 {
    std::fs::metadata(PACMAN_LOG).map_or(0, |m| m.len())
}

fn log_from(at: u64) -> String {
    let all = std::fs::read(PACMAN_LOG).unwrap_or_default();
    String::from_utf8_lossy(all.get(at as usize..).unwrap_or_default()).into_owned()
}

pub fn pacman(w: &mut Work, args: &[&str]) -> Out {
    let mut p = Pacman::default();
    w.watch("pacman", args, |now, h| {
        if let Heard::Line(l) = h
            && let Some((percent, words)) = p.hear(l)
        {
            now.percent(Some(percent));
            now.say(&words);
        }
        true
    })
}

fn upgrade(w: &mut Work) -> bool {
    if !packages_free(w) {
        return false;
    }
    if let Some((free, _)) = free_room(Path::new("/var/cache/pacman")).filter(|(f, _)| *f < 3 << 30) {
        w.warn_fix(t!("Diskte güncelleme için yeterli yer yok ({} boş).", size(free)), "yer-guncelle");
        return false;
    }
    if depo::look().sure() && !depo::run(w) && depo::look().packages() {
        return false;
    }
    let from = log_length();
    w.say(t!("Paket listeleri alınıyor"));
    let out = pacman(w, &["-Syu", "--noconfirm"]);
    let changed = changed_in(&log_from(from));
    let told = format!("{}\n{}", out.out, out.err);
    if !changed.is_empty() {
        w.report("guncelleme.txt", &changed.iter().map(|(n, a, b)| format!("{n}: {a} → {b}")).collect::<Vec<_>>().join("\n"));
    }
    if !out.ok {
        let (advice, fix) = upgrade_advice(&told);
        let text = t!("Sistem güncellenemedi: {}", out.why());
        if fix.is_empty() { w.warn(text) } else { w.warn_fix(text, fix) }
        w.advise(advice);
        return false;
    }
    if changed.is_empty() {
        w.did(t!("Sistem güncel; yeni paket yok."));
    } else {
        w.did(t!("{} paket güncellendi: {}.", changed.len(), some_of(&notable(&changed), 5, t!("paket"))));
    }
    after_packages(w, &changed);
    true
}

fn notable(changed: &[(String, String, String)]) -> Vec<String> {
    let rank = |n: &str| match n {
        n if n.starts_with("linux-cachyos") || n == "linux" => 0,
        n if n.starts_with("nvidia") || n == "mesa" => 1,
        "plasma-desktop" | "kwin" | "systemd" | "firefox" | "steam" => 2,
        _ => 3,
    };
    let mut names: Vec<&str> = changed.iter().map(|(n, ..)| n.as_str()).collect();
    names.sort_by_key(|n| rank(n));
    names.into_iter().map(str::to_string).collect()
}

pub fn upgrade_advice(told: &str) -> (&'static str, &'static str) {
    let t = told.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|s| t.contains(s));
    if has(&["signature", "invalid or corrupted package", "unknown trust", "key is unknown"]) {
        (t!("Paketlerin imza anahtarları eskimiş olabilir."), "anahtar")
    } else if has(&["no servers configured", "failed to synchronize", "failed retrieving file", "failed to retrieve", "could not resolve host", "download library error"]) {
        (t!("İnternet bağlantına bak; çalışıyorsa sorun indirme sunucusundadır."), "yansi")
    } else if has(&["exists in filesystem", "conflicting files"]) {
        (t!("Güncellemenin koyacağı bir dosya zaten var; hangisi olduğu rapor klasöründeki günlükte yazıyor. Hiçbir pakete ait değilse (pacman -Qo DOSYA) silip yeniden denenebilir."), "")
    } else if has(&["not enough free disk space"]) {
        (t!("Diskte yer açmak gerekiyor."), "yer-guncelle")
    } else {
        (t!("Güncelleme bir karar bekliyor olabilir: Araçlar > Sistemi terminalde güncelle ile sorusunu oku."), "")
    }
}

fn after_packages(w: &mut Work, changed: &[(String, String, String)]) {
    let any = |names: &[&str]| changed.iter().any(|(n, ..)| names.iter().any(|k| n == k || (k.ends_with('-') && n.starts_with(k))));
    if restart_waits() || any(&["linux-cachyos", "linux-cachyos-", "nvidia-", "systemd", "glibc", "intel-ucode", "amd-ucode", "limine"]) {
        w.wants_restart();
    } else if any(&["plasma-desktop", "plasma-workspace", "kwin", "qt6-base", "qt6-declarative"]) {
        w.advise(t!("Masaüstü güncellendi; oturumu kapatıp açınca yeni sürüme geçer."));
    }
    boot_check(w);
}

fn flatpak(w: &mut Work) -> bool {
    if which("flatpak").is_none() {
        w.say(t!("Flatpak kurulu değil."));
        return false;
    }
    w.say(t!("Flatpak uygulamaları güncelleniyor"));
    let out = w.watch("flatpak", &["update", "--system", "-y", "--noninteractive"], |now, h| {
        if let Heard::Line(l) = h {
            now.say(l);
        }
        true
    });
    if out.ok {
        let n = out.out.lines().filter(|l| l.starts_with("Updating ")).count();
        w.did(if n == 0 { t!("Sistemdeki Flatpak uygulamaları güncel.").to_string() } else { t!("{} Flatpak parçası güncellendi.", n) });
    } else {
        w.warn(t!("Flatpak uygulamaları güncellenemedi: {}", out.why()));
    }
    w.as_user(&["flatpak"]);
    out.ok
}

fn flatpak_unused(w: &mut Work) -> bool {
    if which("flatpak").is_none() {
        w.say(t!("Flatpak kurulu değil."));
        return false;
    }
    let out = w.run("flatpak", &["uninstall", "--system", "--unused", "-y", "--noninteractive"]);
    let n = out.out.lines().filter(|l| l.starts_with("Uninstalling ")).count();
    if out.ok {
        w.did(if n == 0 { t!("Kullanılmayan Flatpak parçası yok.").to_string() } else { t!("Kullanılmayan {} Flatpak parçası kaldırıldı.", n) });
    } else {
        w.warn(t!("Kullanılmayan Flatpak parçaları kaldırılamadı: {}", out.why()));
    }
    w.as_user(&["flatpak-artik"]);
    out.ok
}

pub fn missing_files(qk: &str) -> Vec<(String, u32)> {
    qk.lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(": ")?;
            let n: u32 = rest.split(", ").find_map(|p| p.strip_suffix(" missing files").or_else(|| p.strip_suffix(" missing file")))?.trim().parse().ok()?;
            (n > 0 && !name.contains(' ')).then(|| (name.to_string(), n))
        })
        .collect()
}

fn package_files(w: &mut Work) -> bool {
    const MOST: usize = 25;
    w.say(t!("Paket veritabanı denetleniyor"));
    let db = w.run("pacman", &["-Dk"]);
    if !db.ok {
        w.warn(t!("Paket veritabanında tutarsızlık var: {}", db.why()));
    }
    w.say(t!("Bütün paketlerin dosyaları denetleniyor"));
    let bad = missing_files(&w.run("pacman", &["-Qk"]).out);
    if bad.is_empty() {
        w.did(t!("Paketlerin bütün dosyaları yerinde."));
        return true;
    }
    let names: Vec<String> = bad.iter().map(|(n, _)| n.clone()).collect();
    w.report("paket-dosyalari.txt", &bad.iter().map(|(n, c)| t!("{}: {} dosya eksik", n, c)).collect::<Vec<_>>().join("\n"));
    if names.len() > MOST {
        w.advise(t!("{} pakette eksik dosya var; bu kadar çoğu çoğunlukla bilerek silinmiş dil ya da belge dosyalarıdır. Liste rapor klasöründe.", names.len()));
        return true;
    }
    if !packages_free(w) {
        return false;
    }
    if w.run("pacman", &["-Qu"]).out.lines().any(|l| !l.contains("[ignored]")) {
        w.advise_fix(t!("Eksik dosyası olan paketler: {}. Önce sistemin güncellenmesi gerekiyor.", some_of(&names, 6, t!("paket"))), "eksik-dosya");
        return true;
    }
    let ours: Vec<String> = names.iter().filter(|n| w.run("pacman", &["-Si", n]).ok).cloned().collect();
    let foreign: Vec<String> = names.iter().filter(|n| !ours.contains(n)).cloned().collect();
    if !ours.is_empty() {
        w.say(t!("Eksik dosyası olan paketler yeniden kuruluyor"));
        let mut args = vec!["-S", "--noconfirm"];
        args.extend(ours.iter().map(String::as_str));
        let out = pacman(w, &args);
        if out.ok {
            let mut args = vec!["-Qk"];
            args.extend(ours.iter().map(String::as_str));
            let still: Vec<String> = missing_files(&w.run("pacman", &args).out).into_iter().map(|(n, _)| n).collect();
            w.did(t!("Dosyası eksik {} paket yeniden kuruldu: {}.", ours.len(), some_of(&ours, 6, t!("paket"))));
            if !still.is_empty() {
                w.say(&t!("Dosyaları yeniden kurulunca da gelmeyenler (bilerek dışarıda bırakılmış olabilir): {}", listed(&still)));
            }
        } else {
            w.warn(t!("Eksik dosyası olan paketler yeniden kurulamadı: {}", out.why()));
        }
    }
    if !foreign.is_empty() {
        w.advise(t!("AUR'dan kurulmuş bu paketlerin eksik dosyası var; yeniden derlemek gerekir: {}.", listed(&foreign)));
    }
    true
}

fn orphans(w: &mut Work) -> bool {
    let names: Vec<String> = w.run("pacman", &["-Qdtq"]).out.lines().map(str::to_string).filter(|n| !n.is_empty()).collect();
    if names.is_empty() {
        w.did(t!("Sahipsiz paket yok."));
        return true;
    }
    if !packages_free(w) {
        return false;
    }
    let mut args = vec!["-Rns", "--noconfirm"];
    args.extend(names.iter().map(String::as_str));
    let out = pacman(w, &args);
    if out.ok {
        w.did(t!("{} sahipsiz paket kaldırıldı: {}.", names.len(), some_of(&names, 8, t!("paket"))));
    } else {
        w.warn(t!("Sahipsiz paketler kaldırılamadı: {}", out.why()));
    }
    out.ok
}

pub fn folder_size(dir: &Path) -> u64 {
    let mut sum = 0;
    let mut open = vec![dir.to_path_buf()];
    let mut left = 600_000u32;
    while let Some(d) = open.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            left = left.saturating_sub(1);
            if left == 0 {
                return sum;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                open.push(e.path());
            } else {
                sum += m.len();
            }
        }
    }
    sum
}

const PACKAGES: &str = "/var/cache/pacman/pkg";

fn package_cache(w: &mut Work) -> bool {
    let dir = Path::new(PACKAGES);
    let before = folder_size(dir);
    let busy = package_program().is_some();
    if which("paccache").is_some() {
        w.run("paccache", &["-rk2"]);
        w.run("paccache", &["-ruk0"]);
    } else if !busy {
        w.run("pacman", &["-Sc", "--noconfirm"]);
    }
    if !busy {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("download-")) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let after = folder_size(dir);
    w.did(match before.saturating_sub(after) {
        0 => t!("Eski paket dosyası yok (önbellek {}).", size(after)),
        gone => t!("Eski paket dosyaları silindi: {} (kalan {}).", size(gone), size(after)),
    });
    true
}

fn logs(w: &mut Work) -> bool {
    let places = [Path::new("/var/log/journal"), Path::new("/var/lib/systemd/coredump")];
    let of = |p: [&Path; 2]| p.iter().map(|d| folder_size(d)).sum::<u64>();
    let before = of(places);
    let out = w.run("journalctl", &["--vacuum-time=30d"]);
    let old = std::time::SystemTime::now() - Duration::from_secs(14 * DAY as u64);
    for e in std::fs::read_dir(places[1]).into_iter().flatten().flatten() {
        if e.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t < old)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let after = of(places);
    if out.ok {
        w.did(match before.saturating_sub(after) {
            0 => t!("Günlüklerde silinecek eski kayıt yok ({}).", size(after)),
            gone => t!("Eski günlükler ve çökme dökümleri silindi: {} (kalan {}).", size(gone), size(after)),
        });
    } else {
        w.warn(t!("Günlükler temizlenemedi: {}", out.why()));
    }
    out.ok
}

fn old_snapshots(w: &mut Work) -> bool {
    let configs = snapper_configs(Path::new("/etc/snapper/configs"));
    if which("snapper").is_none() || configs.is_empty() {
        w.say(t!("snapper kurulu ya da ayarlı değil."));
        return false;
    }
    let count = |w: &mut Work, c: &str| w.run("snapper", &["-c", c, "--csvout", "list", "--columns", "number"]).out.lines().count();
    let mut gone = 0;
    let mut why = None;
    for c in &configs {
        let before = count(w, c);
        for how in ["number", "timeline", "empty-pre-post"] {
            let out = w.run("snapper", &["-c", c, "cleanup", how]);
            if !out.ok {
                why = Some(out.why());
            }
        }
        gone += before.saturating_sub(count(w, c));
    }
    let fine = why.is_none();
    if fine {
        w.did(if gone == 0 { t!("Sınırı aşan eski geri dönüş noktası yok.").to_string() } else { t!("{} eski geri dönüş noktası silindi.", gone) });
    } else {
        w.warn_fix(t!("Eski geri dönüş noktalarının bir kısmı silinemedi: {}", why.unwrap_or_default()), "anlik");
    }
    fine
}

fn leave_alone(unit: &str) -> bool {
    !unit.ends_with(".service") || ["systemd-fsck", "dbus", "sddm", "plasmalogin", "display-manager", "user@", "getty", "adareva-bakim", "systemd-logind"].iter().any(|k| unit.starts_with(k))
}

fn services_and_clock(w: &mut Work) -> bool {
    let time = w.run("timedatectl", &["show", "-p", "NTP", "-p", "CanNTP"]).out;
    if time.contains("NTP=no") && !time.contains("CanNTP=no") {
        if w.run("timedatectl", &["set-ntp", "true"]).ok {
            w.did(t!("Saatin internetten eşitlenmesi kapalıydı; açıldı."));
        } else {
            w.warn(t!("Saatin internetten eşitlenmesi açılamadı."));
        }
    }
    let failed: Vec<String> = failed_units(&w.run("systemctl", FAILED).out);
    let mut well = Vec::new();
    for unit in failed.iter().filter(|u| !leave_alone(u)) {
        w.say(&t!("{} yeniden başlatılıyor", unit));
        w.run("systemctl", &["reset-failed", unit]);
        if w.run("timeout", &["60", "systemctl", "restart", unit]).ok {
            well.push(unit.clone());
        } else {
            let why = w.run("journalctl", &["--no-pager", "-q", "-o", "cat", "-n", "1", "-p", "err", "-u", unit]).out;
            let why = why.trim();
            w.warn(t!("{} yine çalışmadı{}", unit, if why.is_empty() { ".".to_string() } else { format!(": {}", why.chars().take(160).collect::<String>()) }));
        }
    }
    if !well.is_empty() {
        w.did(t!("Çökmüş hizmetler yeniden başlatıldı: {}.", listed(&well)));
    } else if failed.is_empty() {
        w.did(t!("Sistem hizmetleri çalışıyor, saat eşitleniyor."));
    }
    true
}

fn trim(w: &mut Work) -> bool {
    w.say(t!("Boş alanlar SSD'ye bildiriliyor"));
    let out = w.run("fstrim", &["-av"]);
    let n = trimmed(&out.out);
    if out.ok || n > 0 {
        w.did(t!("SSD bakımı yapıldı: {} boş alan bildirildi.", size(n)));
    } else if out.err.contains("not supported") || (out.out.trim().is_empty() && out.err.trim().is_empty()) {
        w.say(t!("TRIM isteyen bir disk yok."));
    } else {
        w.warn(t!("SSD bakımı yapılamadı: {}", out.why()));
    }
    out.ok
}

pub fn trimmed(text: &str) -> u64 {
    text.lines().filter_map(|l| l.split_once('(')?.1.split_once(" bytes")?.0.parse::<u64>().ok()).sum()
}

pub fn scrubbed(status: &str) -> Option<u8> {
    let l = status.lines().find(|l| l.trim_start().starts_with("Bytes scrubbed:"))?;
    let p: f32 = l.split_once('(')?.1.split_once('%')?.0.trim().parse().ok()?;
    Some(p.clamp(0.0, 100.0) as u8)
}

#[derive(Debug, PartialEq)]
pub enum Scrub {
    Fine,
    Mended(u64),
    Broken(u64),
    Unknown,
}

pub fn scrub_result(status: &str) -> Scrub {
    let Some(s) = status.lines().find_map(|l| l.trim().strip_prefix("Error summary:")) else { return Scrub::Unknown };
    if s.contains("no errors found") {
        return Scrub::Fine;
    }
    let of = |name: &str| status.lines().find_map(|l| l.trim().strip_prefix(name)?.trim().parse::<u64>().ok());
    let sum: u64 = s.split_whitespace().filter_map(|p| p.split_once('=')?.1.parse::<u64>().ok()).sum();
    match (of("Corrected:"), of("Uncorrectable:")) {
        (_, Some(n)) if n > 0 => Scrub::Broken(n),
        (Some(n), _) if n > 0 => Scrub::Mended(n),
        _ => Scrub::Broken(sum.max(1)),
    }
}

fn scrub_words(status: &str) -> String {
    let of = |name: &str| status.lines().find_map(|l| l.trim().strip_prefix(name)).map(str::trim);
    let read = of("Bytes scrubbed:").or(of("Total to scrub:")).and_then(|s| s.split_whitespace().next());
    match (read, scrub_result(status)) {
        (Some(read), Scrub::Fine) => match of("Duration:") {
            Some(time) => t!("{} okundu, {} sürdü, hata yok", read, time),
            None => t!("{} okundu, hata yok", read),
        },
        _ => status.trim().to_string(),
    }
}

pub fn unallocated(usage: &str) -> Option<u64> {
    usage.lines().find_map(|l| l.trim().strip_prefix("Device unallocated:")?.trim().parse().ok())
}

fn devices(show: &str) -> Option<(String, Vec<(String, String)>)> {
    let id = show.split_once("uuid:")?.1.split_whitespace().next()?.to_string();
    let all = show
        .lines()
        .filter_map(|l| {
            let mut f = l.trim().strip_prefix("devid")?.split_whitespace();
            Some((f.next()?.to_string(), l.split_once(" path ")?.1.trim().to_string()))
        })
        .collect();
    Some((id, all))
}

fn calm(sys: &Path, device: &str) -> u64 {
    let name = std::fs::canonicalize(device).unwrap_or_else(|_| device.into());
    let name = name.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let at = std::fs::canonicalize(sys.join("class/block").join(&name)).unwrap_or_default();
    let turns = [at.join("queue/rotational"), at.join("../queue/rotational")].iter().find_map(|p| std::fs::read_to_string(p).ok());
    match turns.as_deref().map(str::trim) {
        Some("1") => 100 << 20,
        _ if name.starts_with("nvme") => 500 << 20,
        _ => 200 << 20,
    }
}

struct Calm(Vec<PathBuf>);

impl Calm {
    fn set(sys: &Path, show: &str) -> Calm {
        let Some((id, all)) = devices(show) else { return Calm(Vec::new()) };
        let of = |(no, device): &(String, String)| {
            let file = sys.join("fs/btrfs").join(&id).join("devinfo").join(no).join("scrub_speed_max");
            (std::fs::read_to_string(&file).ok()?.trim() == "0" && std::fs::write(&file, calm(sys, device).to_string()).is_ok()).then_some(file)
        };
        Calm(all.iter().filter_map(of).collect())
    }
}

impl Drop for Calm {
    fn drop(&mut self) {
        for f in &self.0 {
            let _ = std::fs::write(f, "0");
        }
    }
}

fn scrub(w: &mut Work) -> bool {
    let places = btrfs_places(w);
    if places.is_empty() || which("btrfs").is_none() {
        w.say(t!("btrfs ile biçimlenmiş disk yok."));
        return false;
    }
    let mut all = true;
    for place in &places {
        w.say(t!("Diskteki bütün dosyalar okunup sağlaması yapılıyor"));
        let stop = w.stop_file();
        let mut looked = 0u32;
        let limits = Calm::set(Path::new("/sys"), &w.run("btrfs", &["filesystem", "show", place]).out);
        let out = w.watch("btrfs", &["scrub", "start", "-B", place], |now, h| {
            if let Heard::Moment = h {
                looked += 1;
                if looked % 3 == 0
                    && let Ok(o) = std::process::Command::new("btrfs").args(["scrub", "status", place]).output()
                {
                    now.percent(scrubbed(&String::from_utf8_lossy(&o.stdout)));
                }
            }
            !super::isci::stop_asked(&stop)
        });
        drop(limits);
        if w.stopped() {
            w.run("btrfs", &["scrub", "cancel", place]);
            return false;
        }
        let status = w.run("btrfs", &["scrub", "status", place]).out;
        let name = if place == "/" { t!("CachyOS diski").to_string() } else { place.clone() };
        w.report("disk-denetimi.txt", &format!("{name}: {}", scrub_words(&status)));
        match scrub_result(&status) {
            Scrub::Fine => w.did(t!("{} baştan sona okundu, bozuk dosya yok.", name)),
            Scrub::Mended(n) => w.warn(t!("{} okunurken {} hata bulundu ve düzeltildi. Yine olursa diskin sağlığına bak, yedeğini al.", name, n)),
            Scrub::Broken(n) => {
                w.warn(t!("{} okunurken düzeltilemeyen {} hata bulundu; hangi dosyalar olduğu günlükte. Yedeğini al.", name, n));
                let which = w.run("journalctl", &["--no-pager", "-q", "-o", "cat", "--since=-1day", "-g", "BTRFS.*(checksum error|unable to fixup)", "_TRANSPORT=kernel"]).out;
                w.report("disk-denetimi.txt", &which);
            }
            Scrub::Unknown => {
                all = false;
                w.warn(t!("{} denetlenemedi: {}", name, out.why()));
            }
        }
        if unallocated(&w.run("btrfs", &["filesystem", "usage", "-b", place]).out).is_some_and(|b| b < 2 << 30) {
            w.say(t!("Yarı boş kalmış bölümler toplanıyor"));
            if w.run("btrfs", &["balance", "start", "-dusage=30,limit=12", place]).ok {
                w.did(t!("{}: yarı boş kalmış bölümler toplandı, yazacak yer açıldı.", name));
            }
        }
    }
    all
}

fn old_values(w: &Work) -> PathBuf {
    w.base.join("ilk-ayarlar.json")
}

pub fn read_old(path: &Path) -> serde_json::Map<String, Value> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn keep_old(w: &Work, job: &str, was: Value) {
    let path = old_values(w);
    let mut all = read_old(&path);
    if !all.contains_key(job) {
        all.insert(job.into(), was);
        let _ = write_whole(&path, &Value::Object(all).to_string());
    }
}

fn power_profile(w: &mut Work) -> bool {
    if which("powerprofilesctl").is_none() {
        w.say(t!("Güç profili hizmeti kurulu değil."));
        return false;
    }
    let was = w.run("powerprofilesctl", &["get"]).out.trim().to_string();
    if was != "performance" {
        let set = w.run("powerprofilesctl", &["set", "performance"]);
        if !set.ok {
            w.warn(t!("Performans profiline geçilemedi: {}", set.why()));
            return false;
        }
        keep_old(w, "guc", was.into());
    }
    w.did(t!("Güç profili: performans."));
    true
}

fn mouse(w: &mut Work) -> bool {
    let was = w.as_user(&["fare"]);
    if let Some(v) = was.first().and_then(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v.as_object().is_some_and(|o| !o.is_empty())) {
        keep_old(w, "fare", v);
    }
    true
}

fn timer(w: &mut Work, unit: &str, job: &str, words: &'static str) -> bool {
    let was = w.run("systemctl", &["is-enabled", unit]).out.trim().to_string();
    if was.is_empty() || was == "not-found" {
        w.say(&t!("{} bu bilgisayarda yok.", unit));
        return false;
    }
    if was != "enabled" {
        let on = w.run("systemctl", &["enable", "--now", unit]);
        if !on.ok {
            w.warn(t!("{} açılamadı: {}", unit, on.why()));
            return false;
        }
        keep_old(w, job, was.into());
    }
    w.did(dil::word(words));
    true
}

fn undo(w: &mut Work) -> bool {
    let path = old_values(w);
    let all = read_old(&path);
    if all.is_empty() {
        w.say(t!("Değiştirilmiş kayıtlı bir ayar yok."));
        return true;
    }
    let mut left = serde_json::Map::new();
    let mut n = 0;
    for (job, was) in &all {
        let text = was.as_str().unwrap_or("").to_string();
        let ok = match job.as_str() {
            "guc" => w.run("powerprofilesctl", &["set", &text]).ok,
            "haftalik-trim" => w.run("systemctl", &["disable", "--now", "fstrim.timer"]).ok,
            "haftalik-paket" => w.run("systemctl", &["disable", "--now", "paccache.timer"]).ok,
            "fare" => {
                let said = w.now.state.warnings.len();
                w.as_user(&["fare-geri", &was.to_string()]);
                w.now.state.warnings.len() == said
            }
            _ => true,
        };
        if ok {
            n += 1;
        } else {
            left.insert(job.clone(), was.clone());
        }
    }
    if n > 0 {
        w.did(t!("{} ayar, bakımdan önceki hâline döndü.", n));
    }
    if left.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else {
        w.warn(t!("{} ayar geri alınamadı; saklandı, sonra yeniden deneyebilirsin.", left.len()));
        let _ = write_whole(&path, &Value::Object(left).to_string());
    }
    true
}

fn printers(w: &mut Work) -> bool {
    if which("cancel").is_none() {
        w.say(t!("Yazıcı hizmeti (CUPS) kurulu değil."));
        return false;
    }
    w.run("cancel", &["-a", "-x"]);
    let again = w.run("systemctl", &["restart", "cups.service"]);
    if again.ok {
        w.did(t!("Yazıcı kuyruğu temizlendi."));
    } else {
        w.warn(t!("Yazıcı hizmeti yeniden başlatılamadı: {}", again.why()));
    }
    again.ok
}

fn network(w: &mut Work) -> bool {
    if which("resolvectl").is_some() {
        w.run("resolvectl", &["flush-caches"]);
    }
    let again = w.run("systemctl", &["restart", "NetworkManager.service"]);
    if !again.ok {
        w.warn(t!("Ağ hizmeti yeniden başlatılamadı: {}", again.why()));
        return false;
    }
    w.say(t!("Bağlantının gelmesi bekleniyor"));
    let up = w.run("nm-online", &["-q", "-t", "40"]).ok;
    if up {
        w.did(t!("Ağ bağlantısı yeniden kuruldu."));
    } else {
        w.warn(t!("Ağ hizmeti yeniden başladı ama bağlantı henüz gelmedi; kabloyu ya da Wi-Fi'ı denetle."));
    }
    true
}

pub fn after(w: &mut Work) {
    if w.signed.is_some() {
        boot_check(w);
    }
    if w.now.state.reboot && w.stay.is_none() {
        w.log(t!("Bazı değişiklikler yeniden başlatınca tamamlanır."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_waits_while_the_boot_loader_is_written() {
        let lock = std::env::temp_dir().join(format!("adareva-onyukleyici-{}", std::process::id()));
        let _ = std::fs::remove_file(&lock);
        let short = Duration::from_millis(300);
        assert!(matches!(boot_still(&lock, short, || false), Ok(None)), "no such tools here");
        let writer = File::create(&lock).unwrap();
        assert!(matches!(boot_still(&lock, short, || false), Ok(Some(_))));
        writer.try_lock().unwrap();
        assert!(boot_still(&lock, short, || false).is_err(), "it takes too long");
        assert!(boot_still(&lock, BOOT_WAIT, || true).is_err(), "it was called off");
        let begun = Instant::now();
        let end = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            writer.unlock().unwrap();
            writer
        });
        let held = boot_still(&lock, BOOT_WAIT, || false).unwrap();
        assert!(begun.elapsed() >= Duration::from_millis(600));
        let writer = end.join().unwrap();
        assert!(writer.try_lock().is_err(), "they wait while it is looked at");
        drop(held);
        writer.try_lock().unwrap();
        let _ = std::fs::remove_file(&lock);
    }

    #[test]
    fn what_no_longer_is_so_is_taken_back() {
        let mut w = super::super::isci::tests::a_work("imza-geri", &[]);
        w.warn("başka");
        w.warn_fix("imzasız dosya var", "imza");
        w.take_back("imza");
        let s = &w.now.state;
        assert_eq!((s.warnings.clone(), s.fixes.len(), s.about.len()), (vec!["başka".to_string()], 0, 1));
        std::fs::remove_dir_all(&w.base).unwrap();
    }

    #[test]
    fn an_emptied_list_of_servers_is_put_back() {
        assert!(has_server("## Germany\nServer = https://a/$repo/os/$arch\n") && has_server("  Server=https://b/"));
        assert!(!has_server("") && !has_server("## all of them off\n#Server = https://a/\n# Server = https://b/\nServers\n"));
        let dir = std::env::temp_dir().join(format!("adareva-sunucu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        put("mirrorlist", "Server = https://eski/\n");
        put("cachyos-mirrorlist", "Server = https://c/\n");
        put("cachyos-v3-mirrorlist", "#Server = https://kapali/\n");
        put("mirrorlist.pacnew", "#Server = https://a/\n");
        let had = server_lists(&dir);
        assert_eq!(had.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["cachyos-mirrorlist", "mirrorlist"]);
        put("mirrorlist", "#Server = https://yeni/\n");
        put("cachyos-mirrorlist", "Server = https://daha-hizli/\n");
        std::fs::set_permissions(dir.join("cachyos-mirrorlist"), std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(lists_back(&had), 1);
        assert_eq!((read("mirrorlist").as_str(), read("cachyos-mirrorlist").as_str()), ("Server = https://eski/\n", "Server = https://daha-hizli/\n"));
        assert_eq!(dir.join("cachyos-mirrorlist").metadata().unwrap().permissions().mode() & 0o777, 0o644);
        std::fs::remove_file(dir.join("mirrorlist")).unwrap();
        assert_eq!(lists_back(&had), 1, "one that is gone, too");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn programs_words_are_in_turkish_in_the_report() {
        let verify = "Verifying file database and EFI images in /boot...\n✓ /boot/EFI/limine/limine_x64.efi is signed\n‼ /boot/a/vmlinuz-linux-cachyos does not exist\n✗ /boot/EFI/Microsoft/Boot/bootmgfw.efi is not signed\n✗ /boot/b/vmlinuz is not signed\n";
        assert_eq!(signed_words(verify), "  /boot/EFI/limine/limine_x64.efi: imzalı\n  /boot/a/vmlinuz-linux-cachyos: böyle bir dosya artık yok (zararsız, eski kayıt)\n  /boot/EFI/Microsoft/Boot/bootmgfw.efi: Windows'un dosyası, Microsoft imzalı\n  /boot/b/vmlinuz: imzasız");
        assert_eq!(start_words("Startup finished in 9.1s (firmware) + 3.1s (loader) + 1.2s (kernel) + 41.200s (userspace) = 54.6s \ngraphical.target reached\n").unwrap(), "Son açılış 55 saniye sürdü: BIOS 9, önyükleyici 3, çekirdek 1 ve hizmetler 41.");
        assert_eq!(start_words("Bootup is not yet finished"), None);
        let fine = "UUID:             x\nStatus:           finished\nDuration:         0:02:31\nTotal to scrub:   97.77GiB\nRate:             663.04MiB/s\nError summary:    no errors found\n";
        assert_eq!(scrub_words(fine), "97.77GiB okundu, 0:02:31 sürdü, hata yok");
        let bad = "Status: finished\nTotal to scrub: 1GiB\nError summary:    csum=3\n  Corrected:      3\n";
        assert_eq!(scrub_words(bad), bad.trim());
    }

    #[test]
    fn a_start_ended_well_if_its_last_words_are_of_going_off() {
        let last = 1_798_067_569_316_252;
        assert!(went_off("1798067569.316241 vm systemd[1]: Stopping systemd-journal-flush.service - Flush Journal to Persistent Storage...\n", last));
        assert!(!went_off("1798063969.316241 vm systemd-journald[300]: Journal stopped\n", last));
        assert!(!went_off("", last));
    }

    #[test]
    fn a_point_to_go_back_to_comes_before_packages_change() {
        let names = |chosen: &[&str]| PLAN.iter().filter(|s| s.wanted(chosen)).map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(&["guncelle", "paket"]), ["Geri dönüş noktası", "Sistem güncellemesi", "Eski paket dosyaları"]);
        assert_eq!(names(&["paket", "trim"]), ["Eski paket dosyaları", "SSD bakımı (TRIM)"]);
        assert_eq!(names(&["geri-al"]), ["Ayarları geri alma"]);
    }

    #[test]
    fn full_disks_are_found_once_each() {
        let df = "Mounted on     Type          1B-blocks         Avail\n/              btrfs      240000000000   10000000000\n/home          btrfs      240000000000   10000000000\n/boot          vfat         1000000000      20000000\n/run/media/ada b/Depo ntfs3 1000000000000  700000000000\n";
        assert_eq!(full_disks(df), [("/".to_string(), 10_000_000_000, 240_000_000_000)]);
        assert_eq!(room_words(df), "  / (btrfs): 223,5 GB, 9,3 GB boş\n  /boot (vfat): 954 MB, 19 MB boş\n  /run/media/ada b/Depo (ntfs3): 931,3 GB, 651,9 GB boş");
        assert_eq!(btrfs_mounts("/dev/sda2[/@] / btrfs\n/dev/sda2[/@home] /home btrfs\n/dev/sdd1 /mnt/a\\x20b btrfs\n"), ["/", "/mnt/a b"]);
        assert_eq!(btrfs_mounts("/dev/sda2 / btrfs rw 0 0\n/dev/sda2 /home btrfs rw 0 0\nproc /proc proc rw 0 0\n/dev/sdc1 /run/media/ada/usb btrfs rw 0 0\n"), ["/"]);
    }

    #[test]
    fn disks_say_how_they_are() {
        let list = r#"{"blockdevices":[{"name":"sda","type":"disk","rm":false,"model":"KINGSTON SA400S37120G","size":120034123776},{"name":"zram0","type":"disk","rm":false,"model":null,"size":1},{"name":"sdc","type":"disk","rm":true,"model":"USB","size":1},{"name":"nvme0n1","type":"disk","rm":"0","model":"Samsung SSD 990 PRO 2TB ","size":1}]}"#;
        assert_eq!(disk_names(list), [("sda".into(), "KINGSTON SA400S37120G".into()), ("nvme0n1".into(), "Samsung SSD 990 PRO 2TB".to_string())]);
        let fine = json!({"smart_status": {"passed": true}, "temperature": {"current": 38}, "nvme_smart_health_information_log": {"percentage_used": 4, "media_errors": 0}});
        assert_eq!(smart_words(&fine), ("sağlam, 38 °C, %4 yıpranmış".to_string(), vec![]));
        let bad = json!({"smart_status": {"passed": false}, "ata_smart_attributes": {"table": [{"id": 5, "value": 100, "raw": {"value": 8}}, {"id": 231, "value": 6, "raw": {"value": 6}}, {"id": 194, "value": 60, "raw": {"value": 40}}]}});
        let (words, troubles) = smart_words(&bad);
        assert_eq!(words, "ARIZALI");
        assert_eq!(troubles.len(), 3);
        assert!(troubles[1].starts_with("8 bozuk bölüm") && troubles[2].contains("%6 kalmış"));
        assert_eq!(smart_words(&Value::Null).0, "sağlık kaydı okunamadı");
    }

    #[test]
    fn a_disk_is_read_through_calmly() {
        let show = "Label: none  uuid: 12ab-34\n\tTotal devices 2 FS bytes used 45.75GiB\n\tdevid    1 size 111.79GiB used 60.02GiB path /dev/sda2\n\tdevid    3 size 99.79GiB used 1.02GiB path /dev/nvme9n1p2\n\n";
        assert_eq!(devices(show), Some(("12ab-34".into(), vec![("1".into(), "/dev/sda2".into()), ("3".into(), "/dev/nvme9n1p2".into())])));
        assert_eq!(devices(""), None);
        let sys = std::env::temp_dir().join(format!("adareva-okuma-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        let put = |f: &str, t: &str| {
            let f = sys.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        };
        let read = |no: u8| std::fs::read_to_string(sys.join(format!("fs/btrfs/12ab-34/devinfo/{no}/scrub_speed_max"))).unwrap();
        put("devices/x/sda/queue/rotational", "1\n");
        std::fs::create_dir_all(sys.join("devices/x/sda/sda2")).unwrap();
        std::fs::create_dir_all(sys.join("class/block")).unwrap();
        std::os::unix::fs::symlink("../../devices/x/sda/sda2", sys.join("class/block/sda2")).unwrap();
        put("fs/btrfs/12ab-34/devinfo/1/scrub_speed_max", "0\n");
        put("fs/btrfs/12ab-34/devinfo/3/scrub_speed_max", "7000\n");
        let limits = Calm::set(&sys, show);
        assert_eq!((read(1), read(3)), ("104857600".into(), "7000\n".into()), "the user's own stays");
        drop(limits);
        assert_eq!((read(1), read(3)), ("0".into(), "7000\n".into()));
        std::fs::remove_dir_all(sys).unwrap();
    }

    #[test]
    fn btrfs_counters_and_scrubs_are_read() {
        let stats = "[/dev/sda2].write_io_errs    0\n[/dev/sda2].read_io_errs     0\n[/dev/sdb2].corruption_errs  3\n[/dev/sdb2].generation_errs  0\n";
        assert_eq!(btrfs_errors(stats), ["/dev/sdb2: 3 bozulma hatası"]);
        let status = |end: &str| format!("UUID:             1234\nScrub started:    Wed Dec 23 20:00:00 2026\nStatus:           finished\nDuration:         0:02:11\nTotal to scrub:   98.03GiB\nRate:             766.30MiB/s\nBytes scrubbed:   49.01GiB  (50.12%)\n{end}");
        assert_eq!(scrubbed(&status("")), Some(50));
        assert_eq!(scrub_result(&status("Error summary:    no errors found\n")), Scrub::Fine);
        assert_eq!(scrub_result(&status("Error summary:    csum=2\n  Corrected:      2\n  Uncorrectable:  0\n  Unverified:     0\n")), Scrub::Mended(2));
        assert_eq!(scrub_result(&status("Error summary:    csum=3\n  Corrected:      0\n  Uncorrectable:  3\n")), Scrub::Broken(3));
        assert_eq!(scrub_result("no stats available\n"), Scrub::Unknown);
        assert_eq!(unallocated("Overall:\n    Device size:\t\t\t   240000000000\n    Device unallocated:\t\t     1073741824\n"), Some(1 << 30));
        assert_eq!(trimmed("/home: 12.3 GiB (13207024640 bytes) trimmed on /dev/sda2\n/: 1 GiB (1000 bytes) trimmed on /dev/sda2\n"), 13207025640);
    }

    #[test]
    fn pacman_says_how_far_it_is() {
        let mut p = Pacman::default();
        assert_eq!(p.hear(" core downloading..."), Some((0, "Paket listesi alınıyor: core".into())));
        assert_eq!(p.hear("Packages (4) a-1  b-2  c-3  d-4"), Some((1, "4 paket güncellenecek".into())));
        assert_eq!(p.hear(" a-1-x86_64 downloading..."), Some((12, "İndiriliyor: a-1-x86_64".into())));
        assert_eq!(p.hear("( 1/4) checking keys"), None, "before anything was put in");
        for n in ["a", "b", "c"] {
            p.hear(&format!("upgrading {n}..."));
        }
        assert_eq!(p.hear("installing d..."), Some((92, "Kuruluyor: d".into())));
        assert_eq!(p.hear("( 5/10) Updating linux initcpios..."), Some((96, "Updating linux initcpios".into())));
        assert_eq!(p.hear(":: Processing package changes..."), None);
        let log = "[2026-12-23T20:00:00+0300] [PACMAN] Running 'pacman -Syu --noconfirm'\n[2026-12-23T20:01:00+0300] [ALPM] upgraded linux-cachyos (6.18.1-2 -> 6.18.2-1)\n[2026-12-23T20:01:00+0300] [ALPM] installed x (1-1)\n[2026-12-23T20:01:02+0300] [ALPM] upgraded bash (5.3-1 -> 5.3-2)\n";
        assert_eq!(changed_in(log), [("linux-cachyos".into(), "6.18.1-2".into(), "6.18.2-1".into()), ("bash".into(), "5.3-1".into(), "5.3-2".to_string())]);
        assert_eq!(notable(&changed_in(&log.replace("linux-cachyos", "zlib").replace("bash", "nvidia-utils"))), ["nvidia-utils", "zlib"]);
        assert_eq!(upgrade_advice("error: foo: signature from \"x\" is unknown trust").1, "anahtar");
        assert_eq!(upgrade_advice("error: failed to synchronize all databases (download library error)").1, "yansi");
        assert_eq!(upgrade_advice("error: no servers configured for repository: extra").1, "yansi");
        assert_eq!(upgrade_advice("error: Partition / too full: not enough free disk space").1, "yer-guncelle");
        assert_eq!(upgrade_advice("error: unresolvable package conflicts detected").1, "");
        assert_eq!(missing_files("bash: 120 total files, 0 missing files\nfoo: 12 total files, 3 missing files\nwarning: x: /etc/y (Permission denied)\nbar: 1 total files, 1 missing file\n"), [("foo".into(), 3), ("bar".to_string(), 1)]);
    }

    #[test]
    fn what_went_wrong_is_told_in_plain_words() {
        let j = "2026-12-20T10:00:00+0300 pc kernel: NVRM: Xid (PCI:0000:01:00): 13, pid=1, name=oyun\n2026-12-20T10:00:01+0300 pc kernel: NVRM: Xid (PCI:0000:01:00): 13, pid=1, name=oyun\n2026-12-20T11:00:00+0300 pc kernel: Out of memory: Killed process 812 (chrome) total-vm:1kB\n2026-12-20T12:00:00+0300 pc kernel: blk_update_request: I/O error, dev sdc, sector 1\n";
        let t = kernel_troubles(j, |_| 0);
        assert_eq!(t.len(), 3);
        assert!(t[0].text.contains("13 (2 kez)") && t[1].text.contains("chrome") && t[2].text.contains("sdc"), "{t:?}");
        let last = |s: &str| zaman::from_iso(s).unwrap();
        assert_eq!(t.iter().map(|t| (t.kind, t.last)).collect::<Vec<_>>(), [("xid", last("2026-12-20 10:00:01")), ("bellek", last("2026-12-20 11:00:00")), ("okuma", last("2026-12-20 12:00:00"))]);
        let t = kernel_troubles(j, |kind| match kind {
            "xid" => last("2026-12-20 10:00:00") + 1,
            "okuma" => last("2026-12-20 12:00:00") + 1,
            _ => 0,
        });
        assert!(t.len() == 2 && t[0].text.contains("13 (1 kez)") && t[1].kind == "bellek", "{t:?}");
        assert!(kernel_troubles("x NVRM: Xid (PCI:0000:01:00): 79, GPU has fallen off the bus.", |_| 0)[0].text.contains("bağlantı kopmuş"));
        assert!(kernel_troubles("", |_| 0).is_empty());
        let dumps = r#"[{"time":1766500000000000,"exe":"/usr/bin/plasmashell"},{"time":1766500100000000,"exe":"/usr/bin/plasmashell"},{"time":3,"exe":"/opt/a/b"},{"time":4,"exe":null}]"#;
        let all = crashed(dumps);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], Crashed { name: "plasmashell".into(), path: "/usr/bin/plasmashell".into(), times: 2, last: 1_766_500_100 });
        assert!(crashed("No coredumps found.").is_empty());
        assert_eq!(failed_units("● foo.service loaded failed failed Foo\nbar.mount loaded failed failed Bar\n"), ["foo.service", "bar.mount"]);
        assert!(leave_alone("sddm.service") && leave_alone("bar.mount") && !leave_alone("cups.service"));
    }

    #[test]
    fn times_versions_and_signatures_are_read() {
        assert_eq!((seconds("1min 2.500s"), seconds("812ms"), seconds("")), (62.5, 0.812, 0.0));
        let fw = r#"{"Devices":[{"Name":"System Firmware","Version":"1.2","Releases":[{"Version":"1.4"},{"Version":"1.3"}]},{"Name":"X"}]}"#;
        assert_eq!(firmware_news(fw), ["System Firmware (1.2 → 1.4)"]);
        let verify = "Verifying file database and EFI images in /boot...\n✓ /boot/EFI/limine/limine_x64.efi is signed\n✗ /boot/EFI/Microsoft/Boot/bootmgfw.efi is not signed\n";
        assert!(unsigned_in(verify).is_empty());
        assert_eq!(unsigned_in(&verify.replace('✓', "✗")), ["/boot/EFI/limine/limine_x64.efi"]);
        let more = "✗ /boot/EFI/BOOT/BOOTX64.EFI is not signed\n✗ /boot/5ba6/linux-cachyos/vmlinuz is not signed\n✗ /boot/memtest86+/memtest.efi is not signed\n✗ /boot/EFI/Microsoft/Boot/x.efi is not signed\n";
        assert_eq!(unsigned_in(more), ["/boot/EFI/BOOT/BOOTX64.EFI", "/boot/5ba6/linux-cachyos/vmlinuz"]);
    }

    #[test]
    fn the_first_value_of_a_setting_is_the_one_kept() {
        let w = super::super::isci::tests::a_work("ayar", &["guc"]);
        keep_old(&w, "guc", "balanced".into());
        keep_old(&w, "guc", "performance".into());
        keep_old(&w, "fare", json!({"Mouse": false}));
        let old = read_old(&old_values(&w));
        assert_eq!((old["guc"].as_str(), old.len()), (Some("balanced"), 2));
        let _ = std::fs::remove_dir_all(&w.base);
    }
}
