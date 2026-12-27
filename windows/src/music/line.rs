use windows::Foundation::Numerics::Vector2;

use super::ear::Sound;
use crate::config::{MusicLine, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;

const BEATS: usize = 6;
const REST: f32 = 0.18;
const MAX_DT: f32 = 0.05;

#[derive(Clone, Debug, Default)]
pub struct Motion {
    at: Option<u64>,
    share: f32,
    phase: f32,
    was: f32,
    beats: [Option<f32>; BEATS],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Moment {
    pub sound: Sound,
    pub share: f32,
    pub phase: f32,
    beats: [Option<f32>; BEATS],
}

impl Motion {
    pub fn going() -> Motion {
        Motion { share: 1.0, ..Motion::default() }
    }

    pub fn step(&mut self, now: u64, playing: bool, sound: Sound) -> Moment {
        let dt = self.at.map_or(0.0, |at| now.saturating_sub(at) as f32 / 1000.0);
        self.at = Some(now);
        let near = dt.min(MAX_DT);
        let to = if playing { 1.0 } else { 0.0 };
        self.share += (to - self.share) * (1.0 - (-near / REST).exp());
        if (self.share - to).abs() < 0.004 {
            self.share = to;
        }
        self.phase = (self.phase + near * self.share * (3.6 + 4.0 * sound.loud)) % (std::f32::consts::TAU * 1000.0);
        for b in &mut self.beats {
            *b = b.map(|age| age + dt).filter(|age| *age < 4.0);
        }
        if playing && sound.beat > self.was + 0.3 {
            self.beats.rotate_right(1);
            self.beats[0] = Some(0.0);
        }
        self.was = sound.beat;
        Moment { sound: sound.eased(self.share), share: self.share, phase: self.phase, beats: self.beats }
    }

    pub fn settling(&self, playing: bool) -> bool {
        !playing && self.share > 0.0
    }

    pub fn forget_time(&mut self) {
        self.at = None;
    }
}

impl Moment {
    pub fn sample() -> Moment {
        Moment { sound: Sound::made_up(2_050), share: 1.0, phase: 1.0, beats: [Some(0.12), Some(0.62), Some(1.12), None, None, None] }
    }
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

fn mix(a: Rgba, b: Rgba, k: f32) -> Rgba {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k.clamp(0.0, 1.0)).round() as u8;
    Rgba(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2), m(a.3, b.3))
}

pub fn seed(title: &str, artist: &str) -> u32 {
    title.bytes().chain([0]).chain(artist.bytes()).fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn shape(i: usize, seed: u32) -> f32 {
    let turn = |n: u32| f32::from(((seed >> n) & 0xFF) as u8) / 255.0 * std::f32::consts::TAU;
    let i = i as f32;
    ((i * 0.37 + turn(0)).sin() * (i * 0.113 + turn(8)).sin()).abs() * (0.65 + 0.35 * (i * 1.9 + turn(16)).sin())
}

fn bell(x: f32) -> f32 {
    (-x * x).exp()
}

fn heart(x: f32) -> f32 {
    bell((x + 0.1) * 3.2) - 0.32 * bell((x - 0.95) * 2.4) - 0.2 * bell((x + 1.05) * 2.8) + 0.16 * bell((x + 2.6) * 1.3)
}

pub struct Look {
    pub line: MusicLine,
    pub played: f32,
    pub seed: u32,
    pub accent: Rgba,
    pub held: bool,
}

pub fn draw(p: &mut Painter, r: RectF, look: &Look, m: &Moment) {
    let text = p.theme.text;
    let rest = Rgba(text.0, text.1, text.2, 0x33);
    let a = look.accent;
    let accent = Rgba(a.0, a.1, a.2, (0xA8 as f32 + 0x57 as f32 * m.share).round() as u8);
    let played = look.played.clamp(0.0, 1.0);
    let to = r.x + r.w * played;
    let mid = r.y + r.h / 2.0;
    let d = Draw { r, mid, to, played, rest, accent, m };
    match look.line {
        MusicLine::Bars => d.bars(p, look.seed),
        MusicLine::Wave => d.wave(p),
        MusicLine::Equaliser => d.equaliser(p),
        MusicLine::Ribbon => d.ribbon(p),
        MusicLine::Pulse => d.pulse(p),
        MusicLine::Dots => d.dots(p),
        MusicLine::Plain => d.plain(p),
    }
    if look.held && !matches!(look.line, MusicLine::Wave | MusicLine::Pulse | MusicLine::Plain) {
        p.round_rect(RectF { x: to - 1.5, y: r.y + 1.0, w: 3.0, h: r.h - 2.0 }, 1.5, text);
    }
}

struct Draw<'a> {
    r: RectF,
    mid: f32,
    to: f32,
    played: f32,
    rest: Rgba,
    accent: Rgba,
    m: &'a Moment,
}

impl Draw<'_> {
    fn colour(&self, x: f32, w: f32) -> Rgba {
        mix(self.rest, self.accent, (self.to - x) / w.max(0.1))
    }

    fn row(&self, pitch: f32, w: f32) -> impl Iterator<Item = (usize, f32, f32)> + use<> {
        let n = (((self.r.w - w) / pitch).round() as usize).max(1);
        let (x0, step) = (self.r.x, (self.r.w - w) / n as f32);
        (0..=n).map(move |i| (i, x0 + i as f32 * step, i as f32 / n as f32))
    }

    fn bars(&self, p: &mut Painter, seed: u32) {
        const W: f32 = 3.4;
        let (m, most) = (self.m, self.r.h);
        for (i, x, u) in self.row(6.85, W) {
            let away = u - self.played;
            let band = m.sound.at((away.abs() * 1.7).min(1.0));
            let jump = 1.6 * band + m.sound.beat * (0.14 + 0.5 * bell(away * 9.0)) - 0.66 * m.share;
            let h = ((4.5 + 21.0 * shape(i, seed)) * (1.0 + jump)).clamp(W, most);
            p.round_rect(RectF { x, y: self.mid - h / 2.0, w: W, h }, W / 2.0, self.colour(x, W));
        }
    }

    fn equaliser(&self, p: &mut Painter) {
        const W: f32 = 5.0;
        let floor = self.mid + (self.r.h / 2.0).min(17.0);
        let most = floor - self.r.y;
        for (_, x, u) in self.row(8.2, W) {
            let h = (3.0 + (most - 3.0) * 1.12 * self.m.sound.at(u).powf(1.3)).clamp(3.0, most);
            p.round_rect(RectF { x, y: floor - h, w: W, h }, 1.8, self.colour(x, W));
        }
    }

    fn wave(&self, p: &mut Painter) {
        const GAP: f32 = 6.0;
        let (x0, x1) = (self.r.x + 1.5, self.r.x + self.r.w - 1.5);
        let to = x0 + (x1 - x0) * self.played;
        let s = &self.m.sound;
        if to - GAP > x0 {
            let amp = (self.m.share * 2.6 + 7.0 * s.loud + 2.4 * s.beat).min(self.r.h / 2.0 - 2.0);
            if amp > 0.1 {
                let pts = crate::ui::curves::wave_points(x0, to - GAP, self.mid, amp, 21.0, self.m.phase * 1.25, 14.0);
                p.stroke(&pts, 3.0, self.accent);
            } else {
                p.stroke(&[v(x0, self.mid), v(to - GAP, self.mid)], 3.0, self.accent);
            }
        }
        self.track(p, to + GAP, x1);
        self.pill(p, to);
    }

    fn ribbon(&self, p: &mut Painter) {
        const STEP: f32 = 3.0;
        let (m, half) = (self.m, self.r.h / 2.0 - 0.5);
        let n = (self.r.w / STEP).ceil() as usize;
        let edge = |u: f32, k: f32| {
            let band = m.sound.at((u - 0.5).abs() * 2.0);
            let sway = 0.13 * m.share * (u * 34.0 - m.phase * 1.1 * k).sin() + 0.08 * m.share * (u * 77.0 + m.phase * 1.7).sin();
            let ends = (u.min(1.0 - u) * 14.0).min(1.0).sqrt();
            1.5 + (half - 1.5) * ((band + sway).clamp(0.0, 1.0) * k * ends)
        };
        for (k, strong) in [(1.0, 0.26), (0.64, 0.42), (0.3, 1.0)] {
            let top = (0..=n).map(|i| (i as f32 / n as f32, 1.0f32));
            let pts: Vec<Vector2> = top.chain((0..=n).rev().map(|i| (i as f32 / n as f32, -1.0))).map(|(u, way)| v(self.r.x + u * self.r.w, self.mid - way * edge(u, k))).collect();
            for (from, w, c) in [(self.r.x, self.to - self.r.x, self.accent), (self.to, self.r.x + self.r.w - self.to, self.rest)] {
                if w > 0.0 {
                    p.push_clip(RectF { x: from, y: self.r.y, w, h: self.r.h });
                    p.fill_polygon(&pts, Rgba(c.0, c.1, c.2, (f32::from(c.3) * strong) as u8));
                    p.pop_clip();
                }
            }
        }
    }

    fn pulse(&self, p: &mut Painter) {
        const SPEED: f32 = 128.0;
        const WIDE: f32 = 7.5;
        const STEP: f32 = 1.5;
        let (x0, x1) = (self.r.x + 1.5, self.r.x + self.r.w - 1.5);
        let to = x0 + (x1 - x0) * self.played;
        let m = self.m;
        let high = self.r.h / 2.0 - 4.0;
        if to - x0 > 1.0 {
            let y = |x: f32| {
                let up: f32 = m.beats.iter().flatten().map(|age| (-age * 0.85).exp() * heart((x - (to - 13.0 - age * SPEED)) / WIDE)).sum();
                let ends = ((to - x) / 9.0).min((x - x0) / 9.0).clamp(0.0, 1.0);
                self.mid - high * m.share * ends * up.clamp(-0.6, 1.0)
            };
            let n = ((to - x0) / STEP).ceil() as usize;
            let mut pts: Vec<Vector2> = Vec::with_capacity(n + 1);
            for x in (0..=n).map(|i| (x0 + i as f32 * STEP).min(to)) {
                let now = v(x, y(x));
                let level = |q: &Vector2| (q.y - now.y).abs() < 0.02;
                if pts.len() > 1 && pts[pts.len() - 2..].iter().all(level) {
                    pts.pop();
                }
                pts.push(now);
            }
            p.stroke(&pts, 2.4, self.accent);
        }
        self.track(p, to + 8.0, x1);
        if let Some(age) = m.beats[0].filter(|a| *a < 0.55) {
            let k = age / 0.55;
            let c = self.accent;
            let radius = 5.0 + (high - 4.0).max(0.0) * (1.0 - (1.0 - k) * (1.0 - k));
            p.circle(to, self.mid, radius, Rgba(c.0, c.1, c.2, (66.0 * (1.0 - k) * m.share) as u8));
        }
        p.circle(to, self.mid, 4.6 + 2.6 * m.sound.beat, self.accent);
    }

    fn dots(&self, p: &mut Painter) {
        const PITCH: f32 = 11.0;
        let m = self.m;
        let up = (self.r.h / 2.0 - 6.0).max(0.0);
        for (i, x, u) in self.row(PITCH, 5.0) {
            let band = m.sound.at((u - 0.5).abs() * 2.0);
            let hop = (0.5 + 0.5 * (i as f32 * 0.62 - m.phase * 1.35).sin()).powi(2);
            let y = self.mid + 4.0 * m.share - (up * 1.75 * band * hop * m.share).min(up + 4.0);
            let size = 1.9 + 1.7 * band + 0.5 * m.sound.beat;
            p.circle(x + 2.5, y, size, self.colour(x, 5.0));
        }
    }

    fn plain(&self, p: &mut Painter) {
        let (x0, x1) = (self.r.x + 2.0, self.r.x + self.r.w - 2.0);
        let to = x0 + (x1 - x0) * self.played;
        if to - x0 > 0.5 {
            p.stroke(&[v(x0, self.mid), v(to, self.mid)], 4.0, self.accent);
        }
        self.track(p, to + 8.0, x1);
        p.circle(to, self.mid, 6.0, p.theme.text);
    }

    fn track(&self, p: &mut Painter, from: f32, to: f32) {
        if to > from {
            p.stroke(&[v(from, self.mid), v(to, self.mid)], 3.0, Rgba(self.rest.0, self.rest.1, self.rest.2, 0x2E));
        }
    }

    fn pill(&self, p: &mut Painter, x: f32) {
        let c = p.theme.text;
        p.round_rect(RectF { x: x - 2.0, y: self.mid - 8.0, w: 4.0, h: 16.0 }, 2.0, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    const R: RectF = RectF { x: 14.0, y: 8.0, w: 588.0, h: 44.0 };

    fn look(line: MusicLine, played: f32) -> Look {
        Look { line, played, seed: seed("Evening", "Someone"), accent: Rgba(0xFF, 0xA9, 0x8F, 0xFF), held: false }
    }

    fn rows(line: MusicLine, m: &Moment) -> (usize, usize) {
        let (w, h) = (616u32, 60u32);
        let back = Rgba(0x14, 0x14, 0x14, 0xFF);
        let px = shot::drawn(&shot::device(), (w * 2, h * 2), 2.0, (0, 0), back, |p| draw(p, R, &look(line, 0.4), m));
        let drawn: Vec<usize> = px.chunks_exact(w as usize * 8).enumerate().filter(|(_, row)| row.chunks_exact(4).any(|c| c[..3].iter().any(|b| b.abs_diff(0x14) > 6))).map(|(y, _)| y).collect();
        (drawn[0], drawn[drawn.len() - 1])
    }

    #[test]
    fn every_line_stays_in_its_place_however_loud_it_is() {
        let loud = Moment { sound: Sound { bands: [1.0; super::super::ear::BANDS], loud: 1.0, beat: 1.0 }, share: 1.0, phase: 2.0, beats: [Some(0.0), Some(0.3), Some(0.6), Some(0.9), None, None] };
        for line in MusicLine::ALL {
            let (top, bottom) = rows(line, &loud);
            assert!(top >= 15 && bottom <= 105, "{line:?}: {top} to {bottom}");
            let still = rows(line, &Moment::default());
            let tall = if line == MusicLine::Bars { 54 } else { 34 };
            assert!(still.1 - still.0 <= tall, "{line:?} at rest: {still:?}");
        }
    }

    #[test]
    fn it_comes_to_rest_softly_and_goes_on_from_there() {
        let mut m = Motion::default();
        let mut now = 1_000;
        let mut run = |m: &mut Motion, playing: bool, frames: usize| {
            let mut last = Moment::default();
            for _ in 0..frames {
                now += 16;
                last = m.step(now, playing, Sound::made_up(now));
            }
            last
        };
        assert_eq!(run(&mut m, true, 120).share, 1.0);
        assert!(m.beats.iter().flatten().count() >= 3, "{:?}", m.beats);
        let going = run(&mut m, false, 6);
        assert!(going.share > 0.2 && going.share < 0.9 && m.settling(false));
        let phase = m.phase;
        let still = run(&mut m, false, 120);
        assert!(still.share == 0.0 && !m.settling(false));
        assert_eq!(still.sound, Sound::default());
        assert!((m.phase - phase).abs() < 1.5, "it doesn't run on while paused");
    }

    #[test]
    fn a_song_has_a_shape_of_its_own_and_keeps_it() {
        let bars = |s: u32| (0..86).map(|i| shape(i, s)).collect::<Vec<_>>();
        let (a, b) = (bars(seed("Evening", "Someone")), bars(seed("Morning", "Someone")));
        assert_eq!(a, bars(seed("Evening", "Someone")));
        assert!(a.iter().zip(&b).filter(|(x, y)| (*x - *y).abs() > 0.1).count() > 30);
        assert!(a.iter().chain(&b).all(|h| (0.0..=1.0).contains(h)));
    }

    #[test]
    #[ignore = "a picture to look at"]
    fn picture_music_lines() {
        for (name, playing) in [("music-lines", true), ("music-lines-paused", false)] {
            let all = MusicLine::ALL.len();
            shot::take(name, 616 * 2, all as u32 * 60, |p| {
                for (row, line) in MusicLine::ALL.into_iter().enumerate() {
                    for (col, at) in [2_030u64, 2_290].into_iter().enumerate() {
                        let mut motion = Motion::default();
                        let mut m = Moment::default();
                        for ms in (at - 1_900..=at).step_by(16) {
                            m = motion.step(ms, true, Sound::made_up(ms));
                        }
                        if !playing {
                            m = Moment::default();
                        }
                        let r = RectF { x: 14.0 + 616.0 * col as f32, y: 8.0 + row as f32 * 60.0, ..R };
                        draw(p, r, &look(line, 0.38), &m);
                    }
                }
            });
        }
    }
}
