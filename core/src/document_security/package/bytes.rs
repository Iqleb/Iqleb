use std::io::{self, Read, Seek, SeekFrom};

use crate::document_security::{SafetyCode, SafetyError};

const MAX_FIELD_BYTES: usize = 22 + u16::MAX as usize;

pub(super) fn checked_end(
    offset: u64,
    len: u64,
    bound: u64,
    name: &str,
) -> Result<u64, SafetyError> {
    let end = offset
        .checked_add(len)
        .ok_or_else(|| malformed_zip(&format!("{name} range overflows")))?;
    if end > bound {
        return Err(malformed_zip(&format!(
            "{name} is outside the ZIP structure"
        )));
    }
    Ok(end)
}

pub(super) fn read_array<const N: usize, R: Read + Seek>(
    input: &mut R,
    offset: u64,
) -> Result<[u8; N], SafetyError> {
    let mut bytes = [0u8; N];
    input.seek(SeekFrom::Start(offset)).map_err(zip_io_error)?;
    input.read_exact(&mut bytes).map_err(zip_io_error)?;
    Ok(bytes)
}

pub(super) fn read_bytes<R: Read + Seek>(
    input: &mut R,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, SafetyError> {
    let len = usize::try_from(len)
        .ok()
        .filter(|&len| len <= MAX_FIELD_BYTES)
        .ok_or_else(|| malformed_zip("ZIP field does not fit memory"))?;
    let mut bytes = vec![0u8; len.min(MAX_FIELD_BYTES)];
    input.seek(SeekFrom::Start(offset)).map_err(zip_io_error)?;
    input.read_exact(&mut bytes).map_err(zip_io_error)?;
    Ok(bytes)
}

pub(super) fn le_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

pub(super) fn le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

pub(super) fn le_u64(bytes: &[u8], offset: usize) -> u64 {
    let mut out = [0u8; 8];
    out.copy_from_slice(&bytes[offset..offset + 8]);
    u64::from_le_bytes(out)
}

pub(super) fn malformed_zip(detail: &str) -> SafetyError {
    SafetyError::new(SafetyCode::Malformed, "zip-preflight", detail)
}

pub(super) fn zip_error(error: zip::result::ZipError) -> SafetyError {
    let detail = match error {
        zip::result::ZipError::Io(_) | zip::result::ZipError::InvalidArchive(_) => {
            "the ZIP package is damaged".to_owned()
        }
        other => other.to_string(),
    };
    SafetyError::new(SafetyCode::Malformed, "zip-archive", detail)
}

pub(super) fn zip_io_error(error: io::Error) -> SafetyError {
    SafetyError::damaged_stream("zip-preflight", &error)
}

pub(super) fn entry_io_error(error: io::Error) -> SafetyError {
    if let Some(safety) = error
        .get_ref()
        .and_then(|source| source.downcast_ref::<SafetyError>())
    {
        return safety.clone();
    }
    SafetyError::damaged_stream("zip-stream", &error)
}
