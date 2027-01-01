use std::collections::BTreeSet;

use crate::document_security::xml::depth_error;
use crate::document_security::{PackageLimits, Relationship, SafetyCode, SafetyError, XmlReport};

pub(super) fn validate_entry_name(
    name: &str,
    limits: &PackageLimits,
) -> Result<String, SafetyError> {
    if name.is_empty()
        || name.len() > limits.max_name_bytes
        || name.contains('\0')
        || name.contains('\\')
        || name.starts_with('/')
        || is_drive_prefixed(name)
    {
        return Err(SafetyError::target(
            SafetyCode::UnsafePath,
            "zip-preflight",
            name,
            "ZIP entry path is rooted, drive-prefixed, non-normalized, or too long",
        ));
    }
    if name.ends_with("//") {
        return Err(SafetyError::target(
            SafetyCode::UnsafePath,
            "zip-preflight",
            name,
            "ZIP entry path has repeated trailing separators",
        ));
    }
    let trimmed = name.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(SafetyError::target(
            SafetyCode::UnsafePath,
            "zip-preflight",
            name,
            "ZIP directory name has no normal path component",
        ));
    }
    let components = trimmed.split('/').collect::<Vec<_>>();
    if components.len() > limits.max_path_components
        || components.iter().any(|component| {
            component.is_empty()
                || *component == "."
                || *component == ".."
                || component.len() > limits.max_component_bytes
                || component.contains(':')
        })
    {
        return Err(SafetyError::target(
            SafetyCode::UnsafePath,
            "zip-preflight",
            name,
            "ZIP entry path contains unsafe or excessive components",
        ));
    }
    Ok(trimmed.to_owned())
}

const ACTIVE_COMPONENTS: [&str; 4] = ["activex", "embeddings", "objectpool", "macros"];

pub(crate) fn is_embedded_workbook(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let mut components = lower.rsplit('/');
    components
        .next()
        .is_some_and(|file| file.ends_with(".xlsx"))
        && components.next() == Some("embeddings")
        && !components.any(|component| ACTIVE_COMPONENTS.contains(&component))
}

pub(super) fn reject_active_or_nested_content_for(
    name: &str,
    scripts_allowed: bool,
) -> Result<(), SafetyError> {
    if is_embedded_workbook(name) {
        return Ok(());
    }
    let lower = name.to_ascii_lowercase();
    let is_active_component = lower
        .trim_end_matches('/')
        .split('/')
        .any(|component| ACTIVE_COMPONENTS.contains(&component));
    let active_file = lower.ends_with("vbaproject.bin")
        || lower.ends_with("vbadata.xml")
        || lower.ends_with("oleobject.bin")
        || [
            ".exe", ".dll", ".com", ".bat", ".cmd", ".js", ".vbs", ".ps1", ".msi", ".scr",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix) && !(scripts_allowed && *suffix == ".js"));
    if is_active_component || active_file {
        return Err(SafetyError::target(
            SafetyCode::ActiveContent,
            "zip-preflight",
            name,
            "macros, ActiveX, embedded objects, and executable content are refused",
        ));
    }
    let nested_suffixes = [".zip", ".docx", ".pptx", ".xlsx", ".xlsm", ".ods", ".odp"];
    if nested_suffixes.iter().any(|suffix| lower.ends_with(suffix)) {
        return Err(SafetyError::target(
            SafetyCode::UnsupportedFeature,
            "zip-preflight",
            name,
            "nested package content is refused",
        ));
    }
    Ok(())
}

fn is_drive_prefixed(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub(super) fn is_always_read_docx_part(name: &str) -> bool {
    name.ends_with(".rels")
        || matches!(
            name,
            "[Content_Types].xml"
                | "__MACOSX/[Content_Types].xml"
                | "docProps/core.xml"
                | "word/document.xml"
                | "word/styles.xml"
                | "word/numbering.xml"
        )
}

pub(super) fn enforce_depth_on_read_docx_parts(
    reports: &[XmlReport],
    max_depth: usize,
) -> Result<(), SafetyError> {
    let read_targets = reports
        .iter()
        .flat_map(XmlReport::relationships)
        .filter(|relationship| {
            !relationship.is_external_hyperlink()
                && matches!(
                    relationship.relationship_type().rsplit('/').next(),
                    Some(
                        "officeDocument"
                            | "styles"
                            | "numbering"
                            | "header"
                            | "footer"
                            | "footnotes"
                            | "endnotes"
                    )
                )
        })
        .map(Relationship::target)
        .collect::<BTreeSet<_>>();
    reports
        .iter()
        .filter(|report| read_targets.contains(report.part()) && report.max_depth() > max_depth)
        .try_for_each(|report| Err(depth_error(report.part(), report.max_depth(), max_depth)))
}

pub(super) fn is_resource_fork_entry(name: &str) -> bool {
    name.strip_prefix("__MACOSX/").is_some_and(|rest| {
        rest.rsplit('/')
            .next()
            .is_some_and(|file| file.starts_with("._"))
    })
}

pub(crate) fn is_xml_part(name: &str) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels")
}

pub(crate) fn is_epub_xml_part(name: &str) -> bool {
    !name.starts_with("__MACOSX/")
        && [".xml", ".opf", ".ncx", ".xhtml", ".html", ".htm"]
            .iter()
            .any(|suffix| name.to_ascii_lowercase().ends_with(suffix))
}
