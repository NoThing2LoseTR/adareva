use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::{log, usb, t};

pub fn sleeping(line: &str) -> Option<bool> {
    let tail = line.split_once(".PrepareForSleep (").or_else(|| line.split_once(".PrepareForShutdown ("))?.1;
    if tail.starts_with("true") {
        Some(true)
    } else if tail.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn hold() -> Option<Child> {
    Command::new("systemd-inhibit")
        .args(["--what=sleep:shutdown", "--mode=delay", "--who=Adareva", &format!("--why={}", t!("Telefonun ekranı kapanıyor")), "sleep", "infinity"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn let_go(held: &mut Option<Child>) {
    if let Some(mut c) = held.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

pub fn start() {
    let _ = std::thread::Builder::new().name("sleep".into()).spawn(|| {
        loop {
            watch();
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

fn watch() {
    let child = Command::new("gdbus")
        .args(["monitor", "--system", "--dest", "org.freedesktop.login1", "--object-path", "/org/freedesktop/login1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            log(&format!("gdbus: {e}"));
            return;
        }
    };
    let mut held = hold();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            match sleeping(&line) {
                Some(true) => {
                    crate::past::watch::save_now();
                    usb::rest();
                    let_go(&mut held);
                }
                Some(false) => {
                    usb::wake();
                    if held.is_none() {
                        held = hold();
                    }
                }
                None => {}
            }
        }
    }
    let_go(&mut held);
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logind_says_when_the_pc_sleeps_and_wakes() {
        assert_eq!(sleeping("/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep (true,)"), Some(true));
        assert_eq!(sleeping("/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep (false,)"), Some(false));
        assert_eq!(sleeping("/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForShutdown (true,)"), Some(true));
        assert_eq!(sleeping("/org/freedesktop/login1: org.freedesktop.login1.Manager.SessionNew ('3', objectpath '/org/freedesktop/login1/session/_33')"), None);
        assert_eq!(sleeping("Monitoring signals from all objects owned by org.freedesktop.login1"), None);
    }
}
