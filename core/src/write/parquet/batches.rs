use arrow::array::{make_array, ArrayData, MutableArrayData, RecordBatch, RecordBatchOptions};
use arrow::error::ArrowError;
use std::sync::Arc;

use crate::convert::admission::batch_bytes;

pub(super) fn level_entries(data: &ArrayData) -> (usize, usize) {
    let (leaves, entries) = data.child_data().iter().map(level_entries).fold(
        (0usize, 0usize),
        |(leaves, entries), (child_leaves, child_entries)| {
            (
                leaves.saturating_add(child_leaves),
                entries.saturating_add(child_entries),
            )
        },
    );
    let leaves = leaves.max(1);
    (
        leaves,
        entries.saturating_add(data.len().saturating_mul(leaves)),
    )
}

pub(super) fn null_row(schema: &arrow::datatypes::SchemaRef) -> RecordBatch {
    let nullable = Arc::new(arrow::datatypes::Schema::new(
        schema
            .fields()
            .iter()
            .map(|field| field.as_ref().clone().with_nullable(true))
            .collect::<Vec<_>>(),
    ));
    let columns = nullable
        .fields()
        .iter()
        .map(|field| arrow::array::new_null_array(field.data_type(), 1))
        .collect();
    RecordBatch::try_new(nullable, columns).expect("one null row matches its own schema")
}

pub(super) fn compact(batch: &RecordBatch) -> Result<RecordBatch, ArrowError> {
    let rows = batch.num_rows();
    let columns = batch
        .columns()
        .iter()
        .map(|array| {
            let data = array.to_data();
            let mut copy = MutableArrayData::new(vec![&data], false, rows);
            copy.try_extend(0, 0, rows)?;
            Ok(make_array(copy.freeze()))
        })
        .collect::<Result<Vec<_>, ArrowError>>()?;
    RecordBatch::try_new_with_options(
        batch.schema(),
        columns,
        &RecordBatchOptions::new().with_row_count(Some(rows)),
    )
}

pub(super) fn group_batch_bytes(batch: &RecordBatch) -> usize {
    batch
        .columns()
        .iter()
        .fold(batch_bytes(batch), |bytes, array| {
            bytes.saturating_add(level_entries(&array.to_data()).1.saturating_mul(16))
        })
}
