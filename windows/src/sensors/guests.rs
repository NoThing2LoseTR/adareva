use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{config, kept, log};

pub const GOOD_FOR: Duration = Duration::from_secs(5 * 60);
const TRIES: u8 = 5;
const CODES: u8 = 3;
const SHUT: Duration = Duration::from_secs(15 * 60);
const SHUT_MOST: u32 = 6;
const DIGITS: usize = 6;
const MOST: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

#[derive(Default)]
struct Guests {
    devices: Option<Vec<Device>>,
    door: Door,
    ticket: Option<Ticket>,
}

impl Guests {
    fn devices(&mut self) -> &mut Vec<Device> {
        self.devices.get_or_insert_with(|| kept::load(&file()))
    }

    fn let_in(&mut self, name: &str) -> Option<String> {
        let token = hex(&random::<32>()?);
        let key = key_of(&token)?;
        let since = chrono::Utc::now().timestamp();
        let devices = self.devices();
        devices.push(Device { key, name: name.to_string(), since });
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
    config::data_dir().join("sensor-devices.json")
}

fn save(devices: &[Device]) {
    let saved = serde_json::to_vec(devices).map_err(std::io::Error::other).and_then(|b| kept::write(&file(), b));
    if let Err(e) = saved {
        log::debug(&format!("sensor screen's devices: {e}"));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn key_of(token: &str) -> Option<String> {
    crate::update::sha256(token.as_bytes()).map(|h| hex(&h))
}

pub fn knows(token: &str) -> bool {
    let Some(key) = key_of(token) else { return false };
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

pub fn code() -> Option<(String, u64)> {
    let (g, now) = (lock(), Instant::now());
    g.door.good(now).map(|c| (spaced(&c.digits), (c.made + GOOD_FOR).saturating_duration_since(now).as_secs()))
}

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

fn random<const N: usize>() -> Option<[u8; N]> {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut out = [0u8; N];
    unsafe { BCryptGenRandom(None, &mut out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then_some(out)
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

pub fn page(wrong: Option<Wrong>, turkish: bool) -> String {
    let t = |tr: &'static str, en: &'static str| if turkish { tr } else { en };
    let shut = matches!(wrong, Some(Wrong::Shut(_)));
    let trouble = match wrong {
        None => String::new(),
        Some(Wrong::Code) => t("Kod yanlış. Yeniden dene.", "That isn't the code. Try again.").into(),
        Some(Wrong::Old) => t("O kodun süresi geçti. Bilgisayarda yenisi yazıyor.", "That code is too old. The PC shows a new one.").into(),
        Some(Wrong::Shut(minutes)) if turkish => format!("Çok fazla deneme oldu. {minutes} dakika sonra yeniden dene."),
        Some(Wrong::Shut(minutes)) => format!("Too many tries. Wait {minutes} min, then try again."),
    };
    let form = if shut {
        String::new()
    } else {
        format!(
            "<p>{}</p><form action=\"/kod\"><input name=\"no\" inputmode=\"numeric\" autocomplete=\"off\" maxlength=\"9\" placeholder=\"000 000\" aria-label=\"{}\" autofocus required><button>{}</button></form>",
            t("Bu cihaz bu bilgisayarın sensör ekranını ilk kez açıyor. Bilgisayarın ekranındaki 6 haneli kodu yaz.", "This device opens this PC's sensor screen for the first time. Type the 6 digits that the PC shows on its screen."),
            t("Kod", "Code"),
            t("Aç", "Open")
        )
    };
    let lang = t("tr", "en");
    let title = t("Sensör ekranı", "Sensor screen");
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
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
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
    fn the_page_asks_in_the_programs_language() {
        let p = page(None, true);
        assert!(p.contains("lang=\"tr\"") && p.contains("6 haneli kodu yaz") && p.contains("action=\"/kod\"") && !p.contains("role=\"alert\""));
        assert!(page(Some(Wrong::Code), false).contains("Try again."));
        let shut = page(Some(Wrong::Shut(15)), false);
        assert!(!shut.contains("<form") && shut.contains("Wait 15 min"), "there is nothing to try now");
    }
}
