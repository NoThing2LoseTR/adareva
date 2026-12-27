use std::path::PathBuf;

use crate::i18n::is_turkish;
use crate::log;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guide {
    Use,
    Sensors,
}

impl Guide {
    fn file(self, turkish: bool) -> (&'static str, &'static [u8]) {
        match (self, turkish) {
            (Guide::Use, true) => ("Adareva-Kullanim-Rehberi.pdf", include_bytes!("../res/guides/guide-tr.pdf")),
            (Guide::Use, false) => ("Adareva-User-Guide.pdf", include_bytes!("../res/guides/guide-en.pdf")),
            (Guide::Sensors, true) => ("Adareva-Sensor-Rehberi.pdf", include_bytes!("../res/guides/sensors-tr.pdf")),
            (Guide::Sensors, false) => ("Adareva-Sensor-Guide.pdf", include_bytes!("../res/guides/sensors-en.pdf")),
        }
    }
}

pub fn open(which: Guide) {
    match place(which, is_turkish()) {
        Ok(file) => crate::controls::system::open(&file.to_string_lossy()),
        Err(e) => log::debug(&format!("the guide: {e}")),
    }
}

fn place(which: Guide, turkish: bool) -> std::io::Result<PathBuf> {
    let (name, bytes) = which.file(turkish);
    let folder = crate::config::data_dir().join("guides");
    let file = folder.join(name);
    if std::fs::read(&file).is_ok_and(|b| b == bytes) {
        return Ok(file);
    }
    std::fs::create_dir_all(&folder)?;
    std::fs::write(&file, bytes)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_a_pdf_and_lands_in_adarevas_folder() {
        for which in [Guide::Use, Guide::Sensors] {
            for turkish in [true, false] {
                let (name, bytes) = which.file(turkish);
                assert!(bytes.starts_with(b"%PDF-") && bytes.len() < 2_500_000, "{name}: {}", bytes.len());
                let file = place(which, turkish).unwrap();
                assert!(file.ends_with(name) && std::fs::read(&file).unwrap() == bytes);
                std::fs::write(&file, b"old").unwrap();
                assert_eq!(std::fs::read(place(which, turkish).unwrap()).unwrap(), bytes, "a new version's takes its place");
            }
        }
        let _ = std::fs::remove_dir_all(crate::config::data_dir().join("guides"));
    }
}
