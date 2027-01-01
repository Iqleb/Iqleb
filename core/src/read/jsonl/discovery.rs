use std::io::Read;
use std::path::Path;

use super::super::encoding::text_io_error;
use super::super::guard::Budget;
use super::super::json::discovery::Discovery;
use super::super::json::flat::Scanner;
use super::super::json::{
    record_too_large, schema_workers_for, Blocks, JsonColumns, NestedLedger, Ordered,
    MAX_JSON_RECORD_BYTES, SCHEMA_BLOCK_BYTES,
};
use super::super::{open_after_bom, TextInput, DISCOVERY_TICK, INFER_SAMPLE_ROWS};
use super::{is_blank_line, next_bounded_line, parse_line, BoundedLine};
use crate::cancel::{self, ConversionCancellation};
use crate::types::check_duplicate_columns;
use crate::{Detail, IqlebError, Ours, Position};

/// Reads every line once, folding its keys and promoted types into the schema and discarding
/// it, so the decode pass that follows never meets a key or type it has not seen.
pub(super) fn discover(
    path: &Path,
    progress: &mut dyn FnMut(u64),
    cancellation: &ConversionCancellation,
    budget: &Budget,
) -> Result<JsonColumns, IqlebError> {
    let workers = schema_workers_for(path);
    if let Some(cols) = discover_blocks(path, workers, progress, cancellation, budget)? {
        return Ok(cols);
    }
    discover_lines(path, progress, cancellation, budget)
}

pub(super) fn discover_lines(
    path: &Path,
    progress: &mut dyn FnMut(u64),
    cancellation: &ConversionCancellation,
    budget: &Budget,
) -> Result<JsonColumns, IqlebError> {
    let (TextInput { mut reader, trip }, bytes_read) = super::open_after_bom_counted(path)?;
    let mut discovery = Discovery::new();
    let mut ledger = NestedLedger::new(budget.clone());
    let mut buf: Vec<u8> = Vec::new();
    let mut records = 0usize;
    let mut line_no = 0usize;
    loop {
        let (line, unterminated) =
            match next_bounded_line(&mut reader, MAX_JSON_RECORD_BYTES, &mut buf)
                .map_err(|e| trip.promote(text_io_error(path, false, e)))?
            {
                BoundedLine::Eof => break,
                BoundedLine::TooLong => {
                    return Err(record_too_large(path, Position::Line(line_no + 1)))
                }
                BoundedLine::Line(line) => (line, false),
                BoundedLine::Unterminated(line) => (line, true),
            };
        let this_line_no = line_no;
        line_no += 1;
        if is_blank_line(line) {
            continue;
        }
        records += 1;
        discovery.observe(
            path,
            line.as_bytes(),
            Position::Line(this_line_no + 1),
            || parse_line(path, this_line_no, line, unterminated, &mut ledger),
        )?;
        ledger.release();
        if records.is_multiple_of(DISCOVERY_TICK) {
            cancellation.checkpoint(path, cancel::PLANNING)?;
            progress(bytes_read.load(std::sync::atomic::Ordering::Relaxed));
        }
    }
    progress(bytes_read.load(std::sync::atomic::Ordering::Relaxed));
    if records == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::NoJsonLines),
        });
    }
    let cols = discovery.columns();
    check_duplicate_columns(cols.names.iter().map(|s| s.as_str()))?;
    Ok(cols)
}

pub(super) fn discover_blocks(
    path: &Path,
    workers: usize,
    progress: &mut dyn FnMut(u64),
    cancellation: &ConversionCancellation,
    budget: &Budget,
) -> Result<Option<JsonColumns>, IqlebError> {
    if workers < 2 {
        return Ok(None);
    }
    let (input, bytes_read) = super::open_after_bom_counted(path)?;
    let mut blocks = Blocks::of_lines(input.reader, SCHEMA_BLOCK_BYTES);
    let produce = move || {
        let block = blocks.next().transpose()?.ok();
        let bytes = block.as_ref().map_or(0, Vec::len);
        Some((block, bytes))
    };
    let (block_path, block_budget) = (path.to_path_buf(), budget.clone());
    let partial = Ordered::start(workers, produce, move |block: Option<Vec<u8>>| {
        block_columns(&block_path, &block?, &block_budget)
    });
    let mut cols = JsonColumns::default();
    for block in partial {
        cancellation.checkpoint(path, cancel::PLANNING)?;
        let merged = block.and_then(|later| cols.merge(path, later));
        if merged.is_none() {
            return Ok(None);
        }
        progress(bytes_read.load(std::sync::atomic::Ordering::Relaxed));
    }
    let complete = cols.rows > 0
        && check_duplicate_columns(cols.names.iter().map(|name| name.as_str())).is_ok();
    Ok(complete.then_some(cols))
}

fn block_columns(path: &Path, block: &[u8], budget: &Budget) -> Option<JsonColumns> {
    let text = std::str::from_utf8(block).ok()?;
    if block.len() > MAX_JSON_RECORD_BYTES
        && text.lines().any(|line| line.len() > MAX_JSON_RECORD_BYTES)
    {
        return None;
    }
    let mut discovery = Discovery::new();
    let mut ledger = NestedLedger::new(budget.clone());
    let mut scanner = Scanner::new(text);
    let at = Position::Line(1);
    while !scanner.at_end() {
        let start = scanner.position();
        if discovery.observe_flat(path, &mut scanner, at) {
            if !scanner.ends_its_line() {
                return None;
            }
            continue;
        }
        let end = memchr::memchr(b'\n', &block[start..]).map_or(block.len(), |len| start + len);
        let line = &text[start..end];
        discovery
            .observe_parsed(path, line.as_bytes(), at, || {
                parse_line(path, 0, line, false, &mut ledger)
            })
            .ok()?;
        ledger.release();
        scanner.move_to(end);
    }
    Some(discovery.columns())
}

/// Infers a provisional schema from the first `INFER_SAMPLE_ROWS` records. A key or type first
/// seen after them is not represented.
pub(super) fn sample_schema(
    path: &Path,
    budget: &Budget,
) -> Result<(JsonColumns, u64, usize), IqlebError> {
    let TextInput { reader, trip } = open_after_bom(path)?;
    let mut reader = reader.take(u64::MAX);
    let mut cols = JsonColumns::default();
    let mut ledger = NestedLedger::new(budget.clone());
    let mut buf: Vec<u8> = Vec::new();
    let mut records = 0usize;
    let mut line_no = 0usize;
    while records < INFER_SAMPLE_ROWS {
        let (line, unterminated) =
            match next_bounded_line(&mut reader, MAX_JSON_RECORD_BYTES, &mut buf)
                .map_err(|e| trip.promote(text_io_error(path, false, e)))?
            {
                BoundedLine::Eof => break,
                BoundedLine::TooLong => {
                    return Err(record_too_large(path, Position::Line(line_no + 1)))
                }
                BoundedLine::Line(line) => (line, false),
                BoundedLine::Unterminated(line) => (line, true),
            };
        let this_line_no = line_no;
        line_no += 1;
        if is_blank_line(line) {
            continue;
        }
        let record = parse_line(path, this_line_no, line, unterminated, &mut ledger)?;
        cols.scan_record(path, &record, Position::Line(this_line_no + 1))?;
        ledger.release();
        records += 1;
    }
    if records == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::NoJsonLines),
        });
    }
    check_duplicate_columns(cols.names.iter().map(|s| s.as_str()))?;
    Ok((cols, u64::MAX - reader.limit(), line_no))
}
