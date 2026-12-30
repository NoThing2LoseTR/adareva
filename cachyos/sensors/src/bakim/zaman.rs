use crate::dil;

use crate::tn;

use crate::t;

#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: *const std::ffi::c_char,
}

unsafe extern "C" {
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    fn mktime(tm: *mut Tm) -> i64;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Local {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

pub const DAY: i64 = 86_400;

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn local(at: i64) -> Local {
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 1, mon: 0, year: 70, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    if unsafe { localtime_r(&at, &mut tm) }.is_null() {
        return Local::default();
    }
    Local { year: tm.year + 1900, month: tm.mon + 1, day: tm.mday, hour: tm.hour, minute: tm.min, second: tm.sec }
}

pub fn local_day(at: i64) -> i64 {
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 1, mon: 0, year: 70, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    let ahead = if unsafe { localtime_r(&at, &mut tm) }.is_null() { 0 } else { tm.gmtoff };
    (at + ahead).div_euclid(DAY)
}

pub fn unix(l: Local) -> i64 {
    let mut tm = Tm { sec: l.second, min: l.minute, hour: l.hour, mday: l.day, mon: l.month - 1, year: l.year - 1900, wday: 0, yday: 0, isdst: -1, gmtoff: 0, zone: std::ptr::null() };
    unsafe { mktime(&mut tm) }
}

pub fn stamp(at: i64) -> String {
    let l = local(at);
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", l.year, l.month, l.day, l.hour, l.minute, l.second)
}

pub fn stamped(name: &str) -> Option<(i64, &str)> {
    let (time, rest) = (name.get(..19)?, name.get(19..)?.strip_prefix('_')?);
    let shape = time.char_indices().all(|(i, c)| match i {
        4 | 7 | 13 | 16 => c == '-',
        10 => c == '_',
        _ => c.is_ascii_digit(),
    });
    let n = |a: usize, b: usize| time[a..b].parse::<i32>().unwrap_or(0);
    if !shape {
        return None;
    }
    let l = Local { year: n(0, 4), month: n(5, 7), day: n(8, 10), hour: n(11, 13), minute: n(14, 16), second: n(17, 19) };
    let fine = (1..=12).contains(&l.month) && (1..=31).contains(&l.day) && l.hour < 24 && l.minute < 60 && l.second < 61;
    fine.then(|| (unix(l), rest))
}

pub fn from_iso(text: &str) -> Option<i64> {
    let n: Vec<i32> = text.trim().split(['-', ' ', ':', 'T']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [year, month, day, hour, minute, second] = n[..] else { return None };
    (year > 2000 && (1..=12).contains(&month) && (1..=31).contains(&day)).then(|| unix(Local { year, month, day, hour, minute, second }))
}

pub fn clock(at: i64) -> String {
    let l = local(at);
    format!("{:02}{}{:02}", l.hour, if dil::turkish() { '.' } else { ':' }, l.minute)
}

pub fn date_and_clock(at: i64) -> String {
    let l = local(at);
    if dil::turkish() { format!("{:02}.{:02}.{} {}", l.day, l.month, l.year, clock(at)) } else { format!("{} {} {} {}", l.day, month(l), l.year, clock(at)) }
}

fn month(l: Local) -> &'static str {
    dil::word(MONTHS[(l.month - 1).clamp(0, 11) as usize])
}

fn day_number(l: Local) -> i64 {
    let (y, m) = if l.month <= 2 { (i64::from(l.year) - 1, i64::from(l.month) + 9) } else { (i64::from(l.year), i64::from(l.month) - 3) };
    y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + i64::from(l.day)
}

pub fn days(at: i64, now: i64) -> i64 {
    (day_number(local(now)) - day_number(local(at))).max(0)
}

pub fn ago_short(at: i64, now: i64) -> String {
    match days(at, now) {
        0 => t!("Bugün").into(),
        1 => t!("Dün").into(),
        d @ ..60 => t!("{} gün", d),
        d => t!("{} ay", d / 30),
    }
}

pub fn ago(at: i64, now: i64) -> String {
    match days(at, now) {
        0 | 1 => ago_short(at, now),
        d @ ..60 => t!("{} gün önce", d),
        d @ ..730 => t!("{} ay önce", d / 30),
        d => t!("{} yıl önce", d / 365),
    }
}

const MONTHS: [&str; 12] = [tn!("Ocak"), tn!("Şubat"), tn!("Mart"), tn!("Nisan"), tn!("Mayıs"), tn!("Haziran"), tn!("Temmuz"), tn!("Ağustos"), tn!("Eylül"), tn!("Ekim"), tn!("Kasım"), tn!("Aralık")];

pub fn day_name(at: i64, now: i64) -> String {
    let (l, n) = (local(at), local(now));
    let day = format!("{} {}", l.day, month(l));
    if l.year == n.year || (at > now && at - now < 300 * DAY) { day } else { format!("{day} {}", l.year) }
}

pub fn span(seconds: i64) -> String {
    let m = seconds.max(0) / 60;
    match (m / 60, m % 60) {
        (0, 0) => t!("1 dakikadan az").into(),
        (0, m) => t!("{} dakika", m),
        (h, 0) => t!("{} saat", h),
        (h, m) => format!("{} {}", t!("{} saat", h), t!("{} dakika", m)),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn at(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> i64 {
        unix(Local { year, month, day, hour, minute, second: 0 })
    }

    #[test]
    fn a_folders_name_gives_its_time_back() {
        let t = at(2026, 12, 23, 20, 4) + 5;
        assert_eq!(stamp(t), "2026-12-23_20-04-05");
        assert_eq!(stamped("2026-12-23_20-04-05_tam-bakim"), Some((t, "tam-bakim")));
        for not in ["eski", "2026-12-23", "2026-12-23_20-04-05", "2026-13-23_20-04-05_x", "2026x12-23_20-04-05_x", "ğğğğğğğğğğğğğğğğğğğğ_x"] {
            assert_eq!(stamped(not), None, "{not}");
        }
        assert_eq!((clock(t), date_and_clock(t)), ("20.04".into(), "23.12.2026 20.04".into()));
    }

    #[test]
    fn days_are_told_as_people_do() {
        let now = at(2026, 12, 23, 19, 0);
        let words = |t| ago(t, now);
        assert_eq!([words(at(2026, 12, 23, 1, 0)), words(at(2026, 12, 22, 23, 59)), words(at(2026, 12, 12, 14, 20)), words(at(2026, 9, 1, 10, 0))], ["Bugün", "Dün", "11 gün önce", "3 ay önce"]);
        assert_eq!(ago_short(at(2026, 12, 12, 14, 20), now), "11 gün");
        assert_eq!([day_name(at(2026, 12, 12, 9, 5), now), day_name(at(2025, 8, 2, 9, 5), now), day_name(at(2027, 1, 11, 9, 5), now)], ["12 Aralık", "2 Ağustos 2025", "11 Ocak"]);
        assert_eq!(days(at(2024, 2, 28, 23, 0), at(2024, 3, 1, 1, 0)), 2, "a leap year");
        assert_eq!([span(20), span(12 * 60), span(3600), span(3900)], ["1 dakikadan az", "12 dakika", "1 saat", "1 saat 5 dakika"]);
    }
}
