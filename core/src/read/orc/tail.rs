use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use super::errors::{invalid, lzo_unsupported, undecodable};
use crate::IqlebError;

const ORC_TAIL_PROBE_BYTES: u64 = 256;
const LZO: u64 = 3;
pub(super) const MAX_ORC_METADATA_BYTES: u64 = 64 * 1024 * 1024;

pub(super) fn read_at(file: &File, offset: u64, bytes: &mut [u8]) -> io::Result<()> {
    let mut clone = file.try_clone()?;
    clone.seek(SeekFrom::Start(offset))?;
    clone.read_exact(bytes)
}

pub(super) fn postscript_lengths(bytes: &[u8]) -> Result<(u64, u64, u64), String> {
    let mut offset = 0usize;
    let mut footer = None;
    let mut compression = 0u64;
    let mut metadata = 0u64;

    while offset < bytes.len() {
        let key = read_varint(bytes, &mut offset)?;
        let field = key >> 3;
        let wire = key & 0x07;
        match wire {
            0 => {
                let value = read_varint(bytes, &mut offset)?;
                if field == 1 {
                    footer = Some(value);
                } else if field == 2 {
                    compression = value;
                } else if field == 5 {
                    metadata = value;
                }
            }
            1 => skip_bytes(bytes, &mut offset, 8)?,
            2 => {
                let length = read_varint(bytes, &mut offset)?;
                let length = usize::try_from(length)
                    .map_err(|_| "postscript field length exceeds this platform")?;
                skip_bytes(bytes, &mut offset, length)?;
            }
            5 => skip_bytes(bytes, &mut offset, 4)?,
            other => return Err(format!("unsupported postscript wire type {other}")),
        }
    }

    let footer = footer.ok_or_else(|| "postscript has no footer length".to_string())?;
    Ok((footer, compression, metadata))
}

pub(super) fn read_varint(bytes: &[u8], offset: &mut usize) -> Result<u64, String> {
    let mut value = 0u64;
    for index in 0..10 {
        let byte = *bytes
            .get(*offset)
            .ok_or_else(|| "truncated postscript varint".to_string())?;
        *offset += 1;
        let shift = index * 7;
        let bits = u64::from(byte & 0x7f);
        if index == 9 && (bits > 1 || byte & 0x80 != 0) {
            return Err("postscript varint overflows u64".to_string());
        }
        value |= bits
            .checked_shl(shift)
            .ok_or_else(|| "postscript varint overflows u64".to_string())?;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("postscript varint is too long".to_string())
}

fn skip_bytes(bytes: &[u8], offset: &mut usize, count: usize) -> Result<(), String> {
    *offset = offset
        .checked_add(count)
        .ok_or_else(|| "postscript field length overflows".to_string())?;
    if *offset > bytes.len() {
        return Err("truncated postscript field".to_string());
    }
    Ok(())
}

pub(super) struct OrcTail {
    pub(super) file_len: u64,
    pub(super) footer_start: u64,
    pub(super) footer_len: u64,
    pub(super) metadata_start: u64,
    pub(super) metadata_len: u64,
    pub(super) compression: u64,
}

pub(super) fn preflight(path: &Path, file: &File) -> Result<OrcTail, IqlebError> {
    let file_len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    if file_len < 4 {
        return Err(invalid(
            path,
            "file is shorter than the ORC header and postscript",
        ));
    }

    let mut magic = [0u8; 3];
    read_at(file, 0, &mut magic).map_err(|e| IqlebError::io(path, e))?;
    if magic != *b"ORC" {
        return Err(invalid(path, "missing the ORC magic header"));
    }

    let probe_len = file_len.min(ORC_TAIL_PROBE_BYTES);
    let mut tail = vec![0u8; probe_len as usize];
    read_at(file, file_len - probe_len, &mut tail).map_err(|e| IqlebError::io(path, e))?;
    let postscript_end = tail.len() - 1;
    let postscript_len = usize::from(tail[postscript_end]);
    let postscript_start = postscript_end
        .checked_sub(postscript_len)
        .ok_or_else(|| undecodable(path))?;
    let (footer_len, compression, metadata_len) =
        postscript_lengths(&tail[postscript_start..postscript_end])
            .map_err(|_| undecodable(path))?;
    if compression == LZO {
        return Err(lzo_unsupported(path));
    }
    let sections_len = footer_len
        .checked_add(metadata_len)
        .ok_or_else(|| undecodable(path))?;
    if sections_len > MAX_ORC_METADATA_BYTES {
        return Err(invalid(
            path,
            format!(
                "ORC footer and metadata occupy {sections_len} bytes, above Iqleb's {MAX_ORC_METADATA_BYTES}-byte limit"
            ),
        ));
    }
    let payload_len = file_len
        .checked_sub(1 + postscript_len as u64)
        .ok_or_else(|| undecodable(path))?;
    if sections_len > payload_len {
        return Err(undecodable(path));
    }

    let footer_start = payload_len - footer_len;

    Ok(OrcTail {
        file_len,
        footer_start,
        footer_len,
        metadata_start: footer_start - metadata_len,
        metadata_len,
        compression,
    })
}
