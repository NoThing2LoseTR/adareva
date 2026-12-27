use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::bakim::kos;
use crate::{config, media, paket, t};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Ufw,
    Firewalld,
}

const UFW: &str = r#"[ -z "$3" ] || ufw delete allow from "$3" to any port "$4" proto tcp >/dev/null 2>&1
ufw allow from "$1" to any port "$2" proto tcp comment 'Adareva telefon paneli'"#;
const FIREWALLD: &str = r#"rule() { printf 'rule family="ipv4" source address="%s" port port="%s" protocol="tcp" accept' "$1" "$2"; }
[ -z "$3" ] || firewall-cmd --permanent --remove-rich-rule="$(rule "$3" "$4")" >/dev/null 2>&1
firewall-cmd --permanent --add-rich-rule="$(rule "$1" "$2")" && firewall-cmd --reload"#;

fn kind() -> Option<Kind> {
    let ufw = std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| is_on(&t));
    if ufw { Some(Kind::Ufw) } else { std::path::Path::new("/run/firewalld.pid").exists().then_some(Kind::Firewalld) }
}

fn is_on(conf: &str) -> bool {
    conf.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.trim() == "ENABLED" && v.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case("yes")))
}

fn network() -> Option<String> {
    let ip = crate::lan_ip()?;
    let out = Command::new("ip").args(["-4", "-o", "route", "show", "scope", "link"]).output().ok()?;
    of_routes(&String::from_utf8_lossy(&out.stdout), ip)
}

fn of_routes(routes: &str, ip: Ipv4Addr) -> Option<String> {
    let ip = ip.to_string();
    routes.lines().find_map(|l| {
        let words: Vec<&str> = l.split_whitespace().collect();
        let (net, bits) = words.first()?.split_once('/')?;
        let ours = words.windows(2).any(|w| w[0] == "src" && w[1] == ip);
        (ours && net.parse::<Ipv4Addr>().is_ok() && bits.parse::<u8>().is_ok_and(|b| (8..=32).contains(&b))).then(|| format!("{net}/{bits}"))
    })
}

fn noted() -> PathBuf {
    media::data_dir().join("guvenlik-duvari")
}

fn before() -> Option<(String, String)> {
    let text = std::fs::read_to_string(noted()).ok()?;
    let mut words = text.split_whitespace().skip(1).map(String::from);
    Some((words.next()?, words.next()?))
}

pub fn state() -> &'static str {
    static LAST: Mutex<Option<(Instant, &'static str)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, said)) = last.filter(|(at, _)| at.elapsed() < Duration::from_secs(4)) {
        return said;
    }
    let said = look();
    *last = Some((Instant::now(), said));
    said
}

fn look() -> &'static str {
    if !config::load().wifi || kind().is_none() {
        return "yok";
    }
    let Some(net) = network() else { return "yok" };
    match before() {
        Some(b) if b == (net, crate::panel_port().to_string()) => "acik",
        Some(_) => "baska",
        None => "kapali",
    }
}

fn words(kind: Kind, now: &(String, String), before: Option<&(String, String)>) -> Vec<String> {
    let script = if kind == Kind::Ufw { UFW } else { FIREWALLD };
    let none = (String::new(), String::new());
    let was = before.filter(|b| *b != now).unwrap_or(&none);
    ["/bin/sh", "-c", script, "adareva", &now.0, &now.1, &was.0, &was.1].map(String::from).to_vec()
}

pub fn let_in() -> Result<(), String> {
    let kind = kind().ok_or(t!("Açık bir güvenlik duvarı bulunamadı"))?;
    let net = network().ok_or(t!("Ağ adresi bulunamadı"))?;
    let now = (net, crate::panel_port().to_string());
    paket::start(vec!["duvar".into()], move || {
        let about = t!("Adareva: evdeki cihazların telefon panelini açmasına izin verir");
        match paket::as_root("adareva-duvar", about, &words(kind, &now, before().as_ref())) {
            Ok((true, _)) => {
                let name = if kind == Kind::Ufw { "ufw" } else { "firewalld" };
                std::fs::write(noted(), format!("{name} {} {}\n", now.0, now.1)).map_err(|e| t!("Yazılamadı: {}", e))
            }
            Ok((false, told)) => Err(why(&told)),
            Err(e) => Err(t!("Kurulamadı: systemd-run çalışmadı ({}).", e)),
        }
    })
}

fn why(told: &str) -> String {
    match told.lines().map(str::trim).find(|l| l.to_uppercase().starts_with("ERROR")) {
        Some(l) => t!("Güvenlik duvarı izin vermedi: {}", l),
        None => kos::refusal(told),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_firewall_is_on_only_when_its_file_says_so() {
        assert!(is_on("# /etc/ufw/ufw.conf\n\n# Set to yes to start on boot.\nENABLED=yes\n\nLOGLEVEL=low\n"));
        assert!(is_on("ENABLED=\"yes\"\n"));
        assert!(!is_on("#ENABLED=yes\nENABLED=no\n") && !is_on(""));
    }

    #[test]
    fn the_home_network_is_the_one_this_pc_is_in() {
        let routes = "10.0.0.5/16 dev docker0 proto kernel src 172.16.4.2 linkdown\n192.168.1.0/24 dev enp5s0 proto kernel src 192.168.1.23 metric 100\n169.254.0.0/16 dev enp5s0 metric 1000\n";
        assert_eq!(of_routes(routes, Ipv4Addr::new(192, 168, 1, 23)).as_deref(), Some("192.168.1.0/24"));
        assert_eq!(of_routes(routes, Ipv4Addr::new(10, 0, 0, 5)), None);
        assert_eq!(of_routes("default dev tun0 src 10.0.0.5\n10.0.0.5/$(reboot) dev tun0 src 10.0.0.5\n", Ipv4Addr::new(10, 0, 0, 5)), None);
    }

    #[test]
    fn only_the_panel_is_let_through_and_what_was_before_is_taken_back() {
        let now = ("192.168.1.0/24".to_string(), "8642".to_string());
        let told = |before: Option<(&str, &str)>, kind| {
            let mut all = words(kind, &now, before.map(|(a, b)| (a.to_string(), b.to_string())).as_ref());
            all[2] = format!("ufw() {{ echo ufw \"$@\" >&2; }}; fw() {{ echo fw \"$@\" >&2; }}\n{}", all[2].replace(">/dev/null 2>&1", "").replace("firewall-cmd", "fw"));
            let out = Command::new(&all[0]).args(&all[1..]).output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stderr).unwrap()
        };
        let one = "ufw allow from 192.168.1.0/24 to any port 8642 proto tcp comment Adareva telefon paneli\n";
        assert_eq!(told(None, Kind::Ufw), one);
        assert_eq!(told(Some(("192.168.1.0/24", "8642")), Kind::Ufw), one);
        assert_eq!(told(Some(("192.168.1.0/24", "8700")), Kind::Ufw), format!("ufw delete allow from 192.168.1.0/24 to any port 8700 proto tcp\n{one}"));
        let fw = told(Some(("192.168.1.0/25", "8642")), Kind::Firewalld);
        assert_eq!(
            fw,
            "fw --permanent --remove-rich-rule=rule family=\"ipv4\" source address=\"192.168.1.0/25\" port port=\"8642\" protocol=\"tcp\" accept\n\
             fw --permanent --add-rich-rule=rule family=\"ipv4\" source address=\"192.168.1.0/24\" port port=\"8642\" protocol=\"tcp\" accept\nfw --reload\n"
        );
    }

    #[test]
    fn what_went_wrong_is_said() {
        assert!(why("Failed to start transient service unit: Access denied\n").contains("şifresi verilmedi"));
        assert_eq!(why("ERROR: Bad port\n"), "Güvenlik duvarı izin vermedi: ERROR: Bad port");
    }
}
