use std::path::Path;

use super::table::ALL;
use crate::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Image,
    Vector,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Hwp,
    Text,
    Ebook,
    Video,
    Audio,
    Subtitle,
    Archive,
    Cad,
    Font,
    Data,
    Model,
    Geo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Pictures,
    Documents,
    Tables,
    Books,
    Video,
    Sound,
    Subtitles,
    Archives,
    Others,
}

impl Family {
    pub const ALL: [Family; 9] = [
        Family::Pictures,
        Family::Documents,
        Family::Tables,
        Family::Books,
        Family::Video,
        Family::Sound,
        Family::Subtitles,
        Family::Archives,
        Family::Others,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Family::Pictures => t!("Resimler"),
            Family::Documents => t!("Belgeler"),
            Family::Tables => t!("Tablolar ve veri"),
            Family::Books => t!("E-kitaplar"),
            Family::Video => t!("Video"),
            Family::Sound => t!("Ses"),
            Family::Subtitles => t!("Altyazılar"),
            Family::Archives => t!("Arşivler"),
            Family::Others => t!("Diğer biçimler"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Family::Pictures => t!("resim"),
            Family::Video => "film",
            Family::Sound => "muzik",
            Family::Archives => "raf",
            _ => "notlar",
        }
    }
}

impl Group {
    pub fn family(self) -> Family {
        match self {
            Group::Image | Group::Vector => Family::Pictures,
            Group::Pdf | Group::Document | Group::Presentation | Group::Hwp | Group::Text => Family::Documents,
            Group::Spreadsheet | Group::Data => Family::Tables,
            Group::Ebook => Family::Books,
            Group::Video => Family::Video,
            Group::Audio => Family::Sound,
            Group::Subtitle => Family::Subtitles,
            Group::Archive => Family::Archives,
            Group::Cad | Group::Font | Group::Model | Group::Geo => Family::Others,
        }
    }
}

pub struct Format {
    pub id: &'static str,
    pub name: &'static str,
    pub group: Group,
    pub endings: &'static [&'static str],
    pub made: bool,
    pub read: bool,
}

impl PartialEq for Format {
    fn eq(&self, other: &Format) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id)
    }
}

pub const FOLDER: &str = "folder";
const PROGRAM: &str = "exe";

pub fn by_id(id: &str) -> Option<&'static Format> {
    ALL.iter().find(|f| f.id == id)
}

pub fn of(path: &Path) -> Option<&'static Format> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let ends = |e: &str| name.strip_suffix(e).is_some_and(|before| before.len() > 1 && before.ends_with('.'));
    let longest = |f: &'static Format| f.endings.iter().filter(|e| ends(e)).map(|e| e.len()).max().map(|n| (n, f));
    ALL.iter().filter(|f| f.read && f.id != PROGRAM).filter_map(longest).max_by_key(|(n, _)| *n).map(|(_, f)| f)
}

pub fn of_thing(path: &Path) -> Option<&'static Format> {
    if path.is_dir() { by_id(FOLDER) } else { of(path) }
}

impl Format {
    pub fn label(&self) -> (&'static str, Option<&'static str>) {
        match self.id {
            "docx" => ("Word", Some("docx")),
            "xlsx" => ("Excel", Some("xlsx")),
            "pptx" => ("PowerPoint", Some("pptx")),
            "txt" => (t!("Metin"), Some("txt")),
            FOLDER => (t!("Klasöre çıkar"), None),
            _ => (self.name, None),
        }
    }

    pub fn wordless(&self) -> bool {
        matches!(self.group, Group::Image | Group::Video)
    }

    pub fn ending(&self) -> &'static str {
        self.endings.first().copied().unwrap_or_default()
    }

    pub fn wanted(&self) -> &'static [&'static str] {
        match (self.id, self.group) {
            (FOLDER, _) => &["zip", "7z", "iso", "tgz"],
            ("mid", _) => &["musicxml"],
            ("musicxml", _) => &[],
            (_, Group::Image) => &["jpg", "png", "webp", "pdf", "gif", "ico", "avif", "heic", "tiff", "bmp", "svg"],
            (_, Group::Vector) => &["pdf", "png", "jpg", "webp"],
            (_, Group::Pdf) => &["docx", "jpg", "png", "xlsx", "pptx", "txt", "tiff"],
            (_, Group::Document) => &["pdf", "docx", "txt", "html", "epub"],
            (_, Group::Hwp) => &["pdf", "docx", "txt", "html", "png"],
            (_, Group::Spreadsheet) => &["pdf", "xlsx", "csv", "ods", "json", "html"],
            (_, Group::Presentation) => &["pdf", "jpg", "png", "docx", "md"],
            (_, Group::Text) => &["pdf", "docx", "txt", "epub"],
            (_, Group::Ebook) => &["pdf", "epub", "docx", "txt", "html"],
            (_, Group::Video) => &["mp4", "mkv", "mov", "webm", "avi", "gif", "mp3", "m4a", "wav"],
            (_, Group::Audio) => &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aac"],
            (_, Group::Subtitle) => &["srt", "ass", "vtt", "txt"],
            (_, Group::Archive) => &[FOLDER, "zip", "7z", "tar", "tgz"],
            (_, Group::Cad) => &["pdf", "svg", "png", "dxf", "dwg"],
            (_, Group::Font) => &["ttf", "otf", "woff", "woff2"],
            (_, Group::Data) => &["json", "csv", "xlsx", "yaml", "xml", "toml"],
            (_, Group::Model) => &["glb", "stl", "obj", "3mf", "ply", "png"],
            (_, Group::Geo) => &["geojson", "kml", "gpx", "shp", "csv", "xlsx"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_what_its_longest_ending_says() {
        let id = |p: &str| of(Path::new(p)).map(|f| f.id);
        assert_eq!(id("/a/Tatil/Foto.JPEG"), Some("jpg"));
        assert_eq!(id("/a/yedek.tar.gz"), Some("tgz"));
        assert_eq!(id("/a/yedek.gz"), Some("gz"));
        assert_eq!(id("/a/Film ığüş.mkv"), Some("mkv"));
        assert_eq!(id("/a/.png"), None, "a name of its own, not an ending");
        assert_eq!((id("/a/setup.exe"), id("/a/notlar"), id("/a/x.bilinmez")), (None, None, None));
    }

    #[test]
    fn a_folder_can_be_packed() {
        let dir = std::env::temp_dir();
        assert_eq!(of_thing(&dir).map(|f| f.id), Some(FOLDER));
        assert_eq!(of_thing(&dir.join("yok.zip")).map(|f| f.id), Some("zip"));
    }

    #[test]
    fn everything_wanted_can_be_made() {
        for f in ALL.iter().filter(|f| f.read) {
            for id in f.wanted() {
                let to = by_id(id).unwrap_or_else(|| panic!("{} wants {id}", f.id));
                assert!(to.made, "{} -> {id}", f.id);
            }
        }
    }
}
