use std::collections::{HashMap, HashSet};

pub const DISMISS_TOMBSTONE_MS: u64 = 5_000;

#[derive(Clone, Debug, PartialEq)]
pub struct NotifItem {
    pub id: u32,
    pub aumid: String,
    pub app: String,
    pub title: String,
    pub body: String,
    pub at_ms: i64,
}

#[derive(Default)]
pub struct NotifStore {
    pub items: Vec<NotifItem>,
}

impl NotifStore {
    pub fn upsert(&mut self, n: NotifItem) -> bool {
        match self.items.iter_mut().find(|i| i.id == n.id) {
            Some(i) => {
                *i = n;
                false
            }
            None => {
                self.items.push(n);
                true
            }
        }
    }

    pub fn remove(&mut self, id: u32) {
        self.items.retain(|i| i.id != id);
    }

    pub fn clear(&mut self) -> Vec<u32> {
        self.items.drain(..).map(|i| i.id).collect()
    }

    pub fn grouped(&self) -> Vec<(String, Vec<&NotifItem>)> {
        let mut sorted: Vec<&NotifItem> = self.items.iter().collect();
        sorted.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(b.id.cmp(&a.id)));
        let mut out: Vec<(String, Vec<&NotifItem>)> = Vec::new();
        for i in sorted {
            match out.iter_mut().find(|(app, _)| *app == i.app) {
                Some((_, v)) => v.push(i),
                None => out.push((i.app.clone(), vec![i])),
            }
        }
        out
    }

    pub fn sync(&mut self, current_ids: &HashSet<u32>) {
        self.items.retain(|i| current_ids.contains(&i.id));
    }
}

#[derive(Default, Debug)]
pub struct DismissTracker {
    pending: HashMap<u32, u64>,
    suppressed_popups: HashSet<u32>,
}

impl DismissTracker {
    pub fn mark(&mut self, id: u32, now_ms: u64) {
        self.pending.insert(id, now_ms);
        self.suppressed_popups.insert(id);
    }

    pub fn mark_all(&mut self, ids: impl IntoIterator<Item = u32>, now_ms: u64) {
        for id in ids {
            self.mark(id, now_ms);
        }
    }

    pub fn prune(&mut self, now_ms: u64) -> bool {
        let before = self.pending.len();
        self.pending.retain(|_, at| now_ms.saturating_sub(*at) < DISMISS_TOMBSTONE_MS);
        self.pending.len() != before
    }

    pub fn has_pending(&self, now_ms: u64) -> bool {
        self.pending.values().any(|at| now_ms.saturating_sub(*at) < DISMISS_TOMBSTONE_MS)
    }

    pub fn filter(&mut self, items: &[NotifItem], now_ms: u64) -> Vec<NotifItem> {
        self.prune(now_ms);
        let present: HashSet<u32> = items.iter().map(|i| i.id).collect();
        self.suppressed_popups.retain(|id| self.pending.contains_key(id) || present.contains(id));
        items.iter().filter(|i| !self.pending.contains_key(&i.id)).cloned().collect()
    }

    pub fn was_dismissed(&self, id: u32) -> bool {
        self.suppressed_popups.contains(&id)
    }
}

pub fn muted_with(muted: &[String], app: &str) -> Vec<String> {
    let mut out = muted.to_vec();
    if !is_muted(app, muted) {
        out.push(app.to_string());
    }
    out
}

pub fn is_muted(app: &str, muted: &[String]) -> bool {
    muted.iter().any(|m| m.eq_ignore_ascii_case(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: u32, app: &str, at: i64) -> NotifItem {
        NotifItem { id, aumid: format!("{app}.id"), app: app.into(), title: format!("t{id}"), body: String::new(), at_ms: at }
    }

    #[test]
    fn upsert_reports_new_only_once() {
        let mut s = NotifStore::default();
        assert!(s.upsert(n(1, "Mail", 10)));
        assert!(!s.upsert(n(1, "Mail", 10)));
        assert_eq!(s.items.len(), 1);
    }

    #[test]
    fn grouped_orders_apps_by_newest() {
        let mut s = NotifStore::default();
        for x in [n(1, "Mail", 10), n(2, "Chat", 30), n(3, "Mail", 20)] {
            s.upsert(x);
        }
        let g = s.grouped();
        assert_eq!(g.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["Chat", "Mail"]);
        assert_eq!(g[1].1.iter().map(|i| i.id).collect::<Vec<_>>(), [3, 1]);
    }

    #[test]
    fn sync_drops_missing() {
        let mut s = NotifStore::default();
        s.upsert(n(1, "Mail", 10));
        s.upsert(n(2, "Mail", 20));
        s.sync(&HashSet::from([2]));
        assert_eq!(s.items.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn clear_returns_every_id() {
        let mut s = NotifStore::default();
        s.upsert(n(1, "Mail", 10));
        s.upsert(n(2, "Chat", 20));
        let mut ids = s.clear();
        ids.sort();
        assert_eq!(ids, [1, 2]);
        assert!(s.items.is_empty());
    }

    #[test]
    fn muting_adds_an_app_once() {
        let m = muted_with(&["Mail".to_string()], "mail");
        assert_eq!(m, ["Mail"]);
        assert_eq!(muted_with(&m, "Teams"), ["Mail", "Teams"]);
    }

    #[test]
    fn muted_match_is_case_insensitive() {
        let muted = ["WhatsApp".to_string()];
        assert!(is_muted("whatsapp", &muted));
        assert!(!is_muted("WhatsApp Beta", &muted));
    }

    #[test]
    fn dismiss_tracker_suppresses_stale_ids_but_allows_brand_new_ones() {
        let mut t = DismissTracker::default();
        t.mark_all([1, 2], 1_000);
        let stale = [n(1, "Mail", 10), n(2, "Chat", 20), n(3, "Mail", 30)];
        let kept = t.filter(&stale, 1_500);
        assert_eq!(kept.iter().map(|i| i.id).collect::<Vec<_>>(), [3]);
        assert!(t.was_dismissed(1));
        assert!(t.was_dismissed(2));
        assert!(!t.was_dismissed(3));
    }

    #[test]
    fn dismiss_tracker_expires_tombstones_and_keeps_popup_suppression_for_stubborn_items() {
        let mut t = DismissTracker::default();
        t.mark_all([1, 2], 1_000);
        let after = [n(2, "Chat", 20)];
        let kept = t.filter(&after, 1_000 + DISMISS_TOMBSTONE_MS);
        assert_eq!(kept.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
        assert!(!t.was_dismissed(1), "gone from Windows so cleaned up");
        assert!(t.was_dismissed(2), "still present so must not re-popup");
        assert!(t.filter(&[], 1_000 + DISMISS_TOMBSTONE_MS + 100).is_empty());
        assert!(!t.was_dismissed(2));
    }
}
