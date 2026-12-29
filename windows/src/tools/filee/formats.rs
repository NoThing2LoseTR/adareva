use std::path::Path;

use super::table::ALL;
use crate::i18n::tr;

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
        tr(match self {
            Family::Pictures => k!("Pictures"),
            Family::Documents => k!("Documents"),
            Family::Tables => k!("Tables and data"),
            Family::Books => k!("E-books"),
            Family::Video => k!("Video"),
            Family::Sound => k!("Sound"),
            Family::Subtitles => k!("Subtitles"),
            Family::Archives => k!("Archives"),
            Family::Others => k!("Other formats"),
        })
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

pub fn of(path: &str) -> Option<&'static Format> {
    let name = Path::new(path).file_name()?.to_string_lossy().to_lowercase();
    let ends = |e: &str| name.strip_suffix(e).is_some_and(|before| before.len() > 1 && before.ends_with('.'));
    let longest = |f: &'static Format| f.endings.iter().filter(|e| ends(e)).map(|e| e.len()).max().map(|n| (n, f));
    ALL.iter().filter(|f| f.taken()).filter_map(longest).max_by_key(|(n, _)| *n).map(|(_, f)| f)
}

pub fn of_thing(path: &str) -> Option<&'static Format> {
    of(path).filter(|_| !Path::new(path).is_dir()).or_else(|| Path::new(path).is_dir().then(|| by_id(FOLDER)).flatten())
}

impl Format {
    pub fn taken(&self) -> bool {
        self.read && self.id != PROGRAM
    }

    pub fn label(&self) -> String {
        match self.id {
            "docx" => "Word (DOCX)".into(),
            "xlsx" => "Excel (XLSX)".into(),
            "pptx" => "PowerPoint (PPTX)".into(),
            "txt" => format!("{} (TXT)", tr("Text")),
            FOLDER => tr("Unpack").into(),
            _ => self.name.into(),
        }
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

#[derive(Debug, PartialEq)]
pub struct Pack {
    pub id: &'static str,
    pub name: &'static str,
    pub mb: u32,
}

static PACKS: &[Pack] = &[
    Pack { id: "ffmpeg", name: "FFmpeg", mb: 105 },
    Pack { id: "libreoffice", name: "LibreOffice", mb: 423 },
    Pack { id: "calibre", name: "calibre", mb: 297 },
    Pack { id: "pandoc", name: "Pandoc", mb: 44 },
    Pack { id: "ghostscript", name: "Ghostscript", mb: 20 },
    Pack { id: "tesseract", name: "Tesseract", mb: 50 },
    Pack { id: "weasyprint", name: "WeasyPrint", mb: 32 },
    Pack { id: "exiftool", name: "ExifTool", mb: 11 },
    Pack { id: "whisper", name: "Whisper", mb: 157 },
    Pack { id: "upscayl-bin", name: "Upscayl", mb: 3 },
];

impl Pack {
    pub fn is_here(&self) -> bool {
        super::engine::own_data().join("engines").join(self.id).is_dir()
    }
}

pub fn pack(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.id == id)
}

pub fn usual_pack(from: &Format, to: &Format) -> Option<&'static Pack> {
    let media = |f: &Format| matches!(f.group, Group::Video | Group::Audio) && !matches!(f.id, "mid" | "musicxml");
    (media(from) || media(to) || to.id == "heic").then(|| pack("ffmpeg")).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_what_its_longest_ending_says() {
        let id = |p: &str| of(p).map(|f| f.id);
        assert_eq!(id(r"D:\Tatil\Foto.JPEG"), Some("jpg"));
        assert_eq!(id(r"D:\yedek.tar.gz"), Some("tgz"));
        assert_eq!(id(r"D:\yedek.gz"), Some("gz"));
        assert_eq!(id(r"D:\kitap.kepub.epub"), Some("kepub"));
        assert_eq!(id(r"D:\Film ığüş.mkv"), Some("mkv"));
        assert_eq!(id(r"D:\.png"), None, "a name of its own, not an ending");
        assert_eq!((id(r"D:\setup.exe"), id(r"D:\notlar"), id(r"D:\x.bilinmez")), (None, None, None));
        assert_eq!(id(r"D:\premiere.xml"), Some("xml"), "one that can only be made isn't read");
    }

    #[test]
    fn a_folder_can_be_packed() {
        let dir = std::env::temp_dir();
        assert_eq!(of_thing(&dir.to_string_lossy()).map(|f| f.id), Some(FOLDER));
        assert_eq!(of_thing(&dir.join("yok.zip").to_string_lossy()).map(|f| f.id), Some("zip"));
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

    #[test]
    fn ids_and_endings_are_there_once() {
        let mut ids: Vec<&str> = ALL.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ALL.len());
        let mut ends: Vec<&str> = ALL.iter().filter(|f| f.read).flat_map(|f| f.endings.iter().copied()).collect();
        let n = ends.len();
        ends.sort_unstable();
        ends.dedup();
        assert_eq!(ends.len(), n);
    }

    #[test]
    fn films_and_sound_need_ffmpeg() {
        let f = |id| by_id(id).unwrap();
        let need = |a, b| usual_pack(f(a), f(b)).map(|p| p.id);
        assert_eq!((need("mkv", "webm"), need("mp3", "ogg"), need("png", "heic")), (Some("ffmpeg"), Some("ffmpeg"), Some("ffmpeg")));
        assert_eq!((need("png", "webp"), need("mid", "musicxml"), need("docx", "pdf")), (None, None, None));
    }
}
