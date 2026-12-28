use std::io;
use std::path::Path;
use std::thread::JoinHandle;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::clipboard::secret::protect;
use crate::log;
use crate::store::STORE;

const SEALED: &[u8] = b"sealed:";

pub fn write(file: &Path, bytes: Vec<u8>) -> io::Result<()> {
    let bytes = if STORE { sealed(&bytes).ok_or_else(|| io::Error::other("not encrypted"))? } else { bytes };
    write_plain(file, &bytes)
}

pub fn write_plain(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut new = file.as_os_str().to_owned();
    new.push(".tmp");
    std::fs::write(&new, bytes)?;
    std::fs::rename(&new, file)
}

pub fn read(file: &Path) -> io::Result<Vec<u8>> {
    let bytes = std::fs::read(file)?;
    match bytes.strip_prefix(SEALED) {
        Some(s) => protect(s, false).ok_or_else(|| io::Error::other("another account's")),
        None => Ok(bytes),
    }
}

fn sealed(bytes: &[u8]) -> Option<Vec<u8>> {
    Some([SEALED, &protect(bytes, true)?].concat())
}

pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    let bytes = match read(file) {
        Ok(b) => b,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                log::debug(&format!("reading {} failed: {e}", file.display()));
                let _ = std::fs::copy(file, file.with_extension("bad"));
            }
            return T::default();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        log::debug(&format!("{} is damaged: {e}", file.display()));
        let _ = std::fs::rename(file, file.with_extension("bad"));
        T::default()
    })
}

pub fn save<T: Serialize>(file: &Path, v: &T) -> io::Result<()> {
    write(file, serde_json::to_vec(v)?)
}

#[derive(Default)]
pub struct Saver(Option<JoinHandle<io::Result<()>>>);

impl Saver {
    pub fn busy(&self) -> bool {
        self.0.as_ref().is_some_and(|s| !s.is_finished())
    }

    pub fn start(&mut self, save: impl FnOnce() -> io::Result<()> + Send + 'static) -> io::Result<()> {
        let before = self.wait();
        self.0 = Some(std::thread::Builder::new().name("save".into()).spawn(save)?);
        before
    }

    pub fn result(&mut self) -> io::Result<()> {
        if self.busy() { Ok(()) } else { self.wait() }
    }

    pub fn wait(&mut self) -> io::Result<()> {
        self.0.take().map_or(Ok(()), |s| s.join().unwrap_or_else(|_| Err(io::Error::other("saving stopped"))))
    }
}

#[cfg(test)]
pub fn test_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("adareva-{name}-{}.json", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_file_reads_as_it_was() {
        let file = test_file("sealed");
        std::fs::write(&file, sealed(br#"["secret"]"#).unwrap()).unwrap();
        assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains("secret"));
        assert_eq!(load::<Vec<String>>(&file), ["secret"]);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_saver_doesnt_hold_up_its_caller_and_tells_once_how_it_went() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let mut s = Saver::default();
        assert!(!s.busy() && s.wait().is_ok(), "nothing to save yet");
        s.start(move || wait.recv().map_err(io::Error::other)).unwrap();
        assert!(s.busy() && s.result().is_ok(), "still going");
        drop(go);
        assert!(s.wait().is_err());
        assert!(!s.busy() && s.result().is_ok(), "told already");
    }

    #[test]
    fn what_is_saved_comes_back_and_a_damaged_file_is_kept() {
        let file = test_file("kept");
        assert_eq!(load::<Vec<String>>(&file), Vec::<String>::new());
        save(&file, &["চা", "b"]).unwrap();
        assert_eq!(load::<Vec<String>>(&file), ["চা", "b"]);
        std::fs::write(&file, "[\"cut o").unwrap();
        assert_eq!(load::<Vec<String>>(&file), Vec::<String>::new());
        let bad = file.with_extension("bad");
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[\"cut o");
        std::fs::remove_file(&bad).unwrap();
    }
}
