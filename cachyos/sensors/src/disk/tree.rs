use super::kind::{self, Kind};
use super::place;

pub const SMALL: u64 = 1 << 20;
pub const ALL: u32 = 0;

#[derive(Clone, Copy)]
struct Name {
    at: u32,
    len: u16,
}

pub struct Dir {
    name: Name,
    pub up: u32,
    pub size: u64,
    pub kind: Kind,
    pub fixed: bool,
}

pub struct File {
    name: Name,
    pub dir: u32,
    pub size: u64,
    pub changed: i64,
}

#[derive(Default)]
pub struct Tree {
    names: String,
    dirs: Vec<Dir>,
    files: Vec<File>,
    pub count: u64,
    pub closed: u32,
    pub gone: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Dir(u32),
    File(u32),
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub what: What,
    pub size: u64,
}

impl Tree {
    pub fn new() -> Tree {
        let mut t = Tree::default();
        t.dir(ALL, "");
        (t.dirs[0].kind, t.dirs[0].fixed) = (Kind::Whole, true);
        t
    }

    fn keep(&mut self, name: &str) -> Name {
        let at = self.names.len() as u32;
        self.names.push_str(name);
        Name { at, len: name.len() as u16 }
    }

    fn text(&self, n: Name) -> &str {
        &self.names[n.at as usize..n.at as usize + usize::from(n.len)]
    }

    pub fn dir(&mut self, up: u32, name: &str) -> u32 {
        let (kind, fixed) = if self.dirs.is_empty() { (Kind::Whole, true) } else { place::of_dir(&self.way(up), self.dirs[up as usize].kind, name) };
        let name = self.keep(name);
        self.dirs.push(Dir { name, up, size: 0, kind, fixed });
        self.dirs.len() as u32 - 1
    }

    pub fn file(&mut self, dir: u32, name: &str, size: u64, changed: i64) {
        let name = self.keep(name);
        self.files.push(File { name, dir, size, changed });
    }

    pub fn grow(&mut self, dir: u32, size: u64) {
        self.each_above(dir, |d| d.size += size);
    }

    fn shrink(&mut self, dir: u32, size: u64) {
        self.each_above(dir, |d| d.size = d.size.saturating_sub(size));
    }

    fn each_above(&mut self, dir: u32, f: impl Fn(&mut Dir)) {
        let mut at = dir;
        loop {
            let d = &mut self.dirs[at as usize];
            f(d);
            if at == ALL {
                return;
            }
            at = d.up;
        }
    }

    pub fn a_dir(&self, i: u32) -> Option<&Dir> {
        self.dirs.get(i as usize)
    }

    pub fn a_file(&self, i: u32) -> Option<&File> {
        self.files.get(i as usize)
    }

    pub fn dir_name(&self, i: u32) -> &str {
        self.a_dir(i).map_or("", |d| self.text(d.name))
    }

    pub fn file_name(&self, i: u32) -> &str {
        self.a_file(i).map_or("", |f| self.text(f.name))
    }

    pub fn steps(&self, dir: u32) -> Vec<u32> {
        let mut steps = Vec::new();
        let mut at = dir;
        while at != ALL {
            steps.push(at);
            at = self.dirs[at as usize].up;
        }
        steps.reverse();
        steps
    }

    pub fn way(&self, dir: u32) -> Vec<&str> {
        self.steps(dir).into_iter().map(|d| self.dir_name(d)).collect()
    }

    fn inside(&self, of: u32) -> Vec<bool> {
        let mut inside = vec![false; self.dirs.len()];
        for i in 0..self.dirs.len() {
            inside[i] = i == of as usize || (i != ALL as usize && inside[self.dirs[i].up as usize]);
        }
        inside
    }

    pub fn largest(&self, of: u32, most: usize) -> (Vec<u32>, u64) {
        let inside = self.inside(of);
        let mut all: Vec<u32> = (0..self.files.len() as u32).filter(|&i| self.files[i as usize].size > 0 && inside[self.files[i as usize].dir as usize]).collect();
        let by_size = |&i: &u32| (std::cmp::Reverse(self.files[i as usize].size), i);
        if all.len() > most {
            all.select_nth_unstable_by_key(most, by_size);
            all.truncate(most);
        }
        all.sort_unstable_by_key(by_size);
        let told: u64 = all.iter().map(|&i| self.files[i as usize].size).sum();
        (all, self.dirs.get(of as usize).map_or(0, |d| d.size).saturating_sub(told))
    }

    pub fn parts(&self, of: &[u32], most: usize) -> Vec<Vec<Part>> {
        let mut nth = vec![usize::MAX; self.dirs.len()];
        for (n, &d) in of.iter().enumerate() {
            nth[d as usize] = n;
        }
        let mut all: Vec<Vec<Part>> = vec![Vec::new(); of.len()];
        for (i, d) in self.dirs.iter().enumerate().skip(1) {
            if d.size > 0
                && let Some(list) = all.get_mut(nth[d.up as usize])
            {
                list.push(Part { what: What::Dir(i as u32), size: d.size });
            }
        }
        for (i, f) in self.files.iter().enumerate() {
            if f.size > 0
                && let Some(list) = all.get_mut(nth[f.dir as usize])
            {
                list.push(Part { what: What::File(i as u32), size: f.size });
            }
        }
        for (list, &of) in all.iter_mut().zip(of) {
            list.sort_by_key(|p| std::cmp::Reverse(p.size));
            list.truncate(most);
            let rest = self.dirs[of as usize].size.saturating_sub(list.iter().map(|p| p.size).sum());
            if rest > 0 {
                list.push(Part { what: What::Rest, size: rest });
            }
        }
        all
    }

    pub fn find(&self, way: &[String]) -> Option<u32> {
        way.iter().try_fold(ALL, |up, name| self.dirs.iter().enumerate().skip(1).find(|(_, d)| d.up == up && self.text(d.name) == name).map(|(i, _)| i as u32))
    }

    pub fn whole_may_go(&self, dir: u32) -> bool {
        let inside = self.inside(dir);
        dir != ALL && self.dirs.iter().zip(inside).all(|(d, inside)| !inside || (d.kind.free() && !d.fixed))
    }

    pub fn holds_games(&self, dir: u32) -> bool {
        let inside = self.inside(dir);
        self.a_dir(dir).is_some_and(|d| d.kind != Kind::Game) && self.dirs.iter().zip(inside).any(|(d, inside)| inside && d.kind == Kind::Game)
    }

    pub fn kind_of(&self, file: u32) -> Kind {
        self.a_file(file).map_or(Kind::Other, |f| kind::of_file(self.dirs[f.dir as usize].kind, self.text(f.name)))
    }

    pub fn mostly(&self, dirs: &[u32]) -> Vec<Kind> {
        let mut owner = vec![u32::MAX; self.dirs.len()];
        for (n, &d) in dirs.iter().enumerate() {
            owner[d as usize] = n as u32;
        }
        for i in 1..self.dirs.len() {
            if owner[i] == u32::MAX {
                owner[i] = owner[self.dirs[i].up as usize];
            }
        }
        let mut sums: Vec<Vec<(Kind, u64)>> = vec![Vec::new(); dirs.len()];
        for (i, f) in self.files.iter().enumerate() {
            if let Some(sums) = sums.get_mut(owner[f.dir as usize] as usize) {
                add(sums, self.kind_of(i as u32), f.size);
            }
        }
        sums.into_iter().zip(dirs).map(|(sums, &d)| sums.into_iter().max_by_key(|(_, size)| *size).filter(|(_, size)| *size > self.dirs[d as usize].size / 2).map_or(self.dirs[d as usize].kind, |(k, _)| k)).collect()
    }

    pub fn kinds_of(&self, parts: &[Part]) -> Vec<Kind> {
        let dirs: Vec<u32> = parts.iter().filter_map(|p| if let What::Dir(d) = p.what { Some(d) } else { None }).collect();
        let mut kinds = self.mostly(&dirs).into_iter();
        parts
            .iter()
            .map(|p| match p.what {
                What::Dir(_) => kinds.next().unwrap_or(Kind::Other),
                What::File(f) => self.kind_of(f),
                What::Rest => Kind::Other,
            })
            .collect()
    }

    pub fn by_kind(&self, of: u32) -> Vec<(Kind, u64)> {
        let inside = self.inside(of);
        let mut small: Vec<u64> = self.dirs.iter().map(|d| d.size).collect();
        for d in self.dirs.iter().skip(1) {
            small[d.up as usize] = small[d.up as usize].saturating_sub(d.size);
        }
        let mut sums = Vec::new();
        for (i, f) in self.files.iter().enumerate() {
            small[f.dir as usize] = small[f.dir as usize].saturating_sub(f.size);
            if inside[f.dir as usize] {
                add(&mut sums, self.kind_of(i as u32), f.size);
            }
        }
        for ((d, small), inside) in self.dirs.iter().zip(small).zip(inside) {
            if inside {
                add(&mut sums, d.kind, small);
            }
        }
        sums.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
        sums
    }

    pub fn drop_file(&mut self, i: u32) {
        let Some(f) = self.files.get_mut(i as usize) else { return };
        let (dir, size) = (f.dir, std::mem::take(&mut f.size));
        self.shrink(dir, size);
        self.gone += size;
        self.count = self.count.saturating_sub(1);
    }

    pub fn drop_dir(&mut self, i: u32) {
        if i == ALL || self.a_dir(i).is_none() {
            return;
        }
        let inside = self.inside(i);
        let size = self.dirs[i as usize].size;
        self.shrink(i, size);
        self.gone += size;
        for (d, _) in self.dirs.iter_mut().zip(&inside).filter(|(_, inside)| **inside) {
            d.size = 0;
        }
        for f in &mut self.files {
            if inside[f.dir as usize] {
                f.size = 0;
            }
        }
    }
}

fn add(sums: &mut Vec<(Kind, u64)>, kind: Kind, size: u64) {
    if size == 0 {
        return;
    }
    match sums.iter_mut().find(|(k, _)| *k == kind) {
        Some((_, sum)) => *sum += size,
        None => sums.push((kind, size)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    fn tree() -> (Tree, [u32; 4]) {
        let mut t = Tree::new();
        let disk = t.dir(ALL, "D:");
        let a = t.dir(disk, "Films");
        let b = t.dir(a, "Old");
        let c = t.dir(disk, "Ağaç");
        for (dir, name, mb) in [(a, "a.mkv", 30), (b, "b.mkv", 50), (c, "c.zip", 40), (disk, "d.iso", 10)] {
            t.file(dir, name, mb * MB, 1_700_000_000);
            t.grow(dir, mb * MB);
            t.count += 1;
        }
        t.grow(a, 3 * MB);
        (t, [disk, a, b, c])
    }

    #[test]
    fn a_folder_is_as_large_as_all_that_is_in_it() {
        let (t, [disk, a, b, c]) = tree();
        let mb = |i: u32| t.a_dir(i).unwrap().size / MB;
        assert_eq!([mb(ALL), mb(disk), mb(a), mb(b), mb(c)], [133, 133, 83, 50, 40]);
        assert_eq!((t.way(b), t.steps(ALL)), (vec!["D:", "Films", "Old"], vec![]));
        assert_eq!(t.dir_name(c), "Ağaç");
    }

    #[test]
    fn files_come_from_the_largest_down_however_deep_they_are() {
        let (t, [_, a, ..]) = tree();
        let names = |of, most| t.largest(of, most).0.into_iter().map(|i| t.file_name(i)).collect::<Vec<_>>();
        assert_eq!(names(ALL, 9), ["b.mkv", "c.zip", "a.mkv", "d.iso"]);
        assert_eq!(names(a, 9), ["b.mkv", "a.mkv"]);
        assert_eq!((names(ALL, 1), t.largest(ALL, 1).1 / MB), (vec!["b.mkv"], 83));
        assert_eq!(t.largest(ALL, 9).1 / MB, 3, "the small ones");
    }

    #[test]
    fn a_folder_is_told_by_its_parts_which_add_up() {
        let (t, [disk, a, _, c]) = tree();
        let parts = t.parts(&[disk], 9).remove(0);
        assert_eq!(parts.iter().map(|p| p.size / MB).collect::<Vec<_>>(), [83, 40, 10]);
        assert_eq!((parts[0].what, parts[1].what), (What::Dir(a), What::Dir(c)));
        for of in [ALL, disk, a, c] {
            for most in [1, 2, 9] {
                assert_eq!(t.parts(&[of], most)[0].iter().map(|p| p.size).sum::<u64>(), t.a_dir(of).unwrap().size);
            }
        }
        let both = t.parts(&[c, a], 9);
        assert_eq!((both[0].len(), both[1].last().unwrap()), (1, &Part { what: What::Rest, size: 3 * MB }));
        let way = |names: &[&str]| t.find(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!((way(&["D:", "Films"]), way(&["D:", "Filmler"]), way(&[])), (Some(a), None, Some(ALL)));
    }

    #[test]
    fn a_folder_wears_the_kind_that_fills_most_of_it() {
        let (t, [disk, a, b, c]) = tree();
        assert_eq!(t.mostly(&[a, c]), [Kind::Video, Kind::Download]);
        assert_eq!((t.mostly(&[disk]), t.mostly(&[b])), (vec![Kind::Video], vec![Kind::Video]));
        let sums = t.by_kind(ALL);
        assert_eq!(sums.iter().map(|(k, s)| (*k, s / MB)).collect::<Vec<_>>(), [(Kind::Video, 80), (Kind::Download, 50), (Kind::Other, 3)]);
        assert_eq!(sums.iter().map(|(_, s)| s).sum::<u64>(), t.a_dir(ALL).unwrap().size);
        assert_eq!(t.by_kind(c), [(Kind::Download, 40 * MB)]);
    }

    #[test]
    fn what_was_deleted_is_in_no_list_and_no_size() {
        let (mut t, [disk, a, b, _]) = tree();
        t.drop_file(1);
        assert_eq!((t.a_dir(ALL).unwrap().size / MB, t.a_dir(b).unwrap().size), (83, 0));
        t.drop_dir(a);
        assert_eq!((t.a_dir(disk).unwrap().size / MB, t.gone / MB), (50, 83));
        let names = t.largest(ALL, 9).0.into_iter().map(|i| t.file_name(i)).collect::<Vec<_>>();
        assert_eq!(names, ["c.zip", "d.iso"]);
        assert_eq!(t.parts(&[disk], 9)[0].len(), 2);
        t.drop_dir(ALL);
        assert_eq!((t.a_dir(ALL).unwrap().size / MB, t.gone / MB), (50, 83), "all disks are never deleted");
    }
}
