mod bytes;
mod directory;
mod names;
mod odf;
mod reader;
mod single_entry;
#[cfg(test)]
mod tests;
mod zip64;

use std::collections::BTreeSet;
use std::io::{self, BufReader, Read, Seek, SeekFrom};

use zip::ZipArchive;

use crate::document_security::xml::{
    reachable_parts, validate_embedded_workbooks, validate_relationship_chains,
    validate_xml_scoped, RelationshipPolicy, XmlBudget,
};
use crate::document_security::{
    expansion_ceiling, ProcessingLimits, SafetyCode, SafetyError, WorkControl, XmlReport,
};
use bytes::{entry_io_error, zip_error, zip_io_error};
use directory::{preflight_central_directory, verify_zip_archive_entry};
use names::{enforce_depth_on_read_docx_parts, is_always_read_docx_part, is_resource_fork_entry};
pub(super) use names::{is_embedded_workbook, is_epub_xml_part, is_xml_part};
pub(crate) use odf::validate_odf;
pub(crate) use reader::{read_part, BoundedEntryReader};
pub(crate) use single_entry::read_single_entry;

const READ_CHECKPOINT_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageManifest {
    entries: BTreeSet<String>,
    xml_parts: Vec<XmlReport>,
}

impl PackageManifest {
    pub(crate) fn entries(&self) -> &BTreeSet<String> {
        &self.entries
    }

    pub(crate) fn xml_parts(&self) -> &[XmlReport] {
        &self.xml_parts
    }
}

#[derive(Clone, Debug)]
struct CentralEntry {
    name: String,
    normalized_name: String,
    method: u16,
    compressed_size: u64,
    uncompressed_size: u64,
}

pub(crate) fn validate_ooxml<R: Read + Seek>(
    input: &mut R,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<PackageManifest, SafetyError> {
    validate_package(
        input,
        limits,
        control,
        RelationshipPolicy::RefuseAllExternal,
        false,
    )
}

pub(crate) fn validate_docx_ooxml<R: Read + Seek>(
    input: &mut R,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<PackageManifest, SafetyError> {
    validate_package(
        input,
        limits,
        control,
        RelationshipPolicy::AllowInertHyperlinks,
        false,
    )
}

pub(crate) fn validate_presentation_ooxml<R: Read + Seek>(
    input: &mut R,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<PackageManifest, SafetyError> {
    validate_package(
        input,
        limits,
        control,
        RelationshipPolicy::AllowInertHyperlinksAndBackReferences,
        false,
    )
}

pub(crate) fn validate_epub<R: Read + Seek>(
    input: &mut R,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<PackageManifest, SafetyError> {
    validate_package(
        input,
        limits,
        control,
        RelationshipPolicy::RefuseAllExternal,
        true,
    )
}

fn validate_package<R: Read + Seek>(
    input: &mut R,
    limits: &ProcessingLimits,
    control: &WorkControl,
    relationship_policy: RelationshipPolicy,
    epub: bool,
) -> Result<PackageManifest, SafetyError> {
    control.checkpoint()?;
    let measured_len = input.seek(SeekFrom::End(0)).map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "zip-preflight",
            format!("cannot measure package input: {error}"),
        )
    })?;
    if measured_len > limits.package.max_input_bytes {
        return Err(SafetyError::limit(
            "zip-preflight",
            "package input bytes",
            measured_len,
            limits.package.max_input_bytes,
        ));
    }
    input.seek(SeekFrom::Start(0)).map_err(zip_io_error)?;
    let entries = preflight_central_directory(input, measured_len, &limits.package, control, epub)?;
    let entry_names = entries
        .iter()
        .map(|entry| entry.normalized_name.clone())
        .collect::<BTreeSet<_>>();

    input.seek(SeekFrom::Start(0)).map_err(zip_io_error)?;
    let mut archive = ZipArchive::new(input).map_err(zip_error)?;
    if archive.len() != entries.len() {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "zip-archive",
            "ZipArchive entry count disagrees with the checked central directory",
        ));
    }

    let package_actual_limit = expansion_ceiling(measured_len, limits.package.max_expanded_bytes);
    let mut actual_expanded_bytes = 0u64;
    let mut xml_budget = if epub {
        XmlBudget::xhtml(entry_names.clone())
    } else {
        XmlBudget::with_relationship_policy(entry_names.clone(), relationship_policy)
    };
    let mut xml_parts = Vec::new();
    let defer_unread_depth = relationship_policy == RelationshipPolicy::AllowInertHyperlinks;

    for (index, central) in entries.iter().enumerate() {
        control.checkpoint()?;
        let file = archive.by_index(index).map_err(zip_error)?;
        verify_zip_archive_entry(&file, central)?;
        let entry_actual_limit =
            expansion_ceiling(central.compressed_size, limits.package.max_entry_bytes);
        let before_entry = actual_expanded_bytes;

        if (epub && is_epub_xml_part(&central.name)) || (!epub && is_xml_part(&central.name)) {
            let bounded = BoundedEntryReader::new(
                file,
                &central.name,
                entry_actual_limit,
                package_actual_limit,
                &mut actual_expanded_bytes,
                control,
            );
            let buffered = BufReader::with_capacity(READ_CHECKPOINT_BYTES, bounded);
            let report = validate_xml_scoped(
                &central.name,
                buffered,
                &limits.xml,
                control,
                &mut xml_budget,
                !defer_unread_depth || is_always_read_docx_part(&central.name),
                defer_unread_depth
                    && (is_resource_fork_entry(&central.name)
                        || !is_always_read_docx_part(&central.name)),
            )?;
            xml_parts.push(report);
        } else {
            let mut bounded = BoundedEntryReader::new(
                file,
                &central.name,
                entry_actual_limit,
                package_actual_limit,
                &mut actual_expanded_bytes,
                control,
            );
            io::copy(&mut bounded, &mut io::sink()).map_err(entry_io_error)?;
        }

        if actual_expanded_bytes - before_entry != central.uncompressed_size {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "zip-stream",
                &central.name,
                "actual expanded bytes disagree with the central-directory size",
            ));
        }
    }

    if defer_unread_depth {
        enforce_depth_on_read_docx_parts(&xml_parts, limits.xml.max_depth)?;
    }
    validate_relationship_chains(
        &xml_parts,
        &limits.xml,
        relationship_policy == RelationshipPolicy::AllowInertHyperlinksAndBackReferences,
    )?;
    if defer_unread_depth {
        let reached = reachable_parts(&xml_parts)?;
        if let Some(error) = xml_parts
            .iter()
            .filter(|report| reached.contains(report.part()))
            .find_map(|report| report.deferred_error())
        {
            return Err(error.clone());
        }
    }
    validate_embedded_workbooks(&entry_names, &xml_parts)?;

    Ok(PackageManifest {
        entries: entry_names,
        xml_parts,
    })
}
