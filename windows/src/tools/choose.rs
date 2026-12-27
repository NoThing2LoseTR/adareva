use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::News;
use super::filee::table::ALL;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::log;

fn pattern() -> String {
    ALL.iter().filter(|f| f.taken() && !f.wanted().is_empty()).flat_map(|f| f.endings).map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")
}

fn pick() -> Result<Vec<String>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(&HSTRING::from(tr("Files to convert")))?;
        let (name, pattern) = (HSTRING::from(tr("Files that can be converted")), HSTRING::from(pattern()));
        let all = HSTRING::from(tr("All files"));
        dialog.SetFileTypes(&[
            COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) },
            COMDLG_FILTERSPEC { pszName: PCWSTR(all.as_ptr()), pszSpec: w!("*.*") },
        ])?;
        dialog.Show(None)?;
        let items = dialog.GetResults()?;
        let path = |i| -> Result<String> {
            let p = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            Ok(s)
        };
        (0..items.GetCount()?).map(path).collect()
    }
}

pub fn choose(tx: EventSender) {
    static UP: AtomicBool = AtomicBool::new(false);
    if UP.swap(true, Ordering::Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new().name("choose-file".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if let Ok(files) = pick() {
            tx.send(AppEvent::Tool(News::Files(files)));
        }
        UP.store(false, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        UP.store(false, Ordering::Relaxed);
        log::debug(&format!("file dialog thread failed: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::offers;

    #[test]
    fn the_dialog_lists_what_can_be_converted() {
        let p = pattern();
        assert!(p.starts_with("*.png;") && p.contains(";*.mp3;") && p.contains(";*.pdf;"));
        assert!(p.split(';').all(|e| offers::any(&[e.replace('*', "a")])), "{p}");
    }
}
