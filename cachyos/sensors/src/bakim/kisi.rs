use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value};

use super::isler::{failed_units, folder_size};
use super::zaman::DAY;
use super::{listed, size};
use crate::t;
use crate::jobs::which;
use crate::media::home;

pub const PERSONAL: &str = "--bakim-kisi";

pub fn main(args: &[String]) -> i32 {
    let arg = |i: usize| args.get(i).map_or("", String::as_str);
    match arg(0) {
        "aur" => aur(),
        "tarayici" => browsers(),
        "uygulama" => apps(),
        "kucuk" => thumbnails(),
        "flatpak" => flatpak(),
        "flatpak-artik" => flatpak_unused(),
        "cop" => trash(),
        "golge" => shaders(),
        "kde" => kde(),
        "program" => crashed_ones(arg(1)),
        "hizmet-onar" => mend_services(),
        "fare" => mouse(),
        "fare-geri" => mouse_back(arg(1)),
        "hizmet-bak" => {
            for u in user_units() {
                println!("= {u}");
            }
        }
        "aur-denetim" => super::aur::ask(),
        "aur-bak" => {
            for p in aur_updates() {
                println!("= {p}");
            }
        }
        _ => return 2,
    }
    0
}

pub const BROWSERS: [(&str, &[&str], &[&str]); 13] = [
    ("Firefox", &["firefox", "firefox-bin"], &[".cache/mozilla/firefox", ".var/app/org.mozilla.firefox/cache/mozilla/firefox"]),
    ("Zen", &["zen", "zen-bin"], &[".cache/zen", ".var/app/app.zen_browser.zen/cache/zen"]),
    ("LibreWolf", &["librewolf"], &[".cache/librewolf", ".var/app/io.gitlab.librewolf-community/cache/librewolf"]),
    ("Floorp", &["floorp"], &[".cache/floorp"]),
    ("Waterfox", &["waterfox", "waterfox-bin"], &[".cache/waterfox"]),
    ("Cachy Browser", &["cachy-browser"], &[".cache/cachy"]),
    ("Chrome", &["chrome"], &[".cache/google-chrome", ".var/app/com.google.Chrome/cache/google-chrome"]),
    ("Chromium", &["chromium"], &[".cache/chromium", ".var/app/org.chromium.Chromium/cache/chromium"]),
    ("Brave", &["brave"], &[".cache/BraveSoftware", ".var/app/com.brave.Browser/cache/BraveSoftware"]),
    ("Vivaldi", &["vivaldi-bin"], &[".cache/vivaldi"]),
    ("Edge", &["msedge"], &[".cache/microsoft-edge", ".var/app/com.microsoft.Edge/cache/microsoft-edge"]),
    ("Opera", &["opera"], &[".cache/opera"]),
    ("Thorium", &["thorium"], &[".cache/thorium"]),
];

const PARTS: [&str; 5] = ["Cache", "Code Cache", "GPUCache", "DawnWebGPUCache", "DawnGraphiteCache"];
pub const APPS: [(&str, &[&str], &[&str]); 7] = [
    ("Discord", &["Discord", "DiscordCanary", "DiscordPTB"], &[".config/discord", ".config/discordcanary", ".config/discordptb", ".var/app/com.discordapp.Discord/config/discord"]),
    ("Vesktop", &["vesktop", "vesktop.bin"], &[".config/vesktop/sessionData", ".var/app/dev.vencord.Vesktop/config/vesktop/sessionData"]),
    ("Steam", &["steam", "steamwebhelper"], &[".local/share/Steam/config/htmlcache", ".local/share/Steam/config/htmlcache/Default"]),
    ("Heroic", &["heroic"], &[".config/heroic", ".var/app/com.heroicgameslauncher.hgl/config/heroic"]),
    ("Spotify", &["spotify"], &[".cache/spotify/Browser", ".cache/spotify/Default"]),
    ("VS Code", &["code", "code-oss", "codium"], &[".config/Code", ".config/Code - OSS", ".config/VSCodium"]),
    ("Element", &["element-desktop"], &[".config/Element"]),
];

const SHADERS: [&str; 6] = [".cache/nvidia/GLCache", ".nv/GLCache", ".cache/mesa_shader_cache", ".cache/mesa_shader_cache_db", ".cache/radv_builtin_shaders", ".local/share/Steam/steamapps/shadercache"];

pub fn running() -> Vec<String> {
    let me = std::fs::metadata("/proc/self").map(|m| m.uid()).ok();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) && e.metadata().map(|m| m.uid()).ok() == me)
        .filter_map(|e| std::fs::read_to_string(e.path().join("comm")).ok())
        .map(|c| c.trim().to_string())
        .collect()
}

pub fn open_ones(all: &[(&'static str, &[&str], &[&str])], ran: &[String]) -> Vec<&'static str> {
    all.iter().filter(|(_, exes, _)| exes.iter().any(|e| ran.iter().any(|r| r == e))).map(|(n, ..)| *n).collect()
}

fn cache_parts(dir: &Path) -> Vec<PathBuf> {
    PARTS.iter().map(|p| dir.join(p)).filter(|p| p.is_dir() && !p.is_symlink()).collect()
}

pub fn cache_sizes() -> (u64, u64) {
    let h = home();
    let browsers = BROWSERS.iter().flat_map(|(_, _, dirs)| dirs.iter()).map(|d| folder_size(&h.join(d))).sum();
    let apps = APPS.iter().flat_map(|(_, _, dirs)| dirs.iter()).flat_map(|d| cache_parts(&h.join(d))).map(|d| folder_size(&d)).sum();
    (browsers, apps)
}

pub fn empty(dir: &Path, older: Option<SystemTime>) -> u64 {
    if dir.is_symlink() || !dir.is_dir() {
        return 0;
    }
    let mut gone = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(m)) = (e.path(), e.metadata()) else { continue };
        if m.is_dir() {
            gone += empty(&path, older);
            if std::fs::remove_dir(&path).is_err() && older.is_none() {
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700));
                gone += empty(&path, None);
                let _ = std::fs::remove_dir(&path);
            }
        } else {
            let used = m.accessed().into_iter().chain(m.modified()).max();
            if older.is_none_or(|o| used.is_some_and(|u| u < o)) && std::fs::remove_file(&path).is_ok() {
                gone += m.len();
            }
        }
    }
    gone
}

fn cleared(what: &str, gone: u64, open: &[&str]) {
    let skipped = if open.is_empty() { String::new() } else { t!(" Açık olduğu için atlananlar: {}.", listed(&open.iter().map(|s| s.to_string()).collect::<Vec<_>>())) };
    if gone == 0 {
        println!("+ {}", t!("{}: silinecek bir şey yok.{}", what, skipped));
    } else {
        println!("+ {}", t!("{} temizlendi: {}.{}", what, size(gone), skipped));
    }
}

fn browsers() {
    let open = open_ones(&BROWSERS, &running());
    let gone = BROWSERS.iter().filter(|(n, ..)| !open.contains(n)).flat_map(|(_, _, dirs)| dirs.iter()).map(|d| empty(&home().join(d), None)).sum();
    cleared(t!("Tarayıcı önbellekleri"), gone, &open);
}

fn apps() {
    let open = open_ones(&APPS, &running());
    let gone = APPS.iter().filter(|(n, ..)| !open.contains(n)).flat_map(|(_, _, dirs)| dirs.iter()).flat_map(|d| cache_parts(&home().join(d))).map(|d| empty(&d, None)).sum();
    cleared(t!("Uygulama önbellekleri"), gone, &open);
}

fn crashed_ones(names: &str) {
    let names: Vec<&str> = names.split(',').collect();
    let ran = running();
    let (mut done, mut open, mut gone) = (Vec::new(), Vec::new(), 0);
    for (all, whole) in [(&APPS[..], false), (&BROWSERS[..], true)] {
        for (name, exes, dirs) in all.iter().filter(|(_, exes, _)| exes.iter().any(|e| names.contains(e))) {
            if exes.iter().any(|e| ran.iter().any(|r| r == e)) {
                open.push(name.to_string());
                continue;
            }
            for d in *dirs {
                let d = home().join(d);
                gone += if whole { empty(&d, None) } else { cache_parts(&d).iter().map(|p| empty(p, None)).sum() };
            }
            done.push(name.to_string());
        }
    }
    if !done.is_empty() {
        println!("+ {}", t!("Önbelleği temizlendi: {} ({}).", listed(&done), size(gone)));
    }
    if !open.is_empty() {
        println!("> {}", t!("{} açık olduğu için önbelleğine dokunulmadı; kapatıp Discord, Steam ve uygulama önbellekleri işini çalıştırabilirsin.", listed(&open)));
    }
}

fn user_units() -> Vec<String> {
    let out = Command::new("systemctl").args(["--user", "list-units", "--failed", "--plain", "--no-legend", "--no-pager", "--full"]).output();
    out.map(|o| failed_units(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

fn mend_services() {
    let user = |args: &[&str]| Command::new("timeout").args(["40", "systemctl", "--user"]).args(args).output().is_ok_and(|o| o.status.success());
    let failed = user_units();
    if failed.is_empty() {
        println!("+ {}", t!("Çökmüş kullanıcı hizmeti kalmamış."));
        return;
    }
    let (mut well, mut bad) = (Vec::new(), Vec::new());
    for u in failed {
        user(&["reset-failed", &u]);
        if !u.ends_with(".service") || u.starts_with("app-") || user(&["restart", &u]) { well.push(u) } else { bad.push(u) }
    }
    if !well.is_empty() {
        println!("+ {}", t!("Çökmüş kullanıcı hizmetleri toparlandı: {}.", listed(&well)));
    }
    if !bad.is_empty() {
        println!("! {}", t!("Yine çalışmayan kullanıcı hizmeti: {}. Ayrıntısı: journalctl --user -u {}", listed(&bad), bad[0]));
    }
}

pub fn thumbnail_dir() -> PathBuf {
    home().join(".cache/thumbnails")
}

fn thumbnails() {
    let month = SystemTime::now() - Duration::from_secs(30 * DAY as u64);
    cleared(t!("Eski dosya önizlemeleri"), empty(&thumbnail_dir(), Some(month)), &[]);
}

pub fn aur_builds() -> Vec<PathBuf> {
    [".cache/paru/clone", ".cache/yay"].iter().flat_map(|d| std::fs::read_dir(home().join(d)).into_iter().flatten().flatten()).map(|e| e.path()).filter(|p| p.join("PKGBUILD").is_file() && !p.is_symlink()).collect()
}

fn aur() {
    if running().iter().any(|r| matches!(r.as_str(), "makepkg" | "paru" | "yay")) {
        println!("! {}", t!("Şu anda AUR'dan bir paket kuruluyor; derleme kalıntılarına dokunulmadı."));
        return;
    }
    let mut gone = 0;
    for dir in aur_builds() {
        let before = folder_size(&dir);
        for part in ["pkg", "src"] {
            empty(&dir.join(part), None);
            let _ = std::fs::remove_dir(dir.join(part));
        }
        let _ = Command::new("git").arg("-C").arg(&dir).args(["clean", "-dffxq"]).env("GIT_CONFIG_NOSYSTEM", "1").output();
        gone += before.saturating_sub(folder_size(&dir));
    }
    cleared(t!("AUR derleme kalıntıları"), gone, &[]);
}

fn aur_updates() -> Vec<String> {
    let Some(tool) = ["paru", "yay"].into_iter().find(|t| which(t).is_some()) else { return Vec::new() };
    let out = Command::new("timeout").args(["60", tool, "-Qua"]).stdin(std::process::Stdio::null()).output();
    out.map(|o| aur_names(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

pub fn aur_names(text: &str) -> Vec<String> {
    text.lines().filter(|l| l.contains(" -> ") && !l.contains("[ignored]")).filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect()
}

fn flatpak() {
    let out = Command::new("flatpak").args(["update", "--user", "-y", "--noninteractive"]).output();
    let text = out.as_ref().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let n = text.lines().filter(|l| l.starts_with("Updating ")).count();
    if n > 0 {
        println!("+ {}", t!("Yalnız sana kurulu {} Flatpak parçası güncellendi.", n));
    }
}

fn flatpak_unused() {
    let out = Command::new("flatpak").args(["uninstall", "--user", "--unused", "-y", "--noninteractive"]).output();
    let text = out.as_ref().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let n = text.lines().filter(|l| l.starts_with("Uninstalling ")).count();
    if n > 0 {
        println!("+ {}", t!("Yalnız sana kurulu, kullanılmayan {} Flatpak parçası kaldırıldı.", n));
    }
}

pub fn trash_now() -> (usize, u64) {
    crate::trash::all().iter().map(|t| t.join("files")).fold((0, 0), |(n, bytes), files| (n + std::fs::read_dir(&files).map_or(0, |d| d.flatten().count()), bytes + folder_size(&files)))
}

fn trash() {
    let (n, bytes) = trash_now();
    if which("ktrash6").is_some() {
        let _ = Command::new("timeout").args(["120", "ktrash6", "--empty"]).output();
    }
    for dir in crate::trash::all() {
        for part in ["files", "info", "expunged"] {
            empty(&dir.join(part), None);
        }
    }
    println!("+ {}", if n == 0 { t!("Çöp kutusu boşaltıldı (zaten boştu).").to_string() } else { t!("Çöp kutusu boşaltıldı: {} öğe, {}.", n, size(bytes)) });
}

fn shaders() {
    let steam = running().iter().any(|r| r == "steam");
    let gone = SHADERS.iter().filter(|d| !(steam && d.contains("Steam"))).map(|d| empty(&home().join(d), None)).sum();
    cleared(t!("Gölgelendirici önbelleği"), gone, if steam { &["Steam"] } else { &[] });
}

pub fn kde_cache(name: &str) -> bool {
    name == "icon-cache.kcache" || name.starts_with("ksycoca6") || name.starts_with("plasma_theme_") || name.starts_with("plasma-svgelements") || name == "plasma-svgelements"
}

fn kde() {
    let mut n = 0;
    for e in std::fs::read_dir(home().join(".cache")).into_iter().flatten().flatten().filter(|e| kde_cache(&e.file_name().to_string_lossy())) {
        n += usize::from(if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) }.is_ok());
    }
    let _ = Command::new("timeout").args(["60", "kbuildsycoca6", "--noincremental"]).output();
    println!("+ {}", t!("KDE'nin simge, menü ve tema önbellekleri sıfırlandı ({} dosya).", n));
    println!("> {}", t!("Bozuk görünen simgeler oturumu kapatıp açınca düzelir."));
}

fn kwin(args: &[&str]) -> Option<Value> {
    let out = Command::new("busctl").args(["--user", "--json=short"]).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout).ok().map(|v| v["data"].clone())
}

const DEVICE: &str = "org.kde.KWin.InputDevice";

pub fn mice() -> Vec<(String, String, bool)> {
    let Some(names) = kwin(&["get-property", "org.kde.KWin", "/org/kde/KWin/InputDevice", "org.kde.KWin.InputDeviceManager", "devicesSysNames"]) else { return Vec::new() };
    names
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|n| {
            let path = format!("/org/kde/KWin/InputDevice/{n}");
            let get = |p: &str| kwin(&["get-property", "org.kde.KWin", &path, DEVICE, p]);
            let yes = |p: &str| get(p).and_then(|v| v.as_bool()).unwrap_or(false);
            (yes("pointer") && !yes("touchpad") && yes("supportsPointerAccelerationProfileFlat")).then(|| (path.clone(), get("name").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(), yes("pointerAccelerationProfileFlat")))
        })
        .collect()
}

fn set_flat(path: &str, flat: bool) -> bool {
    let p = if flat { "pointerAccelerationProfileFlat" } else { "pointerAccelerationProfileAdaptive" };
    Command::new("busctl").args(["--user", "set-property", "org.kde.KWin", path, DEVICE, p, "b", "true"]).output().is_ok_and(|o| o.status.success())
}

fn mouse() {
    let mice = mice();
    if mice.is_empty() {
        println!("! {}", t!("Fare ayarı yapılamadı: KDE bu oturumda bir fare bildirmiyor."));
        return;
    }
    let mut was = Map::new();
    let mut failed = false;
    for (path, name, flat) in &mice {
        if !flat {
            if set_flat(path, true) {
                was.insert(name.clone(), false.into());
            } else {
                failed = true;
            }
        }
    }
    println!("= {}", Value::Object(was));
    if failed {
        println!("! {}", t!("Fare ivmesi kapatılamadı."));
    } else {
        println!("+ {}", t!("Fare ivmesi kapalı."));
    }
}

fn mouse_back(was: &str) {
    let was: Value = serde_json::from_str(was).unwrap_or(Value::Null);
    let all = mice();
    if all.is_empty() {
        println!("! {}", t!("Fare ayarı geri alınamadı: KDE bu oturumda bir fare bildirmiyor."));
        return;
    }
    for (path, name, _) in all {
        if was[&name].as_bool() == Some(false) && !set_flat(&path, false) {
            println!("! {}", t!("Fare ayarı geri alınamadı: {}", name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_emptied_and_links_arent_followed() {
        let dir = std::env::temp_dir().join(format!("adareva-bosalt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/pkg/b")).unwrap();
        std::fs::create_dir_all(dir.join("disari")).unwrap();
        std::fs::write(dir.join("disari/onemli"), "x").unwrap();
        std::fs::write(dir.join("a/eski"), [0u8; 1000]).unwrap();
        std::fs::write(dir.join("a/pkg/b/yeni"), [0u8; 24]).unwrap();
        std::os::unix::fs::symlink(dir.join("disari"), dir.join("a/bag")).unwrap();
        let old = SystemTime::now() - Duration::from_secs(40 * DAY as u64);
        let f = std::fs::File::options().write(true).open(dir.join("a/eski")).unwrap();
        f.set_times(std::fs::FileTimes::new().set_accessed(old).set_modified(old)).unwrap();
        assert_eq!(empty(&dir.join("a"), Some(SystemTime::now() - Duration::from_secs(30 * DAY as u64))), 1000);
        assert!(dir.join("a/pkg/b/yeni").exists() && !dir.join("a/eski").exists());
        std::fs::set_permissions(dir.join("a/pkg"), std::fs::Permissions::from_mode(0o111)).unwrap();
        empty(&dir.join("a"), None);
        assert!(!dir.join("a/pkg").exists() && !dir.join("a/bag").exists());
        assert!(dir.join("disari/onemli").exists(), "a link is removed, not what it leads to");
        assert_eq!(empty(&dir.join("yok"), None), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn programs_that_run_are_left_alone() {
        let ran = ["zen-bin", "vesktop.bin", "plasmashell"].map(String::from);
        assert_eq!(open_ones(&BROWSERS, &ran), ["Zen"]);
        assert_eq!(open_ones(&APPS, &ran), ["Vesktop"]);
        assert!(!running().is_empty());
        assert_eq!(aur_names("paru 1.0-1 -> 2.0-1\nx 1 -> 2 [ignored]\n:: bir sey\n"), ["paru"]);
        assert!(kde_cache("ksycoca6_tr_x") && kde_cache("icon-cache.kcache") && !kde_cache("adareva") && !kde_cache("zen"));
    }
}
