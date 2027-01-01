use arrow::array::{Array, AsArray, RecordBatch};
use arrow::datatypes::{
    DataType, Field, TimeUnit, TimestampMicrosecondType, TimestampMillisecondType,
    TimestampNanosecondType, TimestampSecondType,
};
use serde_json::Value;
use std::path::Path;

use crate::IqlebError;

pub(in crate::write) enum Cell<'a> {
    Value(Value),
    Bytes(&'a [u8]),
    Instant { seconds: i64, nanos: u32 },
}

pub(in crate::write) enum Column {
    Plain,
    Binary,
    Instant(TimeUnit),
}

impl Column {
    pub(in crate::write) fn of(field: &Field) -> Self {
        match field.data_type() {
            dt if crate::binary::is_binary(dt) => Column::Binary,
            DataType::Timestamp(unit, _) => Column::Instant(*unit),
            _ => Column::Plain,
        }
    }

    pub(in crate::write) fn cell<'a>(
        &self,
        batch: &'a RecordBatch,
        col: usize,
        row: usize,
        input: &Path,
    ) -> Result<Cell<'a>, IqlebError> {
        let array = batch.column(col);
        if array.is_null(row) {
            return Ok(Cell::Value(Value::Null));
        }
        Ok(match self {
            Column::Plain => Cell::Value(crate::write::json::cell_to_json(batch, col, row, input)?),
            Column::Binary => Cell::Bytes(crate::binary::value(array.as_ref(), row)),
            Column::Instant(unit) => {
                let (value, per_second) = match unit {
                    TimeUnit::Second => (array.as_primitive::<TimestampSecondType>().value(row), 1),
                    TimeUnit::Millisecond => (
                        array.as_primitive::<TimestampMillisecondType>().value(row),
                        1_000,
                    ),
                    TimeUnit::Microsecond => (
                        array.as_primitive::<TimestampMicrosecondType>().value(row),
                        1_000_000,
                    ),
                    TimeUnit::Nanosecond => (
                        array.as_primitive::<TimestampNanosecondType>().value(row),
                        1_000_000_000,
                    ),
                };
                Cell::Instant {
                    seconds: value.div_euclid(per_second),
                    nanos: (value.rem_euclid(per_second) * (1_000_000_000 / per_second)) as u32,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests;
