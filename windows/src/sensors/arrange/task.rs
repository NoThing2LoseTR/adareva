use std::path::Path;

use windows::Win32::Foundation::VARIANT_TRUE;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::TaskScheduler::{IRegisteredTask, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_ENUM_HIDDEN, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Result};

use super::open;

const NAME: &str = "Adareva HWiNFO";

fn name(sid: &str) -> String {
    format!("{NAME} {}", sid.rsplit('-').next().unwrap_or_default())
}

fn service() -> Result<ITaskService> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        s.Connect(&VARIANT::default(), &VARIANT::default(), &VARIANT::default(), &VARIANT::default())?;
        Ok(s)
    }
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn xml(cmd: &Path, exe: &Path, sid: &str) -> String {
    let dir = exe.parent().unwrap_or(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts HWiNFO for the sensor screen of Adareva.</Description></RegistrationInfo>
  <Triggers />
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{cmd}</Command><Arguments>{words}</Arguments><WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions>
</Task>"#,
        cmd = escaped(&cmd.to_string_lossy()),
        words = escaped(&open::words(exe)),
        dir = escaped(&dir.to_string_lossy()),
    )
}

fn silent(words: &str) -> bool {
    words.trim().trim_matches('"').trim().is_empty()
}

fn starts_it(xml: &str, plain: bool) -> bool {
    let x = xml.to_ascii_lowercase().replace("&quot;", "\"");
    let command = x.split("<exec").skip(1).any(|e| {
        let e = e.split("</exec>").next().unwrap_or_default();
        let part = |tag: &str| e.split(&format!("<{tag}>")).nth(1).and_then(|c| c.split(&format!("</{tag}>")).next()).unwrap_or_default().trim();
        let (program, words) = (part("command").trim_matches('"'), part("arguments"));
        let ends = program.ends_with("taskkill.exe") || program.ends_with("taskkill") || words.contains("taskkill");
        let launcher = program.ends_with("hwinfo64launcher.exe") || words.contains("hwinfo64launcher.exe");
        let by_words = || words.rsplit_once("hwinfo64.exe").is_some_and(|(_, after)| silent(after));
        !ends && (launcher || if program.ends_with("hwinfo64.exe") { plain && silent(words) } else { by_words() })
    });
    let when = ["logontrigger", "boottrigger", "sessionstatechangetrigger"].iter().any(|t| {
        x.split(&format!("<{t}")).skip(1).any(|one| !one.split(&format!("</{t}>")).next().unwrap_or_default().replace(char::is_whitespace, "").contains("<enabled>false</enabled>") || one.starts_with("/>"))
    });
    let off = x.split("<settings").nth(1).is_some_and(|s| s.replace(char::is_whitespace, "").contains("<enabled>false</enabled>"));
    command && when && !off
}

fn each(folder: &ITaskFolder, deep: usize, tell: &mut dyn FnMut(&IRegisteredTask) -> bool) -> Result<bool> {
    unsafe {
        let tasks = folder.GetTasks(TASK_ENUM_HIDDEN.0)?;
        for i in 1..=tasks.Count()? {
            if tasks.get_Item(&VARIANT::from(i)).is_ok_and(|t| tell(&t)) {
                return Ok(true);
            }
        }
        if deep > 0 {
            let folders = folder.GetFolders(0)?;
            for i in 1..=folders.Count()? {
                let Ok(f) = folders.get_Item(&VARIANT::from(i)) else { continue };
                if f.Name().is_ok_and(|n| String::from_utf16_lossy(&n).eq_ignore_ascii_case("Microsoft")) {
                    continue;
                }
                if each(&f, deep - 1, tell).unwrap_or(false) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

pub fn other(plain: bool) -> Option<IRegisteredTask> {
    let mut found: Option<IRegisteredTask> = None;
    let root = unsafe { service().ok()?.GetFolder(&BSTR::from("\\")) }.ok()?;
    let _ = each(&root, 2, &mut |t| {
        if starts_it(&told(t), plain) {
            found = Some(t.clone());
        }
        found.is_some()
    });
    found
}

fn told(task: &IRegisteredTask) -> String {
    unsafe { task.Xml() }.map(|x| String::from_utf16_lossy(&x)).unwrap_or_default()
}

pub fn run(task: &IRegisteredTask) -> Result<()> {
    unsafe { task.Run(&VARIANT::default()) }.map(|_| ())
}

pub fn make(exe: &Path, sid: &str) -> Result<()> {
    unsafe {
        let root = service()?.GetFolder(&BSTR::from("\\"))?;
        let none = VARIANT::default();
        let cmd = open::command_line().ok_or_else(windows::core::Error::empty)?;
        root.RegisterTask(&BSTR::from(name(sid)), &BSTR::from(xml(&cmd, exe, sid)), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)?;
    }
    Ok(())
}

pub fn run_ours(sid: &str) -> bool {
    let task = service().and_then(|s| unsafe { s.GetFolder(&BSTR::from("\\"))?.GetTask(&BSTR::from(name(sid))) });
    match task.and_then(|t| { let on = unsafe { t.Enabled() }? == VARIANT_TRUE; if on && !told(&t).contains("pm_proc_ex") { run(&t) } else { Err(windows::core::Error::empty()) } }) {
        Ok(()) => true,
        Err(e) => {
            crate::log::debug(&format!("HWiNFO's task: {e}"));
            false
        }
    }
}

pub fn forget() {
    let Ok(root) = service().and_then(|s| unsafe { s.GetFolder(&BSTR::from("\\")) }) else { return };
    let mut names = Vec::new();
    let _ = each(&root, 0, &mut |t| {
        if let Ok(n) = unsafe { t.Name() } {
            names.push(String::from_utf16_lossy(&n));
        }
        false
    });
    for n in names.iter().filter(|n| is_ours(n)) {
        if let Err(e) = unsafe { root.DeleteTask(&BSTR::from(n.as_str()), 0) } {
            crate::log::debug(&format!("HWiNFO's task: {e}"));
        }
    }
}

fn is_ours(name: &str) -> bool {
    name.strip_prefix(NAME).and_then(|n| n.strip_prefix(' ')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_that_starts_hwinfo_with_windows_is_known() {
        let t = |trigger: &str, exe: &str, on: &str| format!("<Task><Triggers>{trigger}</Triggers><Settings>\n <Enabled>{on}</Enabled></Settings><Actions><Exec><Command>{exe}</Command></Exec></Actions></Task>");
        let logon = "<LogonTrigger><Enabled>true</Enabled></LogonTrigger>";
        let plain = |x: &str| starts_it(x, true);
        assert!(plain(&t(logon, r"C:\Program Files\HWiNFO64\HWiNFO64.EXE", "true")));
        assert!(plain(&t("<BootTrigger/>", r#""C:\Program Files\HWiNFO64\HWiNFO64.exe""#, "true")));
        assert!(!plain(&t("", r"C:\Program Files\HWiNFO64\HWiNFO64.exe", "true")), "only when told to");
        assert!(!plain(&t(logon, r"C:\Program Files\HWiNFO64\HWiNFO64.exe", "false")), "switched off");
        assert!(!plain(&t(logon, r"C:\Other\Else.exe", "true")));
        let off = "<LogonTrigger><Enabled>false</Enabled></LogonTrigger>";
        assert!(!plain(&t(off, r"C:\HWiNFO64\HWiNFO64.exe", "true")), "its trigger is switched off");
        assert!(plain(&t(&format!("{off}{logon}"), r"C:\HWiNFO64\HWiNFO64.exe", "true")), "another one is on");
    }

    #[test]
    fn what_starts_a_newer_hwinfo_is_known() {
        let t = |exe: &str, words: &str| format!("<Task><Triggers><LogonTrigger/></Triggers><Actions><Exec><Command>{exe}</Command><Arguments>{words}</Arguments></Exec></Actions></Task>");
        let new = |x: &str| starts_it(x, false);
        assert!(!new(&t(r"C:\Program Files\HWiNFO64\HWiNFO64.EXE", "")), "Windows refuses it: 740");
        assert!(new(&t(r"C:\Program Files\HWiNFO64\HWiNFO64Launcher.exe", "")) && new(&t(r"C:\Program Files\HWiNFO64\MyHWiNFO64Launcher.exe", "")));
        assert!(new(&t("cmd.exe", r#"/c start "" "C:\Program Files\HWiNFO64\HWiNFO64.EXE""#)) && new(&t("cmd.exe", r"/c start C:\HWiNFO64\HWiNFO64.EXE ")));
        assert!(!new(&t("cmd.exe", r#"/c start "" "C:\Program Files\HWiNFO64\HWiNFO64.EXE" -pm_proc_ex=dwm.exe"#)), "the free one takes no words");
        assert!(!starts_it(&t(r"C:\Program Files\HWiNFO64\HWiNFO64.EXE", "-lSensors.CSV"), true), "nor by itself");
        assert!(new(&t("cmd.exe", "/c start &quot;&quot; &quot;C:\\Program Files\\HWiNFO64\\HWiNFO64.EXE&quot;")));
        assert!(!new(&t("taskkill.exe", "/im HWiNFO64.exe")) && !new(&t("cmd.exe", "/c taskkill /im HWiNFO64.exe")) && !new(&t("cmd.exe", "/c dir")));
    }

    #[test]
    fn adarevas_own_task_opens_hwinfo_and_nothing_else() {
        let x = xml(Path::new(r"C:\Windows\System32\cmd.exe"), Path::new(r"C:\Program Files\A & B\HWiNFO64.exe"), "S-1-5-21-1-2-3-1001");
        assert!(x.contains(r#"<Command>C:\Windows\System32\cmd.exe</Command><Arguments>/d /c start "" "C:\Program Files\A &amp; B\HWiNFO64.exe"</Arguments>"#), "{x}");
        assert!(x.contains("<UserId>S-1-5-21-1-2-3-1001</UserId>") && x.contains("<Triggers />") && !starts_it(&x, false));
        assert_eq!(name("S-1-5-21-1-2-3-1001"), "Adareva HWiNFO 1001");
        assert!(is_ours("Adareva HWiNFO 1001") && !is_ours("Adareva HWiNFO") && !is_ours("Adareva HWiNFO guide") && !is_ours("HWiNFO"));
    }
}
