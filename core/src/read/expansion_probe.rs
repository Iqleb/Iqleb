use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::decompress::{decompress, CountingReader};
use super::guard::{self, ExpansionTrip};
use crate::format::{Compression, InputFormat};
use crate::IqlebError;

const CHUNK: usize = 64 * 1024;

fn projected(decoded: u64, compressed_len: u64, consumed: u64) -> u64 {
    let size = u128::from(decoded) * u128::from(compressed_len)
        / u128::from(
            consumed
                .saturating_sub(guard::PROBE_READ_AHEAD_BYTES)
                .max(1),
        );
    u64::try_from(size).unwrap_or(u64::MAX)
}

fn window_closed(decoded: u64, consumed: u64) -> bool {
    decoded >= guard::PROBE_DECODED_BYTES || consumed >= guard::PROBE_COMPRESSED_BYTES
}

fn below_gate(decoded: u64, compressed_len: u64, consumed: u64, limit: u64) -> bool {
    consumed < compressed_len
        && projected(decoded, compressed_len, consumed) < limit / guard::PROBE_PROJECTION_DIVISOR
}

pub(super) fn decoded_past(path: &Path, compressed_len: u64, limit: u64) -> Option<u64> {
    let compression = Compression::from_path(path);
    if !compression.is_compressed() {
        return None;
    }
    let consumed = Arc::new(AtomicU64::new(0));
    let source = CountingReader {
        inner: File::open(path).ok()?,
        count: consumed.clone(),
    };
    let mut decoder = decompress(
        compression,
        source,
        compressed_len,
        path,
        &ExpansionTrip::default(),
    )
    .ok()?;
    let mut buffer = [0u8; CHUNK];
    let mut decoded = 0u64;
    let mut probing = true;
    loop {
        let read = decoder.read(&mut buffer).ok()?;
        if read == 0 {
            return None;
        }
        decoded += read as u64;
        if decoded > limit {
            return Some(decoded);
        }
        let consumed = consumed.load(Ordering::Relaxed);
        if probing && window_closed(decoded, consumed) {
            probing = false;
            if below_gate(decoded, compressed_len, consumed, limit) {
                return None;
            }
        }
    }
}

fn refusal(path: &Path, limit: u64) -> IqlebError {
    let trip = ExpansionTrip::default();
    let error = trip.raise(path, limit, limit);
    trip.promote(IqlebError::io(path, error))
}

pub(super) fn probed(format: InputFormat) -> bool {
    matches!(
        format,
        InputFormat::Csv
            | InputFormat::Tsv
            | InputFormat::Psv
            | InputFormat::Txt
            | InputFormat::Json
            | InputFormat::Jsonl
    )
}

pub(super) fn refuse_early(path: &Path) -> Result<(), IqlebError> {
    let compressed_len = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
    let limit = guard::expansion_ceiling(compressed_len);
    match decoded_past(path, compressed_len, limit) {
        Some(_) => Err(refusal(path, limit)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
