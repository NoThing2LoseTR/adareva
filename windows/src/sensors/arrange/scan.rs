use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Memory::{FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery};
use windows::Win32::System::Threading::{OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject};
use windows::core::w;

use super::super::hwinfo;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sensor {
    pub id: u32,
    pub instance: u32,
    pub plain: String,
    pub shown: String,
}

const KINDS: [&str; 9] = ["", "Temp", "Volt", "Fan", "Current", "Power", "Clock", "Usage", "Other"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub sensor: usize,
    pub key: String,
    pub plain: String,
    pub shown: String,
    pub unit: String,
    pub value: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    pub sensors: Vec<Sensor>,
    pub readings: Vec<Reading>,
    pub at: i64,
}

impl Sensor {
    pub fn key(&self) -> String {
        format!("{:08X}_{:X}", self.id, self.instance)
    }
}

const MOST: usize = 8192;

fn text(b: &[u8]) -> String {
    let b = &b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())];
    match std::str::from_utf8(b) {
        Ok(s) => s.trim().to_string(),
        Err(_) => b.iter().map(|c| char::from(*c)).collect::<String>().trim().to_string(),
    }
}

pub fn parse(b: &[u8]) -> Option<Scan> {
    let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    if b.get(..4)? != b"HWiS" {
        return None;
    }
    let at = i64::from_le_bytes(b.get(12..20)?.try_into().ok()?);
    let part = |from: usize| -> Option<Vec<&[u8]>> {
        let (start, size, count) = (word(from)? as usize, word(from + 4)? as usize, (word(from + 8)? as usize).min(MOST));
        (0..count).map(|i| { let begin = start.checked_add(i.checked_mul(size)?)?; b.get(begin..begin.checked_add(size)?) }).collect()
    };
    let word_in = |e: &[u8], at: usize| e.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let shown = |e: &[u8], new: std::ops::Range<usize>, old: std::ops::Range<usize>| e.get(new).map(text).filter(|s| !s.is_empty()).or_else(|| e.get(old).map(text)).unwrap_or_default();
    let mut scan = Scan { at, ..Scan::default() };
    for e in part(20)? {
        scan.sensors.push(Sensor { id: word_in(e, 0)?, instance: word_in(e, 4)?, plain: text(e.get(8..136)?), shown: shown(e, 264..392, 136..264) });
    }
    for e in part(32)? {
        let (kind, sensor, number) = (word_in(e, 0)? as usize, word_in(e, 4)? as usize, word_in(e, 8)?);
        let Some(kind) = KINDS.get(kind).filter(|k| !k.is_empty()) else { continue };
        if sensor >= scan.sensors.len() {
            continue;
        }
        let value = e.get(284..292).map(|v| f64::from_le_bytes(v.try_into().unwrap_or_default()))?;
        scan.readings.push(Reading { sensor, key: format!("{kind}{}", number & 0x00FF_FFFF), plain: text(e.get(12..140)?), shown: shown(e, 316..444, 140..268), unit: shown(e, 444..460, 268..284), value });
    }
    Some(scan)
}

struct Held(HANDLE);

impl Drop for Held {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn now() -> Option<Scan> {
    unsafe {
        let map = Held(OpenFileMappingW(FILE_MAP_READ.0, false, w!("Global\\HWiNFO_SENS_SM2")).ok()?);
        let turn = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Global\\HWiNFO_SM2_MUTEX")).ok().map(Held);
        let mine = turn.as_ref().is_some_and(|m| matches!(WaitForSingleObject(m.0, 1000), WAIT_OBJECT_0 | WAIT_ABANDONED));
        let view = MapViewOfFile(map.0, FILE_MAP_READ, 0, 0, 0);
        let mut copy = Vec::new();
        if !view.Value.is_null() {
            let mut room = MEMORY_BASIC_INFORMATION::default();
            if VirtualQuery(Some(view.Value), &mut room, size_of::<MEMORY_BASIC_INFORMATION>()) > 0 {
                copy = std::slice::from_raw_parts(view.Value.cast::<u8>(), room.RegionSize.min(32 << 20)).to_vec();
            }
            let _ = UnmapViewOfFile(view);
        }
        if let Some(turn) = turn.filter(|_| mine) {
            let _ = ReleaseMutex(turn.0);
        }
        parse(&copy)
    }
}

const LOOK: Duration = Duration::from_millis(500);
const SETTLED: Duration = Duration::from_secs(5);

pub fn wait(most: Duration, mut stuck: impl FnMut() -> bool) -> Option<Scan> {
    let begun = Instant::now();
    let mut last: Option<(usize, Instant)> = None;
    while begun.elapsed() < most {
        std::thread::sleep(LOOK);
        if stuck() {
            return None;
        }
        match now().filter(|s| !s.readings.is_empty()) {
            Some(s) => match last {
                Some((count, since)) if count == s.readings.len() => {
                    if since.elapsed() >= SETTLED && s.at > 0 {
                        return Some(s);
                    }
                }
                _ => last = Some((s.readings.len(), Instant::now())),
            },
            None if begun.elapsed() > Duration::from_secs(10) && hwinfo::processes().is_empty() => return None,
            None => {}
        }
    }
    None
}

#[cfg(test)]
pub fn written(scan: &Scan) -> Vec<u8> {
    const HEAD: usize = 48;
    const SENSOR: usize = 392;
    const READING: usize = 460;
    let fixed = |s: &str, n: usize| { let mut b = s.as_bytes().to_vec(); b.resize(n, 0); b };
    let mut out = b"HWiS".to_vec();
    out.extend([2u32, 1].iter().flat_map(|w| w.to_le_bytes()));
    out.extend(scan.at.to_le_bytes());
    let readings = HEAD + scan.sensors.len() * SENSOR;
    out.extend([HEAD, SENSOR, scan.sensors.len(), readings, READING, scan.readings.len(), 2000].iter().flat_map(|w| (*w as u32).to_le_bytes()));
    for s in &scan.sensors {
        out.extend([s.id, s.instance].iter().flat_map(|w| w.to_le_bytes()));
        out.extend([fixed(&s.plain, 128), vec![b'?'; 127], vec![0], fixed(&s.shown, 128)].concat());
    }
    for r in &scan.readings {
        let split = r.key.find(|c: char| c.is_ascii_digit()).unwrap();
        let kind = KINDS.iter().position(|k| *k == &r.key[..split]).unwrap() as u32;
        let number: u32 = r.key[split..].parse().unwrap();
        out.extend([kind, r.sensor as u32, kind << 24 | number].iter().flat_map(|w| w.to_le_bytes()));
        out.extend([fixed(&r.plain, 128), vec![b'?'; 127], vec![0], vec![0xB0, b'C'], vec![0; 14]].concat());
        out.extend([r.value; 4].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([fixed(&r.shown, 128), fixed(&r.unit, 16)].concat());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Scan {
        Scan {
            sensors: vec![
                Sensor { id: 0xF000_0400, instance: 0, plain: "CPU [#0]: Intel Core i5-14600K: DTS".into(), shown: "CPU [#0]: Intel Core i5-14600K: DTS".into() },
                Sensor { id: 0xF300_0005, instance: 11, plain: "System: Board".into(), shown: "Sistem: Board".into() },
            ],
            readings: vec![
                Reading { sensor: 0, key: "Temp510".into(), plain: "CPU Package".into(), shown: "CPU Tümü".into(), unit: "°C".into(), value: 41.5 },
                Reading { sensor: 1, key: "Other3".into(), plain: "Physical Memory Used".into(), shown: "Kullanılan Fiziksel Bellek".into(), unit: "MB".into(), value: 9000.0 },
            ],
            at: 1_766_800_000,
        }
    }

    #[test]
    fn the_list_is_read_as_hwinfo_lays_it_out() {
        let s = parse(&written(&some())).unwrap();
        assert_eq!(s, some());
        assert_eq!((s.sensors[0].key(), s.sensors[1].key()), ("F0000400_0".into(), "F3000005_B".into()));
    }

    #[test]
    fn a_list_of_an_older_hwinfo_has_no_words_in_utf_8() {
        let new = written(&some());
        let (sensors, readings) = (48, 48 + 2 * 392);
        let mut old = new[..48].to_vec();
        for i in 0..2 {
            old.extend(&new[sensors + i * 392..sensors + i * 392 + 264]);
        }
        for i in 0..2 {
            old.extend(&new[readings + i * 460..readings + i * 460 + 316]);
        }
        for (at, v) in [(24, 264u32), (32, 48 + 2 * 264), (36, 316)] {
            old[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        let s = parse(&old).unwrap();
        assert_eq!((s.readings[0].plain.as_str(), s.readings[0].unit.as_str(), s.readings[0].value), ("CPU Package", "°C", 41.5));
    }

    #[test]
    fn what_isnt_a_whole_list_is_none() {
        let good = written(&some());
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&good[..good.len() - 1]), None, "cut short");
        assert_eq!(parse(&[b"DEAD".as_slice(), &good[4..]].concat()), None, "HWiNFO has closed it");
        for at in [20, 24, 28, 32, 36, 40] {
            let mut bad = good.clone();
            bad[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            let _ = parse(&bad);
        }
        let mut bad = good.clone();
        bad[48 + 2 * 392 + 4] = 9;
        assert_eq!(parse(&bad).unwrap().readings.len(), 1);
    }
}
