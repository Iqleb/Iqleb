use std::collections::BTreeMap;

use serde_json::Value;

use crate::document_security::{SafetyCode, SafetyError, WorkControl};

use super::super::bidi::first_strong_direction;
use super::super::docx_write::{jpeg_dimensions, png_dimensions};
use super::super::model::CODE_BLOCK_STYLE;
use super::super::{
    drop_xml_invalid, normalize_carriage_returns, read_markdown_bytes, Diagnostic, DocumentBlock,
    EmbeddedMedia, Image, MarkdownReadError, MediaId, Paragraph, ParagraphStyle, Run, TextStyle,
    MAX_HTML_IMAGES_TOTAL_BYTES, MAX_HTML_IMAGE_BYTES,
};
use super::omission::{Counts, Omission};
use super::{
    ansi, MAX_CELLS, MAX_DIAGNOSTICS, MAX_IMAGES, MAX_LANGUAGE_CHARS, MAX_OUTPUTS, MAX_TEXT_BYTES,
};

const MAX_ALT_CHARS: usize = 200;

pub(super) struct Notebook {
    pub(super) blocks: Vec<DocumentBlock>,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) diagnostics: Vec<Diagnostic>,
}

pub(super) struct Builder<'a> {
    control: &'a WorkControl,
    language: String,
    blocks: Vec<DocumentBlock>,
    media: BTreeMap<MediaId, EmbeddedMedia>,
    media_bytes: usize,
    text_bytes: u64,
    outputs: usize,
    counts: Counts,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Builder<'a> {
    pub(super) fn run(root: &Value, control: &'a WorkControl) -> Result<Notebook, SafetyError> {
        let cells = root.get("cells").and_then(Value::as_array).ok_or_else(|| {
            SafetyError::new(
                SafetyCode::Malformed,
                "notebook-cells",
                "the notebook has no cells list",
            )
        })?;
        if cells.len() > MAX_CELLS {
            return Err(SafetyError::limit(
                "notebook-cells",
                "notebook cells",
                cells.len() as u64,
                MAX_CELLS as u64,
            ));
        }
        let mut builder = Builder {
            control,
            language: kernel_language(root),
            blocks: Vec::new(),
            media: BTreeMap::new(),
            media_bytes: 0,
            text_bytes: 0,
            outputs: 0,
            counts: Counts::default(),
            diagnostics: Vec::new(),
        };
        for cell in cells {
            control.checkpoint()?;
            builder.cell(cell)?;
        }
        builder
            .diagnostics
            .extend(builder.counts.into_diagnostics());
        Ok(Notebook {
            blocks: builder.blocks,
            media: builder.media,
            diagnostics: builder.diagnostics,
        })
    }

    fn cell(&mut self, cell: &Value) -> Result<(), SafetyError> {
        match cell.get("cell_type").and_then(Value::as_str) {
            Some("markdown") => {
                let source = self.text(cell.get("source"))?;
                self.markdown(&source)?;
                self.attachments(cell)
            }
            Some("code") => {
                let source = self.text(cell.get("source"))?;
                let language = self.language.clone();
                self.code(&source, &language);
                self.cell_outputs(cell)
            }
            Some("raw") => {
                let source = self.text(cell.get("source"))?;
                for chunk in source.split("\n\n") {
                    let chunk = chunk.trim_matches('\n');
                    if !chunk.trim().is_empty() {
                        self.blocks
                            .push(DocumentBlock::Paragraph(paragraph(chunk, false)));
                    }
                }
                self.attachments(cell)
            }
            _ => {
                self.counts.record(Omission::CellType);
                Ok(())
            }
        }
    }

    fn cell_outputs(&mut self, cell: &Value) -> Result<(), SafetyError> {
        let Some(outputs) = cell.get("outputs").and_then(Value::as_array) else {
            return Ok(());
        };
        for output in outputs {
            self.outputs += 1;
            if self.outputs > MAX_OUTPUTS {
                return Err(SafetyError::limit(
                    "notebook-outputs",
                    "notebook outputs",
                    self.outputs as u64,
                    MAX_OUTPUTS as u64,
                ));
            }
            self.control.checkpoint()?;
            self.output(output)?;
        }
        Ok(())
    }

    pub(super) fn charge(&mut self, bytes: usize) -> Result<(), SafetyError> {
        self.text_bytes += bytes as u64;
        if self.text_bytes > MAX_TEXT_BYTES {
            return Err(SafetyError::limit(
                "notebook-text",
                "notebook text bytes",
                self.text_bytes,
                MAX_TEXT_BYTES,
            ));
        }
        Ok(())
    }

    pub(super) fn text(&mut self, value: Option<&Value>) -> Result<String, SafetyError> {
        let text = joined(value);
        self.charge(text.len())?;
        Ok(text)
    }

    pub(super) fn code(&mut self, source: &str, language: &str) {
        let text = clean(source);
        if text.trim().is_empty() {
            return;
        }
        let name = if language.is_empty() {
            CODE_BLOCK_STYLE.to_owned()
        } else {
            format!("{CODE_BLOCK_STYLE} {language}")
        };
        let mut block = paragraph(&text, false);
        block.style.name = Some(name);
        block.runs[0].style.name = Some("code".to_owned());
        self.blocks.push(DocumentBlock::Paragraph(block));
    }

    pub(super) fn label(&mut self, label: &str) {
        self.blocks
            .push(DocumentBlock::Paragraph(paragraph(label, true)));
    }

    pub(super) fn markdown(&mut self, source: &str) -> Result<(), SafetyError> {
        let imported = read_markdown_bytes(source.as_bytes()).map_err(markdown_error)?;
        for diagnostic in imported.document.diagnostics {
            if self.diagnostics.len() < MAX_DIAGNOSTICS && !self.diagnostics.contains(&diagnostic) {
                self.diagnostics.push(diagnostic);
            }
        }
        for section in imported.document.sections {
            self.blocks.extend(section.blocks);
        }
        Ok(())
    }

    fn attachments(&mut self, cell: &Value) -> Result<(), SafetyError> {
        let Some(attachments) = cell.get("attachments").and_then(Value::as_object) else {
            return Ok(());
        };
        for (name, bundle) in attachments {
            let image = ["image/png", "image/jpeg"]
                .iter()
                .find_map(|mime| bundle.get(*mime));
            match image {
                Some(data) => {
                    let alt = alt_text(name);
                    self.image(data, alt);
                }
                None => self.counts.record(Omission::Attachment),
            }
        }
        Ok(())
    }

    pub(super) fn image(&mut self, data: &Value, alt_text: Option<String>) -> bool {
        let payload: String = joined(Some(data))
            .chars()
            .filter(|character| !character.is_ascii_whitespace())
            .collect();
        let decoded_size = payload.len() / 4 * 3;
        let bytes = (self.media.len() < MAX_IMAGES
            && decoded_size <= MAX_HTML_IMAGE_BYTES
            && self.media_bytes + decoded_size <= MAX_HTML_IMAGES_TOTAL_BYTES)
            .then(|| crate::binary::decode(&payload))
            .flatten();
        let media_type = bytes.as_deref().and_then(|bytes| {
            if png_dimensions(bytes).is_some() {
                Some("image/png")
            } else {
                jpeg_dimensions(bytes).map(|_| "image/jpeg")
            }
        });
        let (Some(bytes), Some(media_type)) = (bytes, media_type) else {
            self.counts.record(Omission::Image);
            return false;
        };
        if bytes.len() > MAX_HTML_IMAGE_BYTES
            || self.media_bytes + bytes.len() > MAX_HTML_IMAGES_TOTAL_BYTES
        {
            self.counts.record(Omission::Image);
            return false;
        }
        self.media_bytes += bytes.len();
        let id = MediaId(format!("notebook-image-{}", self.media.len() + 1));
        self.media.insert(
            id.clone(),
            EmbeddedMedia {
                media_type: media_type.to_owned(),
                bytes,
            },
        );
        self.blocks.push(DocumentBlock::Image(Image {
            media: id,
            alt_text,
            description: None,
            size: None,
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        }));
        true
    }

    pub(super) fn record(&mut self, omission: Omission) {
        self.counts.record(omission);
    }
}

pub(super) fn joined(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

pub(super) fn clean(text: &str) -> String {
    let stripped = ansi::strip(text);
    let (normalized, _) = normalize_carriage_returns(&stripped);
    let (cleaned, _) = drop_xml_invalid(&normalized);
    cleaned.trim_end_matches('\n').to_owned()
}

pub(super) fn alt_text(text: &str) -> Option<String> {
    let line = clean(text)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    (!line.is_empty()).then(|| line.chars().take(MAX_ALT_CHARS).collect())
}

fn paragraph(text: &str, bold: bool) -> Paragraph {
    Paragraph {
        style: ParagraphStyle {
            direction: first_strong_direction(text),
            ..ParagraphStyle::default()
        },
        runs: vec![Run {
            text: text.to_owned(),
            style: TextStyle {
                bold,
                ..TextStyle::default()
            },
            link: None,
            image: None,
        }],
        list: None,
        continues_item: None,
    }
}

fn kernel_language(root: &Value) -> String {
    let metadata = root.get("metadata");
    let name = metadata
        .and_then(|metadata| metadata.pointer("/language_info/name"))
        .or_else(|| metadata.and_then(|metadata| metadata.pointer("/kernelspec/language")))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let safe = !name.is_empty()
        && name.chars().count() <= MAX_LANGUAGE_CHARS
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "+#-_.".contains(character));
    if safe {
        name.to_owned()
    } else {
        String::new()
    }
}

fn markdown_error(error: MarkdownReadError) -> SafetyError {
    let code = match error.kind() {
        "limit-exceeded" => SafetyCode::LimitExceeded,
        _ => SafetyCode::Malformed,
    };
    SafetyError::new(code, "notebook-markdown", error.to_string())
}
