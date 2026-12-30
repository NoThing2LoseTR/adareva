use std::cmp::Ordering;

const LIST: &str = include_str!(concat!(env!("OUT_DIR"), "/news.md"));
const HERE: &str = if cfg!(windows) { " (Windows)" } else { " (CachyOS)" };
const ELSEWHERE: &str = if cfg!(windows) { " (CachyOS)" } else { " (Windows)" };

#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    pub version: String,
    pub new: Vec<String>,
    pub fixed: Vec<String>,
}

pub fn since(was: &str, now: &str, turkish: bool, compare: fn(&str, &str) -> Option<Ordering>) -> Vec<News> {
    read(LIST, turkish, &|version| after(version, was, now, compare))
}

pub fn all(now: &str, turkish: bool, compare: fn(&str, &str) -> Option<Ordering>) -> Vec<News> {
    read(LIST, turkish, &|version| matches!(compare(version, now), Some(Ordering::Equal | Ordering::Less)))
}

fn after(version: &str, was: &str, now: &str, compare: fn(&str, &str) -> Option<Ordering>) -> bool {
    match compare(version, now) {
        Some(Ordering::Equal) => true,
        Some(Ordering::Less) => !was.is_empty() && compare(version, was) == Some(Ordering::Greater),
        _ => false,
    }
}

fn read(list: &str, turkish: bool, wanted: &dyn Fn(&str) -> bool) -> Vec<News> {
    let (language, mended) = if turkish { ("**TR**", "Düzeltildi: ") } else { ("**EN**", "Fixed: ") };
    let mut all: Vec<News> = Vec::new();
    let (mut takes, mut speaks) = (false, false);
    for line in list.lines().map(str::trim) {
        if let Some(version) = line.strip_prefix("## ") {
            (takes, speaks) = (wanted(version), false);
            if takes {
                all.push(News { version: version.into(), ..News::default() });
            }
        } else if line.starts_with("**") {
            speaks = line == language;
        } else if let (true, true, Some(said), Some(news)) = (takes, speaks, line.strip_prefix("- "), all.last_mut()) {
            let only = |system: &str| said.ends_with(&format!("{system}.")) || said.contains(&format!("{system}:"));
            if only(ELSEWHERE) {
                continue;
            }
            let said = if only(HERE) { said.replacen(HERE, "", 1) } else { said.to_string() };
            match said.strip_prefix(mended) {
                Some(s) => news.fixed.push(s.into()),
                None => news.new.push(said),
            }
        }
    }
    all.retain(|n| !n.new.is_empty() || !n.fixed.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOME: &str = "# Sürümler\n\n## 0.0.3\n\n**TR**\n- Üçüncü.\n\n**EN**\n- Third.\n\n## 0.0.2\n\n**TR**\n- Yeni pencere.\n- Düzeltildi: Donan resim.\n- Düzeltildi: Dock kayması (Windows).\n- Plasma düğmesi (CachyOS).\n- Dock (Windows): Çöp kutusu.\n- Sağ tık (Windows). Arama da.\n\n**EN**\n- A new window.\n- Fixed: The frozen picture.\n- Fixed: The dock slipped (Windows).\n- A Plasma button (CachyOS).\n- Dock (Windows): A bin.\n- Right click (Windows). Search too.\n\n## 0.0.1\n\n**TR**\n- İlk.\n\n**EN**\n- First.\n";

    fn compare(a: &str, b: &str) -> Option<Ordering> {
        let known = |s: &str| s.starts_with("0.");
        (known(a) && known(b)).then(|| a.cmp(b))
    }

    #[test]
    fn everything_since_the_version_before_is_told_newest_first() {
        let versions = |was, now| read(SOME, true, &|v| after(v, was, now, compare)).into_iter().map(|n| n.version).collect::<Vec<_>>();
        assert_eq!(versions("0.0.1", "0.0.2"), ["0.0.2"]);
        assert_eq!(versions("0.0.1", "0.0.3"), ["0.0.3", "0.0.2"], "one was left out");
        assert_eq!(versions("0.0", "0.0.2"), ["0.0.2", "0.0.1"]);
        assert_eq!(versions("", "0.0.2"), ["0.0.2"], "nobody knows what was there");
        assert!(versions("0.0.3", "0.0.3.1").is_empty(), "a version the list doesn't have");
    }

    #[test]
    fn what_was_mended_stands_apart_and_the_other_systems_is_left_out() {
        let tr = read(SOME, true, &|v| after(v, "0.0.1", "0.0.2", compare)).remove(0);
        let en = read(SOME, false, &|v| after(v, "0.0.1", "0.0.2", compare)).remove(0);
        let all = |lines: &[&str]| lines.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        if cfg!(windows) {
            assert_eq!((tr.new, tr.fixed), (all(&["Yeni pencere.", "Dock: Çöp kutusu.", "Sağ tık (Windows). Arama da."]), all(&["Donan resim.", "Dock kayması."])));
            assert_eq!((en.new, en.fixed), (all(&["A new window.", "Dock: A bin.", "Right click (Windows). Search too."]), all(&["The frozen picture.", "The dock slipped."])));
        } else {
            assert_eq!((tr.new, tr.fixed), (all(&["Yeni pencere.", "Plasma düğmesi.", "Sağ tık (Windows). Arama da."]), all(&["Donan resim."])));
            assert_eq!((en.new, en.fixed), (all(&["A new window.", "A Plasma button.", "Right click (Windows). Search too."]), all(&["The frozen picture."])));
        }
    }

    #[test]
    fn the_projects_own_list_is_whole() {
        let mut lines = [0, 0];
        let mut language = 2;
        for line in LIST.lines() {
            match line {
                "**TR**" => language = 0,
                "**EN**" => language = 1,
                _ if line.starts_with("## ") => {
                    assert_eq!(lines[0], lines[1], "before {line}");
                    lines = [0, 0];
                }
                _ if line.starts_with("- ") => {
                    lines[language] += 1;
                    assert!(line.chars().count() <= 162, "{line}");
                    assert_eq!((line.starts_with("- Düzeltildi:"), line.starts_with("- Fixed:")), (language == 0 && line.contains("Düzeltildi:"), language == 1 && line.contains("Fixed:")), "{line}");
                }
                _ => {}
            }
        }
        assert_eq!(lines[0], lines[1]);
    }
}
