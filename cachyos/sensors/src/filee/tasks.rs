use super::super::film::plan::Goal;
use super::formats::{FOLDER, Format};

#[derive(Debug)]
pub struct Task {
    pub id: &'static str,
    of: &'static [&'static str],
    pub least: usize,
    pub ending: Option<&'static str>,
    pub needs: &'static [&'static str],
    pub main: bool,
    pub smaller: bool,
    pub goal: Option<Goal>,
}

impl PartialEq for Task {
    fn eq(&self, other: &Task) -> bool {
        self.id == other.id
    }
}

const PICTURE: &[&str] = &["jpg", "png", "webp", "heic", "avif", "tiff", "bmp", "gif", "ico"];
const CLEAR: &[&str] = &["png", "webp", "heic", "avif", "tiff", "gif", "ico"];
const PDF: &[&str] = &["pdf"];
const FILM: &[&str] = &["mp4", "mkv", "mov", "webm", "avi", "wmv", "flv", "m4v", "3gp", "m2ts", "mpg", "ts"];
const SOUND: &[&str] = &["mp3", "wav", "flac", "m4a", "ogg", "opus", "aac", "wma"];
const TELLING: &[&str] = &["mp4", "mkv", "mov", "webm", "avi", "wmv", "flv", "m4v", "3gp", "mp3", "wav", "flac", "m4a", "ogg", "opus", "aac", "wma"];
const FFMPEG: &[&str] = &["ffmpeg"];

pub const EDIT: &str = "edit-video";
pub const OURS: [&str; 6] = [EDIT, "for-whatsapp", "for-youtube", "for-discord", "for-mail", "no-sound"];

const PLAIN: Task = Task { id: "", of: &[], least: 1, ending: None, needs: &[], main: false, smaller: false, goal: None };

pub static ALL: &[Task] = &[
    Task { id: "compress-image", of: PICTURE, main: true, smaller: true, ..PLAIN },
    Task { id: "half-size", of: PICTURE, main: true, ..PLAIN },
    Task { id: "merge-images", of: PICTURE, least: 2, main: true, ..PLAIN },
    Task { id: "rotate-left", of: PICTURE, main: true, ..PLAIN },
    Task { id: "rotate-right", of: PICTURE, main: true, ..PLAIN },
    Task { id: "clean-picture", of: PICTURE, main: true, ..PLAIN },
    Task { id: "remove-background", of: PICTURE, ending: Some("png"), ..PLAIN },
    Task { id: "trim-transparent", of: CLEAR, ..PLAIN },
    Task { id: "grayscale", of: PICTURE, ..PLAIN },
    Task { id: "flip-horizontal", of: PICTURE, ..PLAIN },
    Task { id: "double-size", of: PICTURE, ..PLAIN },
    Task { id: "video-from-images", of: PICTURE, least: 2, ending: Some("mp4"), needs: FFMPEG, ..PLAIN },
    Task { id: "compress-pdf", of: PDF, main: true, smaller: true, ..PLAIN },
    Task { id: "pdf-split", of: PDF, main: true, ..PLAIN },
    Task { id: "pdf-rotate-left", of: PDF, main: true, ..PLAIN },
    Task { id: "pdf-rotate-right", of: PDF, main: true, ..PLAIN },
    Task { id: "clean-scan", of: PDF, ..PLAIN },
    Task { id: "searchable-pdf", of: PDF, needs: &["tesseract"], ..PLAIN },
    Task { id: "pdf-nup-2", of: PDF, ..PLAIN },
    Task { id: "pdf-long-image", of: PDF, ending: Some("png"), ..PLAIN },
    Task { id: "clean-pdf", of: PDF, ..PLAIN },
    Task { id: EDIT, of: FILM, ending: Some("mp4"), needs: FFMPEG, main: true, ..PLAIN },
    Task { id: "for-whatsapp", of: FILM, ending: Some("mp4"), needs: FFMPEG, main: true, goal: Some(Goal::WhatsApp), ..PLAIN },
    Task { id: "for-youtube", of: FILM, ending: Some("mp4"), needs: FFMPEG, main: true, goal: Some(Goal::YouTube), ..PLAIN },
    Task { id: "for-discord", of: FILM, ending: Some("mp4"), needs: FFMPEG, main: true, goal: Some(Goal::Discord), ..PLAIN },
    Task { id: "for-mail", of: FILM, ending: Some("mp4"), needs: FFMPEG, main: true, goal: Some(Goal::Mail), ..PLAIN },
    Task { id: "no-sound", of: FILM, ending: Some("mp4"), needs: FFMPEG, main: true, ..PLAIN },
    Task { id: "merge-videos", of: FILM, least: 2, ending: Some("mp4"), needs: FFMPEG, main: true, ..PLAIN },
    Task { id: "compress-video", of: FILM, ending: Some("mp4"), needs: FFMPEG, smaller: true, ..PLAIN },
    Task { id: "crop-video-9-16", of: FILM, ending: Some("mp4"), needs: FFMPEG, ..PLAIN },
    Task { id: "crop-video-auto", of: FILM, ending: Some("mp4"), needs: FFMPEG, ..PLAIN },
    Task { id: "compress-audio", of: SOUND, ending: Some("m4a"), needs: FFMPEG, main: true, smaller: true, ..PLAIN },
    Task { id: "merge-audio", of: SOUND, least: 2, ending: Some("m4a"), needs: FFMPEG, main: true, ..PLAIN },
    Task { id: "iphone-ringtone", of: SOUND, ending: Some("m4r"), needs: FFMPEG, ..PLAIN },
    Task { id: "clean-media", of: TELLING, needs: FFMPEG, ..PLAIN },
    Task { id: "zip-all", least: 2, ending: Some("zip"), ..PLAIN },
];

pub fn by_id(id: &str) -> Option<&'static Task> {
    ALL.iter().find(|t| t.id == id)
}

impl Task {
    pub fn recipe(&self) -> &'static str {
        match self.id {
            "clean-picture" | "clean-pdf" | "clean-media" => "remove-metadata",
            id => id,
        }
    }

    pub fn joins(&self) -> bool {
        self.least > 1
    }

    pub fn filees(&self) -> bool {
        !OURS.contains(&self.id)
    }

    fn takes(&self, f: &Format) -> bool {
        f.id != FOLDER && (self.of.is_empty() || self.of.contains(&f.id))
    }
}

pub fn of(formats: &[&'static Format], count: usize) -> impl Iterator<Item = &'static Task> {
    ALL.iter().filter(move |t| (t.id != EDIT || count == 1) && count >= t.least && !formats.is_empty() && formats.iter().all(|f| t.takes(f)))
}

#[cfg(test)]
mod tests {
    use super::super::formats;
    use super::*;

    fn ids(formats: &[&str], count: usize) -> Vec<&'static str> {
        let formats: Vec<_> = formats.iter().map(|f| formats::by_id(f).unwrap()).collect();
        of(&formats, count).map(|t| t.id).collect()
    }

    #[test]
    fn each_kind_of_file_has_its_own() {
        assert_eq!(ids(&["jpg"], 1)[..3], ["compress-image", "half-size", "rotate-left"]);
        assert!(!ids(&["jpg"], 1).contains(&"trim-transparent") && ids(&["png"], 1).contains(&"trim-transparent"));
        assert_eq!(ids(&["pdf"], 1)[..2], ["compress-pdf", "pdf-split"]);
        assert_eq!(ids(&["mkv"], 1)[..3], ["edit-video", "for-whatsapp", "for-youtube"]);
        assert_eq!(ids(&["mkv"], 2)[0], "for-whatsapp");
        assert_eq!(ids(&["mp3"], 1)[0], "compress-audio");
        assert!(ids(&["docx"], 1).is_empty() && ids(&["folder"], 2).is_empty() && ids(&[], 2).is_empty());
    }

    #[test]
    fn joining_takes_several_and_two_kinds_have_what_both_can() {
        assert!(!ids(&["png"], 1).contains(&"merge-images") && ids(&["png", "jpg"], 2).contains(&"merge-images"));
        assert_eq!(ids(&["docx", "zip"], 3), ["zip-all"]);
        assert_eq!(ids(&["png", "mp4"], 2), ["zip-all"]);
        assert_eq!(ids(&["mp3", "mp4"], 2), ["clean-media", "zip-all"]);
    }

    #[test]
    fn every_format_and_name_in_the_list_is_there() {
        for t in ALL {
            assert!(t.of.iter().all(|id| formats::by_id(id).is_some()), "{}", t.id);
            assert!(t.needs.iter().all(|id| super::super::packs::by_id(id).is_some()), "{}", t.id);
            assert_eq!(ALL.iter().filter(|o| o.id == t.id).count(), 1, "{}", t.id);
            assert_eq!(t.filees(), !t.id.starts_with("for-") && t.id != "no-sound" && t.id != EDIT);
        }
        assert!(OURS.iter().all(|id| by_id(id).is_some()));
        assert_eq!(by_id("clean-pdf").unwrap().recipe(), "remove-metadata");
    }
}
