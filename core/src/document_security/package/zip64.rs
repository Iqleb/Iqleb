use std::io::{Read, Seek};

use super::bytes::{checked_end, le_u16, le_u32, le_u64, malformed_zip, read_array, read_bytes};
use super::directory::{EOCD_SIG, EOCD_SIZE};
use crate::document_security::{SafetyCode, SafetyError};

const EOCD64_LOCATOR_SIG: u32 = 0x0706_4b50;
const EOCD64_SIG: u32 = 0x0606_4b50;
pub(super) const ZIP64_EXTRA_ID: u16 = 0x0001;
const EOCD64_LOCATOR_SIZE: u64 = 20;
const EOCD64_FIXED_SIZE: u64 = 56;
const MAX_COMMENT: u64 = u16::MAX as u64;

pub(super) fn find_eocd<R: Read + Seek>(input: &mut R, input_len: u64) -> Result<u64, SafetyError> {
    let scan_len = input_len.min(EOCD_SIZE + MAX_COMMENT);
    let scan_start = input_len - scan_len;
    let scan = read_bytes(input, scan_start, scan_len)?;
    for index in (0..=scan.len().saturating_sub(EOCD_SIZE as usize)).rev() {
        if le_u32(&scan, index) != EOCD_SIG {
            continue;
        }
        let comment_len = le_u16(&scan, index + 20) as u64;
        let eocd_end = (index as u64)
            .checked_add(EOCD_SIZE)
            .and_then(|end| end.checked_add(comment_len));
        if eocd_end == Some(scan_len) {
            return Ok(scan_start + index as u64);
        }
    }
    Err(malformed_zip(
        "ZIP EOCD record is missing or its comment length is invalid",
    ))
}

pub(super) struct Zip64Eocd {
    pub(super) record_count: u64,
    pub(super) central_size: u64,
    pub(super) central_offset: u64,
    pub(super) record_offset: u64,
}

pub(super) fn read_zip64_eocd<R: Read + Seek>(
    input: &mut R,
    eocd_offset: u64,
) -> Result<Zip64Eocd, SafetyError> {
    let locator_offset = eocd_offset
        .checked_sub(EOCD64_LOCATOR_SIZE)
        .ok_or_else(|| malformed_zip("ZIP64 locator is missing"))?;
    let locator = read_array::<20, _>(input, locator_offset)?;
    if le_u32(&locator, 0) != EOCD64_LOCATOR_SIG {
        return Err(malformed_zip("ZIP64 locator signature is invalid"));
    }
    if le_u32(&locator, 4) != 0 || le_u32(&locator, 16) != 1 {
        return Err(SafetyError::new(
            SafetyCode::UnsupportedFeature,
            "zip-preflight",
            "multi-disk ZIP64 archives are refused",
        ));
    }
    let record_offset = le_u64(&locator, 8);
    checked_end(
        record_offset,
        EOCD64_FIXED_SIZE,
        locator_offset,
        "ZIP64 EOCD",
    )?;
    let fixed = read_array::<56, _>(input, record_offset)?;
    if le_u32(&fixed, 0) != EOCD64_SIG {
        return Err(malformed_zip("ZIP64 EOCD signature is invalid"));
    }
    let declared_size = le_u64(&fixed, 4);
    if declared_size < 44 {
        return Err(malformed_zip(
            "ZIP64 EOCD is shorter than its required fields",
        ));
    }
    checked_end(
        record_offset,
        12u64
            .checked_add(declared_size)
            .ok_or_else(|| malformed_zip("ZIP64 EOCD size overflows"))?,
        locator_offset,
        "ZIP64 EOCD",
    )?;
    if le_u32(&fixed, 16) != 0
        || le_u32(&fixed, 20) != 0
        || le_u64(&fixed, 24) != le_u64(&fixed, 32)
    {
        return Err(SafetyError::new(
            SafetyCode::UnsupportedFeature,
            "zip-preflight",
            "multi-disk ZIP64 central directories are refused",
        ));
    }
    Ok(Zip64Eocd {
        record_count: le_u64(&fixed, 32),
        central_size: le_u64(&fixed, 40),
        central_offset: le_u64(&fixed, 48),
        record_offset,
    })
}

#[derive(Default)]
pub(super) struct Zip64Values {
    pub(super) uncompressed_size: Option<u64>,
    pub(super) compressed_size: Option<u64>,
    pub(super) local_offset: Option<u64>,
    pub(super) disk: Option<u32>,
}

pub(super) fn parse_zip64_extra(
    extra: &[u8],
    need_uncompressed: bool,
    need_compressed: bool,
    need_offset: bool,
    need_disk: bool,
) -> Result<Zip64Values, SafetyError> {
    if !(need_uncompressed || need_compressed || need_offset || need_disk) {
        return Ok(Zip64Values::default());
    }
    let mut offset = 0usize;
    let mut zip64 = None;
    while offset < extra.len() {
        let header_end = offset
            .checked_add(4)
            .ok_or_else(|| malformed_zip("ZIP extra field overflows"))?;
        if header_end > extra.len() {
            return Err(malformed_zip("truncated ZIP extra field header"));
        }
        let id = le_u16(extra, offset);
        let size = le_u16(extra, offset + 2) as usize;
        let data_start = header_end;
        let data_end = data_start
            .checked_add(size)
            .ok_or_else(|| malformed_zip("ZIP extra field length overflows"))?;
        if data_end > extra.len() {
            return Err(malformed_zip("truncated ZIP extra field data"));
        }
        if id == ZIP64_EXTRA_ID {
            if zip64.is_some() {
                return Err(malformed_zip("duplicate ZIP64 extra field"));
            }
            let mut cursor = data_start;
            let mut values = Zip64Values::default();
            if need_uncompressed {
                values.uncompressed_size = Some(read_u64_extra(extra, &mut cursor, data_end)?);
            }
            if need_compressed {
                values.compressed_size = Some(read_u64_extra(extra, &mut cursor, data_end)?);
            }
            if need_offset {
                values.local_offset = Some(read_u64_extra(extra, &mut cursor, data_end)?);
            }
            if need_disk {
                if cursor
                    .checked_add(4)
                    .filter(|end| *end <= data_end)
                    .is_none()
                {
                    return Err(malformed_zip("ZIP64 disk field is truncated"));
                }
                values.disk = Some(le_u32(extra, cursor));
            }
            zip64 = Some(values);
        }
        offset = data_end;
    }
    zip64.ok_or_else(|| malformed_zip("ZIP64 sentinel has no ZIP64 extra field"))
}

fn read_u64_extra(extra: &[u8], cursor: &mut usize, data_end: usize) -> Result<u64, SafetyError> {
    let end = cursor
        .checked_add(8)
        .filter(|end| *end <= data_end)
        .ok_or_else(|| malformed_zip("ZIP64 field is truncated"))?;
    let value = le_u64(extra, *cursor);
    *cursor = end;
    Ok(value)
}
