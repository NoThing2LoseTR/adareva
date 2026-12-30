use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::run::Answer;

static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/says.packed"));

fn unpacked() -> String {
    miniz_oxide::inflate::decompress_to_vec(PACKED).ok().and_then(|t| String::from_utf8(t).ok()).unwrap_or_default()
}

fn words(s: &str) -> Vec<String> {
    s.split(' ').filter(|w| !w.is_empty()).map(String::from).collect()
}

fn read(all: &str, id: &str) -> Option<Answer> {
    let line = all.lines().find(|l| l.split('\t').next().is_some_and(|ids| ids.split(' ').any(|i| i == id)))?;
    let mut parts = line.split('\t').skip(1);
    let now = words(parts.next()?);
    let later = parts.filter_map(|p| p.split_once('=')).flat_map(|(needs, to)| {
        let needs: Vec<String> = needs.split('+').map(String::from).collect();
        words(to).into_iter().map(move |t| (t, needs.clone()))
    });
    Some(Answer { now, later: later.collect() })
}

pub fn of(id: &str) -> Option<Answer> {
    static WANTED: OnceLock<Mutex<HashMap<String, Option<Answer>>>> = OnceLock::new();
    let mut wanted = WANTED.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    wanted.entry(id.to_string()).or_insert_with(|| read(&unpacked(), id)).clone()
}

#[cfg(test)]
mod tests {
    use super::super::{formats, packs, table};
    use super::*;

    #[test]
    fn every_line_names_formats_and_packages_there_are() {
        let all = unpacked();
        assert!(all.lines().count() > 200);
        for line in all.lines() {
            let mut parts = line.split('\t');
            assert!(parts.next().unwrap().split(' ').all(|id| formats::by_id(id).is_some_and(|f| f.read)), "{line:.40}");
            assert!(words(parts.next().unwrap()).iter().all(|id| formats::by_id(id).is_some_and(|f| f.made)), "{line:.40}");
            for (needs, to) in parts.map(|p| p.split_once('=').unwrap()) {
                assert!(needs.split('+').all(|id| packs::by_id(id).is_some()), "{needs}");
                assert!(words(to).iter().all(|id| formats::by_id(id).is_some_and(|f| f.made)), "{line:.40}");
            }
        }
    }

    #[test]
    fn what_most_files_become_needs_nothing_but_filee() {
        let (docx, png) = (of("docx").unwrap(), of("png").unwrap());
        assert!(["pdf", "txt", "epub"].iter().all(|t| docx.now.iter().any(|n| n == t)));
        assert!(png.now.iter().any(|n| n == "webp") && png.later.contains(&("heic".into(), vec!["ffmpeg".into()])));
        assert_eq!(of("doc").unwrap().later.iter().find(|(t, _)| t == "pdf").unwrap().1, ["libreoffice"]);
        assert_eq!(of("yok"), None);
        assert!(table::ALL.iter().filter(|f| f.read && of(f.id).is_some()).count() > 340);
    }

    #[test]
    fn what_people_want_of_a_file_is_known_for_all_but_a_few() {
        let said = |f: &formats::Format, to: &str| of(f.id).is_none_or(|a| a.now.iter().chain(a.later.iter().map(|(t, _)| t)).any(|t| t == to));
        let gone: Vec<String> = table::ALL.iter().filter(|f| f.taken()).flat_map(|f| f.wanted().iter().filter(|t| **t != f.id && !said(f, t)).map(|t| format!("{}>{t}", f.id)).collect::<Vec<_>>()).collect();
        assert!(gone.len() < 160, "{gone:?}");
    }
}
