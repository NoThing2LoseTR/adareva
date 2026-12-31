use crate::i18n::{decimal, tr, trf};

pub mod disk;
pub mod facts;
pub mod gone;
pub mod guard;
mod guarded;
pub mod helper;
pub mod history;
pub mod mend;
pub mod panel;
pub mod run;
pub mod window;

#[derive(Clone, Debug)]
pub enum News {
    Facts,
    Run,
    Counting,
    Due,
    Disk,
    Ended { title: String, detail: String, trouble: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Reports,
    Cleaning,
    Repair,
    Settings,
    Safety,
    Trouble,
}

impl Group {
    pub const ALL: [Group; 6] = [Group::Reports, Group::Cleaning, Group::Repair, Group::Settings, Group::Safety, Group::Trouble];

    pub fn name(self) -> &'static str {
        tr(match self {
            Group::Reports => k!("Reports"),
            Group::Cleaning => k!("Clean-up"),
            Group::Repair => k!("Repair"),
            Group::Settings => k!("Game, power and privacy settings"),
            Group::Safety => k!("Updates and security"),
            Group::Trouble => k!("Troubleshooting"),
        })
    }

    pub fn about(self) -> &'static str {
        tr(match self {
            Group::Reports => k!("Only looks, changes nothing"),
            Group::Cleaning => k!("Leaves your documents, passwords and browser history alone"),
            Group::Repair => k!("Windows' own repair tools"),
            Group::Settings => k!("The old values are kept; one button puts them back"),
            Group::Safety => k!("The jobs that take longest"),
            Group::Trouble => k!("Choose one only if you have that problem"),
        })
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

pub static JOBS: [Job; 38] = [
    job("saglik", Group::Reports, k!("Health report"), k!("Disks, temperatures, memory, drivers, startup programs; a newer BIOS is only told of"), (1, 2)),
    job("cokme", Group::Reports, k!("Crash analysis"), k!("Looks for what may be behind blue screens, freezes and games that crash"), (1, 2)),
    job("internet", Group::Reports, k!("Internet check"), k!("Whether the router, DNS and the web work"), (0, 1)),
    job("gecici", Group::Cleaning, k!("Temporary files"), k!("Leaves alone what was used in the last 24 hours"), (1, 3)),
    job("tarayici", Group::Cleaning, k!("Browser caches"), k!("Passwords, history and open tabs stay; a browser that is open is skipped"), (0, 2)),
    job("cerez", Group::Cleaning, k!("Browser cookies"), k!("Signs you out of every site; you have to sign in again"), (0, 0)),
    job("baslatici", Group::Cleaning, k!("Game launcher and Discord caches"), k!("Sign-ins, settings and games stay; what is open is skipped"), (0, 1)),
    job("update-onbellek", Group::Cleaning, k!("Windows Update's download cache"), k!("Files left over from installed updates"), (0, 1)),
    job("disk", Group::Cleaning, k!("Disk Cleanup"), k!("Windows' own tool; leaves the Downloads folder alone"), (2, 10)),
    job("windows-old", Group::Cleaning, k!("The previous Windows (Windows.old)"), k!("Without it you can't go back to the earlier version of Windows"), (2, 10)),
    job("cop", Group::Cleaning, k!("Recycle Bin"), k!("What is in it is deleted for good"), (0, 1)),
    job("son", Group::Cleaning, k!("DNS and icon caches"), k!("For sites that don't open and icons that look wrong"), (0, 1)),
    job("hizmet", Group::Repair, k!("Windows services and clock"), k!("Turns update services back on that were turned off, and sets the clock"), (0, 1)),
    job("update", Group::Repair, k!("Windows Update check"), k!("Repairs it if the same error keeps coming back; else leaves it alone"), (1, 3)),
    job("dism", Group::Repair, k!("Windows image repair (DISM)"), k!("Fetches damaged parts of Windows anew from the internet"), (10, 20)),
    job("sfc", Group::Repair, k!("System file repair (SFC)"), k!("Replaces damaged system files with good ones"), (10, 15)),
    job("winsxs", Group::Repair, k!("Old update components"), k!("Deletes old versions that are no longer needed; frees space"), (5, 15)),
    job("chkdsk", Group::Repair, k!("Disk check (CHKDSK)"), k!("Checks the file system; you can use the PC meanwhile"), (2, 10)),
    job("disk-onar", Group::Repair, k!("Repair disk errors at the next start"), k!("If CHKDSK finds errors, they are repaired when the PC starts next"), (0, 0)),
    job("surucu", Group::Repair, k!("Drive optimisation"), k!("TRIM for an SSD; a hard disk is defragmented if it needs it"), (1, 15)),
    job("guc", Group::Settings, k!("Ultimate Performance power plan"), k!("The processor stays at its quickest; uses a little more electricity"), (0, 0)),
    job("kayit", Group::Settings, k!("No constant recording of games"), k!("It keeps the graphics card busy; recording by hand still works"), (0, 0)),
    job("hags", Group::Settings, k!("Hardware-accelerated GPU scheduling on"), k!("DLSS Frame Generation needs it; takes a restart"), (0, 0)),
    job("pencereli", Group::Settings, k!("Optimisations for windowed games on"), k!("Less delay in windowed and borderless games"), (0, 0)),
    job("fare", Group::Settings, k!("Mouse acceleration off"), k!("The same move of the mouse always goes the same distance"), (0, 0)),
    job("menu", Group::Settings, k!("Menus without delay"), k!("Right-click menus and submenus open at once; they look the same"), (0, 0)),
    job("hizli-baslangic", Group::Settings, k!("Fast Startup off"), k!("A disk shared with Linux may be damaged while it is on"), (0, 0)),
    job("oneriler", Group::Settings, k!("Ads, suggestions and telemetry off"), k!("Web results in Start's search too; Xbox and Game Pass aren't affected"), (0, 0)),
    job("depolama", Group::Settings, k!("Storage Sense on"), k!("Clears temporary files by itself once a month"), (0, 0)),
    job("dokum", Group::Settings, k!("Blue screen dumps on"), k!("So that the cause of a crash can be found afterwards"), (0, 0)),
    job("gorsel", Group::Settings, k!("Bring back transparency and animations"), k!("An earlier version of the maintenance tool had turned them off"), (0, 0)),
    job("programlar", Group::Safety, k!("Update programs (winget)"), k!("Quietly; a program may close for a moment while it is updated"), (2, 15)),
    job("virus", Group::Safety, k!("Virus scan (all disks)"), k!("Microsoft Defender's full scan, with the USB disks that are plugged in"), (60, 240)),
    job("update-sifirla", Group::Trouble, k!("Reset Windows Update"), k!("If updates keep failing; takes a restart"), (1, 3)),
    job("ag-sifirla", Group::Trouble, k!("Reset the network settings"), k!("If the internet won't come back; IP and DNS typed by hand and some VPN settings are deleted"), (0, 1)),
    job("golge", Group::Trouble, k!("Reset the shader cache"), k!("If games stutter after a driver update; close the games first"), (0, 2)),
    job("arama", Group::Trouble, k!("Rebuild the search index"), k!("If Start's search doesn't find things; some results may be missing for a few hours"), (0, 1)),
    job("yazici", Group::Trouble, k!("Clear the print queue"), k!("For print jobs that are stuck"), (0, 1)),
];

pub const UNDO: &str = "geri-al";

pub fn job_of(id: &str) -> Option<&'static Job> {
    JOBS.iter().find(|j| j.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Full,
    Quick,
    Repair,
    Settings,
    Virus,
    Reports,
}

impl Preset {
    pub const ALL: [Preset; 6] = [Preset::Full, Preset::Quick, Preset::Repair, Preset::Settings, Preset::Virus, Preset::Reports];

    pub fn name(self) -> &'static str {
        tr(match self {
            Preset::Full => k!("Full maintenance"),
            Preset::Quick => k!("Quick clean-up"),
            Preset::Repair => k!("System repair"),
            Preset::Settings => k!("Game and power settings"),
            Preset::Virus => k!("Virus scan"),
            Preset::Reports => k!("Reports only"),
        })
    }

    pub fn short(self) -> &'static str {
        tr(match self {
            Preset::Repair => k!("Repair"),
            Preset::Settings => k!("Settings"),
            Preset::Reports => k!("Reports"),
            other => return other.name(),
        })
    }

    pub fn glyph(self) -> char {
        match self {
            Preset::Full => '\u{E90F}',
            Preset::Quick => '\u{E74D}',
            Preset::Repair => '\u{E9F5}',
            Preset::Settings => '\u{E7FC}',
            Preset::Virus => '\u{EA18}',
            Preset::Reports => '\u{E9F9}',
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Preset::Full => "tam-bakim",
            Preset::Quick => "hizli-temizlik",
            Preset::Repair => "sistem-onarimi",
            Preset::Settings => "oyun-ayarlari",
            Preset::Virus => "virus-taramasi",
            Preset::Reports => "saglik-raporu",
        }
    }

    pub fn has(self, job: &Job) -> bool {
        let never = matches!(job.id, "cerez" | "cop" | "windows-old" | "guc") || job.group == Group::Trouble;
        !never
            && match self {
                Preset::Full => job.group != Group::Settings,
                Preset::Quick => job.group == Group::Cleaning,
                Preset::Repair => matches!(job.id, "hizmet" | "dism" | "sfc" | "winsxs" | "chkdsk" | "disk-onar" | "son"),
                Preset::Settings => job.group == Group::Settings || job.id == "surucu",
                Preset::Virus => job.id == "virus",
                Preset::Reports => job.group == Group::Reports,
            }
    }
}

pub fn name_of(slug: &str) -> &'static str {
    tr(match slug {
        "tam-bakim" => k!("Full maintenance"),
        "tek-tikla-bakim" => k!("One-click maintenance"),
        "hizli-temizlik" => k!("Quick clean-up"),
        "oyun-ayarlari" => k!("Game and power settings"),
        "performans-ayarlari" => k!("Performance settings"),
        "sistem-onarimi" => k!("System repair"),
        "virus-taramasi" => k!("Virus scan"),
        "saglik-raporu" => k!("Health report"),
        "cokme-analizi" => k!("Crash analysis"),
        "ag-onarimi" => k!("Network repair"),
        "update-onarimi" => k!("Windows Update repair"),
        "program-guncelleme" => k!("Program updates"),
        "geri-alma" => k!("Putting settings back"),
        "donanim-bilgisi" => k!("Hardware"),
        "araclar" => k!("More tools"),
        "sorun-giderme" => k!("Troubleshooting"),
        mend::SLUG => k!("Fixes"),
        _ => k!("Chosen jobs"),
    })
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

    pub fn name(self) -> &'static str {
        tr(match self {
            End::On => k!("Stay on"),
            End::Restart => k!("Restart if needed"),
            End::Off => k!("Shut down"),
        })
    }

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
        b if b >= K * K * K => format!("{} GB", decimal(b / (K * K * K), 1)),
        b if b >= K * K => format!("{:.0} MB", b / (K * K)),
        b if b >= 1.0 => format!("{:.0} KB", (b / K).max(1.0)),
        _ => "0 KB".into(),
    }
}

pub fn span(minutes: u64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, 0) => tr("under 1 min").into(),
        (0, m) => trf("{} min", &[&m]),
        (h, 0) => trf("{} h", &[&h]),
        (h, m) => trf("{} h {} min", &[&h, &m]),
    }
}

pub fn estimate(jobs: &[&Job]) -> String {
    let (mut least, mut most) = (0, 0);
    for j in jobs.iter().filter(|j| j.id != "virus") {
        least += j.minutes.0;
        most += j.minutes.1;
    }
    let scan = jobs.iter().any(|j| j.id == "virus");
    let round = |m: u32| if m > 10 { m.div_ceil(5) * 5 } else { m };
    let (least, most) = (round(least), round(most));
    let first = match (least, most) {
        (_, 0 | 1) => tr("under 1 min").to_string(),
        (0 | 1, m) => trf("at most {} min", &[&m]),
        (l, m) if m >= 120 => {
            let halves = m.div_ceil(30);
            trf("{} min – {} h", &[&l, &decimal(f64::from(halves) / 2.0, (halves % 2) as usize)])
        }
        (l, m) => trf("{} min", &[&format!("{l}–{m}")]),
    };
    match (scan, jobs.len()) {
        (true, 1) => tr("1–4 h, depending on how full the disks are").into(),
        (true, _) => trf("{}, and 1–4 h for the virus scan", &[&first]),
        _ => first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_job_has_its_own_name_and_the_script_knows_it() {
        let script = include_str!("bakim/adareva.ps1");
        for (i, j) in JOBS.iter().enumerate() {
            assert!(!JOBS[..i].iter().any(|o| o.id == j.id), "{} twice", j.id);
            assert!(script.contains(&format!("'{}'", j.id)), "adareva.ps1 doesn't know {}", j.id);
            assert!(j.minutes.0 <= j.minutes.1);
        }
        assert!(script.contains(&format!("'{UNDO}'")));
        assert!(job_of(UNDO).is_none());
        for part in script.split("AdarevaSecili '").skip(1) {
            let id = part.split('\'').next().unwrap();
            assert!(id == UNDO || job_of(id).is_some(), "{id} isn't in the window");
        }
    }

    #[test]
    fn what_cant_be_taken_back_is_in_no_preset() {
        for p in Preset::ALL {
            let jobs: Vec<_> = JOBS.iter().filter(|j| p.has(j)).map(|j| j.id).collect();
            assert!(!jobs.is_empty(), "{}", p.name());
            for id in ["cerez", "cop", "windows-old", "ag-sifirla", "update-sifirla", "golge", "arama", "yazici"] {
                assert!(!jobs.contains(&id), "{id} in {}", p.name());
            }
        }
        assert_eq!(JOBS.iter().filter(|j| Preset::Full.has(j)).count(), JOBS.len() - 8 - JOBS.iter().filter(|j| j.group == Group::Settings).count());
        assert!(!Preset::Full.has(job_of("fare").unwrap()) && Preset::Settings.has(job_of("fare").unwrap()));
        assert_eq!(JOBS.iter().filter(|j| Preset::Reports.has(j)).map(|j| j.id).collect::<Vec<_>>(), ["saglik", "cokme", "internet"]);
    }

    #[test]
    fn a_presets_folder_gives_its_name_back() {
        for p in Preset::ALL {
            assert_ne!(name_of(p.slug()), "Chosen jobs", "{}", p.slug());
        }
        assert_eq!(name_of("baska"), "Chosen jobs");
    }

    #[test]
    fn times_and_sizes_read_well() {
        let of = |ids: &[&str]| estimate(&ids.iter().map(|i| job_of(i).unwrap()).collect::<Vec<_>>());
        assert_eq!(of(&["menu"]), "under 1 min");
        assert_eq!(of(&["cop", "son"]), "at most 2 min");
        assert_eq!(of(&["dism", "sfc"]), "20–35 min");
        assert_eq!(of(&["dism", "sfc", "winsxs", "programlar", "surucu", "disk", "chkdsk", "virus"]), "35–100 min, and 1–4 h for the virus scan");
        let full: Vec<&Job> = JOBS.iter().filter(|j| Preset::Full.has(j)).collect();
        assert_eq!(estimate(&full), "40 min – 2 h, and 1–4 h for the virus scan");
        assert_eq!(of(&["virus"]), "1–4 h, depending on how full the disks are");
        assert_eq!(of(&["gecici", "virus"]), "at most 3 min, and 1–4 h for the virus scan");
        assert_eq!((size(0), size(300), size(5 << 20), size(3 << 30)), ("0 KB".into(), "1 KB".into(), "5 MB".into(), "3.0 GB".into()));
        assert_eq!((span(0), span(12), span(60), span(65)), ("under 1 min".into(), "12 min".into(), "1 h".into(), "1 h 5 min".into()));
        assert_eq!(End::from_id("kapat"), Some(End::Off));
        assert_eq!(End::from_id("sil"), None);
    }
}
