use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use crate::dil;

use crate::t;

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub comment: String,
}

const OWN: &str = "adareva-dosya-";

fn data_home() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".local/share"))
}

pub fn dirs() -> Vec<PathBuf> {
    let data_home = data_home();
    let data_dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut out = vec![data_home.join("applications")];
    out.extend(data_dirs.split(':').filter(|d| d.starts_with('/')).map(|d| Path::new(d).join("applications")));
    out.push(data_home.join("flatpak/exports/share/applications"));
    out.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert(d.clone()));
    out
}

pub fn parse(id: &str, text: &str) -> Option<App> {
    let mut in_entry = false;
    let mut kind = String::new();
    let (mut name, mut name_tr, mut icon, mut comment, mut comment_tr, mut generic, mut generic_tr) = Default::default();
    let mut hidden = false;
    let mut only: Option<String> = None;
    let mut not = String::new();
    let mut exec = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), unescape(v.trim()));
        match k {
            "Type" => kind = v,
            "Name" => name = v,
            "Name[tr]" | "Name[tr_TR]" => name_tr = v,
            "Comment" => comment = v,
            "Comment[tr]" | "Comment[tr_TR]" => comment_tr = v,
            "GenericName" => generic = v,
            "GenericName[tr]" | "GenericName[tr_TR]" => generic_tr = v,
            "Icon" => icon = v,
            "NoDisplay" | "Hidden" => hidden |= v == "true",
            "OnlyShowIn" => only = Some(v),
            "NotShowIn" => not = v,
            "Exec" => exec = !v.is_empty(),
            _ => {}
        }
    }
    let shows_in_kde = |list: &str| list.split(';').any(|d| d.trim() == "KDE");
    if kind != "Application" || (hidden && !id.starts_with(OWN)) || !exec || only.as_deref().is_some_and(|o| !shows_in_kde(o)) || shows_in_kde(&not) {
        return None;
    }
    if !dil::turkish() {
        (name_tr, generic_tr, comment_tr) = Default::default();
    }
    let name = [name_tr, name].into_iter().find(|s: &String| !s.is_empty())?;
    let comment = [generic_tr, comment_tr, generic, comment].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Some(App { id: id.to_string(), name, icon: if icon.is_empty() { "application-x-executable".into() } else { icon }, comment })
}

fn unescape(v: &str) -> String {
    v.replace("\\s", " ").replace("\\n", " ").replace("\\t", " ").replace("\\\\", "\\")
}

pub fn list_in(dirs: &[PathBuf]) -> Vec<App> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        let mut stack = vec![dir.clone()];
        let mut depth_guard = 0;
        while let Some(d) = stack.pop() {
            depth_guard += 1;
            if depth_guard > 200 {
                break;
            }
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let Some(rel) = path.strip_prefix(dir).ok().and_then(Path::to_str) else { continue };
                let Some(id) = rel.strip_suffix(".desktop") else { continue };
                let id = id.replace('/', "-");
                if !seen.insert(id.clone()) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                if let Some(app) = parse(&id, &text) {
                    out.push(app);
                }
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub fn list_json() -> Value {
    let apps: Vec<Value> = list_in(&dirs()).into_iter().map(|a| json!({"id": a.id, "ad": a.name, "simge": a.icon, "aciklama": a.comment})).collect();
    json!({"uygulamalar": apps})
}

fn value(s: &str) -> String {
    s.replace('\\', "\\\\")
}

fn argument(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    value(&out)
}

fn about<'a>(stem: &str, apps: &'a [App]) -> Option<&'a App> {
    let s = stem.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let named = |name: &str| s.match_indices(name).any(|(i, _)| edge(s[..i].chars().next_back()) && edge(s[i + name.len()..].chars().next()));
    let real = || apps.iter().filter(|a| !a.id.starts_with(OWN));
    real().find(|a| a.name.to_lowercase() == s).or_else(|| real().filter(|a| a.name.chars().count() >= 4 && named(&a.name.to_lowercase())).max_by_key(|a| a.name.chars().count()))
}

fn start_line(path: &Path, ending: &str) -> String {
    let file = argument(&path.to_string_lossy());
    let runs = path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    match ending {
        _ if runs => file,
        "sh" | "bash" => format!("bash {file}"),
        "py" => format!("python3 {file}"),
        _ => format!("xdg-open {file}"),
    }
}

fn kind_icon(path: &Path, ending: &str) -> String {
    match ending {
        "sh" | "bash" => "application-x-shellscript".into(),
        "py" => "text-x-python".into(),
        "appimage" => "application-vnd.appimage".into(),
        _ => {
            let said = Command::new("xdg-mime").args(["query", "filetype"]).arg(path).output();
            let mime = said.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
            if mime.contains('/') && !mime.contains([' ', '\n']) { mime.replace('/', "-") } else { "application-x-executable".into() }
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Added {
    pub id: String,
    pub name: String,
    pub instead_of: Option<String>,
}

pub fn add_file(path: &str, into: &Path, apps: &[App]) -> Result<Added, String> {
    let file = Path::new(path);
    if !file.is_absolute() || path.chars().any(char::is_control) || !file.is_file() {
        return Err(t!("Dosya bulunamadı.").into());
    }
    let ending = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let id = format!("{OWN}{:08x}", path.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)));
    let (mut name, icon, start, instead_of);
    if ending == "desktop" {
        let text = std::fs::read_to_string(file).map_err(|e| t!("Dosya okunamadı: {}", e))?;
        let app = parse(OWN, &text).ok_or(t!("Bu dosya bir uygulama başlatıcısı değil."))?;
        if let Some(there) = apps.iter().find(|a| a.name == app.name && file.file_stem().is_some_and(|s| s.to_string_lossy() == a.id)) {
            return Ok(Added { id: there.id.clone(), name: there.name.clone(), instead_of: None });
        }
        let line = text.lines().map(str::trim).find_map(|l| l.strip_prefix("Exec=")).unwrap_or_default().to_string();
        (name, icon, start, instead_of) = (app.name, app.icon, line, None);
    } else {
        if ending == "appimage" {
            let mut rights = file.metadata().map_err(|e| e.to_string())?.permissions();
            if rights.mode() & 0o100 == 0 {
                rights.set_mode(rights.mode() | 0o100);
                std::fs::set_permissions(file, rights).map_err(|e| t!("AppImage'a çalıştırma izni verilemedi: {}", e))?;
            }
        }
        let app = about(&stem, apps);
        let same = app.filter(|a| a.name.to_lowercase() == stem.to_lowercase());
        name = same.map_or_else(|| stem.clone(), |a| a.name.clone());
        icon = app.map_or_else(|| kind_icon(file, &ending), |a| a.icon.clone());
        start = start_line(file, &ending);
        instead_of = same.map(|a| a.id.clone());
    }
    if name.trim().is_empty() {
        name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    }
    let folder = file.parent().unwrap_or(Path::new("/")).to_string_lossy().into_owned();
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment={}\nIcon={}\nExec={start}\nPath={}\nTerminal=false\nNoDisplay=true\n",
        value(&name),
        value(&t!("Kendi dosyanız: {}", file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())),
        value(&icon),
        value(&folder)
    );
    std::fs::create_dir_all(into).and_then(|_| std::fs::write(into.join(format!("{id}.desktop")), entry)).map_err(|e| t!("Eklenemedi: {}", e))?;
    Ok(Added { id, name, instead_of })
}

pub fn remove_file(id: &str, from: &Path) -> bool {
    let ours = id.strip_prefix(OWN).is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    ours && std::fs::remove_file(from.join(format!("{id}.desktop"))).is_ok()
}

pub fn file_json(body: &Value) -> Result<Value, String> {
    let dir = data_home().join("applications");
    if let Some(id) = body.get("sil").and_then(Value::as_str) {
        return Ok(json!({"tamam": remove_file(id, &dir)}));
    }
    let path = body.get("yol").and_then(Value::as_str).ok_or("yol")?;
    let added = add_file(path, &dir, &list_in(&dirs()))?;
    let _ = Command::new("kbuildsycoca6").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    Ok(json!({"id": added.id, "ad": added.name, "yerine": added.instead_of}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("adareva-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn installed() -> Vec<App> {
        let app = |id: &str, name: &str, icon: &str| App { id: id.into(), name: name.into(), icon: icon.into(), comment: String::new() };
        vec![app("vesktop", "Vesktop", "vesktop"), app("org.kde.kcalc", "KCalc", "accessories-calculator"), app("a.not", "Not", "not")]
    }

    #[test]
    fn a_script_becomes_an_app_that_runs_where_it_is() {
        let d = folder("dosya");
        let script = d.join("vesktop.sh");
        std::fs::write(&script, "#!/bin/bash\npwd > nerede.txt\n").unwrap();
        let apps = d.join("applications");
        let path = script.to_string_lossy().into_owned();
        let added = add_file(&path, &apps, &installed()).unwrap();
        assert_eq!((added.name.as_str(), added.instead_of.as_deref()), ("Vesktop", Some("vesktop")), "it stands for the app of its name");
        let list = list_in(&[apps.clone()]);
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].id.as_str(), list[0].icon.as_str(), list[0].comment.as_str()), (added.id.as_str(), "vesktop", "Kendi dosyanız: vesktop.sh"));
        let text = std::fs::read_to_string(apps.join(format!("{}.desktop", added.id))).unwrap();
        assert!(text.contains(&format!("\nExec=bash \"{path}\"\n")) && text.contains(&format!("\nPath={}\n", d.display())) && text.contains("NoDisplay=true"), "{text}");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(add_file(&path, &apps, &installed()).unwrap().id, added.id);
        assert!(std::fs::read_to_string(apps.join(format!("{}.desktop", added.id))).unwrap().contains(&format!("\nExec=\"{path}\"\n")));
        std::fs::write(apps.join("vesktop.desktop"), "x").unwrap();
        assert!(!remove_file("vesktop", &apps) && !remove_file("adareva-dosya-../vesktop", &apps));
        assert!(remove_file(&added.id, &apps) && !remove_file(&added.id, &apps));
        assert!(apps.join("vesktop.desktop").exists() && script.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn other_files_keep_their_name_and_open_with_their_own_app() {
        let d = folder("dosya2");
        let apps = d.join("applications");
        let make = |name: &str| {
            let p = d.join(name);
            std::fs::write(&p, "x").unwrap();
            p.to_string_lossy().into_owned()
        };
        let entry = |a: &Added| std::fs::read_to_string(apps.join(format!("{}.desktop", a.id))).unwrap();
        let a = add_file(&make("vesktop_başlat.sh"), &apps, &installed()).unwrap();
        assert_eq!((a.name.as_str(), a.instead_of), ("vesktop_başlat", None));
        assert!(entry(&add_file(&make("vesktop_başlat.sh"), &apps, &installed()).unwrap()).contains("\nIcon=vesktop\n"), "a script about Vesktop has its picture");
        assert!(entry(&add_file(&make("yedek al.py"), &apps, &installed()).unwrap()).contains("Exec=python3 \""));
        assert!(entry(&add_file(&make("rapor.odt"), &apps, &installed()).unwrap()).contains("Exec=xdg-open \""));
        let image = make("Oyun.AppImage");
        let e = entry(&add_file(&image, &apps, &installed()).unwrap());
        assert!(e.contains(&format!("Exec=\"{image}\"")) && e.contains("Icon=application-vnd.appimage"), "{e}");
        assert!(Path::new(&image).metadata().unwrap().permissions().mode() & 0o100 != 0);
        let l = d.join("Oyun.desktop");
        std::fs::write(&l, "[Desktop Entry]\nType=Application\nName=Oyunum\nIcon=oyun\nExec=env A=1 /opt/oyun %U\n").unwrap();
        let a = add_file(&l.to_string_lossy(), &apps, &installed()).unwrap();
        assert!(a.name == "Oyunum" && entry(&a).contains("\nExec=env A=1 /opt/oyun %U\n"));
        for bad in ["yok.sh", "/yok/boyle.sh", ""] {
            assert!(add_file(bad, &apps, &installed()).is_err(), "{bad}");
        }
        std::fs::write(&l, "boş").unwrap();
        assert!(add_file(&l.to_string_lossy(), &apps, &installed()).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn odd_names_are_quoted_as_the_desktop_entry_rules_say() {
        assert_eq!(argument("/a b/c.sh"), "\"/a b/c.sh\"");
        assert_eq!(argument("/a$b`c\"d%e"), "\"/a\\\\$b\\\\`c\\\\\"d%%e\"");
        assert_eq!(argument("/a\\b"), "\"/a\\\\\\\\b\"");
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn apps_come_from_menu_entries_in_turkish_with_the_users_own_first() {
        let root = std::env::temp_dir().join(format!("adareva-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (user, system) = (root.join("user"), root.join("system"));
        write(&system, "org.kde.kcalc.desktop", "[Desktop Entry]\nType=Application\nName=KCalc\nName[tr]=KCalc Hesap Makinesi\nGenericName=Scientific Calculator\nGenericName[tr]=Bilimsel Hesap Makinesi\nIcon=accessories-calculator\nExec=kcalc\n\n[Desktop Action New]\nName=Yeni\nExec=kcalc --new\n");
        write(&system, "hidden.desktop", "[Desktop Entry]\nType=Application\nName=Gizli\nExec=x\nNoDisplay=true\n");
        write(&system, "gnome-only.desktop", "[Desktop Entry]\nType=Application\nName=Gnome\nExec=x\nOnlyShowIn=GNOME;\n");
        write(&system, "link.desktop", "[Desktop Entry]\nType=Link\nName=Bağlantı\nURL=https://kde.org\n");
        write(&system, "kde4/okular.desktop", "[Desktop Entry]\nType=Application\nName=Okular\nExec=okular %U\n");
        write(&system, "vesktop.desktop", "[Desktop Entry]\nType=Application\nName=Vesktop\nExec=vesktop\nIcon=vesktop\n");
        write(&user, "vesktop.desktop", "[Desktop Entry]\nType=Application\nName=Vesktop (benim)\nExec=vesktop --flag\nIcon=vesktop\n");
        let apps = list_in(&[user, system]);
        let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["org.kde.kcalc", "kde4-okular", "vesktop"]);
        assert_eq!(apps[0].name, "KCalc Hesap Makinesi");
        assert_eq!(apps[0].comment, "Bilimsel Hesap Makinesi");
        assert_eq!(apps[0].icon, "accessories-calculator");
        assert_eq!(apps[1].icon, "application-x-executable");
        assert_eq!(apps[2].name, "Vesktop (benim)");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn entries_hidden_from_kde_are_left_out() {
        assert!(parse("a", "[Desktop Entry]\nType=Application\nName=A\nExec=a\nNotShowIn=KDE;\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nType=Application\nName=A\nExec=a\nHidden=true\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nType=Application\nName=A\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nType=Application\nName=A\nExec=a\nOnlyShowIn=KDE;GNOME;\n").is_some());
        assert_eq!(parse("a", "[Desktop Entry]\nType=Application\nName=A\\sB\nExec=a\n").unwrap().name, "A B");
    }
}
