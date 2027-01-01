use arrow::compute::cast;
use arrow::datatypes::{DataType, FieldRef, Fields, Schema};
use std::path::Path;
use std::sync::Arc;

use crate::read::BatchSource;
use crate::IqlebError;

fn widened(data_type: &DataType) -> Option<DataType> {
    let field = |field: &FieldRef| {
        widened(field.data_type())
            .map(|inner| Arc::new(field.as_ref().clone().with_data_type(inner)))
    };
    match data_type {
        DataType::FixedSizeBinary(0) => Some(DataType::Binary),
        DataType::List(item) => field(item).map(DataType::List),
        DataType::Map(entries, sorted) => {
            field(entries).map(|entries| DataType::Map(entries, *sorted))
        }
        DataType::Struct(fields) => {
            let changed = fields.iter().map(field).collect::<Vec<_>>();
            changed.iter().any(Option::is_some).then(|| {
                DataType::Struct(Fields::from(
                    fields
                        .iter()
                        .zip(changed)
                        .map(|(original, replaced)| replaced.unwrap_or_else(|| original.clone()))
                        .collect::<Vec<_>>(),
                ))
            })
        }
        _ => None,
    }
}

pub(super) fn widen_zero_size_fixed(source: BatchSource, display: &Path) -> BatchSource {
    let fields = source.schema.fields();
    let changed = fields
        .iter()
        .map(|field| widened(field.data_type()))
        .collect::<Vec<_>>();
    if changed.iter().all(Option::is_none) {
        return source;
    }
    let schema = Arc::new(Schema::new_with_metadata(
        fields
            .iter()
            .zip(&changed)
            .map(|(field, replaced)| match replaced {
                Some(data_type) => field.as_ref().clone().with_data_type(data_type.clone()),
                None => field.as_ref().clone(),
            })
            .collect::<Vec<_>>(),
        source.schema.metadata().clone(),
    ));
    let target = schema.clone();
    let display = display.to_path_buf();
    let batches = source.batches.map(move |batch| {
        let batch = batch?;
        let columns = batch
            .columns()
            .iter()
            .zip(target.fields())
            .map(|(array, field)| {
                if array.data_type() == field.data_type() {
                    Ok(array.clone())
                } else {
                    cast(array, field.data_type())
                }
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| IqlebError::write_error(&display, error))?;
        arrow::array::RecordBatch::try_new_with_options(
            target.clone(),
            columns,
            &arrow::array::RecordBatchOptions::new().with_row_count(Some(batch.num_rows())),
        )
        .map_err(|error| IqlebError::write_error(&display, error))
    });
    BatchSource {
        schema,
        batches: Box::new(batches),
        ..source
    }
}
