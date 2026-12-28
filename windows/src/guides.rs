use std::path::PathBuf;

use crate::i18n::is_turkish;
use crate::log;

fn guide(turkish: bool) -> (&'static str, &'static [u8]) {
    if turkish {
        ("Adareva-Kullanim-Kilavuzu.pdf", include_bytes!("../res/guides/guide-tr.pdf"))
    } else {
        ("Adareva-User-Guide.pdf", include_bytes!("../res/guides/guide-en.pdf"))
    }
}

pub fn open() {
    match place(is_turkish()) {
        Ok(file) => crate::controls::system::open(&file.to_string_lossy()),
        Err(e) => log::debug(&format!("the guide: {e}")),
    }
}

const OLD: [&str; 3] = ["Adareva-Kullanim-Rehberi.pdf", "Adareva-Sensor-Rehberi.pdf", "Adareva-Sensor-Guide.pdf"];

fn place(turkish: bool) -> std::io::Result<PathBuf> {
    let (name, bytes) = guide(turkish);
    let folder = crate::config::data_dir().join("guides");
    for old in OLD {
        let _ = std::fs::remove_file(folder.join(old));
    }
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
    fn it_is_a_pdf_and_lands_in_adarevas_folder() {
        let folder = crate::config::data_dir().join("guides");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(OLD[1]), b"%PDF-").unwrap();
        for turkish in [true, false] {
            let (name, bytes) = guide(turkish);
            assert!(bytes.starts_with(b"%PDF-") && bytes.len() < 3_500_000, "{name}: {}", bytes.len());
            let file = place(turkish).unwrap();
            assert!(file.ends_with(name) && std::fs::read(&file).unwrap() == bytes);
            std::fs::write(&file, b"old").unwrap();
            assert_eq!(std::fs::read(place(turkish).unwrap()).unwrap(), bytes, "a new version's takes its place");
        }
        assert!(!folder.join(OLD[1]).exists(), "the ones before it go");
        let _ = std::fs::remove_dir_all(folder);
    }
}
