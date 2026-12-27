use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1, IDXGIFactory6};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::config::Gpu;

const WINDOWS_LIST: PCWSTR = w!(r"Software\Microsoft\DirectX\UserGpuPreferences");

static PICKED: AtomicU8 = AtomicU8::new(0);

pub fn prefer(g: Gpu) {
    PICKED.store(g as u8, Ordering::Relaxed);
}

pub fn preferred() -> Gpu {
    [Gpu::Auto, Gpu::Saving, Gpu::Strong].into_iter().find(|g| *g as u8 == PICKED.load(Ordering::Relaxed)).unwrap_or_default()
}

pub fn adapter() -> Result<IDXGIAdapter1> {
    first(if preferred() == Gpu::Strong { DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE } else { DXGI_GPU_PREFERENCE_MINIMUM_POWER })
}

fn first(by: DXGI_GPU_PREFERENCE) -> Result<IDXGIAdapter1> {
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        factory.EnumAdapterByGpuPreference(0, by)
    }
}

pub fn two() -> Option<&'static (String, String)> {
    static TWO: OnceLock<Option<(String, String)>> = OnceLock::new();
    TWO.get_or_init(|| {
        let of = |by| {
            let d = unsafe { first(by).ok()?.GetDesc1() }.ok()?;
            let end = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len());
            Some(((d.AdapterLuid.LowPart, d.AdapterLuid.HighPart), String::from_utf16_lossy(&d.Description[..end]).trim().to_string()))
        };
        let (saving, strong) = (of(DXGI_GPU_PREFERENCE_MINIMUM_POWER)?, of(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?);
        (saving.0 != strong.0).then_some((saving.1, strong.1))
    })
    .as_ref()
}

fn entry(g: Gpu) -> Option<&'static str> {
    match g {
        Gpu::Auto => None,
        Gpu::Saving => Some("GpuPreference=1;"),
        Gpu::Strong => Some("GpuPreference=2;"),
    }
}

pub fn tell_windows(g: Gpu) {
    let Ok(exe) = std::env::current_exe() else { return };
    let name = HSTRING::from(exe.as_path());
    let done = unsafe {
        match entry(g) {
            Some(v) => {
                let v = HSTRING::from(v);
                RegSetKeyValueW(HKEY_CURRENT_USER, WINDOWS_LIST, &name, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() as u32 + 1) * 2)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, WINDOWS_LIST, &name),
        }
    };
    if done.is_err() && done != ERROR_FILE_NOT_FOUND {
        crate::log::debug(&format!("the graphics card for the videos: {}", done.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_of_the_settings_is_asked_for() {
        assert_eq!(preferred(), Gpu::Auto);
        for g in [Gpu::Saving, Gpu::Strong, Gpu::Auto] {
            prefer(g);
            assert_eq!(preferred(), g);
        }
        assert_eq!((entry(Gpu::Auto), entry(Gpu::Strong)), (None, Some("GpuPreference=2;")));
    }
}
