use std::path::Path;

pub fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

pub fn add(file: &Path, line: &str, most: usize) {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let _ = std::fs::write(file, with(&old, line, most));
}

fn with(old: &str, line: &str, most: usize) -> String {
    let mut lines: Vec<&str> = old.lines().collect();
    lines.push(line);
    let from = lines.len().saturating_sub(most);
    lines[from..].join("\r\n") + "\r\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_keeps_its_last_lines() {
        assert_eq!(with("", "a", 3), "a\r\n");
        assert_eq!(with("a\r\nb\r\nc\r\n", "d", 3), "b\r\nc\r\nd\r\n");
    }
}
