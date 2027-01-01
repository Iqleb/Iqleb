use super::super::docx_write::{jpeg_dimensions, png_dimensions};
use super::super::epub::content::display_size;
use super::super::{CanvasSize, DocumentBlock, EmbeddedMedia, Image, MediaId};
use super::body::{Converter, SinkKind};
use super::omission::Omission;
use super::xml::{length_emu, Attributes};
use crate::document_security::SafetyError;

const MAX_RETAINED_MEDIA_BYTES: u64 = 64 * 1024 * 1024;
const MAX_IMAGES: usize = 4_096;

pub(super) enum CaptureKind {
    Title,
    Description,
    Binary,
}

pub(super) struct Capture {
    pub(super) kind: CaptureKind,
    pub(super) text: String,
    pub(super) overflow: bool,
}

impl Capture {
    pub(super) fn new(kind: CaptureKind) -> Self {
        Self {
            kind,
            text: String::new(),
            overflow: false,
        }
    }
}

enum Source {
    Href(String),
    Inline(Vec<u8>),
    Oversized,
}

pub(super) struct FrameImage {
    width: Option<i64>,
    height: Option<i64>,
    alt: Option<String>,
    description: Option<String>,
    source: Option<Source>,
}

impl FrameImage {
    pub(super) fn new(values: &Attributes) -> Self {
        Self {
            width: values.get("svg:width").and_then(|value| length_emu(value)),
            height: values.get("svg:height").and_then(|value| length_emu(value)),
            alt: None,
            description: None,
            source: None,
        }
    }

    pub(super) fn set_href(&mut self, values: &Attributes) {
        if let Some(href) = values.get("xlink:href") {
            self.source = Some(Source::Href(href.clone()));
        }
    }
}

pub(super) type Retained = Result<(MediaId, Option<(u64, u64)>), Omission>;

fn is_external(href: &str) -> bool {
    href.starts_with("//")
        || href.starts_with('/')
        || href
            .split('/')
            .next()
            .is_some_and(|first| first.contains(':'))
}

fn package_path(href: &str) -> Option<String> {
    let trimmed = href.trim();
    let trimmed = trimmed.strip_prefix("./").unwrap_or(trimmed);
    let unsafe_path = trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    (!unsafe_path).then(|| trimmed.to_owned())
}

impl Converter<'_> {
    pub(super) fn end_capture(&mut self) {
        let Some(capture) = self.capture.take() else {
            return;
        };
        let Some(frame) = self.frames.last_mut() else {
            return;
        };
        let text = capture.text.trim().to_owned();
        match capture.kind {
            CaptureKind::Title => frame.alt = (!text.is_empty()).then_some(text),
            CaptureKind::Description => {
                frame.description = (!text.is_empty()).then_some(text);
            }
            CaptureKind::Binary => {
                frame.source = Some(if capture.overflow {
                    Source::Oversized
                } else {
                    let compact: String =
                        text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
                    crate::binary::decode(&compact)
                        .map_or_else(|| Source::Inline(Vec::new()), Source::Inline)
                });
            }
        }
    }

    pub(super) fn end_frame(&mut self) -> Result<(), SafetyError> {
        let Some(frame) = self.frames.pop() else {
            return Ok(());
        };
        let Some(source) = frame.source else {
            return Ok(());
        };
        self.split_paragraph()?;
        self.mark_continuation_if_empty();
        let in_master = self
            .sinks
            .last()
            .is_some_and(|sink| matches!(sink.kind, SinkKind::Master(_)));
        if in_master {
            self.counts.record(Omission::Drawing);
            return Ok(());
        }
        if self.in_cell() {
            self.counts.record(Omission::ImageInCell);
            return Ok(());
        }
        let outcome = match source {
            Source::Href(href) => self.retain_href(&href)?,
            Source::Inline(bytes) => self.retain(bytes),
            Source::Oversized => Err(Omission::ImageTooLarge),
        };
        match outcome {
            Ok((media, dimensions)) => {
                let size = match (frame.width, frame.height, dimensions) {
                    (Some(width_emu), Some(height_emu), _) => Some(CanvasSize {
                        width_emu,
                        height_emu,
                    }),
                    (_, _, Some((width, height))) => Some(display_size(width, height)),
                    _ => None,
                };
                self.add_nodes(1)?;
                self.push_block(DocumentBlock::Image(Image {
                    media,
                    alt_text: frame.alt,
                    description: frame.description,
                    size,
                    flip_horizontal: false,
                    flip_vertical: false,
                    rotation_degrees: 0,
                }));
            }
            Err(omission) => self.counts.record(omission),
        }
        Ok(())
    }

    fn retain_href(&mut self, href: &str) -> Result<Retained, SafetyError> {
        if href.trim().is_empty() {
            return Ok(Err(Omission::ImageMissing));
        }
        if is_external(href.trim()) {
            return Ok(Err(Omission::RemoteImage));
        }
        let Some(path) = package_path(href) else {
            return Ok(Err(Omission::RemoteImage));
        };
        if let Some(known) = self.pictures.get(&path) {
            return Ok(known.clone());
        }
        let outcome = if !self.package.contains(&path) {
            Err(Omission::ImageMissing)
        } else if !self.package.fits_image(&path) {
            Err(Omission::ImageTooLarge)
        } else {
            let bytes = self.package.read(&path)?;
            self.retain(bytes)
        };
        self.pictures.insert(path, outcome.clone());
        Ok(outcome)
    }

    fn retain(&mut self, bytes: Vec<u8>) -> Retained {
        let detected = png_dimensions(&bytes)
            .map(|(width, height)| ("image/png", u64::from(width), u64::from(height)))
            .or_else(|| {
                jpeg_dimensions(&bytes)
                    .map(|(width, height)| ("image/jpeg", u64::from(width), u64::from(height)))
            });
        let Some((media_type, width, height)) = detected else {
            return Err(Omission::ImageFormat);
        };
        let total = self.retained_bytes.saturating_add(bytes.len() as u64);
        if total > MAX_RETAINED_MEDIA_BYTES || self.media.len() >= MAX_IMAGES {
            return Err(Omission::ImageTooLarge);
        }
        self.retained_bytes = total;
        let media = MediaId(format!("odt-image-{}", self.media.len() + 1));
        self.media.insert(
            media.clone(),
            EmbeddedMedia {
                media_type: media_type.to_owned(),
                bytes,
            },
        );
        Ok((media, Some((width, height))))
    }
}
