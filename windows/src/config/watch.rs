use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::HSTRING;

use crate::events::{AppEvent, EventSender};
use crate::log;

const DEBOUNCE: Duration = Duration::from_millis(200);

pub fn spawn(dir: PathBuf, tx: EventSender) {
    let spawned = std::thread::Builder::new().name("config-watch".into()).spawn(move || unsafe {
        let handle = match FindFirstChangeNotificationW(
            &HSTRING::from(dir.as_os_str()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        ) {
            Ok(h) => h,
            Err(e) => {
                log::debug(&format!("config watch unavailable: {e}"));
                return;
            }
        };
        while WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0 {
            std::thread::sleep(DEBOUNCE);
            tx.send(AppEvent::ConfigChanged);
            if FindNextChangeNotification(handle).is_err() {
                break;
            }
        }
        let _ = FindCloseChangeNotification(handle);
    });
    if let Err(e) = spawned {
        log::debug(&format!("config watch thread failed: {e}"));
    }
}
