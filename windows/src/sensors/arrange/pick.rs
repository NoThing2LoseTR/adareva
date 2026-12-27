use std::collections::HashSet;
use std::sync::Arc;

use super::super::hwinfo::Entry;
use super::super::panel;
use super::scan::Scan;

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub key: String,
    pub plain: (String, String),
    pub shown: (String, String),
}

const FRAMES: [(&str, &str); 2] = [("F0000FF0_0\\Other0", "Framerate Presented (avg)"), ("F0000FF0_0\\Other20", "Frame Time Presented (avg)")];

fn told_by_windows(field: &str) -> bool {
    field.starts_with("net.") || field == "ram.used"
}

fn sent(scan: &Scan) -> Vec<Entry> {
    let one = |r: &super::scan::Reading| {
        let s = &scan.sensors[r.sensor];
        Entry { sensor: s.shown.clone(), label: r.shown.clone(), value: format!("{:.3} {}", r.value, r.unit), raw: r.value.to_string(), plain: Some(Arc::new((s.plain.clone(), r.plain.clone()))) }
    };
    scan.readings.iter().map(one).collect()
}

pub fn picks(scan: &Scan, disks: bool) -> Vec<Pick> {
    let all = sent(scan);
    let place = |e: &Entry| all.iter().position(|a| std::ptr::eq(a, e));
    let mut wanted: HashSet<usize> = panel::RULES.iter().filter(|r| !told_by_windows(r.field)).flat_map(|r| panel::ticked(&all, r)).filter_map(place).collect();
    wanted.extend(panel::fan_entries(&all).filter_map(place).take(MOST_FANS));
    wanted.extend(panel::sticks(&all, &Default::default()).iter().filter_map(|d| place(d.from)));
    if disks {
        wanted.extend(panel::disk_entries(&all).filter_map(place));
    }
    let mut wanted: Vec<usize> = wanted.into_iter().collect();
    wanted.sort_unstable();
    let mut out: Vec<Pick> = wanted
        .into_iter()
        .map(|i| {
            let (r, plain) = (&scan.readings[i], all[i].plain.as_deref().cloned().unwrap_or_default());
            Pick { key: format!("{}\\{}", scan.sensors[r.sensor].key(), r.key), plain, shown: (all[i].sensor.clone(), all[i].label.clone()) }
        })
        .collect();
    for (key, label) in FRAMES {
        if !out.iter().any(|p| p.key == key) {
            let name = ("PresentMon".to_string(), label.to_string());
            out.push(Pick { key: key.into(), plain: name.clone(), shown: name });
        }
    }
    out
}

const MOST_FANS: usize = 10;

pub fn missing(scan: &Scan) -> Vec<&'static str> {
    let all = sent(scan);
    panel::RULES.iter().filter(|r| !told_by_windows(r.field) && !r.field.starts_with("fps.") && panel::ticked(&all, r).is_empty()).map(|r| r.field).collect()
}

pub fn is_enough(scan: &Scan) -> bool {
    scan.sensors.iter().any(|s| s.plain.starts_with("CPU ["))
}
