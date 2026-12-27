use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::anahtar::{hex, random, same};
use crate::{log, media, t};

const GOOD_FOR: Duration = Duration::from_secs(5 * 60);
const TRIES: u8 = 5;
const CODES: u8 = 3;
const SHUT: Duration = Duration::from_secs(15 * 60);
const SHUT_MOST: u32 = 6;
const DIGITS: usize = 6;
const MOST: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub key: String,
    pub name: String,
    pub since: i64,
}

struct Code {
    digits: String,
    made: Instant,
    wrong: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Knock {
    New(String),
    Shown,
    Shut(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    Code,
    Old,
    Shut(u64),
}

#[derive(Default)]
struct Door {
    code: Option<Code>,
    unused: u8,
    shut: Option<Instant>,
    shuts: u32,
}

impl Door {
    fn shut(&mut self, now: Instant) -> Option<u64> {
        if self.shut.is_some_and(|until| now >= until) {
            (self.shut, self.unused) = (None, 0);
        }
        self.shut.map(|until| (until - now).as_secs().div_ceil(60).max(1))
    }

    fn close(&mut self, now: Instant) -> u64 {
        (self.code, self.shut) = (None, Some(now + SHUT * 2u32.pow(self.shuts.min(SHUT_MOST))));
        self.shuts += 1;
        self.shut(now).unwrap_or(1)
    }

    fn good(&self, now: Instant) -> Option<&Code> {
        self.code.as_ref().filter(|c| now.saturating_duration_since(c.made) < GOOD_FOR)
    }

    fn knock(&mut self, now: Instant, make: impl FnOnce() -> Option<String>) -> Knock {
        if let Some(minutes) = self.shut(now) {
            return Knock::Shut(minutes);
        }
        if self.good(now).is_some() {
            return Knock::Shown;
        }
        if self.code.take().is_some() {
            self.unused += 1;
        }
        let made = if self.unused < CODES { make() } else { None };
        let Some(digits) = made else {
            return Knock::Shut(self.close(now));
        };
        self.code = Some(Code { digits: digits.clone(), made: now, wrong: 0 });
        Knock::New(digits)
    }

    fn enter(&mut self, given: &str, now: Instant) -> Result<(), Wrong> {
        if let Some(minutes) = self.shut(now) {
            return Err(Wrong::Shut(minutes));
        }
        if self.good(now).is_none() {
            return Err(Wrong::Old);
        }
        let Some(code) = &mut self.code else { return Err(Wrong::Old) };
        let given: String = given.chars().filter(char::is_ascii_digit).collect();
        if same(given.as_bytes(), code.digits.as_bytes()) {
            *self = Door::default();
            return Ok(());
        }
        code.wrong += 1;
        if code.wrong >= TRIES {
            return Err(Wrong::Shut(self.close(now)));
        }
        Err(Wrong::Code)
    }
}

struct Ticket {
    word: String,
    made: Instant,
}

impl Ticket {
    fn is_good(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.made) < GOOD_FOR
    }

    fn is_it(&self, given: &str, now: Instant) -> bool {
        self.is_good(now) && same(given.as_bytes(), self.word.as_bytes())
    }
}

#[derive(Default)]
struct Guests {
    devices: Option<Vec<Device>>,
    door: Door,
    ticket: Option<Ticket>,
}

impl Guests {
    fn devices(&mut self) -> &mut Vec<Device> {
        self.devices.get_or_insert_with(load)
    }

    fn let_in(&mut self, name: &str) -> Option<String> {
        let token = hex(&random::<32>()?);
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let devices = self.devices();
        devices.push(Device { key: key_of(&token), name: name.to_string(), since });
        let over = devices.len().saturating_sub(MOST);
        devices.drain(..over);
        save(devices);
        Some(token)
    }
}

static GUESTS: Mutex<Guests> = Mutex::new(Guests { devices: None, door: Door { code: None, unused: 0, shut: None, shuts: 0 }, ticket: None });

fn lock() -> MutexGuard<'static, Guests> {
    GUESTS.lock().unwrap_or_else(|e| e.into_inner())
}

fn file() -> PathBuf {
    media::data_dir().join("panel-cihazlari.json")
}

fn load() -> Vec<Device> {
    let all: Value = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let text = |d: &Value, k: &str| d[k].as_str().map(str::to_string);
    all.as_array().into_iter().flatten().filter_map(|d| Some(Device { key: text(d, "anahtar")?, name: text(d, "ad")?, since: d["zaman"].as_i64()? })).take(MOST).collect()
}

pub fn devices_json() -> Value {
    lock().devices().iter().rev().map(|d| json!({"anahtar": d.key, "ad": d.name, "zaman": d.since})).collect()
}

fn save(devices: &[Device]) {
    let all: Value = devices.iter().map(|d| json!({"anahtar": d.key, "ad": d.name, "zaman": d.since})).collect();
    if let Err(e) = write_own(&file(), &all.to_string()) {
        log(&format!("panelin cihazları yazılamadı: {e}"));
    }
}

fn write_own(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("yeni");
    let _ = std::fs::remove_file(&tmp);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?.write_all(text.as_bytes())?;
    std::fs::rename(&tmp, path)
}

fn key_of(token: &str) -> String {
    hex(&sha256(token.as_bytes()))
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut all = data.to_vec();
    all.push(0x80);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    all.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in all.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let one = v[7].wrapping_add(s1).wrapping_add((v[4] & v[5]) ^ (!v[4] & v[6])).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let two = s0.wrapping_add((v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]));
            v = [one.wrapping_add(two), v[0], v[1], v[2], v[3].wrapping_add(one), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    let mut out = [0; 32];
    for (o, x) in out.chunks_exact_mut(4).zip(h) {
        o.copy_from_slice(&x.to_be_bytes());
    }
    out
}

pub fn knows(token: &str) -> bool {
    let key = key_of(token);
    lock().devices().iter().any(|d| same(d.key.as_bytes(), key.as_bytes()))
}

pub fn knock() -> Knock {
    lock().door.knock(Instant::now(), new_code)
}

pub fn enter(given: &str, name: &str) -> Result<String, Wrong> {
    let mut g = lock();
    g.door.enter(given, Instant::now())?;
    g.let_in(name).ok_or(Wrong::Old)
}

pub fn ticket() -> Option<String> {
    let word = hex(&random::<16>()?);
    lock().ticket = Some(Ticket { word: word.clone(), made: Instant::now() });
    Some(word)
}

pub fn ticket_left() -> Option<u64> {
    let (g, now) = (lock(), Instant::now());
    g.ticket.as_ref().filter(|t| t.is_good(now)).map(|t| (t.made + GOOD_FOR).saturating_duration_since(now).as_secs())
}

pub fn drop_ticket() {
    lock().ticket = None;
}

pub fn enter_with_ticket(given: &str, name: &str) -> Option<String> {
    let mut g = lock();
    if !g.ticket.as_ref().is_some_and(|t| t.is_it(given, Instant::now())) {
        return None;
    }
    (g.ticket, g.door) = (None, Door::default());
    g.let_in(name)
}

pub fn picture(ip: std::net::Ipv4Addr, port: u16) -> Option<Value> {
    if !(ip.is_private() || ip.is_link_local()) {
        return None;
    }
    let address = format!("http://{ip}:{port}/");
    let word = ticket()?;
    let code = qrcodegen::QrCode::encode_text(&format!("{address}qr?b={word}"), qrcodegen::QrCodeEcc::Medium).ok()?;
    let mut lines = String::new();
    for y in 0..code.size() {
        let mut x = 0;
        while x < code.size() {
            let dark = (x..code.size()).take_while(|x| code.get_module(*x, y)).count() as i32;
            if dark > 0 {
                lines.push_str(&format!("M{x} {y}h{dark}v1h-{dark}z"));
            }
            x += dark.max(1);
        }
    }
    Some(json!({"adres": address, "cizgi": lines, "en": code.size(), "saniye": GOOD_FOR.as_secs()}))
}

pub fn code() -> Option<(String, u64)> {
    let (g, now) = (lock(), Instant::now());
    g.door.good(now).map(|c| (spaced(&c.digits), (c.made + GOOD_FOR).saturating_duration_since(now).as_secs()))
}

#[cfg(test)]
pub fn devices() -> Vec<Device> {
    lock().devices().clone()
}

pub fn forget(key: &str) {
    let mut g = lock();
    let devices = g.devices();
    devices.retain(|d| d.key != key);
    save(devices);
}

pub fn spaced(digits: &str) -> String {
    let (a, b) = digits.split_at(digits.len() / 2);
    format!("{a} {b}")
}

fn new_code() -> Option<String> {
    Some(format!("{:0DIGITS$}", u64::from_le_bytes(random()?) % 10u64.pow(DIGITS as u32)))
}

pub fn name_of(agent: &str) -> String {
    let has = |s: &str| agent.contains(s);
    let system = ["iPhone", "iPad", "Android", "Windows", "Macintosh", "Linux"].into_iter().find(|s| has(s));
    let model = agent.split_once("Android").and_then(|(_, rest)| rest.split_once(';')).and_then(|(_, rest)| rest.split([')', ';']).next()).map(|m| m.split(" Build").next().unwrap_or(m).trim()).filter(|m| m.len() > 1);
    let browser = [("Firefox", "Firefox"), ("SamsungBrowser", "Samsung Internet"), ("Edg", "Edge"), ("OPR", "Opera"), ("Chrome", "Chrome"), ("Safari", "Safari")].into_iter().find(|(s, _)| has(s)).map(|(_, n)| n);
    let all: Vec<&str> = [model.or(system), browser].into_iter().flatten().collect();
    let name: String = all.join(" · ").chars().filter(|c| c.is_ascii_alphanumeric() || " -_·".contains(*c)).take(40).collect();
    let name = name.trim_start_matches([' ', '-', '_', '·']).trim_end();
    if name.is_empty() { "?".into() } else { name.into() }
}

pub fn page(wrong: Option<Wrong>) -> String {
    let trouble = match wrong {
        None => String::new(),
        Some(Wrong::Code) => t!("Kod yanlış. Yeniden dene.").into(),
        Some(Wrong::Old) => t!("O kodun süresi geçti. Bilgisayarda yenisi yazıyor.").into(),
        Some(Wrong::Shut(minutes)) => t!("Çok fazla deneme oldu. {} dakika sonra yeniden dene.", minutes),
    };
    let form = if matches!(wrong, Some(Wrong::Shut(_))) {
        String::new()
    } else {
        format!(
            "<p>{}</p><form action=\"/kod\"><input name=\"no\" inputmode=\"numeric\" autocomplete=\"off\" maxlength=\"9\" placeholder=\"000 000\" aria-label=\"{}\" autofocus required><button>{}</button></form>",
            t!("Bu cihaz bu bilgisayarın sensör ekranını ilk kez açıyor. Bilgisayarın ekranındaki 6 haneli kodu yaz."),
            t!("Kod"),
            t!("Aç")
        )
    };
    let (lang, title) = (crate::dil::code(), t!("Sensör ekranı"));
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Adareva</title><style>\
html,body{{height:100%;margin:0}}body{{display:flex;align-items:center;justify-content:center;background:#05060c;color:#e8ecff;font:17px/1.5 system-ui,'Segoe UI',Roboto,sans-serif}}\
main{{width:88%;max-width:420px;text-align:center}}h1{{font-size:24px;margin:0 0 10px}}p{{margin:0 0 20px;color:#a9b0cc}}.w{{color:#ff9a9a}}\
input{{width:100%;box-sizing:border-box;font:600 34px/1.2 system-ui,'Segoe UI',Roboto,sans-serif;letter-spacing:6px;text-align:center;padding:12px;border-radius:12px;border:1px solid #2b3157;background:#0c1022;color:#fff}}\
button{{width:100%;margin-top:14px;padding:13px;border:0;border-radius:12px;background:#4f7dff;color:#fff;font:600 18px system-ui,'Segoe UI',Roboto,sans-serif}}\
</style></head><body><main><h1>{title}</h1>{form}{}</main></body></html>",
        if trouble.is_empty() { String::new() } else { format!("<p class=\"w\" role=\"alert\" style=\"margin-top:18px\">{trouble}</p>") }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make() -> Option<String> {
        Some("482913".into())
    }

    #[test]
    fn a_code_lets_one_device_in() {
        let (mut d, now) = (Door::default(), Instant::now());
        assert_eq!(d.enter("482913", now), Err(Wrong::Old), "none was made yet");
        assert_eq!(d.knock(now, make), Knock::New("482913".into()));
        assert_eq!(d.knock(now, || panic!("no second one while the first is good")), Knock::Shown);
        assert_eq!(d.enter("482914", now), Err(Wrong::Code));
        assert_eq!(d.enter("", now), Err(Wrong::Code));
        assert_eq!(d.enter("482 913", now), Ok(()));
        assert_eq!(d.enter("482913", now), Err(Wrong::Old), "it is used up");
    }

    #[test]
    fn codes_cant_be_tried_out() {
        let (mut d, now) = (Door::default(), Instant::now());
        d.knock(now, make);
        for _ in 1..TRIES {
            assert_eq!(d.enter("000000", now), Err(Wrong::Code));
        }
        assert_eq!(d.enter("000000", now), Err(Wrong::Shut(15)));
        assert_eq!(d.enter("482913", now), Err(Wrong::Shut(15)), "the right one too");
        assert_eq!(d.knock(now + SHUT - Duration::from_secs(61), make), Knock::Shut(2));
        assert_eq!(d.knock(now + SHUT, make), Knock::New("482913".into()));
        let mut now = now + SHUT;
        for minutes in [30, 60, 120, 240, 480, 960, 960] {
            assert_eq!((0..TRIES).map(|_| d.enter("000000", now)).last(), Some(Err(Wrong::Shut(minutes))));
            now += Duration::from_secs(minutes * 60);
            d.knock(now, make);
        }
        assert_eq!(d.enter("482913", now), Ok(()));
        d.knock(now, make);
        assert_eq!((0..TRIES).map(|_| d.enter("000000", now)).last(), Some(Err(Wrong::Shut(15))));
    }

    #[test]
    fn a_code_grows_old_and_the_island_isnt_filled_with_them() {
        let (mut d, mut now) = (Door::default(), Instant::now());
        for _ in 0..CODES {
            assert!(matches!(d.knock(now, make), Knock::New(_)));
            now += GOOD_FOR;
            assert_eq!(d.enter("482913", now), Err(Wrong::Old));
        }
        assert_eq!(d.knock(now, make), Knock::Shut(15), "nobody answers");
        assert!(matches!(d.knock(now + SHUT, make), Knock::New(_)));
    }

    #[test]
    fn a_picture_lets_one_device_in_for_five_minutes() {
        let now = Instant::now();
        let t = Ticket { word: "ab12".into(), made: now };
        assert!(t.is_it("ab12", now) && t.is_it("ab12", now + GOOD_FOR - Duration::from_secs(1)));
        assert!(!t.is_it("ab12", now + GOOD_FOR) && !t.is_it("ab13", now) && !t.is_it("", now) && !t.is_it("AB12", now));
    }

    #[test]
    fn a_code_is_six_digits_and_a_key_is_never_the_same() {
        for _ in 0..200 {
            let c = new_code().unwrap();
            assert!(c.len() == DIGITS && c.bytes().all(|b| b.is_ascii_digit()), "{c}");
        }
        assert_ne!(random::<32>().unwrap(), random::<32>().unwrap());
        assert_eq!(spaced("482913"), "482 913");
    }

    #[test]
    fn a_device_is_called_by_what_it_is() {
        assert_eq!(name_of("Mozilla/5.0 (Linux; Android 9; SM-X000F Build/PPR1) AppleWebKit/537.36 Chrome/79.0 Mobile Safari/537.36"), "SM-X000F · Chrome");
        assert_eq!(name_of("Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 Chrome/143.0.0.0 Mobile Safari/537.36"), "Android · Chrome");
        assert_eq!(name_of("Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Version/18.0 Safari/604.1"), "iPad · Safari");
        assert_eq!(name_of("Mozilla/5.0 (Linux; Android 9; <script>alert(1)</script>) x"), "scriptalert1");
        assert_eq!(name_of("\u{202e}\r\n"), "?");
        assert_eq!(name_of("Mozilla/5.0 (Linux; Android 9; -Hbir.yer) x"), "Hbiryer", "no option of a program's");
        assert!(name_of(&format!("Android; {}", "x".repeat(500))).len() <= 40);
    }

    #[test]
    fn the_page_asks_for_the_code() {
        let p = page(None);
        assert!(p.contains("6 haneli kodu yaz") && p.contains("action=\"/kod\"") && !p.contains("role=\"alert\""));
        assert!(page(Some(Wrong::Code)).contains("Yeniden dene."));
        let shut = page(Some(Wrong::Shut(15)));
        assert!(!shut.contains("<form") && shut.contains("15 dakika"), "there is nothing to try now");
    }

    #[test]
    fn sha256_is_right() {
        let of = |s: &[u8]| hex(&sha256(s));
        assert_eq!(of(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(of(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(of(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        for n in 50..135 {
            let data: Vec<u8> = (0..n).map(|i| (i * 7 % 251) as u8).collect();
            let mut c = std::process::Command::new("sha256sum").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
            std::io::Write::write_all(&mut c.stdin.take().unwrap(), &data).unwrap();
            let said = c.wait_with_output().unwrap().stdout;
            assert_eq!(of(&data).as_bytes(), &said[..64], "{n}");
        }
    }
}
