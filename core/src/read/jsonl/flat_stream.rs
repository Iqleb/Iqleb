use std::io::Cursor;
use std::path::PathBuf;

use arrow::array::RecordBatch;

use super::super::csv::BATCH_BYTES;
use super::super::encoding::text_io_error;
use super::super::guard::Budget;
use super::super::json::{decode_workers, Blocks, FlatSchema, NestedLedger, Ordered};
use super::super::{text_parallel, TextInput};
use super::arrow_stream::{decode_json_stream, read_error};
use crate::IqlebError;

pub(super) type Batches = Vec<Result<RecordBatch, IqlebError>>;

#[derive(Clone)]
pub(super) struct FlatLines {
    pub(super) path: PathBuf,
    pub(super) flat: FlatSchema,
    pub(super) budget: Budget,
}

impl FlatLines {
    pub(super) fn decode(&self, block: Vec<u8>) -> Batches {
        let rows = text_parallel::decode_batch_rows(self.flat.schema());
        let decoded = std::str::from_utf8(&block)
            .ok()
            .and_then(|text| self.flat.decode_lines(text, rows));
        if let Some(batches) = decoded {
            return batches.into_iter().map(Ok).collect();
        }
        let (read_path, value_path) = (self.path.clone(), self.path.clone());
        decode_json_stream(
            Cursor::new(block),
            self.flat.schema().clone(),
            NestedLedger::new(self.budget.clone()).bounded_to(self.flat.schema()),
            u64::MAX,
            move |e| text_io_error(&read_path, false, e),
            move |e| read_error(&value_path, e),
        )
        .map_or_else(|e| vec![Err(e)], Iterator::collect)
    }

    pub(super) fn decode_range(&self, reader: text_parallel::RangeReader) -> Batches {
        let rows = text_parallel::decode_batch_rows(self.flat.schema());
        let mut blocks = Blocks::of_rows(reader, rows, BATCH_BYTES);
        let batches = std::iter::from_fn(|| blocks.next().transpose()).flat_map(|block| {
            block.map_or_else(
                |e| vec![Err(text_io_error(&self.path, false, e))],
                |block| self.decode(block),
            )
        });
        text_parallel::collect_chunk(&self.path, batches)
    }

    pub(super) fn stream(
        self,
        TextInput { reader, trip }: TextInput,
    ) -> impl Iterator<Item = Result<RecordBatch, IqlebError>> + Send {
        let rows = text_parallel::decode_batch_rows(self.flat.schema());
        let cells = rows * self.flat.row_bytes();
        let mut blocks = Blocks::of_rows(reader, rows, BATCH_BYTES);
        let produce = move || {
            let block = blocks.next().transpose()?;
            let bytes = block.as_ref().map_or(0, |block| 2 * block.len() + cells);
            Some((block, bytes))
        };
        let batches = Ordered::start(decode_workers(), produce, move |block| match block {
            Ok(block) => self.decode(block),
            Err(e) => vec![Err(trip.promote(text_io_error(&self.path, false, e)))],
        });
        let mut failed = false;
        batches.flatten().take_while(move |batch| {
            let wanted = !failed;
            failed |= batch.is_err();
            wanted
        })
    }
}
