use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::guests::{self, Knock, Wrong};
use crate::events::AppEvent;
use crate::log;

const MOST_AT_ONCE: usize = 8;
const MOST_HEAD: usize = 8 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(5);

pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_secs(1));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn allowed(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| allowed(IpAddr::V4(v4))),
    }
}

fn is_here(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback()),
    }
}

fn is_our_name(host: &str) -> bool {
    let name = host.rsplit_once(':').filter(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())).map_or(host, |(name, _)| name);
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

pub fn request_line(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    let version = parts.next()?;
    if !version.starts_with("HTTP/") || !target.starts_with('/') {
        return None;
    }
    Some((method, target.split(['?', '#']).next().unwrap_or("/")))
}

fn code_in(line: &str) -> String {
    let query = line.split_whitespace().nth(1).and_then(|t| t.split_once('?')).map_or("", |(_, q)| q);
    let given = query.split('&').find_map(|p| p.strip_prefix("no=")).unwrap_or("");
    given.replace("%20", "").chars().filter(char::is_ascii_digit).take(12).collect()
}

fn ticket_in(line: &str) -> &str {
    let query = line.split_whitespace().nth(1).and_then(|t| t.split_once('?')).map_or("", |(_, q)| q);
    query.split('&').find_map(|p| p.strip_prefix("b=")).unwrap_or("")
}

const GO_ON: &str = "<!doctype html><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Adareva</title><style>html{background:#05060c}</style><noscript><meta http-equiv=\"refresh\" content=\"0;url=/\"></noscript><script>location.replace('/')</script>";

pub fn start(port: u16, lan: bool) -> io::Result<Server> {
    let ip = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let listener = TcpListener::bind(SocketAddr::from((ip, port)))?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let busy = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    let flag = stop.clone();
    let thread = std::thread::Builder::new().name("sensor-server".into()).spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok(_) if flag.load(Ordering::SeqCst) => {}
                Ok((stream, peer)) => {
                    let busy = &busy[usize::from(is_here(peer.ip()))];
                    if !allowed(peer.ip()) || busy.load(Ordering::SeqCst) >= MOST_AT_ONCE {
                        drop(stream);
                        continue;
                    }
                    let busy = busy.clone();
                    busy.fetch_add(1, Ordering::SeqCst);
                    let spawned = std::thread::Builder::new().name("sensor-client".into()).spawn(move || {
                        if let Err(e) = serve(stream, peer.ip()) {
                            log::debug(&format!("sensor screen client: {e}"));
                        }
                        busy.fetch_sub(1, Ordering::SeqCst);
                    });
                    if spawned.is_err() {
                        log::debug("sensor screen: no thread for a client");
                    }
                }
                Err(e) => {
                    log::debug(&format!("sensor screen accept: {e}"));
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
    })?;
    Ok(Server { port, stop, thread: Some(thread) })
}

const ONLY_FROM_HERE: &str = "Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src data:; form-action 'self'; base-uri 'none'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n";

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    let version = format!("X-Adareva-Version: {}\r\n", env!("ADAREVA_VERSION"));
    answer(stream, status, kind, &version, body)
}

fn answer(stream: &mut TcpStream, status: &str, kind: &str, more: &str, body: &[u8]) -> io::Result<()> {
    let cache = if kind == "font/woff2" { "private, max-age=31536000, immutable" } else { "no-store" };
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\n{ONLY_FROM_HERE}{more}Connection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

const COOKIE: &str = "adareva-windows";

#[derive(Debug, Default, PartialEq)]
struct Head {
    agent: String,
    host: String,
    token: Option<String>,
}

impl Head {
    fn take(&mut self, line: &str) {
        let Some((name, value)) = line.split_once(':') else { return };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "user-agent" => self.agent = value.to_string(),
            "host" => self.host = value.to_string(),
            "cookie" => self.token = value.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('=')).map(str::to_string),
            _ => {}
        }
    }

    fn from_a_phone(&self) -> bool {
        self.agent.contains("Android")
    }
}

static PAGES: Mutex<Vec<(IpAddr, Instant, bool)>> = Mutex::new(Vec::new());

fn page_asks(ip: IpAddr, told: bool) {
    if let Ok(mut all) = PAGES.lock() {
        all.retain(|(who, at, _)| *who != ip && at.elapsed() < Duration::from_secs(60));
        all.push((ip, Instant::now(), told));
    }
}

pub fn say_bye(most: Instant) {
    while Instant::now() < most && PAGES.lock().is_ok_and(|all| all.iter().any(|(_, at, told)| !told && at.elapsed() < Duration::from_secs(6))) {
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn refuse(stream: &mut TcpStream, path: &str, line: &str, head: &Head) -> io::Result<()> {
    let ask = |stream: &mut TcpStream, wrong| answer(stream, "401 Unauthorized", "text/html; charset=utf-8", "", guests::page(wrong, crate::i18n::is_turkish()).as_bytes());
    let knock = || {
        if !head.agent.starts_with("Mozilla/") {
            return None;
        }
        match guests::knock() {
            Knock::New(code) => super::tell(AppEvent::SensorsCode(Some(guests::spaced(&code)), guests::name_of(&head.agent))),
            Knock::Shown => {}
            Knock::Shut(minutes) => return Some(Wrong::Shut(minutes)),
        }
        None
    };
    match path {
        "/" | "/index.html" => {
            let shut = knock();
            ask(stream, shut)
        }
        "/qr" if head.agent.starts_with("Mozilla/") => {
            let name = guests::name_of(&head.agent);
            match guests::enter_with_ticket(ticket_in(line), &name) {
                Some(token) => {
                    super::tell(AppEvent::SensorsCode(None, name));
                    let more = format!("Referrer-Policy: no-referrer\r\nSet-Cookie: {COOKIE}={token}; Path=/; Max-Age=34560000; HttpOnly; SameSite=Strict\r\n");
                    answer(stream, "200 OK", "text/html; charset=utf-8", &more, GO_ON.as_bytes())
                }
                None => {
                    let shut = knock();
                    ask(stream, shut.or(Some(Wrong::Old)))
                }
            }
        }
        "/kod" => {
            let name = guests::name_of(&head.agent);
            match guests::enter(&code_in(line), &name) {
                Ok(token) => {
                    super::tell(AppEvent::SensorsCode(None, name));
                    let more = format!("Location: /\r\nSet-Cookie: {COOKIE}={token}; Path=/; Max-Age=34560000; HttpOnly; SameSite=Strict\r\n");
                    answer(stream, "303 See Other", "text/plain", &more, b"")
                }
                Err(wrong) => {
                    let shut = if wrong == Wrong::Old { knock() } else { None };
                    ask(stream, shut.or(Some(wrong)))
                }
            }
        }
        _ => answer(stream, "401 Unauthorized", "text/plain", "", b""),
    }
}

fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let until = Instant::now() + HEAD_TIME;
    let (mut head, mut part) = (Vec::new(), [0u8; 2048]);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || head.len() >= MOST_HEAD {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut part)? {
            0 => break,
            n => head.extend_from_slice(&part[..n]),
        }
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

fn serve(mut stream: TcpStream, peer: IpAddr) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let all = read_head(&mut stream)?;
    let mut lines = all.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut head = Head::default();
    lines.take_while(|l| !l.is_empty()).for_each(|l| head.take(l));
    let Some((method, path)) = request_line(first) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"");
    };
    if is_here(peer) {
        if !is_our_name(&head.host) {
            return answer(&mut stream, "403 Forbidden", "text/plain", "", b"");
        }
    } else if !head.token.as_deref().is_some_and(guests::knows) {
        return if method == "GET" { refuse(&mut stream, path, first, &head) } else { answer(&mut stream, "401 Unauthorized", "text/plain", "", b"") };
    }
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, "405 Method Not Allowed", "text/plain", b"");
    }
    if let Some(name) = path.strip_prefix("/fonts/") {
        return match super::FONTS.iter().find(|(n, _)| *n == name) {
            Some((_, bytes)) => respond(&mut stream, "200 OK", "font/woff2", bytes),
            None if name == "OFL.txt" => respond(&mut stream, "200 OK", "text/plain; charset=utf-8", super::FONT_LICENCE.as_bytes()),
            None => respond(&mut stream, "404 Not Found", "text/plain", b""),
        };
    }
    match path {
        "/" | "/index.html" => respond(&mut stream, "200 OK", "text/html; charset=utf-8", super::page().as_bytes()),
        "/sensors.json" => {
            if head.from_a_phone() {
                super::usb::page_seen();
            }
            let bye = super::usb::resting();
            if !is_here(peer) {
                page_asks(peer, bye);
            } else {
                if head.from_a_phone() {
                    super::usb::page_on_cable(!first.contains("?gizli=1 "));
                }
                if first.contains("?dokun=1 ") {
                    super::usb::tap_wanted();
                }
            }
            answer(&mut stream, "200 OK", "application/json; charset=utf-8", if bye { "X-Adareva-Bye: 1\r\n" } else { "" }, super::snapshot_json().as_bytes())
        }
        "/kurulum" if is_here(peer) => respond(&mut stream, "200 OK", "text/html; charset=utf-8", super::setup_page().as_bytes()),
        "/manifest.webmanifest" => respond(&mut stream, "200 OK", "application/manifest+json", super::manifest().as_bytes()),
        "/icon.png" => respond(&mut stream, "200 OK", "image/png", super::ICON),
        "/favicon.ico" => respond(&mut stream, "204 No Content", "text/plain", b""),
        "/kod" | "/qr" => answer(&mut stream, "303 See Other", "text/plain", "Location: /\r\n", b""),
        _ => respond(&mut stream, "404 Not Found", "text/plain", b""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_pc_and_the_home_network_are_answered() {
        for ok in ["127.0.0.1", "192.168.1.23", "10.0.0.5", "172.16.4.2", "169.254.10.1", "::1", "::ffff:192.168.1.23"] {
            assert!(allowed(ok.parse().unwrap()), "{ok}");
        }
        for no in ["8.8.8.8", "100.64.1.1", "172.32.0.1", "2a00:1450::1", "::ffff:8.8.8.8"] {
            assert!(!allowed(no.parse().unwrap()), "{no}");
        }
    }

    fn head(lines: &[&str]) -> Head {
        let mut h = Head::default();
        lines.iter().for_each(|l| h.take(l));
        h
    }

    #[test]
    fn a_phones_browser_is_told_by_its_name() {
        assert!(head(&["User-Agent: Mozilla/5.0 (Linux; Android 9; SM-X000F) AppleWebKit/537.36 Chrome/79.0 Mobile Safari/537.36\r\n"]).from_a_phone());
        assert!(head(&["user-agent:Android"]).from_a_phone());
        assert!(!head(&["User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/143.0\r\n", "Referer: http://localhost/Android\r\n"]).from_a_phone());
    }

    #[test]
    fn a_browsers_key_and_a_code_are_found_in_a_request() {
        let h = head(&["Host: 192.168.1.5:8642\r\n", "Cookie: a=b; adareva-windows=abc123; adareva-linux=zzz\r\n"]);
        assert_eq!((h.token.as_deref(), h.host.as_str()), (Some("abc123"), "192.168.1.5:8642"));
        assert_eq!(head(&["Cookie: adareva-windowsx=1; x=adareva-windows=2\r\n"]).token, None);
        assert_eq!(code_in("GET /kod?no=482%20913 HTTP/1.1"), "482913");
        assert_eq!(code_in("GET /kod?x=1&no=48-2913<b> HTTP/1.1"), "482913");
        assert_eq!(code_in("GET /kod HTTP/1.1"), "");
    }

    #[test]
    fn only_this_pcs_own_names_are_taken_for_it() {
        for ours in ["localhost:8642", "127.0.0.1:8642", "LocalHost", "[::1]:8642", "127.0.0.1"] {
            assert!(is_our_name(ours), "{ours}");
        }
        for not in ["evil.example:8642", "localhost.evil.example", "127.0.0.1.evil.example:8642", "", "192.168.1.5:8642", "localhost:", "localhost:80x"] {
            assert!(!is_our_name(not), "{not}");
        }
    }

    fn asked(ip: &str, request: &str) -> String {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut c = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        c.write_all(request.as_bytes()).unwrap();
        let (s, _) = listener.accept().unwrap();
        serve(s, ip.parse().unwrap()).unwrap();
        let mut said = Vec::new();
        let _ = c.read_to_end(&mut said);
        String::from_utf8_lossy(&said).into_owned()
    }

    #[test]
    fn whatever_is_sent_nothing_but_the_page_answers() {
        for bad in ["POST / HTTP/1.1", "PUT /sensors.json HTTP/1.1", "DELETE / HTTP/1.1", "OPTIONS / HTTP/1.1", "POST /api/surecler/kapat HTTP/1.1"] {
            let said = asked("127.0.0.1", &format!("{bad}\r\nHost: localhost:8642\r\nX-Adareva: 1\r\n\r\n"));
            assert!(said.starts_with("HTTP/1.1 405"), "{bad}: {said}");
        }
        for path in ["/api/oturum", "/../config.toml", "/fonts/../../config.toml", "/fonts/%2e%2e/x", "//etc", "/sensors.json/x"] {
            let said = asked("127.0.0.1", &format!("GET {path} HTTP/1.1\r\nHost: localhost:8642\r\n\r\n"));
            assert!(said.starts_with("HTTP/1.1 404"), "{path}: {said}");
        }
        assert!(asked("127.0.0.1", "GET /sensors.json HTTP/1.1\r\nHost: evil.example:8642\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(asked("127.0.0.1", "GET /favicon.ico HTTP/1.1\r\nHost: localhost:8642\r\n\r\n").starts_with("HTTP/1.1 204"));
    }

    #[test]
    fn without_the_code_a_device_on_wifi_gets_nothing() {
        let get = |path: &str, more: &str| asked("192.168.1.77", &format!("GET {path} HTTP/1.1\r\nHost: 192.168.1.5:8642\r\nUser-Agent: Mozilla/5.0 (Linux; Android 9; SM-X000F) Chrome/79.0\r\n{more}\r\n"));
        for path in ["/sensors.json", "/kurulum", "/fonts/inter-latin-400.woff2", "/manifest.webmanifest", "/favicon.ico", "/x"] {
            let said = get(path, "");
            assert!(said.starts_with("HTTP/1.1 401") && said.ends_with("\r\n\r\n"), "{path}: {said}");
            assert!(!said.contains("Adareva-Version"), "{path}");
        }
        assert!(get("/sensors.json", "Cookie: adareva-windows=0000\r\n").starts_with("HTTP/1.1 401"));
        assert!(asked("192.168.1.77", "POST /kod HTTP/1.1\r\nHost: x\r\n\r\nno=1").starts_with("HTTP/1.1 401"));
        assert!(asked("192.168.1.77", "GET / HTTP/1.1\r\nHost: x\r\nUser-Agent: curl/8\r\n\r\n").starts_with("HTTP/1.1 401"));
        assert!(guests::code().is_none());
        let page = get("/", "");
        assert!(page.starts_with("HTTP/1.1 401") && page.contains("action=\"/kod\"") && !page.contains("sensors.json"), "{page}");
        let (code, _) = guests::code().expect("a code");
        assert!(!page.contains(&code) && !page.contains(&code.replace(' ', "")));
        assert!(get("/kod?no=x", "").starts_with("HTTP/1.1 401"));
        let said = get(&format!("/kod?no={}", code.replace(' ', "%20")), "");
        assert!(said.starts_with("HTTP/1.1 303") && said.contains("Location: /\r\n") && said.contains("HttpOnly; SameSite=Strict"), "{said}");
        let kept = said.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).and_then(|c| c.split(';').next()).unwrap().to_string();
        assert!(get("/favicon.ico", &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 204"), "in with {kept}");
        assert!(get(&format!("/kod?no={}", code.replace(' ', "")), "").starts_with("HTTP/1.1 401"), "a code lets one device in");
        let devices = guests::devices();
        guests::forget(&devices.last().expect("the device").key);
        assert!(get("/favicon.ico", &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 401"));

        assert!(get("/qr?b=", "").starts_with("HTTP/1.1 401"), "there is no picture");
        let word = guests::ticket().unwrap();
        assert!(word.len() == 32 && guests::ticket_left().is_some_and(|s| s > 290));
        assert!(get(&format!("/qr?b={}", &word[..31]), "").starts_with("HTTP/1.1 401"));
        assert!(asked("192.168.1.77", &format!("GET /qr?b={word} HTTP/1.1\r\nHost: x\r\nUser-Agent: curl/8\r\n\r\n")).starts_with("HTTP/1.1 401"), "not a browser");
        let said = get(&format!("/qr?b={word}"), "");
        assert!(said.starts_with("HTTP/1.1 200") && said.contains("location.replace('/')") && said.contains("HttpOnly; SameSite=Strict") && said.contains("no-referrer"), "{said}");
        let kept = said.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).and_then(|c| c.split(';').next()).unwrap().to_string();
        assert!(get("/sensors.json", &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 200"));
        assert!(get(&format!("/qr?b={word}"), &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 303"), "the same device again");
        assert!(guests::ticket_left().is_none() && get(&format!("/qr?b={word}"), "").starts_with("HTTP/1.1 401"), "it lets one device in");
        guests::ticket().unwrap();
        let word = guests::ticket().unwrap();
        guests::drop_ticket();
        assert!(get(&format!("/qr?b={word}"), "").starts_with("HTTP/1.1 401"), "taken off the screen");
        let devices = guests::devices();
        guests::forget(&devices.last().expect("the device").key);
    }

    #[test]
    fn it_answers_at_once_and_stops_when_dropped() {
        let ask = |port: u16| {
            let mut s = TcpStream::connect(("127.0.0.1", port))?;
            s.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: localhost\r\n\r\n")?;
            let mut answer = String::new();
            s.read_to_string(&mut answer)?;
            io::Result::Ok(answer)
        };
        for lan in [false, true] {
            let server = start(0, lan).unwrap();
            let port = server.port;
            assert!(ask(port).unwrap().starts_with("HTTP/1.1 204"));
            let since = std::time::Instant::now();
            drop(server);
            assert!(since.elapsed() < Duration::from_secs(1), "it doesn't wait for a visitor to stop");
            assert!(ask(port).is_err(), "the port is free again");
        }
    }

    #[test]
    fn a_request_line_gives_its_method_and_path() {
        assert_eq!(request_line("GET / HTTP/1.1"), Some(("GET", "/")));
        assert_eq!(request_line("GET /sensors.json?x=1 HTTP/1.1"), Some(("GET", "/sensors.json")));
        assert_eq!(request_line("HEAD /kurulum HTTP/1.0"), Some(("HEAD", "/kurulum")));
        assert_eq!(request_line("GET http://evil/ HTTP/1.1"), None, "a proxy request");
        assert_eq!(request_line("GET /"), None);
        assert_eq!(request_line(""), None);
    }

    #[test]
    #[ignore = "serves until it is ended"]
    fn a_server_on_the_bench() {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let _server = start(var("ADAREVA_PORT").parse().expect("ADAREVA_PORT"), !var("ADAREVA_WIFI").is_empty()).unwrap();
        let mut last = None;
        loop {
            let now = guests::code().map(|(digits, _)| digits);
            if now != last {
                println!("KOD {}", now.as_deref().unwrap_or("-"));
                last = now;
            }
            if !var("ADAREVA_QR").is_empty() && guests::ticket_left().is_none() {
                println!("BILET {}", guests::ticket().unwrap_or_default());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
