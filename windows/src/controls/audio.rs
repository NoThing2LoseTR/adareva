use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCapture, eCommunications, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{Interface, PCWSTR, PWSTR, Result};

use crate::i18n::tr;
use crate::support::{Support, guard};

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub default: bool,
}

pub const SYSTEM_SOUNDS: &str = "system sounds";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppVolume {
    pub key: String,
    pub name: String,
    pub level: f32,
    pub muted: bool,
    pub active: bool,
    pub output: Option<String>,
    pub peak: f32,
    pub pids: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Session {
    key: String,
    name: String,
    level: f32,
    muted: bool,
    active: bool,
    peak: f32,
    pid: u32,
    here: bool,
    output: Option<String>,
}

fn app_rows(sessions: Vec<Session>) -> Vec<AppVolume> {
    let mut rows: Vec<AppVolume> = Vec::new();
    for s in sessions.into_iter().filter(|s| s.here || (s.key != SYSTEM_SOUNDS && (s.active || s.output.is_some()))) {
        match rows.iter_mut().find(|r| r.key.eq_ignore_ascii_case(&s.key)) {
            Some(r) => {
                r.active |= s.active;
                r.output = r.output.take().or(s.output);
                r.peak = r.peak.max(s.peak);
                r.pids.push(s.pid);
                if s.level > r.level {
                    (r.level, r.muted) = (s.level, s.muted);
                }
            }
            None => rows.push(AppVolume { key: s.key, name: s.name, level: s.level, muted: s.muted, active: s.active, output: s.output, peak: s.peak, pids: vec![s.pid] }),
        }
    }
    rows.sort_by_key(|r| (r.key != SYSTEM_SOUNDS, r.name.to_lowercase()));
    rows
}

fn program_in(id: &str) -> Option<&str> {
    let path = id.split_once('|')?.1.split("%b").next()?;
    path.starts_with('\\').then_some(path)
}

pub struct Audio {
    enumerator: IMMDeviceEnumerator,
}

impl Audio {
    pub fn new() -> Result<Audio> {
        let enumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Audio { enumerator })
    }

    fn endpoint(&self, flow: EDataFlow) -> Result<IAudioEndpointVolume> {
        unsafe { self.enumerator.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None) }
    }

    pub fn volume(&self) -> Option<(f32, bool)> {
        let e = self.endpoint(eRender).ok()?;
        unsafe { Some((e.GetMasterVolumeLevelScalar().ok()?, e.GetMute().ok()?.as_bool())) }
    }

    pub fn set_volume(&self, v: f32) -> Result<()> {
        let e = self.endpoint(eRender)?;
        unsafe {
            e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null())?;
            if let Some(mute) = mute_for_level(v, e.GetMute()?.as_bool()) {
                e.SetMute(mute, std::ptr::null())?;
            }
        }
        Ok(())
    }

    pub fn set_speaker_mute(&self, on: bool) -> Result<()> {
        unsafe { self.endpoint(eRender)?.SetMute(on, std::ptr::null()) }
    }

    pub fn mic_muted(&self) -> Option<bool> {
        let e = self.endpoint(eCapture).ok()?;
        unsafe { e.GetMute().ok().map(|b| b.as_bool()) }
    }

    pub fn set_mic_mute(&self, on: bool) -> Result<()> {
        let mute = |d: &IMMDevice| unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?.SetMute(on, std::ptr::null()) };
        let main = unsafe { self.enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)? };
        mute(&main)?;
        let calls = unsafe { self.enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }.ok();
        if let Some(calls) = calls.filter(|c| calls_mic_is_other(device_id(&main).as_deref(), device_id(c).as_deref())) {
            if let Err(e) = mute(&calls) {
                crate::log::debug(&format!("mute of the microphone for calls failed: {e}"));
            }
        }
        Ok(())
    }

    pub fn apps(&self) -> Vec<AppVolume> {
        app_rows(self.sessions().into_iter().map(|(s, _)| s).collect())
    }

    pub fn mixer(&self) -> Vec<AppVolume> {
        let mut found: Vec<Session> = self.sessions().into_iter().map(|(s, _)| s).collect();
        let routes = routes::Routes::open();
        for s in found.iter_mut().filter(|s| s.key != SYSTEM_SOUNDS) {
            s.output = routes.as_ref().and_then(|r| r.of(s.pid));
        }
        app_rows(found)
    }

    pub fn set_app_output(&self, key: &str, output: Option<&str>) -> Result<()> {
        let routes = routes::Routes::open().ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_NOTIMPL))?;
        let mut done: Vec<u32> = Vec::new();
        for (s, _) in self.sessions() {
            if s.key.eq_ignore_ascii_case(key) && !done.contains(&s.pid) {
                routes.set(s.pid, output)?;
                done.push(s.pid);
            }
        }
        Ok(())
    }

    pub fn set_app_volume(&self, key: &str, v: f32) -> Result<()> {
        for (s, vol) in self.sessions() {
            if s.key.eq_ignore_ascii_case(key) {
                unsafe {
                    vol.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null())?;
                    if v > 0.0 && s.muted {
                        vol.SetMute(false, std::ptr::null())?;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn set_app_mute(&self, key: &str, on: bool) -> Result<()> {
        for (s, vol) in self.sessions() {
            if s.key.eq_ignore_ascii_case(key) {
                unsafe { vol.SetMute(on, std::ptr::null())? };
            }
        }
        Ok(())
    }

    fn sessions(&self) -> Vec<(Session, ISimpleAudioVolume)> {
        let mut all = self.outputs();
        all.sort_by_key(|(_, _, default)| !default);
        all.iter().flat_map(|(device, _, default)| sessions_of(device, *default).unwrap_or_default()).collect()
    }

    fn outputs(&self) -> Vec<(IMMDevice, String, bool)> {
        let default = unsafe { self.enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok().and_then(|d| device_id(&d));
        let Ok(all) = (unsafe { self.enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }) else { return Vec::new() };
        let n = unsafe { all.GetCount() }.unwrap_or(0);
        (0..n)
            .filter_map(|i| {
                let d = unsafe { all.Item(i) }.ok()?;
                let id = device_id(&d)?;
                let is = default.as_deref() == Some(id.as_str());
                Some((d, id, is))
            })
            .collect()
    }

    pub fn list_outputs(&self) -> Vec<Output> {
        let named = |(d, id, default): (IMMDevice, String, bool)| Output { name: friendly_name(&d).unwrap_or_else(|| tr("Speakers").into()), id, default };
        self.outputs().into_iter().map(named).collect()
    }
}

fn sessions_of(device: &IMMDevice, here: bool) -> Result<Vec<(Session, ISimpleAudioVolume)>> {
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
    let list = unsafe { manager.GetSessionEnumerator()? };
    let n = unsafe { list.GetCount()? };
    Ok((0..n).filter_map(|i| session(unsafe { list.GetSession(i) }.ok()?.cast().ok()?, here)).collect())
}

fn session(c: IAudioSessionControl2, here: bool) -> Option<(Session, ISimpleAudioVolume)> {
    unsafe {
        let state = c.GetState().ok()?;
        if state == AudioSessionStateExpired {
            return None;
        }
        let pid = c.GetProcessId().unwrap_or(0);
        let (key, name) = if c.IsSystemSoundsSession() == S_OK {
            (SYSTEM_SOUNDS.to_string(), tr("System sounds").to_string())
        } else {
            let key = program(&c, pid)?;
            let name = crate::taskmgr::sys::file_description(&key)
                .filter(|d| !d.trim().is_empty())
                .unwrap_or_else(|| std::path::Path::new(&key).file_stem().map_or_else(|| key.clone(), |s| s.to_string_lossy().into_owned()));
            (key, name)
        };
        let vol: ISimpleAudioVolume = c.cast().ok()?;
        let level = vol.GetMasterVolume().ok()?;
        let muted = vol.GetMute().ok()?.as_bool();
        let peak = c.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0);
        Some((Session { key, name, level, muted, active: state == AudioSessionStateActive, peak, pid, here, output: None }, vol))
    }
}

fn program(c: &IAudioSessionControl2, pid: u32) -> Option<String> {
    crate::taskmgr::sys::exe_path(pid).or_else(|| {
        if !crate::taskmgr::sys::is_closed_to_us(pid) {
            return None;
        }
        let id = unsafe { taken(c.GetSessionIdentifier().ok()?) }?;
        crate::taskmgr::sys::drive_path(program_in(&id)?)
    })
}

unsafe fn taken(p: PWSTR) -> Option<String> {
    unsafe {
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

fn calls_mic_is_other(main: Option<&str>, calls: Option<&str>) -> bool {
    calls.is_some_and(|c| main != Some(c))
}

fn device_id(d: &IMMDevice) -> Option<String> {
    unsafe { taken(d.GetId().ok()?) }
}

fn friendly_name(d: &IMMDevice) -> Option<String> {
    unsafe {
        let store = d.OpenPropertyStore(STGM_READ).ok()?;
        let v = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        Some(v.to_string()).filter(|s| !s.is_empty())
    }
}

pub fn set_default_output(id: &str) -> Support<()> {
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    guard(|| policy::set_default(PCWSTR(wide.as_ptr())))
}

#[allow(non_snake_case)]
mod policy {
    use windows::Win32::Media::Audio::{ERole, eCommunications, eConsole, eMultimedia};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::core::{GUID, HRESULT, IUnknown, PCWSTR, Result, interface};

    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    pub fn set_default(id: PCWSTR) -> Result<()> {
        unsafe {
            let pc: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
            for role in [eConsole, eMultimedia, eCommunications] {
                pc.SetDefaultEndpoint(id, role).ok()?;
            }
        }
        Ok(())
    }

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self) -> HRESULT;
        fn GetDeviceFormat(&self) -> HRESULT;
        fn ResetDeviceFormat(&self) -> HRESULT;
        fn SetDeviceFormat(&self) -> HRESULT;
        fn GetProcessingPeriod(&self) -> HRESULT;
        fn SetProcessingPeriod(&self) -> HRESULT;
        fn GetShareMode(&self) -> HRESULT;
        fn SetShareMode(&self) -> HRESULT;
        fn GetPropertyValue(&self) -> HRESULT;
        fn SetPropertyValue(&self) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    }
}

#[allow(non_snake_case)]
mod routes {
    use std::ffi::c_void;

    use windows::Win32::Media::Audio::{EDataFlow, ERole, eConsole, eMultimedia, eRender};
    use windows::Win32::System::WinRT::RoGetActivationFactory;
    use windows::core::{HRESULT, HSTRING, IUnknown, Result, interface};

    const CLASS: &str = "Windows.Media.Internal.AudioPolicyConfig";
    const BEFORE: &str = r"\\?\SWD#MMDEVAPI#";
    const AFTER: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";

    pub(super) fn packed(output: Option<&str>) -> HSTRING {
        output.map_or_else(HSTRING::new, |id| HSTRING::from(format!("{BEFORE}{id}{AFTER}")))
    }

    pub(super) fn unpacked(id: &str) -> Option<String> {
        let id = id.strip_prefix(BEFORE).unwrap_or(id);
        let id = id.strip_suffix(AFTER).unwrap_or(id);
        (!id.is_empty()).then(|| id.to_string())
    }

    pub struct Routes(IAudioPolicyConfigFactory);

    impl Routes {
        pub fn open() -> Option<Routes> {
            unsafe { RoGetActivationFactory(&HSTRING::from(CLASS)) }.ok().map(Routes)
        }

        pub fn of(&self, pid: u32) -> Option<String> {
            let mut id = HSTRING::new();
            unsafe { self.0.GetPersistedDefaultAudioEndpoint(pid, eRender, eMultimedia, &mut id) }.ok().ok()?;
            unpacked(&id.to_string_lossy())
        }

        pub fn set(&self, pid: u32, output: Option<&str>) -> Result<()> {
            let id = packed(output);
            let handle: *mut c_void = unsafe { std::mem::transmute_copy(&id) };
            for role in [eMultimedia, eConsole] {
                unsafe { self.0.SetPersistedDefaultAudioEndpoint(pid, eRender, role, handle) }.ok()?;
            }
            Ok(())
        }
    }

    #[interface("ab3d4648-e242-459f-b02f-541c70306324")]
    pub unsafe trait IAudioPolicyConfigFactory: IUnknown {
        fn GetIids(&self) -> HRESULT;
        fn GetRuntimeClassName(&self) -> HRESULT;
        fn GetTrustLevel(&self) -> HRESULT;
        fn add_CtxVolumeChange(&self) -> HRESULT;
        fn remove_CtxVolumeChanged(&self) -> HRESULT;
        fn add_RingerVibrateStateChanged(&self) -> HRESULT;
        fn remove_RingerVibrateStateChange(&self) -> HRESULT;
        fn SetVolumeGroupGainForId(&self) -> HRESULT;
        fn GetVolumeGroupGainForId(&self) -> HRESULT;
        fn GetActiveVolumeGroupForEndpointId(&self) -> HRESULT;
        fn GetVolumeGroupsForEndpoint(&self) -> HRESULT;
        fn GetCurrentVolumeContext(&self) -> HRESULT;
        fn SetVolumeGroupMuteForId(&self) -> HRESULT;
        fn GetVolumeGroupMuteForId(&self) -> HRESULT;
        fn SetRingerVibrateState(&self) -> HRESULT;
        fn GetRingerVibrateState(&self) -> HRESULT;
        fn SetPreferredChatApplication(&self) -> HRESULT;
        fn ResetPreferredChatApplication(&self) -> HRESULT;
        fn GetPreferredChatApplication(&self) -> HRESULT;
        fn GetCurrentChatApplications(&self) -> HRESULT;
        fn add_ChatContextChanged(&self) -> HRESULT;
        fn remove_ChatContextChanged(&self) -> HRESULT;
        fn SetPersistedDefaultAudioEndpoint(&self, pid: u32, flow: EDataFlow, role: ERole, output: *mut c_void) -> HRESULT;
        fn GetPersistedDefaultAudioEndpoint(&self, pid: u32, flow: EDataFlow, role: ERole, output: *mut HSTRING) -> HRESULT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(key: &str, name: &str, level: f32) -> Session {
        Session { key: key.into(), name: name.into(), level, here: true, ..Session::default() }
    }

    #[test]
    fn windows_own_sounds_come_first_and_leftovers_on_other_outputs_stay_out() {
        let there = |s: Session| Session { here: false, ..s };
        let given = Session { output: Some("tv".into()), ..there(session("c.exe", "Cinema", 0.4)) };
        let playing = Session { active: true, ..there(session("d.exe", "Deck", 0.3)) };
        let rows = app_rows(vec![
            session("a.exe", "Alpha", 0.2),
            session(SYSTEM_SOUNDS, "System sounds", 1.0),
            there(session(SYSTEM_SOUNDS, "System sounds", 0.1)),
            there(session("b.exe", "Beta", 0.5)),
            given,
            playing,
        ]);
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["System sounds", "Alpha", "Cinema", "Deck"]);
        assert_eq!(rows[0].level, 1.0);
        assert_eq!(rows[2].output.as_deref(), Some("tv"));
    }

    #[test]
    fn a_session_names_its_program_even_when_the_process_is_closed_to_us() {
        let id = r"{0.0.0.00000000}.{1d8ad8a8}|\Device\HarddiskVolume3\Apps\Player\player.exe%b{00000000-0000-0000-0000-000000000000}";
        assert_eq!(program_in(id), Some(r"\Device\HarddiskVolume3\Apps\Player\player.exe"));
        assert_eq!(program_in("{0.0.0.00000000}.{1d8ad8a8}|#%b{A9EF3FD9}"), None);
        assert_eq!(program_in("odd"), None);
    }

    #[test]
    fn an_outputs_id_goes_to_windows_and_back() {
        let id = "{0.0.0.00000000}.{1d8ad8a8-4a4c-4d3c-9c0e-000000000000}";
        let there = routes::packed(Some(id)).to_string_lossy();
        assert_eq!(there, r"\\?\SWD#MMDEVAPI#{0.0.0.00000000}.{1d8ad8a8-4a4c-4d3c-9c0e-000000000000}#{e6327cad-dcec-4949-ae8a-991e976a79d2}");
        assert_eq!(routes::unpacked(&there).as_deref(), Some(id));
        assert_eq!(routes::unpacked(""), None);
        assert!(routes::packed(None).is_empty());
    }

    #[test]
    fn a_program_is_heard_when_any_of_its_sessions_is() {
        let heard = Session { active: true, ..session("C:\\A.EXE", "Alpha", 0.2) };
        let rows = app_rows(vec![session("c:\\a.exe", "Alpha", 0.9), heard]);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].active, "a quiet session doesn't hide a heard one");
        assert_eq!(rows[0].level, 0.9, "the loudest still stands for the app");
    }

    #[test]
    fn an_apps_sessions_share_one_row_and_rows_go_by_name() {
        let rows = app_rows(vec![session("c:\\b.exe", "Beta", 0.5), session("c:\\a.exe", "Alpha", 0.2), session("C:\\B.EXE", "Beta", 0.9)]);
        let got: Vec<(&str, f32)> = rows.iter().map(|r| (r.name.as_str(), r.level)).collect();
        assert_eq!(got, [("Alpha", 0.2), ("Beta", 0.9)], "the loudest session stands for the app");
        assert_eq!(rows[1].key, "c:\\b.exe");
    }

    #[test]
    #[ignore]
    fn live_apps_playing_sound_are_read() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let apps = Audio::new().expect("audio").mixer();
        let named = apps.iter().filter(|a| !a.name.is_empty()).count();
        println!("apps with sound sessions: {}, named: {named}", apps.len());
        assert_eq!(named, apps.len());
    }

    #[test]
    fn the_microphone_for_calls_is_muted_only_when_it_is_another_device() {
        assert!(!calls_mic_is_other(Some("mic"), Some("mic")), "same device: one mute, as before");
        assert!(calls_mic_is_other(Some("mic"), Some("headset")));
        assert!(!calls_mic_is_other(Some("mic"), None), "no microphone for calls: the default one alone");
        assert!(calls_mic_is_other(None, Some("headset")), "an unreadable id: muting twice does no harm");
    }

    #[test]
    #[ignore]
    fn live_muting_the_mic_also_mutes_the_one_for_calls() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let audio = Audio::new().expect("audio");
        let device = |role| unsafe { audio.enumerator.GetDefaultAudioEndpoint(eCapture, role) }.expect("a microphone");
        let (main, calls) = (device(eConsole), device(eCommunications));
        assert!(
            device_id(&main) != device_id(&calls),
            "not a valid check: the default microphone is also the one for calls; connect a headset and make it the default for calls"
        );
        let volume = |d: &IMMDevice| -> IAudioEndpointVolume { unsafe { d.Activate(CLSCTX_ALL, None) }.expect("its volume") };
        let (main, calls) = (volume(&main), volume(&calls));
        let muted = |e: &IAudioEndpointVolume| unsafe { e.GetMute() }.expect("mute").as_bool();

        struct PutBack(Vec<(IAudioEndpointVolume, bool)>);
        impl Drop for PutBack {
            fn drop(&mut self) {
                for (e, m) in &self.0 {
                    let _ = unsafe { e.SetMute(*m, std::ptr::null()) };
                }
            }
        }
        let _put_back = PutBack(vec![(main.clone(), muted(&main)), (calls.clone(), muted(&calls))]);

        let settle = |want: bool| {
            let read = || (muted(&main), muted(&calls));
            for _ in 0..40 {
                if read() == (want, want) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            read()
        };
        audio.set_mic_mute(true).expect("mute");
        let after_mute = settle(true);
        audio.set_mic_mute(false).expect("unmute");
        let after_unmute = settle(false);
        println!("(default, for calls) muted after mute: {after_mute:?}, after unmute: {after_unmute:?}");
        assert_eq!(after_mute, (true, true), "muting reaches both microphones");
        assert_eq!(after_unmute, (false, false), "unmuting too");
    }
}

fn mute_for_level(v: f32, muted: bool) -> Option<bool> {
    let silent = v <= 0.0;
    (silent != muted).then_some(silent)
}

#[cfg(test)]
mod level_tests {
    use super::*;

    #[test]
    fn the_slider_at_zero_mutes_and_above_zero_unmutes() {
        assert_eq!(mute_for_level(0.0, false), Some(true));
        assert_eq!(mute_for_level(0.0, true), None, "already muted");
        assert_eq!(mute_for_level(0.3, true), Some(false));
        assert_eq!(mute_for_level(0.3, false), None);
        assert_eq!(mute_for_level(-0.1, false), Some(true), "clamped to 0");
    }
}
