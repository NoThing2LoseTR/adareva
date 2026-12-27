use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::{api, brand, dil, media, trash, t, tn};

const FORMAT: u64 = 1;
const MOST_BYTES: u64 = 20 * 1024 * 1024;
const KEPT: usize = 5;
const NOT_OURS: &str = tn!("Bu bir Adareva yedeği değil ya da bozuk.");
const FROM_WINDOWS: &str = tn!("Bu, Windows'taki Adareva'nın yedeği; CachyOS'ta geri yüklenemez.");

fn named(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(t!("Dosyanın yeri anlaşılamadı.").into());
    }
    if media::ending(path) == "adareva" {
        return Ok(path.to_path_buf());
    }
    let mut name = path.as_os_str().to_os_string();
    name.push(".adareva");
    Ok(name.into())
}

fn read(path: &Path) -> Result<Value, String> {
    let size = std::fs::metadata(path).map_err(|e| t!("Dosya okunamadı: {}", e))?;
    if !size.is_file() || size.len() > MOST_BYTES {
        return Err(dil::word(NOT_OURS).into());
    }
    let text = std::fs::read(path).map_err(|e| t!("Dosya okunamadı: {}", e))?;
    let v: Value = serde_json::from_slice(&text).map_err(|_| dil::word(NOT_OURS))?;
    let ours = ["adareva"].iter().chain(brand::BEFORE).any(|n| v.get(format!("{n}-yedek")).and_then(Value::as_u64) == Some(FORMAT));
    if ours && v.get("veriler").is_some_and(Value::is_object) {
        return Ok(v);
    }
    let windows = v.get("format").is_some() && v.get("settings").is_some_and(Value::is_string);
    Err(dil::word(if windows { FROM_WINDOWS } else { NOT_OURS }).into())
}

fn write(path: &Path, v: &Value) -> Result<(), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.yeni"));
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp);
    let made = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp);
    made.and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|_| std::fs::rename(&tmp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            t!("Dosya yazılamadı: {}", e)
        })
}

fn backup(settings: &Value) -> Value {
    let kept: Map<String, Value> = api::KEPT_NAMES.iter().map(|n| (n.to_string(), api::read_kept(n).unwrap_or(Value::Null))).collect();
    json!({
        "adareva-yedek": FORMAT,
        "hakkinda": t!("Adareva'nın (CachyOS) yedeği. Bu dosyaya sahip olan herkes içindeki notları okuyabilir."),
        "surum": env!("ADAREVA_VERSION"),
        "tarih": trash::now_local(),
        "ayarlar": settings,
        "telefon": api::settings_json(),
        "veriler": kept,
    })
}

pub fn save(path: &Path, settings: &Value) -> Result<PathBuf, String> {
    let path = named(path)?;
    if path.exists() && read(&path).is_err() {
        return Err(t!("O adda başka bir dosya var; başka bir ad seçin.").into());
    }
    write(&path, &backup(settings))?;
    Ok(path)
}

pub fn look(path: &Path) -> Result<Value, String> {
    let v = read(path)?;
    Ok(json!({"tarih": v.get("tarih"), "surum": v.get("surum")}))
}

fn keep_now(settings: &Value) -> Result<PathBuf, String> {
    let dir = media::data_dir().join("yedek-oncesi");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = trash::now_local().replace('T', " ").replace(':', "-");
    let mut path = dir.join(format!("{stamp}.adareva"));
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{stamp} ({n}).adareva"));
    }
    write(&path, &backup(settings))?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| media::ending(p) == "adareva").collect();
    old.sort();
    for p in old.iter().rev().skip(KEPT) {
        let _ = std::fs::remove_file(p);
    }
    Ok(path)
}

pub struct Restored {
    pub settings: Value,
    pub before: PathBuf,
    pub restart: bool,
}

pub fn restore(path: &Path, settings_now: &Value) -> Result<Restored, String> {
    let v = read(path)?;
    let before = keep_now(settings_now)?;
    for name in api::KEPT_NAMES {
        match v["veriler"].get(name) {
            Some(Value::Null) | None => api::forget_kept(name),
            Some(kept) => api::write_kept(name, kept)?,
        }
    }
    let mut phone = v.get("telefon").cloned().unwrap_or(Value::Null);
    if let Some(m) = phone.as_object_mut() {
        m.remove("port");
    }
    let was = api::settings_json();
    let restart = phone.is_object() && api::save_settings(&phone).is_ok() && api::settings_json() != was;
    Ok(Restored { settings: v.get("ayarlar").cloned().unwrap_or(Value::Null), before, restart })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn alone<T>(name: &str, f: impl FnOnce(&Path) -> T) -> T {
        let _one = api::tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!("adareva-yedek-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let was = ["XDG_DATA_HOME", "XDG_CONFIG_HOME"].map(|k| (k, std::env::var_os(k)));
        unsafe { was.iter().for_each(|(k, _)| std::env::set_var(k, home.join(k))) };
        let out = f(&home);
        unsafe {
            for (k, v) in was {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
        let _ = std::fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn a_backup_brings_back_the_notes_the_settings_and_the_phone_panel() {
        alone("tam", |home| {
            api::write_kept("notlar", &json!([{"metin": "Süt al"}])).unwrap();
            api::write_kept("raf", &json!(["/a.txt"])).unwrap();
            api::save_settings(&json!({"wifi": false, "port": 9000})).unwrap();
            let file = save(&home.join("Adareva yedeği"), &json!({"adaSekli": "yuzen"})).unwrap();
            assert_eq!(file, home.join("Adareva yedeği.adareva"));
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "only the user reads it");
            assert!(look(&file).unwrap()["tarih"].as_str().is_some_and(|t| t.len() == 19));

            api::write_kept("notlar", &json!([])).unwrap();
            api::write_kept("yapilacaklar", &json!([1])).unwrap();
            api::save_settings(&json!({"wifi": true, "port": 9100})).unwrap();
            let r = restore(&file, &json!({"adaSekli": "asili"})).unwrap();
            assert_eq!(r.settings["adaSekli"], "yuzen");
            assert_eq!(api::read_kept("notlar").unwrap()[0]["metin"], "Süt al");
            assert_eq!(api::read_kept("yapilacaklar"), None, "there were none then");
            let phone = api::settings_json();
            assert_eq!((phone["wifi"].as_bool(), phone["port"].as_u64()), (Some(false), Some(9100)), "the port in use stays");
            assert!(r.restart);

            let again = restore(&r.before, &json!({})).unwrap();
            assert_eq!(again.settings["adaSekli"], "asili");
            assert_eq!(api::read_kept("yapilacaklar"), Some(json!([1])));
        });
    }

    #[test]
    fn only_a_backup_is_read_and_only_a_backup_is_written_over() {
        alone("yabanci", |home| {
            api::write_kept("notlar", &json!([{"metin": "kalsın"}])).unwrap();
            let other = home.join("baska.adareva");
            for text in ["", "{}", "[1]", r#"{"adareva-yedek":2,"veriler":{}}"#, r#"{"adareva-yedek":1}"#] {
                std::fs::write(&other, text).unwrap();
                assert_eq!(look(&other).unwrap_err(), NOT_OURS, "{text}");
                assert!(restore(&other, &json!({})).is_err());
                assert!(save(&other, &json!({})).is_err(), "someone else's file");
                assert_eq!(std::fs::read_to_string(&other).unwrap(), text);
            }
            std::fs::write(&other, r#"{"about":"An Adareva backup.","format":1,"version":"1.5.0","settings":"theme = \"black\"","notes":[]}"#).unwrap();
            assert_eq!(look(&other).unwrap_err(), FROM_WINDOWS);
            assert_eq!(api::read_kept("notlar").unwrap()[0]["metin"], "kalsın", "nothing changed");
            assert!(save(Path::new("goreli.adareva"), &json!({})).is_err());
            assert!(save(&home.join("yok/yedek.adareva"), &json!({})).is_err(), "no such folder");
        });
    }

    #[test]
    fn the_states_before_a_restore_are_the_last_five() {
        alone("eski", |_| {
            let dir = media::data_dir().join("yedek-oncesi");
            std::fs::create_dir_all(&dir).unwrap();
            for i in 0..7 {
                std::fs::write(dir.join(format!("2020-01-0{} 00-00-00.adareva", i + 1)), "x").unwrap();
            }
            let now = keep_now(&json!({})).unwrap();
            let left = std::fs::read_dir(&dir).unwrap().count();
            assert_eq!(left, KEPT);
            assert!(now.exists() && !dir.join("2020-01-03 00-00-00.adareva").exists() && dir.join("2020-01-04 00-00-00.adareva").exists());
        });
    }
}
