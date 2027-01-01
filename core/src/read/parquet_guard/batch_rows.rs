use parquet::file::metadata::ParquetMetaData;

use super::list_rows::{list_element_bytes, runs, PageLevels};
use super::pages::min_plain_entry_bits;
use crate::read::BATCH_SIZE;

const TOP: usize = BATCH_SIZE.ilog2() as usize;

#[derive(Default)]
pub(super) struct BlockRows {
    open: Option<u64>,
    rows: usize,
    held: [u64; TOP + 1],
    widest: [u64; TOP + 1],
    element_bytes: u64,
}

impl BlockRows {
    fn block(&mut self, level: usize, elements: u64) {
        let mut sum = elements;
        self.widest[level] = self.widest[level].max(sum);
        for at in level..TOP {
            if self.rows >> at & 1 == 0 {
                self.held[at] = sum;
                break;
            }
            sum = sum.saturating_add(self.held[at]);
            self.widest[at + 1] = self.widest[at + 1].max(sum);
        }
        self.rows = (self.rows + (1 << level)) % BATCH_SIZE;
    }

    fn single_element_rows(&mut self, mut count: u64) {
        while count > 0 {
            let aligned = (self.rows.trailing_zeros() as usize).min(TOP);
            let level = aligned.min(count.ilog2() as usize);
            for (inner, widest) in self.widest[..level].iter_mut().enumerate() {
                *widest = (*widest).max(1 << inner);
            }
            self.block(level, 1 << level);
            count -= 1 << level;
            if level == TOP {
                count %= BATCH_SIZE as u64;
            }
        }
    }

    fn push(&mut self, level: u64, count: u64) {
        if count == 0 {
            return;
        }
        if level > 0 {
            self.open = Some(self.open.unwrap_or(0).saturating_add(count));
            return;
        }
        self.end_row();
        self.single_element_rows(count - 1);
        self.open = Some(1);
    }

    pub(super) fn end_row(&mut self) {
        if let Some(elements) = self.open.take() {
            self.block(0, elements);
        }
    }

    pub(super) fn page(&mut self, levels: &PageLevels) {
        let read = levels.stream.as_ref().and_then(|stream| {
            runs(stream, levels.width, levels.values, |level, count| {
                self.push(level, count)
            })
        });
        if read.is_none() {
            self.push(1, levels.values as u64);
        }
    }

    pub(super) fn holds_values_of(&mut self, bytes: u64) {
        self.element_bytes = self.element_bytes.max(list_element_bytes(bytes));
    }

    fn bytes(&self, level: usize) -> u64 {
        let partial = (0..level)
            .filter(|at| self.rows >> at & 1 == 1)
            .fold(0, |sum: u64, at| sum.saturating_add(self.held[at]));
        self.widest[level]
            .max(partial)
            .saturating_mul(self.element_bytes)
    }
}

pub(super) fn counted_columns(metadata: &ParquetMetaData, limit: u64) -> Vec<Option<BlockRows>> {
    let schema = metadata.file_metadata().schema_descr();
    let repeated = schema
        .columns()
        .iter()
        .filter(|column| column.max_rep_level() > 0)
        .count();
    let share = limit / repeated.max(1) as u64;
    let mut held: Vec<_> = schema.columns().iter().map(|_| (0u64, 0u64)).collect();
    for column in metadata.row_groups().iter().flat_map(|group| {
        let columns = group.columns();
        columns.iter().enumerate()
    }) {
        let (index, column) = column;
        if let Some((values, bytes)) = held.get_mut(index) {
            *values = values.saturating_add(column.num_values().max(0) as u64);
            *bytes = bytes.saturating_add(column.uncompressed_size().max(0) as u64);
        }
    }
    schema
        .columns()
        .iter()
        .zip(held)
        .map(|(column, (values, bytes))| {
            let entry = min_plain_entry_bits(column.physical_type(), column.type_length()) as u64;
            let element_bytes = list_element_bytes(entry / 8);
            let total = values.saturating_mul(element_bytes).max(bytes);
            (column.max_rep_level() > 0 && total > share).then(|| BlockRows {
                element_bytes,
                ..BlockRows::default()
            })
        })
        .collect()
}

pub(super) fn rows_within(columns: &[Option<BlockRows>], limit: u64) -> Option<usize> {
    columns
        .iter()
        .any(Option::is_some)
        .then(|| aligned_rows(columns, limit))
}

fn aligned_rows(columns: &[Option<BlockRows>], limit: u64) -> usize {
    (0..=TOP)
        .rev()
        .find(|level| {
            columns
                .iter()
                .flatten()
                .fold(0u64, |sum, column| sum.saturating_add(column.bytes(*level)))
                <= limit
        })
        .map_or(1, |level| 1 << level)
}

#[cfg(test)]
mod tests;
