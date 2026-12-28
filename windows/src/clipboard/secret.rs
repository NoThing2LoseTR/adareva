use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

const PREFIX: &str = "dpapi:";

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
}

fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        v
    }
}

pub fn protect(bytes: &[u8], on: bool) -> Option<Vec<u8>> {
    let input = blob(bytes);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if on {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
    }
    .ok()?;
    Some(take(out))
}

pub fn seal(text: &str) -> Option<String> {
    let bytes = protect(text.as_bytes(), true)?;
    Some(format!("{PREFIX}{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

pub fn is_sealed(s: &str) -> bool {
    s.starts_with(PREFIX)
}

pub fn unseal(sealed: &str) -> Option<String> {
    let hex = sealed.strip_prefix(PREFIX)?;
    if hex.len() % 2 != 0 || !hex.is_ascii() {
        return None;
    }
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect::<Option<_>>()?;
    String::from_utf8(protect(&bytes, false)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_round_trips_and_hides_the_text() {
        let s = seal("hunter2").unwrap();
        assert!(s.starts_with(PREFIX));
        assert!(!s.contains("hunter2"));
        assert_eq!(unseal(&s).as_deref(), Some("hunter2"));
    }

    #[test]
    fn unseal_rejects_tampered_or_plain_text() {
        assert_eq!(unseal("hunter2"), None);
        assert_eq!(unseal("dpapi:zz"), None);
        assert_eq!(unseal("dpapi:a\u{e9}a"), None);
        let mut s = seal("x").unwrap();
        let tail = if s.ends_with("00") { "ff" } else { "00" };
        s.replace_range(s.len() - 2.., tail);
        assert_eq!(unseal(&s), None);
    }
}
