use std::collections::HashMap;

use crate::tools::marks::crc;

type Colour = [u8; 4];

const MOST: usize = 256;
const COUNTED: usize = 1 << 16;
const KEPT: usize = 96;
const COVERS: f32 = 0.002;

fn straight(p: &[u8]) -> Colour {
    match p[3] {
        0 => [0; 4],
        255 => [p[2], p[1], p[0], 255],
        a => {
            let up = |v: u8| ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
            [up(p[2]), up(p[1]), up(p[0]), a]
        }
    }
}

fn bin(c: Colour) -> usize {
    (usize::from(c[0] >> 3) << 14) | (usize::from(c[1] >> 3) << 9) | (usize::from(c[2] >> 3) << 4) | usize::from(c[3] >> 4)
}

const BINS: usize = 1 << 19;

#[derive(Clone, Copy)]
struct Spot {
    at: [f32; 4],
    count: f32,
}

struct Group {
    spots: Vec<Spot>,
    apart: f32,
    along: usize,
    mean: [f32; 4],
}

impl Group {
    fn new(spots: Vec<Spot>) -> Group {
        let all: f32 = spots.iter().map(|s| s.count).sum::<f32>().max(1.0);
        let mean = [0, 1, 2, 3].map(|i| spots.iter().map(|s| s.at[i] * s.count).sum::<f32>() / all);
        let far = [0, 1, 2, 3].map(|i| spots.iter().map(|s| (s.at[i] - mean[i]).powi(2) * s.count).sum::<f32>());
        let along = (0..4).max_by(|a, b| far[*a].total_cmp(&far[*b])).unwrap_or(0);
        Group { spots, apart: far.iter().sum(), along, mean }
    }

    fn halves(self) -> (Group, Group) {
        let (i, middle) = (self.along, self.mean[self.along]);
        let (low, high) = self.spots.into_iter().partition(|s: &Spot| s.at[i] <= middle);
        (Group::new(low), Group::new(high))
    }
}

fn choose(px: &[u8]) -> (Vec<Colour>, bool) {
    let mut counted: HashMap<Colour, u32> = HashMap::new();
    let mut sums = vec![([0u64; 4], 0u32); BINS];
    let mut every = true;
    for p in px.chunks_exact(4) {
        let c = straight(p);
        if let Some(n) = counted.get_mut(&c) {
            *n += 1;
        } else if counted.len() < COUNTED {
            counted.insert(c, 1);
        } else {
            every = false;
        }
        let (sum, n) = &mut sums[bin(c)];
        for i in 0..4 {
            sum[i] += u64::from(c[i]);
        }
        *n += 1;
    }
    if every && counted.len() <= MOST {
        let mut all: Vec<Colour> = counted.into_keys().collect();
        all.sort_by_key(|c| (c[3], *c));
        return (all, true);
    }
    let whole = (px.len() / 4) as f32;
    let mut often: Vec<(Colour, u32)> = counted.into_iter().filter(|(c, n)| c[3] == 0 || *n as f32 >= whole * COVERS).collect();
    often.sort_by_key(|(c, n)| (c[3] != 0, std::cmp::Reverse(*n)));
    let mut out: Vec<Colour> = often.into_iter().take(KEPT).map(|(c, _)| c).collect();
    let spots = sums.iter().filter(|(_, n)| *n > 0).map(|(sum, n)| Spot { at: sum.map(|v| v as f32 / *n as f32), count: *n as f32 });
    let near = |s: &Spot| out.iter().any(|c| (0..4).all(|i| (s.at[i] - f32::from(c[i])).abs() < 1.5));
    let mut groups = vec![Group::new(spots.filter(|s| !near(s)).collect())];
    while groups.len() + out.len() < MOST {
        let Some(widest) = (0..groups.len()).max_by(|a, b| groups[*a].apart.total_cmp(&groups[*b].apart)) else { break };
        if groups[widest].apart < 1.0 || groups[widest].spots.len() < 2 {
            break;
        }
        let (low, high) = groups.swap_remove(widest).halves();
        groups.extend([low, high].into_iter().filter(|g| !g.spots.is_empty()));
    }
    out.extend(groups.iter().filter(|g| !g.spots.is_empty()).map(|g| g.mean.map(|v| v.round() as u8)));
    out.sort_by_key(|c| (c[3], *c));
    out.dedup();
    (out, false)
}

fn nearest(all: &[Colour], c: [f32; 4]) -> u8 {
    let far = |o: &Colour| {
        let d = |i: usize| (f32::from(o[i]) - c[i]).powi(2);
        d(0) * 0.9 + d(1) * 1.4 + d(2) * 0.7 + d(3) * 1.5
    };
    (0..all.len()).min_by(|a, b| far(&all[*a]).total_cmp(&far(&all[*b]))).unwrap_or(0) as u8
}

fn spread(w: usize, px: &[u8], all: &[Colour]) -> Vec<u8> {
    const PASSED_ON: f32 = 0.85;
    let mut found: Vec<u16> = vec![u16::MAX; BINS];
    let exact: HashMap<Colour, u8> = all.iter().enumerate().map(|(i, c)| (*c, i as u8)).collect();
    let mut out = Vec::with_capacity(px.len() / 4);
    let mut now = vec![[0.0f32; 4]; w + 2];
    let mut next = now.clone();
    for row in px.chunks_exact(w * 4) {
        next.fill([0.0; 4]);
        for (x, p) in row.chunks_exact(4).enumerate() {
            let c = straight(p);
            let off = now[x + 1];
            if let Some(i) = exact.get(&c).filter(|_| c[3] == 0 || off.iter().all(|v| v.abs() < 4.0)) {
                out.push(*i);
                continue;
            }
            let want = [0, 1, 2, 3].map(|i| (f32::from(c[i]) + off[i]).clamp(0.0, 255.0));
            let place = &mut found[bin(want.map(|v| v as u8))];
            if *place == u16::MAX {
                *place = u16::from(nearest(all, want));
            }
            let got = all[usize::from(*place)];
            out.push(*place as u8);
            for i in 0..4 {
                let rest = (want[i] - f32::from(got[i])) * PASSED_ON / 16.0;
                now[x + 2][i] += rest * 7.0;
                next[x][i] += rest * 3.0;
                next[x + 1][i] += rest * 5.0;
                next[x + 2][i] += rest;
            }
        }
        std::mem::swap(&mut now, &mut next);
    }
    out
}

fn part(out: &mut Vec<u8>, name: &[u8; 4], inside: &[u8]) {
    out.extend((inside.len() as u32).to_be_bytes());
    let from = out.len();
    out.extend_from_slice(name);
    out.extend_from_slice(inside);
    let sum = crc(&out[from..]);
    out.extend(sum.to_be_bytes());
}

pub fn png(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let (all, every) = choose(px);
    let points = if every {
        let of: HashMap<Colour, u8> = all.iter().enumerate().map(|(i, c)| (*c, i as u8)).collect();
        px.chunks_exact(4).map(|p| of.get(&straight(p)).copied().unwrap_or(0)).collect()
    } else {
        spread(w as usize, px, &all)
    };
    let bits: usize = match all.len() {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    };
    let mut rows = Vec::with_capacity((w as usize * bits / 8 + 2) * h as usize);
    for row in points.chunks_exact((w as usize).max(1)) {
        rows.push(0);
        rows.extend(row.chunks(8 / bits).map(|some| some.iter().enumerate().fold(0u8, |b, (i, v)| b | v << (8 - bits * (i + 1)))));
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    part(&mut out, b"IHDR", &[&w.to_be_bytes()[..], &h.to_be_bytes(), &[bits as u8, 3, 0, 0, 0]].concat());
    part(&mut out, b"PLTE", &all.iter().flat_map(|c| [c[0], c[1], c[2]]).collect::<Vec<_>>());
    let clear: Vec<u8> = all.iter().take_while(|c| c[3] < 255).map(|c| c[3]).collect();
    if !clear.is_empty() {
        part(&mut out, b"tRNS", &clear);
    }
    part(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&rows, 9));
    part(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::image::decode_pixels;

    fn com() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
    }

    #[test]
    fn few_colours_stay_exactly_as_they_are() {
        com();
        let three = [[0u8, 0, 0, 0], [10, 20, 30, 255], [200, 100, 50, 255]];
        let px: Vec<u8> = (0..5 * 7).flat_map(|i| three[i % 3]).collect();
        let file = png(5, 7, &px);
        assert_eq!(file[24], 2, "bits a point");
        assert_eq!(decode_pixels(&file, 100).unwrap(), (5, 7, px));
        let two: Vec<u8> = (0..9 * 2).flat_map(|i| three[1 + i % 2]).collect();
        assert_eq!(decode_pixels(&png(9, 2, &two), 100).unwrap(), (9, 2, two));
    }

    #[test]
    fn many_colours_become_near_ones() {
        com();
        let (w, h) = (128u32, 96u32);
        let bar = [0x22, 0x33, 0x44, 0xFF];
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| if y < 16 { bar } else { [(x * 2) as u8, (y * 2) as u8, (x + y) as u8, 255] })).collect();
        let file = png(w, h, &px);
        assert!(file.len() < px.len() / 3, "{}", file.len());
        let (_, _, back) = decode_pixels(&file, 200).unwrap();
        assert_eq!(back[..(w * 16 * 4) as usize], px[..(w * 16 * 4) as usize], "even parts stay even");
        let far = |i: usize| i32::from(px[i]).abs_diff(i32::from(back[i]));
        let mean = (0..px.len()).map(far).sum::<u32>() as f32 / px.len() as f32;
        assert!(mean < 6.0, "{mean}");
    }

    #[test]
    fn see_through_edges_stay_soft() {
        com();
        let (w, h) = (64u32, 64u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| { let a = (i % w * 4) as u8; [(u32::from(a) * (i / w) / 64) as u8, 0, a / 2, a] }).collect();
        let (_, _, back) = decode_pixels(&png(w, h, &px), 200).unwrap();
        assert!((0..px.len() / 4).all(|i| px[i * 4 + 3].abs_diff(back[i * 4 + 3]) < 40));
        assert_eq!(back[3], 0);
    }
}
