use std::cmp::Reverse;

use super::kind::Kind;
use super::tree::{Part, Tree, What};

const LEAST: f64 = 6.0;
const MOST: usize = 60;
const NEST: f64 = 90.0;
const NAME_H: f64 = 24.0;

pub type Box4 = [f64; 4];

pub fn boxes(sizes: &[u64], [mut x, mut y, mut w, mut h]: Box4) -> Vec<Box4> {
    let sum: f64 = sizes.iter().map(|&s| s as f64).sum();
    if sum <= 0.0 || w <= 0.0 || h <= 0.0 {
        return vec![[x, y, 0.0, 0.0]; sizes.len()];
    }
    let scale = w * h / sum;
    let areas: Vec<f64> = sizes.iter().map(|&s| s as f64 * scale).collect();
    let mut out = Vec::with_capacity(sizes.len());
    let mut rest = &areas[..];
    while !rest.is_empty() {
        let side = w.min(h).max(1e-9);
        let (mut n, mut row) = (1, rest[0]);
        while n < rest.len() && worst(rest[0], rest[n], row + rest[n], side) <= worst(rest[0], rest[n - 1], row, side) {
            row += rest[n];
            n += 1;
        }
        let deep = row / side;
        let mut at = 0.0;
        for area in &rest[..n] {
            let long = if deep > 0.0 { area / deep } else { 0.0 };
            out.push(if w >= h { [x, y + at, deep, long] } else { [x + at, y, long, deep] });
            at += long;
        }
        if w >= h {
            x += deep;
            w = (w - deep).max(0.0);
        } else {
            y += deep;
            h = (h - deep).max(0.0);
        }
        rest = &rest[n..];
    }
    out
}

fn worst(most: f64, least: f64, row: f64, side: f64) -> f64 {
    let (side, row) = (side * side, row * row);
    if row <= 0.0 { f64::MAX } else { (side * most / row).max(if least > 0.0 { row / (side * least) } else { f64::MAX }) }
}

#[derive(Debug)]
pub struct Tile {
    pub at: Box4,
    pub what: What,
    pub size: u64,
    pub kind: Kind,
    pub holds: bool,
}

pub fn tiles(t: &Tree, parts: &[Part], [x, y, w, h]: Box4) -> Vec<Tile> {
    let lay = |mut parts: Vec<Part>, room: Box4| -> Vec<(Part, Box4)> {
        parts.sort_by_key(|p| Reverse(p.size));
        let sizes: Vec<u64> = parts.iter().map(|p| p.size).collect();
        parts.into_iter().zip(boxes(&sizes, room)).filter(|(_, b)| b[2] >= LEAST && b[3] >= LEAST).collect()
    };
    let kinds = |laid: &[(Part, Box4)]| t.kinds_of(&laid.iter().map(|(p, _)| *p).collect::<Vec<_>>());
    let tile = |((part, at), kind): ((Part, Box4), Kind), holds: bool| Tile { at, what: part.what, size: part.size, kind, holds };

    let outer = lay(parts.to_vec(), [x + 3.0, y + 3.0, w - 6.0, h - 6.0]);
    let large = |(p, b): &(Part, Box4)| if let What::Dir(d) = p.what { (b[2] >= NEST && b[3] >= NEST).then_some(d) } else { None };
    let mut inside = t.parts(&outer.iter().filter_map(large).collect::<Vec<_>>(), MOST).into_iter();
    let (mut out, mut held) = (Vec::new(), Vec::new());
    for (one, kind) in outer.iter().copied().zip(kinds(&outer)) {
        let own = large(&one).and_then(|_| inside.next()).unwrap_or_default();
        let holds = own.iter().any(|p| p.what != What::Rest);
        out.push(tile((one, kind), holds));
        if holds {
            let b = one.1;
            held.extend(lay(own, [b[0] + 2.0, b[1] + NAME_H, b[2] - 4.0, b[3] - NAME_H - 2.0]));
        }
    }
    let of = kinds(&held);
    out.extend(held.into_iter().zip(of).map(|one| tile(one, false)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boxes_fill_the_room_by_their_shares_and_none_covers_another() {
        let sizes: [&[u64]; 6] = [&[1], &[6, 6, 4, 3, 2, 2, 1], &[372, 214, 58, 41, 23, 18, 16], &[1 << 40, 1 << 20, 1], &[5; 40], &[9, 0, 0]];
        for sizes in sizes {
            for room in [[0.0, 0.0, 560.0, 544.0], [10.0, 20.0, 900.0, 60.0], [3.0, 3.0, 40.0, 700.0]] {
                let all = boxes(sizes, room);
                assert_eq!(all.len(), sizes.len());
                let (area, sum) = (room[2] * room[3], sizes.iter().sum::<u64>() as f64);
                for (i, (b, s)) in all.iter().zip(sizes).enumerate() {
                    assert!((b[2] * b[3] - *s as f64 / sum * area).abs() < area * 1e-6, "{sizes:?} {b:?}");
                    assert!(b[0] >= room[0] - 1e-6 && b[1] >= room[1] - 1e-6 && b[0] + b[2] <= room[0] + room[2] + 1e-6 && b[1] + b[3] <= room[1] + room[3] + 1e-6, "{sizes:?} {b:?}");
                    for o in &all[..i] {
                        let over = |a: usize| (b[a] + b[a + 2]).min(o[a] + o[a + 2]) - b[a].max(o[a]);
                        assert!(over(0) < 1e-6 || over(1) < 1e-6, "{sizes:?}: {b:?} covers {o:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_large_folder_shows_its_own_in_its_box() {
        use super::super::tree::ALL;
        let mut t = Tree::new();
        let disk = t.dir(ALL, "D:");
        let (films, old) = (t.dir(disk, "Films"), t.dir(disk, "Old"));
        for (dir, name, size) in [(films, "a.mkv", 60 << 20), (films, "b.mkv", 20 << 20), (old, "", 19 << 20), (old, "c.zip", 1 << 20)] {
            t.file(dir, name, size, 0);
            t.grow(dir, size);
        }
        let all = tiles(&t, &t.parts(&[disk], 9)[0], [0.0, 0.0, 500.0, 400.0]);
        let holds: Vec<What> = all.iter().filter(|b| b.holds).map(|b| b.what).collect();
        assert_eq!(holds, [What::Dir(films), What::Dir(old)]);
        assert_eq!(all[0].kind, Kind::Video);
        for b in all.iter().filter(|b| matches!(b.what, What::File(f) if t.a_file(f).unwrap().dir == films)) {
            let of = &all[0].at;
            assert!(b.at[0] >= of[0] && b.at[1] >= of[1] + NAME_H - 1e-6 && b.at[0] + b.at[2] <= of[0] + of[2] + 1e-6 && b.at[1] + b.at[3] <= of[1] + of[3] + 1e-6, "{b:?}");
        }
        assert!(tiles(&t, &[], [0.0, 0.0, 9.0, 9.0]).is_empty());
    }

    #[test]
    fn like_sizes_become_like_squares() {
        for b in boxes(&[4; 9], [0.0, 0.0, 300.0, 300.0]) {
            assert!((0.5..=2.0).contains(&(b[2] / b[3])), "{b:?}");
        }
        assert!(boxes(&[], [0.0, 0.0, 9.0, 9.0]).is_empty());
        assert_eq!(boxes(&[0, 0], [1.0, 2.0, 9.0, 9.0]), [[1.0, 2.0, 0.0, 0.0]; 2]);
    }
}
