use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use super::place::{self, Seen};
use super::tree::{ALL, SMALL, Tree};

const HANDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worth {
    Dir,
    File(u64, i64),
    Nothing,
}

#[derive(Default)]
struct Todo {
    dirs: Vec<(u32, PathBuf)>,
    busy: usize,
}

pub fn changed(meta: &Metadata) -> i64 {
    const FIRST: i64 = 631_152_000;
    let at = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    if at < FIRST { 0 } else { at }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn run(tree: &Mutex<Tree>, stop: &AtomicBool, disks: Vec<(PathBuf, String)>, wait: impl Fn() -> Duration + Sync) {
    let todo = Mutex::new(Todo::default());
    let more = Condvar::new();
    let seen = Seen::new(&disks);
    {
        let mut t = lock(tree);
        lock(&todo).dirs = disks.into_iter().rev().map(|(path, name)| (t.dir(ALL, &name), path)).collect();
    }
    std::thread::scope(|s| {
        for _ in 0..HANDS {
            s.spawn(|| {
                place::quietly();
                while let Some((dir, path)) = next(&todo, &more, stop) {
                    let found = look(tree, &seen, dir, &path);
                    {
                        let mut t = lock(&todo);
                        t.busy -= 1;
                        t.dirs.extend(found);
                    }
                    more.notify_all();
                    let rest = wait();
                    if !rest.is_zero() {
                        std::thread::sleep(rest);
                    }
                }
                more.notify_all();
            });
        }
    });
}

fn next(todo: &Mutex<Todo>, more: &Condvar, stop: &AtomicBool) -> Option<(u32, PathBuf)> {
    let mut t = lock(todo);
    loop {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(d) = t.dirs.pop() {
            t.busy += 1;
            return Some(d);
        }
        if t.busy == 0 {
            return None;
        }
        t = more.wait_timeout(t, Duration::from_millis(200)).unwrap_or_else(PoisonError::into_inner).0;
    }
}

fn look(tree: &Mutex<Tree>, seen: &Seen, dir: u32, path: &Path) -> Vec<(u32, PathBuf)> {
    let Ok(all) = std::fs::read_dir(path) else {
        lock(tree).closed += 1;
        return Vec::new();
    };
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    let (mut size, mut count) = (0, 0);
    for entry in all.flatten() {
        match seen.worth(&entry) {
            Worth::Nothing => {}
            Worth::Dir => dirs.push(entry),
            Worth::File(own, changed) => {
                count += 1;
                size += own;
                if own >= SMALL {
                    files.push((entry.file_name(), own, changed));
                }
            }
        }
    }
    let mut t = lock(tree);
    for (name, size, changed) in files {
        t.file(dir, &name.to_string_lossy(), size, changed);
    }
    t.count += count;
    if size > 0 {
        t.grow(dir, size);
    }
    dirs.into_iter().map(|e| (t.dir(dir, &e.file_name().to_string_lossy()), e.path())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_looked_through_to_its_end() {
        let root = std::env::temp_dir().join(format!("adareva-disk-{}", std::process::id()));
        let deep = root.join("bir/iki/üç");
        std::fs::create_dir_all(&deep).unwrap();
        for i in 0..40 {
            std::fs::create_dir(root.join(format!("boş {i}"))).unwrap();
            std::fs::write(root.join(format!("boş {i}/a.txt")), vec![1; 5000]).unwrap();
        }
        std::fs::write(deep.join("büyük.bin"), vec![7u8; 3 << 20]).unwrap();
        std::fs::write(root.join("orta.bin"), vec![7u8; 2 << 20]).unwrap();
        std::fs::OpenOptions::new().write(true).open(root.join("orta.bin")).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(315_532_800)).unwrap();
        let tree = Mutex::new(Tree::new());
        run(&tree, &AtomicBool::new(false), vec![(root.clone(), "D:".into())], || Duration::ZERO);
        {
            let t = lock(&tree);
            let (files, small) = t.largest(ALL, 9);
            assert_eq!(files.iter().map(|&f| t.file_name(f)).collect::<Vec<_>>(), ["büyük.bin", "orta.bin"]);
            assert_eq!(t.way(t.a_file(files[0]).unwrap().dir), ["D:", "bir", "iki", "üç"]);
            assert!(t.a_file(files[0]).unwrap().changed > 1_600_000_000);
            assert_eq!(t.a_file(files[1]).unwrap().changed, 0, "1980 is no date");
            assert!((200_000..400_000).contains(&small), "{small}");
            assert_eq!((t.count, t.closed), (42, 0));
        }
        let tree = Mutex::new(Tree::new());
        run(&tree, &AtomicBool::new(true), vec![(root.clone(), "D:".into())], || Duration::ZERO);
        assert_eq!(lock(&tree).count, 0);
        run(&tree, &AtomicBool::new(false), vec![(root.join("yok"), "E:".into())], || Duration::ZERO);
        assert_eq!(lock(&tree).closed, 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
