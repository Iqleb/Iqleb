use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::human_bytes;
use crate::IqlebError;

pub(super) const EOCD_SIG: u32 = 0x0605_4b50;
const EOCD64_LOCATOR_SIG: u32 = 0x0706_4b50;
const EOCD64_SIG: u32 = 0x0606_4b50;
pub(super) const CENTRAL_HEADER_SIG: u32 = 0x0201_4b50;
pub(super) const ZIP64_EXTRA_ID: u16 = 0x0001;

const EOCD_SIZE: u64 = 22;
const MAX_COMMENT: u64 = 0xffff;
const MAX_TAIL: u64 = EOCD_SIZE + MAX_COMMENT;
const MAX_VARIABLE: usize = 2 * u16::MAX as usize;
const CENTRAL_HEADER_SIZE: usize = 46;
pub(super) const SENTINEL_32: u32 = 0xffff_ffff;
const MAX_DEFLATE_EXPANSION: u64 = 1032;

pub(crate) fn declared_size_impossible(
    method: ::zip::CompressionMethod,
    compressed: u64,
    declared: u64,
) -> bool {
    match method {
        ::zip::CompressionMethod::Stored => declared != compressed,
        ::zip::CompressionMethod::Deflated => {
            declared > compressed.saturating_mul(MAX_DEFLATE_EXPANSION)
        }
        _ => false,
    }
}

pub(crate) fn declared_size_damaged(
    method: ::zip::CompressionMethod,
    compressed: u64,
    declared: u64,
    limit: u64,
) -> bool {
    declared > limit && declared_size_impossible(method, compressed, declared)
}

pub(crate) fn check_zip_expansion(path: &Path, limit: u64) -> Result<(), IqlebError> {
    let total = match crate::shared_archive::open(path) {
        Ok(archive) => Some(opened_total(&archive.metadata(), limit)),
        Err(_) => listed_total(path, limit),
    };
    if let Some(total) = total.filter(|total| *total > limit) {
        return Err(IqlebError::DecompressionBomb {
            path: path.display().to_string(),
            expanded: human_bytes(total),
            limit: human_bytes(limit),
        });
    }
    Ok(())
}

fn opened_total(archive: &::zip::read::ZipArchiveMetadata, limit: u64) -> u64 {
    let mut total: u64 = 0;
    for entry in (0..archive.len()).filter_map(|index| archive.entry(index).ok()) {
        total = total.saturating_add(entry.size());
        if total > limit {
            break;
        }
    }
    total
}

fn listed_total(path: &Path, limit: u64) -> Option<u64> {
    let file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    zip_uncompressed_total(&mut BufReader::new(file), file_len, limit).ok()?
}

pub(super) fn zip_uncompressed_total<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    limit: u64,
) -> std::io::Result<Option<u64>> {
    if file_len < EOCD_SIZE {
        return Ok(None);
    }
    let Some(eocd_off) = find_eocd(reader, file_len)? else {
        return Ok(None);
    };

    let mut eocd = [0u8; EOCD_SIZE as usize];
    read_exact_at(reader, eocd_off, &mut eocd)?;
    let mut record_count = u16le(&eocd, 10) as u64;
    let mut cd_offset = u32le(&eocd, 16) as u64;

    if record_count == 0xffff || cd_offset == SENTINEL_32 as u64 {
        if let Some((rc, off)) = read_zip64_eocd(reader, eocd_off)? {
            record_count = rc;
            cd_offset = off;
        }
    }

    reader.seek(SeekFrom::Start(cd_offset))?;
    let mut header = [0u8; CENTRAL_HEADER_SIZE];
    let mut total: u64 = 0;
    for _ in 0..record_count {
        if reader.read_exact(&mut header).is_err() || u32le(&header, 0) != CENTRAL_HEADER_SIG {
            break;
        }
        let uncompressed32 = u32le(&header, 24);
        let name_len = u16le(&header, 28) as usize;
        let extra_len = u16le(&header, 30) as usize;
        let comment_len = u16le(&header, 32) as i64;

        let mut variable = vec![0u8; (name_len + extra_len).min(MAX_VARIABLE)];
        if reader.read_exact(&mut variable).is_err() {
            total = total.saturating_add(u64::from(uncompressed32));
            break;
        }
        let extra = &variable[name_len..];
        if comment_len > 0 {
            reader.seek(SeekFrom::Current(comment_len))?;
        }

        let uncompressed = if uncompressed32 == SENTINEL_32 {
            zip64_uncompressed(extra).unwrap_or(uncompressed32 as u64)
        } else {
            uncompressed32 as u64
        };
        total = total.saturating_add(uncompressed);
        if total > limit {
            break;
        }
    }
    Ok(Some(total))
}

fn find_eocd<R: Read + Seek>(reader: &mut R, file_len: u64) -> std::io::Result<Option<u64>> {
    let tail = MAX_TAIL.min(file_len);
    let start = file_len - tail;
    reader.seek(SeekFrom::Start(start))?;
    let mut buf = vec![0u8; tail.min(MAX_TAIL) as usize];
    reader.read_exact(&mut buf)?;

    if buf.len() < EOCD_SIZE as usize {
        return Ok(None);
    }
    let mut i = buf.len() - EOCD_SIZE as usize;
    loop {
        if u32le(&buf, i) == EOCD_SIG {
            let comment_len = u16le(&buf, i + 20) as usize;
            if i + EOCD_SIZE as usize + comment_len <= buf.len() {
                return Ok(Some(start + i as u64));
            }
        }
        if i == 0 {
            return Ok(None);
        }
        i -= 1;
    }
}

fn read_zip64_eocd<R: Read + Seek>(
    reader: &mut R,
    eocd_off: u64,
) -> std::io::Result<Option<(u64, u64)>> {
    if eocd_off < 20 {
        return Ok(None);
    }
    let mut locator = [0u8; 20];
    if read_exact_at(reader, eocd_off - 20, &mut locator).is_err()
        || u32le(&locator, 0) != EOCD64_LOCATOR_SIG
    {
        return Ok(None);
    }
    let z64_off = u64le(&locator, 8);

    let mut rec = [0u8; 56];
    if read_exact_at(reader, z64_off, &mut rec).is_err() || u32le(&rec, 0) != EOCD64_SIG {
        return Ok(None);
    }
    Ok(Some((u64le(&rec, 32), u64le(&rec, 48))))
}

fn zip64_uncompressed(extra: &[u8]) -> Option<u64> {
    let mut i = 0;
    while i + 4 <= extra.len() {
        let id = u16le(extra, i);
        let size = u16le(extra, i + 2) as usize;
        let data = i + 4;
        if data + size > extra.len() {
            break;
        }
        if id == ZIP64_EXTRA_ID {
            return (size >= 8).then(|| u64le(extra, data));
        }
        i = data + size;
    }
    None
}

fn read_exact_at<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    buf: &mut [u8],
) -> std::io::Result<()> {
    reader.seek(SeekFrom::Start(offset))?;
    reader.read_exact(buf)
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn u64le(b: &[u8], i: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[i..i + 8]);
    u64::from_le_bytes(a)
}
