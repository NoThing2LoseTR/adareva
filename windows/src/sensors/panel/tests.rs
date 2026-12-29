use super::*;
use crate::config::{OwnName, PcCfg};
use crate::sensors::pc::Own;

pub(super) fn e(sensor: &str, label: &str, value: &str, raw: &str) -> Entry {
    Entry { sensor: sensor.into(), label: label.into(), value: value.into(), raw: raw.into(), plain: None }
}

const DTS: &str = "CPU [#0]: Intel Core i5-13600K: DTS";
const ENH: &str = "CPU [#0]: Intel Core i5-13600K: Enhanced";
const CORE: &str = "CPU [#0]: Intel Core i5-13600K";
const GPU1: &str = "GPU [#1]: NVIDIA GeForce RTX 4070: ";
const UHD: &str = "GPU [#0]: Intel UHD Graphics 770: ";
const MOBO: &str = "Some Maker B760 (Nuvoton NCT6796D)";
const SSD: &str = "S.M.A.R.T.: Samsung SSD 990 PRO 2TB (S6Z2)";
const PLATES: &str = "S.M.A.R.T.: WDC WD10EZEX-08WN4A0 (WD-WCC6Y) [D:]";

fn sample() -> Vec<Entry> {
    vec![
        e(DTS, "CPU Package", "64 °C", "64"),
        e(DTS, "Core Max", "71 °C", "71"),
        e(DTS, "Package/Ring Thermal Throttling", "No", "0"),
        e(CORE, "Total CPU Usage", "34.2 %", "34.2"),
        e(CORE, "P-core 0 Clock (perf #4)", "5,100.0 MHz", "5100"),
        e(CORE, "E-core 6 Clock (perf #1)", "3,900.0 MHz", "3900"),
        e(ENH, "CPU Package Power", "118.3 W", "118.3"),
        e(UHD, "GPU Temperature", "44.0 °C", "44"),
        e(GPU1, "GPU Temperature", "58.0 °C", "58"),
        e(GPU1, "GPU Memory Allocated", "9,830 MB", "9830"),
        e(GPU1, "GPU Fan1", "1,310 RPM", "1310"),
        e(GPU1, "Performance Limit - Power", "Yes", "1"),
        e(MOBO, "CPU", "41 °C", "41"),
        e(MOBO, "CPU", "1,180 RPM", "1180"),
        e(MOBO, "Chassis1", "950 RPM", "950"),
        e(MOBO, "Chassis2", "0 RPM", "0"),
        e(MOBO, "Rear", "930 RPM", "930"),
        e(MOBO, "+12V", "12.096 V", "12.096"),
        e("Network: Intel Ethernet Controller I225-V", "Current DL rate", "1,500.0 KB/s", "1500"),
        e("Network: Realtek Wi-Fi", "Current DL rate", "500.0 KB/s", "500"),
        e("DDR5 DIMM [#1]", "SPD Hub Temperature", "48.0 °C", "48"),
        e("DDR5 DIMM [#3]", "SPD Hub Temperature", "46.0 °C", "46"),
        e(SSD, "Drive Temperature", "45 °C", "45"),
        e(SSD, "Drive Remaining Life", "85.0 %", "85"),
        e(PLATES, "Drive Temperature", "33 °C", "33"),
        e(PLATES, "Drive Warning", "Yes", "1"),
        e("Windows Hardware Errors (WHEA)", "Total Errors", "0", "0"),
    ]
}

fn this() -> Pc {
    let d = |letter, model: &str, label: &str, system, spins| Drive { letter, model: model.into(), label: label.into(), system, spins };
    Pc {
        cpu: "Intel Core i5-13600K".into(),
        gpu: "NVIDIA GeForce RTX 4070".into(),
        ram: Some(32.0),
        vram: Some(12.0),
        drives: vec![d('C', "Samsung SSD 990 PRO 2TB", "", true, false), d('D', "WDC WD10EZEX-08WN4A0", "Films", false, true), d('E', "Samsung SSD 990 PRO 2TB", "Work", false, false)],
        ..Pc::default()
    }
}

fn made(entries: &[Entry], pc: &Pc) -> Value {
    build(entries, pc, &turning(entries).collect(), "ok", &|_| None).0
}

#[test]
fn a_disks_own_number_isnt_shown() {
    let plain = without_its_number;
    assert_eq!(plain("S.M.A.R.T.: Samsung SSD 990 PRO 2TB (S6Z2NJ0T123456) › Drive Temperature"), "S.M.A.R.T.: Samsung SSD 990 PRO 2TB › Drive Temperature");
    assert_eq!(plain("S.M.A.R.T.: Example SSD 2TB [E:] › Drive Temperature"), "S.M.A.R.T.: Example SSD 2TB [E:] › Drive Temperature");
    assert_eq!(plain("ASUS ROG STRIX (Intel PCH) › PCH"), "ASUS ROG STRIX (Intel PCH) › PCH");
}

#[test]
fn hwinfos_names_fill_the_panels_values() {
    let v = made(&sample(), &this());
    assert_eq!(v["cpu"]["temp"], 64.0);
    assert_eq!(v["cpu"]["hot"], 71.0);
    assert_eq!(v["cpu"]["load"], 34.2);
    assert_eq!(v["cpu"]["clock"], 5.1, "MHz to GHz");
    assert_eq!(v["cpu"]["eClock"], 3.9);
    assert_eq!(v["cpu"]["power"], 118.3);
    assert_eq!(v["cpu"]["lim"]["thermal"], false);
    assert_eq!(v["gpu"]["vram"], 9.6, "MB to GB");
    assert_eq!(v["gpu"]["lim"]["power"], true);
    assert_eq!(v["mb"]["v12"], 12.1);
    assert_eq!(v["whea"], 0.0);
    assert_eq!(v["throttle"], false);
    assert_eq!(v["hwinfo"], "ok");
    assert_eq!(v["net"]["down"], 16.38, "both adapters: 2000 KB/s in megabits");
}

#[test]
fn an_amd_pc_fills_it_too() {
    const RYZEN: &str = "CPU [#0]: AMD Ryzen 7 7800X3D: Enhanced";
    const RX: &str = "dGPU [#0]: AMD Radeon RX 7800 XT: Some Maker";
    const IGP: &str = "iGPU [#1]: AMD Radeon(TM) Graphics";
    let all = [
        e(RYZEN, "CPU (Tctl/Tdie)", "61.4 °C", "61.4"),
        e(RYZEN, "CPU CCD1 (Tdie)", "63.0 °C", "63"),
        e(RYZEN, "CPU Core Voltage (SVI3 TFN)", "1.081 V", "1.081"),
        e(RYZEN, "CPU Package Power", "71.2 W", "71.2"),
        e(RYZEN, "Thermal Throttling (HTC)", "No", "0"),
        e("CPU [#0]: AMD Ryzen 7 7800X3D", "Core 0 Clock (perf #1/2)", "4,850.0 MHz", "4850"),
        e(IGP, "GPU Temperature", "40.0 °C", "40"),
        e(RX, "GPU Temperature", "55.0 °C", "55"),
        e(RX, "GPU Hot Spot Temperature", "70.0 °C", "70"),
        e(RX, "GPU Utilization", "97.0 %", "97"),
        e(RX, "Total Board Power (TBP)", "251.0 W", "251"),
        e(RX, "GPU Memory Usage", "7,168 MB", "7168"),
        e(RX, "GPU Fan PWM", "38.0 %", "38"),
    ];
    let v = made(&all, &Pc::default());
    assert_eq!((v["cpu"]["temp"].as_f64(), v["cpu"]["hot"].as_f64(), v["cpu"]["vcore"].as_f64()), (Some(61.4), Some(63.0), Some(1.08)));
    assert_eq!((v["cpu"]["power"].as_f64(), v["cpu"]["clock"].as_f64(), v["cpu"]["lim"]["thermal"].as_bool()), (Some(71.2), Some(4.85), Some(false)));
    assert!(v["cpu"].get("eClock").is_none(), "no E-cores");
    assert_eq!((v["gpu"]["temp"].as_f64(), v["gpu"]["hot"].as_f64(), v["gpu"]["load"].as_f64()), (Some(55.0), Some(70.0), Some(97.0)), "the card games run on");
    assert_eq!((v["gpu"]["power"].as_f64(), v["gpu"]["vram"].as_f64(), v["gpu"]["fan"].as_f64()), (Some(251.0), Some(7.0), Some(38.0)));
    assert_eq!((v["pc"]["cpuS"].as_str(), v["pc"]["gpuS"].as_str()), (Some("Ryzen 7 7800X3D"), Some("RX 7800 XT")), "HWiNFO's names, when Windows tells none");
}

#[test]
#[ignore = "a page for the guide"]
fn page_for_the_guide() {
    let Some(dir) = std::env::var_os("NP_SHOTS") else { return };
    const RYZEN: &str = "CPU [#0]: AMD Ryzen 7 7800X3D: Enhanced";
    const RTX: &str = "dGPU [#0]: NVIDIA GeForce RTX 4070";
    const BOARD: &str = "MSI MAG B650 TOMAHAWK";
    const SSD_1: &str = "S.M.A.R.T.: Example SSD 2TB [C:]";
    let all = [
        e(RYZEN, "CPU (Tctl/Tdie)", "58.4 °C", "58.4"),
        e(RYZEN, "CPU CCD1 (Tdie)", "61.0 °C", "61"),
        e(RYZEN, "CPU Core Voltage (SVI3 TFN)", "1.081 V", "1.081"),
        e(RYZEN, "Thermal Throttling (HTC)", "No", "0"),
        e(RTX, "GPU Memory Junction Temperature", "70.0 °C", "70"),
        e(BOARD, "CPU", "1120 RPM", "1120"),
        e(BOARD, "AIO Pump", "2140 RPM", "2140"),
        e(BOARD, "Chassis1", "860 RPM", "860"),
        e("DDR5 DIMM [#1]", "SPD Hub Temperature", "46.0 °C", "46"),
        e(SSD_1, "Drive Remaining Life", "96.0 %", "96"),
        e("Windows Hardware Errors (WHEA)", "Total Errors", "0", "0"),
    ];
    for (tr, name) in [(true, "tr"), (false, "en")] {
        let d = |letter, model: &str, label: &str, system| Drive { letter, model: model.into(), label: label.into(), system, spins: false };
        let drives = vec![d('C', "Example SSD 2TB", "", true)];
        let pc = Pc { cpu: "AMD Ryzen 7 7800X3D".into(), gpu: "NVIDIA GeForce RTX 4070".into(), ram: Some(32.0), vram: Some(12.0), drives, tr, ..Pc::default() };
        let (mut v, mut rows) = build(&all, &pc, &turning(&all).collect(), "ok", &|_| None);
        for (at, n) in [("/cpu", json!({ "load": 23.0, "thread": 61.0, "power": 74.0, "clock": 5.0 })), ("/gpu", json!({ "temp": 61.0, "load": 88.0, "memLoad": 41.0, "power": 212.0, "clock": 2480.0, "vram": 9.8, "fan": 42.0 })), ("/net", json!({ "down": 12.4, "up": 1.1, "totDown": 3.4, "totUp": 0.3 }))] {
            if v.pointer(at).is_none() {
                v[&at[1..]] = json!({});
            }
            for (k, n) in n.as_object().unwrap() {
                v[&at[1..]][k] = n.clone();
            }
        }
        v["ram"]["used"] = json!(14.2);
        from_windows(&mut rows, &v, tr);
        let page = setup_page(&all, &pc, &rows, "ok", None, &["cpu.vrm".into(), "gpu.v12".into(), "gpu.hot".into()]);
        std::fs::write(std::path::Path::new(&dir).join(format!("matching-{name}.html")), page).unwrap();
    }
}

#[test]
fn of_two_graphics_cards_the_one_for_games_is_shown() {
    assert_eq!(made(&sample(), &this())["gpu"]["temp"], 58.0, "not the processor's own 44°");
    let own = [e(UHD, "GPU Temperature", "44.0 °C", "44")];
    assert_eq!(made(&own, &this())["gpu"]["temp"], 44.0, "but that one when there is no other");
}

#[test]
fn fans_are_taken_as_they_come() {
    let v = made(&sample(), &this());
    assert_eq!(v["fans"], json!([{ "n": "CPU", "rpm": 1180.0, "pump": false }, { "n": "Case 1", "rpm": 950.0, "pump": false }, { "n": "Rear", "rpm": 930.0, "pump": false }]));
    assert_eq!(v["cool"], json!({ "pump": null, "cpu": 1180.0, "case": 940.0 }), "the RPM 'CPU', not the °C one; the card's own fan isn't one of them");
    let turned: HashSet<String> = turning(&sample()).collect();
    let mut stopped = sample();
    for f in stopped.iter_mut().filter(|f| f.label == "Chassis1") {
        (f.value, f.raw) = ("0 RPM".into(), "0".into());
    }
    let (v, _) = build(&stopped, &this(), &turned, "ok", &|_| None);
    assert_eq!((v["fans"][1]["n"].as_str(), v["fans"][1]["rpm"].as_f64(), v["fans"].as_array().unwrap().len()), (Some("Case 1"), Some(0.0), 3));
}

#[test]
fn fans_have_plain_names_in_either_language() {
    let n = |label: &str, tr: bool| fan_name(label, kind_of(label), tr).unwrap_or_else(|| label.to_string());
    assert_eq!((n("Şasi3", true), n("Chassis3", false), n("CHA_FAN3", true), n("System Fan 2", false)), ("Kasa 3".into(), "Case 3".into(), "Kasa 3".into(), "Case 2".into()));
    assert_eq!((n("CPU", true), n("CPU_FAN", true), n("CPU Fan", false), n("CPU_OPT", false)), ("İşlemci".into(), "İşlemci".into(), "CPU".into(), "CPU_OPT".into()));
    assert_eq!((n("AIO Pompa", true), n("AIO Pump", false), n("W_PUMP+", false)), ("Pompa".into(), "Pump".into(), "Pump".into()));
    assert_eq!(n("Ön üst fan", true), "Ön üst fan", "a name the user gave");
    assert_eq!((kind_of("AIO Pompa"), kind_of("CPU"), kind_of("Şasi1")), (Kind::Pump, Kind::Cpu, Kind::Case));
}

#[test]
fn an_hwinfo_in_any_language_is_understood_once_its_names_are_known() {
    let german = |sensor: &str, label: &str, value: &str, raw: &str, plain: &str| Entry { plain: Some(std::sync::Arc::new((sensor.to_string(), plain.to_string()))), ..e(sensor, label, value, raw) };
    let all = [
        german(ENH, "CPU-Gehäuse", "61,0 °C", "61", "CPU Package"),
        german(MOBO, "Gehäuse 2", "840 RPM", "840", "Chassis2"),
        german(MOBO, "Wasserpumpe", "2650 RPM", "2650", "AIO Pump"),
    ];
    let v = made(&all, &this());
    assert_eq!(v["cpu"]["temp"], 61.0);
    assert_eq!(v["fans"], json!([{ "n": "Pump", "rpm": 2650.0, "pump": true }, { "n": "Case 2", "rpm": 840.0, "pump": false }]));
    let unknown = [e(ENH, "CPU-Gehäuse", "61,0 °C", "61")];
    assert!(made(&unknown, &this())["cpu"].get("temp").is_none(), "without them it isn't");
}

#[test]
fn names_of_ones_own_come_first_and_in_their_order() {
    let n = |of: &str, name: &str| OwnName { of: of.into(), name: name.into() };
    let own = Own(PcCfg { names: vec![n("Rear", "Back"), n("Chassis1", "Front"), n("D", "Archive"), n("DIMM [#3]", "B2")], psu: 750, light: vec![60, 75], ..PcCfg::default() });
    let v = made(&sample(), &Pc { own, ..this() });
    let names = |k: &str| v[k].as_array().unwrap().iter().map(|f| f["n"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names("fans"), ["Back", "Front", "CPU"]);
    assert_eq!(names("disks"), ["D: Archive", "C: Windows"]);
    assert_eq!(v["ram"]["dimm"], json!([{ "n": "DIMM 1", "t": 48.0 }, { "n": "B2", "t": 46.0 }]));
    assert_eq!((v["pc"]["psu"].as_u64(), v["pc"]["light"].clone()), (Some(750), json!([60, 75])));
}

#[test]
fn a_name_given_in_hwinfo_wins() {
    let mut all = sample();
    all.push(e(MOBO, "İşlemci sıcaklık", "59 °C", "59"));
    assert_eq!(made(&all, &this())["cpu"]["temp"], 59.0);
}

#[test]
fn disks_are_found_by_their_letter_or_their_model() {
    let v = made(&sample(), &this());
    assert_eq!(
        v["disks"],
        json!([{ "n": "C: Windows", "t": 45.0, "life": 85.0, "hdd": false, "bad": false }, { "n": "D: Films", "t": 33.0, "life": null, "hdd": true, "bad": true }]),
        "E: is on the same disk as C:"
    );
    assert_eq!(letters_in("S.M.A.R.T.: Samsung SSD 990 PRO 2TB (S69E) [E:]"), ['E']);
    assert_eq!(letters_in("S.M.A.R.T.: Samsung SSD 990 PRO 2TB (S69E) [C:, d:]"), ['C', 'D']);
    assert!(letters_in("S.M.A.R.T.: Samsung SSD 870 EVO 500GB (S21S)").is_empty() && letters_in("DDR5 DIMM [#1]").is_empty());
    let all = vec![e("S.M.A.R.T.: Samsung SSD 990 PRO 2TB [E:]", "Disk Sıcaklığı", "39 °C", "39")];
    assert_eq!(made(&all, &this())["disks"][0]["n"], "E: Work");
}

#[test]
fn label_patterns_take_a_star_for_anything() {
    assert!(label_is("P-core 0 Clock (perf #4)", "P-core 0 Clock*"));
    assert!(label_is("E-core 8 Clock (perf #1)", "E-core * Clock*"));
    assert!(!label_is("P-core 0 Clock (perf #4)", "E-core * Clock*"));
    assert!(label_is("cpu package", "CPU Package"));
    assert!(!label_is("CPU Package Power", "CPU Package"));
    assert!(label_is("GPU 16-pin HVPWR Voltage", "GPU 16-pin*Voltage"));
}

#[test]
fn the_desktops_frame_rate_isnt_a_games() {
    let fps = |of: &str| [e(&format!("PresentMon [{of}]"), "Framerate Presented (avg)", "151.4 FPS", "151.4"), e(&format!("PresentMon [{of}]"), "Frame Time Presented (avg)", "6.6 ms", "6.6")];
    for of in ["dwm.exe", "explorer.exe", "adareva.exe"] {
        assert!(made(&fps(of), &this()).get("fps").is_none(), "{of} is the desktop");
    }
    for of in ["zen.exe", "Chrome.exe", "msedge.exe", "firefox.exe", "vlc.exe"] {
        assert!(made(&fps(of), &this()).get("fps").is_none(), "{of} is a browser or a player");
    }
    for of in ["game.exe", "SquadGame.exe", "zen.exe.exe", "browsergame.exe"] {
        assert_eq!(made(&fps(of), &this())["fps"], json!({ "rate": 151.4, "time": 6.6 }), "{of}");
    }
    for of in ["dwm.exe", "zen.exe"] {
        let (_, rows) = build(&fps(of), &this(), &HashSet::new(), "ok", &|_| None);
        assert_eq!(rows.iter().filter(|r| r.waits).count(), 2, "ticked: they wait for a game");
    }
}

#[test]
fn the_setup_page_says_what_was_found_and_what_to_tick() {
    let page_of = |all: &[Entry], pc: &Pc, state: &str| setup_page(all, pc, &build(all, pc, &turning(all).collect(), state, &|_| None).1, state, Some(Gap::NoTicks), &["gpu.v12".to_string()]);
    let page = page_of(&[], &this(), "waiting");
    assert!(page.contains("<html lang=\"en\">") && page.contains("Report value in Gadget") && page.contains("Tick it"));
    assert!(page.contains("<b>C: Windows</b> Samsung SSD 990 PRO 2TB"));
    assert!(page.contains("id=\"telefon\"") && page.contains("Build number") && page.contains("Auto Start"), "what is done once, on the phone and in HWiNFO");
    let page = page_of(&sample(), &this(), "ok");
    assert!(page.contains("<td class=\"v\">64 °C</td><td>CPU [#0]: Intel Core i5-13600K: DTS › CPU Package</td>"));
    assert!(page.contains("GPU 16-pin HVPWR Voltage") || page.contains("This PC doesn’t measure it"), "the name to look for");
    assert!(page.contains("Settings › Sensor screen › Set HWiNFO up"), "one button does it all");
    assert!(page.contains("GPU [#0]: Intel UHD Graphics 770:  › GPU Temperature"), "sent, but not used");
    let spare = &page[page.find("Readings the panel doesn’t use").unwrap()..];
    assert!(!spare.contains("S.M.A.R.T.") && page.contains("Samsung SSD 990 PRO 2TB › Drive Temperature"), "the disks are in use");
    let unknown = e("S.M.A.R.T.: Samsung SSD 990 PRO 2TB (S6Z2)", "Drive Something", "3", "3");
    let page = page_of(&[sample(), vec![unknown]].concat(), &this(), "ok");
    assert!(page.contains("Samsung SSD 990 PRO 2TB › Drive Something") && !page.contains("S6Z2") && !page.contains("WD-WCC6Y"), "no disk's own number");
    let turkish = page_of(&sample(), &Pc { tr: true, ..this() }, "ok");
    assert!(turkish.contains("<html lang=\"tr\">") && turkish.contains("İşlemci sıcaklığı") && turkish.contains(">İşaretle</td>"));
    assert!(!turkish.contains("Tick it") && !page.contains("İşaretle"));
    let turkish = page_of(&[], &Pc { tr: true, ..this() }, "closed");
    assert!(turkish.contains("Çekirdek Maksimum ya da Core Max"), "HWiNFO may be in either language");
    let empty = page_of(&[], &this(), "waiting");
    assert!(empty.contains("no value is ticked in it for sending") && empty.contains("<tr class=\"gone\"><td><b>GPU 12 V input</b>"));
}

#[test]
fn every_rule_belongs_to_a_group_of_the_setup_page() {
    for r in RULES {
        assert!(!group_of(r.field).0.is_empty(), "{}", r.field);
        assert!(!r.what.0.is_empty() && !r.what.1.is_empty() && !r.hint.0.is_empty() && !r.hint.1.is_empty(), "{}", r.field);
    }
}

#[test]
fn hwinfos_words_cant_become_markup() {
    let mut all = sample();
    all.push(e("X", "<script>alert(1)</script>", "1", "1"));
    all.push(e(MOBO, "<b>fan</b>", "700 RPM", "700"));
    let page = setup_page(&all, &this(), &build(&all, &this(), &turning(&all).collect(), "ok", &|_| None).1, "ok", None, &[]);
    assert!(!page.contains("<script>") && !page.contains("<b>fan"));
}

#[test]
fn a_pc_without_hwinfo_shows_what_windows_gives() {
    let pc = Pc { gpu_max: Some(220.0), sticks: vec![smbios::Stick { slot: "A2".into(), gb: 16.0, speed: 6000, ..Default::default() }; 2], ..this() };
    let heat = |l: char| match l {
        'C' | 'E' => Some(Heat { disk: 0, temp: Some(44.0), life: Some(91.0), bad: false }),
        _ => None,
    };
    let (mut v, mut rows) = build(&[], &pc, &HashSet::new(), "none", &heat);
    assert_eq!(v["disks"], json!([{ "n": "C: Windows", "t": 44.0, "life": 91.0, "hdd": false, "bad": false }]));
    assert_eq!((v["pc"]["ramS"].as_str(), v["pc"]["gpuMax"].as_f64(), v["hwinfo"].as_str()), (Some("6000 MT/s"), Some(220.0), Some("none")));
    v["cpu"] = json!({ "load": 12.0, "clock": 5.1 });
    from_windows(&mut rows, &v, true);
    let from = |field: &str| rows.iter().find(|r| r.field == field).unwrap().from.clone();
    assert_eq!(from("cpu.clock"), [("Windows".to_string(), "5,1 GHz".to_string())]);
    assert_eq!((from("cpu.load")[0].1.as_str(), from("cpu.temp").len()), ("12 %", 0));
    let page = setup_page(&[], &pc, &rows, "none", None, &[]);
    assert!(page.contains("installs it and sets it up") && page.contains("DIMM A2 16 GB") && page.contains("up to 220 W"));
    let (v, _) = build(&sample(), &pc, &HashSet::new(), "ok", &|_| unreachable!());
    assert_eq!(v["disks"].as_array().unwrap().len(), 2);
}

#[test]
fn sticks_are_called_by_their_slots() {
    let of = |sensor: &str| e(sensor, "SPD Hub Temperature", "48.0 °C", "48");
    let named = |all: &[Entry], pc: &Pc| sticks(all, pc).iter().map(|d| format!("{} {}", d.of(), d.name)).collect::<Vec<_>>();
    let two = [of("DDR5 DIMM [#1]: Some Maker XY-1 (BANK 0/Controller0-DIMM1)"), of("DDR5 DIMM [#3]: Some Maker XY-1 (BANK 0/Controller1-DIMM1)")];
    assert_eq!(named(&two, &this()), ["DIMM [#1] DIMM A2", "DIMM [#3] DIMM B2"]);
    let bare = [of("DDR5 DIMM [#1]"), of("DDR5 DIMM [#3]")];
    let stick = |slot: &str| smbios::Stick { slot: slot.into(), gb: 16.0, speed: 6000, ..Default::default() };
    let listed = Pc { sticks: vec![stick("A2"), stick("B2")], ..this() };
    assert_eq!(named(&bare, &listed), ["DIMM [#1] DIMM A2", "DIMM [#3] DIMM B2"]);
    assert_eq!(named(&bare[..1], &listed), ["DIMM [#1] DIMM 1"]);
    assert_eq!(named(&bare, &this()), ["DIMM [#1] DIMM 1", "DIMM [#3] DIMM 2"]);
}

#[test]
fn a_place_without_a_name_only_puts_in_order() {
    let n = |of: &str, name: &str| OwnName { of: of.into(), name: name.into() };
    let own = Own(PcCfg { names: vec![n("Rear", ""), n("CPU", "Radiator"), n("Chassis1", ""), n("E", ""), n("DIMM [#3]", "Right"), n("DIMM [#1]", "")], ..PcCfg::default() });
    let pc = Pc { own, ..this() };
    let v = made(&sample(), &pc);
    let names = |k: &str| v[k].as_array().unwrap().iter().map(|f| f["n"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names("fans"), ["Rear", "Radiator", "Case 1"]);
    assert_eq!(names("disks")[0], "E: Work", "its own name from Explorer, first by its place");
    assert_eq!(v["ram"]["dimm"], json!([{ "n": "DIMM 1", "t": 48.0 }, { "n": "Right", "t": 46.0 }]), "sticks stay in their slots' order");
}

#[test]
fn the_processors_own_limit_is_where_its_bar_is_full() {
    let with = |all: &[(&str, &str)]| {
        let mut entries = sample();
        entries.extend(all.iter().map(|(l, v)| e(ENH, l, &format!("{v} W"), v)));
        made(&entries, &this())["pc"]["cpuMax"].as_f64()
    };
    assert_eq!(with(&[]), Some(181.0), "not told: its maker's number");
    assert_eq!(with(&[("PL1 Power Limit (Static)", "125.0"), ("PL2 Power Limit (Static)", "177.0")]), Some(177.0));
    assert_eq!(with(&[("PL1 Güç Sınırı (Static)", "125.0"), ("PL2 Güç Sınırı (Static)", "4095.0")]), Some(125.0), "none is set for short times");
}
