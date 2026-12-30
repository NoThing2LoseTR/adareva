use std::path::PathBuf;

use crate::{brand, dil};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub port: u16,
    pub wifi: bool,
    pub usb: bool,
    pub fans: Vec<usize>,
    pub updates: bool,
    pub heat: bool,
    pub ask_saver: bool,
    pub past: PastTime,
    pub language: dil::Choice,
    pub own: Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PastTime {
    Off,
    OneWeek,
    ThreeMonths,
    OneYear,
    TwoYears,
    Forever,
}

impl PastTime {
    pub const ALL: [PastTime; 6] = [PastTime::Off, PastTime::OneWeek, PastTime::ThreeMonths, PastTime::OneYear, PastTime::TwoYears, PastTime::Forever];

    pub fn name(self) -> &'static str {
        self.names().1
    }

    fn names(self) -> (&'static str, &'static str) {
        match self {
            PastTime::Off => ("kapalı", "off"),
            PastTime::OneWeek => ("1 hafta", "1 week"),
            PastTime::ThreeMonths => ("3 ay", "3 months"),
            PastTime::OneYear => ("1 yıl", "1 year"),
            PastTime::TwoYears => ("2 yıl", "2 years"),
            PastTime::Forever => ("süresiz", "forever"),
        }
    }

    pub fn from_name(name: &str) -> Option<PastTime> {
        let name = name.trim().to_lowercase();
        PastTime::ALL.into_iter().find(|p| p.names().0 == name || p.names().1 == name).or_else(|| (yes(&name) == Some(false)).then_some(PastTime::Off))
    }

    pub const fn days(self) -> Option<i64> {
        match self {
            PastTime::Off => None,
            PastTime::OneWeek => Some(7),
            PastTime::ThreeMonths => Some(92),
            PastTime::OneYear => Some(366),
            PastTime::TwoYears => Some(731),
            PastTime::Forever => Some(i64::MAX),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub names: Vec<(String, String)>,
    pub psu: u32,
    pub cpu_max: u32,
    pub gpu_max: u32,
    pub light: Option<[u32; 2]>,
    pub ram: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { port: 8642, wifi: brand::ALL_ON, usb: brand::ALL_ON, fans: Vec::new(), updates: true, heat: true, ask_saver: true, past: PastTime::OneYear, language: dil::Choice::Auto, own: Own::default() }
    }
}

const DEFAULT_FILE: &str = "# Adareva: telefon sensör paneli
# Değiştirdikten sonra: systemctl --user restart adareva-sensors

# Panelin adresi: http://localhost:8642 (USB'deki telefon da buradan açar)
port = 8642
# Evdeki ağdaki cihazlar da açabilsin mi (Wi-Fi ile): evet / hayır
wifi = evet
# USB'ye takılı telefonda panel kendiliğinden açılsın mı: evet / hayır
usb = evet
# Günde bir yeni sürüm aransın mı (yayınları olan kopyalarda): evet / hayır
guncelleme = evet
# İşlemci ya da ekran kartı kırmızı sınırda kalınca haber verilsin mi: evet / hayır
isi_uyarisi = evet
# Dizüstü fişten çıkınca Ekonomi modu sorulsun mu: evet / hayır
pilde_sor = evet
# Bilgisayarı neyin yorduğu ne kadar saklansın (Görev Yöneticisi'nin Geçmiş penceresi için; bu bilgisayardan çıkmaz):
# kapalı / 1 hafta / 3 ay / 1 yıl / 2 yıl / süresiz
gecmis = 1 yıl

# Bundan sonrası isteğe bağlı; başındaki # kaldırılınca geçerli olur.
# Gösterilecek fanlar, anakart yongasının girişleriyle (fanN): ilki pompa, ikincisi işlemcinin fanı,
# sonrakiler kasanınkiler. Yazılmazsa dönen fanların hepsi gösterilir.
# fanlar = 7, 2, 1, 3
# Kendi adlarınız, her biri bir satır: fan girişi, diskin modeli ya da dimm1 : ad
# ad = fan1 : Arka fan
# Güç kaynağı; işlemcinin ve ekran kartının en çok çekeceği güç (W)
# guc = 750
# islemci = 250
# ekran = 300
# Oyunda ışığın sarı ve kırmızı olduğu işlemci sıcaklığı (°C); belleğin hızı
# isik = 70, 85
# bellek = 6000 MT/s
";

const DEFAULT_FILE_EN: &str = "# Adareva: the phone's sensor panel
# After a change: systemctl --user restart adareva-sensors

# The panel's address: http://localhost:8642 (a phone on USB opens it there too)
port = 8642
# Whether devices on the home network may open it too, with a code (Wi-Fi): yes / no
wifi = yes
# Whether the panel opens by itself on a phone plugged in by USB: yes / no
usb = yes
# Whether to look for a new version once a day (copies that have releases): yes / no
updates = yes
# Whether to say when the processor or the graphics card stays over its red limit: yes / no
heat_warning = yes
# Whether to ask for the Saver mode when a laptop leaves its charger: yes / no
ask_on_battery = yes
# How long to keep what the PC was busy with (for the Task Manager's History window; it stays on this PC):
# off / 1 week / 3 months / 1 year / 2 years / forever
history = 1 year

# The rest is optional; it counts once the # in front is taken away.
# The fans to show, by the board chip's inputs (fanN): first the pump, second the processor's,
# then the case's. Without it every fan that turns is shown.
# fans = 7, 2, 1, 3
# Names of your own, a line for each: a fan's input, a disk's model or dimm1 : name
# name = fan1 : Rear fan
# The power supply; the most the processor and the graphics card may draw (W)
# psu = 750
# cpu = 250
# gpu = 300
# The processor's °C at which the light turns yellow and red in a game; the memory's speed
# light = 70, 85
# ram = 6000 MT/s
";

const KEYS: [(&str, &str); 12] =
    [("guncelleme", "updates"), ("isi_uyarisi", "heat_warning"), ("pilde_sor", "ask_on_battery"), ("gecmis", "history"), ("dil", "language"), ("ad", "name"), ("guc", "psu"), ("islemci", "cpu"), ("ekran", "gpu"), ("isik", "light"), ("bellek", "ram"), ("fanlar", "fans")];

fn in_english(text: &str) -> bool {
    text.contains("\n# After a change:")
}

fn default_file() -> String {
    let (file, yes, no) = if dil::turkish() { (DEFAULT_FILE, "evet", "hayır") } else { (DEFAULT_FILE_EN, "yes", "no") };
    if brand::ALL_ON {
        return file.into();
    }
    ["wifi", "usb"].iter().fold(file.to_string(), |f, k| f.replace(&format!("\n{k} = {yes}"), &format!("\n{k} = {no}")))
}

pub fn file() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("."));
    base.join("adareva").join("sensors.conf")
}

pub fn yes(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "evet" | "yes" | "true" | "1" | "açık" | "acik" => Some(true),
        "hayır" | "hayir" | "no" | "false" | "0" | "kapalı" | "kapali" => Some(false),
        _ => None,
    }
}

fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim()))
}

pub fn parse(text: &str) -> Config {
    let mut c = Config::default();
    let numbers = |v: &str| v.split(',').filter_map(|v| v.trim().trim_start_matches("fan").parse::<usize>().ok()).collect::<Vec<_>>();
    for (key, value) in pairs(text) {
        match key {
            "port" => c.port = value.parse().unwrap_or(c.port),
            "wifi" => c.wifi = yes(value).unwrap_or(c.wifi),
            "usb" => c.usb = yes(value).unwrap_or(c.usb),
            "fanlar" | "fans" => c.fans = numbers(value).into_iter().filter(|n| (1..=16).contains(n)).collect(),
            "guncelleme" | "updates" => c.updates = yes(value).unwrap_or(c.updates),
            "isi_uyarisi" | "heat_warning" => c.heat = yes(value).unwrap_or(c.heat),
            "pilde_sor" | "ask_on_battery" => c.ask_saver = yes(value).unwrap_or(c.ask_saver),
            "gecmis" | "history" => c.past = PastTime::from_name(value).unwrap_or(PastTime::Forever),
            "dil" | "language" => c.language = dil::Choice::from_name(value).unwrap_or(c.language),
            "ad" | "name" => {
                if let Some((of, name)) = value.split_once(" : ").or_else(|| value.split_once(':'))
                    && !of.trim().is_empty()
                {
                    c.own.names.push((of.trim().to_string(), name.trim().to_string()));
                }
            }
            "guc" | "psu" => c.own.psu = value.parse().unwrap_or(0),
            "islemci" | "cpu" => c.own.cpu_max = value.parse().unwrap_or(0),
            "ekran" | "gpu" => c.own.gpu_max = value.parse().unwrap_or(0),
            "isik" | "light" => c.own.light = <[usize; 2]>::try_from(numbers(value)).ok().map(|[a, b]| [a as u32, b as u32]),
            "bellek" | "ram" => c.own.ram = value.to_string(),
            _ => {}
        }
    }
    c
}

pub fn render(text: &str, c: &Config) -> String {
    let english = in_english(text);
    let yes_no = |b: bool| match (english, b) {
        (false, true) => "evet",
        (false, false) => "hayır",
        (true, true) => "yes",
        (true, false) => "no",
    };
    let both = |key: &str| KEYS.iter().find(|(tr, _)| *tr == key).copied();
    let called = |key: &'static str| both(key).map_or(key, |(tr, en)| if english { en } else { tr });
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let key_of = |l: &str| (!l.trim_start().starts_with('#')).then(|| l.split_once('=').map(|(k, _)| k.trim().to_string())).flatten();
    let usual = Config::default();
    let set = [("port", c.port.to_string(), true), ("wifi", yes_no(c.wifi).to_string(), true), ("usb", yes_no(c.usb).to_string(), true)];
    let watts = |w: u32| w.to_string();
    let light = c.own.light.map(|[a, b]| format!("{a}, {b}"));
    let more = [
        ("guncelleme", yes_no(c.updates).to_string(), c.updates != usual.updates),
        ("isi_uyarisi", yes_no(c.heat).to_string(), c.heat != usual.heat),
        ("pilde_sor", yes_no(c.ask_saver).to_string(), c.ask_saver != usual.ask_saver),
        ("gecmis", if english { c.past.names().1 } else { c.past.names().0 }.to_string(), c.past != usual.past),
        ("dil", c.language.name().to_string(), c.language != usual.language),
        ("guc", watts(c.own.psu), c.own.psu > 0),
        ("islemci", watts(c.own.cpu_max), c.own.cpu_max > 0),
        ("ekran", watts(c.own.gpu_max), c.own.gpu_max > 0),
        ("bellek", c.own.ram.clone(), !c.own.ram.is_empty()),
        ("isik", light.clone().unwrap_or_default(), light.is_some()),
    ];
    for (key, value, always) in set.into_iter().chain(more) {
        let names = both(key).unwrap_or((key, key));
        let gone = !always && matches!(key, "guc" | "islemci" | "ekran" | "bellek" | "isik");
        match lines.iter().position(|l| key_of(l).is_some_and(|k| k == names.0 || k == names.1)) {
            Some(i) if gone => {
                lines.remove(i);
            }
            Some(i) => lines[i] = format!("{} = {value}", key_of(&lines[i]).unwrap_or_default()),
            None if always => {
                let line = format!("{} = {value}", called(key));
                let example = format!("# {} = ", called(key));
                let at = lines.iter().position(|l| l.starts_with(&example)).map_or(lines.len(), |i| i + 1);
                lines.insert(at, line);
            }
            None => {}
        }
    }
    if parse(text).own.names != c.own.names {
        let names = c.own.names.iter().map(|(of, name)| format!("{} = {of} : {name}", called("ad")).trim_end().to_string()).collect::<Vec<_>>();
        let is_name = |l: &str| matches!(key_of(l).as_deref(), Some("ad" | "name"));
        let at = lines.iter().position(|l| is_name(l)).or_else(|| lines.iter().position(|l| l.starts_with(&format!("# {} = ", called("ad")))).map(|i| i + 1)).unwrap_or(lines.len());
        let mut kept: Vec<String> = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if i == at {
                kept.extend(names.iter().cloned());
            }
            if !is_name(l) {
                kept.push(l.clone());
            }
        }
        if at >= lines.len() {
            kept.extend(names);
        }
        lines = kept;
    }
    lines.join("\n") + "\n"
}

pub fn save(c: &Config) -> std::io::Result<()> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| default_file());
    let tmp = path.with_extension("conf.yeni");
    std::fs::write(&tmp, render(&text, c))?;
    std::fs::rename(&tmp, &path)
}

pub fn load() -> Config {
    let path = file();
    match std::fs::read_to_string(&path) {
        Ok(t) => parse(&t),
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, default_file());
            Config::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn the_default_file_reads_as_the_defaults() {
        assert_eq!(parse(&default_file()), Config::default());
        let c = parse(&default_file().replace("# ", ""));
        assert_eq!((c.fans, c.own.names), (vec![7, 2, 1, 3], named(&[("fan1", "Arka fan")])));
        assert_eq!((c.own.psu, c.own.cpu_max, c.own.gpu_max, c.own.light, c.own.ram.as_str()), (750, 250, 300, Some([70, 85]), "6000 MT/s"));
    }

    #[test]
    fn written_settings_read_back_the_same() {
        let c = Config { port: 9000, wifi: false, updates: false, own: Own { names: named(&[("fan2", "Radyatör"), ("990 PRO", "D: Oyunlar")]), ..Own::default() }, ..Config::default() };
        let text = render(&default_file(), &c);
        assert_eq!(parse(&text), c);
        assert!(text.contains("# Kendi adlarınız") && text.contains("ad = 990 PRO : D: Oyunlar"), "the explanations stay");
        assert_eq!(render(&default_file(), &Config::default()), default_file());
        let by_hand = "port = 8642\nwifi = evet\nusb = evet\nfanlar = 7, 2\nad = fan2 : Eski\nguc = 750\n";
        let c = Config { own: Own { names: named(&[("fan7", "Pompa")]), ..parse(by_hand).own }, ..parse(by_hand) };
        assert_eq!(render(by_hand, &c), "port = 8642\nwifi = evet\nusb = evet\nfanlar = 7, 2\nad = fan7 : Pompa\nguc = 750\n");
        let c = Config { own: Own { names: Vec::new(), ..c.own.clone() }, ..c };
        assert!(!render(by_hand, &c).contains("ad ="));
        let c = Config { own: Own { names: named(&[("fan7", ""), ("fan2", "Arka")]), ..c.own.clone() }, ..c };
        assert!(render(by_hand, &c).contains("ad = fan7 :\nad = fan2 : Arka\n"));
        assert_eq!(parse(&render(by_hand, &c)), c);
    }

    #[test]
    fn the_limits_and_the_language_are_written_beside_their_examples() {
        let c = Config { language: dil::Choice::English, own: Own { psu: 850, ram: "6400 MT/s".into(), light: Some([60, 75]), ..Own::default() }, ..Config::default() };
        let text = render(&default_file(), &c);
        assert_eq!(parse(&text), c);
        assert!(text.contains("# guc = 750\nguc = 850\n") && text.contains("# isik = 70, 85\nisik = 60, 75\n") && text.contains("dil = en\n"));
        assert!(text.contains("# bellek = 6000 MT/s\nbellek = 6400 MT/s\n"));
        assert_eq!(render(&text, &Config { own: Own::default(), language: dil::Choice::Auto, ..c }).replace("dil = otomatik\n", ""), default_file());
    }

    #[test]
    fn an_english_file_stays_english() {
        let plain = |f: &str| parse(&f.replace("# ", ""));
        let (tr, en) = (plain(DEFAULT_FILE), plain(DEFAULT_FILE_EN));
        assert_eq!(Config { own: Own { names: Vec::new(), ..tr.own.clone() }, ..tr }, Config { own: Own { names: Vec::new(), ..en.own.clone() }, ..en.clone() });
        assert_eq!(en.own.names, named(&[("fan1", "Rear fan")]));
        assert!(in_english(DEFAULT_FILE_EN) && !in_english(DEFAULT_FILE));
        let c = Config { wifi: false, updates: false, language: dil::Choice::Turkish, own: Own { psu: 850, light: Some([60, 75]), names: named(&[("fan2", "Radiator")]), ..Own::default() }, ..Config::default() };
        let text = render(DEFAULT_FILE_EN, &c);
        assert_eq!(parse(&text), c);
        for line in ["wifi = no\n", "updates = no\n", "# psu = 750\npsu = 850\n", "# light = 70, 85\nlight = 60, 75\n", "# name = fan1 : Rear fan\nname = fan2 : Radiator\n", "language = tr\n"] {
            assert!(text.contains(line), "{line} in {text}");
        }
    }

    #[test]
    fn how_long_the_past_is_kept_reads_both_ways() {
        for p in PastTime::ALL {
            let c = Config { past: p, ..Config::default() };
            for file in [DEFAULT_FILE, DEFAULT_FILE_EN, "port = 8642\n"] {
                assert_eq!(parse(&render(file, &c)).past, p, "{file}");
            }
            assert_eq!(PastTime::from_name(p.name()), Some(p));
        }
        assert!(render(DEFAULT_FILE, &Config { past: PastTime::Off, ..Config::default() }).contains("\ngecmis = kapalı\n"));
        assert!(render(DEFAULT_FILE_EN, &Config { past: PastTime::Forever, ..Config::default() }).contains("\nhistory = forever\n"));
        assert_eq!((parse("port = 8642\n").past, parse("gecmis = hayır\n").past, parse("gecmis = 10 yıl\n").past), (PastTime::OneYear, PastTime::Off, PastTime::Forever));
    }

    #[test]
    fn settings_read_in_turkish_or_english() {
        let c = parse("port = 9000\nwifi = hayır\nusb = yes\nfanlar = 1,fan2, 99\nname = dimm1:A2\nbozuk satır\n");
        assert_eq!((c.port, c.wifi, c.usb, c.fans, c.own.names), (9000, false, true, vec![1, 2], named(&[("dimm1", "A2")])));
    }
}
