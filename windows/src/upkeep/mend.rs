use super::run::Line;
use super::window::TOOLS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Jobs(&'static [&'static str], &'static str),
    IfAsked(&'static [&'static str], &'static str),
    Open(&'static str, &'static str),
}

pub const SLUG: &str = "duzeltme";
const STORAGE: What = What::Open("ms-settings:storagesense", "");
const FAST_START: What = What::Jobs(&["hizli-baslangic"], k!("Fast Startup is turned off"));
const DEFENDER: What = What::Open("windowsdefender://threat", "");
const FIREWALL: What = What::Open("windowsdefender://network", "");
const PAGE_FILE: What = What::Open("SystemPropertiesPerformance.exe", "");

const SAID: [(&str, &str, What); 24] = [
    ("/spotfix", "/spotfix", What::Jobs(&["chkdsk", "disk-onar"], k!("The disk is checked again, and its repair planned for the next start"))),
    ("Hızlı Başlangıç açık", "Fast Startup is on", FAST_START),
    ("Hızlı Başlangıç'ı kapat", "Turn Fast Startup off", FAST_START),
    ("Oyun Modu kapalı", "Game Mode is off", What::Jobs(&["oyun-modu"], k!("Game Mode is turned on"))),
    ("sürekli oyun kaydı açık", "Constant recording of games in the background is on", What::Jobs(&["oyun-modu"], k!("Recording in the background is turned off; recording by hand still works"))),
    ("Mavi ekran döküm kaydını aç", "Turn blue screen dumps on", What::Jobs(&["dokum"], k!("Dumps are turned on, so that the cause of a crash can be found afterwards"))),
    ("Çökme analizi işini", "run Crash analysis", What::Jobs(&["cokme"], k!("The crash logs are read, and likely causes told"))),
    ("Programları güncelle işini", "run Update programs", What::Jobs(&["programlar"], k!("Open ones are closed, updated and opened again; save your work first"))),
    ("sürücüsünde yer az", "is low on space", CLEAN),
    ("Windows Update sıfırlama işini", "Troubleshooting > Reset Windows Update", What::IfAsked(&["update-sifirla"], k!("Windows Update is reset; a restart is needed afterwards"))),
    ("Ağ ayarlarını sıfırlama işini", "Troubleshooting > Reset the network settings", What::IfAsked(&["ag-sifirla"], k!("IP and DNS typed by hand are deleted too; a restart is needed afterwards"))),
    ("Bellek bütünlüğü kapalı", "Memory integrity is off", What::Open("windowsdefender://coreisolation", "")),
    ("Sanal bellek (sayfa dosyası) kapatılmış", "The paging file (virtual memory) is turned off", PAGE_FILE),
    ("SystemPropertiesPerformance", "SystemPropertiesPerformance", PAGE_FILE),
    ("Güvenlik Duvarı bazı ağ", "Windows Firewall is off for some", FIREWALL),
    ("Güvenlik duvarı ve ağ koruması", "Firewall & network protection", FIREWALL),
    ("antivirüs koruması bulunamadı", "No antivirus protection is on", DEFENDER),
    ("Virüs ve tehdit koruması", "Virus & threat protection", DEFENDER),
    ("Proxy bölümünden", "Network & internet > Proxy", What::Open("ms-settings:network-proxy", "")),
    ("en az %15-20 boş alan", "at least 15-20% free", STORAGE),
    ("Windows.old tamamen kaldırılamadı", "Windows.old couldn't be removed completely", STORAGE),
    ("Uygulama Yükleyicisi", "App Installer", What::Open("ms-windows-store://pdp/?ProductId=9NBLGGH4NNS1", "")),
    ("Ağ sıfırlama seçeneğini", "> Network reset", What::Open("ms-settings:network-advancedsettings", "")),
    ("Windows Update", "Windows Update", What::Open("ms-settings:windowsupdate", "")),
];
const CLEAN: What = What::Jobs(&["gecici", "tarayici", "baslatici", "update-onbellek", "disk"], k!("Temporary files, caches and old update files are deleted"));
const CLEANED: [&str; 2] = ["Geçici dosyalar", "Temporary files"];

pub fn of(text: &str, steps: &[String]) -> Option<What> {
    if let Some(t) = TOOLS.iter().find(|t| text.contains(&format!("Araçlar > {}", t.turkish)) || text.contains(&format!("Tools > {}", t.name))) {
        return Some(What::Open(t.what, t.args));
    }
    let what = SAID.iter().find(|(turkish, english, _)| text.contains(turkish) || text.contains(english)).map(|(.., w)| *w)?;
    if what == CLEAN && steps.iter().any(|s| CLEANED.contains(&s.as_str())) { Some(STORAGE) } else { Some(what) }
}

pub fn all<'a>(lines: impl IntoIterator<Item = &'a Line>, steps: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for l in lines {
        if let Some(What::Jobs(jobs, _)) = of(&l.text, steps) {
            for j in jobs {
                if !out.contains(j) {
                    out.push(j);
                }
            }
        }
    }
    out
}

pub fn still_open<'a>(lines: impl IntoIterator<Item = &'a Line>, steps: &[String], jobs: &[&str]) -> Vec<Line> {
    lines.into_iter().filter(|l| !matches!(of(&l.text, steps), Some(What::Jobs(needs, _) | What::IfAsked(needs, _)) if needs.iter().all(|j| jobs.contains(j)))).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::super::job_of;
    use super::*;

    fn words() -> Vec<(String, String)> {
        let bare = |s: &str| s[1..s.len() - 1].replace("''", "'");
        include_str!("bakim/ingilizce.tsv").lines().map(|l| l.split_once('\t').unwrap()).map(|(a, b)| (bare(a), bare(b))).collect()
    }

    #[test]
    fn the_tool_says_each_of_these_words_and_the_jobs_are_there() {
        let [tool, english] = [true, false].map(|turkish| super::super::helper::body(turkish).unwrap().replace("''", "'"));
        for (i, (part, other, what)) in SAID.iter().enumerate() {
            assert!(tool.contains(part), "the tool doesn't say {part}");
            assert!(english.contains(other), "the tool doesn't say {other}");
            assert!(!SAID[..i].iter().any(|(p, o, _)| part.contains(p) || other.contains(o)), "{part} is never reached");
            if let What::Jobs(jobs, about) | What::IfAsked(jobs, about) = what {
                assert!(!about.is_empty() && !about.ends_with('.'));
                for j in *jobs {
                    assert!(job_of(j).is_some_and(|j| !matches!(j.id, "cerez" | "cop" | "windows-old")), "{j}");
                }
            }
        }
        for name in tool.match_indices("Araçlar > ").map(|(i, m)| &tool[i + m.len()..]) {
            assert!(TOOLS.iter().any(|t| name.starts_with(t.turkish)), "no tool: {}", name.chars().take(40).collect::<String>());
        }
    }

    fn parts() -> Vec<&'static str> {
        let script = include_str!("bakim/adareva.ps1");
        let lists = script.split("Ne = @(").skip(1).chain(script.split("$AdarevaHep = @(").skip(1));
        lists.flat_map(|l| l[..l.find("')").unwrap()].split('\'').skip(1).step_by(2)).collect()
    }

    #[test]
    fn a_line_asks_for_the_same_in_both_languages() {
        for (turkish, english) in words().into_iter().filter(|(t, _)| !parts().contains(&t.as_str())) {
            assert_eq!(super::of(&turkish, &[]), super::of(&english, &[]), "{turkish}\n{english}");
            assert_eq!(super::of(&turkish, &["Geçici dosyalar".into()]), super::of(&english, &["Temporary files".into()]), "{english}");
        }
    }

    #[test]
    fn the_script_knows_its_lines_in_english_too() {
        let words = words();
        assert!(parts().len() > 40, "{}", parts().len());
        for part in parts() {
            let english = words.iter().find(|(t, _)| t == part).map_or(part, |(_, e)| e);
            for (t, e) in &words {
                assert_eq!(t.contains(part), e.contains(english), "{part} / {english}\n{t}\n{e}");
            }
        }
    }

    #[test]
    fn nothing_in_turkish_is_left_in_the_english_script() {
        let body = super::super::helper::body(false).unwrap();
        let turkish = |c: char| "çğıöşüÇĞİÖŞÜâÂ".contains(c);
        for line in body.lines() {
            let code = line.split(" #").next().unwrap().split("//").next().unwrap();
            let both = line.starts_with("$AdarevaBasliklar");
            assert!(both || line.trim_start().starts_with('#') || !code.contains(turkish), "{line}");
        }
    }

    #[test]
    fn a_line_leads_to_what_it_asks_for() {
        let of = |s: &str| super::of(s, &[]);
        assert_eq!(of("Hızlı Başlangıç'ı kapat (Bakım penceresindeki ayarlarda var)."), Some(FAST_START));
        assert_eq!(of("Ekran 1: … 160 Hz seç; oyunlar çok daha akıcı görünür (Bakım penceresinde Araçlar > Yenileme hızı)."), Some(What::Open("ms-settings:display-advanced", "")));
        assert!(matches!(of("Ayarlar > Windows Update bölümünden güncellemeleri denetle; hata alırsan Bakım penceresinde Sorun giderme > Windows Update sıfırlama işini çalıştır."), Some(What::IfAsked(..))));
        assert_eq!(of("Windows Update'te 3 önemli güncelleme yüklenmeyi bekliyor: Ayarlar > Windows Update > Güncelleştirmeleri denetle."), Some(What::Open("ms-settings:windowsupdate", "")));
        assert_eq!(of("Son 7 günde 2 mavi ekran (sistem çökmesi) yaşanmış."), None);
        let full = "C: sürücüsünde yer az: 12 GB boş (%6).";
        assert!(matches!(of(full), Some(What::Jobs(..))));
        assert_eq!(super::of(full, &["Sağlık raporu".into(), "Geçici dosyalar".into()]), Some(STORAGE), "cleaned already");
    }

    #[test]
    fn all_of_them_are_done_at_once_and_the_rest_stays() {
        let lines = ["Hızlı Başlangıç açık: risk", "Hızlı Başlangıç'ı kapat", "Oyun Modu kapalı.", "Sorun giderme > Ağ ayarlarını sıfırlama işini çalıştır.", "Tek RAM modülü takılı."].map(|t| Line { text: t.into(), ..Line::default() });
        assert_eq!(all(&lines, &[]), ["hizli-baslangic", "oyun-modu"]);
        assert_eq!(still_open(&lines, &[], &["hizli-baslangic", "oyun-modu"]), lines[3..]);
        assert_eq!(still_open(&lines, &[], &["ag-sifirla"]).len(), 4);
    }
}
