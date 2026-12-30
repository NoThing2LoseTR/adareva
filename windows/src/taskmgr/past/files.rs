use std::collections::BTreeSet;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::chart::DAY;
use super::frame::{self, Fold, Frame, Names};
use crate::config::PastTime;

pub const EVERY: i64 = 5;
pub const MEAN: i64 = 300;
pub const FINE_DAYS: i64 = 7;
const SURE: usize = 3;
const TAIL: u64 = 32 * 1024;
const TOGETHER: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fine,
    Means,
}

impl Kind {
    fn ending(self) -> &'static str {
        match self {
            Kind::Fine => "fine",
            Kind::Means => "sum",
        }
    }

    pub fn stands(self) -> i64 {
        match self {
            Kind::Fine => EVERY,
            Kind::Means => MEAN,
        }
    }
}

#[derive(Default)]
pub struct Means {
    now: Option<(i64, Fold)>,
    pub memory: u32,
}

impl Means {
    pub fn add(&mut self, f: &Frame) -> Option<Frame> {
        let begin = f.at.div_euclid(MEAN) * MEAN;
        let done = if self.now.as_ref().is_some_and(|(b, _)| *b != begin) { self.end() } else { None };
        self.now.get_or_insert_with(|| (begin, Fold::default())).1.add(f);
        done
    }

    pub fn end(&mut self) -> Option<Frame> {
        let (at, fold) = self.now.take()?;
        Some(Frame { at, ..fold.done(self.memory)? })
    }
}

pub struct Files {
    dir: PathBuf,
}

impl Files {
    pub fn new(dir: PathBuf) -> Files {
        Files { dir }
    }

    fn path(&self, day: i64, kind: Kind) -> PathBuf {
        self.dir.join(format!("{day}.{}", kind.ending()))
    }

    pub fn add(&self, looks: &[Frame], names: &Names) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        for of_day in looks.chunk_by(|a, b| a.at.div_euclid(DAY) == b.at.div_euclid(DAY)) {
            let path = self.path(of_day[0].at.div_euclid(DAY), Kind::Fine);
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
            file.write_all(&frame::write(of_day, names))?;
        }
        Ok(())
    }

    pub fn read(&self, day: i64, kind: Kind, names: &mut Names, each: impl FnMut(Frame)) -> bool {
        let Ok(bytes) = std::fs::read(self.path(day, kind)) else { return false };
        frame::read(&bytes, names, each);
        true
    }

    pub fn days(&self, kind: Kind) -> BTreeSet<i64> {
        let of = |p: &Path| (p.extension()? == kind.ending()).then(|| p.file_stem()?.to_str()?.parse().ok())?;
        std::fs::read_dir(&self.dir).into_iter().flatten().flatten().filter_map(|e| of(&e.path())).collect()
    }

    pub fn last(&self) -> Option<i64> {
        let day = *self.days(Kind::Fine).last()?;
        let mut file = std::fs::File::open(self.path(day, Kind::Fine)).ok()?;
        let long = file.metadata().ok()?.len();
        file.seek(SeekFrom::Start(long.saturating_sub(TAIL))).ok()?;
        let (mut end, mut last) = (Vec::new(), None);
        file.read_to_end(&mut end).ok()?;
        frame::read(&end, &mut Names::default(), |f| last = last.max(Some(f.at)));
        last
    }

    pub fn first(&self) -> Option<i64> {
        let all = &self.days(Kind::Means) | &self.days(Kind::Fine);
        all.into_iter().find_map(|day| {
            let mut first = None;
            for kind in [Kind::Fine, Kind::Means] {
                self.read(day, kind, &mut Names::default(), |f| first = first.or(Some(f.at)));
                if first.is_some() {
                    break;
                }
            }
            first
        })
    }

    pub fn tidy(&self, today: i64, keep: i64, memory: u32) -> io::Result<()> {
        let mut means = self.days(Kind::Means);
        let fine = self.days(Kind::Fine);
        for day in fine.difference(&means.clone()).filter(|d| **d < today) {
            self.write_means(*day, memory)?;
            means.insert(*day);
        }
        let old = too_old(&fine, today, FINE_DAYS);
        for day in old.intersection(&means) {
            std::fs::remove_file(self.path(*day, Kind::Fine))?;
        }
        for day in too_old(&means, today, keep) {
            std::fs::remove_file(self.path(day, Kind::Means))?;
        }
        Ok(())
    }

    fn write_means(&self, day: i64, memory: u32) -> io::Result<()> {
        let mut names = Names::default();
        let mut means = Means { memory, ..Means::default() };
        let mut all = Vec::new();
        self.read(day, Kind::Fine, &mut names, |f| all.extend(means.add(&f)));
        all.extend(means.end());
        let bytes: Vec<u8> = all.chunks(TOGETHER).flat_map(|c| frame::write(c, &names)).collect();
        let to = self.path(day, Kind::Means);
        let new = to.with_extension("new");
        std::fs::write(&new, bytes)?;
        std::fs::rename(&new, &to)
    }

    pub fn clear(&self) -> bool {
        let Ok(all) = std::fs::read_dir(&self.dir) else { return !self.dir.exists() };
        all.flatten().map(|e| e.path()).fold(true, |ok, p| ok & (std::fs::remove_file(&p).is_ok() || std::fs::write(&p, []).is_ok()))
    }

    pub fn remember(&self, name: &str) {
        let path = self.dir.with_extension("kept");
        if self.kept().as_deref() != Some(name) && std::fs::create_dir_all(&self.dir).is_ok() {
            let _ = std::fs::write(path, name);
        }
    }

    fn kept(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.with_extension("kept")).ok().map(|k| k.trim().to_string())
    }

    pub fn again(&self, now: i64) -> PastTime {
        let before = self.kept().and_then(|k| PastTime::ALL.into_iter().find(|p| *p != PastTime::Off && p.name() == k));
        let long = self.first().is_some_and(|f| now - f > 365 * DAY);
        before.unwrap_or(if long { PastTime::Forever } else { PastTime::OneYear })
    }

    pub fn size(&self) -> u64 {
        std::fs::read_dir(&self.dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
    }
}

fn too_old(days: &BTreeSet<i64>, today: i64, within: i64) -> BTreeSet<i64> {
    let sure = days.range(today - 13..=today).count() >= SURE;
    let gone = if sure { days.range(..=today - within).count() } else { days.len().saturating_sub(within as usize) };
    days.iter().copied().take(gone).collect()
}

#[cfg(test)]
mod tests {
    use super::super::frame::AppUse;
    use super::*;

    struct Here(Files);

    impl Here {
        fn new(name: &str) -> Here {
            let dir = std::env::temp_dir().join(format!("adareva-past-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Here(Files::new(dir))
        }
    }

    impl Drop for Here {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0.dir);
            let _ = std::fs::remove_file(self.0.dir.with_extension("kept"));
        }
    }

    fn looks(from: i64, n: i64, names: &mut Names) -> Vec<Frame> {
        let name = names.of("Oyun");
        (0..n).map(|i| Frame { at: from + i * EVERY, cpu: 20, cpu_top: 20, mem: 50, apps: vec![AppUse { name, cpu: 100, mem: 900, ..AppUse::default() }], ..Frame::default() }).collect()
    }

    fn read(f: &Files, day: i64, kind: Kind) -> (Vec<Frame>, Names) {
        let (mut out, mut names) = (Vec::new(), Names::default());
        f.read(day, kind, &mut names, |l| out.push(l));
        (out, names)
    }

    #[test]
    fn looks_go_to_the_file_of_their_day() {
        let here = Here::new("days");
        let mut names = Names::default();
        here.0.add(&looks(20_000 * DAY - 60, 24, &mut names), &names).unwrap();
        here.0.add(&looks(20_000 * DAY + 60, 12, &mut names), &names).unwrap();
        assert_eq!(here.0.days(Kind::Fine), BTreeSet::from([19_999, 20_000]));
        assert_eq!((read(&here.0, 19_999, Kind::Fine).0.len(), read(&here.0, 20_000, Kind::Fine).0.len()), (12, 24));
        assert_eq!(here.0.first(), Some(20_000 * DAY - 60));
        assert_eq!(here.0.last(), Some(20_000 * DAY + 60 + 11 * EVERY));
        for i in 0..900 {
            here.0.add(&looks(20_001 * DAY + i * 60, 12, &mut names), &names).unwrap();
        }
        assert!(here.0.size() > 2 * TAIL && here.0.last() == Some(20_001 * DAY + 900 * 60 - EVERY));
        assert!(here.0.size() > 100 && !here.0.read(5, Kind::Fine, &mut names, |_| ()));
        assert!(here.0.clear() && here.0.days(Kind::Fine).is_empty() && here.0.first().is_none() && here.0.last().is_none());
        assert!(Here::new("none").0.clear(), "nothing there is nothing left");
    }

    #[test]
    fn a_day_that_is_over_gets_its_means_and_old_ones_go() {
        let here = Here::new("tidy");
        let mut names = Names::default();
        for day in 100..=120 {
            here.0.add(&looks(day * DAY + 150, 120, &mut names), &names).unwrap();
        }
        here.0.tidy(120, 15, 16_000).unwrap();
        assert_eq!(here.0.days(Kind::Fine), (114..=120).collect());
        assert_eq!(here.0.days(Kind::Means), (106..=119).collect(), "today's come when it is over");
        let (means, names) = read(&here.0, 110, Kind::Means);
        assert_eq!(means.iter().map(|f| f.at - 110 * DAY).collect::<Vec<_>>(), [0, 300, 600]);
        assert_eq!((means[1].cpu, means[1].apps[0].cpu, names.get(means[1].apps[0].name)), (20, 100, "Oyun"));
        here.0.tidy(120, 15, 16_000).unwrap();
        assert_eq!((here.0.days(Kind::Fine).len(), here.0.days(Kind::Means).len()), (7, 14));
    }

    #[test]
    fn turned_on_again_it_is_kept_as_long_as_before() {
        let here = Here::new("again");
        let mut names = Names::default();
        let now = 20_400 * DAY;
        assert_eq!(here.0.again(now), PastTime::OneYear);
        here.0.add(&looks(20_000 * DAY, 2, &mut names), &names).unwrap();
        assert_eq!(here.0.again(now), PastTime::Forever, "what is older than a year would go");
        for (p, name) in [(PastTime::TwoYears, "2 years"), (PastTime::Forever, "forever")] {
            here.0.remember(p.name());
            assert_eq!((here.0.again(now), p.name()), (p, name));
        }
        here.0.remember("off");
        assert_eq!(here.0.again(20_010 * DAY), PastTime::OneYear, "nothing that makes sense");
        here.0.remember("forever");
        assert!(here.0.clear() && here.0.again(now) == PastTime::Forever, "it is no part of what is thrown away");
        assert_eq!(here.0.size(), 0);
    }

    #[test]
    fn a_wrong_date_throws_nothing_away() {
        let days: BTreeSet<i64> = (100..200).collect();
        assert_eq!(too_old(&days, 199, 30).len(), 70);
        assert!(too_old(&days, 9000, 366).is_empty());
        assert!(too_old(&days, 50, 366).is_empty());
        let ever = PastTime::Forever.days().unwrap();
        assert!(too_old(&days, 199, ever).is_empty() && too_old(&days, 50, ever).is_empty());
    }
}
