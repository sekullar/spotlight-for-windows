use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Kind {
    App,
    Folder,
    Doc,
    Image,
    Audio,
    Video,
    Other,
}

const IMAGE: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "heic", "tiff"];
const AUDIO: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "ogg"];
const VIDEO: &[&str] = &["mp4", "mov", "mkv", "avi", "webm", "wmv"];
const DOC: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "csv", "pages", "numbers", "key", "odt",
];

impl Kind {
    /// `ext` without the dot, lower case.
    pub fn from_ext(ext: &str) -> Kind {
        if IMAGE.contains(&ext) {
            Kind::Image
        } else if AUDIO.contains(&ext) {
            Kind::Audio
        } else if VIDEO.contains(&ext) {
            Kind::Video
        } else if DOC.contains(&ext) {
            Kind::Doc
        } else {
            Kind::Other
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::App => "app",
            Kind::Folder => "folder",
            Kind::Doc => "doc",
            Kind::Image => "image",
            Kind::Audio => "audio",
            Kind::Video => "video",
            Kind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Kind {
        match s {
            "app" => Kind::App,
            "folder" => Kind::Folder,
            "doc" => Kind::Doc,
            "image" => Kind::Image,
            "audio" => Kind::Audio,
            "video" => Kind::Video,
            _ => Kind::Other,
        }
    }
}
