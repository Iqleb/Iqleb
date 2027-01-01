use arrow::array::{AsArray, RecordBatch};
use arrow::datatypes::{DataType, Date32Type, Schema, TimeUnit, TimestampMicrosecondType};
use std::path::Path;

use crate::nested::{render_text_date32, render_text_timestamp_us};
use crate::IqlebError;

pub(super) fn is_checked_temporal(data_type: &DataType) -> bool {
    matches!(
        data_type,
        DataType::Date32 | DataType::Timestamp(TimeUnit::Microsecond, _)
    )
}

pub(super) fn check_temporal(
    batch: &RecordBatch,
    schema: &Schema,
    input: &Path,
) -> Result<(), IqlebError> {
    for (field, column) in schema.fields().iter().zip(batch.columns()) {
        match field.data_type() {
            DataType::Date32 => {
                for value in column.as_primitive::<Date32Type>().iter().flatten() {
                    render_text_date32(value, input, field.name())?;
                }
            }
            DataType::Timestamp(TimeUnit::Microsecond, _) => {
                for value in column
                    .as_primitive::<TimestampMicrosecondType>()
                    .iter()
                    .flatten()
                {
                    render_text_timestamp_us(value, input, field.name())?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}
