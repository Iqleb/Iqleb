mod book;
pub(super) mod content;
mod opf;
mod package;
mod path;
mod xml;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::Path;
use std::rc::Rc;

use thiserror::Error;
use zip::ZipArchive;

use crate::document_security::{
    validate_epub, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
};

use self::book::{malformed, Book, Omission};
use self::opf::ManifestItem;
use self::package::PackageReader;
use self::path::{directory_of, resolve, Target};
use super::{Document, DocumentBlock, DocumentSection, Metadata};

const XHTML_TYPES: [&str; 3] = [
    "application/xhtml+xml",
    "text/html",
    "application/x-dtbook+xml",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpubImportReport {
    pub document: Document,
}

#[derive(Debug, Error)]
pub enum EpubReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be imported as EPUB ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl EpubReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

fn refused(path: &str, error: SafetyError) -> EpubReadError {
    EpubReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        },
    }
}

pub fn read_epub(input: &Path) -> Result<EpubImportReport, EpubReadError> {
    read_epub_with_control(input, &WorkControl::default())
}

pub(crate) fn read_epub_with_control(
    input: &Path,
    control: &WorkControl,
) -> Result<EpubImportReport, EpubReadError> {
    let path = input.display().to_string();
    let io_error = |source| EpubReadError::Io {
        path: path.clone(),
        source,
    };
    let mut file = File::open(input).map_err(io_error)?;
    let input_len = file.metadata().map_err(io_error)?.len();
    let limits = ProcessingLimits::default();
    let manifest =
        validate_epub(&mut file, &limits, control).map_err(|error| refused(&path, error))?;
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0)).map_err(io_error)?;
    let archive = ZipArchive::new(file).map_err(|error| {
        refused(
            &path,
            SafetyError::new(SafetyCode::Malformed, "epub-package", error.to_string()),
        )
    })?;
    let mut package = PackageReader::new(
        archive,
        manifest.entries().clone(),
        input_len,
        limits,
        control.clone(),
    );
    let document = read_document(&mut package).map_err(|error| refused(&path, error))?;
    Ok(EpubImportReport { document })
}

fn read_document(package: &mut PackageReader) -> Result<Document, SafetyError> {
    package.check_mimetype()?;
    let package_part = package.root_package()?;
    let obfuscated = package.refuse_drm_and_collect_obfuscated()?;
    let opf_bytes = package.read_xml(&package_part)?;
    let opf = opf::parse(&package_part, &opf_bytes, package.control())?;
    if !(opf.version.starts_with("2.") || opf.version.starts_with("3.")) {
        return Err(SafetyError::target(
            SafetyCode::UnsupportedFeature,
            "epub-package",
            &package_part,
            format!(
                "EPUB package version '{}' is not supported; EPUB 2 and 3 are",
                opf.version
            ),
        ));
    }
    if opf.fixed_layout || package.declares_fixed_layout_options()? {
        return Err(fixed_layout(&package_part));
    }
    if opf.spine.is_empty() {
        return Err(malformed(
            "epub-spine",
            &package_part,
            "the package document has an empty spine, so there is no reading order",
        ));
    }
    let mut book = Book::default();
    book.right_to_left = opf.right_to_left
        || opf
            .languages
            .first()
            .is_some_and(|language| content::is_rtl_language(language));
    book.counts.record_many(
        Omission::RemoteResource,
        &package_part,
        opf.remote_items as u64,
    );
    let mut parts = BTreeSet::<Rc<str>>::new();
    let mut resolved = BTreeMap::<&str, Rc<str>>::new();
    for entry in &opf.spine {
        package.control().checkpoint()?;
        let item = opf.items.get(&entry.idref).ok_or_else(|| {
            malformed(
                "epub-spine",
                &package_part,
                format!(
                    "the spine names '{}', which the manifest does not list",
                    entry.idref
                ),
            )
        })?;
        if entry.fixed_layout {
            return Err(fixed_layout(&package_part));
        }
        let part = match resolved.get(entry.idref.as_str()) {
            Some(part) => Rc::clone(part),
            None => {
                let part = spine_part(package, &package_part, &entry.idref, item)?;
                let part = match parts.get(part.as_str()) {
                    Some(known) => Rc::clone(known),
                    None => {
                        let part: Rc<str> = part.into();
                        parts.insert(Rc::clone(&part));
                        part
                    }
                };
                resolved.insert(&entry.idref, Rc::clone(&part));
                part
            }
        };
        let part = &*part;
        if !XHTML_TYPES.contains(&item.media_type.as_str()) {
            let omission = if item.media_type == "image/svg+xml" {
                Omission::Svg
            } else {
                Omission::SkippedPart
            };
            book.counts.record(omission, part);
            continue;
        }
        if obfuscated.contains(part) {
            return Err(SafetyError::target(
                SafetyCode::Encrypted,
                "epub-drm",
                part,
                "a content document of this EPUB is encrypted; Iqleb does not remove or circumvent DRM",
            ));
        }
        let bytes = package.read_xml(part)?;
        let blocks = content::convert(&mut book, package, &obfuscated, part, &bytes)?;
        if blocks.is_empty() {
            continue;
        }
        if !book.blocks.is_empty() && !matches!(book.blocks.last(), Some(DocumentBlock::PageBreak))
        {
            book.blocks.push(DocumentBlock::PageBreak);
        }
        book.blocks.extend(blocks);
    }
    if book.blocks.is_empty() {
        return Err(SafetyError::target(
            SafetyCode::UnsupportedContent,
            "epub-content",
            &package_part,
            "the EPUB has no readable text or images in its spine",
        ));
    }
    let metadata = Metadata {
        title: opf.titles.first().cloned(),
        authors: opf.creators.clone(),
        language: opf.languages.first().cloned(),
        ..Metadata::default()
    };
    let diagnostics = std::mem::take(&mut book.counts).into_diagnostics();
    let document = Document {
        metadata,
        media: book.media,
        header_footers: Default::default(),
        sections: vec![DocumentSection {
            blocks: book.blocks,
            ..DocumentSection::default()
        }],
        pages: Vec::new(),
        diagnostics,
    };
    document.validate().map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "epub-model",
            format!("the converted EPUB does not form a valid document: {error:?}"),
        )
    })?;
    Ok(document)
}

fn spine_part(
    package: &PackageReader,
    package_part: &str,
    idref: &str,
    item: &ManifestItem,
) -> Result<String, SafetyError> {
    let target = item
        .href
        .as_deref()
        .map(|href| resolve(directory_of(package_part), href))
        .transpose()?;
    let Some(Target::Part(part)) = target else {
        return Err(SafetyError::target(
            SafetyCode::ExternalResource,
            "epub-spine",
            idref,
            "the spine names a resource stored outside the package",
        ));
    };
    if !package.contains(&part) {
        return Err(malformed(
            "epub-spine",
            &part,
            "the spine names a content document that is not in the package",
        ));
    }
    Ok(part)
}

fn fixed_layout(package_part: &str) -> SafetyError {
    SafetyError::target(
        SafetyCode::UnsupportedFeature,
        "epub-fixed-layout",
        package_part,
        "this is a fixed-layout (pre-paginated) EPUB; Iqleb reads reflowable EPUB only because page geometry is not kept",
    )
}

#[cfg(test)]
mod tests;
