use std::collections::HashMap;

pub const NONE: u8 = 0xFF;
pub const APPS: usize = 8;
const NAME_MOST: usize = 64;
const MARK: [u8; 3] = [0xAD, 0xA5, 1];
const WROTE: u8 = 1;
const BLOCK_MOST: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Before {
    #[default]
    Going,
    Slept,
    Off,
    Unknown,
}

impl Before {
    fn from(n: u8) -> Before {
        match n & 3 {
            0 => Before::Going,
            1 => Before::Slept,
            2 => Before::Off,
            _ => Before::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AppUse {
    pub name: u32,
    pub cpu: u16,
    pub mem: u32,
    pub gpu: u8,
    pub disk: u32,
    pub wrote: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub at: i64,
    pub before: Before,
    pub cpu: u8,
    pub mem: u8,
    pub gpu: u8,
    pub cpu_temp: u8,
    pub gpu_temp: u8,
    pub cpu_top: u8,
    pub gpu_top: u8,
    pub disk: u32,
    pub wrote: Option<u32>,
    pub down: u32,
    pub up: u32,
    pub apps: Vec<AppUse>,
}

impl Default for Frame {
    fn default() -> Frame {
        Frame { at: 0, before: Before::Going, cpu: NONE, mem: NONE, gpu: NONE, cpu_temp: NONE, gpu_temp: NONE, cpu_top: NONE, gpu_top: NONE, disk: 0, wrote: None, down: 0, up: 0, apps: Vec::new() }
    }
}

pub fn whole(v: Option<f64>) -> u8 {
    v.filter(|v| v.is_finite() && *v >= 0.0).map_or(NONE, |v| v.round().min(200.0) as u8)
}

pub fn strain(a: &AppUse, memory: u32) -> f32 {
    let gpu = if a.gpu == NONE { 0.0 } else { f32::from(a.gpu) };
    f32::from(a.cpu) / 10.0 + gpu + a.mem as f32 * 100.0 / memory.max(1) as f32
}

#[derive(Clone, Debug, Default)]
pub struct Names {
    all: Vec<String>,
    by: HashMap<String, u32>,
}

impl Names {
    pub fn of(&mut self, name: &str) -> u32 {
        if let Some(n) = self.by.get(name) {
            return *n;
        }
        let n = self.all.len() as u32;
        self.all.push(name.into());
        self.by.insert(name.into(), n);
        n
    }

    pub fn get(&self, n: u32) -> &str {
        self.all.get(n as usize).map_or("", String::as_str)
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }
}

fn put(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (first, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(first)
    }

    fn num(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            v |= u64::from(b & 0x7F) << shift;
            if b < 0x80 {
                return Some(v);
            }
        }
        None
    }

    fn small(&mut self) -> Option<u32> {
        self.num()?.try_into().ok()
    }
}

fn sum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193))
}

fn cut(name: &str) -> &str {
    let end = (0..=name.len().min(NAME_MOST)).rev().find(|i| name.is_char_boundary(*i)).unwrap_or(0);
    &name[..end]
}

pub fn write(frames: &[Frame], names: &Names) -> Vec<u8> {
    let Some(first) = frames.first() else { return Vec::new() };
    let mut b = Vec::with_capacity(frames.len() * 90 + 200);
    put(&mut b, first.at.max(0) as u64);
    let mut here: Vec<u32> = Vec::new();
    for a in frames.iter().flat_map(|f| &f.apps) {
        if !here.contains(&a.name) {
            here.push(a.name);
        }
    }
    put(&mut b, here.len() as u64);
    for n in &here {
        let name = cut(names.get(*n));
        b.push(name.len() as u8);
        b.extend_from_slice(name.as_bytes());
    }
    put(&mut b, frames.len() as u64);
    let mut last = first.at;
    for f in frames {
        put(&mut b, (f.at - last).max(0) as u64);
        last = last.max(f.at);
        let tops = (f.cpu_top, f.gpu_top) != (f.cpu, f.gpu);
        b.push(f.before as u8 | u8::from(tops) << 2);
        b.extend([f.cpu, f.mem, f.gpu, f.cpu_temp, f.gpu_temp]);
        if tops {
            b.extend([f.cpu_top, f.gpu_top]);
        }
        for v in [f.disk, f.down, f.up] {
            put(&mut b, v.into());
        }
        b.push(f.apps.len().min(255) as u8);
        for a in f.apps.iter().take(255) {
            put(&mut b, here.iter().position(|n| *n == a.name).unwrap_or(0) as u64);
            put(&mut b, a.cpu.into());
            put(&mut b, a.mem.into());
            b.push(a.gpu);
            put(&mut b, a.disk.into());
        }
    }
    b.push(WROTE);
    for f in frames {
        for v in std::iter::once(f.wrote).chain(f.apps.iter().take(255).map(|a| a.wrote)) {
            put(&mut b, v.map_or(0, |v| u64::from(v) + 1));
        }
    }
    let mut out = Vec::with_capacity(b.len() + 11);
    out.extend(MARK);
    out.extend((b.len() as u32).to_le_bytes());
    out.extend(sum(&b).to_le_bytes());
    out.extend(b);
    out
}

pub fn read(bytes: &[u8], names: &mut Names, mut each: impl FnMut(Frame)) {
    let mut at = 0;
    while at < bytes.len() {
        match block(&bytes[at..]) {
            Some((body, long)) => {
                for f in frames(body, names).unwrap_or_default() {
                    each(f);
                }
                at += long;
            }
            None => at += 1 + bytes[at + 1..].windows(MARK.len()).position(|w| w == MARK).unwrap_or(bytes.len()),
        }
    }
}

fn block(bytes: &[u8]) -> Option<(&[u8], usize)> {
    let mut r = Reader(bytes);
    if r.take(MARK.len())? != MARK {
        return None;
    }
    let long = u32::from_le_bytes(r.take(4)?.try_into().ok()?) as usize;
    let told = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
    let body = r.take(Some(long).filter(|l| *l <= BLOCK_MOST)?)?;
    (sum(body) == told).then_some((body, MARK.len() + 8 + long))
}

fn frames(body: &[u8], names: &mut Names) -> Option<Vec<Frame>> {
    let mut r = Reader(body);
    let mut at = r.num()? as i64;
    let here: Vec<u32> = (0..r.num()?)
        .map(|_| {
            let long = r.byte()?;
            Some(names.of(std::str::from_utf8(r.take(long.into())?).ok()?))
        })
        .collect::<Option<_>>()?;
    let count = r.num()? as usize;
    let mut out = Vec::with_capacity(count.min(body.len() / 10));
    for _ in 0..count {
        at += r.num()? as i64;
        let flags = r.byte()?;
        let [cpu, mem, gpu, cpu_temp, gpu_temp] = r.take(5)?.try_into().ok()?;
        let [cpu_top, gpu_top] = if flags & 4 > 0 { r.take(2)?.try_into().ok()? } else { [cpu, gpu] };
        let (disk, down, up) = (r.small()?, r.small()?, r.small()?);
        let mut apps = Vec::with_capacity(APPS);
        for _ in 0..r.byte()? {
            let name = *here.get(r.num()? as usize)?;
            apps.push(AppUse { name, cpu: r.num()?.try_into().ok()?, mem: r.small()?, gpu: r.byte()?, disk: r.small()?, wrote: None });
        }
        out.push(Frame { at, before: Before::from(flags), cpu, mem, gpu, cpu_temp, gpu_temp, cpu_top, gpu_top, disk, wrote: None, down, up, apps });
    }
    if r.byte() == Some(WROTE) {
        for v in out.iter_mut().flat_map(|f| std::iter::once(&mut f.wrote).chain(f.apps.iter_mut().map(|a| &mut a.wrote))) {
            *v = r.num()?.checked_sub(1).and_then(|n| n.try_into().ok());
        }
    }
    Some(out)
}

#[derive(Clone, Debug, Default)]
pub struct Fold {
    count: u32,
    first: Option<(i64, Before)>,
    parts: [(u32, u32); 3],
    most: [Option<u8>; 4],
    rates: [u64; 3],
    wrote: Wrote,
    apps: HashMap<u32, Taken>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Wrote {
    sum: u64,
    untold: bool,
}

impl Wrote {
    fn add(&mut self, disk: u32, wrote: Option<u32>) {
        self.sum += u64::from(wrote.unwrap_or(0));
        self.untold |= disk > 0 && wrote.is_none();
    }

    fn done(self, mean: impl Fn(u64) -> u64) -> Option<u32> {
        (!self.untold).then(|| mean(self.sum) as u32)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Taken {
    cpu: u64,
    mem: u64,
    gpu: u64,
    seen: u32,
    disk: u64,
    wrote: Wrote,
}

impl Fold {
    pub fn add(&mut self, f: &Frame) {
        self.count += 1;
        self.first.get_or_insert((f.at, f.before));
        for ((sum, n), v) in self.parts.iter_mut().zip([f.cpu, f.mem, f.gpu]) {
            if v != NONE {
                *sum += u32::from(v);
                *n += 1;
            }
        }
        for (most, v) in self.most.iter_mut().zip([f.cpu_temp, f.gpu_temp, f.cpu_top, f.gpu_top]) {
            if v != NONE {
                *most = Some(most.unwrap_or(0).max(v));
            }
        }
        for (sum, v) in self.rates.iter_mut().zip([f.disk, f.down, f.up]) {
            *sum += u64::from(v);
        }
        self.wrote.add(f.disk, f.wrote);
        for a in &f.apps {
            let t = self.apps.entry(a.name).or_default();
            t.cpu += u64::from(a.cpu);
            t.mem += u64::from(a.mem);
            t.disk += u64::from(a.disk);
            t.wrote.add(a.disk, a.wrote);
            if a.gpu != NONE {
                t.gpu += u64::from(a.gpu);
                t.seen += 1;
            }
        }
    }

    pub fn done(self, memory: u32) -> Option<Frame> {
        let (at, before) = self.first?;
        let n = u64::from(self.count);
        let mean = |i: usize| self.parts[i].0.checked_div(self.parts[i].1).map_or(NONE, |_| ((self.parts[i].0 + self.parts[i].1 / 2) / self.parts[i].1) as u8);
        let most = |i: usize| self.most[i].unwrap_or(NONE);
        let mut apps: Vec<AppUse> = self
            .apps
            .iter()
            .map(|(name, t)| AppUse {
                name: *name,
                cpu: ((t.cpu + n / 2) / n) as u16,
                mem: ((t.mem + n / 2) / n) as u32,
                gpu: if t.seen > 0 { ((t.gpu + n / 2) / n) as u8 } else { NONE },
                disk: ((t.disk + n / 2) / n) as u32,
                wrote: t.wrote.done(|sum| (sum + n / 2) / n),
            })
            .collect();
        apps.sort_by(|a, b| strain(b, memory).total_cmp(&strain(a, memory)).then(a.name.cmp(&b.name)));
        apps.truncate(APPS);
        let rate = |i: usize| (self.rates[i] / n) as u32;
        Some(Frame { at, before, cpu: mean(0), mem: mean(1), gpu: mean(2), cpu_temp: most(0), gpu_temp: most(1), cpu_top: most(2), gpu_top: most(3), disk: rate(0), wrote: self.wrote.done(|sum| sum / n), down: rate(1), up: rate(2), apps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(at: i64, names: &mut Names) -> Frame {
        let app = |name: u32, cpu, mem, gpu| AppUse { name, cpu, mem, gpu, disk: 300, wrote: Some(100) };
        let (game, mail) = (names.of("Oyun"), names.of("Posta"));
        Frame { at, cpu: 40, mem: 55, gpu: 90, cpu_temp: 61, gpu_temp: NONE, cpu_top: 40, gpu_top: 90, disk: 2048, wrote: Some(48), down: 70_000, up: 3, apps: vec![app(game, 310, 6480, 88), app(mail, 4, 210, NONE)], ..Frame::default() }
    }

    fn all(bytes: &[u8]) -> (Vec<Frame>, Names) {
        let (mut out, mut names) = (Vec::new(), Names::default());
        read(bytes, &mut names, |f| out.push(f));
        (out, names)
    }

    #[test]
    fn what_was_written_reads_as_it_was() {
        let mut names = Names::default();
        let mut frames: Vec<Frame> = (0..12).map(|i| look(1_798_000_000 + i * 5, &mut names)).collect();
        frames[3].before = Before::Slept;
        frames[4].cpu_top = 99;
        frames[5].apps.clear();
        (frames[6].wrote, frames[6].apps[1].wrote) = (None, None);
        let bytes = write(&frames, &names);
        let (back, read) = all(&bytes);
        assert_eq!(back, frames);
        assert_eq!((read.get(0), read.get(1), read.len()), ("Oyun", "Posta", 2));
        assert!(write(&[], &names).is_empty());
    }

    #[test]
    fn a_look_takes_about_a_hundred_bytes() {
        let mut names = Names::default();
        let apps: Vec<AppUse> = (0..8).map(|i| AppUse { name: names.of(&format!("Some app's name {i}")), cpu: 200, mem: 700, gpu: 3, disk: 900, wrote: Some(200) }).collect();
        let frames: Vec<Frame> = (0..12).map(|i| Frame { at: 1_798_000_000 + i * 5, disk: 9000, wrote: Some(900), down: 9000, up: 900, apps: apps.clone(), ..Frame::default() }).collect();
        let each = write(&frames, &names).len() / 12;
        assert!(each <= 118, "{each} bytes");
    }

    fn older(frames: &[Frame], names: &Names) -> Vec<u8> {
        let block = write(frames, names);
        let tail: usize = 1 + frames.iter().flat_map(|f| std::iter::once(f.wrote).chain(f.apps.iter().map(|a| a.wrote))).map(|v| { let mut b = Vec::new(); put(&mut b, v.map_or(0, |v| u64::from(v) + 1)); b.len() }).sum::<usize>();
        let body = &block[MARK.len() + 8..block.len() - tail];
        [&MARK[..], &(body.len() as u32).to_le_bytes(), &sum(body).to_le_bytes(), body].concat()
    }

    #[test]
    fn what_was_noted_before_reads_and_is_only_not_told_apart() {
        let mut names = Names::default();
        let new = [look(1000, &mut names), look(1005, &mut names)];
        let mut bytes = older(&new, &names);
        bytes.extend(write(&[look(1060, &mut names)], &names));
        let (back, _) = all(&bytes);
        assert_eq!(back.iter().map(|f| (f.at, f.disk, f.wrote, f.apps[0].disk, f.apps[0].wrote)).collect::<Vec<_>>(), [(1000, 2048, None, 300, None), (1005, 2048, None, 300, None), (1060, 2048, Some(48), 300, Some(100))]);
        let fold = |all: &[&Frame]| { let mut f = Fold::default(); all.iter().for_each(|l| f.add(l)); f.done(1000).unwrap() };
        assert_eq!((fold(&[&back[1], &back[2]]).wrote, fold(&[&back[1], &back[2]]).apps[0].wrote), (None, None));
        let still = Frame { disk: 0, wrote: None, apps: Vec::new(), ..back[1].clone() };
        let one = fold(&[&still, &back[2]]);
        assert_eq!((one.disk, one.wrote, one.apps[0].wrote), (1024, Some(24), Some(50)));
    }

    #[test]
    fn damage_costs_only_the_block_it_is_in() {
        let mut names = Names::default();
        let blocks: Vec<Vec<u8>> = (0..3).map(|b| write(&[look(1000 + b * 60, &mut names)], &names)).collect();
        let good = blocks.concat();
        assert_eq!(all(&good).0.len(), 3);
        let cut = [&blocks[0][..blocks[0].len() - 9], &blocks[1], &blocks[2]].concat();
        assert_eq!(all(&cut).0.iter().map(|f| f.at).collect::<Vec<_>>(), [1060, 1120]);
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x5A;
            assert!(all(&bad).0.len() >= 2, "byte {i}");
        }
        for end in 0..good.len() {
            all(&good[..end]);
        }
        assert!(all(&[0xAD, 0xA5, 1, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 1]).0.is_empty());
    }

    #[test]
    fn a_long_name_is_cut_between_letters() {
        let long = "ş".repeat(60);
        assert_eq!(cut(&long).len(), 64);
        assert_eq!(cut(&format!("a{long}")).len(), 63);
        assert_eq!(cut("kısa"), "kısa");
    }

    #[test]
    fn many_looks_make_one_with_the_mean_and_the_most() {
        let mut names = Names::default();
        let mut f = Fold::default();
        assert!(f.clone().done(1000).is_none());
        for i in 0..4 {
            let mut l = look(100 + i, &mut names);
            (l.cpu, l.cpu_top, l.cpu_temp) = (10 * i as u8, 10 * i as u8, if i == 2 { 80 } else { NONE });
            if i > 0 {
                l.apps.truncate(1);
            }
            f.add(&l);
        }
        let one = f.done(16_000).unwrap();
        assert_eq!((one.at, one.cpu, one.cpu_top, one.gpu, one.cpu_temp, one.gpu_temp), (100, 15, 30, 90, 80, NONE));
        assert_eq!((one.disk, one.apps.len()), (2048, 2));
        assert_eq!((one.apps[0].cpu, one.apps[0].gpu), (310, 88));
        assert_eq!((one.apps[1].mem, one.apps[1].gpu), (53, NONE));
    }

    #[test]
    fn readings_are_kept_whole() {
        assert_eq!((whole(None), whole(Some(f64::NAN)), whole(Some(-3.0))), (NONE, NONE, NONE));
        assert_eq!((whole(Some(61.6)), whole(Some(0.0)), whole(Some(9e9))), (62, 0, 200));
    }

    #[test]
    fn the_busiest_is_what_strains_the_pc_most() {
        let app = |cpu, mem, gpu| AppUse { name: 0, cpu, mem, gpu, ..AppUse::default() };
        let (game, hoard, scan) = (app(150, 3000, 90), app(5, 9000, NONE), app(120, 200, 0));
        assert!(strain(&game, 16_000) > strain(&hoard, 16_000) && strain(&hoard, 16_000) > strain(&scan, 16_000));
    }
}
