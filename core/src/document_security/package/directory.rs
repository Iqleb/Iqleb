use std::collections::BTreeSet;
use std::io::{Read, Seek};

use zip::CompressionMethod;

use super::bytes::{checked_end, le_u16, le_u32, malformed_zip, read_array, read_bytes};
use super::names::{reject_active_or_nested_content_for, validate_entry_name};
use super::zip64::{find_eocd, parse_zip64_extra, read_zip64_eocd};
use super::CentralEntry;
use crate::document_security::{
    expansion_ceiling, PackageLimits, SafetyCode, SafetyError, WorkControl,
};

pub(super) const EOCD_SIG: u32 = 0x0605_4b50;
const CENTRAL_HEADER_SIG: u32 = 0x0201_4b50;
const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;
const DATA_DESCRIPTOR_FLAG: u16 = 0x0008;
pub(super) const EOCD_SIZE: u64 = 22;
const MAX_PREALLOCATED_ENTRIES: usize = 1_024;
pub(super) const CFB_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const CENTRAL_HEADER_SIZE: u64 = 46;
const LOCAL_HEADER_SIZE: u64 = 30;
const U16_SENTINEL: u16 = u16::MAX;
const U32_SENTINEL: u32 = u32::MAX;

pub(super) fn preflight_central_directory<R: Read + Seek>(
    input: &mut R,
    input_len: u64,
    limits: &PackageLimits,
    control: &WorkControl,
    scripts_allowed: bool,
) -> Result<Vec<CentralEntry>, SafetyError> {
    if input_len < EOCD_SIZE {
        return Err(malformed_zip("package is shorter than the ZIP EOCD record"));
    }
    if read_array::<8, _>(input, 0)? == CFB_SIGNATURE {
        return Err(SafetyError::new(
            SafetyCode::Encrypted,
            "zip-preflight",
            "document is password-protected; remove the password and try again",
        ));
    }
    let eocd_offset = find_eocd(input, input_len)?;
    let eocd = read_array::<22, _>(input, eocd_offset)?;
    if le_u32(&eocd, 0) != EOCD_SIG {
        return Err(malformed_zip("EOCD signature is invalid"));
    }

    let disk = le_u16(&eocd, 4);
    let central_disk = le_u16(&eocd, 6);
    let records_on_disk = le_u16(&eocd, 8);
    let records_total = le_u16(&eocd, 10);
    if disk != 0 || central_disk != 0 || records_on_disk != records_total {
        return Err(SafetyError::new(
            SafetyCode::UnsupportedFeature,
            "zip-preflight",
            "multi-disk ZIP archives are refused",
        ));
    }

    let classic_size = le_u32(&eocd, 12);
    let classic_offset = le_u32(&eocd, 16);
    let needs_zip64 = records_on_disk == U16_SENTINEL
        || records_total == U16_SENTINEL
        || classic_size == U32_SENTINEL
        || classic_offset == U32_SENTINEL;
    let (record_count, central_size, central_offset, central_end_bound) = if needs_zip64 {
        let zip64 = read_zip64_eocd(input, eocd_offset)?;
        (
            zip64.record_count,
            zip64.central_size,
            zip64.central_offset,
            zip64.record_offset,
        )
    } else {
        (
            records_total as u64,
            classic_size as u64,
            classic_offset as u64,
            eocd_offset,
        )
    };

    if record_count > limits.max_entries {
        return Err(SafetyError::limit(
            "zip-preflight",
            "ZIP entries",
            record_count,
            limits.max_entries,
        ));
    }
    let central_end = checked_end(
        central_offset,
        central_size,
        central_end_bound,
        "central directory",
    )?;
    let mut offset = central_offset;
    let capacity = usize::try_from(record_count).map_err(|_| {
        SafetyError::new(
            SafetyCode::Malformed,
            "zip-preflight",
            "ZIP entry count does not fit this platform",
        )
    })?;
    let mut entries = Vec::with_capacity(capacity.min(MAX_PREALLOCATED_ENTRIES));
    let mut names = BTreeSet::new();
    let mut declared_total = 0u64;
    let package_ratio_limit = expansion_ceiling(input_len, limits.max_expanded_bytes);

    for _ in 0..record_count {
        control.checkpoint()?;
        checked_end(
            offset,
            CENTRAL_HEADER_SIZE,
            central_end,
            "central directory entry",
        )?;
        let fixed = read_array::<46, _>(input, offset)?;
        if le_u32(&fixed, 0) != CENTRAL_HEADER_SIG {
            return Err(malformed_zip(
                "central directory entry signature is invalid",
            ));
        }
        let flags = le_u16(&fixed, 8);
        let method = le_u16(&fixed, 10);
        if flags & 1 != 0 {
            return Err(SafetyError::new(
                SafetyCode::Encrypted,
                "zip-preflight",
                "encrypted ZIP entries are refused",
            ));
        }
        if method != 0 && method != 8 {
            return Err(SafetyError::new(
                SafetyCode::UnsupportedFeature,
                "zip-preflight",
                format!("ZIP compression method {method} is not Store or Deflate"),
            ));
        }
        let name_len = le_u16(&fixed, 28) as u64;
        let extra_len = le_u16(&fixed, 30) as u64;
        let comment_len = le_u16(&fixed, 32) as u64;
        let variable_len = name_len
            .checked_add(extra_len)
            .and_then(|sum| sum.checked_add(comment_len))
            .ok_or_else(|| malformed_zip("central directory variable fields overflow"))?;
        let record_end = checked_end(
            offset
                .checked_add(CENTRAL_HEADER_SIZE)
                .ok_or_else(|| malformed_zip("central directory offset overflows"))?,
            variable_len,
            central_end,
            "central directory entry",
        )?;
        if name_len > limits.max_name_bytes as u64 {
            return Err(SafetyError::limit(
                "zip-preflight",
                "ZIP entry name bytes",
                name_len,
                limits.max_name_bytes as u64,
            ));
        }
        let variable_offset = offset + CENTRAL_HEADER_SIZE;
        let name = read_bytes(input, variable_offset, name_len)?;
        let extra = read_bytes(input, variable_offset + name_len, extra_len)?;
        let name = std::str::from_utf8(&name).map_err(|_| {
            SafetyError::new(
                SafetyCode::UnsafePath,
                "zip-preflight",
                "ZIP entry names must be UTF-8",
            )
        })?;
        let normalized_name = validate_entry_name(name, limits)?;
        if !names.insert(normalized_name.clone()) {
            return Err(SafetyError::target(
                SafetyCode::UnsafePath,
                "zip-preflight",
                normalized_name,
                "duplicate normalized ZIP entry name",
            ));
        }
        reject_active_or_nested_content_for(name, scripts_allowed)?;

        let zip64 = parse_zip64_extra(
            &extra,
            le_u32(&fixed, 24) == U32_SENTINEL,
            le_u32(&fixed, 20) == U32_SENTINEL,
            le_u32(&fixed, 42) == U32_SENTINEL,
            le_u16(&fixed, 34) == U16_SENTINEL,
        )?;
        let uncompressed_size = zip64.uncompressed_size.unwrap_or(le_u32(&fixed, 24) as u64);
        let compressed_size = zip64.compressed_size.unwrap_or(le_u32(&fixed, 20) as u64);
        let local_offset = zip64.local_offset.unwrap_or(le_u32(&fixed, 42) as u64);
        let entry_disk = zip64.disk.unwrap_or(le_u16(&fixed, 34) as u32);
        if entry_disk != 0 {
            return Err(SafetyError::new(
                SafetyCode::UnsupportedFeature,
                "zip-preflight",
                "multi-disk ZIP entry is refused",
            ));
        }
        let entry_ratio_limit = expansion_ceiling(compressed_size, limits.max_entry_bytes);
        if uncompressed_size > entry_ratio_limit {
            return Err(SafetyError::limit(
                "zip-preflight",
                "declared ZIP entry expansion",
                uncompressed_size,
                entry_ratio_limit,
            ));
        }
        declared_total = declared_total
            .checked_add(uncompressed_size)
            .ok_or_else(|| {
                SafetyError::limit(
                    "zip-preflight",
                    "declared ZIP expansion",
                    u64::MAX,
                    limits.max_expanded_bytes,
                )
            })?;
        if declared_total > limits.max_expanded_bytes || declared_total > package_ratio_limit {
            return Err(SafetyError::limit(
                "zip-preflight",
                "declared ZIP expansion",
                declared_total,
                limits.max_expanded_bytes.min(package_ratio_limit),
            ));
        }
        verify_local_header(
            input,
            central_offset,
            name.as_bytes(),
            flags,
            method,
            le_u32(&fixed, 16),
            compressed_size,
            uncompressed_size,
            local_offset,
        )?;

        entries.push(CentralEntry {
            name: name.to_owned(),
            normalized_name,
            method,
            compressed_size,
            uncompressed_size,
        });
        offset = record_end;
    }
    if offset != central_end {
        return Err(malformed_zip(
            "central directory record count does not consume its declared size",
        ));
    }
    Ok(entries)
}

#[allow(clippy::too_many_arguments)]
fn verify_local_header<R: Read + Seek>(
    input: &mut R,
    central_offset: u64,
    central_name: &[u8],
    central_flags: u16,
    central_method: u16,
    central_crc32: u32,
    central_compressed: u64,
    central_uncompressed: u64,
    local_offset: u64,
) -> Result<(), SafetyError> {
    let fixed_end = checked_end(
        local_offset,
        LOCAL_HEADER_SIZE,
        central_offset,
        "local header",
    )?;
    let fixed = read_array::<30, _>(input, local_offset)?;
    if le_u32(&fixed, 0) != LOCAL_HEADER_SIG {
        return Err(malformed_zip("local ZIP header signature is invalid"));
    }
    let local_flags = le_u16(&fixed, 6);
    let local_method = le_u16(&fixed, 8);
    let data_descriptor = central_flags & DATA_DESCRIPTOR_FLAG != 0;
    if local_flags != central_flags
        || local_method != central_method
        || (!data_descriptor && le_u32(&fixed, 14) != central_crc32)
    {
        return Err(malformed_zip("local and central ZIP metadata disagree"));
    }
    let name_len = le_u16(&fixed, 26) as u64;
    let extra_len = le_u16(&fixed, 28) as u64;
    let variable_end = checked_end(
        fixed_end,
        name_len
            .checked_add(extra_len)
            .ok_or_else(|| malformed_zip("local ZIP variable fields overflow"))?,
        central_offset,
        "local header",
    )?;
    let local_name = read_bytes(input, fixed_end, name_len)?;
    if local_name != central_name {
        return Err(malformed_zip("local and central ZIP file names disagree"));
    }
    let local_extra = read_bytes(input, fixed_end + name_len, extra_len)?;
    let zip64 = parse_zip64_extra(
        &local_extra,
        le_u32(&fixed, 22) == U32_SENTINEL,
        le_u32(&fixed, 18) == U32_SENTINEL,
        false,
        false,
    )?;
    let local_uncompressed = zip64.uncompressed_size.unwrap_or(le_u32(&fixed, 22) as u64);
    let local_compressed = zip64.compressed_size.unwrap_or(le_u32(&fixed, 18) as u64);
    if !data_descriptor
        && (local_uncompressed != central_uncompressed || local_compressed != central_compressed)
    {
        return Err(malformed_zip("local and central ZIP sizes disagree"));
    }
    checked_end(
        variable_end,
        central_compressed,
        central_offset,
        "ZIP entry data",
    )?;
    Ok(())
}

pub(super) fn verify_zip_archive_entry<R: Read>(
    file: &zip::read::ZipFile<'_, R>,
    central: &CentralEntry,
) -> Result<(), SafetyError> {
    if file.name().ok().as_deref() != Some(central.name.as_str())
        || file.encrypted()
        || file.compressed_size() != central.compressed_size
        || file.size() != central.uncompressed_size
        || file.compression()
            != if central.method == 0 {
                CompressionMethod::STORE
            } else {
                CompressionMethod::DEFLATE
            }
    {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "zip-archive",
            &central.name,
            "ZipArchive metadata disagrees with strict central-directory preflight",
        ));
    }
    Ok(())
}
