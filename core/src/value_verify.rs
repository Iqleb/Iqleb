use std::fs::File;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use arrow::array::{Array, AsArray, RecordBatch};
use arrow::datatypes::{
    DataType, Date32Type, Date64Type, Decimal128Type, Decimal256Type, Decimal32Type, Decimal64Type,
    DurationMicrosecondType, DurationMillisecondType, DurationNanosecondType, DurationSecondType,
    Field, Float16Type, Float32Type, Float64Type, Int16Type, Int32Type, Int64Type, Int8Type,
    IntervalDayTimeType, IntervalMonthDayNanoType, IntervalUnit, IntervalYearMonthType, SchemaRef,
    Time32MillisecondType, Time32SecondType, Time64MicrosecondType, Time64NanosecondType, TimeUnit,
    TimestampMicrosecondType, TimestampMillisecondType, TimestampNanosecondType,
    TimestampSecondType, UInt16Type, UInt32Type, UInt64Type, UInt8Type,
};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use crate::cancel::{self, ConversionCancellation};
use crate::detail::Detail;
use crate::format::OutputFormat;
use crate::read::BatchSource;
use crate::IqlebError;

const MAX_CHUNKS: usize = 4_096;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const MULTIPLIER: u64 = 0xFF51_AFD7_ED55_8CCD;
const NAN_BITS_64: u64 = 0x7FF8_0000_0000_0000;
const NAN_BITS_32: u64 = 0x7FC0_0000;
const NAN_BITS_16: u64 = 0x7E00;
const READ_BATCH_ROWS: usize = 8_192;
const LEVEL: &str = "values";

pub(crate) mod split;

#[cfg(test)]
type StagedHook = Box<dyn Fn(&Path)>;

#[cfg(test)]
thread_local! {
    pub(crate) static BEFORE_COMPARE: std::cell::RefCell<Option<StagedHook>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn before_compare(staged: &Path) {
    BEFORE_COMPARE.with(|hook| {
        if let Some(hook) = hook.borrow().as_ref() {
            hook(staged);
        }
    });
}

struct Mixer(u64);

impl Mixer {
    fn word(&mut self, word: u64) {
        self.0 = (self.0 ^ word).wrapping_mul(MULTIPLIER);
        self.0 ^= self.0 >> 29;
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.word(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.word(u64::from_le_bytes(word));
        }
    }
}

struct ColumnDigest {
    name: String,
    logical_type: String,
    mixer: Mixer,
    rows_in_chunk: u64,
    chunk_rows: u64,
    chunks: Vec<u64>,
}

impl ColumnDigest {
    fn new(field: &Field) -> Result<Self, String> {
        if !supported(field.data_type()) {
            return Err(format!(
                "column '{}' has type {}, which values verification cannot compare",
                field.name(),
                field.data_type()
            ));
        }
        Ok(Self::named(field.name().clone(), field_type(field)))
    }

    fn named(name: String, logical_type: String) -> Self {
        Self {
            name,
            logical_type,
            mixer: Mixer(SEED),
            rows_in_chunk: 0,
            chunk_rows: 1,
            chunks: Vec::new(),
        }
    }

    fn finish(&mut self) {
        if self.rows_in_chunk > 0 {
            self.close_chunk();
        }
    }

    fn differing_rows(&self, found: &Self, rows: u64) -> Option<String> {
        let chunk = (0..self.chunks.len()).find(|&i| self.chunks[i] != found.chunks[i])? as u64;
        let first = chunk * self.chunk_rows + 1;
        let last = ((chunk + 1) * self.chunk_rows).min(rows);
        Some(if first == last {
            format!("in row {first}")
        } else {
            format!("within rows {first} to {last}")
        })
    }

    fn end_row(&mut self) {
        self.rows_in_chunk += 1;
        if self.rows_in_chunk == self.chunk_rows {
            self.close_chunk();
        }
    }

    fn close_chunk(&mut self) {
        self.chunks.push(self.mixer.0);
        self.mixer = Mixer(SEED);
        self.rows_in_chunk = 0;
        if self.chunks.len() == MAX_CHUNKS {
            self.chunks = self
                .chunks
                .chunks(2)
                .map(|pair| {
                    let mut merged = Mixer(SEED);
                    pair.iter().for_each(|digest| merged.word(*digest));
                    merged.0
                })
                .collect();
            self.chunk_rows *= 2;
        }
    }
}

pub(crate) struct ValueDigest {
    columns: Vec<ColumnDigest>,
    rows: u64,
}

impl ValueDigest {
    pub(crate) fn new(schema: &SchemaRef, display: &Path) -> Result<Self, IqlebError> {
        Ok(Self {
            columns: schema
                .fields()
                .iter()
                .map(|field| ColumnDigest::new(field))
                .collect::<Result<_, _>>()
                .map_err(|detail| mismatch_error(display, detail))?,
            rows: 0,
        })
    }

    pub(crate) fn push(&mut self, batch: &RecordBatch) {
        for (column, array) in self.columns.iter_mut().zip(batch.columns()) {
            for row in 0..batch.num_rows() {
                hash_value(array.as_ref(), row, &mut column.mixer);
                column.end_row();
            }
        }
        self.rows += batch.num_rows() as u64;
    }

    fn finish(&mut self) {
        for column in &mut self.columns {
            column.finish();
        }
    }
}

fn mismatch_error(output: &Path, detail: String) -> IqlebError {
    IqlebError::VerifyImageMismatch {
        output: output.display().to_string(),
        level: LEVEL.to_string(),
        detail: Detail::output_refused(detail),
    }
}

fn supported(data_type: &DataType) -> bool {
    match data_type {
        DataType::List(field)
        | DataType::LargeList(field)
        | DataType::FixedSizeList(field, _)
        | DataType::Map(field, _) => supported(field.data_type()),
        DataType::Struct(fields) => fields.iter().all(|field| supported(field.data_type())),
        DataType::Dictionary(_, _)
        | DataType::Union(_, _)
        | DataType::RunEndEncoded(_, _)
        | DataType::ListView(_)
        | DataType::LargeListView(_) => false,
        _ => true,
    }
}

fn field_type(field: &Field) -> String {
    format!(
        "{}{}",
        logical_type(field.data_type()),
        if field.is_nullable() { "?" } else { "" }
    )
}

fn logical_type(data_type: &DataType) -> String {
    match data_type {
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "utf8".to_string(),
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => "binary".to_string(),
        DataType::List(field) | DataType::LargeList(field) => {
            format!("list<{}>", field_type(field))
        }
        DataType::FixedSizeList(field, size) => {
            format!("fixed_size_list[{size}]<{}>", field_type(field))
        }
        DataType::Map(field, _) => format!("map<{}>", field_type(field)),
        DataType::Struct(fields) => format!(
            "struct<{}>",
            fields
                .iter()
                .map(|field| format!("{}:{}", field.name(), field_type(field)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        other => other.to_string(),
    }
}

fn hash_value(array: &dyn Array, row: usize, mixer: &mut Mixer) {
    if array.is_null(row) {
        mixer.word(0);
        return;
    }
    mixer.word(1);
    macro_rules! signed {
        ($type:ty) => {
            mixer.word(array.as_primitive::<$type>().value(row) as i64 as u64)
        };
    }
    macro_rules! unsigned {
        ($type:ty) => {
            mixer.word(array.as_primitive::<$type>().value(row) as u64)
        };
    }
    macro_rules! float {
        ($type:ty, $nan_bits:expr) => {{
            let value = array.as_primitive::<$type>().value(row);
            mixer.word(if value.is_nan() {
                $nan_bits
            } else {
                u64::from(value.to_bits())
            });
        }};
    }
    macro_rules! decimal {
        ($type:ty) => {
            mixer.bytes(&array.as_primitive::<$type>().value(row).to_le_bytes())
        };
    }
    match array.data_type() {
        DataType::Null => {}
        DataType::Boolean => mixer.word(u64::from(array.as_boolean().value(row))),
        DataType::Int8 => signed!(Int8Type),
        DataType::Int16 => signed!(Int16Type),
        DataType::Int32 => signed!(Int32Type),
        DataType::Int64 => signed!(Int64Type),
        DataType::UInt8 => unsigned!(UInt8Type),
        DataType::UInt16 => unsigned!(UInt16Type),
        DataType::UInt32 => unsigned!(UInt32Type),
        DataType::UInt64 => unsigned!(UInt64Type),
        DataType::Float16 => float!(Float16Type, NAN_BITS_16),
        DataType::Float32 => float!(Float32Type, NAN_BITS_32),
        DataType::Float64 => float!(Float64Type, NAN_BITS_64),
        DataType::Date32 => signed!(Date32Type),
        DataType::Date64 => signed!(Date64Type),
        DataType::Time32(TimeUnit::Second) => signed!(Time32SecondType),
        DataType::Time32(_) => signed!(Time32MillisecondType),
        DataType::Time64(TimeUnit::Microsecond) => signed!(Time64MicrosecondType),
        DataType::Time64(_) => signed!(Time64NanosecondType),
        DataType::Timestamp(TimeUnit::Second, _) => signed!(TimestampSecondType),
        DataType::Timestamp(TimeUnit::Millisecond, _) => signed!(TimestampMillisecondType),
        DataType::Timestamp(TimeUnit::Microsecond, _) => signed!(TimestampMicrosecondType),
        DataType::Timestamp(TimeUnit::Nanosecond, _) => signed!(TimestampNanosecondType),
        DataType::Duration(TimeUnit::Second) => signed!(DurationSecondType),
        DataType::Duration(TimeUnit::Millisecond) => signed!(DurationMillisecondType),
        DataType::Duration(TimeUnit::Microsecond) => signed!(DurationMicrosecondType),
        DataType::Duration(TimeUnit::Nanosecond) => signed!(DurationNanosecondType),
        DataType::Interval(IntervalUnit::YearMonth) => signed!(IntervalYearMonthType),
        DataType::Interval(IntervalUnit::DayTime) => {
            let value = array.as_primitive::<IntervalDayTimeType>().value(row);
            mixer.word(value.days as i64 as u64);
            mixer.word(value.milliseconds as i64 as u64);
        }
        DataType::Interval(IntervalUnit::MonthDayNano) => {
            let value = array.as_primitive::<IntervalMonthDayNanoType>().value(row);
            mixer.word(value.months as i64 as u64);
            mixer.word(value.days as i64 as u64);
            mixer.word(value.nanoseconds as u64);
        }
        DataType::Decimal32(_, _) => decimal!(Decimal32Type),
        DataType::Decimal64(_, _) => decimal!(Decimal64Type),
        DataType::Decimal128(_, _) => decimal!(Decimal128Type),
        DataType::Decimal256(_, _) => decimal!(Decimal256Type),
        DataType::Utf8 => mixer.bytes(array.as_string::<i32>().value(row).as_bytes()),
        DataType::LargeUtf8 => mixer.bytes(array.as_string::<i64>().value(row).as_bytes()),
        DataType::Utf8View => mixer.bytes(array.as_string_view().value(row).as_bytes()),
        DataType::Binary => mixer.bytes(array.as_binary::<i32>().value(row)),
        DataType::LargeBinary => mixer.bytes(array.as_binary::<i64>().value(row)),
        DataType::BinaryView => mixer.bytes(array.as_binary_view().value(row)),
        DataType::FixedSizeBinary(_) => mixer.bytes(array.as_fixed_size_binary().value(row)),
        DataType::List(_) => hash_items(&array.as_list::<i32>().value(row), mixer),
        DataType::LargeList(_) => hash_items(&array.as_list::<i64>().value(row), mixer),
        DataType::FixedSizeList(_, _) => hash_items(&array.as_fixed_size_list().value(row), mixer),
        DataType::Map(_, _) => {
            let entries = array.as_map().value(row);
            mixer.word(entries.len() as u64);
            for item in 0..entries.len() {
                hash_value(&entries, item, mixer);
            }
        }
        DataType::Struct(_) => {
            for child in array.as_struct().columns() {
                hash_value(child.as_ref(), row, mixer);
            }
        }
        _ => unreachable!("unsupported types are refused when the digest is created"),
    }
}

fn hash_items(items: &arrow::array::ArrayRef, mixer: &mut Mixer) {
    mixer.word(items.len() as u64);
    for item in 0..items.len() {
        hash_value(items.as_ref(), item, mixer);
    }
}

pub(crate) type SharedDigest = Arc<Mutex<ValueDigest>>;

pub(crate) fn tap(
    source: BatchSource,
    display: &Path,
) -> Result<(BatchSource, SharedDigest), IqlebError> {
    let digest = Arc::new(Mutex::new(ValueDigest::new(&source.schema, display)?));
    let shared = digest.clone();
    let batches = source.batches.map(move |batch| {
        let batch = batch?;
        shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(&batch);
        Ok(batch)
    });
    Ok((
        BatchSource {
            batches: Box::new(batches),
            ..source
        },
        digest,
    ))
}

fn digest_file(
    staged: &Path,
    display: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
) -> Result<ValueDigest, IqlebError> {
    let unreadable = |error: String| IqlebError::VerifyReadFailed {
        output: display.display().to_string(),
        detail: Detail::foreign(error),
    };
    let file = File::open(staged).map_err(|error| unreadable(error.to_string()))?;
    let (schema, batches): (SchemaRef, Box<dyn Iterator<Item = _>>) = match to {
        OutputFormat::Parquet => {
            let reader = ParquetRecordBatchReaderBuilder::try_new(file)
                .map_err(|error| unreadable(error.to_string()))?
                .with_batch_size(READ_BATCH_ROWS);
            let schema = reader.schema().clone();
            let reader = reader
                .build()
                .map_err(|error| unreadable(error.to_string()))?;
            (schema, Box::new(reader))
        }
        _ => {
            let reader = arrow::ipc::reader::FileReader::try_new(file, None)
                .map_err(|error| unreadable(error.to_string()))?;
            (reader.schema(), Box::new(reader))
        }
    };
    let mut digest = ValueDigest::new(&schema, display)?;
    for batch in batches {
        cancellation.checkpoint(display, cancel::VERIFY)?;
        digest.push(&batch.map_err(|error| unreadable(error.to_string()))?);
    }
    Ok(digest)
}

fn first_difference(expected: &ValueDigest, actual: &ValueDigest) -> Option<String> {
    if expected.columns.len() != actual.columns.len() {
        return Some(format!(
            "the output has {} column(s), expected {}",
            actual.columns.len(),
            expected.columns.len()
        ));
    }
    for (index, (wanted, found)) in expected.columns.iter().zip(&actual.columns).enumerate() {
        if wanted.name != found.name {
            return Some(format!(
                "column {} is named '{}', expected '{}'",
                index + 1,
                found.name,
                wanted.name
            ));
        }
        if wanted.logical_type != found.logical_type {
            return Some(format!(
                "column '{}' has type {}, expected {}",
                wanted.name, found.logical_type, wanted.logical_type
            ));
        }
    }
    if expected.rows != actual.rows {
        return Some(format!(
            "the output has {} row(s), expected {}",
            actual.rows, expected.rows
        ));
    }
    for (wanted, found) in expected.columns.iter().zip(&actual.columns) {
        if let Some(place) = wanted.differing_rows(found, expected.rows) {
            return Some(format!(
                "column '{}' ({}) differs {place}",
                wanted.name, wanted.logical_type
            ));
        }
    }
    None
}

pub(crate) fn verify_staged(
    expected: &SharedDigest,
    staged: &Path,
    display: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    #[cfg(test)]
    before_compare(staged);
    let mut actual = digest_file(staged, display, to, cancellation)?;
    let mut expected = expected.lock().unwrap_or_else(PoisonError::into_inner);
    expected.finish();
    actual.finish();
    match first_difference(&expected, &actual) {
        Some(detail) => Err(mismatch_error(display, detail)),
        None => Ok(()),
    }
}

pub(crate) fn refuse_unsupported_target(
    to: OutputFormat,
    display: &Path,
) -> Result<(), IqlebError> {
    match to {
        OutputFormat::Parquet | OutputFormat::Arrow => Ok(()),
        _ => Err(mismatch_error(
            display,
            "values verification supports only Parquet and Arrow IPC output".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests;
