use std::collections::HashMap;

use super::frame::{AppUse, Before, Fold, Frame, NONE};

pub const COLS: usize = 360;

pub const HOUR: i64 = 3600;
pub const DAY: i64 = 24 * HOUR;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

impl Span {
    pub fn long(self) -> i64 {
        self.to - self.from
    }

    pub fn holds(self, at: i64) -> bool {
        (self.from..self.to).contains(&at)
    }

    pub fn part(self, at: i64) -> f32 {
        ((at - self.from) as f64 / self.long().max(1) as f64) as f32
    }

    pub fn col(self, at: i64) -> usize {
        ((self.part(at).max(0.0) * COLS as f32) as usize).min(COLS - 1)
    }

    pub fn of_col(self, i: usize) -> Span {
        let edge = |i: usize| self.from + self.long() * i as i64 / COLS as i64;
        Span { from: edge(i), to: edge(i + 1) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub span: Span,
    pub why: Before,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Cpu,
    Gpu,
    Memory,
    CpuHeat,
    GpuHeat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub what: What,
    pub span: Span,
    pub most: u8,
    pub app: Option<u32>,
}

struct Rule {
    what: What,
    limit: u8,
    slack: u8,
    least: i64,
}

fn rules(red: (u8, u8)) -> [Rule; 5] {
    let rule = |what, limit, slack, least| Rule { what, limit, slack, least };
    [rule(What::Cpu, 90, 10, 120), rule(What::Gpu, 95, 15, 300), rule(What::Memory, 90, 3, 60), rule(What::CpuHeat, red.0, 3, 60), rule(What::GpuHeat, red.1, 3, 60)]
}

impl Rule {
    fn value(&self, f: &Frame) -> u8 {
        match self.what {
            What::Cpu => f.cpu,
            What::Gpu => f.gpu,
            What::Memory => f.mem,
            What::CpuHeat => f.cpu_temp,
            What::GpuHeat => f.gpu_temp,
        }
    }

    fn taken(&self, a: &AppUse) -> u64 {
        match self.what {
            What::Cpu | What::CpuHeat => a.cpu.into(),
            What::Gpu | What::GpuHeat => if a.gpu == NONE { 0 } else { a.gpu.into() },
            What::Memory => a.mem.into(),
        }
    }
}

const DIP: i64 = 30;

struct Run {
    span: Span,
    most: u8,
    apps: HashMap<u32, u64>,
}

pub struct Chart {
    span: Span,
    cols: Vec<Fold>,
    gaps: Vec<Gap>,
    rules: [Rule; 5],
    runs: [Option<Run>; 5],
    moments: Vec<Moment>,
    last: Option<(i64, i64)>,
}

impl Chart {
    pub fn new(span: Span, red: (u8, u8)) -> Chart {
        Chart { span, cols: vec![Fold::default(); COLS], gaps: Vec::new(), rules: rules(red), runs: Default::default(), moments: Vec::new(), last: None }
    }

    pub fn add(&mut self, f: &Frame, stands: i64) {
        let gap = match self.last {
            Some((until, _)) if f.at < until - stands => return,
            Some((until, long)) => (f.at - until > 2 * long.max(stands) + 20).then_some(until),
            None => (f.before != Before::Going).then_some(i64::MIN),
        };
        if let Some(from) = gap {
            let from = from.max(self.span.from);
            if from < f.at.min(self.span.to) {
                let why = if f.before == Before::Going { Before::Unknown } else { f.before };
                self.gaps.push(Gap { span: Span { from, to: f.at.min(self.span.to) }, why });
            }
            (0..self.rules.len()).for_each(|i| self.end(i));
        }
        let until = f.at + stands;
        self.last = Some((until, stands));
        put(&mut self.cols, self.span, &Frame { apps: Vec::new(), ..*f }, stands);
        for i in 0..self.rules.len() {
            let (rule, run) = (&self.rules[i], &mut self.runs[i]);
            let v = rule.value(f);
            let over = v != NONE && v >= if run.is_some() { rule.limit.saturating_sub(rule.slack) } else { rule.limit };
            if !over {
                if run.as_ref().is_some_and(|r| until - r.span.to > DIP) {
                    self.end(i);
                }
                continue;
            }
            let r = run.get_or_insert_with(|| Run { span: Span { from: f.at, to: until }, most: v, apps: HashMap::new() });
            (r.span.to, r.most) = (until, r.most.max(v));
            for a in &f.apps {
                *r.apps.entry(a.name).or_default() += rule.taken(a);
            }
        }
    }

    fn end(&mut self, i: usize) {
        let Some(r) = self.runs[i].take() else { return };
        let here = r.span.to > self.span.from && r.span.from < self.span.to;
        if here && r.span.long() >= self.rules[i].least {
            let app = r.apps.iter().filter(|(_, n)| **n > 0).max_by_key(|(name, n)| (**n, std::cmp::Reverse(**name))).map(|(name, _)| *name);
            self.moments.push(Moment { what: self.rules[i].what, span: r.span, most: r.most, app });
        }
    }

    pub fn done(mut self, most: usize) -> Drawn {
        (0..self.rules.len()).for_each(|i| self.end(i));
        self.moments.sort_by_key(|m| std::cmp::Reverse(m.span.long()));
        self.moments.truncate(most);
        self.moments.sort_by_key(|m| std::cmp::Reverse((m.span.from, m.span.long())));
        Drawn { cols: self.cols.into_iter().map(|c| c.done(1)).collect(), gaps: self.gaps, moments: self.moments }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Total {
    pub name: u32,
    pub seen: u64,
    pub cpu: f64,
    pub gpu: f64,
    pub mem: u64,
    pub disk: u64,
    pub wrote: u64,
    pub untold: u64,
}

impl Total {
    pub fn read(&self) -> u64 {
        self.disk.saturating_sub(self.wrote + self.untold)
    }
}

#[derive(Default)]
pub struct Totals {
    apps: HashMap<u32, Total>,
    cpu: f64,
    gpu: f64,
}

impl Totals {
    pub fn add(&mut self, f: &Frame, stands: i64) {
        let secs = stands as f64;
        let part = |v: u8| if v == NONE { 0.0 } else { f64::from(v) / 100.0 * secs };
        self.cpu += part(f.cpu);
        self.gpu += part(f.gpu);
        for a in &f.apps {
            let t = self.apps.entry(a.name).or_insert_with(|| Total { name: a.name, ..Total::default() });
            t.seen += stands as u64;
            t.cpu += f64::from(a.cpu) / 1000.0 * secs;
            t.gpu += part(a.gpu);
            t.mem += u64::from(a.mem) * stands as u64;
            t.disk += u64::from(a.disk) * stands as u64;
            match a.wrote {
                Some(w) => t.wrote += u64::from(w) * stands as u64,
                None => t.untold += u64::from(a.disk) * stands as u64,
            }
        }
    }

    pub fn done(self, most: usize) -> (Vec<Total>, f64, f64) {
        let mut apps: Vec<Total> = self.apps.into_values().map(|t| Total { mem: t.mem / t.seen.max(1), ..t }).collect();
        let sum = |of: fn(&Total) -> f64| apps.iter().map(of).sum::<f64>();
        let (cpu, gpu) = (self.cpu.max(sum(|t| t.cpu)), self.gpu.max(sum(|t| t.gpu)));
        apps.sort_by(|a, b| (b.cpu + b.gpu).total_cmp(&(a.cpu + a.gpu)).then(a.name.cmp(&b.name)));
        apps.truncate(most);
        (apps, cpu, gpu)
    }
}

pub struct Own {
    span: Span,
    name: u32,
    memory: u32,
    cols: Vec<Fold>,
}

impl Own {
    pub fn new(span: Span, name: u32, memory: u32) -> Own {
        Own { span, name, memory, cols: vec![Fold::default(); COLS] }
    }

    pub fn add(&mut self, f: &Frame, stands: i64) {
        let a = f.apps.iter().find(|a| a.name == self.name).copied().unwrap_or(AppUse { name: self.name, gpu: if f.gpu == NONE { NONE } else { 0 }, ..AppUse::default() });
        let cpu = ((a.cpu + 5) / 10).min(100) as u8;
        let mem = (u64::from(a.mem) * 100 / u64::from(self.memory.max(1))).min(100) as u8;
        let own = Frame { at: f.at, cpu, cpu_top: cpu, gpu: a.gpu, gpu_top: a.gpu, mem, disk: a.disk, wrote: a.wrote, apps: vec![a], ..Frame::default() };
        put(&mut self.cols, self.span, &own, stands);
    }

    pub fn done(self) -> Vec<Option<Frame>> {
        self.cols.into_iter().map(|c| c.done(1)).collect()
    }
}

fn put(cols: &mut [Fold], span: Span, f: &Frame, stands: i64) {
    let until = f.at + stands;
    if until > span.from && f.at < span.to {
        for c in &mut cols[span.col(f.at)..=span.col(until - 1)] {
            c.add(f);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub cols: Vec<Option<Frame>>,
    pub gaps: Vec<Gap>,
    pub moments: Vec<Moment>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_apps_took_adds_up() {
        let app = |name, cpu, gpu, mem, disk, wrote| AppUse { name, cpu, mem, gpu, disk, wrote };
        let f = |apps: Vec<AppUse>, cpu, gpu| Frame { cpu, gpu, apps, ..Frame::default() };
        let mut t = Totals::default();
        t.add(&f(vec![app(1, 500, 80, 4000, 10, Some(4)), app(2, 100, 0, 1000, 0, None)], 70, 90), 100);
        t.add(&f(vec![app(2, 300, NONE, 3000, 5, None), app(1, 0, NONE, 4000, 1, Some(1))], 20, NONE), 100);
        let (apps, cpu, gpu) = t.done(10);
        assert_eq!(apps[0], Total { name: 1, seen: 200, cpu: 50.0, gpu: 80.0, mem: 4000, disk: 1100, wrote: 500, untold: 0 });
        assert_eq!(apps[1], Total { name: 2, seen: 200, cpu: 40.0, gpu: 0.0, mem: 2000, disk: 500, wrote: 0, untold: 500 });
        assert_eq!((apps[0].read(), apps[1].read()), (600, 0));
        assert!((cpu - 90.0).abs() < 1e-9 && (gpu - 90.0).abs() < 1e-9);
        assert_eq!(Totals::default().done(3), (Vec::new(), 0.0, 0.0));
    }

    #[test]
    fn one_apps_columns_are_empty_where_it_did_nothing() {
        let span = Span { from: 0, to: COLS as i64 * 10 };
        let mut own = Own::new(span, 7, 1000);
        let with = Frame { at: 0, cpu: 90, gpu: 50, apps: vec![AppUse { name: 7, cpu: 254, mem: 500, gpu: 30, disk: 9, wrote: Some(2) }], ..Frame::default() };
        own.add(&with, 10);
        own.add(&Frame { at: 10, apps: Vec::new(), ..with.clone() }, 10);
        let cols = own.done();
        let f = cols[0].as_ref().unwrap();
        assert_eq!((f.cpu, f.gpu, f.mem, f.disk, f.wrote, f.cpu_temp, f.apps[0].mem), (25, 30, 50, 9, Some(2), NONE, 500));
        let f = cols[1].as_ref().unwrap();
        assert_eq!((f.cpu, f.gpu, f.mem), (0, 0, 0));
        assert!(cols[2].is_none());
    }

    const RED: (u8, u8) = (85, 83);

    fn look(at: i64, cpu: u8) -> Frame {
        Frame { at, cpu, cpu_top: cpu, mem: 40, ..Frame::default() }
    }

    fn of(span: Span, looks: impl Iterator<Item = Frame>) -> Drawn {
        let mut c = Chart::new(span, RED);
        looks.for_each(|f| c.add(&f, 5));
        c.done(40)
    }

    #[test]
    fn each_look_lands_in_its_column() {
        let span = Span { from: 1000, to: 1000 + 3 * HOUR };
        let d = of(span, (0..60).map(|i| look(1000 + 60 + i * 5, i as u8)));
        assert_eq!(d.cols.iter().position(Option::is_some), Some(2));
        assert_eq!(d.cols.iter().flatten().count(), 10);
        let first = d.cols[2].as_ref().unwrap();
        assert_eq!((first.cpu, first.cpu_top), (3, 5), "the mean of 0 to 5, and the most");
        assert_eq!(span.of_col(2), Span { from: 1060, to: 1090 });
        assert_eq!((span.col(1060), span.col(1089), span.col(1090), span.col(0), span.col(i64::MAX / 4)), (2, 2, 3, 0, COLS - 1));
    }

    #[test]
    fn a_coarse_look_fills_all_the_time_it_stands_for() {
        let mut c = Chart::new(Span { from: 0, to: 3 * HOUR }, RED);
        c.add(&look(300, 20), 300);
        let d = c.done(9);
        assert_eq!(d.cols.iter().enumerate().filter(|(_, c)| c.is_some()).map(|(i, _)| i).collect::<Vec<_>>(), (10..20).collect::<Vec<_>>());
    }

    #[test]
    fn what_was_not_noted_is_a_gap_with_its_reason() {
        let span = Span { from: 0, to: HOUR };
        let slept = Frame { before: Before::Slept, ..look(1500, 5) };
        let d = of(span, [look(600, 5), look(605, 5), look(625, 5), slept, look(1800, 5)].into_iter());
        assert_eq!(d.gaps, [Gap { span: Span { from: 630, to: 1500 }, why: Before::Slept }, Gap { span: Span { from: 1505, to: 1800 }, why: Before::Unknown }]);
        let d = of(span, std::iter::once(Frame { before: Before::Off, ..look(700, 5) }));
        assert_eq!(d.gaps, [Gap { span: Span { from: 0, to: 700 }, why: Before::Off }]);
        let d = of(Span { from: 5000, to: 6000 }, [look(100, 5), Frame { before: Before::Slept, ..look(900, 5) }, look(9000, 5)].into_iter());
        assert_eq!(d.gaps, [Gap { span: Span { from: 5000, to: 6000 }, why: Before::Unknown }]);
    }

    #[test]
    fn a_moment_is_long_and_over_the_limit() {
        let span = Span { from: 0, to: HOUR };
        let run = |n: i64, dip: &'static [i64]| (0..n + 60).map(move |i| look(i * 5, if i >= n || dip.contains(&i) { 10 } else { 96 }));
        assert!(of(span, run(20, &[])).moments.is_empty(), "too short");
        let d = of(span, run(60, &[20, 21, 22]));
        assert_eq!(d.moments, [Moment { what: What::Cpu, span: Span { from: 0, to: 300 }, most: 96, app: None }], "a short dip is part of it");
        let d = of(span, run(100, &[40, 41, 42, 43, 44, 45, 46, 47]));
        assert_eq!(d.moments.iter().map(|m| (m.span.from, m.span.to)).collect::<Vec<_>>(), [(240, 500), (0, 200)], "newest first");
    }

    #[test]
    fn a_moment_names_what_took_the_most() {
        let app = |name, cpu, gpu, mem| AppUse { name, cpu, gpu, mem, ..AppUse::default() };
        let looks = (0..80).map(|i| Frame { gpu: 98, cpu: 93, cpu_temp: 88, mem: 95, apps: vec![app(0, 300, 95, 2000), app(1, 500, NONE, 900), app(2, 1, 0, 9000)], ..look(i * 5, 0) });
        let d = of(Span { from: 0, to: HOUR }, looks);
        let by = |w: What| d.moments.iter().find(|m| m.what == w).map(|m| (m.app, m.most));
        assert_eq!((by(What::Cpu), by(What::Gpu), by(What::Memory), by(What::CpuHeat), by(What::GpuHeat)), (Some((Some(1), 93)), Some((Some(0), 98)), Some((Some(2), 95)), Some((Some(1), 88)), None));
    }

    #[test]
    fn sleep_ends_a_moment_and_only_the_longest_stay() {
        let mut looks: Vec<Frame> = (0..30).map(|i| look(i * 5, 99)).collect();
        looks.extend((0..60).map(|i| Frame { before: if i == 0 { Before::Slept } else { Before::Going }, ..look(2000 + i * 5, 99) }));
        let span = Span { from: 0, to: HOUR };
        assert_eq!(of(span, looks.clone().into_iter()).moments.len(), 2);
        let mut c = Chart::new(span, RED);
        looks.iter().for_each(|f| c.add(f, 5));
        assert_eq!(c.done(1).moments.iter().map(|m| m.span.from).collect::<Vec<_>>(), [2000]);
    }

    #[test]
    fn a_clock_put_back_does_no_harm() {
        let d = of(Span { from: 0, to: HOUR }, [look(1000, 10), look(1005, 10), look(400, 90), look(1010, 10)].into_iter());
        assert_eq!((d.gaps.len(), d.cols.iter().flatten().map(|c| c.cpu).collect::<Vec<_>>()), (0, vec![10, 10]));
    }
}
