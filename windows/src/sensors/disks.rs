use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{HSTRING, PCWSTR};

const QUERY_PROPERTY: u32 = 0x002D_1400;
const KEEP: Duration = Duration::from_secs(60);

pub fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

pub fn same_disk(sensor: &str, model: &str) -> bool {
    let m = squash(model);
    m.len() >= 6 && squash(sensor).contains(&m)
}

fn text_at(buf: &[u8], at: u32) -> String {
    let at = at as usize;
    if at == 0 || at >= buf.len() {
        return String::new();
    }
    let end = buf[at..].iter().position(|b| *b == 0).map_or(buf.len(), |n| at + n);
    String::from_utf8_lossy(&buf[at..end]).trim().to_string()
}

struct Asked(HANDLE);

impl Asked {
    fn open(path: &str) -> Option<Asked> {
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        unsafe { CreateFileW(PCWSTR(path.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok().map(Asked)
    }

    fn drive(letter: char) -> Option<Asked> {
        Asked::open(&format!(r"\\.\{letter}:"))
    }

    fn ask(&self, code: u32, question: &[u8], most: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; most];
        let mut got = 0u32;
        unsafe { DeviceIoControl(self.0, code, (!question.is_empty()).then(|| question.as_ptr().cast()), question.len() as u32, Some(buf.as_mut_ptr().cast()), buf.len() as u32, Some(&mut got), None) }.ok()?;
        buf.truncate(got as usize);
        Some(buf)
    }

    fn property(&self, property: u8, most: usize) -> Option<Vec<u8>> {
        let mut query = [0u8; 12];
        query[0] = property;
        self.ask(QUERY_PROPERTY, &query, most)
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn model_of(letter: char) -> Option<String> {
    let buf = Asked::drive(letter)?.property(0, 1024)?;
    let buf = buf.as_slice();
    if buf.len() < 20 {
        return None;
    }
    let word = |at: usize| u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
    let vendor = text_at(buf, word(12));
    let product = text_at(buf, word(16));
    let model = format!("{vendor} {product}").trim().to_string();
    (!model.is_empty()).then_some(model)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub model: String,
    pub label: String,
    pub system: bool,
    pub spins: bool,
}

const NAMELESS: &[&str] = &["yerel disk", "local disk"];

pub fn short_model(model: &str) -> String {
    const LEFT_OUT: &[&str] = &["samsung", "ssd", "nvme", "wdc", "wd", "western", "digital", "seagate", "crucial", "kingston", "sandisk", "corsair", "toshiba", "hitachi", "intel", "micron", "sk", "hynix", "adata", "lexar", "msi", "gigabyte", "ata", "usb", "device", "disk"];
    let size = |w: &str| w.len() > 2 && w[..w.len() - 2].chars().all(|c| c.is_ascii_digit() || c == '.') && (w.ends_with("GB") || w.ends_with("TB"));
    let left: Vec<&str> = model.split_whitespace().filter(|w| !LEFT_OUT.contains(&w.to_lowercase().as_str()) && !size(w)).collect();
    let short = left.join(" ");
    let short = if short.is_empty() { model.trim().to_string() } else { short };
    short.chars().take(14).collect::<String>().trim_end().to_string()
}

impl Drive {
    pub fn shown(&self) -> String {
        let label = self.label.trim();
        let named = !label.is_empty() && !NAMELESS.contains(&label.to_lowercase().as_str());
        let name = if named {
            label.chars().take(14).collect()
        } else if self.system {
            "Windows".to_string()
        } else {
            short_model(&self.model)
        };
        format!("{}: {name}", self.letter).trim_end().to_string()
    }
}

fn spins(letter: char) -> bool {
    Asked::drive(letter).and_then(|d| d.property(7, 12)).is_some_and(|b| b.len() >= 9 && b[8] != 0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heat {
    pub disk: u32,
    pub temp: Option<f64>,
    pub life: Option<f64>,
    pub bad: bool,
}

fn temperature(b: &[u8]) -> Option<f64> {
    let half = |at: usize| b.get(at..at + 2).map(|x| i16::from_le_bytes([x[0], x[1]]));
    let count = half(12)?;
    half(26).filter(|t| count > 0 && (1..=125).contains(t)).map(f64::from)
}

fn health(page: &[u8]) -> Option<(Option<f64>, Option<f64>, bool)> {
    if page.len() < 6 {
        return None;
    }
    let temp = f64::from(u16::from_le_bytes([page[1], page[2]])) - 273.0;
    let real = page.iter().any(|b| *b != 0);
    real.then(|| ((1.0..=125.0).contains(&temp).then_some(temp), Some((100.0 - f64::from(page[5])).max(0.0)), page[0] != 0))
}

fn nvme_health(disk: &Asked) -> Option<(Option<f64>, Option<f64>, bool)> {
    const PAGE: u32 = 512;
    const SPECIFIC: u32 = 40;
    let words = [50, 0, 3, 2, 2, 0, SPECIFIC, PAGE, 0, 0, 0, 0u32];
    let mut question: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    question.resize(question.len() + PAGE as usize, 0);
    let got = disk.ask(QUERY_PROPERTY, &question, question.len())?;
    let at = got.get(24..28).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))? as usize + 8;
    health(got.get(at..)?)
}

const HEAT: Duration = Duration::from_secs(5);
const DUMB: Duration = Duration::from_secs(600);

pub fn heat(letter: char) -> Option<Heat> {
    static SEEN: Mutex<Option<HashMap<char, (Instant, Option<Heat>)>>> = Mutex::new(None);
    let mut seen = SEEN.lock().ok()?;
    let seen = seen.get_or_insert_with(HashMap::new);
    if let Some((at, was)) = seen.get(&letter)
        && at.elapsed() < if was.is_some() { HEAT } else { DUMB }
    {
        return *was;
    }
    let now = ask_heat(letter);
    seen.insert(letter, (Instant::now(), now));
    now
}

pub fn all_told() -> bool {
    let all = drives();
    !all.is_empty() && all.iter().all(|d| heat(d.letter).is_some_and(|h| h.temp.is_some()))
}

fn ask_heat(letter: char) -> Option<Heat> {
    const DEVICE_NUMBER: u32 = 0x002D_1080;
    let b = Asked::drive(letter)?.ask(DEVICE_NUMBER, &[], 12)?;
    let disk = b.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).filter(|n| *n != u32::MAX)?;
    let d = Asked::open(&format!(r"\\.\PhysicalDrive{disk}"))?;
    let page = nvme_health(&d);
    let temp = d.property(52, 1024).and_then(|b| temperature(&b)).or_else(|| page.and_then(|p| p.0));
    let (life, bad) = page.map_or((None, false), |p| (p.1, p.2));
    (temp.is_some() || life.is_some()).then_some(Heat { disk, temp, life, bad })
}

fn label_of(letter: char) -> String {
    let mut name = [0u16; 261];
    let r = unsafe { GetVolumeInformationW(&HSTRING::from(format!("{letter}:\\")), Some(&mut name), None, None, None, None) };
    let end = name.iter().position(|c| *c == 0).unwrap_or(0);
    if r.is_ok() { String::from_utf16_lossy(&name[..end]) } else { String::new() }
}

static DRIVES: Mutex<Option<(Instant, Vec<Drive>)>> = Mutex::new(None);

pub fn drives() -> Vec<Drive> {
    const FIXED: u32 = 3;
    let Ok(mut m) = DRIVES.lock() else { return Vec::new() };
    if let Some((at, all)) = m.as_ref()
        && at.elapsed() < KEEP
    {
        return all.clone();
    }
    let system = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next()).map_or('C', |c| c.to_ascii_uppercase());
    let mask = unsafe { GetLogicalDrives() };
    let all: Vec<Drive> = (b'A'..=b'Z')
        .filter(|l| mask & (1 << (l - b'A')) != 0)
        .map(char::from)
        .filter(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) } == FIXED)
        .map(|l| Drive { letter: l, model: model_of(l).unwrap_or_default(), label: label_of(l), system: l == system, spins: spins(l) })
        .collect();
    *m = Some((Instant::now(), all.clone()));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_is_found_by_its_model_in_hwinfos_sensor_name() {
        assert!(same_disk("S.M.A.R.T.: KINGSTON SNV2S500G (S4XXNX0R123456)", "KINGSTON SNV2S500G"));
        assert!(same_disk("S.M.A.R.T.: Samsung SSD 990 PRO 2TB (S6Z2NF0W123456)", " Samsung SSD 990 PRO 2TB"));
        assert!(!same_disk("S.M.A.R.T.: WDC WD80EDAZ-11TA3A0 (VGH12345)", "WD Elements 25A3"), "a USB box names itself");
        assert!(!same_disk("S.M.A.R.T.: Samsung SSD 990 PRO 2TB", "SSD"), "too short to tell");
    }

    #[test]
    fn a_disk_tells_its_temperature_and_its_life() {
        let mut b = vec![0u8; 24 + 2 * 16];
        b[12] = 2;
        b[26] = 41;
        b[24 + 16 + 2] = 55;
        assert_eq!(temperature(&b), Some(41.0));
        b[26] = 0;
        assert_eq!(temperature(&b), None, "none of 0 degrees");
        assert_eq!((temperature(&b[..20]), temperature(&[])), (None, None));
        let mut page = vec![0u8; 512];
        assert_eq!(health(&page), None, "nothing was written there");
        page[1..3].copy_from_slice(&311u16.to_le_bytes());
        page[5] = 7;
        assert_eq!(health(&page), Some((Some(38.0), Some(93.0), false)));
        page[0] = 4;
        page[5] = 120;
        assert_eq!(health(&page), Some((Some(38.0), Some(0.0), true)));
        assert_eq!(health(&page[..4]), None);
    }

    #[test]
    fn a_descriptor_string_ends_at_its_nul() {
        let mut buf = vec![0u8; 40];
        buf[30..36].copy_from_slice(b"WDC WD");
        assert_eq!(text_at(&buf, 30), "WDC WD");
        assert_eq!(text_at(&buf, 0), "", "no offset, no string");
        assert_eq!(text_at(&buf, 99), "");
    }

    #[test]
    fn a_drive_has_the_name_it_has_in_explorer() {
        let d = |letter, model: &str, label: &str, system| Drive { letter, model: model.into(), label: label.into(), system, spins: false };
        assert_eq!(d('C', "KINGSTON SNV2S500G", "", true).shown(), "C: Windows");
        assert_eq!(d('C', "x", "Yerel Disk", true).shown(), "C: Windows");
        assert_eq!(d('D', "WDC WD10EZEX-08WN4A0", "Filmler", false).shown(), "D: Filmler");
        assert_eq!(d('E', "Samsung SSD 990 PRO 2TB", "", false).shown(), "E: 990 PRO");
        assert_eq!(d('F', "Samsung SSD 870 EVO 1TB", "Local Disk", false).shown(), "F: 870 EVO");
        assert_eq!(d('G', "CT1000P3PSSD8", "", false).shown(), "G: CT1000P3PSSD8");
        assert_eq!(d('H', "", "", false).shown(), "H:");
        assert_eq!(d('I', "SSD 500GB", "", false).shown(), "I: SSD 500GB", "nothing would be left of it");
    }
}
