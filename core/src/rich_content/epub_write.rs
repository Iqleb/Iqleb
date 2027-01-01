use std::io::{Cursor, Write};

use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use self::digest::{identifier, Sha256};
use self::package::{
    chapter_xhtml, container_xml, nav_xhtml, ncx_xml, package_xml, ChapterRef, ImageRef, Manifest,
    STYLESHEET,
};
use super::html_write::{
    write_xhtml_book, XhtmlBook, XhtmlError, XhtmlLimits, MAX_HTML_IMAGES_TOTAL_BYTES,
    MAX_HTML_IMAGE_BYTES,
};
use super::{Diagnostic, Document, ModelValidationError};

mod digest;
mod package;
#[cfg(test)]
mod tests;

pub const MAX_EPUB_CHAPTERS: usize = 2_000;
pub const MAX_EPUB_CHAPTER_BYTES: usize = 256 * 1024;
pub const MAX_EPUB_IMAGE_BYTES: usize = MAX_HTML_IMAGE_BYTES;
pub const MAX_EPUB_IMAGES_TOTAL_BYTES: usize = MAX_HTML_IMAGES_TOTAL_BYTES;
pub const MAX_EPUB_PACKAGE_BYTES: usize = 64 * 1024 * 1024;
const MIMETYPE: &str = "application/epub+zip";
const CHUNK_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpubWriteReport {
    pub bytes: Vec<u8>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EpubWriteError {
    #[error("EPUB serialization rejected the document model: {0:?}")]
    InvalidDocument(ModelValidationError),
    #[error("EPUB output exceeded the {limit}-{unit} limit")]
    LimitExceeded { limit: usize, unit: &'static str },
    #[error("EPUB output was cancelled")]
    Cancelled,
    #[error("Could not assemble the EPUB package: {0}")]
    Package(String),
}

impl EpubWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidDocument(_) => "invalid-document",
            Self::LimitExceeded { .. } => "limit-exceeded",
            Self::Cancelled => "cancelled",
            Self::Package(_) => "io",
        }
    }
}

impl From<XhtmlError> for EpubWriteError {
    fn from(error: XhtmlError) -> Self {
        match error {
            XhtmlError::InvalidDocument(error) => Self::InvalidDocument(error),
            XhtmlError::TooManyChapters { limit } => Self::LimitExceeded {
                limit,
                unit: "chapter",
            },
            XhtmlError::TooLarge { limit } => Self::LimitExceeded {
                limit,
                unit: "byte",
            },
            XhtmlError::Cancelled => Self::Cancelled,
        }
    }
}

pub fn write_epub(
    document: &Document,
    fallback_title: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<EpubWriteReport, EpubWriteError> {
    let book = write_xhtml_book(
        document,
        fallback_title,
        XhtmlLimits {
            max_chapters: MAX_EPUB_CHAPTERS,
            chapter_bytes: MAX_EPUB_CHAPTER_BYTES,
        },
        cancelled,
    )?;
    let bytes = assemble(document, &book, cancelled)?;
    Ok(EpubWriteReport {
        bytes,
        diagnostics: book.diagnostics,
    })
}

fn assemble(
    document: &Document,
    book: &XhtmlBook,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, EpubWriteError> {
    let chapters: Vec<ChapterRef> = book
        .chapters
        .iter()
        .enumerate()
        .map(|(index, chapter)| ChapterRef::new(index, chapter))
        .collect();
    let images: Vec<ImageRef> = book
        .images
        .iter()
        .enumerate()
        .map(|(index, image)| ImageRef::new(index, image))
        .collect();
    let chapter_files: Vec<String> = chapters
        .iter()
        .zip(&book.chapters)
        .map(|(chapter, source)| chapter_xhtml(book, chapter, source))
        .collect();
    let mut digest = Sha256::new();
    for part in [
        book.title.as_bytes(),
        book.language.as_deref().unwrap_or("und").as_bytes(),
    ] {
        digest.update(&(part.len() as u64).to_be_bytes());
        digest.update(part);
    }
    for file in &chapter_files {
        digest.update(file.as_bytes());
    }
    let mut image_bytes = 0usize;
    for image in &book.images {
        let media = document
            .media
            .get(&image.media)
            .ok_or_else(|| EpubWriteError::Package("an image has no media bytes".to_owned()))?;
        image_bytes += media.bytes.len();
        digest.update(&media.bytes);
    }
    if image_bytes > MAX_EPUB_IMAGES_TOTAL_BYTES {
        return Err(EpubWriteError::LimitExceeded {
            limit: MAX_EPUB_IMAGES_TOTAL_BYTES,
            unit: "byte",
        });
    }
    let identifier = identifier(&digest.finish());
    let manifest = Manifest {
        book,
        chapters: &chapters,
        images: &images,
        identifier: &identifier,
    };

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644)
        .system(zip::System::Unix);
    let deflated = stored.compression_method(CompressionMethod::Deflated);
    write_part(&mut zip, "mimetype", MIMETYPE.as_bytes(), stored, cancelled)?;
    write_part(
        &mut zip,
        "META-INF/container.xml",
        container_xml().as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "OEBPS/content.opf",
        package_xml(&manifest).as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "OEBPS/nav.xhtml",
        nav_xhtml(&manifest).as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "OEBPS/toc.ncx",
        ncx_xml(&manifest).as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "OEBPS/style.css",
        STYLESHEET.as_bytes(),
        deflated,
        cancelled,
    )?;
    for (chapter, file) in chapters.iter().zip(&chapter_files) {
        write_part(
            &mut zip,
            &format!("OEBPS/{}", chapter.path),
            file.as_bytes(),
            deflated,
            cancelled,
        )?;
    }
    for (image, source) in images.iter().zip(&book.images) {
        let media = &document.media[&source.media];
        write_part(
            &mut zip,
            &format!("OEBPS/{}", image.path),
            &media.bytes,
            stored,
            cancelled,
        )?;
    }
    let bytes = zip
        .finish()
        .map_err(|error| EpubWriteError::Package(error.to_string()))?
        .into_inner();
    if bytes.len() > MAX_EPUB_PACKAGE_BYTES {
        return Err(EpubWriteError::LimitExceeded {
            limit: MAX_EPUB_PACKAGE_BYTES,
            unit: "byte",
        });
    }
    Ok(bytes)
}

fn write_part(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: &str,
    bytes: &[u8],
    options: SimpleFileOptions,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), EpubWriteError> {
    let failed = |error: &dyn std::fmt::Display| EpubWriteError::Package(error.to_string());
    zip.start_file(name, options)
        .map_err(|error| failed(&error))?;
    for chunk in bytes.chunks(CHUNK_BYTES) {
        if cancelled() {
            return Err(EpubWriteError::Cancelled);
        }
        zip.write_all(chunk).map_err(|error| failed(&error))?;
    }
    Ok(())
}
