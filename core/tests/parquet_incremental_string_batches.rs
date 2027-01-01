#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arrow::array::{ArrayRef, FixedSizeBinaryArray, RecordBatch, StringArray};
use iqleb_core::OutputFormat;
use parquet::basic::{Compression, Encoding};
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use parquet::schema::types::ColumnPath;

const CHILD_ENV: &str = "IQLEB_INCREMENTAL_STRING_BATCHES_CHILD";
const BUDGET_MB: &str = "160";
const HEADROOM: u64 = 300 * 1024 * 1024;
const MIB: usize = 1024 * 1024;
const ROWS: usize = 3_000;
const WIDE: usize = 128 * 1024;
const SHORT: usize = 24;
const FIXED: usize = 16 * 1024;
const SEED: u64 = 7;

struct ParquetReaderSeed(u64);

impl ParquetReaderSeed {
    fn next_letter(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        b'a' + (self.0 % 26) as u8
    }
}

fn repeated_value(columns: usize, rows: usize, width: usize) -> RecordBatch {
    let mut seeded = ParquetReaderSeed(SEED);
    let arrays: Vec<(String, ArrayRef)> = (0..columns)
        .map(|index| {
            let value = char::from(seeded.next_letter()).to_string().repeat(width);
            (
                format!("c{index}"),
                Arc::new(StringArray::from(vec![value; rows])) as ArrayRef,
            )
        })
        .collect();
    RecordBatch::try_from_iter(arrays).unwrap()
}

fn repeated_fixed(columns: usize, rows: usize, width: usize) -> RecordBatch {
    let mut seeded = ParquetReaderSeed(SEED);
    let arrays: Vec<(String, ArrayRef)> = (0..columns)
        .map(|index| {
            let value = vec![seeded.next_letter(); width];
            let array =
                FixedSizeBinaryArray::try_from_iter(std::iter::repeat_n(value, rows)).unwrap();
            (format!("c{index}"), Arc::new(array) as ArrayRef)
        })
        .collect();
    RecordBatch::try_from_iter(arrays).unwrap()
}

fn encoded_file(dir: &Path, batch: &RecordBatch, encoding: Encoding) -> PathBuf {
    let path = dir.join("delta.parquet");
    let mut properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_compression(Compression::ZSTD(Default::default()))
        .set_statistics_enabled(EnabledStatistics::None)
        .set_max_row_group_row_count(Some(batch.num_rows() + 1));
    for field in batch.schema().fields() {
        properties =
            properties.set_column_encoding(ColumnPath::from(field.name().as_str()), encoding);
    }
    std::fs::write(&path, parquet_bytes(batch, Some(properties.build()))).unwrap();
    path
}

fn convert_csv(input: &Path) -> Result<PathBuf, iqleb_core::IqlebError> {
    let output = input.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(input, &output, &options, |_| {}).map(|_| output)
}

fn in_capped_child(name: &str, input: &Path) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--include-ignored"])
        .env(CHILD_ENV, input)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn child_input() -> Option<PathBuf> {
    std::env::var(CHILD_ENV).ok().map(PathBuf::from)
}

#[test]
fn an_incrementally_encoded_column_converts_in_bounded_batches() {
    converts_in_capped_child(
        "parquet_incremental_string_batches::an_incrementally_encoded_column_converts_in_bounded_batches",
        WIDE,
        Encoding::DELTA_BYTE_ARRAY,
    );
}

#[test]
fn incrementally_encoded_rows_above_the_batch_allowance_are_refused() {
    outcome_in_capped_child(
        "parquet_incremental_string_batches::incrementally_encoded_rows_above_the_batch_allowance_are_refused",
        true,
        |dir| encoded_file(dir, &repeated_value(3, 2, 30 * MIB), Encoding::DELTA_BYTE_ARRAY),
    );
}

fn outcome_in_capped_child(name: &str, refused: bool, file: impl FnOnce(&Path) -> PathBuf) {
    if let Some(input) = child_input() {
        cap_address_space_above_current(HEADROOM);
        match convert_csv(&input) {
            Ok(output) if !refused => {
                let lines = BufReader::new(File::open(output).unwrap()).lines().count();
                assert_eq!(lines, ROWS + 1);
            }
            Err(error) if refused => assert_eq!(error.kind(), "needs-memory", "{error}"),
            other => panic!("unexpected outcome: {:?}", other.map(|_| ())),
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = file(dir.path());
    in_capped_child(name, &input);
}

fn converts_in_capped_child(name: &str, width: usize, encoding: Encoding) {
    outcome_in_capped_child(name, false, |dir| {
        encoded_file(dir, &repeated_value(1, ROWS, width), encoding)
    });
}

#[test]
fn a_plain_string_column_converts_in_bounded_batches() {
    converts_in_capped_child(
        "parquet_incremental_string_batches::a_plain_string_column_converts_in_bounded_batches",
        WIDE,
        Encoding::PLAIN,
    );
}

#[test]
fn a_length_prefixed_string_column_converts_in_bounded_batches() {
    converts_in_capped_child(
        "parquet_incremental_string_batches::a_length_prefixed_string_column_converts_in_bounded_batches",
        WIDE,
        Encoding::DELTA_LENGTH_BYTE_ARRAY,
    );
}

#[test]
fn short_plain_values_convert_in_a_capped_child() {
    converts_in_capped_child(
        "parquet_incremental_string_batches::short_plain_values_convert_in_a_capped_child",
        SHORT,
        Encoding::PLAIN,
    );
}

#[test]
fn short_length_prefixed_values_convert_in_a_capped_child() {
    converts_in_capped_child(
        "parquet_incremental_string_batches::short_length_prefixed_values_convert_in_a_capped_child",
        SHORT,
        Encoding::DELTA_LENGTH_BYTE_ARRAY,
    );
}

#[test]
fn plain_string_rows_above_the_budget_are_refused() {
    outcome_in_capped_child(
        "parquet_incremental_string_batches::plain_string_rows_above_the_budget_are_refused",
        true,
        |dir| encoded_file(dir, &repeated_value(3, 2, 30 * MIB), Encoding::PLAIN),
    );
}

#[test]
fn an_incrementally_encoded_fixed_column_converts_in_bounded_batches() {
    outcome_in_capped_child(
        "parquet_incremental_string_batches::an_incrementally_encoded_fixed_column_converts_in_bounded_batches",
        false,
        |dir| encoded_file(dir, &repeated_fixed(1, ROWS, FIXED), Encoding::DELTA_BYTE_ARRAY),
    );
}

#[test]
fn incrementally_encoded_fixed_rows_above_the_batch_allowance_are_refused() {
    outcome_in_capped_child(
        "parquet_incremental_string_batches::incrementally_encoded_fixed_rows_above_the_batch_allowance_are_refused",
        true,
        |dir| encoded_file(dir, &repeated_fixed(3, 2, 30 * MIB), Encoding::DELTA_BYTE_ARRAY),
    );
}

fn fixed_file(dir: &Path, batch: &RecordBatch, dictionary: bool) -> PathBuf {
    let path = dir.join("fixed.parquet");
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(dictionary)
        .set_compression(Compression::ZSTD(Default::default()))
        .set_statistics_enabled(EnabledStatistics::None)
        .set_max_row_group_row_count(Some(batch.num_rows() + 1))
        .build();
    std::fs::write(&path, parquet_bytes(batch, Some(properties))).unwrap();
    path
}

fn fixed_outcome_in_capped_child(name: &str, batch: RecordBatch, dictionary: bool, refused: bool) {
    outcome_in_capped_child(name, refused, |dir| fixed_file(dir, &batch, dictionary));
}

#[test]
fn plain_fixed_rows_above_the_batch_allowance_are_refused() {
    fixed_outcome_in_capped_child(
        "parquet_incremental_string_batches::plain_fixed_rows_above_the_batch_allowance_are_refused",
        repeated_fixed(3, 2, 30 * MIB),
        false,
        true,
    );
}

#[test]
fn dictionary_fixed_rows_above_the_batch_allowance_are_refused() {
    fixed_outcome_in_capped_child(
        "parquet_incremental_string_batches::dictionary_fixed_rows_above_the_batch_allowance_are_refused",
        repeated_fixed(3, 2, 30 * MIB),
        true,
        true,
    );
}

#[test]
fn plain_fixed_columns_convert_in_a_capped_child() {
    fixed_outcome_in_capped_child(
        "parquet_incremental_string_batches::plain_fixed_columns_convert_in_a_capped_child",
        repeated_fixed(1, ROWS, FIXED),
        false,
        false,
    );
}

#[test]
fn dictionary_fixed_columns_convert_in_a_capped_child() {
    fixed_outcome_in_capped_child(
        "parquet_incremental_string_batches::dictionary_fixed_columns_convert_in_a_capped_child",
        repeated_fixed(1, ROWS, FIXED),
        true,
        false,
    );
}
