pub mod aur;
pub mod bak;
pub mod birlestir;
pub mod coz;
pub mod depo;
pub mod gecmis;
pub mod isci;
pub mod isler;
pub mod karantina;
pub mod kisi;
pub mod kos;
pub mod rapor;
pub mod saat;
pub mod silinen;
pub mod virus;
pub mod zaman;

use crate::{dil, t, tn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Reports,
    Cleaning,
    Repair,
    Settings,
    Updates,
    Trouble,
}

impl Group {
    pub const ALL: [Group; 6] = [Group::Reports, Group::Updates, Group::Cleaning, Group::Repair, Group::Settings, Group::Trouble];

    pub fn id(self) -> &'static str {
        match self {
            Group::Reports => "raporlar",
            Group::Cleaning => "temizlik",
            Group::Repair => "onarim",
            Group::Settings => "ayarlar",
            Group::Updates => "guncelleme",
            Group::Trouble => "sorun",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Group::Reports => t!("Raporlar"),
            Group::Cleaning => t!("Temizlik"),
            Group::Repair => t!("Onarım"),
            Group::Settings => t!("Oyun ve güç ayarları"),
            Group::Updates => t!("Güncelleme ve güvenlik"),
            Group::Trouble => t!("Sorun giderme"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Group::Reports => t!("Yalnız bakar, hiçbir şeyi değiştirmez"),
            Group::Cleaning => t!("Belgelerine, şifrelerine ve tarayıcı geçmişine dokunmaz"),
            Group::Repair => t!("Sistemin kendi onarım araçları"),
            Group::Settings => t!("Eski değerler saklanır, tek düğmeyle geri alınır"),
            Group::Updates => t!("Sistem ve uygulamalar"),
            Group::Trouble => t!("Yalnız o sorunu yaşıyorsan seç"),
        }
    }
}

pub struct Job {
    pub id: &'static str,
    pub group: Group,
    pub name: &'static str,
    pub about: &'static str,
    pub minutes: (u32, u32),
}

const fn job(id: &'static str, group: Group, name: &'static str, about: &'static str, minutes: (u32, u32)) -> Job {
    Job { id, group, name, about, minutes }
}

pub static JOBS: [Job; 36] = [
    job("saglik", Group::Reports, tn!("Sağlık raporu"), tn!("Diskler, hizmetler, ayar dosyaları, imzalar; yeni BIOS ya da AUR sürümü varsa yalnız haber verir"), (0, 2)),
    job("cokme", Group::Reports, tn!("Çökme analizi"), tn!("Kapanan programların, ekran kartı ve donanım hatalarının, ani kapanmaların izini arar"), (0, 1)),
    job("internet", Group::Reports, tn!("İnternet denetimi"), tn!("Modem, DNS ve web erişimi çalışıyor mu"), (0, 1)),
    job("guncelle", Group::Updates, tn!("Sistem güncellemesi"), tn!("Bütün paketler (pacman); varsa önce geri dönüş noktası alınır"), (2, 15)),
    job("flatpak", Group::Updates, tn!("Flatpak uygulamaları"), tn!("Flatpak ile kurulmuş uygulamaları günceller"), (0, 5)),
    job("virus", Group::Updates, tn!("Virüs taraması (hızlı)"), tn!("Çalışan programlar, açılışta başlayanlar, indirilenler, masaüstü ve geçici dosyalar; bulduğunu silmez, haber verir. ClamAV ile tarar: menüde görünmez, yalnız tararken çalışır"), (3, 20)),
    job("virus-tam", Group::Updates, tn!("Virüs taraması (bütün diskler)"), tn!("Bağlı disklerdeki bütün dosyalar. İşlemcinin en çok üçte birini kullanır, işlemci ısınınca yavaşlar; sürerken bilgisayarı kullanabilirsin (yaklaşık 1,5 GB bellek ister)"), (30, 300)),
    job("aur-denetim", Group::Updates, tn!("AUR paketlerinin denetimi"), tn!("Ele geçirilmiş, AUR'dan kaldırılmış ya da bakan kimsesi kalmamış paket kurulu mu"), (0, 1)),
    job("paket", Group::Cleaning, tn!("Eski paket dosyaları"), tn!("Her paketin son iki sürümü kalır; sorun çıkarsa eskisine dönülebilir"), (0, 1)),
    job("aur", Group::Cleaning, tn!("AUR derleme kalıntıları"), tn!("paru ve yay'ın derlerken bıraktığı dosyalar; kurulu programlar kalır"), (0, 1)),
    job("gunluk", Group::Cleaning, tn!("Sistem günlükleri ve çökme dökümleri"), tn!("Son 30 günün günlükleri kalır"), (0, 1)),
    job("tarayici", Group::Cleaning, tn!("Tarayıcı önbellekleri"), tn!("Şifreler, geçmiş ve açık sekmeler kalır; açık olan tarayıcı atlanır"), (0, 1)),
    job("uygulama", Group::Cleaning, tn!("Discord, Steam ve uygulama önbellekleri"), tn!("Oturumlar, ayarlar ve oyunlar kalır; açık olan atlanır"), (0, 1)),
    job("kucuk", Group::Cleaning, tn!("Dosya önizlemeleri"), tn!("Dolphin'in bir aydır bakılmayan küçük resimleri"), (0, 1)),
    job("flatpak-artik", Group::Cleaning, tn!("Kullanılmayan Flatpak parçaları"), tn!("Hiçbir uygulamanın artık istemediği çalışma ortamları"), (0, 1)),
    job("anlik", Group::Cleaning, tn!("Eski geri dönüş noktaları"), tn!("snapper'ın kendi sınırını aşan anlık görüntüler"), (0, 2)),
    job("sahipsiz", Group::Cleaning, tn!("Sahipsiz paketler"), tn!("Hiçbir programın artık istemediği paketleri kaldırır"), (0, 2)),
    job("cop", Group::Cleaning, tn!("Çöp kutusu"), tn!("İçindekiler kalıcı olarak silinir"), (0, 1)),
    job("hizmet", Group::Repair, tn!("Hizmetler ve saat"), tn!("Saat eşitlemesini açar, takılmış sistem hizmetlerini yeniden başlatır"), (0, 1)),
    job("dosya", Group::Repair, tn!("Paket dosyalarının denetimi"), tn!("Dosyası eksik kalmış paketi yeniden kurar"), (1, 4)),
    job("btrfs", Group::Repair, tn!("Disk denetimi (btrfs scrub)"), tn!("Diskteki her şeyi okuyup sağlamasını yapar; bu sırada bilgisayarı kullanabilirsin"), (2, 15)),
    job("trim", Group::Repair, tn!("SSD bakımı (TRIM)"), tn!("Silinmiş alanları SSD'ye bildirir, yazma hızı korunur"), (0, 2)),
    job("guc", Group::Settings, tn!("Performans güç profili"), tn!("İşlemci en hızlı tepkide kalır, biraz daha fazla elektrik harcar"), (0, 0)),
    job("fare", Group::Settings, tn!("Fare ivmesi kapalı"), tn!("Nişan alırken fare hep aynı mesafeyi gider"), (0, 0)),
    job("haftalik-trim", Group::Settings, tn!("Haftalık SSD bakımı açık"), tn!("TRIM haftada bir kendiliğinden yapılır"), (0, 0)),
    job("haftalik-paket", Group::Settings, tn!("Haftalık paket temizliği açık"), tn!("Eski paket dosyaları kendiliğinden birikmez"), (0, 0)),
    job("depo", Group::Trouble, tn!("Paket depolarını onar"), tn!("Depolar ya da sunucu listesi kaybolduysa; eski hâlini geri getirir"), (0, 1)),
    job("kilit", Group::Trouble, tn!("Takılı paket kilidini kaldır"), tn!("Güncelleme \"veritabanı kilitlenemedi\" diyorsa"), (0, 1)),
    job("anahtar", Group::Trouble, tn!("Paket imza anahtarlarını yenile"), tn!("Güncelleme \"imza geçersiz\" diyorsa"), (0, 2)),
    job("yansi", Group::Trouble, tn!("En hızlı indirme sunucularını seç"), tn!("Paketler yavaş iniyor ya da indirilemiyorsa"), (1, 5)),
    job("ag", Group::Trouble, tn!("Ağ bağlantısını yeniden başlat"), tn!("İnternet takıldıysa; bağlantı birkaç saniye kopar"), (0, 1)),
    job("golge", Group::Trouble, tn!("Gölgelendirici önbelleğini sıfırla"), tn!("Sürücü güncellemesinden sonra oyunlar takılıyorsa; ilk açılışları biraz uzar"), (0, 1)),
    job("kde", Group::Trouble, tn!("KDE önbelleklerini sıfırla"), tn!("Simgeler ya da menü bozuksa; oturumu kapatıp açınca tamamlanır"), (0, 1)),
    job("yazici", Group::Trouble, tn!("Yazıcı kuyruğunu temizle"), tn!("Takılan baskı işleri için"), (0, 1)),
    job("karantina-geri", Group::Trouble, tn!("Karantinadakileri geri koy"), tn!("Virüs taraması yanlış alarm verdiyse; dosyalar eski yerlerine döner"), (0, 1)),
    job("karantina-sil", Group::Trouble, tn!("Karantinayı boşalt"), tn!("İçindeki şüpheli dosyalar kalıcı olarak silinir"), (0, 1)),
];

pub const UNDO: &str = "geri-al";

pub fn job_of(id: &str) -> Option<&'static Job> {
    JOBS.iter().find(|j| j.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Full,
    Quick,
    Update,
    Repair,
    Settings,
    Virus,
    Reports,
}

impl Preset {
    pub const ALL: [Preset; 7] = [Preset::Full, Preset::Quick, Preset::Update, Preset::Repair, Preset::Settings, Preset::Virus, Preset::Reports];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Full => t!("Tam bakım"),
            Preset::Quick => t!("Hızlı temizlik"),
            Preset::Update => t!("Güncelleme"),
            Preset::Repair => t!("Sistem onarımı"),
            Preset::Settings => t!("Oyun ve güç ayarları"),
            Preset::Virus => t!("Virüs taraması"),
            Preset::Reports => t!("Yalnız raporlar"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Preset::Full => "bakim",
            Preset::Quick => "temizle",
            Preset::Update => "guncelle",
            Preset::Repair => "onarim",
            Preset::Settings => "oyun",
            Preset::Virus => "kalkan",
            Preset::Reports => "rapor",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Preset::Full => "tam-bakim",
            Preset::Quick => "hizli-temizlik",
            Preset::Update => "guncelleme",
            Preset::Repair => "sistem-onarimi",
            Preset::Settings => "oyun-ayarlari",
            Preset::Virus => "virus-taramasi",
            Preset::Reports => "saglik-raporu",
        }
    }

    pub fn has(self, job: &Job) -> bool {
        let never = matches!(job.id, "sahipsiz" | "cop" | "virus-tam" | "guc") || job.group == Group::Trouble;
        !never
            && match self {
                Preset::Full => job.group != Group::Settings,
                Preset::Quick => job.group == Group::Cleaning,
                Preset::Update => matches!(job.id, "guncelle" | "flatpak" | "paket"),
                Preset::Repair => job.group == Group::Repair,
                Preset::Settings => job.group == Group::Settings,
                Preset::Virus => matches!(job.id, "virus" | "aur-denetim"),
                Preset::Reports => job.group == Group::Reports,
            }
    }
}

pub fn name_of(slug: &str) -> &'static str {
    match slug {
        "geri-alma" => t!("Ayarları geri alma"),
        "sorun-giderme" => t!("Sorun giderme"),
        coz::SLUG => t!("Düzeltmeler"),
        _ => Preset::ALL.into_iter().find(|p| p.slug() == slug).map_or(t!("Seçilen işler"), Preset::name),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    #[default]
    On,
    Restart,
    Off,
}

impl End {
    pub const ALL: [End; 3] = [End::On, End::Restart, End::Off];

    pub fn id(self) -> &'static str {
        match self {
            End::On => "acik",
            End::Restart => "yeniden",
            End::Off => "kapat",
        }
    }

    pub fn from_id(id: &str) -> Option<End> {
        End::ALL.into_iter().find(|e| e.id() == id)
    }
}

pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    const K: f64 = 1024.0;
    match b {
        b if b >= K * K * K => format!("{:.1} GB", b / (K * K * K)).replace('.', if dil::turkish() { "," } else { "." }),
        b if b >= K * K => format!("{:.0} MB", b / (K * K)),
        b if b >= 1.0 => format!("{:.0} KB", (b / K).max(1.0)),
        _ => "0 KB".into(),
    }
}

pub fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => t!("{} ve {}", most.join(", "), last),
    }
}

pub fn some_of(names: &[String], most: usize, what: &str) -> String {
    if names.len() <= most + 1 { listed(names) } else { t!("{} ve {} {} daha", names[..most].join(", "), names.len() - most, what) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_job_is_known_once_and_can_be_done() {
        for (i, j) in JOBS.iter().enumerate() {
            assert!(!JOBS[..i].iter().any(|o| o.id == j.id), "{} twice", j.id);
            assert!(j.minutes.0 <= j.minutes.1);
            assert!(j.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'), "{}", j.id);
            assert_eq!(isler::PLAN.iter().filter(|s| s.jobs.contains(&j.id)).count(), 1, "{} is in one step", j.id);
        }
        assert!(isler::PLAN.iter().flat_map(|s| s.jobs).all(|id| *id == UNDO || coz::ONLY_HERE.contains(id) || job_of(id).is_some()));
        assert!(job_of(UNDO).is_none());
    }

    #[test]
    fn what_cant_be_taken_back_is_in_no_preset() {
        for p in Preset::ALL {
            let jobs: Vec<_> = JOBS.iter().filter(|j| p.has(j)).map(|j| j.id).collect();
            assert!(!jobs.is_empty(), "{}", p.name());
            for id in ["sahipsiz", "cop", "virus-tam", "depo", "kilit", "anahtar", "yansi", "ag", "golge", "kde", "yazici", "karantina-geri", "karantina-sil"] {
                assert!(!jobs.contains(&id), "{id} in {}", p.name());
            }
            assert_eq!(name_of(p.slug()), p.name());
        }
        assert_eq!(JOBS.iter().filter(|j| Preset::Full.has(j)).count(), JOBS.len() - 13 - JOBS.iter().filter(|j| j.group == Group::Settings).count());
        assert!(!Preset::Full.has(job_of("fare").unwrap()) && Preset::Settings.has(job_of("fare").unwrap()));
        assert_eq!((name_of("secilen-isler"), name_of("geri-alma")), ("Seçilen işler", "Ayarları geri alma"));
    }

    #[test]
    fn sizes_and_lists_read_well() {
        assert_eq!((size(0), size(300), size(5 << 20), size(3 << 30)), ("0 KB".into(), "1 KB".into(), "5 MB".into(), "3,0 GB".into()));
        let n = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(listed(&n(&["a"])), "a");
        assert_eq!(listed(&n(&["a", "b", "c"])), "a, b ve c");
        assert_eq!(some_of(&n(&["a", "b", "c", "d", "e"]), 2, "paket"), "a, b ve 3 paket daha");
        assert_eq!(some_of(&n(&["a", "b", "c"]), 2, "paket"), "a, b ve c");
        assert_eq!(End::from_id("kapat"), Some(End::Off));
        assert_eq!(End::from_id("sil"), None);
    }
}
