use super::run::Answer;

static ALL: &str = include_str!("says.txt");

fn words(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(' ').filter(|w| !w.is_empty()).map(String::from)
}

pub fn of(id: &str) -> Option<Answer> {
    let line = ALL.lines().find(|l| l.split('\t').next().is_some_and(|ids| ids.split(' ').any(|i| i == id)))?;
    let mut parts = line.split('\t').skip(1);
    let now = words(parts.next()?).collect();
    let later = parts.filter_map(|p| p.split_once('=')).flat_map(|(needs, to)| {
        let needs: Vec<String> = needs.split('+').map(String::from).collect();
        words(to).map(move |t| (t, needs.clone()))
    });
    Some(Answer { now, later: later.collect() })
}

#[cfg(test)]
mod tests {
    use super::super::{formats, packs, table};
    use super::*;

    #[test]
    fn every_line_names_formats_and_packages_there_are() {
        assert!(ALL.lines().count() > 200);
        for line in ALL.lines() {
            let mut parts = line.split('\t');
            assert!(parts.next().unwrap().split(' ').all(|id| formats::by_id(id).is_some_and(|f| f.read)), "{line:.40}");
            assert!(words(parts.next().unwrap()).all(|id| formats::by_id(&id).is_some_and(|f| f.made)), "{line:.40}");
            for (needs, to) in parts.map(|p| p.split_once('=').unwrap()) {
                assert!(needs.split('+').all(|id| packs::by_id(id).is_some()), "{needs}");
                assert!(words(to).all(|id| formats::by_id(&id).is_some_and(|f| f.made)), "{line:.40}");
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
}
