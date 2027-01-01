use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub media: MediaId,
    pub alt_text: Option<String>,
    pub description: Option<String>,
    pub size: Option<CanvasSize>,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub rotation_degrees: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedMedia {
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MediaId(pub String);
