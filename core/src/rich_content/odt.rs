mod body;
mod images;
mod lists;
mod meta;
mod omission;
mod package;
mod styles;
mod tables;
mod xml;

pub(super) use self::lists::format_number;

use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::Path;

use std::collections::BTreeMap;

use thiserror::Error;
use zip::ZipArchive;

use crate::document_security::{
    validate_odf, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
};

use self::body::{Converter, MasterPart, Mode};
use self::omission::{Counts, Omission};
use self::package::Package;
use self::styles::Styles;
use super::{Document, DocumentSection, HeaderFooter, HeaderFooterId, HeaderFooterSet};

pub(super) const PART: &str = "content.xml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OdtImportReport {
    pub document: Document,
}

#[derive(Debug, Error)]
pub enum OdtReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be imported as ODT ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl OdtReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

fn refused(path: &str, error: SafetyError) -> OdtReadError {
    OdtReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        },
    }
}

pub fn read_odt(input: &Path) -> Result<OdtImportReport, OdtReadError> {
    read_odt_with_control(input, &WorkControl::default())
}

pub(crate) fn read_odt_with_control(
    input: &Path,
    control: &WorkControl,
) -> Result<OdtImportReport, OdtReadError> {
    let path = input.display().to_string();
    let io_error = |source| OdtReadError::Io {
        path: path.clone(),
        source,
    };
    let mut file = File::open(input).map_err(io_error)?;
    let input_len = file.metadata().map_err(io_error)?.len();
    let limits = ProcessingLimits::default();
    let manifest =
        validate_odf(&mut file, &limits, control).map_err(|error| refused(&path, error))?;
    file.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let archive = ZipArchive::new(file).map_err(|error| {
        refused(
            &path,
            SafetyError::new(SafetyCode::Malformed, "odt-package", error.to_string()),
        )
    })?;
    let mut package = Package::new(
        archive,
        manifest.entries().clone(),
        input_len,
        limits,
        control.clone(),
    );
    let document = read_document(&mut package).map_err(|error| refused(&path, error))?;
    Ok(OdtImportReport { document })
}

fn read_document(package: &mut Package) -> Result<Document, SafetyError> {
    package.check_identity()?;
    package.refuse_active_content()?;
    if !package.contains(PART) {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "odt-package",
            PART,
            "the package has no content.xml, so it holds no document body",
        ));
    }
    let content = package.read_xml(PART)?;
    let styles_xml = if package.contains("styles.xml") {
        Some(package.read_xml("styles.xml")?)
    } else {
        None
    };
    let metadata = if package.contains("meta.xml") {
        let bytes = package.read_xml("meta.xml")?;
        meta::read(&bytes, package.control())?
    } else {
        Default::default()
    };
    let control = package.control().clone();
    let mut styles = Styles::default();
    if let Some(xml) = &styles_xml {
        styles.read(xml, false, false, &control)?;
    }
    styles.read(&content, true, true, &control)?;
    let mut counts = Counts::default();
    let body = Converter::run(
        &content,
        Mode::Body,
        &styles,
        package,
        &mut counts,
        &control,
    )?;
    let masters = match &styles_xml {
        Some(xml) => Converter::run(xml, Mode::Masters, &styles, package, &mut counts, &control)?,
        None => body::Body::default(),
    };
    counts.record_many(Omission::SectionHeaders, styles.skipped_masters);
    let mut header_footers = BTreeMap::new();
    let mut used: BTreeMap<String, (HeaderFooterSet, HeaderFooterSet)> = BTreeMap::new();
    let mut sections = Vec::new();
    let mut cuts = body.breaks;
    let first = if cuts.first().is_some_and(|(at, _)| *at == 0) {
        Some(cuts.remove(0).1)
    } else {
        masters.masters.first().map(|page| page.name.clone())
    };
    let mut segments = Vec::new();
    let mut current = (first, Vec::new());
    let mut pending = cuts.into_iter().peekable();
    for (index, block) in body.blocks.into_iter().enumerate() {
        while let Some((_, name)) = pending.next_if(|(at, _)| *at == index) {
            segments.push(std::mem::replace(&mut current, (Some(name), Vec::new())));
        }
        current.1.push(block);
    }
    for (_, name) in pending {
        segments.push(std::mem::replace(&mut current, (Some(name), Vec::new())));
    }
    current.1.extend(body.notes);
    segments.push(current);
    for (name, blocks) in segments {
        let mut section = DocumentSection {
            blocks,
            ..DocumentSection::default()
        };
        if let Some(name) = name {
            let ordinal = used.len();
            let (headers, footers) = used.entry(name.clone()).or_insert_with(|| {
                let page = masters.masters.iter().find(|page| page.name == name);
                master_sets(ordinal, page, &mut header_footers)
            });
            section.headers = headers.clone();
            section.footers = footers.clone();
        }
        sections.push(section);
    }
    let document = Document {
        metadata,
        media: body.media,
        header_footers,
        sections,
        pages: Vec::new(),
        diagnostics: counts.into_diagnostics(PART),
    };
    document.validate().map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "odt-model",
            format!("the converted ODT does not form a valid document: {error:?}"),
        )
    })?;
    Ok(document)
}

fn master_sets(
    ordinal: usize,
    page: Option<&body::MasterPage>,
    header_footers: &mut BTreeMap<HeaderFooterId, HeaderFooter>,
) -> (HeaderFooterSet, HeaderFooterSet) {
    let mut headers = HeaderFooterSet::default();
    let mut footers = HeaderFooterSet::default();
    let prefix = if ordinal == 0 {
        "odt".to_owned()
    } else {
        format!("odt-m{ordinal}")
    };
    for (part, paragraphs) in page.into_iter().flat_map(|page| page.parts.iter()) {
        let id = HeaderFooterId(format!("{prefix}-{part:?}").to_ascii_lowercase());
        header_footers.insert(
            id.clone(),
            HeaderFooter {
                paragraphs: paragraphs.clone(),
            },
        );
        let slot = match part {
            MasterPart::Header => &mut headers.default,
            MasterPart::HeaderFirst => &mut headers.first_page,
            MasterPart::HeaderLeft => &mut headers.even_page,
            MasterPart::Footer => &mut footers.default,
            MasterPart::FooterFirst => &mut footers.first_page,
            MasterPart::FooterLeft => &mut footers.even_page,
        };
        *slot = Some(id);
    }
    (headers, footers)
}

#[cfg(test)]
mod tests;
