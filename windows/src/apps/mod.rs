pub mod file;
pub mod panel;

use crate::config::AiApp;
use crate::search::{AppItem, score};
use crate::taskbar::pins::valid_app_id;

pub const MOST: usize = 24;
const MAX_NAME: usize = 32;

#[derive(Debug)]
pub enum News {
    Picked(String),
    NotOpened(String),
}

const APPS_FOLDER: &str = r"shell:AppsFolder\";

const SUGGESTED: [(&str, &str); 2] = [("Microsoft.WindowsCalculator_", "calculator"), ("KDEe.V.KDEConnect_", "kde connect")];

pub fn entry(app: &AppItem) -> AiApp {
    AiApp { name: app.name.chars().take(MAX_NAME).collect(), target: format!("{APPS_FOLDER}{}", app.id), ..AiApp::default() }
}

pub fn opens(target: &str) -> bool {
    let app = target.get(..APPS_FOLDER.len()).is_some_and(|head| head.eq_ignore_ascii_case(APPS_FOLDER)) && valid_app_id(&target[APPS_FOLDER.len()..]);
    app || file::is_file(target)
}

pub fn picture(app: &AiApp) -> &str {
    if app.icon.is_empty() { &app.target } else { &app.icon }
}

pub fn has(list: &[AiApp], app: &AppItem) -> bool {
    let target = entry(app).target;
    list.iter().any(|a| a.target.eq_ignore_ascii_case(&target))
}

pub fn toggled(list: &[AiApp], app: &AppItem) -> Vec<AiApp> {
    let target = entry(app).target;
    if has(list, app) {
        return list.iter().filter(|a| !a.target.eq_ignore_ascii_case(&target)).cloned().collect();
    }
    let mut out = list.to_vec();
    if out.len() < MOST {
        out.push(entry(app));
    }
    out
}

pub fn suggested(apps: &[AppItem]) -> Vec<AiApp> {
    let mut out: Vec<AiApp> = Vec::new();
    for (start, word) in SUGGESTED {
        let by_id = apps.iter().find(|a| !start.is_empty() && a.id.starts_with(start));
        let app = by_id.or_else(|| apps.iter().find(|a| a.name.to_lowercase().contains(word)));
        if let Some(app) = app.filter(|a| valid_app_id(&a.id)) {
            let e = entry(app);
            if !out.iter().any(|o| o.target.eq_ignore_ascii_case(&e.target)) {
                out.push(e);
            }
        }
    }
    out
}

pub fn with_suggested(list: &[AiApp], apps: &[AppItem]) -> Vec<AiApp> {
    let mut out = list.to_vec();
    for a in suggested(apps) {
        if out.len() < MOST && !out.iter().any(|b| b.target.eq_ignore_ascii_case(&a.target)) {
            out.push(a);
        }
    }
    out
}

pub fn sorted(mut apps: Vec<AppItem>) -> Vec<AppItem> {
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.id.eq_ignore_ascii_case(&b.id));
    apps
}

pub fn found(apps: &[AppItem], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..apps.len()).collect();
    }
    let mut hits: Vec<(u32, usize)> = apps.iter().enumerate().filter_map(|(i, a)| score(&a.name, query).map(|s| (s, i))).collect();
    hits.sort_by_key(|(s, _)| *s);
    hits.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, id: &str) -> AppItem {
        AppItem { name: name.into(), id: id.into() }
    }

    fn start() -> Vec<AppItem> {
        sorted(vec![
            app("KDE Connect", "org.kde.kdeconnect"),
            app("Hesap Makinesi", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            app("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App"),
            app("Bitwarden", "com.bitwarden.desktop"),
            app("Bitwarden", "com.bitwarden.desktop"),
        ])
    }

    #[test]
    fn it_starts_with_the_suggested_apps_that_are_on_this_pc_in_their_order() {
        let names: Vec<String> = suggested(&start()).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Hesap Makinesi", "KDE Connect"], "Calculator by its id, the other by name");
        assert!(suggested(&[]).is_empty());
    }

    #[test]
    fn the_suggested_apps_come_after_the_user_s_own_and_never_twice() {
        let apps = start();
        let bitwarden = apps.iter().find(|a| a.name == "Bitwarden").unwrap();
        let list = with_suggested(&[entry(bitwarden)], &apps);
        assert_eq!(list.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Bitwarden", "Hesap Makinesi", "KDE Connect"]);
    }

    #[test]
    fn an_app_is_added_at_the_end_and_a_second_click_takes_it_away() {
        let apps = start();
        let paint = apps.iter().find(|a| a.name == "Paint").unwrap();
        let list = toggled(&suggested(&apps), paint);
        assert_eq!(list.last().map(|a| a.target.as_str()), Some(r"shell:AppsFolder\Microsoft.Paint_8wekyb3d8bbwe!App"));
        assert!(has(&list, paint));
        assert!(!has(&toggled(&list, paint), paint));
        assert_eq!(toggled(&list, paint).len(), list.len() - 1);
    }

    #[test]
    fn no_more_than_the_most_are_kept() {
        let many: Vec<AiApp> = (0..MOST).map(|i| entry(&app(&format!("App {i}"), &format!("app.{i}")))).collect();
        assert_eq!(toggled(&many, &app("One more", "app.more")).len(), MOST);
    }

    #[test]
    fn only_apps_of_start_and_files_open_from_the_tab() {
        assert!(opens(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(opens(r"SHELL:APPSFOLDER\com.bitwarden.desktop"));
        assert!(opens(r"C:\Betikler\vesktop.vbs"), "and files by their full path");
        assert!(!opens("cmd.exe"));
        assert!(!opens("https://example.com"));
        assert!(!opens(r#"shell:AppsFolder\a" b"#));
    }

    #[test]
    fn the_list_is_by_name_and_a_search_puts_the_best_first() {
        let apps = start();
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Bitwarden", "Hesap Makinesi", "KDE Connect", "Paint"]);
        assert_eq!(found(&apps, "  "), [0, 1, 2, 3]);
        assert_eq!(found(&apps, "pai"), [3]);
        assert_eq!(found(&apps, "makinesi"), [1]);
        assert!(found(&apps, "zzz").is_empty());
    }
}
