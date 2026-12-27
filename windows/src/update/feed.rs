use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Deserialize;
use windows::Win32::Security::Cryptography::{BCRYPT_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

pub const MAX_SIZE: u32 = 60 * 1024 * 1024;
const PLACES: [&str; 2] = ["/raw/indir/", "/releases/download/"];
const NOTES: usize = 6;

#[derive(Debug, Default, Deserialize)]
struct Feed {
    #[serde(default)]
    windows: Option<Raw>,
}

#[derive(Clone, Debug, Deserialize)]
struct Raw {
    version: String,
    url: String,
    size: u64,
    sha256: String,
    #[serde(default)]
    notes: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub version: String,
    pub url: String,
    size: u64,
    sha256: String,
    pub notes: Vec<String>,
}

fn numbers(s: &str) -> Option<Vec<u32>> {
    let parts: Option<Vec<u32>> = s.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| (2..=4).contains(&p.len()))
}

pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (mut a, mut b) = (numbers(a)?, numbers(b)?);
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    Some(a.cmp(&b))
}

#[derive(Debug, PartialEq)]
pub enum Found {
    Newer(Offer),
    Latest,
    Refused,
}

pub fn read(json: serde_json::Value, now: &str, page: &str, lang: &str) -> Found {
    if json.get("windows").is_none() {
        return Found::Refused;
    }
    let Ok(feed) = serde_json::from_value::<Feed>(json) else { return Found::Refused };
    let Some(best) = feed.windows else { return Found::Latest };
    if compare(&best.version, now) != Some(Ordering::Greater) {
        return Found::Latest;
    }
    let ours = !page.is_empty() && best.url.strip_prefix(page).is_some_and(|rest| PLACES.iter().any(|p| rest.starts_with(p)) && !rest.contains(".."));
    if !ours || !page.starts_with("https://") || best.size == 0 || best.size > u64::from(MAX_SIZE) || unhex(&best.sha256).is_none_or(|h| h.len() != 32) {
        return Found::Refused;
    }
    let said = best.notes.get(lang).or_else(|| best.notes.get("en")).or_else(|| best.notes.values().next());
    let notes = said.map(|n| n.iter().map(|l| l.chars().filter(|c| !c.is_control()).take(160).collect()).take(NOTES).collect()).unwrap_or_default();
    Found::Newer(Offer { version: best.version, url: best.url, size: best.size, sha256: best.sha256, notes })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().as_bytes();
    (s.len().is_multiple_of(2)).then_some(())?;
    s.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_ALG_HANDLE(BCRYPT_SHA256_ALG_HANDLE.0), None, data, &mut out) }.is_ok().then_some(out)
}

impl Offer {
    pub fn matches(&self, file: &[u8]) -> bool {
        file.len() as u64 == self.size && sha256(file).is_some_and(|h| unhex(&self.sha256).as_deref() == Some(&h[..]))
    }
}

#[cfg(test)]
pub fn sample(version: &str) -> Offer {
    Offer {
        version: version.into(),
        url: "https://example.org/app/releases/download/v9/App-Setup.exe".into(),
        size: 13,
        sha256: "677c93aa613cf4ca6ad3b1083a7bbec27e691668a5eecb02e08a93ff55049589".into(),
        notes: vec!["The island is faster".into(), "Updates by itself".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PAGE: &str = "https://example.org/app";

    fn release(version: &str) -> serde_json::Value {
        let o = sample(version);
        json!({ "version": version, "url": o.url, "size": o.size, "sha256": o.sha256, "notes": { "en": ["Faster"], "tr": ["Daha hızlı"] } })
    }

    fn look(release: serde_json::Value, now: &str) -> Found {
        read(json!({ "windows": release, "cachyos": null }), now, PAGE, "tr")
    }

    fn version(f: Found) -> Option<String> {
        if let Found::Newer(o) = f { Some(o.version) } else { None }
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(compare("1.10.0", "1.9.9"), Some(Ordering::Greater));
        assert_eq!(compare("0.9", "0.9.0"), Some(Ordering::Equal));
        assert_eq!(compare("1.7.2.1", "1.7.2"), Some(Ordering::Greater));
        assert_eq!(compare("1.0.0-beta", "1.0.0"), None);
        assert_eq!((numbers(""), numbers("1"), numbers("1.2.3.4.5")), (None, None, None));
    }

    #[test]
    fn only_a_newer_release_is_offered() {
        assert_eq!(version(look(release("0.0.1"), "0.0")).as_deref(), Some("0.0.1"));
        assert_eq!(version(look(release("0.1"), "0.0.9")).as_deref(), Some("0.1"));
        for (there, now) in [("0.0", "0.0"), ("0.0.1", "0.0.1"), ("0.0.1", "0.0.2"), ("0.0", "0.0.0")] {
            assert_eq!(look(release(there), now), Found::Latest, "{there} for {now}");
        }
        assert_eq!(look(json!(null), "0.0"), Found::Latest, "none yet");
        assert_eq!(look(release("new"), "0.0"), Found::Latest, "no number");
    }

    #[test]
    fn news_come_in_the_users_language() {
        let Found::Newer(o) = look(release("2.0.0"), "1.0.0") else { panic!() };
        assert_eq!(o.notes, ["Daha hızlı"]);
        let read = |lang: &str| read(json!({ "windows": release("2.0.0") }), "1.0.0", PAGE, lang);
        assert!(matches!(read("ja"), Found::Newer(o) if o.notes == ["Faster"]), "else in English");
    }

    #[test]
    fn a_release_from_elsewhere_is_refused() {
        let with = |k: &str, v: serde_json::Value| {
            let mut r = release("9.0.0");
            r[k] = v;
            look(r, "1.0.0")
        };
        assert!(matches!(with("notes", json!({})), Found::Newer(_)));
        assert!(matches!(with("url", json!("https://example.org/app/raw/indir/App-Setup-9.0.0.zip")), Found::Newer(_)));
        for url in ["http://example.org/app/releases/download/v9/a.exe", "https://example.org.evil.net/app/releases/download/a.exe", "https://example.org/app/releases/download/../../../b/a.exe", "https://example.org/apple/releases/download/a.exe", "https://example.org/app/raw/other/a.zip"] {
            assert_eq!(with("url", json!(url)), Found::Refused, "{url}");
        }
        assert_eq!(with("sha256", json!("abc")), Found::Refused);
        assert_eq!(with("size", json!(0)), Found::Refused);
        assert_eq!(with("size", json!(u64::from(MAX_SIZE) + 1)), Found::Refused);
        for other in [json!([]), json!({}), json!({ "windows": [] }), json!({ "windows": {} })] {
            assert_eq!(read(other, "1.0.0", PAGE, "en"), Found::Refused);
        }
        assert_eq!(read(json!({ "windows": release("9.0.0") }), "1.0.0", "", "en"), Found::Refused, "a copy without a page takes nothing");
    }

    #[test]
    fn only_the_very_file_is_run() {
        let o = sample("9.0.0");
        assert!(o.matches(b"not a program"));
        assert!(!o.matches(b"not a programm") && !o.matches(b"not a prograM"));
    }
}
