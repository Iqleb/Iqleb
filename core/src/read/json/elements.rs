use std::path::Path;

use super::batch::BatchScratch;
use super::columns::FlatSchema;
use super::ordered::{decode_workers, Ordered};
use super::splitter::{ArraySplitter, ElemStart};
use super::{JsonBatcher, NestedLedger, TextReader, BATCH_SIZE, MAX_JSON_BATCH_BYTES};
use crate::{IqlebError, Position};
use arrow::array::RecordBatch;

pub(super) struct Elements {
    first: usize,
    pub(super) bytes: Vec<u8>,
    ends: Vec<(usize, ElemStart)>,
    pub(super) failure: Option<IqlebError>,
}

impl Elements {
    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, &[u8], ElemStart)> {
        let starts = std::iter::once(0).chain(self.ends.iter().map(|&(end, _)| end));
        starts
            .zip(&self.ends)
            .enumerate()
            .map(|(row, (start, &(end, at)))| (self.first + row, &self.bytes[start..end], at))
    }
}

pub(super) fn blocks(
    mut splitter: ArraySplitter<TextReader>,
    max_rows: usize,
    max_bytes: usize,
    row_bytes: usize,
) -> impl FnMut() -> Option<(Elements, usize)> + Send {
    let mut records = 0;
    move || {
        let mut block = Elements {
            first: records + 1,
            bytes: Vec::new(),
            ends: Vec::new(),
            failure: None,
        };
        while block.ends.len() < max_rows && block.bytes.len() < max_bytes {
            match splitter.next_element() {
                Ok(Some((bytes, at))) => {
                    block.bytes.extend_from_slice(bytes);
                    block.ends.push((block.bytes.len(), at));
                }
                Ok(None) => break,
                Err(error) => {
                    block.failure = Some(error);
                    break;
                }
            }
        }
        records += block.ends.len();
        if block.ends.is_empty() && block.failure.is_none() {
            return None;
        }
        let bytes = 2 * block.bytes.len() + row_bytes.saturating_mul(block.ends.len());
        Some((block, bytes))
    }
}

pub(super) fn stream(
    path: &Path,
    flat: FlatSchema,
    reference: impl Fn() -> (JsonBatcher, NestedLedger) + Send + Sync + 'static,
    splitter: ArraySplitter<TextReader>,
) -> impl Iterator<Item = Result<RecordBatch, IqlebError>> + Send {
    let path = path.to_path_buf();
    let row_bytes = flat.row_bytes();
    let work = move |mut block: Elements| {
        let failure = block.failure.take();
        let decoded = std::str::from_utf8(&block.bytes)
            .ok()
            .filter(|_| failure.is_none())
            .and_then(|text| flat.decode_joined(text, block.ends.iter().map(|&(end, _)| end)));
        match decoded {
            Some(batch) => Ok(batch),
            None => decode_reference(&path, &block, failure, reference()),
        }
    };
    let batches = Ordered::start(
        decode_workers(),
        blocks(splitter, BATCH_SIZE, MAX_JSON_BATCH_BYTES, row_bytes),
        work,
    );
    let mut failed = false;
    batches.take_while(move |batch| {
        let wanted = !failed;
        failed |= batch.is_err();
        wanted
    })
}

fn decode_reference(
    path: &Path,
    block: &Elements,
    failure: Option<IqlebError>,
    (mut batcher, mut ledger): (JsonBatcher, NestedLedger),
) -> Result<RecordBatch, IqlebError> {
    let mut batch = BatchScratch {
        columns: batcher.scratch(0),
        wrong_type: None,
    };
    for (record, bytes, at) in block.iter() {
        batcher.push(&mut batch, path, (bytes, at), record, true, &mut ledger)?;
    }
    if let Some(error) = failure.or(batch.wrong_type) {
        return Err(error);
    }
    let position = |row: usize| Position::Record(block.first + row);
    batcher.finish(path, batch.columns, &ledger, &position)
}
