use std::time::{Duration, Instant};

const ODD: [&[u8]; 24] = [
    b"\0", b"\xFF\xFF\xFF\xFF", b"\xFF\xFF\xFF\x7F", b"\xC4\x9F", b"\xE2\x80\xAE", b"\xF0\x9F\x98\x80", b"-1", b"0", b"99999999999999999999", b"-9223372036854775808", b"1e999", b"NaN", b"\r\n", b"\r\n ", b":", b";", b"=",
    b"\"", b"\\", b"{", b"[[[[[[[[", b"COUNT=0", b"INTERVAL=0;FREQ=SECONDLY", b"00000000T000000Z",
];

pub fn each(sample: &[u8], n: u32, mut f: impl FnMut(&[u8])) {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |most: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % most.max(1) as u64) as usize
    };
    for _ in 0..n {
        let mut b = sample.to_vec();
        for _ in 0..=below(4) {
            let (at, to) = (below(b.len() + 1), below(b.len() + 1));
            let part = at.min(to)..at.max(to).min(at.min(to) + 200);
            match below(7) {
                0 => b.truncate(at),
                1 if at < b.len() => b[at] = below(256) as u8,
                2 => drop(b.splice(at..at, ODD[below(ODD.len())].iter().copied())),
                3 => drop(b.drain(part)),
                4 => {
                    let again = b[part].repeat(1 + below(3));
                    b.splice(at..at, again);
                }
                5 if at + 4 <= b.len() => b[at..at + 4].copy_from_slice(&[[0u8; 4], [0xFF; 4], [0xFF, 0xFF, 0xFF, 0x7F], [1, 0, 0, 0x80]][below(4)]),
                _ => {
                    let digits: Vec<usize> = (0..b.len()).filter(|i| b[*i].is_ascii_digit()).collect();
                    if let Some(i) = digits.get(below(digits.len())) {
                        b.splice(*i..=*i, ODD[6 + below(6)].iter().copied());
                    }
                }
            }
        }
        let begun = Instant::now();
        f(&b);
        assert!(begun.elapsed() < Duration::from_secs(4), "{:?} for {:?}", begun.elapsed(), String::from_utf8_lossy(&b));
    }
}

pub fn text(sample: &str, n: u32, mut f: impl FnMut(&str)) {
    each(sample.as_bytes(), n, |b| f(&String::from_utf8_lossy(b)));
}

#[allow(dead_code, reason = "one edition has nothing to try it on")]
pub fn json(sample: &str, n: u32, mut f: impl FnMut(&serde_json::Value)) {
    let mut read = 0;
    text(sample, n, |t| {
        if let Ok(v) = serde_json::from_str(t) {
            read += 1;
            f(&v);
        }
    });
    assert!(read > n / 50, "only {read} of {n} were JSON still");
}
