use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use self::body::{BodyWriter, Loss};
use self::styles::{master_name, NAMESPACES};
use self::text::escape;
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DroppedCharacter, DroppedPosition, FidelityImpact, HeaderFooter, HeaderFooterSet,
    ModelValidationError,
};

mod body;
mod styles;
mod text;

pub const MAX_ODT_CONTENT_BYTES: usize = 48 * 1024 * 1024;
pub const MAX_ODT_IMAGE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ODT_IMAGES_TOTAL_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_ODT_PACKAGE_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_ODT_MASTER_PAGES: usize = 64;
const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";
const CHUNK_BYTES: usize = 64 * 1024;
const PAGE_WIDTH_CM: f64 = 21.0;
const PAGE_HEIGHT_CM: f64 = 29.7;
const MARGIN_CM: f64 = 2.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OdtWriteReport {
    pub bytes: Vec<u8>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum OdtWriteError {
    #[error("ODT serialization rejected the document model: {0:?}")]
    InvalidDocument(ModelValidationError),
    #[error("ODT output exceeded the {limit}-{unit} limit")]
    LimitExceeded { limit: usize, unit: &'static str },
    #[error("ODT output was cancelled")]
    Cancelled,
    #[error("Could not assemble the ODT package: {0}")]
    Package(String),
}

impl OdtWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidDocument(_) => "invalid-document",
            Self::LimitExceeded { .. } => "limit-exceeded",
            Self::Cancelled => "cancelled",
            Self::Package(_) => "io",
        }
    }
}

pub fn write_odt(
    document: &Document,
    cancelled: &dyn Fn() -> bool,
) -> Result<OdtWriteReport, OdtWriteError> {
    document
        .validate()
        .map_err(OdtWriteError::InvalidDocument)?;
    let mut writer = BodyWriter::new(document, cancelled);
    let mut body = String::new();
    let no_parts = HeaderFooterSet::default();
    let mut pages: Vec<(&HeaderFooterSet, &HeaderFooterSet)> = Vec::new();
    let mut current = 0;
    for (index, section) in document.sections.iter().enumerate() {
        let pair = (&section.headers, &section.footers);
        let target = match pages.iter().position(|page| *page == pair) {
            Some(found) => found,
            None if pages.len() < MAX_ODT_MASTER_PAGES => {
                pages.push(pair);
                pages.len() - 1
            }
            None => {
                writer.note_section_headers();
                current
            }
        };
        if index > 0 && target != current {
            writer.start_master(target);
        }
        current = target;
        writer.blocks(&section.blocks, &mut body)?;
    }
    if pages.is_empty() {
        pages.push((&no_parts, &no_parts));
    }
    let mut master = String::new();
    for (index, (headers, footers)) in pages.iter().enumerate() {
        master.push_str(&format!(
            "<style:master-page style:name=\"{}\" style:page-layout-name=\"pm1\">",
            master_name(index)
        ));
        master_parts(
            document,
            &mut writer,
            [("header", headers), ("footer", footers)],
            &mut master,
        )?;
        master.push_str("</style:master-page>");
    }
    let automatic = writer.catalog.automatic();
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NAMESPACES} office:version=\"1.3\"><office:automatic-styles>{automatic}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    );
    if content.len() > MAX_ODT_CONTENT_BYTES {
        return Err(OdtWriteError::LimitExceeded {
            limit: MAX_ODT_CONTENT_BYTES,
            unit: "byte",
        });
    }
    let named = writer.catalog.named_styles();
    let styles_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {NAMESPACES} office:version=\"1.3\"><office:styles>{named}</office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"{PAGE_WIDTH_CM}cm\" fo:page-height=\"{PAGE_HEIGHT_CM}cm\" fo:margin-top=\"{MARGIN_CM}cm\" fo:margin-bottom=\"{MARGIN_CM}cm\" fo:margin-left=\"{MARGIN_CM}cm\" fo:margin-right=\"{MARGIN_CM}cm\"/></style:page-layout>{automatic}</office:automatic-styles><office:master-styles>{master}</office:master-styles></office:document-styles>"
    );
    let bytes = assemble(document, &writer, &content, &styles_xml, cancelled)?;
    Ok(OdtWriteReport {
        bytes,
        diagnostics: diagnostics(document, &writer),
    })
}

fn master_parts(
    document: &Document,
    writer: &mut BodyWriter<'_>,
    sets: [(&str, &HeaderFooterSet); 2],
    master: &mut String,
) -> Result<(), OdtWriteError> {
    for (tag, set) in sets {
        for (suffix, id) in [
            ("", &set.default),
            ("-left", &set.even_page),
            ("-first", &set.first_page),
        ] {
            if let Some(HeaderFooter { paragraphs }) =
                id.as_ref().and_then(|id| document.header_footers.get(id))
            {
                master.push_str(&format!("<style:{tag}{suffix}>"));
                writer.paragraphs(paragraphs, master)?;
                master.push_str(&format!("</style:{tag}{suffix}>"));
            }
        }
    }
    Ok(())
}

fn diagnostics(document: &Document, writer: &BodyWriter<'_>) -> Vec<Diagnostic> {
    let mut output = document.diagnostics.clone();
    for (loss, count) in &writer.losses {
        let (code, construct, action, impact, message) = match loss {
            Loss::Link => (
                DiagnosticCode::UnsafeContent,
                "link target",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "link target(s) were dropped because only http, https, mailto and in-document links are written",
            ),
            Loss::Anchor => (
                DiagnosticCode::UnsupportedContent,
                "link bookmark",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "in-document link(s) were written but lead nowhere because ODT output writes no bookmarks",
            ),
            Loss::Image => (
                DiagnosticCode::UnsupportedContent,
                "image format",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "image(s) were dropped because only PNG and JPEG within the size limit are written",
            ),
            Loss::ListMarker => (
                DiagnosticCode::UnsupportedContent,
                "list marker format",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "numbered list marker(s) that are not a prefix, a decimal, letter or roman number and a suffix (or beyond 64 distinct styles) were written as decimal numbers followed by a period",
            ),
            Loss::SectionHeaders => (
                DiagnosticCode::UnsupportedContent,
                "section header or footer",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "section(s) were written with the headers and footers of the section before because the document has more distinct sets of headers and footers than the master page limit",
            ),
        };
        output.push(Diagnostic {
            code,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: construct.to_owned(),
            action,
            fidelity_impact: impact,
            message: format!("{count} {message}."),
            reason: None,
        });
    }
    for (character, count) in &writer.dropped {
        let dropped = DroppedCharacter {
            character: *character,
            count: *count,
            first_offset: 0,
        };
        output.push(Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: dropped.construct(),
            action: dropped.action(),
            fidelity_impact: dropped.fidelity_impact(),
            message: dropped.message(&DroppedPosition::Unlocated),
            reason: Some(dropped.reason(&DroppedPosition::Unlocated)),
        });
    }
    output
}

fn meta_xml(document: &Document) -> String {
    let metadata = &document.metadata;
    let mut fields = String::from("<meta:generator>Iqleb</meta:generator>");
    let mut single = |tag: &str, value: &Option<String>| {
        if let Some(value) = value {
            fields.push_str(&format!("<{tag}>{}</{tag}>", escape(value)));
        }
    };
    single("dc:title", &metadata.title);
    single("dc:subject", &metadata.subject);
    single("dc:description", &metadata.description);
    single("dc:language", &metadata.language);
    for keyword in &metadata.keywords {
        fields.push_str(&format!("<meta:keyword>{}</meta:keyword>", escape(keyword)));
    }
    if !metadata.authors.is_empty() {
        fields.push_str(&format!(
            "<meta:initial-creator>{}</meta:initial-creator>",
            escape(&metadata.authors.join("; "))
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-meta {NAMESPACES} office:version=\"1.3\"><office:meta>{fields}</office:meta></office:document-meta>"
    )
}

fn manifest_xml(writer: &BodyWriter<'_>) -> String {
    let mut entries = format!(
        "<manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"{MIMETYPE}\"/>\
<manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
<manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
<manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>"
    );
    for id in &writer.image_order {
        if let Some(Some(placed)) = writer.images.get(id) {
            entries.push_str(&format!(
                "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>",
                placed.path, placed.media_type
            ));
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\">{entries}</manifest:manifest>"
    )
}

fn assemble(
    document: &Document,
    writer: &BodyWriter<'_>,
    content: &str,
    styles_xml: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, OdtWriteError> {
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
        "content.xml",
        content.as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "styles.xml",
        styles_xml.as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "meta.xml",
        meta_xml(document).as_bytes(),
        deflated,
        cancelled,
    )?;
    write_part(
        &mut zip,
        "META-INF/manifest.xml",
        manifest_xml(writer).as_bytes(),
        deflated,
        cancelled,
    )?;
    let mut seen: BTreeMap<&str, ()> = BTreeMap::new();
    for id in &writer.image_order {
        let Some(Some(placed)) = writer.images.get(id) else {
            continue;
        };
        if seen.insert(placed.path.as_str(), ()).is_some() {
            continue;
        }
        let media = document
            .media
            .get(id)
            .ok_or_else(|| OdtWriteError::Package("an image has no media bytes".to_owned()))?;
        write_part(&mut zip, &placed.path, &media.bytes, stored, cancelled)?;
    }
    let bytes = zip
        .finish()
        .map_err(|error| OdtWriteError::Package(error.to_string()))?
        .into_inner();
    if bytes.len() > MAX_ODT_PACKAGE_BYTES {
        return Err(OdtWriteError::LimitExceeded {
            limit: MAX_ODT_PACKAGE_BYTES,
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
) -> Result<(), OdtWriteError> {
    let failed = |error: &dyn std::fmt::Display| OdtWriteError::Package(error.to_string());
    zip.start_file(name, options)
        .map_err(|error| failed(&error))?;
    for chunk in bytes.chunks(CHUNK_BYTES) {
        if cancelled() {
            return Err(OdtWriteError::Cancelled);
        }
        zip.write_all(chunk).map_err(|error| failed(&error))?;
    }
    Ok(())
}
