use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Value, json};

use super::isci::State;
use super::zaman::{self, DAY};
use crate::{log, media};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub name: String,
    pub at: i64,
    pub job: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    State,
    EachTime,
    Record(&'static str, i64),
}

pub fn about(text: &str, advice: bool, job: &str, kind: Kind) -> About {
    let (name, at) = match kind {
        Kind::Record(name, at) => (name.to_string(), at),
        Kind::State if matches!(job, "saglik" | "cokme" | "aur-denetim") => (if advice { without_numbers(text) } else { text.to_string() }, 0),
        _ => (String::new(), 0),
    };
    About { name, at, job: job.into() }
}

fn without_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if !c.is_ascii_digit() {
            out.push(c);
            continue;
        }
        out.push('#');
        while let Some(&n) = rest.peek() {
            let more = matches!(n, '.' | ',' | ':') && rest.clone().nth(1).is_some_and(|d| d.is_ascii_digit());
            if !n.is_ascii_digit() && !more {
                break;
            }
            rest.next();
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gone {
    lines: Vec<About>,
    cut: Cut,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    pub report: String,
    pub texts: Vec<String>,
    pub left: (u32, u32),
}

const RECORDS: i64 = 40 * DAY;

impl Gone {
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn hides(&self, a: &About) -> bool {
        !a.name.is_empty() && self.lines.iter().any(|l| l.name == a.name && a.at <= l.at)
    }

    pub fn since(&self, name: &str) -> i64 {
        self.lines.iter().find(|l| l.name == name && l.at > 0).map_or(0, |l| l.at + 1)
    }

    pub fn record_after(&self, time: i64) -> bool {
        self.lines.iter().any(|l| l.at > time)
    }

    pub fn texts_of(&self, report: &str) -> &[String] {
        if !report.is_empty() && self.cut.report == report { &self.cut.texts } else { &[] }
    }

    fn take(&mut self, off: &[(String, About)], state: &State) {
        for (_, a) in off.iter().filter(|(_, a)| !a.name.is_empty()) {
            match self.lines.iter_mut().find(|l| l.name == a.name) {
                Some(l) => *l = About { at: a.at.max(l.at), ..a.clone() },
                None => self.lines.push(a.clone()),
            }
        }
        if self.cut.report != state.report {
            self.cut = Cut { report: state.report.clone(), ..Cut::default() };
        }
        self.cut.texts.extend(off.iter().map(|(text, _)| text.clone()));
        self.cut.left = (state.warnings.len() as u32, state.advice.len() as u32);
    }

    fn after(&mut self, s: &State, now: i64) {
        self.lines.retain(|l| if l.at > 0 { now - l.at < RECORDS } else { !s.jobs.contains(&l.job) || s.hidden.contains(&l.name) });
    }

    pub fn json(&self) -> Value {
        json!({
            "satirlar": self.lines.iter().map(|l| json!({"ne": l.name, "zaman": l.at, "is": l.job})).collect::<Vec<_>>(),
            "sonuc": {"rapor": self.cut.report, "metinler": self.cut.texts, "kalan": [self.cut.left.0, self.cut.left.1]},
        })
    }

    pub fn read(v: &Value) -> Gone {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let n = |v: &Value| v.as_u64().unwrap_or(0) as u32;
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let cut = &v["sonuc"];
        Gone {
            lines: list(&v["satirlar"]).iter().map(|l| About { name: s(&l["ne"]), at: l["zaman"].as_i64().unwrap_or(0), job: s(&l["is"]) }).filter(|l| !l.name.is_empty()).collect(),
            cut: Cut { report: s(&cut["rapor"]), texts: list(&cut["metinler"]).iter().map(s).collect(), left: (n(&cut["kalan"][0]), n(&cut["kalan"][1])) },
        }
    }

    fn from(path: &Path) -> Option<Gone> {
        let m = std::fs::symlink_metadata(path).ok()?;
        (m.is_file() && m.len() < 1 << 20).then_some(())?;
        Some(Gone::read(&serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?))
    }

    pub fn handed(stop: &Path) -> Gone {
        Gone::from(&beside(stop)).unwrap_or_default()
    }
}

fn beside(stop: &Path) -> PathBuf {
    stop.with_file_name("adareva-bakim-silinen.json")
}

static GONE: Mutex<Option<Gone>> = Mutex::new(None);

fn file() -> PathBuf {
    media::data_dir().join("bakim-silinen.json")
}

fn with<T>(f: impl FnOnce(&mut Gone) -> T) -> T {
    let mut held = GONE.lock().unwrap_or_else(|e| e.into_inner());
    let gone = held.get_or_insert_with(|| Gone::from(&file()).unwrap_or_default());
    let was = gone.clone();
    let out = f(gone);
    if *gone != was {
        let path = file();
        let tmp = path.with_extension("json.yeni");
        let done = std::fs::create_dir_all(media::data_dir()).and_then(|_| std::fs::write(&tmp, gone.json().to_string())).and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = done {
            log(&format!("bakim-silinen.json: {e}"));
        }
    }
    out
}

pub fn now() -> Gone {
    with(|g| g.clone())
}

pub fn delete(off: &[(String, About)], state: &State) {
    with(|g| g.take(off, state));
}

pub fn put_back(was: Gone) {
    with(|g| *g = was);
}

pub fn heard(s: &State) {
    with(|g| g.after(s, zaman::now()));
}

pub fn left_of(report: &Path) -> Option<(u32, u32)> {
    let g = now();
    (!g.cut.texts.is_empty() && Path::new(&g.cut.report) == report).then_some(g.cut.left)
}

pub fn hand_over(stop: &Path, there: bool) {
    let _ = std::fs::remove_file(beside(stop));
    if there {
        let _ = std::fs::write(beside(stop), now().json().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str, at: i64, job: &str) -> (String, About) {
        (format!("{name}…"), About { name: name.into(), at, job: job.into() })
    }

    #[test]
    fn a_line_has_a_name_when_it_can_be_left_out() {
        let of = |text: &str, advice, job, kind| about(text, advice, job, kind).name;
        assert_eq!(of("AUR'dan kurulmuş 12 paketin yenisi var: a (1.2).", true, "saglik", Kind::State), "AUR'dan kurulmuş # paketin yenisi var: a (#).");
        assert_eq!(of("/dev/sda 3 hata.", false, "saglik", Kind::State), "/dev/sda 3 hata.", "one more is another warning");
        assert_eq!(of("Güncelleme yapılamadı", false, "guncelle", Kind::State), "");
        assert_eq!(of("Secure Boot açık ama…", false, "saglik", Kind::EachTime), "");
        assert_eq!(about("3 kez", false, "cokme", Kind::Record("kapanma", 7)), About { name: "kapanma".into(), at: 7, job: "cokme".into() });
        assert_eq!(without_numbers("23.18'de 1,5 GB. 7."), "#'de # GB. #.");
    }

    #[test]
    fn what_was_deleted_is_left_out_until_it_happens_again() {
        let mut g = Gone::default();
        let mut s = State { report: "/r/a.txt".into(), warnings: vec!["x".into()], ..State::default() };
        g.take(&[line("kapanma", 1000, "cokme"), line("Tek disk", 0, "saglik"), line("", 0, "guncelle")], &s);
        assert_eq!(g.len(), 2, "what a job came to is said each time");
        let at = |t: i64| About { name: "kapanma".into(), at: t, job: "cokme".into() };
        assert!(g.hides(&at(1000)) && !g.hides(&at(1001)) && !g.hides(&About::default()));
        assert_eq!((g.since("kapanma"), g.since("Tek disk"), g.since("cokme")), (1001, 0, 0));
        g.take(&[line("cokme", 5, "cokme")], &s);
        assert_eq!((g.texts_of("/r/a.txt").len(), g.cut.left), (4, (1, 0)));
        assert!(g.texts_of("/r/b.txt").is_empty() && g.texts_of("").is_empty());
        assert_eq!(Gone::read(&g.json()), g);
        s.report = "/r/b.txt".into();
        g.take(&[line("kapanma", 3000, "cokme")], &s);
        assert_eq!((g.texts_of("/r/b.txt").len(), g.since("kapanma"), g.len()), (1, 3001, 3));
    }

    #[test]
    fn what_was_put_right_is_said_when_it_is_wrong_again() {
        let mut g = Gone::default();
        g.take(&[line("hizmet", 0, "saglik"), line("disk", 0, "saglik"), line("x", 0, "cokme"), line("kapanma", 5000, "cokme")], &State::default());
        let left = |g: &Gone| g.lines.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        g.after(&State { jobs: vec!["saglik".into()], hidden: vec!["disk".into()], ..State::default() }, 6000);
        assert_eq!(left(&g), ["disk", "x", "kapanma"]);
        g.after(&State::default(), 5000 + RECORDS);
        assert_eq!(left(&g), ["disk", "x"]);
    }

    #[test]
    fn the_worker_reads_only_a_plain_small_file() {
        let dir = std::env::temp_dir().join(format!("adareva-silinen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stop = dir.join("adareva-bakim-dur");
        assert_eq!(Gone::handed(&stop), Gone::default());
        let mut g = Gone::default();
        g.take(&[line("kapanma", 7, "cokme")], &State::default());
        std::fs::write(beside(&stop), g.json().to_string()).unwrap();
        assert_eq!(Gone::handed(&stop), g);
        std::fs::write(beside(&stop), "bozuk{").unwrap();
        assert_eq!(Gone::handed(&stop), Gone::default());
        std::fs::remove_file(beside(&stop)).unwrap();
        std::os::unix::fs::symlink("/dev/zero", beside(&stop)).unwrap();
        assert_eq!(Gone::handed(&stop), Gone::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
