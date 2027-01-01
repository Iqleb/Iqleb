use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use arrow::array::RecordBatch;
use arrow::compute::concat_batches;
use arrow::datatypes::SchemaRef;

use super::super::encoding::text_io_error;
use super::super::TextInput;
use super::blocks::Blocks;
use super::columns::FlatSchema;
use super::discovery::Discovery;
use super::flat::{PartEnd, Scanner};
use super::ordered::{decode_workers, Ordered, SCHEMA_BLOCK_BYTES};
use super::{JsonColumns, TextReader, BATCH_SIZE, MAX_JSON_BATCH_BYTES};
use crate::cancel::{self, ConversionCancellation};
use crate::convert::admission::MIB;
use crate::types::check_duplicate_columns;
use crate::{Detail, IqlebError, Position};

const MAX_RECORD_BYTES: usize = 8 * MIB;
const MAX_DECODED_BYTES: usize = 16 * MIB;

type Block = std::io::Result<(Vec<u8>, bool)>;

fn blocks(reader: TextReader, held_bytes: usize) -> impl FnMut() -> Option<(Block, usize)> + Send {
    let mut blocks = Blocks::of_members(reader, SCHEMA_BLOCK_BYTES, MAX_RECORD_BYTES);
    let mut first = true;
    move || {
        let block = blocks.next().transpose()?;
        let bytes = block.as_ref().map_or(0, |block| 2 * block.len()) + held_bytes;
        Some((
            block.map(|block| (block, std::mem::replace(&mut first, false))),
            bytes,
        ))
    }
}

#[derive(Default)]
pub(super) struct ArrayBlocks {
    pub(super) columns: JsonColumns,
    pub(super) limits: BlockLimits,
}

#[derive(Clone, Copy, Default)]
pub(super) struct BlockLimits {
    most_rows: usize,
    least_rows: Option<usize>,
    most_bytes: usize,
}

impl BlockLimits {
    fn include(&mut self, rows: usize, bytes: usize, end: PartEnd) {
        self.most_rows = self.most_rows.max(rows);
        self.most_bytes = self.most_bytes.max(bytes);
        if end == PartEnd::More {
            self.least_rows = Some(self.least_rows.map_or(rows, |least| least.min(rows)));
        }
    }

    pub(super) fn suit(self, row_bytes: usize) -> bool {
        self.most_rows.saturating_mul(row_bytes) <= MAX_DECODED_BYTES && self.fill_batches_by_rows()
    }

    fn fill_batches_by_rows(self) -> bool {
        let blocks = self
            .least_rows
            .map_or(1, |least| BATCH_SIZE.div_ceil(least.max(1)) + 1);
        blocks.saturating_mul(self.most_bytes) < MAX_JSON_BATCH_BYTES
    }
}

impl ArrayBlocks {
    pub(super) fn discover(
        path: &Path,
        workers: usize,
        progress: &mut dyn FnMut(u64),
        cancellation: &ConversionCancellation,
    ) -> Result<Option<Self>, IqlebError> {
        if workers < 2 {
            return Ok(None);
        }
        let (input, bytes_read) = super::super::open_after_bom_counted(path)?;
        let block_path = path.to_path_buf();
        let parts = Ordered::start(workers, blocks(input.reader, 0), move |block: Block| {
            let (block, first) = block.ok()?;
            let bytes = block.len();
            let mut discovery = Discovery::new();
            let at = Position::Record(1);
            let end =
                Scanner::new(std::str::from_utf8(&block).ok()?).array_part(first, |scanner| {
                    discovery
                        .observe_flat(&block_path, scanner, at)
                        .then_some(())
                })?;
            Some((discovery.columns(), bytes, end))
        });
        let mut found = Self::default();
        let mut closed = false;
        for part in parts {
            cancellation.checkpoint(path, cancel::PLANNING)?;
            let Some((later, bytes, end)) =
                part.filter(|(_, _, end)| closed == (*end == PartEnd::Blank))
            else {
                return Ok(None);
            };
            closed = end != PartEnd::More;
            found.limits.include(later.rows as usize, bytes, end);
            if found.columns.merge(path, later).is_none() {
                return Ok(None);
            }
            progress(bytes_read.load(Ordering::Relaxed));
        }
        let names = found.columns.names.iter().map(|name| name.as_str());
        let complete = closed && check_duplicate_columns(names).is_ok();
        Ok(complete.then_some(found))
    }
}

struct Rejoined<I> {
    path: PathBuf,
    schema: SchemaRef,
    parts: I,
    rest: Option<RecordBatch>,
}

impl<I: Iterator<Item = Result<RecordBatch, IqlebError>>> Iterator for Rejoined<I> {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut held = Vec::new();
        let mut room = BATCH_SIZE;
        while room > 0 {
            let part = match self.rest.take().map(Ok).or_else(|| self.parts.next()) {
                Some(Ok(part)) => part,
                Some(Err(error)) => return Some(Err(error)),
                None => break,
            };
            let taken = part.num_rows().min(room);
            if taken < part.num_rows() {
                self.rest = Some(part.slice(taken, part.num_rows() - taken));
            }
            held.push(part.slice(0, taken));
            room -= taken;
        }
        if held.len() < 2 {
            return held.pop().map(Ok);
        }
        Some(concat_batches(&self.schema, &held).map_err(|e| IqlebError::read(&self.path, e)))
    }
}

pub(super) fn stream(
    path: &Path,
    flat: FlatSchema,
    limits: BlockLimits,
    TextInput { reader, trip }: TextInput,
) -> impl Iterator<Item = Result<RecordBatch, IqlebError>> + Send {
    let path = path.to_path_buf();
    let schema = flat.schema().clone();
    let rejoined_path = path.clone();
    let held_bytes = limits.most_rows.saturating_mul(flat.row_bytes());
    let work = move |block: Block| {
        let (block, first) = match block {
            Ok(block) => block,
            Err(e) => return vec![Err(trip.promote(text_io_error(&path, false, e)))],
        };
        let decoded = std::str::from_utf8(&block)
            .ok()
            .and_then(|text| flat.decode_part(text, first));
        match decoded {
            Some(batches) => batches.into_iter().map(Ok).collect(),
            None => vec![Err(IqlebError::read_detail(
                &path,
                Detail::read_interrupted("the file changed while it was being read"),
            ))],
        }
    };
    Rejoined {
        path: rejoined_path,
        schema,
        parts: Ordered::start(decode_workers(), blocks(reader, held_bytes), work).flatten(),
        rest: None,
    }
}

#[cfg(test)]
mod tests;
