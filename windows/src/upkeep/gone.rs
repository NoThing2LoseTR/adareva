use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use super::history::Counts;
use super::run::{Line, Progress};
use crate::{kept, log};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gone {
    satirlar: Vec<Entry>,
    cokme: i64,
    kalan: Option<(String, u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    ne: String,
    #[serde(default)]
    zaman: i64,
    #[serde(default, rename = "is")]
    job: String,
}

const RECORDS: i64 = 100 * 86_400;

impl Gone {
    pub fn len(&self) -> usize {
        self.satirlar.len()
    }

    fn take(&mut self, lines: &[Line], records: bool) {
        for l in lines.iter().filter(|l| !l.key.is_empty()) {
            match self.satirlar.iter_mut().find(|e| e.ne == l.key) {
                Some(e) => (e.zaman, e.job) = (e.zaman.max(l.at), l.job.clone()),
                None => self.satirlar.push(Entry { ne: l.key.clone(), zaman: l.at, job: l.job.clone() }),
            }
        }
        if let Some(last) = lines.iter().map(|l| l.at).filter(|at| *at > 0).max()
            && !records
        {
            self.cokme = self.cokme.max(last + 1);
        }
    }

    fn after(&mut self, p: &Progress, now: i64) {
        self.satirlar.retain(|e| if e.zaman > 0 { now - e.zaman < RECORDS } else { !p.isler.contains(&e.job) || p.gizlenen.contains(&e.ne) });
    }
}

static GONE: LazyLock<Mutex<Gone>> = LazyLock::new(|| Mutex::new(kept::load(&file())));

pub const FILE: &str = "bakim-silinen.json";

fn file() -> PathBuf {
    crate::config::data_dir().join(FILE)
}

fn change(f: impl FnOnce(&mut Gone)) {
    let mut gone = GONE.lock().unwrap_or_else(|e| e.into_inner());
    let was = gone.clone();
    f(&mut gone);
    if *gone != was {
        let saved = serde_json::to_vec(&*gone).map_err(std::io::Error::other).and_then(|b| kept::write_plain(&file(), &b));
        if let Err(e) = saved {
            log::debug(&format!("upkeep: {e}"));
        }
    }
}

pub fn now() -> Gone {
    GONE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn delete(lines: &[Line], records: bool, report: &Path, left: Counts) {
    change(|g| {
        g.take(lines, records);
        g.kalan = name(report).map(|n| (n, left.warnings, left.advice));
    });
}

pub fn put_back(was: Gone) {
    change(|g| *g = was);
}

pub fn heard(p: &Progress) {
    change(|g| g.after(p, chrono::Local::now().timestamp()));
}

pub fn left_of(report: &Path) -> Option<(u32, u32)> {
    let name = name(report)?;
    now().kalan.filter(|(n, ..)| *n == name).map(|(_, warnings, advice)| (warnings, advice))
}

fn name(report: &Path) -> Option<String> {
    Some(report.file_name()?.to_str()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(key: &str, at: i64, job: &str) -> Line {
        Line { text: format!("{key}…"), at, key: key.into(), job: job.into() }
    }

    #[test]
    fn records_are_left_out_up_to_the_last_one_deleted() {
        let mut g = Gone::default();
        let (blue, off) = (line("mavi ekran", 1000, "cokme"), line("beklenmedik kapanma", 1500, "cokme"));
        g.take(std::slice::from_ref(&blue), true);
        assert_eq!((g.len(), g.cokme), (1, 0), "the other line still counts them");
        g.take(&[off, line("Tek RAM", 0, "saglik"), line("", 0, "sfc")], false);
        assert_eq!((g.len(), g.cokme), (3, 1501), "what a job came to is said each time");
        g.take(&[Line { at: 9000, ..blue }], true);
        assert_eq!((g.len(), g.satirlar[0].zaman, g.cokme), (3, 9000, 1501));
        assert_eq!(serde_json::to_string(&g.satirlar[1]).unwrap(), r#"{"ne":"beklenmedik kapanma","zaman":1500,"is":"cokme"}"#);
    }

    #[test]
    fn what_was_put_right_is_said_when_it_is_wrong_again() {
        let lines = [line("Hızlı Başlangıç açık", 0, "saglik"), line("Tek RAM", 0, "saglik"), line("x", 0, "cokme"), line("mavi ekran", 5_000, "cokme")];
        let mut g = Gone::default();
        g.take(&lines, false);
        let left = |g: &Gone| g.satirlar.iter().map(|e| e.ne.clone()).collect::<Vec<_>>();
        let p = Progress { isler: vec!["saglik".into()], gizlenen: vec!["Tek RAM".into()], ..Progress::default() };
        g.after(&p, 6_000);
        assert_eq!(left(&g), ["Tek RAM", "x", "mavi ekran"]);
        g.after(&Progress::default(), 5_000 + RECORDS);
        assert_eq!(left(&g), ["Tek RAM", "x"]);
    }
}
