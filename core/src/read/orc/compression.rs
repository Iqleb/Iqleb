use std::io::Read;
use std::path::Path;

use super::errors::{invalid, lzo_unsupported, undecodable};
use crate::IqlebError;

pub(super) fn decompress_footer(
    path: &Path,
    compressed: &[u8],
    compression: u64,
    limit: u64,
) -> Result<Vec<u8>, IqlebError> {
    if compression == 0 {
        return Ok(compressed.to_vec());
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < compressed.len() {
        if compressed.len() - pos < 3 {
            return Err(undecodable(path));
        }
        let header = &compressed[pos..pos + 3];
        let value =
            u32::from(header[0]) | (u32::from(header[1]) << 8) | (u32::from(header[2]) << 16);
        let is_original = value & 1 == 1;
        let length = (value >> 1) as usize;
        pos += 3;
        if length > compressed.len() - pos {
            return Err(undecodable(path));
        }
        let block = &compressed[pos..pos + length];
        pos += length;

        if is_original {
            if out.len().saturating_add(block.len()) as u64 > limit {
                return Err(invalid(
                    path,
                    "ORC footer decompression exceeds its safety limit",
                ));
            }
            out.extend_from_slice(block);
            continue;
        }
        let remaining_budget = limit.saturating_sub(out.len() as u64);
        let decoded = decompress_block(path, block, compression, remaining_budget)?;
        out.extend_from_slice(&decoded);
    }
    Ok(out)
}

pub(super) fn decompress_block(
    path: &Path,
    block: &[u8],
    compression: u64,
    limit: u64,
) -> Result<Vec<u8>, IqlebError> {
    match compression {
        1 => read_bounded(path, flate2::read::DeflateDecoder::new(block), limit),
        2 => {
            let declared_len = snap::raw::decompress_len(block).map_err(|_| undecodable(path))?;
            if declared_len as u64 > limit {
                return Err(invalid(
                    path,
                    "ORC footer's Snappy block declares a size above the safety limit",
                ));
            }
            let mut out = vec![0u8; declared_len];
            snap::raw::Decoder::new()
                .decompress(block, &mut out)
                .map_err(|_| undecodable(path))?;
            Ok(out)
        }
        3 => Err(lzo_unsupported(path)),
        4 => {
            let cap = usize::try_from(limit).unwrap_or(usize::MAX);
            let decoded = lz4_flex::block::decompress(block, cap).map_err(|_| undecodable(path))?;
            if decoded.len() as u64 > limit {
                return Err(invalid(
                    path,
                    "ORC footer's LZ4 block decompresses above the safety limit",
                ));
            }
            Ok(decoded)
        }
        5 => {
            let decoder = zstd::stream::read::Decoder::new(block).map_err(|_| undecodable(path))?;
            read_bounded(path, decoder, limit)
        }
        other => Err(invalid(
            path,
            format!("unsupported ORC compression kind {other}"),
        )),
    }
}

fn read_bounded(path: &Path, reader: impl Read, limit: u64) -> Result<Vec<u8>, IqlebError> {
    let mut bounded = reader.take(limit.saturating_add(1));
    let mut out = Vec::new();
    bounded
        .read_to_end(&mut out)
        .map_err(|_| undecodable(path))?;
    if out.len() as u64 > limit {
        return Err(invalid(
            path,
            "ORC footer decompression exceeds its safety limit",
        ));
    }
    Ok(out)
}
