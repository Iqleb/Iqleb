use arrow::datatypes::{DataType, Schema};
use std::collections::HashMap;
use std::path::Path;

use crate::detail::Detail;
use crate::format::CsvOptions;
use crate::types::UiType;
use crate::IqlebError;

use super::lookup;

pub(super) fn normalize_inferred(dt: &DataType) -> UiType {
    match dt {
        DataType::Boolean => UiType::Boolean,
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32 => UiType::Integer,
        DataType::Float16 | DataType::Float32 | DataType::Float64 => UiType::Float,
        DataType::Date32 => UiType::Date,
        DataType::Date64 | DataType::Timestamp(_, _) => UiType::Timestamp,
        _ => UiType::String,
    }
}

pub(super) fn declared_types(
    path: &Path,
    csv: &CsvOptions,
    inferred: &Schema,
) -> Result<Vec<Option<UiType>>, IqlebError> {
    let mut declared = vec![None; inferred.fields().len()];
    let header: HashMap<&str, usize> = inferred
        .fields()
        .iter()
        .enumerate()
        .map(|(at, f)| (f.name().as_str(), at))
        .collect();
    for (name, column_type) in &csv.column_types {
        let Some(&at) = lookup(&header, &name.as_str()) else {
            return Err(IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::csv_option_refused(format!(
                    "a declared column type names '{name}', which is not a column of this file"
                )),
            });
        };
        if declared[at].replace(column_type.ui_type()).is_some() {
            return Err(IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::csv_option_refused(format!(
                    "column '{name}' is given a declared type more than once"
                )),
            });
        }
    }
    Ok(declared)
}
