use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::VARIANT_TRUE;
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK, NET_FW_IP_PROTOCOL_TCP, NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC, NET_FW_PROFILE_TYPE2, NET_FW_RULE_DIR_IN, NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{BSTR, Result};

use super::old;

const RULE: &str = "Adareva sensor screen";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Says {
    on: bool,
    allows: bool,
    networks: i32,
    fits: bool,
}

fn gets_in(rules: &[Says], now: i32) -> bool {
    let here = |r: &&Says| r.on && r.fits && r.networks & now != 0;
    !rules.iter().filter(here).any(|r| !r.allows) && rules.iter().filter(here).filter(|r| r.allows).fold(0, |all, r| all | r.networks) & now == now
}

fn policy() -> Result<INetFwPolicy2> {
    unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }
}

static SAID: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
const HOLDS: Duration = Duration::from_secs(15);

pub fn shut() -> bool {
    SAID.lock().is_ok_and(|s| s.is_some_and(|(_, shut)| shut))
}

#[cfg(test)]
pub fn pretend(shut: bool) {
    *SAID.lock().unwrap() = Some((Instant::now(), shut));
}

pub fn look() {
    if SAID.lock().is_ok_and(|s| s.is_some_and(|(at, _)| at.elapsed() < HOLDS)) {
        return;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let shut = shuts_out().unwrap_or(false);
    if let Ok(mut s) = SAID.lock() {
        *s = Some((Instant::now(), shut));
    }
}

pub fn ask() {
    let _ = std::thread::Builder::new().name("firewall".into()).spawn(|| {
        let how = super::identity::as_admin(super::LET_IN);
        crate::log::debug(&format!("firewall: {how:?}"));
        if let Ok(mut s) = SAID.lock() {
            *s = None;
        }
        look();
    });
}

fn shuts_out() -> Option<bool> {
    let exe = std::env::current_exe().ok()?.to_string_lossy().to_lowercase();
    let policy = policy().ok()?;
    let now = unsafe {
        let now = policy.CurrentProfileTypes().ok()?;
        [NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC]
            .into_iter()
            .filter(|p| now & p.0 != 0 && policy.get_FirewallEnabled(NET_FW_PROFILE_TYPE2(p.0)).is_ok_and(|on| on == VARIANT_TRUE))
            .fold(0, |all, p| all | p.0)
    };
    if now == 0 {
        return Some(false);
    }
    let mut says = Vec::new();
    old::each_rule(|rule: &INetFwRule| unsafe {
        let mine = rule.ApplicationName().is_ok_and(|a| String::from_utf16_lossy(&a).to_lowercase() == exe);
        if mine && rule.Direction().is_ok_and(|d| d == NET_FW_RULE_DIR_IN) {
            let of = rule.Protocol().unwrap_or(0);
            says.push(Says {
                on: rule.Enabled().is_ok_and(|on| on == VARIANT_TRUE),
                allows: rule.Action().is_ok_and(|a| a != NET_FW_ACTION_BLOCK),
                networks: rule.Profiles().unwrap_or(0),
                fits: of == NET_FW_IP_PROTOCOL_TCP.0 || of == 256,
            });
        }
    })
    .ok()?;
    Some(!gets_in(&says, now))
}

pub fn let_in() -> Result<()> {
    let exe = std::env::current_exe().map_err(|_| windows::core::Error::from_thread())?;
    let mine = exe.to_string_lossy().to_lowercase();
    old::forget_rules(|a| a.trim_matches('"').to_lowercase() == mine)?;
    unsafe {
        let policy = policy()?;
        let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
        rule.SetName(&BSTR::from(RULE))?;
        rule.SetApplicationName(&BSTR::from(exe.to_string_lossy().as_ref()))?;
        rule.SetProtocol(NET_FW_IP_PROTOCOL_TCP.0)?;
        rule.SetRemoteAddresses(&BSTR::from("LocalSubnet"))?;
        rule.SetDirection(NET_FW_RULE_DIR_IN)?;
        rule.SetProfiles(policy.CurrentProfileTypes().unwrap_or(0) | NET_FW_PROFILE2_PRIVATE.0)?;
        rule.SetAction(NET_FW_ACTION_ALLOW)?;
        rule.SetEnabled(VARIANT_TRUE)?;
        policy.Rules()?.Add(&rule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_that_shuts_out_goes_first_and_the_network_of_now_counts() {
        let (private, public) = (NET_FW_PROFILE2_PRIVATE.0, NET_FW_PROFILE2_PUBLIC.0);
        let r = |allows, networks| Says { on: true, allows, networks, fits: true };
        assert!(!gets_in(&[], private), "without a rule nobody gets in");
        assert!(gets_in(&[r(true, private)], private));
        assert!(!gets_in(&[r(true, private)], public), "the network at home counts as a public one");
        assert!(!gets_in(&[r(true, private), r(false, private)], private), "its window was closed once");
        assert!(gets_in(&[r(true, private), r(false, public)], private));
        assert!(!gets_in(&[r(true, private)], private | public), "on two networks at once");
        assert!(!gets_in(&[Says { on: false, ..r(true, private) }], private));
        assert!(!gets_in(&[Says { fits: false, ..r(true, private) }], private), "one for UDP");
    }
}
