use std::path::PathBuf;

use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
use windows::core::{PWSTR, w};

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

pub fn open_at(page: u32) {
    let file = match place(is_turkish()) {
        Ok(file) => file.to_string_lossy().into_owned(),
        Err(e) => return log::debug(&format!("the guide: {e}")),
    };
    let opened = reader().and_then(|exe| {
        let args = at_page(exe.rsplit('\\').next()?, &file, page)?;
        crate::controls::system::let_come_forward();
        std::process::Command::new(&exe).args(args).spawn().inspect_err(|e| log::debug(&format!("the guide at a page: {e}"))).ok()
    });
    if opened.is_none() {
        crate::controls::system::open(&file);
    }
}

fn reader() -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!(".pdf"), w!("open"), Some(PWSTR(buf.as_mut_ptr())), &mut len) }.ok().ok()?;
    let end = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..end])).filter(|p| !p.is_empty())
}

fn at_page(exe: &str, file: &str, page: u32) -> Option<Vec<String>> {
    let exe = exe.to_lowercase();
    match exe.trim_end_matches(".exe") {
        "msedge" | "chrome" | "brave" | "firefox" | "zen" | "librewolf" | "waterfox" | "opera" | "vivaldi" | "chromium" => Some(vec![format!("{}#page={page}", url(file))]),
        "acrobat" | "acrord32" | "foxitpdfreader" | "foxitreader" | "foxitpdfeditor" | "pdfxedit" | "pdfxcview" => Some(vec!["/A".into(), format!("page={page}"), file.into()]),
        "sumatrapdf" => Some(vec!["-page".into(), page.to_string(), file.into()]),
        _ => None,
    }
}

fn url(file: &str) -> String {
    let mut out = String::from("file:///");
    for b in file.replace('\\', "/").bytes() {
        if b.is_ascii_alphanumeric() || b"/:-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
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
    fn what_opens_pdfs_is_told_the_page_in_its_own_way() {
        let file = r"D:\Kılavuz K\Adareva\guide.pdf";
        assert_eq!(at_page("msedge.exe", file, 20), Some(vec!["file:///D:/K%C4%B1lavuz%20K/Adareva/guide.pdf#page=20".into()]));
        assert_eq!(at_page("Acrobat.exe", file, 3), Some(vec!["/A".into(), "page=3".into(), file.into()]));
        assert_eq!(at_page("SumatraPDF.exe", file, 3).unwrap()[..2], ["-page", "3"]);
        assert_eq!(at_page("OpenWith.exe", file, 3), None);
    }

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
