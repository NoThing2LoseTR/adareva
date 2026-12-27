#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stick {
    pub slot: String,
    pub gb: f64,
    pub speed: u32,
    pub ddr: String,
    pub model: String,
}

impl Stick {
    pub fn name(&self, n: usize) -> String {
        dimm(&self.slot, n)
    }
}

pub fn models(sticks: &[Stick]) -> String {
    let mut all: Vec<(&str, usize)> = Vec::new();
    for s in sticks.iter().filter(|s| !s.model.is_empty()) {
        match all.iter_mut().find(|(m, _)| *m == s.model) {
            Some((_, n)) => *n += 1,
            None => all.push((&s.model, 1)),
        }
    }
    all.iter().map(|(m, n)| if *n > 1 { format!("{n} × {m}") } else { m.to_string() }).collect::<Vec<_>>().join(" + ")
}

pub fn dimm(slot: &str, n: usize) -> String {
    match slot {
        "" => format!("DIMM {n}"),
        s if s.len() == 2 => format!("DIMM {s}"),
        s => s.to_string(),
    }
}

const MEMORY_DEVICE: u8 = 17;
const END: u8 = 127;

pub fn sticks(table: &[u8]) -> Vec<Stick> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(head) = table.get(at..at + 4) {
        let (kind, len) = (head[0], head[1] as usize);
        if len < 4 || kind == END {
            break;
        }
        let Some(own) = table.get(at..at + len) else { break };
        let texts = &table[at + len..];
        let end = texts.windows(2).position(|w| w == [0, 0]).map_or(texts.len(), |i| i + 2);
        if kind == MEMORY_DEVICE
            && let Some(s) = stick(own, &texts[..end])
        {
            out.push(s);
        }
        at += len + end;
    }
    out
}

fn stick(own: &[u8], texts: &[u8]) -> Option<Stick> {
    let word = |i: usize| own.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let long = |i: usize| own.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let text = |i: usize| match own.get(i) {
        Some(n) if *n > 0 => texts.split(|b| *b == 0).nth(*n as usize - 1).map(|t| String::from_utf8_lossy(t).trim().to_string()).unwrap_or_default(),
        _ => String::new(),
    };
    let mb = match word(0x0C) {
        0 | 0xFFFF => return None,
        0x7FFF => f64::from(long(0x1C) & 0x7FFF_FFFF),
        n if n & 0x8000 != 0 => f64::from(n & 0x7FFF) / 1024.0,
        n => f64::from(n),
    };
    let one = |short: usize, more: usize| match word(short) {
        0xFFFF => long(more) & 0x7FFF_FFFF,
        n => u32::from(n),
    };
    let speed = match one(0x20, 0x58) {
        0 => one(0x15, 0x54),
        n => n,
    };
    let ddr = match own.get(0x12) {
        Some(0x18) => "DDR3",
        Some(0x1A) => "DDR4",
        Some(0x1E) => "LPDDR4",
        Some(0x22) => "DDR5",
        Some(0x23) => "LPDDR5",
        _ => "",
    };
    Some(Stick { slot: slot(&text(0x10), &text(0x11)), gb: mb / 1024.0, speed, ddr: ddr.into(), model: model(&text(0x17), &text(0x1A)) })
}

fn model(maker: &str, part: &str) -> String {
    let plain = |s: &str| s.chars().filter(|c| !c.is_control()).take(32).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let (maker, part) = (plain(maker), plain(part));
    let said = |s: &str| {
        let low = s.to_lowercase();
        let nothing = ["unknown", "undefined", "not specified", "none", "n/a", "empty", "manufacturer", "partnum", "part number", "to be filled", "no dimm"].iter().any(|w| low.contains(w));
        s.len() > 1 && !nothing && s.chars().any(char::is_alphanumeric)
    };
    let number = |s: &str| s.trim_start_matches("0x").chars().all(|c| c.is_ascii_hexdigit()) && s.chars().any(|c| c.is_ascii_digit());
    let maker = if !said(&maker) || number(&maker) { "" } else { maker.as_str() };
    let maker = match maker.to_lowercase() {
        m if m.starts_with("g skill") || m.starts_with("g.skill") => "G.Skill",
        m if m.starts_with("team group") => "TeamGroup",
        _ => ["Technology", "Technologies", "Semiconductor", "Corporation", "Electronics", "Inc.", "Inc", "Co.", "Ltd."].iter().fold(maker, |m, w| m.trim_end().strip_suffix(w).unwrap_or(m).trim_end_matches([' ', ','])),
    };
    let part = if said(&part) { part.as_str() } else { "" };
    if maker.is_empty() || part.to_lowercase().starts_with(&maker.to_lowercase()) { part.to_string() } else { format!("{maker} {part}").trim_end().to_string() }
}

pub fn slot(device: &str, bank: &str) -> String {
    let (d, b) = (device.trim().to_uppercase(), bank.trim().to_uppercase());
    let tail: Vec<char> = d.chars().rev().take(2).collect();
    if let [n @ '1'..='4', l @ 'A'..='H'] = tail[..] {
        let front = &d[..d.len() - 2];
        if front.is_empty() || front.ends_with("DIMM") || !front.ends_with(|c: char| c.is_ascii_alphanumeric()) {
            return format!("{l}{n}");
        }
    }
    let after = |s: &str, word: &str| s.find(word).and_then(|i| s[i + word.len()..].trim_start_matches([' ', '_', '-']).chars().next());
    let number = after(&d, "DIMM").and_then(|c| c.to_digit(10)).filter(|n| *n < 4);
    let channel = match after(&d, "CONTROLLER") {
        Some('0') => Some('A'),
        Some('1') => Some('B'),
        _ => after(&d, "CHANNEL").or_else(|| after(&b, "CHANNEL")).filter(|c| ('A'..='H').contains(c)),
    };
    match (channel, number) {
        (Some(c), Some(n)) => format!("{c}{}", n + 1),
        _ if (3..=10).contains(&device.trim().len()) => device.trim().to_string(),
        _ => String::new(),
    }
}

pub fn speed(sticks: &[Stick]) -> Option<u32> {
    sticks.iter().map(|s| s.speed).filter(|s| (200..=20_000).contains(s)).min()
}

pub fn to_text(sticks: &[Stick]) -> String {
    sticks.iter().map(|s| format!("{}\t{}\t{}\t{}\t{}\n", s.slot, s.gb, s.speed, s.ddr, s.model)).collect()
}

pub fn from_text(text: &str) -> Vec<Stick> {
    let plain = |s: &str, most: usize| s.chars().filter(|c| !c.is_control()).take(most).collect::<String>();
    let line = |l: &str| {
        let mut parts = l.split('\t');
        Some(Stick {
            slot: plain(parts.next()?, 12),
            gb: parts.next()?.parse().ok()?,
            speed: parts.next()?.trim().parse().ok()?,
            ddr: plain(parts.next().unwrap_or_default(), 8),
            model: plain(parts.next().unwrap_or_default(), 80),
        })
    };
    text.lines().filter_map(line).take(16).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn a_strange_table_does_no_harm() {
        let whole = table(&[device(16384, "DIMM_A2", "BANK 0", 7200, 6400), device(0x8000, "ChannelA-DIMM0", "", 6000, 4800)]);
        crate::bent::each(&whole, 5000, |b| {
            let all = sticks(b);
            let _ = speed(&all);
        });
    }

    #[test]
    fn the_sticks_are_passed_on_without_their_serial_numbers() {
        let all = sticks(&table(&[device(24 * 1024, "Controller0-DIMM1", "BANK 0", 7600, 7200), device(16 * 1024, "", "", 6000, 5600)]));
        let text = to_text(&all);
        assert_eq!(text, "A2\t24\t7200\tDDR5\tG.Skill F5-5600J3636C16G\n\t16\t5600\tDDR5\tG.Skill F5-5600J3636C16G\n");
        assert!(!text.contains("SERIAL"));
        assert_eq!(from_text(&text), all);
        assert_eq!(from_text("bozuk\nA1\tx\t1\n"), vec![]);
        assert_eq!(from_text("A2\t24\t7200\n"), [Stick { slot: "A2".into(), gb: 24.0, speed: 7200, ..Stick::default() }], "an older helper's");
    }

    pub fn device(mb: u32, device: &str, bank: &str, rated: u16, runs: u16) -> Vec<u8> {
        made(mb, device, bank, rated, runs, "G Skill Intl", "F5-5600J3636C16G ")
    }

    pub fn made(mb: u32, device: &str, bank: &str, rated: u16, runs: u16, maker: &str, part: &str) -> Vec<u8> {
        let mut s = vec![0u8; 0x5C];
        (s[0], s[1]) = (MEMORY_DEVICE, 0x5C);
        let (short, long) = if mb >= 0x7FFF { (0x7FFFu16, mb) } else { (mb as u16, 0) };
        s[0x0C..0x0E].copy_from_slice(&short.to_le_bytes());
        s[0x1C..0x20].copy_from_slice(&long.to_le_bytes());
        s[0x15..0x17].copy_from_slice(&rated.to_le_bytes());
        s[0x20..0x22].copy_from_slice(&runs.to_le_bytes());
        s[0x12] = 0x22;
        let mut texts = Vec::new();
        for (at, t) in [(0x10, device), (0x11, bank), (0x18, "SERIAL-1234"), (0x17, maker), (0x1A, part)] {
            if !t.is_empty() {
                texts.extend(t.bytes().chain([0]));
                s[at] = texts.iter().filter(|b| **b == 0).count() as u8;
            }
        }
        s.extend(texts);
        s.push(0);
        s
    }

    pub fn table(devices: &[Vec<u8>]) -> Vec<u8> {
        let mut t = vec![0, 6, 0, 0, 1, 0];
        t.extend(b"Some Maker\0\0");
        t.extend([16, 5, 1, 0, 9, 0, 0]);
        t.extend(devices.iter().flatten());
        t.extend([END, 4, 0xFF, 0, 0, 0, 1, 2, 3]);
        t
    }

    #[test]
    fn the_sticks_are_read_with_their_slots_and_speed() {
        let t = table(&[
            device(0, "Controller0-DIMM0", "BANK 0", 0, 0),
            device(24 * 1024, "Controller0-DIMM1", "BANK 0", 7600, 7200),
            device(0, "Controller1-DIMM0", "BANK 0", 0, 0),
            device(24 * 1024, "Controller1-DIMM1", "BANK 0", 7600, 7200),
        ]);
        let all = sticks(&t);
        let stick = |slot: &str| Stick { slot: slot.into(), gb: 24.0, speed: 7200, ddr: "DDR5".into(), model: "G.Skill F5-5600J3636C16G".into() };
        assert_eq!(all, [stick("A2"), stick("B2")]);
        assert_eq!((speed(&all), all[1].name(2)), (Some(7200), "DIMM B2".to_string()));
        let all = sticks(&table(&[device(65_536, "DIMM_A2", "", 5600, 0)]));
        assert_eq!((all[0].gb, all[0].speed), (64.0, 5600));
        assert_eq!((sticks(&[]), sticks(&[17]), sticks(&[17, 200, 0, 0, 1])), (vec![], vec![], vec![]), "a table cut short");
        assert_eq!(speed(&[Stick::default()]), None);
    }

    #[test]
    fn a_stick_has_the_name_written_on_it() {
        for (maker, part, want) in [
            ("G Skill Intl", "F5-6000J3038F16G    ", "G.Skill F5-6000J3038F16G"),
            ("Kingston", "KF560C36-16", "Kingston KF560C36-16"),
            ("Corsair", "CMK32GX5M2B5600C36", "Corsair CMK32GX5M2B5600C36"),
            ("Crucial Technology", "CT16G48C40U5.M8A1", "Crucial CT16G48C40U5.M8A1"),
            ("Team Group Inc.", "UD5-6000", "TeamGroup UD5-6000"),
            ("04CD", "F4-3600C16-16GTZNC", "F4-3600C16-16GTZNC"),
            ("0x2C00", "", ""),
            ("Samsung", "", "Samsung"),
            ("Unknown", "Unknown", ""),
            ("Undefined", "PartNum0", ""),
            ("Patriot", "Patriot Viper 7600", "Patriot Viper 7600"),
            ("A\u{7}DATA Technology", "AX5U6000", "ADATA AX5U6000"),
        ] {
            assert_eq!(model(maker, part), want, "{maker} / {part}");
        }
        let all = sticks(&table(&[device(16384, "DIMM_A2", "", 6000, 6000), device(16384, "DIMM_B2", "", 6000, 6000), made(8192, "DIMM_B1", "", 6000, 6000, "Kingston", "KF560C36-8")]));
        assert_eq!(models(&all), "2 × G.Skill F5-5600J3636C16G + Kingston KF560C36-8");
        assert_eq!(models(&[Stick::default()]), "");
    }

    #[test]
    fn a_slot_has_the_name_printed_beside_it() {
        for (d, b, want) in [
            ("DIMM_A2", "", "A2"),
            ("DIMM A1", "BANK 0", "A1"),
            ("DIMMB2", "", "B2"),
            ("A2", "", "A2"),
            ("ChannelB-DIMM0", "BANK 2", "B1"),
            ("Controller1-ChannelA-DIMM1", "BANK 0", "B2"),
            ("Controller0-DIMM1", "BANK 0", "A2"),
            ("DIMM 1", "P0 CHANNEL B", "B2"),
            ("DIMM 0", "P0 CHANNEL A", "A1"),
            ("DIMM 3", "", "DIMM 3"),
            ("Top-Slot 1(under)", "BANK 0", ""),
            ("", "", ""),
            ("Bottom", "", "Bottom"),
        ] {
            assert_eq!(slot(d, b), want, "{d} / {b}");
        }
        assert_eq!((dimm("", 2), dimm("A2", 1), dimm("Bottom", 1)), ("DIMM 2".into(), "DIMM A2".into(), "Bottom".into()));
    }
}
