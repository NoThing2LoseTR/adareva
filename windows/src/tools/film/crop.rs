use super::plan::ALL_OF_IT;

pub type Part = [f64; 4];

const LEAST: f64 = 0.04;

pub const SHAPES: [(&str, f64); 5] = [("", 0.0), ("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("1:1", 1.0), ("4:5", 0.8)];

fn within(v: f64, least: f64, most: f64) -> f64 {
    v.min(most.max(least)).max(least)
}

pub fn is_all(p: Part) -> bool {
    p[0] <= 0.0005 && p[1] <= 0.0005 && p[2] >= 0.999 && p[3] >= 0.999
}

pub fn fitting(shape: f64, size: (u32, u32), p: Part) -> Part {
    if shape <= 0.0 {
        return ALL_OF_IT;
    }
    let k = shape * f64::from(size.1.max(1)) / f64::from(size.0.max(1));
    let (w, h) = (k.min(1.0), (1.0 / k).min(1.0));
    let (cx, cy) = (p[0] + p[2] / 2.0, p[1] + p[3] / 2.0);
    [within(cx - w / 2.0, 0.0, 1.0 - w), within(cy - h / 2.0, 0.0, 1.0 - h), w, h]
}

pub fn moved(p: Part, dx: f64, dy: f64) -> Part {
    [within(p[0] + dx, 0.0, 1.0 - p[2]), within(p[1] + dy, 0.0, 1.0 - p[3]), p[2], p[3]]
}

pub fn dragged(p: Part, (x, y): (i8, i8), to: (f64, f64), k: f64) -> Part {
    let (mut l, mut t, mut r, mut b) = (p[0], p[1], p[0] + p[2], p[1] + p[3]);
    match x {
        ..0 => l = within(to.0, 0.0, r - LEAST),
        1.. => r = within(to.0, l + LEAST, 1.0),
        0 => {}
    }
    match y {
        ..0 => t = within(to.1, 0.0, b - LEAST),
        1.. => b = within(to.1, t + LEAST, 1.0),
        0 => {}
    }
    if k <= 0.0 {
        return [l, t, r - l, b - t];
    }
    let (mut w, h) = (r - l, b - t);
    if x != 0 && y != 0 {
        w = w.max(h * k);
    } else if y != 0 {
        w = h * k;
    }
    let (cx, cy) = (p[0] + p[2] / 2.0, p[1] + p[3] / 2.0);
    let wide = match x {
        ..0 => r,
        1.. => 1.0 - l,
        0 => 2.0 * cx.min(1.0 - cx),
    };
    let high = match y {
        ..0 => b,
        1.. => 1.0 - t,
        0 => 2.0 * cy.min(1.0 - cy),
    };
    let most = wide.min(high * k);
    w = w.min(most).max((LEAST * k.max(1.0)).min(most));
    let h = w / k;
    let at = |side: i8, from: f64, until: f64, mid: f64, long: f64| match side {
        ..0 => until - long,
        1.. => from,
        0 => mid - long / 2.0,
    };
    [at(x, l, r, cx, w), at(y, t, b, cy, h), w, h]
}

pub fn turned(p: Part, right: bool) -> Part {
    if right { [1.0 - p[1] - p[3], p[0], p[3], p[2]] } else { [p[1], 1.0 - p[0] - p[2], p[3], p[2]] }
}

pub fn mirrored(p: Part) -> Part {
    [1.0 - p[0] - p[2], p[1], p[2], p[3]]
}

pub fn moment(s: f64) -> String {
    let t = (s * 10.0).round().max(0.0) as u64;
    let (hours, minutes, seconds) = (t / 36_000, t / 600 % 60, t / 10 % 60);
    let head = if hours > 0 { format!("{hours}:{minutes:02}") } else { minutes.to_string() };
    let last = crate::i18n::decimal((t % 10) as f64 / 10.0, 1);
    format!("{head}:{seconds:02}{}", &last[1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Part, b: Part) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9), "{a:?} is not {b:?}");
    }

    #[test]
    fn a_shape_takes_all_it_can_around_the_middle_of_what_stayed() {
        near(fitting(0.0, (1920, 1080), [0.2, 0.2, 0.5, 0.5]), ALL_OF_IT);
        near(fitting(1.0, (1920, 1080), ALL_OF_IT), [0.21875, 0.0, 0.5625, 1.0]);
        near(fitting(1.0, (1920, 1080), [0.8, 0.0, 0.2, 1.0]), [0.4375, 0.0, 0.5625, 1.0]);
        near(fitting(16.0 / 9.0, (1080, 1920), ALL_OF_IT), [0.0, 0.341796875, 1.0, 0.31640625]);
        assert!(is_all(fitting(16.0 / 9.0, (3840, 2160), ALL_OF_IT)) && !is_all([0.1, 0.0, 0.9, 1.0]));
    }

    #[test]
    fn it_is_dragged_by_its_edges_and_corners_and_never_out_of_the_picture() {
        let p = [0.2, 0.2, 0.6, 0.6];
        near(moved(p, 0.5, -0.5), [0.4, 0.0, 0.6, 0.6]);
        near(dragged(p, (-1, 0), (0.4, 0.9), 0.0), [0.4, 0.2, 0.4, 0.6]);
        near(dragged(p, (1, 1), (2.0, 0.5), 0.0), [0.2, 0.2, 0.8, 0.3]);
        near(dragged(p, (0, -1), (0.0, 0.79), 0.0), [0.2, 0.76, 0.6, 0.04]);
        let q = dragged(p, (1, 1), (0.5, 0.4), 1.0);
        near(q, [0.2, 0.2, 0.3, 0.3]);
        near(dragged(p, (1, 0), (0.6, 0.0), 1.0), [0.2, 0.3, 0.4, 0.4]);
        for way in [(-1, -1), (1, -1), (-1, 0), (0, 1), (1, 1)] {
            for to in [(-3.0, -3.0), (3.0, 3.0), (0.5, 0.5), (3.0, -3.0)] {
                for k in [0.0, 0.3, 1.0, 2.5] {
                    let q = dragged(p, way, to, k);
                    assert!(q[0] >= -1e-9 && q[1] >= -1e-9 && q[0] + q[2] <= 1.0 + 1e-9 && q[1] + q[3] <= 1.0 + 1e-9 && q[2] > 0.0 && q[3] > 0.0, "{way:?} {to:?} {k}: {q:?}");
                    assert!(k == 0.0 || (q[2] / q[3] - k).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn turning_and_mirroring_take_the_part_along() {
        let p = [0.1, 0.2, 0.3, 0.4];
        near(turned(p, true), [0.4, 0.1, 0.4, 0.3]);
        near(turned(turned(p, true), false), p);
        near((0..4).fold(p, |p, _| turned(p, true)), p);
        near(mirrored(p), [0.6, 0.2, 0.3, 0.4]);
        near(mirrored(mirrored(p)), p);
    }

    #[test]
    fn moments_are_told_to_the_tenth() {
        assert_eq!([0.0, 62.44, 3_661.96, -1.0].map(moment), ["0:00.0", "1:02.4", "1:01:02.0", "0:00.0"]);
    }
}
