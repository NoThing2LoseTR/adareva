const UPRIGHT: u16 = 1;
const ORIENTATION: u16 = 0x0112;
const EXIF: &[u8] = b"Exif\0\0";
const ICC: &[u8] = b"ICC_PROFILE\0";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

const COLOURS: [&[u8; 4]; 6] = [b"cICP", b"iCCP", b"sRGB", b"gAMA", b"cHRM", b"pHYs"];
const DRAWN: [&[u8; 4]; 12] = [b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"sBIT", b"bKGD", b"hIST", b"sPLT", b"acTL", b"fcTL", b"fdAT"];

pub fn clean(file: &[u8]) -> Option<Vec<u8>> {
    if file.starts_with(&[0xFF, 0xD8]) {
        return clean_jpeg(file);
    }
    if file.starts_with(PNG) {
        return clean_png(file);
    }
    if file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP") {
        return clean_webp(file);
    }
    None
}

pub fn carry(from: &[u8], made: Vec<u8>) -> Vec<u8> {
    let new = if from.starts_with(&[0xFF, 0xD8]) && made.starts_with(&[0xFF, 0xD8]) {
        carry_jpeg(from, &made)
    } else if from.starts_with(PNG) && made.starts_with(PNG) {
        carry_png(from, &made)
    } else {
        None
    };
    new.unwrap_or(made)
}

type Part<'a> = (u8, &'a [u8]);

fn inside<'a>(part: &Part<'a>) -> &'a [u8] {
    part.1.get(4..).unwrap_or_default()
}

fn parts(file: &[u8]) -> Option<(Vec<Part<'_>>, usize)> {
    let mut all = Vec::new();
    let mut at = 2;
    loop {
        if *file.get(at)? != 0xFF {
            return None;
        }
        while *file.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = file[at + 1];
        if marker == 0xDA {
            return Some((all, at));
        }
        let long = usize::from(u16::from_be_bytes([*file.get(at + 2)?, *file.get(at + 3)?]));
        let end = at + 2 + long.max(2);
        all.push((marker, file.get(at..end)?));
        at = end;
    }
}

fn end_of(file: &[u8], start: usize) -> usize {
    let mut at = start;
    while let Some(two) = file.get(at..at + 2) {
        match two {
            [0xFF, 0xD9] => return at + 2,
            [0xFF, 0x01..=0xCF | 0xDA..=0xFE] => {
                let long = file.get(at + 2..at + 4).map_or(2, |l| usize::from(u16::from_be_bytes([l[0], l[1]])));
                at += 2 + long.max(2);
            }
            _ => at += 1,
        }
    }
    file.len()
}

fn part(marker: u8, words: &[u8]) -> Option<Vec<u8>> {
    let long = u16::try_from(words.len() + 2).ok()?;
    Some([&[0xFF, marker][..], &long.to_be_bytes(), words].concat())
}

fn clean_jpeg(file: &[u8]) -> Option<Vec<u8>> {
    let (all, start) = parts(file)?;
    let turned = all.iter().filter(|p| p.0 == 0xE1).filter_map(|p| inside(p).strip_prefix(EXIF)).find_map(orientation).unwrap_or(UPRIGHT);
    let mut out = file[..2].to_vec();
    let mut told = turned == UPRIGHT;
    for p in &all {
        let stays = match p.0 {
            0xE0 => inside(p).starts_with(b"JFIF"),
            0xE2 => inside(p).starts_with(ICC),
            0xEE => inside(p).starts_with(b"Adobe"),
            0xE1..=0xEF | 0xFE => false,
            _ => true,
        };
        if !told && p.0 != 0xE0 {
            out.extend(part(0xE1, &[EXIF, &only_turned(turned)].concat())?);
            told = true;
        }
        if stays {
            out.extend_from_slice(p.1);
        }
    }
    out.extend_from_slice(&file[start..end_of(file, start)]);
    Some(out)
}

fn carry_jpeg(from: &[u8], made: &[u8]) -> Option<Vec<u8>> {
    let (own, _) = parts(from)?;
    let (new, start) = parts(made)?;
    let mut out = made[..2].to_vec();
    let tells = |p: &Part| matches!(p.0, 0xE1 | 0xE2) && (inside(p).starts_with(EXIF) || inside(p).starts_with(ICC));
    for p in new.iter().filter(|p| p.0 == 0xE0) {
        out.extend_from_slice(p.1);
    }
    for p in own.iter().filter(|p| tells(p)) {
        match inside(p).strip_prefix(EXIF) {
            Some(notes) => out.extend(part(0xE1, &[EXIF, &upright(notes)].concat())?),
            None => out.extend_from_slice(p.1),
        }
    }
    for p in new.iter().filter(|p| p.0 != 0xE0 && !tells(p)) {
        out.extend_from_slice(p.1);
    }
    out.extend_from_slice(&made[start..]);
    Some(out)
}

struct Notes<'a> {
    all: &'a [u8],
    big: bool,
}

impl<'a> Notes<'a> {
    fn of(all: &'a [u8]) -> Option<Notes<'a>> {
        let big = match all.get(..2)? {
            b"MM" => true,
            b"II" => false,
            _ => return None,
        };
        Some(Notes { all, big })
    }

    fn two(&self, at: usize) -> Option<u16> {
        let b = self.all.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    }

    fn four(&self, at: usize) -> Option<usize> {
        let b = self.all.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) } as usize)
    }

    fn places(&self) -> Option<(Option<usize>, usize)> {
        let list = self.four(4)?;
        let count = usize::from(self.two(list)?);
        let entry = |i: usize| list + 2 + i * 12;
        let turned = (0..count).map(entry).find(|at| self.two(*at) == Some(ORIENTATION)).map(|at| at + 8);
        Some((turned, entry(count)))
    }
}

fn orientation(notes: &[u8]) -> Option<u16> {
    let n = Notes::of(notes)?;
    n.two(n.places()?.0?).filter(|o| (1..=8).contains(o))
}

fn upright(notes: &[u8]) -> Vec<u8> {
    let mut new = notes.to_vec();
    if let Some((big, (turned, second))) = Notes::of(notes).and_then(|n| Some((n.big, n.places()?))) {
        if let Some(place) = turned.and_then(|at| new.get_mut(at..at + 2)) {
            place.copy_from_slice(&if big { UPRIGHT.to_be_bytes() } else { UPRIGHT.to_le_bytes() });
        }
        if let Some(place) = new.get_mut(second..second + 4) {
            place.fill(0);
        }
    }
    new
}

fn only_turned(turned: u16) -> Vec<u8> {
    let mut n = b"MM\0\x2A\0\0\0\x08\0\x01".to_vec();
    n.extend(ORIENTATION.to_be_bytes());
    n.extend([0, 3, 0, 0, 0, 1]);
    n.extend(turned.to_be_bytes());
    n.extend([0; 6]);
    n
}

fn chunks(file: &[u8]) -> Option<Vec<(&[u8; 4], &[u8])>> {
    let mut all = Vec::new();
    let mut at = PNG.len();
    loop {
        let long = u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?) as usize;
        let name: &[u8; 4] = file.get(at + 4..at + 8)?.try_into().ok()?;
        let end = at.checked_add(long)?.checked_add(12)?;
        all.push((name, file.get(at..end)?));
        if name == b"IEND" {
            return Some(all);
        }
        at = end;
    }
}

fn png_part(name: &[u8; 4], inside: &[u8]) -> Vec<u8> {
    let named = [&name[..], inside].concat();
    [&(inside.len() as u32).to_be_bytes()[..], &named, &crc(&named).to_be_bytes()].concat()
}

pub fn crc(bytes: &[u8]) -> u32 {
    let one = |mut c: u32| {
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        c
    };
    let table: Vec<u32> = (0..256).map(one).collect();
    !bytes.iter().fold(!0, |c, b| table[usize::from(c as u8 ^ b)] ^ (c >> 8))
}

fn clean_png(file: &[u8]) -> Option<Vec<u8>> {
    let mut out = PNG.to_vec();
    for (name, whole) in chunks(file)? {
        if DRAWN.contains(&name) || COLOURS.contains(&name) {
            out.extend_from_slice(whole);
        } else if name == b"eXIf" {
            if let Some(t) = orientation(&whole[8..whole.len() - 4]).filter(|t| *t != UPRIGHT) {
                out.extend(png_part(b"eXIf", &only_turned(t)));
            }
        }
    }
    Some(out)
}

fn carry_png(from: &[u8], made: &[u8]) -> Option<Vec<u8>> {
    const WORDS: [&[u8; 4]; 4] = [b"tEXt", b"zTXt", b"iTXt", b"tIME"];
    let (own, new) = (chunks(from)?, chunks(made)?);
    let mut out = PNG.to_vec();
    out.extend_from_slice(new.first()?.1);
    for (name, whole) in &own {
        if COLOURS.contains(name) || WORDS.contains(name) {
            out.extend_from_slice(whole);
        } else if *name == b"eXIf" {
            out.extend(png_part(b"eXIf", &upright(&whole[8..whole.len() - 4])));
        }
    }
    for (_, whole) in new.iter().skip(1).filter(|(name, _)| !COLOURS.contains(name)) {
        out.extend_from_slice(whole);
    }
    Some(out)
}

fn clean_webp(file: &[u8]) -> Option<Vec<u8>> {
    const WITH_EXIF: u8 = 0x08;
    const WITH_XMP: u8 = 0x04;
    let mut out = file[..12].to_vec();
    let mut flags = None;
    let mut at = 12;
    while at + 8 <= file.len() {
        let long = u32::from_le_bytes(file[at + 4..at + 8].try_into().ok()?) as usize;
        let end = at.checked_add(8 + long)?;
        let whole = file.get(at..end)?;
        match &whole[..4] {
            b"XMP " => {}
            b"EXIF" => {
                let notes = &whole[8..];
                if let Some(t) = orientation(notes.strip_prefix(EXIF).unwrap_or(notes)).filter(|t| *t != UPRIGHT) {
                    let small = only_turned(t);
                    out.extend(b"EXIF");
                    out.extend((small.len() as u32).to_le_bytes());
                    out.extend(&small);
                    if let Some(f) = flags {
                        out[f] |= WITH_EXIF;
                    }
                }
            }
            name => {
                if name == b"VP8X" {
                    flags = Some(out.len() + 8);
                }
                out.extend_from_slice(whole);
                if long % 2 == 1 {
                    out.push(0);
                }
                if let Some(f) = flags.filter(|_| name == b"VP8X") {
                    *out.get_mut(f)? &= !(WITH_EXIF | WITH_XMP);
                }
            }
        }
        at = end + long % 2;
    }
    let long = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&long.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(all: &[u8], some: &[u8]) -> bool {
        all.windows(some.len()).any(|w| w == some)
    }

    fn notes(turned: u16) -> Vec<u8> {
        let mut n = b"II\x2A\0\x08\0\0\0\x02\0".to_vec();
        n.extend(ORIENTATION.to_le_bytes());
        n.extend([3, 0, 1, 0, 0, 0]);
        n.extend(turned.to_le_bytes());
        n.extend([0, 0]);
        n.extend([0x25, 0x88, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0]);
        n.extend(38u32.to_le_bytes());
        n.extend(b"GPS-41.0-29.0");
        n
    }

    fn jpeg(turned: u16) -> Vec<u8> {
        let p = |m, w: &[u8]| part(m, w).unwrap();
        let mut f = vec![0xFF, 0xD8];
        f.extend(p(0xE0, b"JFIF\0\x01"));
        f.extend(p(0xE1, &[EXIF, &notes(turned)].concat()));
        f.extend(p(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x>Ayse</x>"));
        f.extend(p(0xE2, &[ICC, b"\x01\x01colours"].concat()));
        f.extend(p(0xE2, b"MPF\0second"));
        f.extend(p(0xED, b"Photoshop 3.0\0city"));
        f.extend(p(0xFE, b"a comment"));
        f.extend(p(0xDB, b"tables"));
        f.extend(p(0xDA, b"scan"));
        f.extend([1, 2, 0xFF, 0x00, 0xFF, 0xD0, 3]);
        f.extend(p(0xC4, &[0xFF, 0xD9, 7]));
        f.extend(p(0xDA, b"scan"));
        f.extend([4, 5, 0xFF, 0xD9]);
        f.extend(b"ftypmp4 a moving picture");
        f
    }

    #[test]
    fn a_photo_no_longer_says_where_it_was_taken() {
        let c = clean(&jpeg(1)).unwrap();
        for gone in [&b"GPS"[..], b"Ayse", b"city", b"a comment", b"MPF", b"moving", b"Exif"] {
            assert!(!has(&c, gone), "{}", String::from_utf8_lossy(gone));
        }
        for kept in [&b"JFIF"[..], b"colours", b"tables", b"scan\x01\x02\xFF\x00\xFF\xD0\x03", &[4, 5, 0xFF, 0xD9]] {
            assert!(has(&c, kept));
        }
        assert!(c.ends_with(&[4, 5, 0xFF, 0xD9]));
        assert_eq!(clean(&c).as_deref(), Some(&c[..]), "nothing more to take out");
    }

    #[test]
    fn a_photo_taken_sideways_stays_the_right_way_up() {
        let c = clean(&jpeg(6)).unwrap();
        assert!(!has(&c, b"GPS"));
        let (all, _) = parts(&c).unwrap();
        assert_eq!(all.iter().find_map(|p| inside(p).strip_prefix(EXIF)).and_then(orientation), Some(6));
    }

    #[test]
    fn a_picture_made_of_a_photo_keeps_its_colours_and_its_day() {
        let made = {
            let mut f = vec![0xFF, 0xD8];
            f.extend(part(0xE0, b"JFIF\0\x01").unwrap());
            f.extend(part(0xDB, b"new tables").unwrap());
            f.extend(part(0xDA, b"scan").unwrap());
            f.extend([9, 0xFF, 0xD9]);
            f
        };
        let c = carry(&jpeg(6), made.clone());
        assert!(has(&c, b"colours") && has(&c, b"GPS-41.0") && has(&c, b"new tables") && !has(&c, b"city"));
        let (all, _) = parts(&c).unwrap();
        let notes = all.iter().find_map(|p| inside(p).strip_prefix(EXIF)).unwrap();
        assert_eq!(orientation(notes), Some(1), "it is upright now");
        let n = Notes::of(notes).unwrap();
        assert_eq!(n.four(n.places().unwrap().1), Some(0), "the small picture isn't");
        assert_eq!(carry(b"BM something", made.clone()), made);
        assert_eq!(carry(&[0xFF, 0xD8, 0xFF], made.clone()), made, "a broken one changes nothing");
    }

    #[test]
    fn png_parts_are_told_apart() {
        assert_eq!(crc(b"IEND"), 0xAE42_6082);
        let png = |parts: &[(&[u8; 4], &[u8])]| [PNG.to_vec(), parts.iter().flat_map(|(n, w)| png_part(n, w)).collect()].concat();
        let own = png(&[(b"IHDR", b"0123456789abc"), (b"iCCP", b"colours"), (b"eXIf", &notes(3)), (b"tEXt", b"Author\0Ayse"), (b"IDAT", b"picture"), (b"IEND", b"")]);
        let c = clean(&[&own[..], b"after the end"].concat()).unwrap();
        assert!(has(&c, b"colours") && has(&c, b"picture") && !has(&c, b"Ayse") && !has(&c, b"GPS") && !has(&c, b"after"));
        assert!(has(&c, &only_turned(3)));
        let made = png(&[(b"IHDR", b"new header 13"), (b"gAMA", b"0000"), (b"IDAT", b"smaller"), (b"IEND", b"")]);
        let k = carry(&own, made);
        assert!(has(&k, b"new header") && has(&k, b"colours") && has(&k, b"Ayse") && has(&k, b"smaller") && !has(&k, b"gAMA"));
        assert_eq!(chunks(&k).unwrap().len(), 6);
    }

    #[test]
    fn webp_parts_are_told_apart() {
        let chunk = |n: &[u8; 4], w: &[u8]| {
            let mut c = [&n[..], &(w.len() as u32).to_le_bytes(), w].concat();
            c.extend(vec![0; w.len() % 2]);
            c
        };
        let body = [chunk(b"VP8X", &[0x2C, 0, 0, 0, 1, 0, 0, 1, 0, 0]), chunk(b"ICCP", b"col"), chunk(b"VP8 ", b"picture"), chunk(b"EXIF", &notes(1)), chunk(b"XMP ", b"Ayse")].concat();
        let file = [&b"RIFF"[..], &(body.len() as u32 + 4).to_le_bytes(), b"WEBP", &body].concat();
        let c = clean(&file).unwrap();
        assert!(has(&c, b"col") && has(&c, b"picture") && !has(&c, b"GPS") && !has(&c, b"Ayse") && !has(&c, b"EXIF"));
        assert_eq!(c[20], 0x20, "and it no longer says that it has them");
        assert_eq!(u32::from_le_bytes(c[4..8].try_into().unwrap()) as usize, c.len() - 8);
    }

    #[test]
    fn broken_and_unknown_files_are_left_alone() {
        assert_eq!(clean(b"GIF89a"), None);
        for whole in [jpeg(1), [PNG, &png_part(b"IHDR", b"x")].concat()] {
            for n in 0..whole.len().min(200) {
                let _ = clean(&whole[..n]);
                let _ = carry(&whole[..n], whole.clone());
            }
        }
        assert_eq!(clean(&jpeg(1)[..30]), None);
        assert_eq!(orientation(b"II\x2A\0\xFF\xFF\xFF\xFF"), None);
    }
}
