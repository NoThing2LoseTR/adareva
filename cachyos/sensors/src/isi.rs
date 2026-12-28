use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::heat::{self, Heat};
use crate::linux::{self, Roots};
use crate::{api, config, gpu, log, notify, pil, t};

const EVERY: Duration = Duration::from_secs(15);
const SPARING: Duration = Duration::from_secs(45);

fn red(c: &config::Config) -> u32 {
    c.own.light.map_or(api::LIGHT[1], |l| l[1])
}

pub fn start(c: &config::Config) {
    if !c.heat {
        return;
    }
    let red = red(c);
    let _ = std::thread::Builder::new().name("heat".into()).spawn(move || {
        let (mut cpu, mut card) = (Heat::default(), Heat::default());
        let roots = Roots::real();
        loop {
            let sparing = pil::now().on_battery;
            std::thread::sleep(if sparing { SPARING } else { EVERY });
            if let Some(most) = cpu.step(linux::cpu_heat(&roots), red, Instant::now()) {
                say(&t!("İşlemci çok ısındı: {} °C", most), red);
            }
            let temp = if sparing { None } else { gpu_heat(&roots.sys) };
            if let Some(most) = card.step(temp, heat::CARD_RED, Instant::now()) {
                say(&t!("Ekran kartı çok ısındı: {} °C", most), heat::CARD_RED);
            }
        }
    });
}

fn say(what: &str, red: u32) {
    log(&format!("heat: {what} ({red})"));
    notify("temperature-warm", what, &t!("Bir dakikadır kırmızı sınırın ({} °C) üstünde.", red));
}

fn gpu_heat(sys: &Path) -> Option<f64> {
    if let Some(r) = gpu::amd(sys) {
        return r.temp;
    }
    if !nvidia_awake(sys) {
        return None;
    }
    let out = Command::new("nvidia-smi").args(["--query-gpu=temperature.gpu", "--format=csv,noheader,nounits"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().next()?.trim().parse().ok()
}

fn nvidia_awake(sys: &Path) -> bool {
    let text = |p: &Path| std::fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default();
    std::fs::read_dir(sys.join("bus/pci/devices")).is_ok_and(|all| {
        all.flatten().map(|e| e.path()).any(|d| text(&d.join("vendor")) == "0x10de" && text(&d.join("class")).starts_with("0x03") && text(&d.join("power/runtime_status")) != "suspended")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_that_sleeps_is_left_to_it() {
        let sys = std::env::temp_dir().join(format!("adareva-isi-{}", std::process::id()));
        let dev = sys.join("bus/pci/devices/0000:01:00.0");
        std::fs::create_dir_all(dev.join("power")).unwrap();
        let put = |f: &str, t: &str| std::fs::write(dev.join(f), t).unwrap();
        assert!(!nvidia_awake(&sys));
        put("vendor", "0x10de\n");
        put("class", "0x030000\n");
        put("power/runtime_status", "active\n");
        assert!(nvidia_awake(&sys));
        put("power/runtime_status", "suspended\n");
        assert!(!nvidia_awake(&sys));
        put("power/runtime_status", "active\n");
        put("class", "0x040300\n");
        assert!(!nvidia_awake(&sys), "only its sound");
        std::fs::remove_dir_all(sys).unwrap();
    }

    #[test]
    fn the_limit_is_the_settings_or_the_usual_one() {
        let mut c = config::Config::default();
        assert_eq!(red(&c), 85);
        c.own.light = Some([60, 75]);
        assert_eq!(red(&c), 75);
    }
}
