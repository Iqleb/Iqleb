#![cfg(target_os = "linux")]

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common::capped_child::{assert_passed, cap_address_space_above_overhead, pinned_child};
use arrow::array::{Array, ArrayRef, Int32Array, ListArray, RecordBatch};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{ConvertOptions, OutputFormat};
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

const CHILD_ENV: &str = "IQLEB_PARQUET_READER_ROW_CHARGE_CHILD";
const MIB: usize = 1024 * 1024;

struct ParquetReaderSeed(u64);

impl ParquetReaderSeed {
    fn next(&mut self) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as i32
    }
}

fn list_rows(seed: u64, row_lengths: &[usize]) -> RecordBatch {
    let mut seeded = ParquetReaderSeed(seed);
    let total: usize = row_lengths.iter().sum();
    let values: ArrayRef = Arc::new(Int32Array::from_iter_values(
        (0..total).map(|_| seeded.next()),
    ));
    let field = Arc::new(Field::new("item", DataType::Int32, true));
    let offsets = OffsetBuffer::from_lengths(row_lengths.iter().copied());
    let column = ListArray::new(field, offsets, values, None);
    let schema = Schema::new(vec![Field::new("c", column.data_type().clone(), true)]);
    RecordBatch::try_new(Arc::new(schema), vec![Arc::new(column)]).unwrap()
}

fn parquet_file(dir: &Path, batch: &RecordBatch) -> PathBuf {
    let path = dir.join("rows.parquet");
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_compression(Compression::UNCOMPRESSED)
        .set_max_row_group_row_count(Some(batch.num_rows() + 1))
        .build();
    let mut writer = ArrowWriter::try_new(
        File::create(&path).unwrap(),
        batch.schema(),
        Some(properties),
    )
    .unwrap();
    writer.write(batch).unwrap();
    writer.close().unwrap();
    path
}

fn convert_csv(input: &Path) -> Result<PathBuf, iqleb_core::IqlebError> {
    let output = input.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    iqleb_core::convert(input, &output, &options, |_| {}).map(|_| output)
}

fn child_input() -> Option<PathBuf> {
    std::env::var(CHILD_ENV).ok().map(PathBuf::from)
}

fn in_capped_child(name: &str, input: &Path, budget_mb: &str) {
    let output = pinned_child(name)
        .env(CHILD_ENV, input)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
        .output()
        .unwrap();
    assert_passed(name, &output);
}

fn assert_refused_before_decoding(name: &str, row_length: usize, budget_mb: &str, headroom: u64) {
    if let Some(input) = child_input() {
        cap_address_space_above_overhead(headroom);
        let error = convert_csv(&input).expect_err("the file is refused");
        assert_eq!(error.kind(), "needs-memory", "{error}");
        assert!(error.to_string().contains("Parquet list row"), "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &list_rows(7, &[row_length]));
    in_capped_child(name, &input, budget_mb);
}

#[test]
fn a_list_row_whose_charge_exceeds_the_budget_is_refused_before_decoding() {
    assert_refused_before_decoding(
        "parquet_reader_row_charge::a_list_row_whose_charge_exceeds_the_budget_is_refused_before_decoding",
        5 * MIB,
        "128",
        300 * MIB as u64,
    );
}

#[test]
fn a_list_row_with_more_elements_than_one_cell_may_hold_is_refused_before_decoding() {
    assert_refused_before_decoding(
        "parquet_reader_row_charge::a_list_row_with_more_elements_than_one_cell_may_hold_is_refused_before_decoding",
        9 * MIB,
        "4096",
        1024 * MIB as u64,
    );
}

#[test]
fn many_short_list_rows_convert_within_the_same_headroom() {
    const NAME: &str =
        "parquet_reader_row_charge::many_short_list_rows_convert_within_the_same_headroom";
    if let Some(input) = child_input() {
        cap_address_space_above_overhead(110 * MIB as u64);
        let output = convert_csv(&input).expect("the file converts");
        assert_eq!(
            BufReader::new(File::open(output).unwrap())
                .lines()
                .map(Result::unwrap)
                .count()
                - 1,
            1_000_000
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &list_rows(11, &vec![8; 1_000_000]));
    in_capped_child(NAME, &input, "128");
}
