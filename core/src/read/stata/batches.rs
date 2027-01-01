use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;

use super::decode::{missing_index, Chunk, Decoder, Output, MISSING_KINDS};
use super::input::Input;
use super::layout::Layout;
use super::strl::{Pointer, StrlIndex};
use crate::read::guard::Budget;
use crate::read::BATCH_SIZE;
use crate::IqlebError;

const BATCH_BYTES: u64 = 8 * 1024 * 1024;
const WORKING_COPIES: u64 = 4;

pub(super) fn rows_per_batch(layout: &Layout) -> u64 {
    (BATCH_BYTES / layout.row_len as u64).clamp(1, BATCH_SIZE as u64)
}

pub(super) fn count_missing(
    input: &mut Input,
    layout: &Layout,
    budget: &Budget,
) -> Result<[u64; MISSING_KINDS], IqlebError> {
    let mut counts = [0u64; MISSING_KINDS];
    let step = rows_per_batch(layout);
    let mut next = 0u64;
    while next < layout.rows {
        let rows = step.min(layout.rows - next);
        let _charge =
            budget.reserve("Stata rows", rows * layout.row_len as u64 * WORKING_COPIES)?;
        let bytes = input.read(
            layout.data_start + next * layout.row_len as u64,
            rows * layout.row_len as u64,
        )?;
        for row in bytes.chunks_exact(layout.row_len) {
            for variable in &layout.variables {
                let cell = &row[variable.offset..variable.offset + variable.kind.width()];
                if let Some(index) = missing_index(variable.kind, cell, layout.big_endian) {
                    counts[index] += 1;
                }
            }
        }
        next += rows;
    }
    Ok(counts)
}

pub(super) struct StataBatches {
    pub(super) input: Input,
    pub(super) layout: Layout,
    pub(super) outputs: Vec<Output>,
    pub(super) strls: Option<StrlIndex>,
    pub(super) schema: SchemaRef,
    pub(super) budget: Budget,
    pub(super) next_row: u64,
    pub(super) bytes_read: Arc<AtomicU64>,
    pub(super) path: PathBuf,
    pub(super) failed: bool,
}

impl StataBatches {
    fn batch(&mut self) -> Result<RecordBatch, IqlebError> {
        let layout = &self.layout;
        let rows = rows_per_batch(layout).min(layout.rows - self.next_row);
        let size = rows * layout.row_len as u64;
        let _charge = self.budget.reserve("Stata rows", size * WORKING_COPIES)?;
        let bytes = self.input.read(
            layout.data_start + self.next_row * layout.row_len as u64,
            size,
        )?;
        let chunk = Chunk {
            bytes: &bytes,
            rows: rows as usize,
            first_row: self.next_row,
        };
        let mut decoder = Decoder {
            path: &self.path,
            row_len: layout.row_len,
            big_endian: layout.big_endian,
            utf8: layout.utf8,
            strls: self.strls.as_mut(),
            budget: &self.budget,
            held: Vec::new(),
            pointer: Pointer::new(layout),
            input: &mut self.input,
        };
        let columns = layout
            .variables
            .iter()
            .zip(&self.outputs)
            .map(|(variable, output)| decoder.column(&chunk, variable, *output))
            .collect::<Result<Vec<_>, _>>()?;
        self.next_row += rows;
        self.bytes_read.fetch_add(size, Ordering::Relaxed);
        RecordBatch::try_new(self.schema.clone(), columns)
            .map_err(|e| IqlebError::read(&self.path, e))
    }
}

impl Iterator for StataBatches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.next_row >= self.layout.rows {
            return None;
        }
        let batch = self.batch();
        self.failed = batch.is_err();
        Some(batch)
    }
}
