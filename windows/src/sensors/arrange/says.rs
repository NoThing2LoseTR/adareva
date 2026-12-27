use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetDlgCtrlID, IsWindowVisible, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COMMAND, WM_GETTEXT};
use windows::core::BOOL;

use crate::log;
use crate::taskbar::winwatch::class_of;

struct Told {
    window: HWND,
    words: String,
    only: Option<HWND>,
}

const READ: Duration = Duration::from_secs(2);
const ANSWER: Duration = Duration::from_secs(30);
const MOST_LETTERS: usize = 160;

static LAST: Mutex<String> = Mutex::new(String::new());

pub fn last() -> String {
    LAST.try_lock().map(|l| l.clone()).unwrap_or_default()
}

pub fn forget() {
    if let Ok(mut l) = LAST.lock() {
        l.clear();
    }
}

#[derive(Default)]
pub struct Ear {
    now: Option<(HWND, String, Instant)>,
}

impl Ear {
    pub fn stuck(&mut self, windows: Vec<HWND>) -> bool {
        let Some(told) = windows.into_iter().find_map(read) else {
            self.now = None;
            return false;
        };
        let since = match &self.now {
            Some((w, words, since)) if *w == told.window && *words == told.words => *since,
            _ => {
                log::debug(&format!("HWiNFO says: {}", told.words));
                if let Ok(mut l) = LAST.lock() {
                    *l = told.words.clone();
                }
                self.now = Some((told.window, told.words, Instant::now()));
                return false;
            }
        };
        let Some(button) = told.only else { return since.elapsed() > ANSWER };
        if since.elapsed() > READ {
            log::debug("HWiNFO's box had one button: pressed");
            unsafe {
                let _ = PostMessageW(Some(told.window), WM_COMMAND, WPARAM(GetDlgCtrlID(button) as u16 as usize), LPARAM(button.0 as isize));
            }
            self.now = None;
        }
        false
    }
}

fn read(window: HWND) -> Option<Told> {
    if !unsafe { IsWindowVisible(window) }.as_bool() || class_of(window) != "#32770" {
        return None;
    }
    let (mut words, mut buttons) = (Vec::new(), Vec::new());
    for part in parts(window).into_iter().filter(|p| unsafe { IsWindowVisible(*p) }.as_bool()) {
        match class_of(part).as_str() {
            "Button" => buttons.push(part),
            "Static" => words.push(text(part)),
            _ => return None,
        }
    }
    let words: Vec<String> = words.into_iter().filter(|w| !w.is_empty()).collect();
    if buttons.is_empty() || words.is_empty() || words.len() > 2 {
        return None;
    }
    let words = words.join(" ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MOST_LETTERS).collect();
    Some(Told { window, words, only: (buttons.len() == 1).then(|| buttons[0]) })
}

fn parts(window: HWND) -> Vec<HWND> {
    unsafe extern "system" fn one(w: HWND, all: LPARAM) -> BOOL {
        unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(w);
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(one), LPARAM(&mut all as *mut Vec<HWND> as isize));
    }
    all
}

fn text(w: HWND) -> String {
    let mut buf = [0u16; 512];
    let mut long = 0usize;
    unsafe {
        SendMessageTimeoutW(w, WM_GETTEXT, WPARAM(buf.len()), LPARAM(buf.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 500, Some(&mut long));
    }
    String::from_utf16_lossy(&buf[..long.min(buf.len() - 1)]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MB_YESNO, MESSAGEBOX_STYLE, MessageBoxW};
    use windows::core::HSTRING;

    use super::*;

    fn told(words: &'static str, style: MESSAGEBOX_STYLE) -> (std::thread::JoinHandle<i32>, HWND) {
        let title = format!("Adareva deneme {}", words.len());
        let name = HSTRING::from(title.as_str());
        let shown = std::thread::spawn(move || unsafe { MessageBoxW(None, &HSTRING::from(words), &HSTRING::from(title.as_str()), style) }.0);
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(w) = unsafe { windows::Win32::UI::WindowsAndMessaging::FindWindowW(windows::core::w!("#32770"), &name) }
                && unsafe { IsWindowVisible(w) }.as_bool()
            {
                return (shown, w);
            }
        }
        panic!("no box");
    }

    #[test]
    fn what_only_tells_something_is_read_and_answered() {
        const WORDS: &str = "Command-line parameters are supported in\nHWiNFO64 Pro only.";
        let (shown, w) = told(WORDS, MB_OK | MB_ICONWARNING);
        let mut ear = Ear::default();
        let begun = Instant::now();
        while !shown.is_finished() && begun.elapsed() < Duration::from_secs(10) {
            assert!(!ear.stuck(vec![w]));
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(shown.is_finished() && begun.elapsed() > READ);
        assert_eq!(last(), "Command-line parameters are supported in HWiNFO64 Pro only.");
        assert!(!ear.stuck(vec![w]) && ear.now.is_none(), "it has gone");
    }

    #[test]
    fn a_choice_is_the_users() {
        let (shown, w) = told("Shall it be so?", MB_YESNO);
        let mut ear = Ear::default();
        for _ in 0..15 {
            assert!(!ear.stuck(vec![w]));
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!shown.is_finished(), "nothing was pressed");
        if let Some((.., since)) = &mut ear.now {
            *since = Instant::now().checked_sub(ANSWER + Duration::from_secs(1)).unwrap_or(*since);
        }
        assert!(ear.stuck(vec![w]));
        unsafe { PostMessageW(Some(w), WM_COMMAND, WPARAM(7), LPARAM(0)) }.unwrap();
        assert_eq!(shown.join().unwrap(), 7);
    }
}
