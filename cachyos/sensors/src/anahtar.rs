use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::OnceLock;

pub fn port(port: u16) -> u16 {
    port.checked_add(1).unwrap_or(port - 1)
}

pub fn doors() -> Option<(u16, u16)> {
    let text = std::fs::read_to_string(folder().join("kapi")).ok()?;
    let mut n = text.split_whitespace().map(str::parse);
    Some((n.next()?.ok()?, n.next()?.ok()?))
}

pub fn tell_doors(island: u16, panel: u16) {
    let file = folder().join("kapi");
    let tmp = file.with_extension("yeni");
    let made = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder());
    if let Err(e) = made.and_then(|()| std::fs::write(&tmp, format!("{island} {panel}\n"))).and_then(|()| std::fs::rename(&tmp, &file)) {
        crate::log(&format!("{}: {e}", file.display()));
    }
}

pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).ok().map(|_| b)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn uid() -> u32 {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

pub fn folder() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_absolute()).unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", uid()))).join("adareva")
}

fn valid(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn read() -> Option<String> {
    let f = std::fs::File::open(folder().join("anahtar")).ok()?;
    let m = f.metadata().ok()?;
    if m.uid() != uid() || m.permissions().mode() & 0o077 != 0 {
        return None;
    }
    let mut key = String::new();
    Read::take(&f, 200).read_to_string(&mut key).ok()?;
    let key = key.trim().to_string();
    valid(&key).then_some(key)
}

fn make() -> std::io::Result<String> {
    let key = random::<32>().map(|b| hex(&b)).ok_or(std::io::ErrorKind::Other)?;
    let dir = folder();
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let (file, tmp) = (dir.join("anahtar"), dir.join(format!("anahtar.{}", std::process::id())));
    let _ = std::fs::remove_file(&tmp);
    let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(key.as_bytes())?;
    std::fs::rename(&tmp, &file)?;
    Ok(key)
}

static KEY: OnceLock<String> = OnceLock::new();

pub fn drop_old() {
    let _ = std::fs::remove_file(folder().join("anahtar"));
    let _ = std::fs::remove_file(folder().join("kapi"));
}

pub fn begin() {
    KEY.get_or_init(|| {
        make().map_err(|e| crate::log(&format!("the island's key: {e}"))).ok().or_else(|| random::<32>().map(|b| hex(&b))).unwrap_or_default()
    });
}

pub fn ours() -> &'static str {
    KEY.get().map_or("", String::as_str)
}

pub fn is_ours(key: &str) -> bool {
    valid(ours()) && same(key.as_bytes(), ours().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_the_users_alone() {
        let _one = crate::api::tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("adareva-anahtar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("XDG_RUNTIME_DIR", &dir) };
        assert_eq!(read(), None);
        let key = make().unwrap();
        assert!(valid(&key));
        assert_eq!(read().as_deref(), Some(key.as_str()));
        let file = dir.join("adareva/anahtar");
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&file), mode(&dir.join("adareva"))), (0o600, 0o700));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(read(), None);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(&file, "kisa").unwrap();
        assert_eq!(read(), None);
        assert_ne!(make().unwrap(), key, "a new one each time");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_islands_port_is_the_next_one() {
        assert_eq!((port(8642), port(65535)), (8643, 65534));
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"abcd") && !same(b"", b"a"));
    }
}
