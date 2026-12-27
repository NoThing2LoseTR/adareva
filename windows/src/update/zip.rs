use miniz_oxide::inflate::decompress_to_vec_with_limit;

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    b.get(at..at + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    b.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

pub fn program(zip: Vec<u8>, most: usize) -> Option<Vec<u8>> {
    if zip.starts_with(b"MZ") {
        return Some(zip);
    }
    let end = zip.len().checked_sub(22)?;
    let mark = (end.saturating_sub(usize::from(u16::MAX))..=end).rev().find(|&i| zip[i..].starts_with(b"PK\x05\x06"))?;
    let (count, mut at) = (u16_at(&zip, mark + 10)?, u32_at(&zip, mark + 16)?);
    for _ in 0..count {
        if !zip.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (method, packed, size) = (u16_at(&zip, at + 10)?, u32_at(&zip, at + 20)?, u32_at(&zip, at + 24)?);
        let (name, extra, note, header) = (u16_at(&zip, at + 28)?, u16_at(&zip, at + 30)?, u16_at(&zip, at + 32)?, u32_at(&zip, at + 42)?);
        let is_program = zip.get(at + 46..at + 46 + name)?.to_ascii_lowercase().ends_with(b".exe");
        if is_program && size <= most {
            let from = header + 30 + u16_at(&zip, header + 26)? + u16_at(&zip, header + 28)?;
            let data = zip.get(from..from.checked_add(packed)?)?;
            let out = match method {
                0 => data.to_vec(),
                8 => decompress_to_vec_with_limit(data, size).ok()?,
                _ => return None,
            };
            return (out.len() == size && out.starts_with(b"MZ")).then_some(out);
        }
        at += 46 + name + extra + note;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());
        for (name, data, deflate) in files {
            let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 9) } else { data.to_vec() };
            let at = out.len() as u32;
            let mut sizes = Vec::new();
            for n in [0u32, packed.len() as u32, data.len() as u32] {
                sizes.extend(n.to_le_bytes());
            }
            let method = if *deflate { 8u16 } else { 0 }.to_le_bytes();
            out.extend([&b"PK\x03\x04\x14\0\0\0"[..], &method, &[0; 4], &sizes, &(name.len() as u16).to_le_bytes(), &[0; 2], name.as_bytes(), &packed].concat());
            list.extend([&b"PK\x01\x02\x1e\x03\x14\0\0\0"[..], &method, &[0; 4], &sizes, &(name.len() as u16).to_le_bytes(), &[0; 12], &at.to_le_bytes(), name.as_bytes()].concat());
        }
        let (at, n) = (out.len() as u32, (files.len() as u16).to_le_bytes());
        out.extend(&list);
        out.extend([&b"PK\x05\x06\0\0\0\0"[..], &n, &n, &(list.len() as u32).to_le_bytes(), &at.to_le_bytes(), &[0; 2]].concat());
        out
    }

    #[test]
    fn the_program_comes_out_as_it_went_in() {
        let setup = [&b"MZ"[..], &[7; 5000], b"end"].concat();
        for deflate in [false, true] {
            let z = zip(&[("LICENSE.txt", b"MIT", true), ("App-Setup-1.0.EXE", &setup, deflate)]);
            assert_eq!(program(z, 1 << 20).as_deref(), Some(&setup[..]));
        }
        assert_eq!(program(setup.clone(), 10).as_deref(), Some(&setup[..]), "a setup as it is");
    }

    #[test]
    fn what_isnt_whole_is_refused() {
        let z = zip(&[("a.exe", b"MZ and more", true)]);
        assert_eq!(program(z.clone(), 4), None, "too large");
        assert_eq!(program(z[..z.len() - 30].to_vec(), 1 << 20), None);
        assert_eq!(program(zip(&[("a.txt", b"MZ", true)]), 1 << 20), None);
        assert_eq!(program(zip(&[("a.exe", b"text", true)]), 1 << 20), None);
        for n in 0..z.len() {
            let _ = program(z[..n].to_vec(), 1 << 20);
            let mut bent = z.clone();
            bent[n] ^= 0xFF;
            let _ = program(bent, 1 << 20);
        }
    }
}
