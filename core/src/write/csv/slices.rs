use arrow::array::{Array, AsArray, RecordBatch};
use arrow::datatypes::DataType;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::convert::admission::MIB;

const MIN_TEXT_BYTES: usize = MIB;
pub(super) const MAX_TEXT_BYTES: usize = 64 * MIB;
pub(crate) const FORMAT_MEMORY_BYTES: usize = 2 * MAX_TEXT_BYTES;
pub(crate) const MAX_FORMAT_JOBS: usize = 4;
const VALUE_BYTES: usize = 64;

#[cfg(test)]
mod tests;

pub(super) fn text_bound(batch: &RecordBatch) -> Option<usize> {
    let rows = batch.num_rows();
    let schema = batch.schema();
    let mut bytes = rows;
    for (column, field) in batch.columns().iter().zip(schema.fields()) {
        let data_type = column.data_type();
        let cells = match data_type {
            DataType::Utf8 => {
                let offsets = column.as_string::<i32>().value_offsets();
                2 * (offsets[rows] - offsets[0]) as usize + 3 * rows
            }
            DataType::Decimal256(..) | DataType::Interval(_) => return None,
            _ if data_type.is_primitive() || *data_type == DataType::Boolean => VALUE_BYTES * rows,
            _ => return None,
        };
        bytes = bytes
            .checked_add(cells)?
            .checked_add(2 * field.name().len() + 3)?;
    }
    Some(bytes)
}

pub(super) fn format_slices(
    batch: &RecordBatch,
    jobs: usize,
    format: impl Fn(&RecordBatch, bool) -> Option<Vec<u8>> + Sync,
) -> Option<Vec<Vec<u8>>> {
    if jobs == 0
        || batch.num_rows() == 0
        || !(MIN_TEXT_BYTES..=MAX_TEXT_BYTES).contains(&text_bound(batch)?)
    {
        return None;
    }
    let total = batch.num_rows();
    let rows = total.div_ceil(jobs + 1);
    let format = &format;
    std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(MAX_FORMAT_JOBS);
        for start in (rows..total).step_by(rows) {
            let slice = batch.slice(start, rows.min(total - start));
            let worker = std::thread::Builder::new().spawn_scoped(scope, move || {
                catch_unwind(AssertUnwindSafe(|| {
                    let _recovered = crate::panic_scope::enter();
                    format(&slice, false)
                }))
                .ok()
                .flatten()
            });
            workers.push(worker.ok()?);
        }
        let mut texts = vec![format(&batch.slice(0, rows), true)?];
        for worker in workers {
            texts.push(worker.join().ok()??);
        }
        Some(texts)
    })
}
