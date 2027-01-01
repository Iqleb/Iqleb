#![cfg(target_os = "linux")]

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common::address_space::cap_address_space_above_current;
use crate::common::capped_child::{assert_passed, pinned_child};
use arrow::array::{
    Array, ArrayRef, DictionaryArray, Int32Array, ListArray, MapArray, RecordBatch, StringArray,
    StructArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Fields, Int32Type, Schema};
use iqleb_core::{ConvertOptions, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;

const CHILD_ENV: &str = "IQLEB_NESTED_TEXT_CHARGE_CHILD";

const MIB: usize = 1024 * 1024;
const ROWS: usize = 3_000;
const WIDE: usize = 100 * 1024;
const TEXT: u64 = (ROWS * WIDE) as u64;
const HEADROOM: u64 = TEXT - TEXT / 8;

fn dictionary_column(rows: usize, value_len: usize) -> ArrayRef {
    let values: ArrayRef = Arc::new(StringArray::from(vec!["a".repeat(value_len)]));
    let keys = Int32Array::from(vec![0; rows]);
    Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values).unwrap())
}

fn in_struct(rows: usize, value_len: usize) -> RecordBatch {
    let inner = dictionary_column(rows, value_len);
    let field = Field::new("x", inner.data_type().clone(), false);
    let column = StructArray::new(Fields::from(vec![field]), vec![inner], None);
    let schema = Schema::new(vec![Field::new("c", column.data_type().clone(), false)]);
    RecordBatch::try_new(Arc::new(schema), vec![Arc::new(column)]).unwrap()
}

fn in_list(rows: usize, value_len: usize) -> RecordBatch {
    let inner = dictionary_column(rows, value_len);
    let field = Arc::new(Field::new("item", inner.data_type().clone(), false));
    let offsets = OffsetBuffer::from_lengths(vec![1; rows]);
    let column = ListArray::new(field, offsets, inner, None);
    let schema = Schema::new(vec![Field::new("c", column.data_type().clone(), false)]);
    RecordBatch::try_new(Arc::new(schema), vec![Arc::new(column)]).unwrap()
}

fn parquet_file(dir: &Path, batch: &RecordBatch) -> PathBuf {
    let path = dir.join("nested.parquet");
    let props = WriterProperties::builder()
        .set_dictionary_enabled(true)
        .set_compression(parquet::basic::Compression::ZSTD(Default::default()))
        .set_max_row_group_row_count(Some(batch.num_rows() + 1))
        .build();
    let mut writer =
        ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), Some(props)).unwrap();
    writer.write(batch).unwrap();
    writer.close().unwrap();
    path
}

fn convert_to(
    input: &Path,
    to: OutputFormat,
    extension: &str,
) -> Result<PathBuf, iqleb_core::IqlebError> {
    let output = input.with_extension(extension);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    iqleb_core::convert(input, &output, &options, |_| {}).map(|_| output)
}

fn convert_parquet(input: &Path) -> Result<PathBuf, iqleb_core::IqlebError> {
    convert_to(input, OutputFormat::Parquet, "out.parquet")
}

fn convert_csv(input: &Path) -> Result<PathBuf, iqleb_core::IqlebError> {
    convert_to(input, OutputFormat::Csv, "csv")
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

fn run_converts_within_headroom(
    name: &str,
    batch: RecordBatch,
    convert: fn(&Path) -> Result<PathBuf, iqleb_core::IqlebError>,
    budget_mb: &str,
) {
    if let Some(input) = child_input() {
        cap_address_space_above_current(HEADROOM);
        let output = convert(&input).expect("the file converts within the headroom");
        let rows = if output.extension().is_some_and(|e| e == "csv") {
            BufReader::new(File::open(output).unwrap())
                .split(b'\n')
                .count()
                - 1
        } else {
            let reader =
                ParquetRecordBatchReaderBuilder::try_new(File::open(output).unwrap()).unwrap();
            reader.metadata().file_metadata().num_rows() as usize
        };
        assert_eq!(rows, ROWS);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &batch);
    in_capped_child(name, &input, budget_mb);
}

#[test]
fn nested_text_in_a_struct_converts_in_bounded_batches() {
    run_converts_within_headroom(
        "parquet_nested_text_charge::nested_text_in_a_struct_converts_in_bounded_batches",
        in_struct(ROWS, WIDE),
        convert_csv,
        "160",
    );
}

#[test]
fn nested_text_in_a_list_converts_in_bounded_batches() {
    run_converts_within_headroom(
        "parquet_nested_text_charge::nested_text_in_a_list_converts_in_bounded_batches",
        in_list(ROWS, WIDE),
        convert_parquet,
        "320",
    );
}

#[test]
fn nested_text_wider_than_a_batch_may_hold_is_refused_before_decoding() {
    const NAME: &str = "parquet_nested_text_charge::nested_text_wider_than_a_batch_may_hold_is_refused_before_decoding";
    if let Some(input) = child_input() {
        cap_address_space_above_current(HEADROOM);
        let error = convert_parquet(&input).expect_err("the file is refused");
        assert_eq!(error.kind(), "needs-memory", "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &in_struct(2, 90 * MIB));
    in_capped_child(NAME, &input, "160");
}

fn in_map(rows: usize) -> RecordBatch {
    let keys: ArrayRef = Arc::new(StringArray::from(
        (0..rows).map(|row| format!("k{row}")).collect::<Vec<_>>(),
    ));
    let values: ArrayRef = Arc::new(StringArray::from(
        (0..rows)
            .map(|row| format!("v{}", row % 3))
            .collect::<Vec<_>>(),
    ));
    let entry_fields = Fields::from(vec![
        Field::new("key", DataType::Utf8, false),
        Field::new("value", DataType::Utf8, true),
    ]);
    let entries = StructArray::new(entry_fields.clone(), vec![keys, values], None);
    let entries_field = Arc::new(Field::new("entries", DataType::Struct(entry_fields), false));
    let offsets = OffsetBuffer::from_lengths(vec![1; rows]);
    let column = MapArray::new(entries_field, offsets, entries, None, false);
    let schema = Schema::new(vec![Field::new("c", column.data_type().clone(), false)]);
    RecordBatch::try_new(Arc::new(schema), vec![Arc::new(column)]).unwrap()
}

fn read_back(path: &Path) -> Vec<RecordBatch> {
    ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap())
        .unwrap()
        .build()
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn nested_text_reads_back_as_plain_text_in_every_container() {
    let dir = tempfile::tempdir().unwrap();
    for (name, batch) in [
        ("struct", in_struct(40, 8)),
        ("list", in_list(40, 8)),
        ("map", in_map(40)),
    ] {
        let sub = dir.path().join(name);
        std::fs::create_dir(&sub).unwrap();
        let input = parquet_file(&sub, &batch);
        let output = convert_parquet(&input).unwrap();
        let original = read_back(&input);
        let converted = read_back(&output);
        let rows =
            |batches: &[RecordBatch]| batches.iter().map(RecordBatch::num_rows).sum::<usize>();
        assert_eq!(rows(&original), rows(&converted), "{name}");
        let plain = |batches: &[RecordBatch]| format!("{:?}", batches[0].column(0).data_type());
        assert!(!plain(&converted).contains("Dictionary"), "{name}");
        let text = |batches: &[RecordBatch]| {
            arrow::util::display::array_value_to_string(batches[0].column(0), 7).unwrap()
        };
        assert_eq!(text(&original), text(&converted), "{name}");
    }
}
