use std::num::NonZeroU32;
use std::path::Path;

use iqleb_core::{
    ColumnType, ConvertOptions, CsvOptions, InputFormat, OutputFormat, TableSplit, MAX_SLIDE_DPI,
    MIN_SLIDE_DPI,
};

use crate::error::{internal_error, AppError, AppErrorKind};
use crate::inputs::saving::SavingArgs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum Verification {
    Counts,
    Values,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum ReadAs {
    Text,
    Int64,
    Float64,
    Boolean,
    Date32,
    Timestamp,
}

impl ReadAs {
    fn column_type(self) -> ColumnType {
        match self {
            ReadAs::Text => ColumnType::Text,
            ReadAs::Int64 => ColumnType::Int64,
            ReadAs::Float64 => ColumnType::Float64,
            ReadAs::Boolean => ColumnType::Boolean,
            ReadAs::Date32 => ColumnType::Date32,
            ReadAs::Timestamp => ColumnType::Timestamp,
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct ColumnTypeArg {
    name: String,
    read_as: ReadAs,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "by", rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum SplitArg {
    Rows,
    Column { column: String },
}

impl SplitArg {
    pub(crate) fn into_split(self) -> TableSplit {
        match self {
            SplitArg::Rows => TableSplit::Rows(NonZeroU32::MAX),
            SplitArg::Column { column } => TableSplit::Column(column),
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(optional_fields))]
pub(crate) struct ConvertExtras {
    fail_on_loss: Option<bool>,
    verification: Option<Verification>,
    slide_dpi: Option<u32>,
    archive_level: Option<u32>,
    column_types: Option<Vec<ColumnTypeArg>>,
    saving: Option<SavingArgs>,
    split: Option<SplitArg>,
}

fn column_types(columns: Vec<ColumnTypeArg>) -> Result<Vec<(String, ColumnType)>, AppError> {
    let mut checked: Vec<(String, ColumnType)> = Vec::with_capacity(columns.len());
    for column in columns {
        if column.name.is_empty() || checked.iter().any(|(name, _)| *name == column.name) {
            return Err(internal_error(format!(
                "column type for '{}' is unnamed or given twice",
                column.name
            )));
        }
        checked.push((column.name, column.read_as.column_type()));
    }
    Ok(checked)
}

pub(crate) fn declared_types(
    columns: Option<Vec<ColumnTypeArg>>,
    input: &Path,
    csv: &CsvOptions,
) -> Result<Vec<(String, ColumnType)>, AppError> {
    let declared = column_types(columns.unwrap_or_default())?;
    if declared.is_empty() {
        return Ok(declared);
    }
    if !matches!(
        InputFormat::from_path(input),
        Ok(InputFormat::Csv
            | InputFormat::Tsv
            | InputFormat::Psv
            | InputFormat::Txt
            | InputFormat::Fwf)
    ) {
        return Err(internal_error(
            "column types only apply to CSV, TSV, PSV, TXT and fixed-width text inputs",
        ));
    }
    if csv.all_strings && declared.iter().any(|(_, kind)| *kind != ColumnType::Text) {
        return Err(internal_error(
            "a column type other than text cannot be combined with reading every column as text",
        ));
    }
    Ok(declared)
}

pub(crate) fn naming_column(mut error: AppError, declared: &[(String, ColumnType)]) -> AppError {
    let refused = error.kind == "read-failed"
        && error
            .fields
            .get("detailTag")
            .is_some_and(|tag| tag == "csv-option-refused");
    let named = declared
        .iter()
        .find(|(name, _)| refused && error.message.contains(&format!("'{name}'")));
    if let Some((name, _)) = named {
        error.fields.insert("column".to_owned(), name.clone());
    }
    error
}

impl ConvertExtras {
    pub(crate) fn apply_for(
        mut self,
        input: &Path,
        mut options: ConvertOptions,
    ) -> Result<ConvertOptions, AppError> {
        options.csv.column_types = declared_types(self.column_types.take(), input, &options.csv)?;
        self.apply(options)
    }

    pub(crate) fn take_saving(extras: &mut Option<Self>) -> SavingArgs {
        extras
            .as_mut()
            .and_then(|extras| extras.saving.take())
            .unwrap_or_default()
    }

    pub(crate) fn for_target(mut self, to: OutputFormat) -> Self {
        if !matches!(to, OutputFormat::Parquet | OutputFormat::Arrow) {
            self.verification = self.verification.map(|_| Verification::Counts);
        }
        if iqleb_formats::archive_level_range(to).is_none() {
            self.archive_level = None;
        }
        if to != OutputFormat::Xlsx {
            self.split = None;
        }
        self
    }

    pub(crate) fn apply(self, options: ConvertOptions) -> Result<ConvertOptions, AppError> {
        if let Some((name, _)) = column_types(self.column_types.unwrap_or_default())?.first() {
            return Err(AppError::new(
                AppErrorKind::NotYetSupported,
                "Per-column types are not available in the desktop app yet.",
                [
                    ("option", "columnTypes".to_owned()),
                    ("column", name.clone()),
                ],
            ));
        }
        if let Some(dpi) = self
            .slide_dpi
            .filter(|dpi| !(MIN_SLIDE_DPI..=MAX_SLIDE_DPI).contains(dpi))
        {
            return Err(internal_error(format!(
                "slide DPI {dpi} is outside {MIN_SLIDE_DPI} to {MAX_SLIDE_DPI}"
            )));
        }
        if let (Some(level), Some(range)) = (
            self.archive_level,
            iqleb_formats::archive_level_range(options.to),
        ) {
            if !(range.min..=range.max).contains(&level) {
                return Err(internal_error(format!(
                    "archive level {level} is outside {} to {} for {}",
                    range.min,
                    range.max,
                    options.to.token()
                )));
            }
        }
        let values = self.verification == Some(Verification::Values);
        if values && !matches!(options.to, OutputFormat::Parquet | OutputFormat::Arrow) {
            return Err(internal_error(
                "value verification can only check Parquet and Arrow IPC output",
            ));
        }
        if self.split.is_some() && options.to != OutputFormat::Xlsx {
            return Err(internal_error("only an Excel workbook can be split"));
        }
        Ok(ConvertOptions {
            split: self.split.map(SplitArg::into_split),
            fail_on_loss: self.fail_on_loss.unwrap_or(false),
            verify_values: values,
            slide_dpi: self.slide_dpi,
            archive_level: self.archive_level,
            ..options
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod route_tests;

#[cfg(test)]
mod column_type_tests;
