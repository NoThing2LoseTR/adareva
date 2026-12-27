use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Auto,
    Turkish,
    English,
}

impl Choice {
    pub fn name(self) -> &'static str {
        match self {
            Choice::Auto => "otomatik",
            Choice::Turkish => "tr",
            Choice::English => "en",
        }
    }

    pub fn from_name(s: &str) -> Option<Choice> {
        match s.trim().to_lowercase().as_str() {
            "otomatik" | "auto" => Some(Choice::Auto),
            "tr" | "türkçe" | "turkce" => Some(Choice::Turkish),
            "en" | "english" | "ingilizce" => Some(Choice::English),
            _ => None,
        }
    }
}

pub const VARIABLE: &str = "ADAREVA_DIL";

static NOW: AtomicU8 = AtomicU8::new(0);
const TURKISH: u8 = 1;
const ENGLISH: u8 = 2;

pub fn choose(c: Choice) {
    let turkish = match c {
        Choice::Turkish => true,
        Choice::English => false,
        Choice::Auto => the_systems_is_turkish(),
    };
    NOW.store(if turkish { TURKISH } else { ENGLISH }, Ordering::Relaxed);
}

pub fn turkish() -> bool {
    match NOW.load(Ordering::Relaxed) {
        0 => {
            choose(Choice::Auto);
            let told = || std::env::var(VARIABLE).ok().and_then(|v| Choice::from_name(&v));
            choose(if cfg!(test) { Choice::Turkish } else { told().unwrap_or_else(|| crate::config::load().language) });
            turkish()
        }
        n => n == TURKISH,
    }
}

pub fn code() -> &'static str {
    if turkish() { "tr" } else { "en" }
}

fn is_turkish(get: impl Fn(&str) -> Option<String>) -> bool {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG", "LC_TIME", "LC_NUMERIC", "LC_MONETARY"].iter().filter_map(|k| get(k)).any(|v| {
        let first = v.split(':').next().unwrap_or("").to_lowercase();
        first == "tr" || first.starts_with("tr_") || first.starts_with("tr.")
    })
}

fn the_systems_is_turkish() -> bool {
    let of_env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    if ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"].iter().any(|k| of_env(k).is_some()) {
        return is_turkish(of_env);
    }
    let text = std::fs::read_to_string("/etc/locale.conf").unwrap_or_default();
    is_turkish(|k| text.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')).map(|v| v.trim_matches(['"', '\'']).to_string()))
}

const EN: &str = include_str!("en.tsv");

fn english() -> &'static HashMap<String, String> {
    static ALL: OnceLock<HashMap<String, String>> = OnceLock::new();
    let whole = |s: &str| s.replace("\\n", "\n");
    ALL.get_or_init(|| EN.lines().filter_map(|l| l.split_once('\t')).map(|(tr, en)| (whole(tr), whole(en))).collect())
}

pub fn word(tr: &'static str) -> &'static str {
    if turkish() { tr } else { english().get(tr).map_or(tr, String::as_str) }
}

pub fn both(tr: &'static str) -> [&'static str; 2] {
    [tr, english().get(tr).map_or(tr, String::as_str)]
}

pub fn filled(tr: &'static str, with: &[&dyn Display]) -> String {
    let with: Vec<String> = with.iter().map(|v| v.to_string()).collect();
    fill(word(tr), &with)
}

fn fill(text: &str, with: &[String]) -> String {
    let mut out = String::new();
    let one = || with.iter().find_map(|v| v.parse::<u64>().ok()) == Some(1);
    let text = match text.split_once('¦') {
        Some((single, _)) if one() => single,
        Some((_, many)) => many,
        None => text,
    };
    let (mut rest, mut next) = (text, 0);
    while let Some(at) = rest.find('{') {
        let Some(end) = rest[at..].find('}').map(|e| at + e) else { break };
        out.push_str(&rest[..at]);
        let which = match rest[at + 1..end].parse::<usize>() {
            Ok(n) => n.saturating_sub(1),
            Err(_) => {
                next += 1;
                next - 1
            }
        };
        if let Some(v) = with.get(which) {
            out.push_str(v);
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

#[macro_export]
macro_rules! t {
    ($tr:literal) => {
        $crate::dil::word($tr)
    };
    ($tr:literal, $($with:expr),+ $(,)?) => {
        $crate::dil::filled($tr, &[$(&$with as &dyn std::fmt::Display),+])
    };
}

#[macro_export]
macro_rules! tn {
    ($tr:literal) => {
        $tr
    };
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn it_follows_the_system() {
        let of = |all: &'static [(&str, &str)]| is_turkish(|k| all.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()));
        assert!(of(&[("LANG", "tr_TR.UTF-8")]) && of(&[("LANGUAGE", "tr:en"), ("LANG", "en_US.UTF-8")]) && of(&[("LANG", "tr")]));
        assert!(of(&[("LANG", "en_US.UTF-8"), ("LC_TIME", "tr_TR.UTF-8")]), "English texts, Turkish dates");
        assert!(!of(&[("LANG", "en_US.UTF-8")]) && !of(&[("LANG", "C.UTF-8")]) && !of(&[]) && !of(&[("LANG", "trv_TW")]));
        assert!(!of(&[("LANGUAGE", "de:tr"), ("LANG", "de_DE.UTF-8")]));
        for c in [Choice::Auto, Choice::Turkish, Choice::English] {
            assert_eq!(Choice::from_name(c.name()), Some(c));
        }
    }

    #[test]
    fn a_text_is_filled_in_order_or_by_number() {
        assert_eq!(filled("Uydurma {} ve {} deneme", &[&1, &"iki"]), "Uydurma 1 ve iki deneme");
        assert_eq!(filled("{2} önce {1}", &[&"a", &"b"]), "b önce a");
        assert_eq!(filled("yok", &[]), "yok");
        assert_eq!(filled("yarım {", &[]), "yarım {");
    }

    #[test]
    fn one_is_not_many() {
        let of = |text: &str, with: &[&str]| fill(text, &with.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!([of("{} file¦{} files", &["1"]), of("{} file¦{} files", &["12"]), of("{} file¦{} files", &["0"])], ["1 file", "12 files", "0 files"]);
        assert_eq!(of("{} (once{3})¦{} ({} times{})", &["kwin", "1", ", last today"]), "kwin (once, last today)");
        assert_eq!(of("{} (once{3})¦{} ({} times{})", &["kwin", "4", ""]), "kwin (4 times)");
        assert_eq!(of("{2} of {1} jobs", &["5", "2"]), "2 of 5 jobs");
    }

    fn used() -> Vec<(String, String)> {
        fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    files(&p, out);
                } else if p.extension().is_some_and(|e| e == "rs") {
                    out.push(p);
                }
            }
        }
        let mut all = Vec::new();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        files(&root, &mut all);
        let mut found = Vec::new();
        for p in all {
            let name = p.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
            if name == "dil/mod.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            for (at, _) in text.match_indices("t!(").chain(text.match_indices("tn!(")) {
                if text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = text[at..].trim_start_matches(['t', 'n', '!']).trim_start_matches('(').trim_start();
                let Some(rest) = rest.strip_prefix('"') else { continue };
                found.push((name.clone(), literal(rest)));
            }
        }
        found
    }

    fn literal(rest: &str) -> String {
        let (mut out, mut chars) = (String::new(), rest.chars().peekable());
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('\n') => {
                        while chars.peek().is_some_and(|c| c.is_whitespace()) {
                            chars.next();
                        }
                    }
                    Some(c) => out.push(c),
                    None => {}
                },
                c => out.push(c),
            }
        }
        out
    }

    fn holes(s: &str) -> Vec<usize> {
        let mut next = 0;
        let mut all: Vec<usize> = s
            .split('{')
            .skip(1)
            .map(|p| {
                p.split('}').next().unwrap_or("").parse().unwrap_or_else(|_| {
                    next += 1;
                    next
                })
            })
            .collect();
        all.sort();
        all
    }

    #[test]
    fn every_text_has_its_english_and_nothing_is_left_over() {
        let (used, en) = (used(), english());
        let missing: Vec<_> = used.iter().filter(|(_, k)| !en.contains_key(k.as_str())).collect();
        assert!(missing.is_empty(), "{} without English:\n{}", missing.len(), missing.iter().map(|(f, k)| format!("{f}\t{k}")).collect::<Vec<_>>().join("\n"));
        let unused: Vec<_> = en.keys().filter(|k| !used.iter().any(|(_, u)| u == *k)).collect();
        assert!(unused.is_empty(), "no longer in the code: {unused:#?}");
        for (tr, en) in en {
            let (single, many) = en.split_once('¦').unwrap_or((en, en));
            assert_eq!(holes(tr), holes(many), "{tr} → {en}");
            let (of_one, all) = (holes(single), holes(tr));
            assert!(of_one.iter().all(|h| all.contains(h)) && (of_one.len() == all.len() || single != many && of_one.len() + 1 == all.len()), "{tr} → {single}");
            assert!(!en.trim().is_empty(), "{tr}");
        }
        assert_eq!(EN.lines().filter(|l| !l.is_empty()).count(), en.len(), "a line twice, or without its tab");
    }
}
