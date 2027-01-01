use std::io::{Read, Seek, SeekFrom};

use zip::ZipArchive;

use super::bytes::{entry_io_error, zip_error, zip_io_error};
use super::directory::{preflight_central_directory, verify_zip_archive_entry};
use super::reader::BoundedEntryReader;
use super::CentralEntry;
use crate::document_security::{
    expansion_ceiling, ProcessingLimits, SafetyCode, SafetyError, WorkControl, MIB,
};

const MAX_SINGLE_ENTRY_BYTES: u64 = 64 * MIB;

pub(crate) fn read_single_entry<R: Read + Seek>(
    input: &mut R,
    part: &'static str,
    suffix: &str,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<Vec<u8>, SafetyError> {
    read_entry(input, part, suffix, limits, control, |entry| {
        names_entry(entry, suffix)
    })
}

pub(super) fn read_entry<R: Read + Seek>(
    input: &mut R,
    part: &'static str,
    wanted: &str,
    limits: &ProcessingLimits,
    control: &WorkControl,
    is_wanted: impl Fn(&CentralEntry) -> bool,
) -> Result<Vec<u8>, SafetyError> {
    control.checkpoint()?;
    let input_len = input.seek(SeekFrom::End(0)).map_err(zip_io_error)?;
    if input_len > limits.package.max_input_bytes {
        return Err(SafetyError::limit(
            "zip-preflight",
            "package input bytes",
            input_len,
            limits.package.max_input_bytes,
        ));
    }
    input.seek(SeekFrom::Start(0)).map_err(zip_io_error)?;
    let entries = preflight_central_directory(input, input_len, &limits.package, control, false)?;
    let matching: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| is_wanted(entry))
        .map(|(index, _)| index)
        .collect();
    let [index] = matching[..] else {
        let found = if matching.is_empty() {
            format!("holds no {wanted} entry")
        } else {
            format!("holds {} {wanted} entries", matching.len())
        };
        return Err(SafetyError::target(
            SafetyCode::UnsupportedContent,
            "zip-entry",
            part,
            format!("the ZIP {found}; it must hold exactly one"),
        ));
    };
    let central = &entries[index];
    input.seek(SeekFrom::Start(0)).map_err(zip_io_error)?;
    let mut archive = ZipArchive::new(input).map_err(zip_error)?;
    if archive.len() != entries.len() {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "zip-archive",
            "ZipArchive entry count disagrees with the checked central directory",
        ));
    }
    let file = archive.by_index(index).map_err(zip_error)?;
    verify_zip_archive_entry(&file, central)?;
    let entry_limit = expansion_ceiling(central.compressed_size, limits.package.max_entry_bytes)
        .min(MAX_SINGLE_ENTRY_BYTES);
    let mut package_bytes = 0u64;
    let mut bounded = BoundedEntryReader::new(
        file,
        &central.name,
        entry_limit,
        entry_limit,
        &mut package_bytes,
        control,
    );
    let mut bytes = Vec::new();
    bounded
        .by_ref()
        .take(MAX_SINGLE_ENTRY_BYTES)
        .read_to_end(&mut bytes)
        .map_err(entry_io_error)?;
    if bytes.len() as u64 != central.uncompressed_size {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "zip-stream",
            &central.name,
            "actual expanded bytes disagree with the central-directory size",
        ));
    }
    Ok(bytes)
}

fn names_entry(entry: &CentralEntry, suffix: &str) -> bool {
    !entry.name.ends_with('/')
        && !entry.normalized_name.starts_with("__MACOSX/")
        && entry.normalized_name.to_ascii_lowercase().ends_with(suffix)
}
