use std::collections::BTreeMap;

use super::{HtmlWriter, MAX_HTML_OUTPUT_BYTES};
use crate::rich_content::{
    Diagnostic, Document, DocumentBlock, MediaId, ModelValidationError, TextDirection,
};

#[derive(Clone, Copy)]
pub(in crate::rich_content) struct XhtmlLimits {
    pub max_chapters: usize,
    pub chapter_bytes: usize,
}

pub(in crate::rich_content) enum XhtmlError {
    InvalidDocument(ModelValidationError),
    TooManyChapters { limit: usize },
    TooLarge { limit: usize },
    Cancelled,
}

pub(in crate::rich_content) struct NavHeading {
    pub level: u8,
    pub id: String,
    pub text: String,
    pub offset: usize,
}

pub(in crate::rich_content) struct XhtmlChapter {
    pub body: String,
    pub headings: Vec<NavHeading>,
}

pub(in crate::rich_content) struct BookImage {
    pub media: MediaId,
    pub path: String,
    pub media_type: String,
}

pub(in crate::rich_content) struct XhtmlBook {
    pub chapters: Vec<XhtmlChapter>,
    pub images: Vec<BookImage>,
    pub diagnostics: Vec<Diagnostic>,
    pub title: String,
    pub language: Option<String>,
    pub right_to_left: bool,
    pub authors: Vec<String>,
    pub subjects: Vec<String>,
    pub description: Option<String>,
}

#[derive(Default)]
pub(super) struct Xhtml {
    next_heading: usize,
    pub headings: Vec<NavHeading>,
    images: BTreeMap<MediaId, usize>,
    pub files: Vec<BookImage>,
}

impl Xhtml {
    pub fn next_heading_id(&mut self) -> String {
        self.next_heading += 1;
        format!("h{}", self.next_heading)
    }

    pub fn has_image(&self, media: &MediaId) -> bool {
        self.images.contains_key(media)
    }

    pub fn image_path(&mut self, media: &MediaId, media_type: &str) -> String {
        if let Some(&index) = self.images.get(media) {
            return self.files[index].path.clone();
        }
        let path = format!(
            "images/image-{:04}.{}",
            self.files.len() + 1,
            image_extension(media_type)
        );
        self.images.insert(media.clone(), self.files.len());
        self.files.push(BookImage {
            media: media.clone(),
            path: path.clone(),
            media_type: media_type.to_owned(),
        });
        path
    }
}

fn image_extension(media_type: &str) -> &'static str {
    match media_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        _ => "webp",
    }
}

pub(in crate::rich_content) fn write_xhtml_book(
    document: &Document,
    fallback_title: &str,
    limits: XhtmlLimits,
    cancelled: &dyn Fn() -> bool,
) -> Result<XhtmlBook, XhtmlError> {
    document.validate().map_err(XhtmlError::InvalidDocument)?;
    let blocks: Vec<&DocumentBlock> = document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .collect();
    let top_level = blocks
        .iter()
        .filter_map(|block| standalone_heading(block))
        .min();
    let mut writer = HtmlWriter::new(document, Some(Xhtml::default()));
    let mut chapters = Vec::new();
    let mut total = 0usize;
    for block in blocks {
        if cancelled() {
            return Err(XhtmlError::Cancelled);
        }
        let heading = standalone_heading(block);
        let splittable = heading.is_some() || is_standalone(block);
        let oversized = writer.body.len() >= limits.chapter_bytes;
        let boundary = splittable
            && !writer.body.is_empty()
            && (oversized || (heading.is_some() && heading == top_level));
        if boundary {
            total += finish_chapter(&mut writer, &mut chapters);
            if chapters.len() >= limits.max_chapters {
                return Err(XhtmlError::TooManyChapters {
                    limit: limits.max_chapters,
                });
            }
        }
        writer.write_block(block);
        if total + writer.body.len() > MAX_HTML_OUTPUT_BYTES {
            return Err(XhtmlError::TooLarge {
                limit: MAX_HTML_OUTPUT_BYTES,
            });
        }
    }
    finish_chapter(&mut writer, &mut chapters);
    let title = writer.title(fallback_title);
    let diagnostics = writer.diagnostics();
    let metadata = &document.metadata;
    let language = metadata
        .language
        .as_deref()
        .and_then(super::safe_language)
        .map(str::to_owned);
    let right_to_left = prefers_right_to_left(document);
    let clean = |value: &str| super::text::remove_controls(&super::collapse_whitespace(value)).0;
    let present = |values: Vec<String>| values.into_iter().filter(|value| !value.is_empty());
    let authors = present(metadata.authors.iter().map(|value| clean(value)).collect()).collect();
    let subjects = present(
        metadata
            .subject
            .iter()
            .chain(&metadata.keywords)
            .map(|value| clean(value))
            .collect(),
    )
    .collect();
    let description = metadata
        .description
        .as_deref()
        .map(clean)
        .filter(|value| !value.is_empty());
    let images = writer
        .xhtml
        .take()
        .map(|xhtml| xhtml.files)
        .unwrap_or_default();
    Ok(XhtmlBook {
        chapters,
        images,
        diagnostics,
        title,
        language,
        right_to_left,
        authors,
        subjects,
        description,
    })
}

fn finish_chapter(writer: &mut HtmlWriter, chapters: &mut Vec<XhtmlChapter>) -> usize {
    writer.close_lists();
    let body = std::mem::take(&mut writer.body);
    let headings = writer
        .xhtml
        .as_mut()
        .map(|xhtml| std::mem::take(&mut xhtml.headings))
        .unwrap_or_default();
    let size = body.len();
    chapters.push(XhtmlChapter { body, headings });
    size
}

fn standalone_heading(block: &DocumentBlock) -> Option<u8> {
    match block {
        DocumentBlock::Paragraph(paragraph) if paragraph.list.is_none() => paragraph
            .style
            .heading
            .map(super::heading_depth)
            .filter(|_| paragraph.runs.iter().any(|run| !run.text.trim().is_empty())),
        _ => None,
    }
}

fn is_standalone(block: &DocumentBlock) -> bool {
    match block {
        DocumentBlock::Paragraph(paragraph) => paragraph.list.is_none(),
        DocumentBlock::Table(table) => table.list_level.is_none(),
        DocumentBlock::Image(_) | DocumentBlock::PageBreak => true,
    }
}

fn prefers_right_to_left(document: &Document) -> bool {
    let (mut right_to_left, mut total) = (0usize, 0usize);
    for block in document.sections.iter().flat_map(|section| &section.blocks) {
        if let DocumentBlock::Paragraph(paragraph) = block {
            if paragraph.runs.iter().any(|run| !run.text.trim().is_empty()) {
                total += 1;
                right_to_left +=
                    usize::from(paragraph.style.direction == TextDirection::RightToLeft);
            }
        }
    }
    right_to_left * 2 > total
}
