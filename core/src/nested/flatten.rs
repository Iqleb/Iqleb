use arrow::array::{RecordBatch, UInt64Array};
use arrow::compute::take_record_batch;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::path::Path;
use std::sync::Arc;

use super::json_text::NestedCells;
use super::non_finite::{tally_nested, ColumnTally};
use super::{is_nested, schema_has_nested};
use crate::convert::admission::MAX_BATCH_BYTES;
use crate::read::BatchSource;
use crate::{Detail, IqlebError};

fn flatten_schema(schema: &SchemaRef) -> SchemaRef {
    Arc::new(Schema::new(
        schema
            .fields()
            .iter()
            .map(|f| {
                if is_nested(f.data_type()) {
                    Field::new(f.name(), DataType::Utf8, true)
                } else {
                    f.as_ref().clone()
                }
            })
            .collect::<Vec<_>>(),
    ))
}

pub(super) fn flatten_batch(
    path: &Path,
    schema: &SchemaRef,
    batch: RecordBatch,
) -> Result<RecordBatch, IqlebError> {
    let mut nested: Vec<Option<NestedCells<'_>>> = batch
        .columns()
        .iter()
        .zip(batch.schema_ref().fields())
        .map(|(c, field)| {
            is_nested(c.data_type()).then(|| NestedCells::new(c, path, field.name(), false))
        })
        .collect();
    let mut rows = 0;
    let mut held = 0;
    while rows < batch.num_rows() && held < MAX_BATCH_BYTES {
        for cells in nested.iter_mut().flatten() {
            held += cells.push(rows)?;
        }
        rows += 1;
    }
    let columns = nested
        .into_iter()
        .zip(batch.columns())
        .map(|(cells, c)| cells.map_or_else(|| c.slice(0, rows), NestedCells::finish))
        .collect();
    RecordBatch::try_new(schema.clone(), columns).map_err(|e| IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::foreign(e),
    })
}

fn compacted(path: &Path, batch: RecordBatch) -> Result<RecordBatch, IqlebError> {
    let rows = UInt64Array::from_iter_values(0..batch.num_rows() as u64);
    take_record_batch(&batch, &rows).map_err(|e| IqlebError::read(path, e))
}

pub(crate) fn flatten_source(source: BatchSource, path: &Path) -> (BatchSource, ColumnTally) {
    if !schema_has_nested(&source.schema) {
        return (source, ColumnTally::default());
    }
    let tally = ColumnTally::new(&source.schema);
    let counts = tally.counter();
    let schema = flatten_schema(&source.schema);
    let schema_for_iter = schema.clone();
    let path_for_iter = path.to_path_buf();
    let mut inputs = source.batches;
    let mut pending: Option<RecordBatch> = None;
    let batches = std::iter::from_fn(move || {
        let (batch, remainder) = match pending.take() {
            Some(batch) => (batch, true),
            None => match inputs.next()? {
                Ok(batch) => {
                    tally_nested(&counts, &batch);
                    (batch, false)
                }
                Err(e) => return Some(Err(e)),
            },
        };
        Some(
            flatten_batch(&path_for_iter, &schema_for_iter, batch.clone()).and_then(|flat| {
                let rows = flat.num_rows();
                if rows < batch.num_rows() {
                    pending = Some(batch.slice(rows, batch.num_rows() - rows));
                } else if !remainder {
                    return Ok(flat);
                }
                compacted(&path_for_iter, flat)
            }),
        )
    });
    let flat = BatchSource {
        schema,
        batches: Box::new(batches),
        ..source
    };
    (flat, tally)
}
