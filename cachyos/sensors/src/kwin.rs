use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{anahtar, log};

fn call(path: &str, interface: &str, method: &str, args: &[&str]) -> Option<Value> {
    let out = Command::new("busctl").args(["--user", "--json=short", "call", "org.kde.KWin", path, interface, method]).args(args).output().ok()?;
    if !out.status.success() {
        log(&format!("kwin {method}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        return None;
    }
    Some(serde_json::from_slice::<Value>(&out.stdout).map(|v| v["data"][0].clone()).unwrap_or_default())
}

pub fn unload(name: &str) {
    call("/Scripting", "org.kde.kwin.Scripting", "unloadScript", &["s", name]);
}

pub fn load(name: &str, script: &str) -> Option<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let folder = anahtar::folder().join(format!("{name}-{now}"));
    std::fs::DirBuilder::new().mode(0o700).create(&folder).ok()?;
    let ran = run(name, script, &folder.join("betik.qml"));
    let _ = std::fs::remove_dir_all(&folder);
    ran
}

fn run(name: &str, script: &str, file: &Path) -> Option<()> {
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(file).ok()?;
    f.write_all(script.as_bytes()).ok()?;
    unload(name);
    let no = call("/Scripting", "org.kde.kwin.Scripting", "loadDeclarativeScript", &["ss", file.to_str()?, name])?.as_i64().filter(|n| *n >= 0)?;
    call(&format!("/Scripting/Script{no}"), "org.kde.kwin.Script", "run", &[]).map(|_| ())
}
