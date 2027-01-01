use std::fs::File;

use super::plan::bounded_chunk_count;
use super::reader::read_at;
use super::sizing::SCAN_BUFFER_BYTES;

const MAX_PREALLOCATED_ITEMS: usize = 64 * 1024;

pub(super) fn scan_record_ends(
    file: &File,
    targets: &[u64],
    csv_delimiter: Option<u8>,
    start: u64,
    max_records: usize,
) -> std::io::Result<Option<Vec<(u64, usize)>>> {
    if targets.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let mut ends = Vec::with_capacity(targets.len().min(MAX_PREALLOCATED_ITEMS));
    let mut target_idx = 0usize;
    let mut base = start;
    let mut records = 0usize;
    let mut last_cut = 0usize;
    let mut in_quotes = false;
    let mut quote_pending = false;
    let mut prev = b'\n';
    let mut buf = vec![0u8; SCAN_BUFFER_BYTES];
    loop {
        let n = read_at(file, &mut buf, base)?;
        if n == 0 {
            return Ok((max_records != usize::MAX).then_some(ends));
        }
        let chunk = &buf[..n];
        let mut pos = 0usize;
        if std::mem::take(&mut quote_pending) {
            if chunk[0] == b'"' {
                pos = 1;
            } else {
                in_quotes = false;
            }
        }
        while pos < chunk.len() {
            if in_quotes {
                let Some(rel) = memchr::memchr(b'"', &chunk[pos..]) else {
                    break;
                };
                let at = pos + rel;
                match chunk.get(at + 1) {
                    Some(b'"') => pos = at + 2,
                    Some(_) => (in_quotes, pos) = (false, at + 1),
                    None => (quote_pending, pos) = (true, n),
                }
                continue;
            }
            let found = match csv_delimiter {
                Some(_) => memchr::memchr3(b'"', b'\n', b'\r', &chunk[pos..]),
                None => memchr::memchr(b'\n', &chunk[pos..]),
            };
            let Some(rel) = found else {
                break;
            };
            let at = pos + rel;
            pos = at + 1;
            let before = if at > 0 { chunk[at - 1] } else { prev };
            let after_record_end = before == b'\n' || before == b'\r';
            if chunk[at] == b'"' {
                in_quotes = after_record_end || csv_delimiter == Some(before);
                continue;
            }
            if csv_delimiter.is_some() && after_record_end {
                continue;
            }
            records += 1;
            let offset = base + pos as u64;
            let before = ends.len();
            while target_idx < targets.len() && offset >= targets[target_idx] {
                ends.push((offset, records));
                target_idx += 1;
            }
            if ends.len() == before && records - last_cut >= max_records {
                ends.push((offset, records));
            }
            if ends.len() > before {
                last_cut = records;
                if bounded_chunk_count(ends.len() as u64).is_none() {
                    return Ok(None);
                }
            }
            if target_idx >= targets.len() && max_records == usize::MAX {
                return Ok(Some(ends));
            }
        }
        prev = chunk[n - 1];
        base += n as u64;
    }
}
