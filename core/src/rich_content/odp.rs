mod bitmaps;
mod package;
mod paths;
pub(in crate::rich_content) mod pictures;
mod reader;
mod shapes;
mod styles;
mod tables;
mod text;
#[cfg(test)]
mod text_tests;
mod tree;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use thiserror::Error;
use zip::ZipArchive;

use crate::document_security::{
    contained, validate_odf, validate_xml_bytes, ProcessingLimits, SafetyCode, SafetyError,
    WorkControl,
};

use self::package::{Package, PRESENTATION_MIMETYPES};
use self::reader::read_presentation;
use self::tree::{parse_tree, Node, TreeBudget};
use super::Presentation;

const CONTENT: &str = "content.xml";
const FLAT_PART: &str = "presentation.fodp";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OdpImportReport {
    pub presentation: Presentation,
}

#[derive(Debug, Error)]
pub enum OdpReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be read as ODP ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl OdpReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

fn refused(path: &str, error: SafetyError) -> OdpReadError {
    OdpReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        },
    }
}

pub fn read_odp(input: &Path) -> Result<OdpImportReport, OdpReadError> {
    read_odp_with_control(input, &WorkControl::default())
}

pub fn inspect_odp(input: &Path) -> Result<super::PresentationInspection, OdpReadError> {
    let report = read_odp(input)?;
    Ok(super::pptx::summarize_presentation(&report.presentation))
}

pub(crate) fn read_odp_with_control(
    input: &Path,
    control: &WorkControl,
) -> Result<OdpImportReport, OdpReadError> {
    let path = input.display().to_string();
    let io_error = |source| OdpReadError::Io {
        path: path.clone(),
        source,
    };
    let mut file = File::open(input).map_err(io_error)?;
    let input_len = file.metadata().map_err(io_error)?.len();
    let mut signature = [0u8; 2];
    let signature_len = file.read(&mut signature).map_err(io_error)?;
    file.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let limits = ProcessingLimits::default();
    let report = if signature[..signature_len] == *b"PK" {
        read_package(file, input_len, limits, control)
    } else {
        read_flat(file, input_len, &limits, control)
    };
    report.map_err(|error| refused(&path, error))
}

fn read_package(
    mut file: File,
    input_len: u64,
    limits: ProcessingLimits,
    control: &WorkControl,
) -> Result<OdpImportReport, SafetyError> {
    let manifest = validate_odf(&mut file, &limits, control)?;
    file.seek(SeekFrom::Start(0))
        .map_err(|error| SafetyError::new(SafetyCode::Io, "odp-package", error.to_string()))?;
    let archive = ZipArchive::new(file).map_err(|error| {
        SafetyError::new(SafetyCode::Malformed, "odp-package", error.to_string())
    })?;
    let mut package = Package::new(
        Some(archive),
        manifest.entries().clone(),
        input_len,
        limits,
        control.clone(),
    );
    let presentation = contained("odp-semantic-parser", control, || {
        package.check_identity()?;
        package.refuse_active_content()?;
        package.read_manifest()?;
        if !package.contains(CONTENT) {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "odp-package",
                CONTENT,
                "the package has no content.xml, so it holds no presentation body",
            ));
        }
        let content = package.tree(CONTENT)?;
        let styles = if package.contains("styles.xml") {
            Some(package.tree("styles.xml")?)
        } else {
            None
        };
        let meta = if package.contains("meta.xml") {
            Some(package.tree("meta.xml")?)
        } else {
            None
        };
        read_presentation(
            &mut package,
            &content,
            styles.as_ref(),
            meta.as_ref(),
            CONTENT,
        )
    })?;
    finish(presentation)
}

fn read_flat(
    file: File,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<OdpImportReport, SafetyError> {
    if input_len > limits.xml.max_part_bytes {
        return Err(SafetyError::limit(
            "odp-xml",
            "flat presentation bytes",
            input_len,
            limits.xml.max_part_bytes,
        ));
    }
    let mut bytes = Vec::new();
    std::io::copy(&mut file.take(limits.xml.max_part_bytes + 1), &mut bytes)
        .map(|_| ())
        .map_err(|error| SafetyError::new(SafetyCode::Io, "odp-xml", error.to_string()))?;
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Err(SafetyError::new(
            SafetyCode::UnsupportedFeature,
            "odp-xml",
            "the XML is UTF-16; only UTF-8 is read",
        ));
    }
    validate_xml_bytes(FLAT_PART, &bytes, &limits.xml, control)?;
    let mut package = Package::new(
        None,
        Default::default(),
        input_len,
        *limits,
        control.clone(),
    );
    let presentation = contained("odp-semantic-parser", control, || {
        let mut budget = TreeBudget::default();
        let root: Node = parse_tree(FLAT_PART, &bytes, &mut budget, control)?;
        let declared = root.attr("office:mimetype");
        let has_body = root
            .child("office:body")
            .is_some_and(|body| body.child("office:presentation").is_some());
        if root.name != "office:document"
            || !has_body
            || declared.is_some_and(|mimetype| !PRESENTATION_MIMETYPES.contains(&mimetype))
        {
            return Err(SafetyError::new(
                SafetyCode::UnsupportedContent,
                "odp-package",
                "the file is not a flat OpenDocument presentation",
            ));
        }
        read_presentation(&mut package, &root, None, Some(&root), FLAT_PART)
    })?;
    finish(presentation)
}

fn finish(presentation: Presentation) -> Result<OdpImportReport, SafetyError> {
    presentation.validate().map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "odp-model",
            format!("the ODP subset produced an invalid presentation model: {error:?}"),
        )
    })?;
    Ok(OdpImportReport { presentation })
}
