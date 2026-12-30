use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::ada;
use crate::guests::{self, Knock, Wrong};
use crate::{anahtar, log, t};

const MOST_AT_ONCE: usize = 16;
const MOST_HEAD: usize = 16 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(5);

pub struct Server {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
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

pub fn start(port: u16, lan: bool) -> io::Result<Server> {
    listen(if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST }, port, serve_panel)
}

pub fn start_island(port: u16) -> io::Result<Server> {
    listen(Ipv4Addr::LOCALHOST, port, serve_island)
}

fn listen(ip: Ipv4Addr, port: u16, serve: fn(TcpStream, IpAddr) -> io::Result<()>) -> io::Result<Server> {
    let listener = TcpListener::bind(SocketAddr::from((ip, port)))?;
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let busy = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    let flag = stop.clone();
    let thread = std::thread::Builder::new().name("sensor-server".into()).spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, peer)) => {
                    let busy = &busy[usize::from(is_here(peer.ip()))];
                    if !allowed(peer.ip()) || busy.load(Ordering::SeqCst) >= MOST_AT_ONCE {
                        drop(stream);
                        continue;
                    }
                    let busy = busy.clone();
                    busy.fetch_add(1, Ordering::SeqCst);
                    let done = busy.clone();
                    let spawned = std::thread::Builder::new().name("sensor-client".into()).spawn(move || {
                        if let Err(e) = stream.set_nonblocking(false).and_then(|_| serve(stream, peer.ip())) {
                            log(&format!("sensor screen client: {e}"));
                        }
                        done.fetch_sub(1, Ordering::SeqCst);
                    });
                    if spawned.is_err() {
                        busy.fetch_sub(1, Ordering::SeqCst);
                        log("sensor screen: no thread for a client");
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => wait_for_a_client(&listener, Duration::from_millis(500)),
                Err(e) => {
                    log(&format!("sensor screen accept: {e}"));
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
    })?;
    Ok(Server { stop, thread: Some(thread) })
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}
unsafe extern "C" {
    fn poll(fds: *mut PollFd, count: std::ffi::c_ulong, timeout: i32) -> i32;
}
const POLLIN: i16 = 1;

pub fn readable(fd: i32, most: Duration) -> bool {
    let mut p = PollFd { fd, events: POLLIN, revents: 0 };
    let n = unsafe { poll(&mut p, 1, most.as_millis() as i32) };
    if n < 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
    n > 0
}

fn wait_for_a_client(listener: &TcpListener, most: Duration) {
    use std::os::fd::AsRawFd;
    readable(listener.as_raw_fd(), most);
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

const COOKIE: &str = "adareva-linux";

#[derive(Debug, Default, PartialEq)]
pub struct Head {
    pub length: usize,
    pub adareva: String,
    pub host: String,
    pub agent: String,
    pub token: Option<String>,
}

impl Head {
    fn take(&mut self, line: &str) {
        let Some((k, v)) = line.split_once(':') else { return };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => self.length = v.parse().unwrap_or(usize::MAX),
            "x-adareva" => self.adareva = v.to_string(),
            "host" => self.host = v.to_string(),
            "user-agent" => self.agent = v.to_string(),
            "cookie" => self.token = v.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('=')).map(str::to_string),
            _ => {}
        }
    }
}

pub fn query_of(line: &str) -> &str {
    line.split_whitespace().nth(1).and_then(|t| t.split_once('?')).map(|(_, q)| q.split('#').next().unwrap_or("")).unwrap_or("")
}

fn code_in(line: &str) -> String {
    crate::api::param(query_of(line), "no").unwrap_or_default().chars().filter(char::is_ascii_digit).take(12).collect()
}

const GO_ON: &str = "<!doctype html><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Adareva</title><style>html{background:#05060c}</style><noscript><meta http-equiv=\"refresh\" content=\"0;url=/\"></noscript><script>location.replace('/')</script>";

fn read_head(stream: &mut TcpStream) -> io::Result<(String, Head, Vec<u8>)> {
    let until = Instant::now() + HEAD_TIME;
    let (mut all, mut part) = (Vec::new(), [0u8; 4096]);
    let end = loop {
        if let Some(at) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || all.len() >= MOST_HEAD {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut part)? {
            0 => break all.len(),
            n => all.extend_from_slice(&part[..n]),
        }
    };
    let text = String::from_utf8_lossy(&all[..end]).into_owned();
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or_default().to_string();
    let mut head = Head::default();
    lines.for_each(|l| head.take(l));
    Ok((first, head, all.get(end + 4..).unwrap_or_default().to_vec()))
}

const MOST_BODY: usize = 256 * 1024;

fn read_body(stream: &mut TcpStream, mut body: Vec<u8>, length: usize) -> io::Result<Vec<u8>> {
    let until = Instant::now() + HEAD_TIME;
    let mut part = [0u8; 8192];
    while body.len() < length {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut part)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => body.extend_from_slice(&part[..n]),
        }
    }
    body.truncate(length);
    Ok(body)
}

fn serve_island(mut stream: TcpStream, peer: IpAddr) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let (first, head, early) = read_head(&mut stream)?;
    let Some((method, path)) = request_line(&first) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"");
    };
    if !is_here(peer) || !is_our_name(&head.host) {
        return answer(&mut stream, "403 Forbidden", "text/plain", "", b"");
    }
    let known = anahtar::is_ours(&head.adareva);
    if !known && !matches!(path, "/api/kucuk" | "/api/kare" | "/api/resim") {
        return answer(&mut stream, "403 Forbidden", "text/plain", "", b"");
    }
    if !matches!(method, "GET" | "POST") || head.length > MOST_BODY {
        return respond(&mut stream, "405 Method Not Allowed", "text/plain", b"");
    }
    if (method, path) == ("GET", "/api/ses") {
        stream.set_nodelay(true)?;
        return crate::ses::stream(&mut stream);
    }
    if (method, path) == ("GET", "/sensors.json") {
        return respond(&mut stream, "200 OK", "application/json; charset=utf-8", crate::snapshot_json().as_bytes());
    }
    let body = read_body(&mut stream, early, head.length)?;
    let reply = crate::api::handle(&crate::api::Request { method, path, query: query_of(&first), body: &body, known });
    let sent = respond(&mut stream, reply.status, reply.kind, &reply.body);
    if reply.restart {
        crate::restart();
    }
    sent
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
    let ask = |stream: &mut TcpStream, wrong| answer(stream, "401 Unauthorized", "text/html; charset=utf-8", "", guests::page(wrong).as_bytes());
    let knock = || {
        if !head.agent.starts_with("Mozilla/") {
            return None;
        }
        match guests::knock() {
            Knock::New(code) => {
                let (digits, device) = (guests::spaced(&code), guests::name_of(&head.agent));
                ada::post_code(Some(&digits), &device);
                if ada::islands() == 0 {
                    crate::notify("smartphone", &t!("Sensör ekranı kodu: {}", digits), &t!("Wi-Fi'deki {} için", device));
                }
            }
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
            match guests::enter_with_ticket(&crate::api::param(query_of(line), "b").unwrap_or_default(), &name) {
                Some(token) => {
                    ada::post_code(None, &name);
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
                    ada::post_code(None, &name);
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

fn serve_panel(mut stream: TcpStream, peer: IpAddr) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let (first, head, _) = read_head(&mut stream)?;
    let Some((method, path)) = request_line(&first) else {
        return answer(&mut stream, "400 Bad Request", "text/plain", "", b"");
    };
    if is_here(peer) {
        if !is_our_name(&head.host) {
            return answer(&mut stream, "403 Forbidden", "text/plain", "", b"");
        }
    } else if !head.token.as_deref().is_some_and(guests::knows) {
        return if method == "GET" { refuse(&mut stream, path, &first, &head) } else { answer(&mut stream, "401 Unauthorized", "text/plain", "", b"") };
    }
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, "405 Method Not Allowed", "text/plain", b"");
    }
    if let Some(name) = path.strip_prefix("/fonts/") {
        return match crate::page::FONTS.iter().find(|(n, _)| *n == name) {
            Some((_, bytes)) => respond(&mut stream, "200 OK", "font/woff2", bytes),
            None if name == "OFL.txt" => respond(&mut stream, "200 OK", "text/plain; charset=utf-8", crate::page::FONT_LICENCE.as_bytes()),
            None => respond(&mut stream, "404 Not Found", "text/plain", b""),
        };
    }
    match path {
        "/" | "/index.html" => respond(&mut stream, "200 OK", "text/html; charset=utf-8", crate::page::page().as_bytes()),
        "/sensors.json" => {
            if head.agent.contains("Android") {
                crate::usb::page_seen();
            }
            let bye = crate::usb::resting();
            if !is_here(peer) {
                page_asks(peer, bye);
            } else {
                if head.agent.contains("Android") {
                    crate::usb::page_on_cable(!first.contains("?gizli=1 "));
                }
                if first.contains("?dokun=1 ") {
                    crate::usb::tap_wanted();
                }
            }
            answer(&mut stream, "200 OK", "application/json; charset=utf-8", if bye { "X-Adareva-Bye: 1\r\n" } else { "" }, crate::snapshot_json().as_bytes())
        }
        "/kurulum" if is_here(peer) => respond(&mut stream, "200 OK", "text/html; charset=utf-8", crate::setup_page().as_bytes()),
        "/manifest.webmanifest" => respond(&mut stream, "200 OK", "application/manifest+json", crate::page::manifest().as_bytes()),
        "/icon.png" => respond(&mut stream, "200 OK", "image/png", crate::page::ICON),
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
    fn the_head_gives_what_matters_of_it() {
        let h = head(&["Host: 127.0.0.1:8643", "content-length: 42", "X-Adareva: abc", "Origin: https://evil.example", "User-Agent: Mozilla/5.0 (Linux; Android 9; SM-X000F)", "Cookie: a=b; adareva-linux=abc123; adareva-windows=zzz"]);
        assert_eq!(h, Head { length: 42, adareva: "abc".into(), host: "127.0.0.1:8643".into(), agent: "Mozilla/5.0 (Linux; Android 9; SM-X000F)".into(), token: Some("abc123".into()) });
        assert_eq!(head(&["Content-Length: -5"]).length, usize::MAX, "no length is too long, not none");
        assert_eq!(head(&["Cookie: adareva-linuxx=1; x=adareva-linux=2"]).token, None);
        assert_eq!(query_of("GET /api/is?no=3 HTTP/1.1"), "no=3");
        assert_eq!(query_of("GET /api/is HTTP/1.1"), "");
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

    fn asked(serve: fn(TcpStream, IpAddr) -> io::Result<()>, ip: &str, request: &str) -> String {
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
    fn whatever_a_phone_sends_nothing_but_the_page_answers() {
        anahtar::begin();
        for bad in ["POST / HTTP/1.1", "PUT /sensors.json HTTP/1.1", "DELETE / HTTP/1.1", "OPTIONS / HTTP/1.1", "POST /api/surecler/kapat HTTP/1.1", "POST /api/bakim/baslat HTTP/1.1"] {
            let said = asked(serve_panel, "127.0.0.1", &format!("{bad}\r\nHost: localhost:8642\r\nX-Adareva: {}\r\n\r\n", anahtar::ours()));
            assert!(said.starts_with("HTTP/1.1 405"), "{bad}: {said}");
        }
        for path in ["/api/oturum", "/api/veri?ad=notlar", "/api/kucuk?yol=/etc/passwd", "/api/kare?yol=/etc/passwd", "/api/resim?ad=ps-1", "/api/film", "/../config", "/fonts/../../sensors.conf", "/fonts/%2e%2e/x", "//etc", "/sensors.json/x"] {
            let said = asked(serve_panel, "127.0.0.1", &format!("GET {path} HTTP/1.1\r\nHost: localhost:8642\r\nX-Adareva: {}\r\n\r\n", anahtar::ours()));
            assert!(said.starts_with("HTTP/1.1 404"), "{path}: {said}");
        }
        assert!(asked(serve_panel, "127.0.0.1", "GET /sensors.json HTTP/1.1\r\nHost: evil.example:8642\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(asked(serve_panel, "127.0.0.1", "GET /favicon.ico HTTP/1.1\r\nHost: localhost:8642\r\n\r\n").starts_with("HTTP/1.1 204"));
    }

    #[test]
    fn the_island_is_answered_only_with_its_key() {
        let ask = |ip: &str, host: &str, key: &str| asked(serve_island, ip, &format!("GET /api/oturum HTTP/1.1\r\nHost: {host}\r\nX-Adareva: {key}\r\n\r\n"));
        anahtar::begin();
        let key = anahtar::ours();
        assert!(ask("127.0.0.1", "127.0.0.1:8643", key).starts_with("HTTP/1.1 200"));
        assert!(ask("127.0.0.1", "127.0.0.1:8643", "1").starts_with("HTTP/1.1 403"), "what it was before");
        assert!(ask("127.0.0.1", "127.0.0.1:8643", "").starts_with("HTTP/1.1 403"));
        assert!(ask("127.0.0.1", "evil.example", key).starts_with("HTTP/1.1 403"));
        assert!(ask("192.168.1.7", "127.0.0.1:8643", key).starts_with("HTTP/1.1 403"));
        assert!(asked(serve_island, "127.0.0.1", "GET /sensors.json HTTP/1.1\r\nHost: localhost\r\n\r\n").starts_with("HTTP/1.1 403"));
        let body = r#"{"sekme":"../x"}"#;
        let said = asked(serve_island, "127.0.0.1", &format!("POST /api/ada HTTP/1.1\r\nHost: localhost\r\nX-Adareva: {key}\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
        assert!(said.starts_with("HTTP/1.1 400") && said.contains("sekme"), "{said}");
        for length in ["999999999", "-1", "x"] {
            assert!(asked(serve_island, "127.0.0.1", &format!("POST /api/ada HTTP/1.1\r\nHost: localhost\r\nX-Adareva: {key}\r\nContent-Length: {length}\r\n\r\n")).starts_with("HTTP/1.1 405"), "{length}");
        }
    }

    #[test]
    fn without_the_code_a_device_on_wifi_gets_nothing() {
        let _one = crate::api::tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!("adareva-misafir-{}", std::process::id()));
        unsafe { std::env::set_var("XDG_DATA_HOME", &home) };
        let get = |path: &str, more: &str| asked(serve_panel, "192.168.1.77", &format!("GET {path} HTTP/1.1\r\nHost: 192.168.1.5:8642\r\nUser-Agent: Mozilla/5.0 (Linux; Android 9; SM-X000F) Chrome/79.0\r\n{more}\r\n"));
        for path in ["/sensors.json", "/kurulum", "/fonts/inter-latin-400.woff2", "/manifest.webmanifest", "/favicon.ico", "/api/oturum", "/x"] {
            let said = get(path, "");
            assert!(said.starts_with("HTTP/1.1 401") && said.ends_with("\r\n\r\n"), "{path}: {said}");
            assert!(!said.contains("Adareva-Version"), "{path}");
        }
        assert!(get("/sensors.json", "Cookie: adareva-linux=0000\r\n").starts_with("HTTP/1.1 401"));
        assert!(asked(serve_panel, "192.168.1.77", "POST /kod HTTP/1.1\r\nHost: x\r\n\r\nno=1").starts_with("HTTP/1.1 401"));
        assert!(asked(serve_panel, "192.168.1.77", "GET / HTTP/1.1\r\nHost: x\r\nUser-Agent: curl/8\r\n\r\n").starts_with("HTTP/1.1 401"));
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
        assert!(get("/api/oturum", &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 404"), "it can only look");
        assert!(get(&format!("/kod?no={}", code.replace(' ', "")), "").starts_with("HTTP/1.1 401"), "a code lets one device in");
        let devices = guests::devices();
        let file = std::fs::read_to_string(home.join("adareva/panel-cihazlari.json")).unwrap();
        assert!(!file.contains(kept.split_once('=').unwrap().1), "the file lets nobody in");
        guests::forget(&devices.last().expect("the device").key);
        assert!(get("/favicon.ico", &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 401"));

        assert!(get("/qr?b=", "").starts_with("HTTP/1.1 401"), "there is no picture");
        assert!(guests::picture("8.8.8.8".parse().unwrap(), 8642).is_none() && guests::ticket_left().is_none(), "only at home");
        let word = guests::ticket().unwrap();
        assert!(word.len() == 32 && guests::ticket_left().is_some_and(|s| s > 290));
        assert!(get(&format!("/qr?b={}", &word[..31]), "").starts_with("HTTP/1.1 401"));
        assert!(asked(serve_panel, "192.168.1.77", &format!("GET /qr?b={word} HTTP/1.1\r\nHost: x\r\nUser-Agent: curl/8\r\n\r\n")).starts_with("HTTP/1.1 401"), "not a browser");
        let said = get(&format!("/qr?b={word}"), "");
        assert!(said.starts_with("HTTP/1.1 200") && said.contains("location.replace('/')") && said.contains("HttpOnly; SameSite=Strict") && said.contains("no-referrer"), "{said}");
        let kept = said.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).and_then(|c| c.split(';').next()).unwrap().to_string();
        assert!(get("/favicon.ico", &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 204"));
        assert!(get(&format!("/qr?b={word}"), &format!("Cookie: {kept}\r\n")).starts_with("HTTP/1.1 303"), "the same device again");
        assert!(guests::ticket_left().is_none() && get(&format!("/qr?b={word}"), "").starts_with("HTTP/1.1 401"), "it lets one device in");
        let old = guests::ticket().unwrap();
        let word = guests::ticket().unwrap();
        assert!(get(&format!("/qr?b={old}"), "").starts_with("HTTP/1.1 401"), "a newer picture is shown");
        guests::drop_ticket();
        assert!(get(&format!("/qr?b={word}"), "").starts_with("HTTP/1.1 401"), "taken off the screen");
        let _ = std::fs::remove_dir_all(&home);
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
}
