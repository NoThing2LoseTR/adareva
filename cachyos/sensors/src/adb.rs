use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(5);

fn port() -> u16 {
    std::env::var("ANDROID_ADB_SERVER_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(5037)
}

fn connect() -> io::Result<TcpStream> {
    let line = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port())), Duration::from_secs(2))?;
    line.set_nodelay(true)?;
    line.set_read_timeout(Some(ANSWER))?;
    line.set_write_timeout(Some(ANSWER))?;
    Ok(line)
}

fn ask(line: &mut TcpStream, what: &str) -> io::Result<()> {
    line.write_all(format!("{:04x}{what}", what.len()).as_bytes())?;
    okay(line)
}

fn okay(line: &mut impl Read) -> io::Result<()> {
    let mut word = [0; 4];
    line.read_exact(&mut word)?;
    match &word {
        b"OKAY" => Ok(()),
        b"FAIL" => Err(io::Error::other(text(line)?)),
        _ => Err(ErrorKind::InvalidData.into()),
    }
}

fn text(line: &mut impl Read) -> io::Result<String> {
    let mut len = [0; 4];
    line.read_exact(&mut len)?;
    let len = std::str::from_utf8(&len).ok().and_then(|l| usize::from_str_radix(l, 16).ok()).ok_or(ErrorKind::InvalidData)?;
    let mut out = vec![0; len];
    line.read_exact(&mut out)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn devices(list: &str) -> Vec<(String, String)> {
    list.lines()
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            Some((parts.next()?.to_string(), parts.next()?.to_string()))
        })
        .collect()
}

pub struct Phones(TcpStream);

impl Phones {
    pub fn watch() -> io::Result<Self> {
        let mut line = connect()?;
        ask(&mut line, "host:track-devices")?;
        line.set_read_timeout(None)?;
        Ok(Self(line))
    }

    pub fn next(&mut self) -> io::Result<Vec<(String, String)>> {
        text(&mut self.0).map(|t| devices(&t))
    }

    pub fn line(&self) -> io::Result<TcpStream> {
        self.0.try_clone()
    }
}

pub fn phones() -> io::Result<Vec<(String, String)>> {
    let mut line = connect()?;
    ask(&mut line, "host:devices")?;
    text(&mut line).map(|t| devices(&t))
}

fn open(serial: &str, service: &str) -> io::Result<TcpStream> {
    let mut line = connect()?;
    ask(&mut line, &format!("host:transport:{serial}"))?;
    ask(&mut line, service)?;
    Ok(line)
}

pub fn shell(serial: &str, script: &str) -> io::Result<TcpStream> {
    open(serial, &format!("shell:{script}"))
}

pub fn tunnel(serial: &str, port: u16) -> io::Result<()> {
    okay(&mut open(serial, &format!("reverse:forward:tcp:{port};tcp:{port}"))?)
}

pub fn no_tunnel(serial: &str, port: u16) -> io::Result<()> {
    okay(&mut open(serial, &format!("reverse:killforward:tcp:{port}"))?)
}

pub fn has_tunnel(serial: &str, port: u16) -> io::Result<bool> {
    text(&mut open(serial, "reverse:list-forward")?).map(|list| leads_here(&list, port))
}

fn leads_here(list: &str, port: u16) -> bool {
    let end = format!("tcp:{port}");
    list.lines().any(|l| l.split_whitespace().rev().take(2).filter(|w| *w == end).count() == 2)
}

pub fn reconnect(serial: &str) -> io::Result<()> {
    ask(&mut connect()?, &format!("host-serial:{serial}:reconnect"))
}

pub fn reconnect_offline() -> io::Result<()> {
    ask(&mut connect()?, "host:reconnect-offline")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_gives_serials_with_their_state() {
        assert_eq!(devices("52003f1bb4a8c4b1\tdevice\nR58M123\tunauthorized\n"), [("52003f1bb4a8c4b1".to_string(), "device".to_string()), ("R58M123".to_string(), "unauthorized".to_string())]);
        assert_eq!(devices("R58M123\tno permissions (missing udev rules?); see [http://developer.android.com]\n")[0].1, "no");
        assert!(devices("").is_empty());
    }

    #[test]
    fn a_tunnel_is_found_in_the_phones_list() {
        for there in ["(reverse) tcp:8642 tcp:8642\n", "UsbFfs tcp:9000 tcp:9000\nUsbFfs tcp:8642 tcp:8642\n"] {
            assert!(leads_here(there, 8642), "{there}");
        }
        for gone in ["", "\n", "(reverse) tcp:8642 tcp:9000\n", "(reverse) tcp:86421 tcp:86421\n", "tcp:8642"] {
            assert!(!leads_here(gone, 8642), "{gone}");
        }
    }

    #[test]
    fn answers_are_read_as_the_server_writes_them() {
        assert!(okay(&mut &b"OKAY"[..]).is_ok());
        let why = okay(&mut &b"FAIL0010device not found"[..]).unwrap_err();
        assert_eq!(why.to_string(), "device not found");
        assert_eq!(okay(&mut &b"HTTP"[..]).unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(okay(&mut &b"OK"[..]).unwrap_err().kind(), ErrorKind::UnexpectedEof);
        assert_eq!(text(&mut &b"000babc\tdevice\nmore"[..]).unwrap(), "abc\tdevice\n");
        assert_eq!(text(&mut &b"0000"[..]).unwrap(), "");
        assert!(text(&mut &b"zzzz"[..]).is_err());
    }
}
