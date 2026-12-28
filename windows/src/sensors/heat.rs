use std::time::{Duration, Instant};

pub const LONG: Duration = Duration::from_secs(60);
const COOL: Duration = Duration::from_secs(5 * 60);
const AGAIN: Duration = Duration::from_secs(30 * 60);
const SLACK: f64 = 3.0;
const BELOW: f64 = 10.0;
pub const CARD_RED: u32 = 83;

#[derive(Clone, Debug, Default)]
pub struct Heat {
    hot: Option<(Instant, f64)>,
    said: Option<Instant>,
    cool: Option<Instant>,
}

impl Heat {
    pub fn step(&mut self, temp: Option<f64>, red: u32, now: Instant) -> Option<u32> {
        let red = f64::from(red);
        let Some(t) = temp.filter(|t| (1.0..150.0).contains(t)) else {
            (self.hot, self.cool) = (None, None);
            return None;
        };
        self.hot = match self.hot {
            Some((since, most)) if t >= red - SLACK => Some((since, most.max(t))),
            _ if t >= red => Some((now, t)),
            _ => None,
        };
        self.cool = if t < red - BELOW { self.cool.or(Some(now)) } else { None };
        if let Some(at) = self.said {
            let cooled = self.cool.is_some_and(|c| now.saturating_duration_since(c) >= COOL);
            if cooled && now.saturating_duration_since(at) >= AGAIN {
                self.said = None;
            }
            return None;
        }
        let (since, most) = self.hot?;
        (now.saturating_duration_since(since) >= LONG).then(|| {
            self.said = Some(now);
            most.round() as u32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(temps: &[(u64, f64)], red: u32) -> Vec<(u64, u32)> {
        let (mut h, start, mut at, mut out) = (Heat::default(), Instant::now(), 0, Vec::new());
        for (seconds, t) in temps {
            let end = at + seconds;
            while at < end {
                if let Some(most) = h.step(Some(*t), red, start + Duration::from_secs(at)) {
                    out.push((at, most));
                }
                at += 10;
            }
        }
        out
    }

    #[test]
    fn a_minute_over_the_limit_is_said_once() {
        assert_eq!(told(&[(600, 90.0)], 85), [(60, 90)]);
        assert_eq!(told(&[(50, 95.0), (300, 60.0)], 85), [], "a short peak");
        assert_eq!(told(&[(30, 86.0), (30, 83.0), (30, 92.0)], 85), [(60, 92)], "a little below still counts");
        assert_eq!(told(&[(3600, 84.0)], 85), [], "never over it");
    }

    #[test]
    fn it_is_said_again_only_after_it_was_cool_for_a_while() {
        assert_eq!(told(&[(120, 90.0), (120, 60.0), (600, 90.0)], 85), [(60, 90)], "cool too shortly");
        assert_eq!(told(&[(120, 90.0), (400, 60.0), (600, 90.0)], 85), [(60, 90)], "too soon after the last time");
        assert_eq!(told(&[(120, 90.0), (2000, 60.0), (120, 91.0)], 85), [(60, 90), (2180, 91)]);
        assert_eq!(told(&[(120, 90.0), (4000, 80.0), (120, 91.0)], 85), [(60, 90)], "not well below it");
    }

    #[test]
    fn without_a_reading_nothing_is_said() {
        let (mut h, start) = (Heat::default(), Instant::now());
        assert_eq!(h.step(Some(90.0), 85, start), None);
        assert_eq!(h.step(None, 85, start + LONG), None);
        assert_eq!(h.step(Some(90.0), 85, start + LONG), None, "it begins anew");
        assert_eq!(h.step(Some(255.0), 85, start + LONG * 2), None, "a sensor that is mad");
    }
}
