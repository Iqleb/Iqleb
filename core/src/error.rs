//! Error types and stable message fields.

use crate::detail::Detail;
use crate::format::{InputFormat, OutputFormat};
use thiserror::Error;

mod constructors;
mod fields;
mod kinds;
mod messages;
mod os_failure;
mod ours_failure;

pub(crate) use messages::bounded_name;
use messages::{
    duplicate_column_message, excel_cell_length_message, excel_date_message, needs_memory_text,
    unsupported_conversion_reason, without_final_stop, ImageIndexUnit,
};
use os_failure::input_detail;
pub(crate) use os_failure::{
    cause_text, ends_with_out_of_descriptors, in_house_io, in_house_text, is_out_of_descriptors,
    out_of_descriptors_cause,
};
pub(crate) use ours_failure::{ours_io, ours_text};

#[derive(Debug)]
pub struct RejectedCell {
    pub position: usize,
    pub column: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonCode {
    Disabled,
    Changed,
    Incompatible,
    Crashed,
    Timeout,
    Protocol,
    OutputRejected,
    ProgramMissing,
    SandboxUnavailable,
    Refused(&'static str),
}

#[derive(Debug, Error)]
pub enum IqlebError {
    #[error("Could not read '{path}': {}", input_detail(.source))]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error(transparent)]
    UnsupportedInputFormat(#[from] iqleb_formats::UnsupportedInputFormat),

    #[error(transparent)]
    UnsupportedCompressedInput(#[from] iqleb_formats::UnsupportedCompressedInput),

    #[error(transparent)]
    MissingAddon(#[from] iqleb_formats::MissingAddon),

    #[error("The add-on {addon} did not convert '{path}': {reason}.")]
    Addon {
        code: AddonCode,
        path: String,
        addon: String,
        reason: String,
    },

    #[error("Converting {from} to {to} isn't supported — {}", unsupported_conversion_reason(*from, *to).1)]
    UnsupportedConversion { from: InputFormat, to: OutputFormat },

    #[error("{}", duplicate_column_message(name, *format))]
    DuplicateColumn {
        name: String,
        format: Option<InputFormat>,
    },

    #[error(
        "The output path is the same as the input file — converting '{path}' onto itself would destroy it. Pick a different output path."
    )]
    OutputIsInput { path: String },

    #[error(
        "'{path}' has a compression suffix, but {to} output is never compressed. Compression applies only to tabular text outputs (CSV, TSV, PSV, delimited text, JSON, JSONL); remove the compression suffix."
    )]
    UnsupportedCompressedOutput { path: String, to: OutputFormat },

    #[error("'{path}' contains no data to convert{detail}.")]
    EmptyInput { path: String, detail: Detail },

    #[error("'{path}' isn't valid — expected {expected}: {detail}")]
    InvalidData {
        path: String,
        expected: Detail,
        detail: Detail,
    },

    #[error("Sheet '{name}' not found. This workbook contains: {available}.")]
    SheetNotFound { name: String, available: String },

    #[error("Sheet index {index} is out of range — this workbook has {}.", crate::read::dimensions::counted(*count as u64, "sheet"))]
    SheetIndexOutOfRange { index: usize, count: usize },

    #[error("Table '{name}' not found. This database contains: {available}.")]
    TableNotFound { name: String, available: String },

    #[error("Table index {index} is out of range — this database has {}.", crate::read::dimensions::counted(*count as u64, "table"))]
    TableIndexOutOfRange { index: usize, count: usize },

    #[error(
        "{label} index {index} is out of range — '{path}' has {count} {count_label}.",
        label = ImageIndexUnit::for_path(path).label(),
        count_label = ImageIndexUnit::for_path(path).count_label(*count)
    )]
    FrameIndexOutOfRange {
        path: String,
        index: usize,
        count: usize,
    },

    #[error(
        "'{given}' is not a valid frame number (whole number from 0) — frames/pages are numbered from 0 (--page 0 for the first or --page all for every one on the command line)."
    )]
    InvalidPageSelector { given: String },

    #[error(
        "Lossless output (--lossless on the command line) isn't available for {format}: {detail}"
    )]
    NoLosslessMode { format: String, detail: Detail },

    #[error(
        "Excel sheets hold up to 1,048,576 rows including the header row, so at most 1,048,575 data rows; this file has {}{} data rows. Continue on further .xlsx sheets (--split-rows on the command line), or convert to CSV or JSONL instead.",
        if *at_least { "at least " } else { "" },
        crate::read::dimensions::group_digits(*rows)
    )]
    ExcelRowLimit { rows: u64, at_least: bool },

    #[error("{}", excel_date_message(path, column, value))]
    ExcelDateOutOfRange {
        path: String,
        column: String,
        value: String,
    },

    #[error(
        "Excel format supports up to 16,384 columns; this file has {}. Convert to CSV or Parquet instead.",
        crate::read::dimensions::counted(*columns, "column")
    )]
    ExcelColumnLimit { columns: u64 },

    #[error(
        "JSON and JSONL output supports up to {} columns, the most Iqleb can read back; this file has {}. Convert to CSV, Parquet, or Arrow instead.",
        crate::read::dimensions::group_digits(crate::read::json::MAX_JSON_SCHEMA_FIELDS as u64),
        crate::read::dimensions::counted(*columns, "column")
    )]
    JsonFieldLimit { columns: u64 },

    #[error(
        "The column names total {} bytes, over the {} that JSON and JSONL output can hold and Iqleb can read back. Convert to CSV, Parquet, or Arrow instead.",
        crate::read::dimensions::group_digits(*size),
        crate::read::guard::human_bytes(crate::read::json::MAX_JSON_SCHEMA_BYTES as u64)
    )]
    JsonSchemaLimit { size: u64 },

    #[error(
        "Record {row} encodes to {size} bytes as JSON, over the {} single-record limit Iqleb can read back, so it can't be written to JSON or JSONL. Convert to Parquet, Arrow or CSV instead.",
        crate::read::guard::human_bytes(crate::read::json::MAX_JSON_RECORD_BYTES as u64)
    )]
    JsonRecordLimit { row: u64, size: u64 },

    #[error("{}", excel_cell_length_message(path, column, *position, (*row, *line), *length))]
    ExcelCellLength {
        path: String,
        column: String,
        position: u64,
        row: u64,
        line: Option<u64>,
        length: u64,
    },

    #[error(
        "'{path}' expands to {expanded} when decompressed, above the {limit} safety limit — this can be a corrupt file or a crafted \"decompression bomb\". Convert a smaller export instead."
    )]
    DecompressionBomb {
        path: String,
        expanded: String,
        limit: String,
    },

    #[error("{}", needs_memory_text(.path, .detail))]
    NeedsMemory { path: String, detail: Detail },

    #[error("Column '{column}' contains nested data ({datatype}), which Iqleb can't convert yet.")]
    UnsupportedParquetColumn { column: String, datatype: String },

    #[error("Column '{column}' uses an Arrow type ({datatype}) that Iqleb can't convert yet.")]
    UnsupportedArrowColumn { column: String, datatype: String },

    #[error(
        "Column '{column}' nests deeper than Iqleb can safely process (past {limit} levels) — this is more likely a crafted or corrupted file than a real export."
    )]
    SchemaTooDeep { column: String, limit: u32 },

    #[error("Column '{column}' has a value that doesn't fit: {detail}")]
    ValueOutOfRange {
        column: String,
        also: Vec<String>,
        rejected: Vec<RejectedCell>,
        detail: Detail,
    },

    #[error(
        "Non-null {datatype} value {value} in column '{column}' of '{path}' is outside Iqleb's supported calendar range and cannot be represented without changing it to null or blank."
    )]
    TemporalOutOfRange {
        path: String,
        column: String,
        datatype: &'static str,
        value: String,
    },

    #[error(
        "Map entry {entry} in column '{column}' renders the key '{key}' more than once. A JSON-object representation requires unique map keys and cannot preserve every entry."
    )]
    MapKeyCollision {
        column: String,
        key: String,
        entry: usize,
    },

    #[error("'{path}' was refused during document processing ({code} at {stage}): {message}")]
    DocumentRefused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },

    #[error(
        "Converting '{path}' was cancelled at the {stage} checkpoint — nothing was written to the destination."
    )]
    Cancelled { path: String, stage: &'static str },

    #[error("Failed while reading '{path}': {detail}")]
    ReadFailed { path: String, detail: Detail },

    #[error("Failed while writing '{path}': {detail}")]
    WriteFailed { path: String, detail: Detail },

    #[error(
        "Verification failed for '{output}': the conversion reported {} and {}, but re-reading the output found {} and {}. The output was left in place so you can inspect it.",
        crate::read::dimensions::counted(*expected_rows, "row"),
        crate::read::dimensions::counted(*expected_columns as u64, "column"),
        crate::read::dimensions::counted(*actual_rows, "row"),
        crate::read::dimensions::counted(*actual_columns as u64, "column")
    )]
    VerifyMismatch {
        output: String,
        expected_rows: u64,
        actual_rows: u64,
        expected_columns: usize,
        actual_columns: usize,
    },

    #[error(
        "Verification failed for '{output}': re-reading the output failed: {}. The output was left in place so you can inspect it.",
        without_final_stop(detail)
    )]
    VerifyReadFailed { output: String, detail: Detail },

    #[error(
        "Verification failed for '{output}' ({level}): {}. Nothing was written to that path.",
        without_final_stop(detail)
    )]
    VerifyImageMismatch {
        output: String,
        level: String,
        detail: Detail,
    },

    #[error("The row group size (--row-group-size on the command line) must be between 1,024 and 10,000,000 (got {given}).")]
    InvalidRowGroupSize { given: usize },

    #[error("zstd compression level must be between 1 and 22 (got '{given}').")]
    InvalidZstdLevel { given: String },

    #[error(
        "Compression codec '{given}' isn't recognized. Choose snappy, zstd, zstd:<level>, gzip, lz4 or none."
    )]
    UnknownCodec { given: String },

    #[error(
        "Writing {to} to a pipe isn't supported — {to} needs a seekable file. Write CSV, TSV, PSV, delimited-text, JSON, JSONL, plain-text or Markdown to a pipe, or write to a file (-o with a file path on the command line)."
    )]
    UnsupportedStreamingOutput { to: OutputFormat },

    #[error("The output delimiter (--output-delimiter on the command line) cannot be configured for {to}; use 'delimited-text' for custom delimiters.")]
    UnsupportedOutputDelimiter { to: OutputFormat },

    #[error("The output delimiter '{delimiter}' (--output-delimiter on the command line) is invalid — {problem}.")]
    InvalidOutputDelimiter {
        delimiter: String,
        problem: OutputDelimiterProblem,
    },

    #[error("{problem}.")]
    InvalidCsvDialect { problem: DialectProblem },

    #[error("Line ending '{given}' isn't recognized. Choose lf or crlf.")]
    InvalidLineEnding { given: String },

    #[error(
        "Refusing to write '{output}': the conversion would lose fidelity ({kinds}). Nothing was written to that path.{advice}"
    )]
    FidelityLoss {
        output: String,
        kinds: String,
        advice: String,
    },

    #[error("{message}")]
    AudioRefused {
        refusal: &'static str,
        message: String,
        params: Vec<(&'static str, String)>,
    },

    #[error("{message}")]
    ArchiveRefused {
        refusal: &'static str,
        message: String,
        params: Vec<(&'static str, String)>,
    },

    #[error("{message}")]
    VideoRefused {
        refusal: &'static str,
        message: String,
    },

    #[error("{message}")]
    FontRefused {
        refusal: &'static str,
        message: String,
    },

    #[error("{message}")]
    ModelRefused {
        refusal: &'static str,
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum OutputDelimiterProblem {
    #[error("it must be a single ASCII character (or '\\t' for tab)")]
    NotOneByte,

    #[error("delimiters cannot be quotes, newlines, carriage returns, or control characters")]
    Forbidden,
}

#[derive(Debug, Error)]
pub enum DialectProblem {
    #[error("The {marker} character (--{marker} on the command line) cannot be a newline, carriage return, or control character")]
    ControlCharacter { marker: &'static str },

    #[error("The {marker} and {other} characters (--{marker} and --{other} on the command line) must differ (both '{}')", if value.is_ascii_graphic() { (*value as char).to_string() } else { (*value as char).escape_default().to_string() })]
    SameMarker {
        marker: &'static str,
        other: &'static str,
        value: u8,
    },
}

impl From<iqleb_formats::UnsupportedInput> for IqlebError {
    fn from(error: iqleb_formats::UnsupportedInput) -> Self {
        match error {
            iqleb_formats::UnsupportedInput::Format(error) => error.into(),
            iqleb_formats::UnsupportedInput::Addon(error) => error.into(),
            iqleb_formats::UnsupportedInput::Compression(error) => error.into(),
        }
    }
}

#[cfg(test)]
mod input_open_file_limit_tests;

#[cfg(test)]
mod in_house_text_tests;

#[cfg(test)]
mod tests;
