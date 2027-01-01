use super::super::docx_write::{jpeg_dimensions, png_dimensions};
use super::super::{EmbeddedMedia, MediaId, UnsupportedKind};
use super::package::MAX_PICTURE_BYTES;
use super::reader::Reader;
use crate::document_security::SafetyError;

const MAX_RETAINED_MEDIA_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PICTURES: usize = 4_096;
const METAFILE_EXTENSIONS: [&str; 6] = ["emf", "wmf", "emz", "wmz", "svm", "svg"];

pub(super) enum Picture {
    Media(MediaId),
    Unsupported(UnsupportedKind, &'static str),
}

fn is_external(href: &str) -> bool {
    href.starts_with('/')
        || href
            .split('/')
            .next()
            .is_some_and(|first| first.contains(':'))
}

fn package_path(href: &str) -> Option<&str> {
    let trimmed = href.strip_prefix("./").unwrap_or(href);
    let unsafe_path = trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    (!unsafe_path).then_some(trimmed)
}

fn detect(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

const DEFAULT_DPI: f64 = 96.0;

fn png_dpi(bytes: &[u8]) -> Option<f64> {
    let mut offset = 8usize;
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().ok()?) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        if kind == b"pHYs" && length >= 9 {
            let data = bytes.get(offset + 8..offset + 8 + 9)?;
            let per_metre = u32::from_be_bytes(data[0..4].try_into().ok()?);
            return (data[8] == 1 && per_metre > 0).then(|| f64::from(per_metre) * 0.0254);
        }
        if kind == b"IDAT" {
            return None;
        }
        offset = offset.checked_add(length)?.checked_add(12)?;
    }
    None
}

fn jpeg_dpi(bytes: &[u8]) -> Option<f64> {
    let head = bytes.get(2..20)?;
    if head[0..2] != [0xFF, 0xE0] || &head[4..9] != b"JFIF\0" {
        return None;
    }
    let density = f64::from(u16::from_be_bytes([head[12], head[13]]));
    match head[11] {
        1 if density > 0.0 => Some(density),
        2 if density > 0.0 => Some(density * 2.54),
        _ => None,
    }
}

pub(in crate::rich_content) fn natural_size_emu(bytes: &[u8]) -> Option<(f64, f64)> {
    let (width, height, dpi) = if bytes.starts_with(b"\x89PNG") {
        let (width, height) = png_dimensions(bytes)?;
        (f64::from(width), f64::from(height), png_dpi(bytes))
    } else {
        let (width, height) = jpeg_dimensions(bytes)?;
        (f64::from(width), f64::from(height), jpeg_dpi(bytes))
    };
    let per_pixel = 914_400.0 / dpi.unwrap_or(DEFAULT_DPI);
    Some((width * per_pixel, height * per_pixel))
}

fn unsupported(reason: &'static str) -> Picture {
    Picture::Unsupported(UnsupportedKind::PictureFormat, reason)
}

impl Reader<'_> {
    pub(super) fn picture_from_href(&mut self, href: &str) -> Result<Picture, SafetyError> {
        let href = href.trim();
        if href.is_empty() {
            return Ok(unsupported("missing image"));
        }
        if is_external(href) {
            self.note(
                "external reference",
                "linked pictures are never fetched; the picture is a placeholder",
            );
            return Ok(unsupported("external image"));
        }
        let Some(path) = package_path(href) else {
            self.note(
                "external reference",
                "a picture path outside the package is ignored",
            );
            return Ok(unsupported("external image"));
        };
        let id = MediaId(path.to_owned());
        if self.media.contains_key(&id) {
            return Ok(Picture::Media(id));
        }
        if !self.package.contains(path) {
            return Ok(unsupported("missing image"));
        }
        if self
            .package
            .part_size(path)
            .is_some_and(|size| size > MAX_PICTURE_BYTES)
        {
            return Ok(unsupported("image over the picture limit"));
        }
        let bytes = self.package.read(path)?;
        self.retain(id, path, bytes)
    }

    pub(super) fn picture_inline(&mut self, bytes: Vec<u8>) -> Result<Picture, SafetyError> {
        let id = MediaId(format!("inline-image-{}", self.media.len() + 1));
        self.retain(id, "", bytes)
    }

    fn retain(&mut self, id: MediaId, path: &str, bytes: Vec<u8>) -> Result<Picture, SafetyError> {
        let Some(media_type) = detect(&bytes) else {
            let extension = path
                .rsplit_once('.')
                .map(|(_, extension)| extension.to_ascii_lowercase())
                .unwrap_or_default();
            let kind = if METAFILE_EXTENSIONS.contains(&extension.as_str()) {
                UnsupportedKind::Metafile
            } else {
                UnsupportedKind::PictureFormat
            };
            return Ok(Picture::Unsupported(kind, "unsupported picture format"));
        };
        let total = self.retained.saturating_add(bytes.len() as u64);
        if total > MAX_RETAINED_MEDIA_BYTES || self.media.len() >= MAX_PICTURES {
            return Err(SafetyError::limit(
                "odp-model",
                "retained picture bytes",
                total,
                MAX_RETAINED_MEDIA_BYTES,
            ));
        }
        self.retained = total;
        self.media.insert(
            id.clone(),
            EmbeddedMedia {
                media_type: media_type.to_owned(),
                bytes,
            },
        );
        Ok(Picture::Media(id))
    }
}
