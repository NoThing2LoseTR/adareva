use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE};
use windows::Win32::System::Power::{GetSystemPowerStatus, PowerGetActiveScheme, PowerReadFriendlyName, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::System::Variant::{VARIANT, VariantClear};
use windows::Win32::System::Wmi::{IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator};
use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
use windows::core::{BSTR, GUID, HSTRING, PCWSTR, w};

use super::{Job, News, Preset, history, size};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};

const OUR_PLAN: GUID = GUID::from_u128(0xa1d0c6e4_5b7f_4c2e_9f3a_6e8b2d4f7c10);

const ADS: [&str; 14] = [
    "SilentInstalledAppsEnabled",
    "SystemPaneSuggestionsEnabled",
    "SoftLandingEnabled",
    "PreInstalledAppsEnabled",
    "PreInstalledAppsEverEnabled",
    "OemPreInstalledAppsEnabled",
    "RotatingLockScreenOverlayEnabled",
    "SubscribedContent-310093Enabled",
    "SubscribedContent-338387Enabled",
    "SubscribedContent-338388Enabled",
    "SubscribedContent-338389Enabled",
    "SubscribedContent-338393Enabled",
    "SubscribedContent-353694Enabled",
    "SubscribedContent-353696Enabled",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Programs {
    Missing,
    Unknown,
    Some(Vec<String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scan {
    pub ended: Option<i64>,
    pub broken: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub known: bool,
    pub laptop: bool,
    pub plan: (String, bool),
    pub game_mode: bool,
    pub background_capture: bool,
    pub hags: Option<u32>,
    pub windowed: Option<bool>,
    pub mouse_accel: bool,
    pub hvci: Option<bool>,
    pub menu_ms: u32,
    pub fast_start: bool,
    pub ads: usize,
    pub ad_id: bool,
    pub web_results: bool,
    pub telemetry: bool,
    pub storage_sense: bool,
    pub dumps: bool,
    pub undo: usize,
    pub undone: Vec<&'static str>,
    pub visuals: bool,
    pub windows_old: bool,
    pub reboot_pending: bool,
    pub drive: Option<(u64, u64)>,
    pub bin: Option<(u64, u64)>,
    pub cookies: Vec<&'static str>,
    pub browsers: Vec<&'static str>,
    pub launchers: Vec<&'static str>,
    pub temp: Option<u64>,
    pub programs: Option<Programs>,
    pub scan: Option<Option<Scan>>,
}

#[derive(Default)]
struct Store {
    facts: Facts,
    busy: [bool; 3],
    at: [Option<Instant>; 3],
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);

fn store() -> std::sync::MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now() -> Facts {
    store().facts.clone()
}

const TEMP: usize = 0;
const SCAN: usize = 1;
const PROGRAMS: usize = 2;
const STALE: [Duration; 3] = [Duration::from_secs(60), Duration::from_secs(60), Duration::from_secs(600)];

pub fn look(all: bool, tx: &EventSender) {
    let tell = tx.clone();
    crate::net::spawn("upkeep-facts", move || {
        history::track();
        let quick = quick();
        {
            let mut s = store();
            let (temp, programs, scan) = (s.facts.temp, s.facts.programs.take(), s.facts.scan);
            s.facts = Facts { temp, programs, scan, ..quick };
        }
        tell.send(AppEvent::Upkeep(News::Facts));
    });
    slow(TEMP, tx, || {
        let bytes = old_files(&temp_dirs(), SystemTime::now() - Duration::from_secs(86_400));
        store().facts.temp = Some(bytes);
    });
    slow(SCAN, tx, || {
        let scan = last_scan();
        store().facts.scan = Some(scan);
    });
    if all {
        slow(PROGRAMS, tx, || {
            let programs = updates();
            store().facts.programs = Some(programs);
        });
    }
}

pub fn forget() {
    let mut s = store();
    s.at = [None; 3];
    (s.facts.temp, s.facts.programs, s.facts.scan) = (None, None, None);
}

fn slow(which: usize, tx: &EventSender, job: impl FnOnce() + Send + 'static) {
    {
        let mut s = store();
        if s.busy[which] || s.at[which].is_some_and(|t| t.elapsed() < STALE[which]) {
            return;
        }
        s.busy[which] = true;
    }
    let tx = tx.clone();
    crate::net::spawn("upkeep-facts", move || {
        job();
        let mut s = store();
        s.busy[which] = false;
        s.at[which] = Some(Instant::now());
        drop(s);
        tx.send(AppEvent::Upkeep(News::Facts));
    });
}

#[derive(Clone, Debug, PartialEq)]
pub enum Now {
    Plain,
    Looking,
    Says(String),
    Already(String),
    Absent,
}

impl Facts {
    pub fn of(&self, job: &Job) -> Now {
        use Now::{Absent, Already, Looking, Plain, Says};
        if !self.known {
            return if matches!(job.id, "windows-old" | "gorsel") { Absent } else { Plain };
        }
        let setting = |fine: bool, words: String| if fine { Already(trf("Already set: {}", &[&words])) } else { Says(words) };
        match job.id {
            "gecici" => self.temp.map_or(Looking, |b| Says(size(b))),
            "tarayici" => running(&self.browsers),
            "baslatici" => running(&self.launchers),
            "cerez" if self.cookies.is_empty() => Already(tr("No cookies to delete").into()),
            "cerez" => Says(self.cookies.join(", ")),
            "windows-old" => if self.windows_old { Says(tr("A few GB").into()) } else { Absent },
            "cop" => match self.bin {
                Some((0, _)) => Already(tr("Empty").into()),
                Some((1, b)) => Says(trf("1 item, {}", &[&size(b)])),
                Some((n, b)) => Says(trf("{} items, {}", &[&n, &size(b)])),
                None => Plain,
            },
            "dism" | "sfc" | "winsxs" if self.reboot_pending => Says(tr("Better restart first").into()),
            "guc" if self.laptop => Says(tr("Best performance when plugged in").into()),
            "guc" => setting(self.plan.1, self.plan.0.clone()),
            "oyun-modu" => setting(
                self.game_mode && !self.background_capture,
                match (self.game_mode, self.background_capture) {
                    (true, false) => tr("On").into(),
                    (true, true) => tr("On, with background recording").into(),
                    (false, false) => tr("Off").into(),
                    (false, true) => tr("Off, with background recording").into(),
                },
            ),
            "hags" => setting(self.hags == Some(2), if self.hags == Some(2) { tr("On") } else if self.hags == Some(1) { tr("Off") } else { tr("Not set") }.into()),
            "pencereli" => setting(self.windowed == Some(true), match self.windowed { Some(true) => tr("On"), Some(false) => tr("Off"), None => tr("Not set") }.into()),
            "fare" => setting(!self.mouse_accel, if self.mouse_accel { tr("On") } else { tr("Off") }.into()),
            "menu" => setting(self.menu_ms <= 100, format!("{} ms", self.menu_ms)),
            "hizli-baslangic" => setting(!self.fast_start, if self.fast_start { tr("On") } else { tr("Off") }.into()),
            "oneriler" => {
                let on: Vec<&str> = [(self.ad_id || self.ads > 0, tr("suggestions")), (self.web_results, tr("web results")), (self.telemetry, tr("telemetry"))].iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect();
                if on.is_empty() { setting(true, tr("All off").into()) } else { Says(trf("On: {}", &[&on.join(", ")])) }
            }
            "depolama" => setting(self.storage_sense, if self.storage_sense { tr("On") } else { tr("Off") }.into()),
            "dokum" => setting(self.dumps, if self.dumps { tr("On") } else { tr("Off") }.into()),
            "gorsel" => if self.visuals { Says(tr("Had been turned off").into()) } else { Absent },
            "programlar" => match &self.programs {
                None => Looking,
                Some(Programs::Missing) => Already(tr("This PC has no winget").into()),
                Some(Programs::Unknown) => Says(tr("Couldn't find out how many").into()),
                Some(Programs::Some(names)) if names.is_empty() => Already(tr("All up to date").into()),
                Some(Programs::Some(names)) => Says(trf("Updates: {}", &[&names.len()])),
            },
            "virus" => match self.scan {
                None => Looking,
                Some(None) => Plain,
                Some(Some(s)) => Says(scan_words(&s, chrono::Local::now().timestamp())),
            },
            _ => Plain,
        }
    }

    pub fn last_done(&self, last: &history::Last, p: Preset) -> Option<i64> {
        let scan = self.scan.flatten().and_then(|s| s.ended).filter(|_| p == Preset::Virus);
        last.of(p).max(scan)
    }

    pub fn offers(&self, job: &Job) -> bool {
        !matches!(self.of(job), Now::Already(_) | Now::Absent)
    }

    pub fn more(&self, job: &Job) -> Option<String> {
        match (job.id, &self.programs) {
            ("programlar", Some(Programs::Some(names))) if !names.is_empty() => Some(names.join(", ")),
            _ => None,
        }
    }
}

fn running(names: &[&str]) -> Now {
    if names.is_empty() { Now::Plain } else { Now::Says(trf("Open, so skipped: {}", &[&names.join(", ")])) }
}

pub fn scan_words(s: &Scan, now: i64) -> String {
    let Some(ended) = s.ended else { return if s.broken { tr("The last full scan was broken off") } else { tr("Never scanned in full") }.into() };
    let ago = match (now - ended).max(0) / 86_400 {
        0 => tr("Scanned today").to_string(),
        1 => tr("Scanned yesterday").to_string(),
        d => trf("Scanned {} days ago", &[&d]),
    };
    if s.broken { trf("{}; the last one was broken off", &[&ago]) } else { ago }
}

fn number(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let (mut v, mut len) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut len)) };
    (r == ERROR_SUCCESS).then_some(v)
}

fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1).min(buf.len())]))
}

fn key_is_there(key: &str) -> bool {
    let mut h = HKEY::default();
    let there = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), None, KEY_READ, &mut h) } == ERROR_SUCCESS;
    if there {
        let _ = unsafe { RegCloseKey(h) };
    }
    there
}

fn graphics_value(all: &str, name: &str) -> Option<String> {
    all.split(';').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        (k.trim() == name).then(|| v.trim().to_string())
    })
}

fn power_plan() -> (String, bool) {
    unsafe {
        let mut active: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut active) != ERROR_SUCCESS || active.is_null() {
            return (String::new(), false);
        }
        let id = *active;
        let mut buf = [0u8; 512];
        let mut len = buf.len() as u32;
        let named = PowerReadFriendlyName(None, Some(active), None, None, Some(buf.as_mut_ptr()), &mut len) == ERROR_SUCCESS;
        let _ = LocalFree(Some(HLOCAL(active.cast())));
        let wide: Vec<u16> = buf[..(len as usize).min(buf.len())].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
        (if named { String::from_utf16_lossy(&wide) } else { String::new() }, id == OUR_PLAN)
    }
}

fn quick() -> Facts {
    const CV: &str = r"Software\Microsoft\Windows\CurrentVersion";
    const LM: HKEY = HKEY_LOCAL_MACHINE;
    const CU: HKEY = HKEY_CURRENT_USER;
    const BAR: &str = r"Software\Microsoft\GameBar";
    const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    let content = format!(r"{CV}\ContentDeliveryManager");
    let more = [
        (ADVANCED.to_string(), "Start_IrisRecommendations"),
        (ADVANCED.to_string(), "Start_AccountNotifications"),
        (format!(r"{CV}\Privacy"), "TailoredExperiencesWithDiagnosticDataEnabled"),
        (format!(r"{CV}\UserProfileEngagement"), "ScoobeSystemSettingEnabled"),
    ];
    let kept = history::kept_values();
    let drive = system_drive();
    let ran = processes();
    let runs = |names: &[(&'static str, &[&str])]| names.iter().filter(|(_, exes)| exes.iter().any(|e| ran.iter().any(|r| r == e))).map(|(n, _)| *n).collect();
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    Facts {
        known: true,
        laptop: laptop(),
        plan: power_plan(),
        game_mode: number(CU, BAR, "AutoGameModeEnabled") != Some(0) && number(CU, BAR, "AllowAutoGameMode") != Some(0),
        background_capture: number(CU, &format!(r"{CV}\GameDVR"), "HistoricalCaptureEnabled") == Some(1),
        hags: number(LM, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode"),
        windowed: text(CU, r"Software\Microsoft\DirectX\UserGpuPreferences", "DirectXUserGlobalSettings").and_then(|t| graphics_value(&t, "SwapEffectUpgradeEnable")).map(|v| v == "1"),
        mouse_accel: text(CU, r"Control Panel\Mouse", "MouseSpeed").as_deref() != Some("0"),
        hvci: number(LM, r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity", "Enabled").map(|v| v != 0),
        menu_ms: text(CU, r"Control Panel\Desktop", "MenuShowDelay").and_then(|t| t.trim().parse().ok()).unwrap_or(400),
        fast_start: number(LM, r"SYSTEM\CurrentControlSet\Control\Session Manager\Power", "HiberbootEnabled") != Some(0),
        ads: ADS.iter().filter(|a| number(CU, &content, a) != Some(0)).count() + more.iter().filter(|(k, n)| number(CU, k, n) != Some(0)).count(),
        ad_id: number(CU, &format!(r"{CV}\AdvertisingInfo"), "Enabled") != Some(0),
        web_results: number(CU, r"Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions") != Some(1),
        telemetry: number(LM, r"SYSTEM\CurrentControlSet\Services\DiagTrack", "Start").is_some_and(|s| s != 4),
        storage_sense: number(CU, &format!(r"{CV}\StorageSense\Parameters\StoragePolicy"), "01") == Some(1),
        dumps: number(LM, r"SYSTEM\CurrentControlSet\Control\CrashControl", "CrashDumpEnabled") != Some(0),
        undo: kept.len(),
        undone: history::kept_words(&kept),
        visuals: kept.iter().any(|k| ["|EnableTransparency", "|MinAnimate", "|TaskbarAnimations", "|EnableAeroPeek"].iter().any(|e| k.ends_with(e))),
        windows_old: drive.join("Windows.old").is_dir(),
        reboot_pending: key_is_there(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending")
            || key_is_there(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired"),
        drive: space(&drive),
        bin: recycle_bin(),
        cookies: COOKIES.iter().filter(|(_, dirs)| dirs.iter().any(|d| has_cookies(&home.join(d)))).map(|(n, _)| *n).collect(),
        browsers: runs(&BROWSERS),
        launchers: runs(&LAUNCHERS),
        temp: None,
        programs: None,
        scan: None,
    }
}

pub fn system_drive() -> PathBuf {
    let windows = crate::controls::system::windows_folder();
    windows.and_then(|w| w.ancestors().last().map(PathBuf::from)).unwrap_or_else(|| r"C:\".into())
}

fn laptop() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255
}

pub fn space(dir: &Path) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some((free, all))
}

fn recycle_bin() -> Option<(u64, u64)> {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.ok()?;
    Some((info.i64NumItems.max(0) as u64, info.i64Size.max(0) as u64))
}

const BROWSERS: [(&str, &[&str]); 11] = [
    ("Chrome", &["chrome.exe"]),
    ("Edge", &["msedge.exe"]),
    ("Brave", &["brave.exe"]),
    ("Vivaldi", &["vivaldi.exe"]),
    ("Opera", &["opera.exe"]),
    ("Thorium", &["thorium.exe"]),
    ("Firefox", &["firefox.exe"]),
    ("LibreWolf", &["librewolf.exe"]),
    ("Zen", &["zen.exe"]),
    ("Waterfox", &["waterfox.exe"]),
    ("Floorp", &["floorp.exe"]),
];
const LAUNCHERS: [(&str, &[&str]); 3] = [("Steam", &["steam.exe", "steamwebhelper.exe"]), ("Epic Games", &["epicgameslauncher.exe", "epicwebhelper.exe"]), ("Discord", &["discord.exe"])];

const COOKIES: [(&str, &[&str]); 11] = [
    ("Chrome", &[r"AppData\Local\Google\Chrome\User Data"]),
    ("Edge", &[r"AppData\Local\Microsoft\Edge\User Data"]),
    ("Brave", &[r"AppData\Local\BraveSoftware\Brave-Browser\User Data"]),
    ("Vivaldi", &[r"AppData\Local\Vivaldi\User Data"]),
    ("Opera", &[r"AppData\Roaming\Opera Software\Opera Stable", r"AppData\Roaming\Opera Software\Opera GX Stable"]),
    ("Thorium", &[r"AppData\Local\Thorium\User Data"]),
    ("Firefox", &[r"AppData\Roaming\Mozilla\Firefox\Profiles"]),
    ("LibreWolf", &[r"AppData\Roaming\LibreWolf\Profiles"]),
    ("Zen", &[r"AppData\Roaming\zen\Profiles"]),
    ("Waterfox", &[r"AppData\Roaming\Waterfox\Profiles"]),
    ("Floorp", &[r"AppData\Roaming\Floorp\Profiles"]),
];

fn has_cookies(dir: &Path) -> bool {
    let one = |d: &Path| ["Network\\Cookies", "Cookies", "cookies.sqlite"].iter().any(|f| d.join(f).is_file());
    one(dir) || std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| one(&e.path()))
}

fn processes() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push(String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase());
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn temp_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![std::env::temp_dir()];
    if let Some(w) = std::env::var_os("SystemRoot") {
        dirs.push(PathBuf::from(w).join("Temp"));
    }
    dirs
}

fn old_files(dirs: &[PathBuf], then: SystemTime) -> u64 {
    let mut sum = 0;
    let mut open = dirs.to_vec();
    let mut left = 400_000u32;
    while let Some(dir) = open.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            left = left.saturating_sub(1);
            if left == 0 {
                return sum;
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                open.push(e.path());
            } else if meta.modified().is_ok_and(|t| t <= then) {
                sum += meta.len();
            }
        }
    }
    sum
}

fn last_scan() -> Option<Scan> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc.ConnectServer(&BSTR::from(r"root\Microsoft\Windows\Defender"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?;
        let query = BSTR::from("SELECT FullScanStartTime, FullScanEndTime FROM MSFT_MpComputerStatus");
        let rows = svc.ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let (mut row, mut got) = ([None], 0u32);
        rows.Next(20_000, &mut row, &mut got).ok().ok()?;
        let row = row[0].take()?;
        let time = |name: PCWSTR| {
            let mut v = VARIANT::default();
            row.Get(name, 0, &mut v, None, None).ok()?;
            let t = BSTR::try_from(&v).ok().and_then(|s| wmi_time(&String::from_utf16_lossy(&s)));
            let _ = VariantClear(&mut v);
            t
        };
        let (started, ended) = (time(w!("FullScanStartTime")), time(w!("FullScanEndTime")));
        Some(Scan { ended, broken: started.is_some_and(|s| ended.is_none_or(|e| s > e)) })
    }
}

fn wmi_time(s: &str) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(s.get(..14)?, "%Y%m%d%H%M%S").ok()?;
    let minutes: i64 = s.get(21..).and_then(|m| m.trim_start_matches('+').parse().ok()).unwrap_or(0);
    (chrono::Datelike::year(&t.date()) > 2000).then(|| t.and_utc().timestamp() - minutes * 60)
}

fn updates() -> Programs {
    let child = Command::new("winget.exe")
        .args(["upgrade", "--disable-interactivity"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn();
    let Ok(mut child) = child else { return Programs::Missing };
    let Some(mut out) = child.stdout.take() else { return Programs::Unknown };
    let reader = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = std::io::Read::read_to_end(&mut out, &mut all);
        all
    });
    let until = Instant::now() + Duration::from_secs(120);
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let all = reader.join().unwrap_or_default();
    match (updates_in(&String::from_utf8_lossy(&all)), code) {
        (Some(names), Some(_)) => Programs::Some(names),
        (None, Some(0 | -1978335189)) => Programs::Some(Vec::new()),
        _ => Programs::Unknown,
    }
}

fn updates_in(all: &str) -> Option<Vec<String>> {
    let mut head = "";
    let mut lines = all.lines().map(|l| l.rsplit('\r').next().unwrap_or(l));
    loop {
        let line = lines.next()?;
        let rule: String = line.split_whitespace().collect();
        if rule.len() >= 10 && rule.chars().all(|c| c == '-') && !head.trim().is_empty() {
            break;
        }
        head = line;
    }
    let mut words = head.char_indices().map(|(_, c)| c).enumerate().scan(true, |gap, (i, c)| {
        let starts = *gap && !c.is_whitespace();
        *gap = c.is_whitespace();
        Some((starts, i))
    });
    let id_at = words.by_ref().filter(|(s, _)| *s).nth(1).map(|(_, i)| i)?;
    Some(
        lines
            .take_while(|l| !l.trim().is_empty() && !l.split_whitespace().next().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit())))
            .filter(|l| l.chars().count() > id_at)
            .map(|l| l.chars().take(id_at).collect::<String>().trim().trim_end_matches('…').to_string())
            .filter(|n| !n.is_empty())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::{JOBS, Preset, job_of};
    use super::*;

    fn of(f: &Facts, id: &str) -> Now {
        f.of(job_of(id).unwrap())
    }

    fn tidy() -> Facts {
        Facts {
            known: true,
            plan: ("Oyun - Nihai Performans".into(), true),
            game_mode: true,
            hags: Some(2),
            windowed: Some(true),
            menu_ms: 100,
            storage_sense: true,
            dumps: true,
            bin: Some((0, 0)),
            programs: Some(Programs::Some(Vec::new())),
            ..Facts::default()
        }
    }

    #[test]
    fn a_setting_that_is_as_wanted_isnt_offered() {
        let f = tidy();
        for j in JOBS.iter().filter(|j| j.group == super::super::Group::Settings) {
            assert!(!f.offers(j), "{}: {:?}", j.id, f.of(j));
        }
        assert_eq!(of(&f, "programlar"), Now::Already("All up to date".into()));
        assert_eq!(of(&f, "cop"), Now::Already("Empty".into()));
        let left = JOBS.iter().filter(|j| Preset::Full.has(j) && f.offers(j)).count();
        assert_eq!(left, JOBS.iter().filter(|j| Preset::Full.has(j) && j.id != "programlar").count());
    }

    #[test]
    fn what_isnt_as_wanted_says_how_it_is() {
        let f = Facts { known: true, plan: ("Dengeli".into(), false), mouse_accel: true, menu_ms: 400, fast_start: true, ad_id: true, telemetry: true, browsers: vec!["Chrome", "Zen"], windows_old: true, bin: Some((14, 3 << 30)), ..Facts::default() };
        assert_eq!(of(&f, "guc"), Now::Says("Dengeli".into()));
        assert_eq!(of(&f, "menu"), Now::Says("400 ms".into()));
        assert_eq!(of(&f, "hizli-baslangic"), Now::Says("On".into()));
        assert_eq!(of(&f, "oneriler"), Now::Says("On: suggestions, telemetry".into()));
        assert_eq!(of(&f, "tarayici"), Now::Says("Open, so skipped: Chrome, Zen".into()));
        assert_eq!(of(&f, "cop"), Now::Says("14 items, 3.0 GB".into()));
        assert_eq!(of(&f, "gecici"), Now::Looking);
        assert_eq!(of(&f, "gorsel"), Now::Absent);
        assert!(f.offers(job_of("windows-old").unwrap()));
        assert_eq!(of(&Facts::default(), "windows-old"), Now::Absent, "not known yet: not shown");
    }

    #[test]
    fn the_last_scan_is_told_in_days() {
        let day = 86_400;
        assert_eq!(scan_words(&Scan { ended: Some(10 * day), broken: false }, 21 * day), "Scanned 11 days ago");
        assert_eq!(scan_words(&Scan { ended: Some(20 * day), broken: true }, 21 * day), "Scanned yesterday; the last one was broken off");
        assert_eq!(scan_words(&Scan { ended: None, broken: true }, 0), "The last full scan was broken off");
        assert_eq!(scan_words(&Scan::default(), 0), "Never scanned in full");
        assert_eq!(wmi_time("20261212143000.000000+180"), Some(chrono::DateTime::parse_from_rfc3339("2026-12-12T14:30:00+03:00").unwrap().timestamp()));
        assert_eq!(wmi_time("16010101000000.000000+000"), None);
        assert_eq!(wmi_time(""), None);
    }

    #[test]
    fn wingets_table_is_read_in_any_language() {
        let tr = "   - \r   \\ \rAd                       Kimlik              Sürüm    Kullanılabilir Kaynak\n----------------------------------------------------------------------------\nGit                      Git.Git             2.50.0   2.51.0         winget\nMozilla Firefox (x64 tr) Mozilla.Firefox     143.0    144.0          winget\nÇok uzun bir program ad… Uzun.Program        1.0      2.0            winget\n3 yükseltme mevcut.\n\nx y z\n";
        assert_eq!(updates_in(tr).unwrap(), ["Git", "Mozilla Firefox (x64 tr)", "Çok uzun bir program ad"]);
        assert_eq!(updates_in("Yüklü paket bulunamadı.\n"), None);
        assert_eq!(updates_in("Name  Id  Version\n------------------\n"), Some(Vec::new()));
    }

    #[test]
    fn one_graphics_setting_is_found_among_others() {
        assert_eq!(graphics_value("VRROptimizeEnable=0;SwapEffectUpgradeEnable=1;", "SwapEffectUpgradeEnable").as_deref(), Some("1"));
        assert_eq!(graphics_value("", "SwapEffectUpgradeEnable"), None);
    }

    #[test]
    fn only_old_files_are_counted() {
        let dir = std::env::temp_dir().join(format!("adareva-upkeep-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("alt")).unwrap();
        std::fs::write(dir.join("a"), [0u8; 100]).unwrap();
        std::fs::write(dir.join("alt").join("b"), [0u8; 50]).unwrap();
        let later = SystemTime::now() + Duration::from_secs(60);
        assert_eq!(old_files(std::slice::from_ref(&dir), later), 150);
        assert_eq!(old_files(std::slice::from_ref(&dir), SystemTime::now() - Duration::from_secs(86_400)), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn this_pc_can_be_read() {
        let f = quick();
        assert!(f.known);
        assert!(f.drive.is_some_and(|(free, all)| free <= all));
    }
}
