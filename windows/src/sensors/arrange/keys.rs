use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS};
use windows::Win32::System::Registry::{
    HKEY, KEY_ALL_ACCESS, KEY_READ, REG_DWORD, REG_MULTI_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCopyTreeW,
    RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result};

pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

impl Key {
    pub fn open(root: HKEY, path: &str) -> Option<Key> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) }.is_ok().then_some(Key(key))
    }

    pub fn make(root: HKEY, path: &str) -> Result<Key> {
        let mut key = HKEY::default();
        unsafe { RegCreateKeyExW(root, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut key, None) }.ok()?;
        Ok(Key(key))
    }

    pub fn within(&self, path: &str) -> Result<Key> {
        Key::make(self.0, path)
    }

    pub fn number(&self, name: &str) -> Option<u32> {
        let (mut v, mut len) = (0u32, 4u32);
        unsafe { RegGetValueW(self.0, None, &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut len)) }.is_ok().then_some(v)
    }

    pub fn set_number(&self, name: &str, v: u32) -> Result<()> {
        self.set(name, REG_DWORD, &v.to_le_bytes())
    }

    pub fn texts(&self, name: &str) -> Vec<String> {
        let (name, kinds, mut len) = (HSTRING::from(name), RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ, 0u32);
        let words = unsafe {
            if RegGetValueW(self.0, None, &name, kinds, None, None, Some(&mut len)).is_err() {
                return Vec::new();
            }
            let mut words = vec![0u16; (len as usize).div_ceil(2)];
            if RegGetValueW(self.0, None, &name, kinds, None, Some(words.as_mut_ptr().cast()), Some(&mut len)).is_err() {
                return Vec::new();
            }
            words.truncate(len as usize / 2);
            words
        };
        words.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }

    pub fn set_text(&self, name: &str, text: &str) -> Result<()> {
        self.set(name, REG_SZ, &bytes(text.encode_utf16().chain([0])))
    }

    pub fn set_texts(&self, name: &str, all: &[String]) -> Result<()> {
        self.set(name, REG_MULTI_SZ, &bytes(all.iter().flat_map(|s| s.encode_utf16().chain([0])).chain([0])))
    }

    fn set(&self, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
        unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, kind, Some(data)) }.ok()
    }

    pub fn forget(&self, name: &str) -> Result<()> {
        match unsafe { RegDeleteValueW(self.0, &HSTRING::from(name)) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            r => r.ok(),
        }
    }

    pub fn subkeys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            match unsafe { RegEnumKeyExW(self.0, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) } {
                r if r == ERROR_NO_MORE_ITEMS => break,
                r if r.is_err() => break,
                _ => out.push(String::from_utf16_lossy(&name[..len as usize])),
            }
        }
        out
    }
}

fn bytes(words: impl Iterator<Item = u16>) -> Vec<u8> {
    words.flat_map(u16::to_le_bytes).collect()
}

pub fn is_there(root: HKEY, path: &str) -> bool {
    Key::open(root, path).is_some()
}

pub fn remove(root: HKEY, path: &str) -> Result<()> {
    match unsafe { RegDeleteTreeW(root, &HSTRING::from(path)) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        r => r.ok(),
    }
}

pub fn copy(from: (HKEY, &str), to: (HKEY, &str)) -> Result<()> {
    remove(to.0, to.1)?;
    let target = Key::make(to.0, to.1)?;
    match Key::open(from.0, from.1) {
        Some(source) => unsafe { RegCopyTreeW(source.0, PCWSTR::null(), target.0) }.ok(),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER as ME;

    #[test]
    fn what_is_written_is_read_and_moves_with_all_in_it() {
        const AT: &str = r"Software\AdarevaDeneme-anahtar";
        remove(ME, AT).unwrap();
        let k = Key::make(ME, AT).unwrap();
        k.set_number("n", 7).unwrap();
        k.set_text("t", "Kasa fanı").unwrap();
        k.set_texts("l", &["bir\tiki".into(), "üç".into()]).unwrap();
        k.within("a\\b").unwrap().set_number("m", 9).unwrap();
        assert_eq!((k.number("n"), k.number("yok"), k.texts("t"), k.texts("l")), (Some(7), None, vec!["Kasa fanı".to_string()], vec!["bir\tiki".to_string(), "üç".to_string()]));
        assert!(k.texts("yok").is_empty());
        copy((ME, AT), (ME, r"Software\AdarevaDeneme-kopya")).unwrap();
        k.forget("n").unwrap();
        k.forget("n").unwrap();
        assert_eq!(k.number("n"), None);
        let c = Key::open(ME, r"Software\AdarevaDeneme-kopya").unwrap();
        assert_eq!((c.number("n"), c.subkeys(), Key::open(ME, r"Software\AdarevaDeneme-kopya\a\b").unwrap().number("m")), (Some(7), vec!["a".to_string()], Some(9)));
        copy((ME, r"Software\AdarevaDeneme-yok"), (ME, r"Software\AdarevaDeneme-kopya")).unwrap();
        assert!(Key::open(ME, r"Software\AdarevaDeneme-kopya").unwrap().subkeys().is_empty(), "nothing copied leaves nothing");
        for p in [AT, r"Software\AdarevaDeneme-kopya"] {
            remove(ME, p).unwrap();
            assert!(!is_there(ME, p));
        }
    }
}
