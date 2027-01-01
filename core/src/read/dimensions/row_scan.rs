use std::io::Read;

use super::cell_ref::parse_cell;
use super::{attr, MAX_EXCEL_COLUMNS, MAX_EXCEL_ROWS};

const ROW_SCAN_CHUNK: usize = 64 * 1024;

const MAX_ROW_TAG: usize = 4 * 1024;

pub(super) fn scan_extent<R: Read>(mut reader: R) -> (u32, u32) {
    let mut buf: Vec<u8> = Vec::with_capacity(ROW_SCAN_CHUNK + MAX_ROW_TAG);
    let mut chunk = vec![0u8; ROW_SCAN_CHUNK];
    let mut last_row: u32 = 0;
    let mut last_column: u32 = 0;

    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        buf.extend_from_slice(&chunk[..read]);
        let rows_left = scan_tags(&buf, b"<row", &mut last_row, row_number);
        let cells_left = scan_tags(&buf, b"<c", &mut last_column, cell_column);
        let unconsumed = rows_left.max(cells_left).min(MAX_ROW_TAG);
        buf.drain(..buf.len() - unconsumed);
    }
    scan_tags(&buf, b"<row", &mut last_row, row_number);
    scan_tags(&buf, b"<c", &mut last_column, cell_column);

    (last_row, last_column)
}

fn scan_tags(buf: &[u8], open: &[u8], last: &mut u32, next: fn(&[u8], u32) -> u32) -> usize {
    let mut at = 0;
    while let Some(rel) = find(&buf[at..], open) {
        let start = at + rel;
        let name_end = start + open.len();
        match buf.get(name_end) {
            Some(b) if b.is_ascii_whitespace() || *b == b'>' || *b == b'/' => {}
            Some(_) => {
                at = name_end;
                continue;
            }
            None => return buf.len() - start,
        }
        let Some(end) = find(&buf[name_end..], b">") else {
            return buf.len() - start;
        };
        *last = next(&buf[name_end..name_end + end], *last);
        at = name_end + end + 1;
    }
    (buf.len() - at).min(open.len() - 1)
}

fn row_number(tag: &[u8], previous: u32) -> u32 {
    let Ok(tag) = std::str::from_utf8(tag) else {
        return previous.saturating_add(1);
    };
    match attr(tag, "r").map(str::parse::<u32>) {
        Some(Ok(r)) if (1..=MAX_EXCEL_ROWS).contains(&r) => r.max(previous),
        Some(_) => previous,
        None => previous.saturating_add(1),
    }
}

fn cell_column(tag: &[u8], previous: u32) -> u32 {
    let Ok(tag) = std::str::from_utf8(tag) else {
        return previous;
    };
    match attr(tag, "r").and_then(|r| parse_cell(r.trim())) {
        Some((column, _)) if column <= MAX_EXCEL_COLUMNS => previous.max(column as u32),
        _ => previous,
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
