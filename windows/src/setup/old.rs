use std::path::Path;

use windows::Win32::NetworkManagement::WindowsFirewall::{INetFwPolicy2, INetFwRule, NetFwPolicy2};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDispatch};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteTreeW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::System::Variant::{VARIANT, VT_DISPATCH, VariantClear};
use windows::core::{BSTR, HSTRING, Interface, PWSTR};

use crate::brand::before;
use crate::log;

const HEADER: &str = "# Adareva settings. Empty = all defaults.";
const NOTIFICATIONS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const TRAY: &str = r"Control Panel\NotifyIconSettings";

pub fn tidy() {
    config_header();
    crate::net::spawn("old-names", || {
        super::install::clear_left_behind(&crate::config::data_dir());
        notification_settings();
        tray_settings();
        temp_files();
    });
}

fn config_header() {
    let path = crate::config::config_path();
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let Some(new) = renamed_header(&text) else { return };
    let tmp = path.with_extension("toml.tmp");
    if let Err(e) = std::fs::write(&tmp, new).and_then(|_| std::fs::rename(&tmp, &path)) {
        let _ = std::fs::remove_file(&tmp);
        log::debug(&format!("config.toml's first line: {e}"));
    }
}

fn renamed_header(text: &str) -> Option<String> {
    let (first, rest) = match text.find('\n') {
        Some(i) => (&text[..i], &text[i..]),
        None => (text, ""),
    };
    let cr = if first.ends_with('\r') { "\r" } else { "" };
    first.starts_with(before::HEADER).then(|| format!("{HEADER}{cr}{rest}"))
}

pub fn keep_defaults(config: &Path) {
    let have = std::fs::read_to_string(config).unwrap_or_default();
    let Some(new) = with_defaults(&have, before::DEFAULTS) else { return };
    let tmp = config.with_extension("toml.tmp");
    if let Err(e) = std::fs::write(&tmp, new).and_then(|_| std::fs::rename(&tmp, config)) {
        let _ = std::fs::remove_file(&tmp);
        log::debug(&format!("the settings of {}: {e}", before::NAME));
    }
}

fn with_defaults(text: &str, defaults: &[(&str, &str, &str)]) -> Option<String> {
    let have: toml::Table = text.parse().ok()?;
    let mut out = text.to_string();
    for (table, key, value) in defaults {
        if have.get(*table).is_none_or(|t| t.get(key).is_none()) {
            out = crate::settings::edit::set_value(&out, table, key, value);
        }
    }
    (out != text && crate::config::parse_most(&out).is_ok()).then_some(out)
}

pub fn was_it(exe: &str) -> bool {
    was(exe, before::EXE)
}

pub fn was_its_saver(scr: &str) -> bool {
    was(scr, before::SCREEN_SAVER)
}

fn was(file: &str, name: &str) -> bool {
    let file = file.trim().trim_matches('"');
    if !is_named(file, name) {
        return false;
    }
    let path = Path::new(file);
    match std::fs::read(path) {
        Ok(program) => is_marked(&program),
        Err(_) => {
            let folder = path.parent();
            let made = folder.and_then(Path::file_name).is_some_and(|f| f.eq_ignore_ascii_case(before::NAME));
            let me = std::env::current_exe().ok();
            before::MARK.is_empty() || made || (folder.is_some() && folder == me.as_deref().and_then(Path::parent))
        }
    }
}

pub fn is_marked(program: &[u8]) -> bool {
    before::MARK.is_empty() || program.windows(before::MARK.len()).any(|w| w == before::MARK)
}

fn subkeys(key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut open).is_err() {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 512];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(open, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(open);
    }
    out
}

fn text(key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    let n = buf.iter().position(|c| *c == 0)?;
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..n]))
}

fn delete(key: &str) {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
}

fn notification_settings() {
    for app in subkeys(NOTIFICATIONS).into_iter().filter(|k| is_old_package(k)) {
        delete(&format!(r"{NOTIFICATIONS}\{app}"));
    }
}

fn is_old_package(key: &str) -> bool {
    let n = before::PACKAGE.len();
    key.get(..n).is_some_and(|s| s.eq_ignore_ascii_case(before::PACKAGE)) && key[n..].starts_with('_')
}

fn tray_settings() {
    for icon in subkeys(TRAY) {
        let key = format!(r"{TRAY}\{icon}");
        if text(&key, "ExecutablePath").is_some_and(|exe| was_it(&exe) && !Path::new(&exe).is_file()) {
            delete(&key);
        }
    }
}

fn temp_files() {
    let Ok(all) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for f in all.flatten() {
        let name = f.file_name().to_string_lossy().to_lowercase();
        let ours = || before::MARK.is_empty() || std::fs::read(f.path()).is_ok_and(|b| is_marked(&b));
        if before::TEMP.iter().any(|t| name.starts_with(t)) && f.file_type().is_ok_and(|t| t.is_file()) && ours() {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

pub fn firewall(all: bool) {
    let gone = |exe: &str| was_it(exe) || (all && is_named(exe, super::install::EXE));
    if let Err(e) = forget_rules(gone) {
        log::debug(&format!("firewall: {e}"));
    }
}

fn is_named(path: &str, name: &str) -> bool {
    path.trim_matches('"').rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

pub fn forget_rules(gone: impl Fn(&str) -> bool) -> windows::core::Result<()> {
    for _ in 0..4 {
        let names = matching_rules(&gone)?;
        if names.is_empty() {
            return Ok(());
        }
        let rules = unsafe { CoCreateInstance::<_, INetFwPolicy2>(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?.Rules()? };
        for name in names {
            unsafe { rules.Remove(&BSTR::from(name.as_str()))? };
        }
    }
    Ok(())
}

fn matching_rules(gone: &impl Fn(&str) -> bool) -> windows::core::Result<Vec<String>> {
    let mut names = Vec::new();
    each_rule(|rule| unsafe {
        if rule.ApplicationName().is_ok_and(|exe| gone(&String::from_utf16_lossy(&exe)))
            && let Ok(name) = rule.Name()
        {
            names.push(String::from_utf16_lossy(&name));
        }
    })?;
    names.sort();
    names.dedup();
    Ok(names)
}

pub fn each_rule(mut look: impl FnMut(&INetFwRule)) -> windows::core::Result<()> {
    unsafe {
        let rules = CoCreateInstance::<_, INetFwPolicy2>(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?.Rules()?;
        let each: IEnumVARIANT = rules._NewEnum()?.cast()?;
        loop {
            let mut item = [VARIANT::default()];
            let mut got = 0u32;
            if each.Next(&mut item, &mut got).is_err() || got == 0 {
                break;
            }
            let v = &item[0].Anonymous.Anonymous;
            if v.vt == VT_DISPATCH
                && let Some(rule) = v.Anonymous.pdispVal.as_ref().and_then(|d: &IDispatch| d.cast::<INetFwRule>().ok())
            {
                look(&rule);
            }
            let _ = VariantClear(&mut item[0]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_on_before_stays_on_unless_it_was_set() {
        let on = [("saver", "enabled", "true"), ("sensors", "wifi", "true"), ("screenshots", "key", "\"printscreen\"")];
        let new = with_defaults("theme = \"glass\"\n\n[sensors]\nport = 9000\nwifi = false\n", &on).unwrap();
        let c = crate::config::parse(&new).unwrap();
        assert_eq!((c.saver.enabled, c.sensors.wifi, c.sensors.port, c.theme.as_str()), (true, false, 9000, "glass"));
        assert_eq!(c.screenshots.key, crate::window::hotkeys::Hotkey::parse("printscreen").unwrap());
        assert_eq!(with_defaults(&new, &on), None, "once");
        assert_eq!(with_defaults("[saver\n", &on), None);
        assert!(before::DEFAULTS.is_empty() || crate::config::parse(&with_defaults("", before::DEFAULTS).unwrap()).is_ok());
    }

    #[test]
    fn only_the_old_first_line_of_the_settings_changes() {
        let was = before::HEADER;
        let old = format!("{was} settings. Empty = all defaults. See README for every option.\n[general]\nlanguage = \"tr\"\n");
        assert_eq!(renamed_header(&old).unwrap(), format!("{HEADER}\n[general]\nlanguage = \"tr\"\n"));
        assert_eq!(renamed_header(&format!("{was} settings.\r\n[a]\r\n")).unwrap(), format!("{HEADER}\r\n[a]\r\n"));
        assert_eq!(renamed_header(was).unwrap(), HEADER);
        assert!(renamed_header(&format!("{HEADER}\n")).is_none());
        assert!(renamed_header(&format!("[general]\n{was}\n")).is_none(), "only the first line");
    }

    #[test]
    fn the_old_program_and_package_are_known_by_name() {
        let (name, exe) = (before::NAME, before::EXE);
        assert!(was_it(&format!(r"C:\Users\B\AppData\Local\Programs\{name}\{exe}")), "gone from its folder");
        assert!(was_it(&format!(r#""{{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}}\Programs\{name}\{name}.EXE""#)));
        assert!(!was_it(&format!(r"C:\Users\B\AppData\Local\Programs\Adareva\{}", super::super::install::EXE)));
        assert!(!was_it(&format!(r"C:\Tools\{exe}.bak")));
        let d = std::env::temp_dir().join(format!("np-old-{}", std::process::id())).join(name);
        std::fs::create_dir_all(&d).unwrap();
        let there = d.join(exe).to_string_lossy().into_owned();
        std::fs::write(&there, [b"MZ", before::MARK, b"..."].concat()).unwrap();
        assert!(was_it(&there));
        std::fs::write(&there, "another maker's").unwrap();
        assert_eq!(was_it(&there), before::MARK.is_empty(), "a program of another maker, named the same");
        let saver = d.join(before::SCREEN_SAVER).to_string_lossy().into_owned();
        assert!(was_its_saver(&saver) && !was_its_saver(&there), "gone from its folder");
        std::fs::write(&saver, "another maker's").unwrap();
        assert_eq!(was_its_saver(&saver), before::MARK.is_empty());
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
        assert!(is_named(r"C:\Users\B\AppData\Local\Programs\Adareva\Adareva.exe", "adareva.exe"));
        let package = before::PACKAGE;
        assert!(is_old_package(&format!("{package}_abcd1234efgh0!{name}")));
        assert!(!is_old_package("Adareva.Personal2_abcd1234efgh0!Adareva"));
        assert!(!is_old_package(package) && !is_old_package(name));
    }
}
