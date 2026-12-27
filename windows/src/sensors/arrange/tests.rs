use super::pick::{is_enough, missing, picks};
use super::scan::{Reading, Scan, Sensor, parse, written};
use super::*;

type Listed = &'static [(u32, u32, &'static str, &'static str, &'static [(&'static str, &'static str, &'static str, &'static str)])];

pub fn scan_of(all: Listed) -> Scan {
    let mut s = Scan { at: 1, ..Scan::default() };
    for (i, (id, instance, plain, shown, readings)) in all.iter().enumerate() {
        s.sensors.push(Sensor { id: *id, instance: *instance, plain: plain.to_string(), shown: shown.to_string() });
        for (key, plain, shown, unit) in *readings {
            s.readings.push(Reading { sensor: i, key: key.to_string(), plain: plain.to_string(), shown: shown.to_string(), unit: unit.to_string(), value: 41.0 });
        }
    }
    parse(&written(&s)).unwrap()
}

const INTEL: Listed = &[
    (0xF000_0301, 0, "System: Some Maker B760", "Sistem: Some Maker B760", &[("Other3", "Physical Memory Used", "Kullanılan Fiziksel Bellek", "MB"), ("Other5", "Page File Usage", "Sayfa Dosyası", "%")]),
    (0xF000_0300, 0, "CPU [#0]: Intel Core i5-14600K", "CPU [#0]: Intel Core i5-14600K", &[
        ("Clock0", "P-core 0 Clock (perf #1)", "P-core 0 Saati (perf #1)", "MHz"),
        ("Clock1", "P-core 1 Clock (perf #2)", "P-core 1 Saati (perf #2)", "MHz"),
        ("Clock6", "E-core 6 Clock", "E-core 6 Saati", "MHz"),
        ("Usage0", "Core 0 T0 Usage", "Çekirdek 0 T0 Kullanımı", "%"),
        ("Usage40", "Max CPU/Thread Usage", "Maksimum CPU/İş parçacığı Kullanımı", "%"),
        ("Usage41", "Total CPU Usage", "Toplam CPU Kullanımı", "%"),
    ]),
    (0xF000_0400, 0, "CPU [#0]: Intel Core i5-14600K: DTS", "CPU [#0]: Intel Core i5-14600K: DTS", &[
        ("Temp0", "P-core 0", "P-core 0", "°C"),
        ("Temp510", "CPU Package", "CPU Tümü", "°C"),
        ("Temp511", "Core Max", "Çekirdek Maksimum", "°C"),
        ("Other60", "Package/Ring Thermal Throttling", "Paket/Halka Termal Kısma", "Yes/No"),
        ("Other62", "Package/Ring Power Limit Exceeded", "Paket/Halka Güç Sınırı Aşıldı", "Yes/No"),
    ]),
    (0xF000_2A00, 0, "CPU [#0]: Intel Core i5-14600K: Enhanced", "CPU [#0]: Intel Core i5-14600K: Enhanced", &[("Temp0", "CPU Package", "CPU Tümü", "°C"), ("Power0", "CPU Package Power", "CPU Tüm Güç Tüketimi", "W"), ("Power1", "IA Cores Power", "IA Çekirdekler", "W")]),
    (0xF706_7980, 0, "Some Maker B760 (Nuvoton NCT6687D)", "Some Maker B760 (Nuvoton NCT6687D)", &[
        ("Temp12", "PCH", "PCH", "°C"),
        ("Volt0", "Vcore", "Vcore", "V"),
        ("Volt4", "+12V", "+12V", "V"),
        ("Volt9", "VTT", "VTT", "V"),
        ("Fan0", "Chassis1", "Şasi1", "RPM"),
        ("Fan1", "CPU", "CPU", "RPM"),
        ("Fan6", "AIO Pump", "AIO Pompa", "RPM"),
    ]),
    (0xF300_0005, 1, "DDR5 DIMM [#1] (BANK 0/Controller0-DIMM1)", "DDR5 DIMM [#1] (BANK 0/Controller0-DIMM1)", &[("Temp0", "SPD Hub Temperature", "SPD Hub Sıcaklık", "°C")]),
    (0xF000_0100, 0, "S.M.A.R.T.: Some Disk (XX) [C:]", "S.M.A.R.T.: Some Disk (XX) [C:]", &[("Temp0", "Drive Temperature", "Disk Sıcaklığı", "°C"), ("Usage0", "Drive Remaining Life", "Diskin Kalan Ömrü", "%"), ("Other0", "Drive Failure", "Disk Arızası", "Yes/No"), ("Other9", "Total Host Writes", "Toplam Yazma", "GB")]),
    (0xE000_2000, 0, "GPU [#0]: NVIDIA GeForce RTX 4070", "GPU [#0]: NVIDIA GeForce RTX 4070", &[("Temp0", "GPU Temperature", "GPU Sıcaklığı", "°C"), ("Power0", "GPU Power", "GPU Güç Tüketimi", "W"), ("Usage0", "GPU Core Load", "GPU Çekirdek Yükü", "%"), ("Fan0", "GPU Fan1", "GPU Fanlar1", "RPM"), ("Other0", "GPU Fan1", "GPU Fanlar1", "%")]),
    (0xF000_EA00, 3, "Network: Some Adapter", "Ağ: Some Adapter", &[("Other2", "Current DL rate", "Mevcut İndirme oranı", "KB/s"), ("Other3", "Current UP rate", "Mevcut Yükleme oranı", "KB/s")]),
    (0xF000_0EA0, 0, "Windows Hardware Errors (WHEA)", "Windows Hardware Errors (WHEA)", &[("Other0", "Total Errors", "Toplam Hata", "")]),
];

const AMD: Listed = &[
    (0xF000_0300, 0, "CPU [#0]: AMD Ryzen 5 7600", "CPU [#0]: AMD Ryzen 5 7600", &[("Clock0", "Core 0 Clock (perf #1/2)", "Kern 0 Takt (perf #1/2)", "MHz"), ("Usage24", "Total CPU Usage", "CPU-Gesamtauslastung", "%")]),
    (0xF000_2B00, 0, "CPU [#0]: AMD Ryzen 5 7600: Enhanced", "CPU [#0]: AMD Ryzen 5 7600: Erweitert", &[("Temp0", "CPU (Tctl/Tdie)", "CPU (Tctl/Tdie)", "°C"), ("Temp2", "CPU CCD1 (Tdie)", "CPU CCD1 (Tdie)", "°C"), ("Power3", "CPU PPT", "CPU-PPT", "W")]),
    (0xF718_8882, 0, "Some Maker B650 (ITE IT8689E)", "Some Maker B650 (ITE IT8689E)", &[("Fan0", "CPU", "CPU", "RPM"), ("Fan1", "System 1", "System 1", "RPM")]),
    (0xE000_4000, 0, "GPU [#0]: AMD Radeon RX 7700 XT", "GPU [#0]: AMD Radeon RX 7700 XT", &[("Temp0", "GPU Temperature", "GPU-Temperatur", "°C"), ("Temp1", "GPU Hot Spot Temperature", "GPU-Hotspot-Temperatur", "°C"), ("Usage0", "GPU Utilization", "GPU-Auslastung", "%"), ("Power1", "Total Board Power (TBP)", "Gesamtleistung (TBP)", "W")]),
];

fn keys_of(all: &[pick::Pick]) -> Vec<&str> {
    all.iter().map(|p| p.key.as_str()).collect()
}

#[test]
fn only_what_the_panel_shows_is_ticked() {
    let scan = scan_of(INTEL);
    assert!(is_enough(&scan) && !is_enough(&Scan::default()));
    let without = picks(&scan, false);
    let want = [
        r"F0000300_0\Clock0", r"F0000300_0\Clock6", r"F0000300_0\Usage40", r"F0000300_0\Usage41",
        r"F0000400_0\Temp510", r"F0000400_0\Temp511", r"F0000400_0\Other60", r"F0000400_0\Other62",
        r"F0002A00_0\Power0",
        r"F7067980_0\Temp12", r"F7067980_0\Volt0", r"F7067980_0\Volt4", r"F7067980_0\Fan0", r"F7067980_0\Fan1", r"F7067980_0\Fan6",
        r"F3000005_1\Temp0",
        r"E0002000_0\Temp0", r"E0002000_0\Power0", r"E0002000_0\Usage0", r"E0002000_0\Other0",
        r"F0000EA0_0\Other0",
        r"F0000FF0_0\Other0", r"F0000FF0_0\Other20",
    ];
    assert_eq!(keys_of(&without), want, "not the memory in use, the network or the disks: Windows tells those");
    let with = picks(&scan, true);
    let more: Vec<&str> = keys_of(&with).into_iter().filter(|k| !want.contains(k)).collect();
    assert_eq!(more, [r"F0000100_0\Temp0", r"F0000100_0\Usage0", r"F0000100_0\Other0"]);
    let gone = missing(&scan);
    assert!(gone.contains(&"gpu.v12") && gone.contains(&"mb.v5") && !gone.contains(&"cpu.temp") && !gone.contains(&"net.down") && !gone.contains(&"fps.rate"), "{gone:?}");
}

#[test]
fn it_works_in_a_language_adareva_doesnt_know() {
    let all = picks(&scan_of(AMD), false);
    assert_eq!(keys_of(&all)[..5], [r"F0000300_0\Clock0", r"F0000300_0\Usage24", r"F0002B00_0\Temp0", r"F0002B00_0\Temp2", r"F0002B00_0\Power3"]);
    assert!(keys_of(&all).contains(&r"E0004000_0\Power1") && keys_of(&all).contains(&r"F7188882_0\Fan1"));
    let line = all.iter().find(|p| p.key == r"E0004000_0\Usage0").unwrap();
    assert_eq!((line.shown.1.as_str(), line.plain.1.as_str()), ("GPU-Auslastung", "GPU Utilization"));
    let lines = vec![[&line.shown.0, &line.shown.1, &line.plain.0, &line.plain.1].map(String::as_str).join("\t"), "nonsense".to_string()];
    let names = read_names(&lines);
    assert_eq!((names.len(), names[&line.shown].1.as_str()), (1, "GPU Utilization"));
}

#[test]
fn why_it_failed_comes_through_as_a_number() {
    for (why, code) in WHYS {
        assert!(code > 1 && Why::of(why.code()) == why && !why.words().is_empty());
    }
    assert_eq!(Why::of(3), Why::Odd);
    assert_eq!(Step::ALL.map(|s| s.words().0), [0, 1, 2, 3, 4]);
}

#[test]
fn what_is_missing_in_hwinfo_is_told() {
    const AT: &str = r"Software\AdarevaDeneme-bosluk";
    let me = HKEY_CURRENT_USER;
    keys::remove(me, AT).unwrap();
    assert_eq!(gap_at(AT), Gap::NoTicks, "it has never run");
    let k = Key::make(me, AT).unwrap();
    k.set_number(desk::REPORTS, 1).unwrap();
    k.within(r"F0000400_0\Temp0").unwrap().set_number("Color", 1).unwrap();
    assert_eq!(gap_at(AT), Gap::NoTicks, "the first switch alone sends nothing");
    k.within(r"F0000400_0\Temp0").unwrap().set_number(desk::TICK, 1).unwrap();
    assert_eq!(gap_at(AT), Gap::Closed);
    k.set_number(desk::REPORTS, 0).unwrap();
    assert_eq!(gap_at(AT), Gap::Off);
    keys::remove(me, AT).unwrap();
}

#[test]
fn an_account_has_a_number() {
    assert!(own_sid().is_some_and(|s| desk::is_sid(&s)));
}

#[test]
#[ignore = "needs the stand-in in C:\\Program Files\\HWiNFO64"]
fn the_whole_way_with_a_stand_in() {
    let me = HKEY_CURRENT_USER;
    let exe = program().expect("the stand-in");
    let (dir, sid) = (exe.parent().unwrap().to_path_buf(), own_sid().unwrap());
    assert!(!std::fs::read(&exe).unwrap().windows(6).any(|w| w == b"REALiX"), "not the real one");
    let go = |how: &str| main(&[WORD, how, &sid, NO_DISKS].map(String::from));
    let start = |mode: &str| {
        let _ = std::fs::write(dir.join("sahte.txt"), mode);
        let _ = std::fs::remove_file(dir.join("sahte-gunluk.txt"));
    };
    let log = || std::fs::read_to_string(dir.join("sahte-gunluk.txt")).unwrap_or_default();
    let ini = || std::fs::read_to_string(dir.join("HWiNFO64.INI")).unwrap_or_default();
    let ticks = || {
        let k = Key::open(me, desk::THEIRS).unwrap();
        let mut all: Vec<(u32, String)> = Vec::new();
        for s in k.subkeys() {
            for r in Key::open(me, &format!(r"{}\{s}", desk::THEIRS)).unwrap().subkeys() {
                let key = Key::open(me, &format!(r"{}\{s}\{r}", desk::THEIRS)).unwrap();
                all.extend(key.number(desk::TICK).filter(|t| *t == 1).map(|_| (key.number("VSBidx").unwrap(), format!("{s}\\{r}"))));
            }
        }
        all.sort();
        all.into_iter().map(|(_, k)| k).collect::<Vec<_>>()
    };
    let quit = || {
        for id in hwinfo::processes() {
            let _ = std::process::Command::new("taskkill").args(["/F", "/PID", &id.to_string()]).status();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    };
    quit();
    keys::remove(me, r"Software\HWiNFO64").unwrap();
    keys::remove(me, OURS).unwrap();
    let _ = std::fs::remove_file(dir.join("HWiNFO64.INI.adareva"));
    const WAS: &str = "[Settings]\r\nTheme=1\r\nMinimalizeSensorsClose=1\r\n";
    std::fs::write(dir.join("HWiNFO64.INI"), WAS).unwrap();
    Key::make(me, desk::THEIRS).unwrap().set_number(desk::REPORTS, 1).unwrap();
    let odd = Key::make(me, &format!(r"{}\F000EA00_3\Other2", desk::THEIRS)).unwrap();
    odd.set_number(desk::TICK, 1).unwrap();
    odd.set_number("VSBidx", 0).unwrap();
    start("");
    std::process::Command::new(&exe).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(log().contains("740") && hwinfo::processes().is_empty(), "{}", log());
    open::by_command_line(&exe).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    quit();
    open::as_explorer(&exe).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert_eq!(log().matches("acildi").count(), 2, "{}", log());
    println!("önce: {:?}", hwinfo::read().iter().map(|e| e.label.clone()).collect::<Vec<_>>());

    assert_eq!(go(SET), 0, "{}", log());
    println!("{}\n{}", log(), ini());
    let want = [r"F0000300_0\Clock0", r"F0000300_0\Usage41", r"F0000400_0\Temp510", r"F0000400_0\Temp511", r"F0002A00_0\Power0", r"F7067980_0\Temp12", r"F7067980_0\Volt0", r"F7067980_0\Fan1", r"F7067980_0\Fan6", r"E0002000_0\Temp0", r"E0002000_0\Power0", r"F0000FF0_0\Other0", r"F0000FF0_0\Other20"];
    assert_eq!(ticks(), want);
    assert!(ini().contains("Theme=1") && ini().contains("SensorsOnly=1") && ini().contains("ShowWelcomeAndProgress=0") && ini().contains("MinimalizeSensorsClose=1") && !ini().contains("SensorsSM"), "{}", ini());
    hwinfo::learn_names();
    let now = hwinfo::read();
    assert_eq!((now.len(), now[2].label.as_str(), now[2].labels().last()), (11, "CPU Tümü", Some("CPU Package")));
    let f = found();
    assert_eq!((f.count, f.before, f.reason.as_str()), (11, true, ""));
    let said = Key::open(me, OURS).unwrap().texts("Log").join("\n");
    println!("{said}");
    assert!(said.contains("step 4") && said.contains("HWiNFO sends 11 of 11") && said.contains("Ok(())"));
    assert!(f.missing.contains(&"gpu.hot".to_string()) && !f.missing.contains(&"cpu.temp".to_string()));
    assert!(log().contains("SM=1 kucult=0 yalniz=1 karsilama=0 []") && log().contains("SM=0 kucult=1") && !log().contains("Pro"), "{}", log());

    let before = (ticks(), ini());
    start("soru");
    let begun = std::time::Instant::now();
    assert_eq!(go(SET), Why::Silent.code());
    println!("soru: {:?}\n{}", begun.elapsed(), log());
    assert_eq!((ticks(), ini()), before);
    assert!(!hwinfo::processes().is_empty());
    start("evet");
    let begun = std::time::Instant::now();
    assert_eq!(go(SET), Why::Silent.code());
    println!("evet mi: {:?} {}", begun.elapsed(), found().reason);
    assert!(begun.elapsed().as_secs() < 90 && found().reason == "“Shall it be so?”", "{}", found().reason);
    assert_eq!((ticks(), ini()), before);
    start("kutu");
    assert_eq!(go(SET), 0, "{}", log());
    let said = Key::open(me, OURS).unwrap().texts("Log").join("\n");
    println!("kutu: {}{said}", log());
    assert!(said.matches("HWiNFO says: Something to know.").count() == 2 && log().matches("kutu kapandi").count() == 2 && found().reason.is_empty(), "{said}");
    start("acilmaz");
    assert_eq!(go(SET), Why::Gone.code());
    println!("açılmaz: {}", log());
    assert!(log().matches("acilmadi").count() >= 2);
    assert_eq!((ticks(), ini()), before);
    start("");
    open::as_explorer(&exe).unwrap();
    start("vermez");
    assert_eq!(go(SET), Why::Nothing.code());
    assert_eq!((ticks(), ini()), before);
    start("inatci genel");
    assert_eq!(go(SET), 0, "{}", log());
    println!("inatçı: {}", log());

    start("");
    assert_eq!(go(BACK), 0);
    assert_eq!((ticks(), ini().as_str()), (vec![r"F000EA00_3\Other2".to_string()], WAS));
    assert!(found() == Found::default() && !dir.join("HWiNFO64.INI.adareva").exists() && !hwinfo::processes().is_empty());
    assert_eq!(go(BACK), Why::Odd.code(), "there is nothing to go back to");
    quit();
    keys::remove(me, r"Software\HWiNFO64").unwrap();
    let _ = keys::remove(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"Software\HWiNFO64");
}
