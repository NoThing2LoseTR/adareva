use super::*;

const AT: &str = r"Software\AdarevaDeneme-masa\Sensors";

fn p(key: &str) -> Pick {
    Pick { key: key.into(), plain: ("CPU".into(), key.into()), shown: ("CPU".into(), key.into()) }
}

#[test]
fn only_what_is_picked_stays_ticked() {
    let root = HKEY_CURRENT_USER;
    keys::remove(root, r"Software\AdarevaDeneme-masa").unwrap();
    let k = Key::make(root, AT).unwrap();
    for (key, number) in [(r"F0000400_0\Temp510", 0u32), (r"F000EA00_4\Other2", 1)] {
        let r = k.within(key).unwrap();
        r.set_number(TICK, 1).unwrap();
        r.set_number(NUMBER, number).unwrap();
        r.set_number(COLOR, 0x123456).unwrap();
    }
    k.within("F0EC0502_0").unwrap().set_number("Enabled", 0).unwrap();
    tick(root, AT, &[p(r"E0002000_0\Temp0"), p(r"F0000400_0\Temp510")]).unwrap();
    let read = |key: &str| Key::open(root, &format!(r"{AT}\{key}")).map(|r| (r.number(TICK), r.number(NUMBER), r.number(COLOR)));
    assert_eq!(read(r"E0002000_0\Temp0"), Some((Some(1), Some(0), Some(0x0000FF))), "as HWiNFO writes a new one");
    assert_eq!(read(r"F0000400_0\Temp510"), Some((Some(1), Some(1), Some(0x123456))), "its colour stays");
    assert_eq!(read(r"F000EA00_4\Other2"), Some((None, None, Some(0x123456))), "as HWiNFO leaves one that is unticked");
    assert_eq!(Key::open(root, &format!(r"{AT}\F0EC0502_0")).unwrap().number("Enabled"), Some(0));
    assert_eq!(k.number(REPORTS), Some(1));
    keys::remove(root, r"Software\AdarevaDeneme-masa").unwrap();
}

#[test]
fn its_file_gets_only_these_lines() {
    let was = b"[Settings]\r\nTheme=1\r\nsensorsonly=0\r\nLang=tr\r\n\r\n[Other]\r\nSensorsOnly=5\r\n";
    let now = String::from_utf8(with_lines(was, &[("SensorsOnly", Some("1")), ("SensorsSM", None)])).unwrap();
    assert_eq!(now, "[Settings]\r\nTheme=1\r\nLang=tr\r\nSensorsOnly=1\r\n\r\n[Other]\r\nSensorsOnly=5\r\n");
    assert_eq!(with_lines(b"", &[("A", Some("1"))]), b"[Settings]\r\nA=1\r\n", "a new one");
    assert_eq!(with_lines(b"[Other]\nX=1\n", &[("A", Some("1"))]), b"[Other]\r\nX=1\r\n[Settings]\r\nA=1\r\n");
    let odd = b"[Settings]\r\nFont=\xDEa\xFE\r\n";
    assert_eq!(with_lines(odd, &[]), odd);
    let wide: Vec<u8> = b"\xFF\xFE".iter().copied().chain("[Settings]\r\nFont=Şa\r\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(letters(&with_lines(&wide, &[("A", Some("1"))])), (true, "[Settings]\r\nFont=Şa\r\nA=1\r\n".to_string()));
    assert_eq!((line_of(was, "SENSORSONLY"), line_of(was, "SensorsSM"), line_of(was, "Lang")), (Some("0".into()), None, Some("tr".into())));
    let twice = with_lines(&with_lines(was, &[("SensorsOnly", Some("1"))]), &[("SensorsOnly", Some("1"))]);
    assert_eq!(String::from_utf8(twice).unwrap().matches("SensorsOnly=1").count(), 1);
}

#[test]
fn it_takes_its_own_words_and_nothing_else() {
    let read = |a: &[&str]| Desk::read(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let (back, d) = read(&["--hwinfo", "set", "S-1-5-21-1-2-3-1001", "disks"]).unwrap();
    assert_eq!((back, d.disks, d.at("Now").as_str()), (false, true, r"S-1-5-21-1-2-3-1001\Software\Adareva\HWiNFO\Now"));
    assert!(read(&["--hwinfo", "back", "S-1-12-1-1-2-3-4", "no-disks"]).is_some_and(|(b, d)| b && !d.disks));
    for bad in [r"S-1-5-21\..\S-1-5-18", "S-1-5", "", ".DEFAULT", "S-1-5-21-1-2-3-1001 x", r"S-1-5-21-1-2-3-1001\Software"] {
        assert!(read(&["--hwinfo", "set", bad, "disks"]).is_none(), "{bad}");
    }
    assert!(read(&["--hwinfo", "run", "S-1-5-21-1-2-3-1001", "disks"]).is_none() && read(&["--hwinfo", "set"]).is_none());
}
