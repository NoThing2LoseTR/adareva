use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::t;

const JOINING: &str = "45";
const LOOKING: &str = "20";

#[derive(Clone, Debug, PartialEq)]
struct Net {
    name: String,
    bars: u8,
    lock: Lock,
    on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lock {
    None,
    Psk,
    Sae,
    Other,
}

impl Lock {
    fn of(says: &str) -> Lock {
        let has = |w: &str| says.split_whitespace().any(|x| x == w);
        if says.contains("802.1X") || has("WEP") {
            Lock::Other
        } else if has("WPA1") || has("WPA2") {
            Lock::Psk
        } else if has("WPA3") {
            Lock::Sae
        } else {
            Lock::None
        }
    }
}

fn fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.last_mut().unwrap().extend(chars.next()),
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

fn nets(text: &str) -> Vec<Net> {
    let mut out: Vec<Net> = Vec::new();
    for f in text.lines().map(fields) {
        let [on, signal, lock, name] = f.as_slice() else { continue };
        if name.is_empty() || name.chars().any(char::is_control) {
            continue;
        }
        let bars = signal.parse::<u32>().unwrap_or(0).div_ceil(25).min(4) as u8;
        let n = Net { name: name.clone(), bars, lock: Lock::of(lock), on: on == "*" };
        match out.iter_mut().find(|o| o.name == n.name && (o.lock == Lock::None) == (n.lock == Lock::None)) {
            Some(o) if (n.on, n.bars) > (o.on, o.bars) => *o = n,
            Some(_) => {}
            None => out.push(n),
        }
    }
    out.sort_by(|a, b| b.on.cmp(&a.on).then(b.bars.cmp(&a.bars)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[derive(Clone, Debug, PartialEq)]
struct Known {
    uuid: String,
    name: String,
    open: bool,
}

fn known_of(text: &str) -> Vec<Known> {
    let mut out: Vec<Known> = Vec::new();
    for l in text.lines() {
        if let Some(u) = l.strip_prefix("connection.uuid:") {
            out.push(Known { uuid: u.to_string(), name: String::new(), open: true });
        } else if let (Some(k), Some((key, v))) = (out.last_mut(), l.split_once(':')) {
            match key {
                "802-11-wireless.ssid" => k.name = v.to_string(),
                "802-11-wireless-security.key-mgmt" => k.open = v.is_empty() || v == "owe",
                _ => {}
            }
        }
    }
    out.retain(|k| !k.name.is_empty());
    out
}

struct Said {
    ok: bool,
    out: String,
    err: String,
}

fn nmcli(args: &[&str], most: &str, tell: Option<&str>) -> Result<Said, String> {
    let mut c = Command::new("timeout");
    c.arg(most).arg("nmcli").args(args).env("LC_ALL", "C.UTF-8").env("XDG_CACHE_HOME", "/dev/null");
    c.stdin(if tell.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("nmcli: {e}"))?;
    if let (Some(text), Some(mut to)) = (tell, child.stdin.take()) {
        let _ = to.write_all(text.as_bytes());
    }
    let o = child.wait_with_output().map_err(|e| format!("nmcli: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    Ok(Said { ok: o.status.success(), out: text(&o.stdout), err: text(&o.stderr) })
}

fn known() -> Vec<Known> {
    let of = |args: &[&str]| nmcli(args, "10", None).map(|s| s.out).unwrap_or_default();
    let all = of(&["-t", "-f", "UUID,TYPE", "connection", "show"]);
    let ids: Vec<&str> = all.lines().filter_map(|l| l.strip_suffix(":802-11-wireless")).collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["-t", "-f", "connection.uuid,802-11-wireless.ssid,802-11-wireless-security.key-mgmt", "connection", "show"];
    args.extend(ids.iter().take(200));
    known_of(&of(&args))
}

fn seen(look: bool) -> Vec<Net> {
    let args = ["-t", "-f", "IN-USE,SIGNAL,SECURITY,SSID", "device", "wifi", "list", "--rescan", if look { "auto" } else { "no" }];
    nmcli(&args, LOOKING, None).map(|s| nets(&s.out)).unwrap_or_default()
}

pub fn list(look: bool) -> Value {
    let (nets, known) = (seen(look), known());
    let all: Vec<Value> = nets
        .iter()
        .take(40)
        .map(|n| {
            let open = n.lock == Lock::None;
            json!({"ad": n.name, "guc": n.bars, "kilitli": !open, "ayardan": n.lock == Lock::Other, "bagli": n.on, "kayitli": known.iter().any(|k| k.name == n.name && k.open == open)})
        })
        .collect();
    json!({"aglar": all})
}

fn typed(new: Option<(&str, Lock)>, password: &str) -> String {
    let mut s = String::new();
    if let Some((name, lock)) = new {
        s += &format!("set 802-11-wireless.ssid {name}\n");
        match lock {
            Lock::Psk => s += "set 802-11-wireless-security.key-mgmt wpa-psk\n",
            Lock::Sae => s += "set 802-11-wireless-security.key-mgmt sae\n",
            Lock::None | Lock::Other => {}
        }
    }
    if !password.is_empty() {
        s += &format!("set 802-11-wireless-security.psk {password}\n");
    }
    s + "save persistent\nyes\nquit\n"
}

fn saved_uuid(out: &str) -> Option<String> {
    out.lines().rev().find_map(|l| {
        let end = l.rfind(") successfully")?;
        let id = l.get(end.checked_sub(36)?..end)?;
        id.chars().all(|c| c.is_ascii_hexdigit() || c == '-').then(|| id.to_string())
    })
}

fn password_ok(p: &str) -> bool {
    !p.chars().any(char::is_control) && p.trim() == p && ((8..=63).contains(&p.len()) || (p.len() == 64 && p.chars().all(|c| c.is_ascii_hexdigit())))
}

pub fn join(name: &str, locked: bool, password: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 32 || name.chars().any(char::is_control) {
        return Err("ad".into());
    }
    let open = !locked;
    let net = seen(false).into_iter().find(|n| n.name == name && (n.lock == Lock::None) == open).ok_or(t!("Ağ artık görünmüyor"))?;
    if locked && !password.is_empty() && !password_ok(password) {
        return Err(t!("Wi-Fi şifresi en az 8 harf olur").into());
    }
    let old = known().into_iter().find(|k| k.name == name && k.open == open).map(|k| k.uuid);
    let new = old.is_none();
    let uuid = match old {
        Some(id) => {
            if locked && !password.is_empty() {
                let said = nmcli(&["connection", "edit", "uuid", &id], "15", Some(&typed(None, password)))?;
                saved_uuid(&said.err).or_else(|| saved_uuid(&said.out)).ok_or(t!("Ağ kaydedilemedi"))?;
            }
            id
        }
        None => {
            if net.lock == Lock::Other || (locked && password.is_empty()) {
                return Err(t!("Şifre gerekli").into());
            }
            let said = nmcli(&["connection", "edit", "type", "wifi", "con-name", name], "15", Some(&typed(Some((name, net.lock)), password)))?;
            saved_uuid(&said.err).or_else(|| saved_uuid(&said.out)).ok_or(t!("Ağ kaydedilemedi"))?
        }
    };
    let said = nmcli(&["-w", JOINING, "connection", "up", "uuid", &uuid], "60", None)?;
    if said.ok {
        return Ok(());
    }
    if new {
        let _ = nmcli(&["connection", "delete", "uuid", &uuid], "10", None);
    }
    eprintln!("adareva-sensors: wi-fi: {}", said.err);
    Err(why(&said.err, locked).into())
}

fn why(err: &str, locked: bool) -> &'static str {
    let e = err.to_lowercase();
    if locked && ["secrets", "supplicant", "password", "802-1x"].iter().any(|w| e.contains(w)) {
        t!("Bağlanılamadı: şifre yanlış olabilir")
    } else {
        t!("Bağlanılamadı")
    }
}

pub fn leave() -> Result<(), String> {
    let all = nmcli(&["-t", "-f", "UUID,TYPE", "connection", "show", "--active"], "10", None)?.out;
    let id = all.lines().find_map(|l| l.strip_suffix(":802-11-wireless")).ok_or(t!("Ağ artık görünmüyor"))?;
    let said = nmcli(&["-w", "0", "connection", "down", "uuid", id], "15", None)?;
    said.ok.then_some(()).ok_or(said.err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_split_where_nmcli_means_it() {
        assert_eq!(fields(r"*:82:WPA2:Ev\: üst\\kat"), ["*", "82", "WPA2", r"Ev: üst\kat"]);
        assert_eq!(fields(" :5::"), [" ", "5", "", ""]);
    }

    #[test]
    fn each_network_once_the_joined_first() {
        let all = nets(" :40:WPA2:Komşu\n :90:WPA1 WPA2:Komşu\n*:30:WPA2 WPA3:Ev\n :99::Ev\n :70:WPA3:Yeni\n :60:WPA2 802.1X:Okul\n :50:WPA2:\n :12:WEP:Eski\n :0:OWE:Kafe\nbozuk\n");
        let of: Vec<_> = all.iter().map(|n| (n.name.as_str(), n.bars, n.lock, n.on)).collect();
        assert_eq!(
            of,
            [("Ev", 2, Lock::Psk, true), ("Ev", 4, Lock::None, false), ("Komşu", 4, Lock::Psk, false), ("Okul", 3, Lock::Other, false), ("Yeni", 3, Lock::Sae, false), ("Eski", 1, Lock::Other, false), ("Kafe", 0, Lock::None, false)]
        );
    }

    #[test]
    fn known_networks_are_read() {
        let k = known_of("connection.uuid:aa\n802-11-wireless.ssid:Ev: üst\\kat\n802-11-wireless-security.key-mgmt:wpa-psk\n\nconnection.uuid:bb\n802-11-wireless.ssid:Kafe\n\nconnection.uuid:cc\n802-11-wireless.ssid:\n");
        assert_eq!(k, [Known { uuid: "aa".into(), name: r"Ev: üst\kat".into(), open: false }, Known { uuid: "bb".into(), name: "Kafe".into(), open: true }]);
    }

    #[test]
    fn a_profile_is_typed_and_found_again() {
        assert_eq!(typed(Some(("Ev", Lock::Psk)), "gizli 123"), "set 802-11-wireless.ssid Ev\nset 802-11-wireless-security.key-mgmt wpa-psk\nset 802-11-wireless-security.psk gizli 123\nsave persistent\nyes\nquit\n");
        assert_eq!(typed(Some(("Kafe", Lock::None)), ""), "set 802-11-wireless.ssid Kafe\nsave persistent\nyes\nquit\n");
        let id = "f411771b-44b9-4e02-aaf3-b244021b8e4c";
        assert_eq!(saved_uuid(&format!("nmcli> yes\nConnection 'Ev (üst) successfully' ({id}) successfully saved.\nnmcli> quit")).as_deref(), Some(id));
        assert_eq!(saved_uuid("Error: Failed to save 'x' (ü) successfully"), None);
        assert!(password_ok("12345678") && password_ok(&"a".repeat(64)));
        assert!(!password_ok("1234567") && !password_ok("12345678\nset x") && !password_ok(&"z".repeat(64)));
    }
}
