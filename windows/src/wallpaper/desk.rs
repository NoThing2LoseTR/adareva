use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyW, RegGetValueW, RegOpenKeyExW};
use serde::{Deserialize, Serialize};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DESKTOP_SLIDESHOW_OPTIONS, DSO_SHUFFLEIMAGES, DSS_SLIDESHOW, DWPOS_FILL, DWPOS_SPAN, DesktopWallpaper, IDesktopWallpaper, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHParseDisplayName, SIGDN_DESKTOPABSOLUTEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::controls::registry::{read_number, write_number};
use crate::log;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub screen: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Way {
    pub spotlight: bool,
    pub span: bool,
}

const KIND: (PCWSTR, PCWSTR) = (w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers"), w!("BackgroundType"));
const SPOTLIGHT: (PCWSTR, PCWSTR) = (w!(r"Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings"), w!("EnabledState"));

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    pub from: Vec<String>,
    pub every: u32,
    pub shuffle: bool,
}

pub fn slide_show() -> Option<Show> {
    let d = desktop().ok()?;
    unsafe {
        if d.GetStatus().ok()?.0 & DSS_SLIDESHOW.0 == 0 {
            return None;
        }
        let from = d.GetSlideshow().and_then(|items| paths(&items)).unwrap_or_default();
        let (mut options, mut every) = (DESKTOP_SLIDESHOW_OPTIONS::default(), 0);
        let _ = d.GetSlideshowOptions(&mut options, &mut every);
        Some(Show { from, every, shuffle: options.0 & DSO_SHUFFLEIMAGES.0 != 0 })
    }
}

unsafe fn paths(items: &IShellItemArray) -> Result<Vec<String>> {
    unsafe { (0..items.GetCount()?).map(|i| Ok(taken(items.GetItemAt(i)?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?))).collect() }
}

pub fn start_show(show: &Show) -> Result<()> {
    unsafe {
        let mut lists: Vec<*const ITEMIDLIST> = Vec::new();
        for path in &show.from {
            let mut list = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(path), None, &mut list, 0, None).is_ok() {
                lists.push(list);
            }
        }
        let started = SHCreateShellItemArrayFromIDLists(&lists).and_then(|items| {
            let d = desktop()?;
            d.SetSlideshow(&items)?;
            d.SetSlideshowOptions(if show.shuffle { DSO_SHUFFLEIMAGES } else { DESKTOP_SLIDESHOW_OPTIONS::default() }, show.every)
        });
        lists.into_iter().for_each(|l| CoTaskMemFree(Some(l.cast())));
        started
    }
}

pub fn way() -> Way {
    let spotlight = read_number(SPOTLIGHT.0, SPOTLIGHT.1) == Some(1) || read_number(KIND.0, KIND.1) == Some(3);
    let span = desktop().and_then(|d| unsafe { d.GetPosition() }).is_ok_and(|p| p == DWPOS_SPAN);
    Way { spotlight, span }
}

pub fn set_way(to: Way) {
    let now = way();
    if now.spotlight != to.spotlight {
        let write = |(key, name): (PCWSTR, PCWSTR), v| {
            if let Err(e) = write_number(key, name, v) {
                log::debug(&format!("Spotlight: {e}"));
            }
        };
        write(SPOTLIGHT, u32::from(to.spotlight));
        write(KIND, if to.spotlight { 3 } else { 0 });
    }
    if now.span != to.span
        && let Err(e) = desktop().and_then(|d| unsafe { d.SetPosition(if to.span { DWPOS_SPAN } else { DWPOS_FILL }) })
    {
        log::debug(&format!("the wallpaper's fit: {:#010x}", e.code().0));
    }
}

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

fn taken(s: PWSTR) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let out = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

pub fn now() -> Result<Vec<Slot>> {
    match now_desktop() {
        Ok(slots) if !slots.is_empty() => Ok(slots),
        _ => now_spi(),
    }
}

fn now_desktop() -> Result<Vec<Slot>> {
    let d = desktop()?;
    unsafe {
        let mut out = Vec::new();
        for i in 0..d.GetMonitorDevicePathCount()? {
            let screen = taken(d.GetMonitorDevicePathAt(i)?);
            let there = d.GetMonitorRECT(&HSTRING::from(&screen)).is_ok_and(|r| r.right > r.left);
            if there {
                let path = taken(d.GetWallpaper(&HSTRING::from(&screen))?);
                out.push(Slot { screen, path });
            }
        }
        Ok(out)
    }
}

fn now_spi() -> Result<Vec<Slot>> {
    let mut buf = [0u16; 1024];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path = String::from_utf16_lossy(&buf[..len]);
    Ok(vec![Slot { screen: String::new(), path }])
}

pub fn on_virtual_desktops() -> Vec<String> {
    const DESKTOPS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops\\Desktops");
    let mut out = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, DESKTOPS, None, KEY_READ, &mut key).is_err() {
            return out;
        }
        let mut name = [0u16; 256];
        for i in 0.. {
            if RegEnumKeyW(key, i, Some(&mut name)).is_err() {
                break;
            }
            let mut path = [0u16; 1024];
            let mut len = size_of_val(&path) as u32;
            let read = RegGetValueW(key, PCWSTR(name.as_ptr()), w!("Wallpaper"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr().cast()), Some(&mut len));
            if read.is_ok() {
                out.push(String::from_utf16_lossy(&path[..(len as usize / 2).saturating_sub(1)]));
            }
        }
        let _ = RegCloseKey(key);
    }
    out.retain(|p| !p.is_empty());
    out
}

pub fn common() -> String {
    let mut path = [0u16; 1024];
    let read = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    read.map(|_| String::from_utf16_lossy(&path[..end])).unwrap_or_default()
}

pub fn main_screen() -> Option<String> {
    let d = desktop().ok()?;
    unsafe {
        (0..d.GetMonitorDevicePathCount().ok()?).find_map(|i| {
            let screen = taken(d.GetMonitorDevicePathAt(i).ok()?);
            let r = d.GetMonitorRECT(&HSTRING::from(&screen)).ok()?;
            (r.right > r.left && r.left == 0 && r.top == 0).then_some(screen)
        })
    }
}

pub fn for_all<'a>(slots: &'a [Slot], main: Option<&str>) -> Option<&'a Slot> {
    let with = |s: &&Slot| !s.path.is_empty();
    slots.iter().filter(with).find(|s| main.is_some_and(|m| s.screen.eq_ignore_ascii_case(m))).or_else(|| slots.iter().find(with))
}

fn set_spi(path: &str) -> Result<()> {
    let wide = HSTRING::from(path);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(wide.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }
}

pub fn set_all(path: &str) -> Result<()> {
    let res = desktop().and_then(|d| unsafe { d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)) });
    res.or_else(|_| set_spi(path))
}

pub fn set_each(slots: &[Slot]) -> Result<()> {
    if slots.is_empty() {
        return Ok(());
    }
    let Some(first) = for_all(slots, main_screen().as_deref()) else {
        return set_spi("");
    };
    set_all(&first.path)?;
    let Ok(d) = desktop() else { return Ok(()) };
    let mut done = Ok(());
    for s in slots.iter().filter(|s| !s.path.is_empty() && s.path != first.path) {
        let r = unsafe { d.SetWallpaper(&HSTRING::from(&s.screen), &HSTRING::from(&s.path)) };
        done = done.and(r);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn the_main_screens_picture_is_the_one_for_all() {
        let slot = |screen: &str, path: &str| Slot { screen: screen.into(), path: path.into() };
        let both = [slot("Side", r"C:\side.jpg"), slot("Main", r"C:\main.jpg")];
        assert_eq!(for_all(&both, Some("MAIN")).unwrap().path, r"C:\main.jpg");
        assert_eq!(for_all(&both, None).unwrap().path, r"C:\side.jpg", "Windows doesn't say which is the main one");
        assert_eq!(for_all(&[slot("Main", ""), slot("Side", r"C:\side.jpg")], Some("Main")).unwrap().path, r"C:\side.jpg");
        assert!(for_all(&[slot("Main", "")], Some("Main")).is_none(), "only a colour");
    }

    #[test]
    fn now_returns_at_least_one_slot() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let slots = now().expect("now() should fall back to SystemParametersInfoW if IDesktopWallpaper is unavailable");
        assert!(!slots.is_empty());
    }

    #[test]
    #[ignore]
    fn what_windows_says_after_a_change() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let before = now().unwrap();
        assert!(before.iter().all(|s| std::path::Path::new(&s.path).exists()), "nothing to go back to");
        let file = std::env::var("NP_WALL").expect("NP_WALL names a picture");
        for round in 0..3 {
            let t = Instant::now();
            set_all(&file).unwrap();
            println!("round {round}: set took {:?}", t.elapsed());
            let mut last = String::from("-");
            while t.elapsed() < Duration::from_secs(4) {
                let s = match now() {
                    Ok(v) => format!("{:?}", v.iter().map(|s| if s.path.is_empty() { "empty" } else if s.path.eq_ignore_ascii_case(&file) { "new" } else { "old" }).collect::<Vec<_>>()),
                    Err(e) => format!("{:#010x}", e.code().0),
                };
                if s != last {
                    println!("  {:?} {s}", t.elapsed());
                    last = s;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            set_each(&before).unwrap();
            std::thread::sleep(Duration::from_secs(2));
        }
        println!("restored: {}", now().unwrap() == before);
    }
}
