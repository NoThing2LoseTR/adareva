use std::collections::VecDeque;
use std::sync::Mutex;

use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::core::HSTRING;

const MOST: usize = 300;

type Line = (String, String, usize);
static LAST: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());

pub fn debug(msg: &str) {
    unsafe { OutputDebugStringW(&HSTRING::from(format!("[adareva] {msg}\n"))) }
    if let Ok(mut all) = LAST.try_lock() {
        keep(&mut all, crate::diary::stamp(), msg);
    }
}

fn keep(all: &mut VecDeque<Line>, when: String, msg: &str) {
    match all.back_mut() {
        Some((at, was, times)) if was == msg => (*at, *times) = (when, *times + 1),
        _ => {
            all.push_back((when, msg.chars().take(400).collect(), 1));
            if all.len() > MOST {
                all.pop_front();
            }
        }
    }
}

pub fn last(most: usize) -> String {
    let Ok(all) = LAST.try_lock() else { return String::new() };
    all.iter().skip(all.len().saturating_sub(most)).map(line).collect::<Vec<_>>().join("\r\n")
}

fn line((when, what, times): &Line) -> String {
    let again = if *times > 1 { format!(" (×{times})") } else { String::new() };
    format!("{} {what}{again}", when.get(5..).unwrap_or(when))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_lines_are_kept_and_repeats_counted() {
        let mut all = VecDeque::new();
        for (when, what) in [("2026-12-24 19:02:11", "a"), ("2026-12-24 19:02:12", "b"), ("2026-12-24 19:02:13", "b")] {
            keep(&mut all, when.into(), what);
        }
        assert_eq!(all.iter().map(line).collect::<Vec<_>>(), ["12-24 19:02:11 a", "12-24 19:02:13 b (×2)"]);
        for i in 0..MOST {
            keep(&mut all, "2026-12-24 19:02:14".into(), &i.to_string());
        }
        assert_eq!((all.len(), all[0].1.as_str()), (MOST, "0"));
    }
}
