use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::News;
use crate::events::{AppEvent, EventSender};
use crate::log;
use scan::lock;
use tree::{ALL, Tree, What};

const KEPT: &str = "disk-alani.json";

pub mod kind;
pub mod map;
pub mod page;
pub mod place;
pub mod scan;
pub mod tree;

const TELL: Duration = Duration::from_millis(500);
const IN_A_GAME: Duration = Duration::from_millis(30);

pub struct Look {
    pub tree: Mutex<Tree>,
    stop: AtomicBool,
    over: AtomicBool,
    news: AtomicU64,
    pub disks: Vec<Space>,
    binning: AtomicBool,
    binned: AtomicU64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub name: String,
    pub free: u64,
    pub all: u64,
}

impl Look {
    pub fn over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }

    pub fn news(&self) -> u64 {
        self.news.load(Ordering::Acquire)
    }

    pub fn full(&self) -> u64 {
        self.disks.iter().map(|d| d.all.saturating_sub(d.free)).sum()
    }

    pub fn binning(&self) -> bool {
        self.binning.load(Ordering::Acquire)
    }

    pub fn binned(&self) -> u64 {
        self.binned.load(Ordering::Acquire)
    }

    pub fn unseen(&self, t: &Tree) -> u64 {
        self.full().saturating_sub(t.a_dir(tree::ALL).map_or(0, |d| d.size) + t.gone)
    }

    fn tell(&self, tx: &EventSender) {
        self.news.fetch_add(1, Ordering::AcqRel);
        tx.send(AppEvent::Upkeep(News::Disk));
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

pub fn begin(tx: &EventSender) -> Arc<Look> {
    let disks = place::disks();
    let spaces = disks.iter().filter_map(|(_, name)| super::facts::space(std::path::Path::new(&format!(r"{name}\"))).map(|(free, all)| Space { name: name.clone(), free, all })).collect();
    let look = Arc::new(Look { tree: Mutex::new(Tree::new()), stop: AtomicBool::new(false), over: AtomicBool::new(false), news: AtomicU64::new(1), disks: spaces, binning: AtomicBool::new(false), binned: AtomicU64::new(0) });
    let (at_work, tx) = (look.clone(), tx.clone());
    let spawned = std::thread::Builder::new().name("disk".into()).spawn(move || {
        let look = &at_work;
        let game = AtomicBool::new(false);
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            let teller = s.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    std::thread::park_timeout(TELL);
                    game.store(crate::monitors::game_holds_screen(), Ordering::Relaxed);
                    if !done.load(Ordering::Acquire) && !look.stop.load(Ordering::Acquire) {
                        look.tell(&tx);
                    }
                }
            });
            scan::run(&look.tree, &look.stop, disks, || if game.load(Ordering::Relaxed) { IN_A_GAME } else { Duration::ZERO });
            if !look.stop.load(Ordering::Acquire) {
                keep(&lock(&look.tree));
            }
            done.store(true, Ordering::Release);
            teller.thread().unpark();
        });
        look.over.store(true, Ordering::Release);
        look.tell(&tx);
    });
    if let Err(e) = spawned {
        log::debug(&format!("disk: {e}"));
        look.over.store(true, Ordering::Release);
    }
    look
}

fn keep(t: &Tree) {
    let disk = super::facts::system_drive().to_string_lossy().trim_end_matches('\\').to_string();
    let Some(of) = t.find(&[disk]) else { return };
    let kinds: serde_json::Map<String, serde_json::Value> = t.by_kind(of).into_iter().map(|(k, size)| (k.code().to_string(), size.into())).collect();
    if let Err(e) = std::fs::write(crate::config::data_dir().join(KEPT), serde_json::Value::from(kinds).to_string()) {
        log::debug(&format!("disk: {e}"));
    }
}

pub fn kept() -> Vec<(kind::Kind, u64)> {
    std::fs::read_to_string(crate::config::data_dir().join(KEPT)).map(|t| kept_in(&t)).unwrap_or_default()
}

fn kept_in(text: &str) -> Vec<(kind::Kind, u64)> {
    let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    let mut all: Vec<_> = all.iter().filter_map(|(k, v)| Some((kind::Kind::of_code(k)?, v.as_u64()?))).collect();
    all.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    all
}

pub fn recycle(look: &Arc<Look>, what: What, tx: &EventSender) -> bool {
    let Some(path) = path_of(&lock(&look.tree), what) else { return false };
    if look.binning.swap(true, Ordering::AcqRel) {
        return false;
    }
    let (over, tx, at) = (look.clone(), tx.clone(), path.clone());
    let free = move |at: &str| super::facts::space(std::path::Path::new(at.get(..3)?)).map(|(free, _)| free);
    let before = free(&path);
    let begun = crate::taskbar::bin::recycle_then(path, move || {
        if std::fs::symlink_metadata(&at).is_err() {
            let mut t = lock(&over.tree);
            let was = t.gone;
            match what {
                What::Dir(d) => t.drop_dir(d),
                What::File(f) => t.drop_file(f),
                What::Rest => {}
            }
            let much = t.gone - was;
            if !matches!((before, free(&at)), (Some(b), Some(now)) if now.saturating_sub(b) > much / 2) {
                over.binned.fetch_add(much, Ordering::AcqRel);
            }
        }
        over.binning.store(false, Ordering::Release);
        over.tell(&tx);
    });
    if !begun {
        look.binning.store(false, Ordering::Release);
    }
    begun
}

fn path_of(t: &Tree, what: What) -> Option<String> {
    let free = match what {
        What::Dir(d) => t.whole_may_go(d),
        What::File(f) => t.kind_of(f).free(),
        What::Rest => false,
    };
    free.then(|| path(t, what)).flatten()
}

pub fn path(t: &Tree, what: What) -> Option<String> {
    match what {
        What::Dir(d) if d != ALL => Some(place::path(&t.way(d))),
        What::File(f) => {
            let mut way = t.way(t.a_file(f)?.dir);
            way.push(t.file_name(f));
            Some(place::path(&way))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kind::Kind;

    #[test]
    fn what_was_kept_is_read_again_and_nonsense_is_nothing() {
        assert_eq!(kept_in(r#"{"video": 5, "game": 9, "elf": 3, "own": "x"}"#), [(Kind::Game, 9), (Kind::Video, 5)]);
        assert!(kept_in("[1]").is_empty() && kept_in("").is_empty());
    }
}
