#![cfg(target_os = "linux")]

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common::capped_child::{assert_passed, cap_address_space_above_overhead, pinned_child};
use arrow::array::{
    Array, ArrayRef, DictionaryArray, Int32Array, LargeListBuilder, LargeStringBuilder,
    ListBuilder, MapBuilder, RecordBatch, StringArray, StringBuilder, StructArray,
};
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{ConvertOptions, OutputFormat};
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;

const CHILD_ENV: &str = "IQLEB_DICTIONARY_EXPANSION_CHILD";
const BUDGET_MB: &str = "160";
const MIB: usize = 1024 * 1024;

fn dictionary_column_with_one_value(rows: usize, value_len: usize) -> RecordBatch {
    let values: ArrayRef = Arc::new(StringArray::from(vec!["a".repeat(value_len)]));
    let keys = Int32Array::from(vec![0; rows]);
    let column = DictionaryArray::<Int32Type>::try_new(keys, values).unwrap();
    let schema = Schema::new(vec![Field::new("c", column.data_type().clone(), false)]);
    RecordBatch::try_new(Arc::new(schema), vec![Arc::new(column)]).unwrap()
}

fn parquet_file(dir: &Path, batch: &RecordBatch) -> PathBuf {
    let path = dir.join("dictionary.parquet");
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

fn arrow_file(dir: &Path, batch: &RecordBatch) -> PathBuf {
    let path = dir.join("dictionary.arrow");
    let mut writer = FileWriter::try_new(File::create(&path).unwrap(), &batch.schema()).unwrap();
    writer.write(batch).unwrap();
    writer.finish().unwrap();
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

fn in_capped_child(name: &str, input: &Path) {
    if std::env::var(CHILD_ENV).is_ok() {
        return;
    }
    let output = pinned_child(name)
        .env(CHILD_ENV, input)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
        .output()
        .unwrap();
    assert_passed(name, &output);
}

fn child_input() -> Option<PathBuf> {
    std::env::var(CHILD_ENV).ok().map(PathBuf::from)
}

fn run_converts_within_headroom(name: &str, make: impl Fn(&Path) -> PathBuf, rows: usize) {
    if let Some(input) = child_input() {
        cap_address_space_above_overhead(HEADROOM);
        let output = convert_csv(&input).expect("the file converts within the headroom");
        let lines = BufReader::new(File::open(output).unwrap())
            .lines()
            .map(Result::unwrap)
            .count();
        assert_eq!(lines, rows + 1);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = make(dir.path());
    in_capped_child(name, &input);
}

fn run_refused_within_headroom(name: &str, make: impl Fn(&Path) -> PathBuf, kind: &str) {
    if let Some(input) = child_input() {
        cap_address_space_above_overhead(HEADROOM);
        let error = convert_csv(&input).expect_err("the file is refused");
        assert_eq!(error.kind(), kind, "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = make(dir.path());
    in_capped_child(name, &input);
}

const ROWS: usize = 3_000;
const WIDE: usize = 100 * 1024;
const TEXT: u64 = (ROWS * WIDE) as u64;
const HEADROOM: u64 = TEXT - TEXT / 8;

#[test]
fn a_parquet_dictionary_with_one_wide_value_converts_in_bounded_batches() {
    run_converts_within_headroom(
        "columnar_dictionary_expansion::a_parquet_dictionary_with_one_wide_value_converts_in_bounded_batches",
        |dir| parquet_file(dir, &dictionary_column_with_one_value(ROWS, WIDE)),
        ROWS,
    );
}

#[test]
fn an_arrow_dictionary_with_one_wide_value_converts_in_bounded_batches() {
    run_converts_within_headroom(
        "columnar_dictionary_expansion::an_arrow_dictionary_with_one_wide_value_converts_in_bounded_batches",
        |dir| arrow_file(dir, &dictionary_column_with_one_value(ROWS, WIDE)),
        ROWS,
    );
}

#[test]
fn a_parquet_dictionary_value_wider_than_a_batch_may_hold_is_refused_before_decoding() {
    run_refused_within_headroom(
        "columnar_dictionary_expansion::a_parquet_dictionary_value_wider_than_a_batch_may_hold_is_refused_before_decoding",
        |dir| parquet_file(dir, &dictionary_column_with_one_value(2, 90 * MIB)),
        "needs-memory",
    );
}

#[test]
fn an_arrow_dictionary_value_wider_than_a_batch_may_hold_is_refused_before_decoding() {
    run_refused_within_headroom(
        "columnar_dictionary_expansion::an_arrow_dictionary_value_wider_than_a_batch_may_hold_is_refused_before_decoding",
        |dir| arrow_file(dir, &dictionary_column_with_one_value(2, 90 * MIB)),
        "needs-memory",
    );
}

fn several_wide_dictionary_columns(rows: usize, width: usize, columns: usize) -> RecordBatch {
    let fields: Vec<Field> = (0..columns)
        .map(|index| {
            Field::new(
                format!("c{index}"),
                DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8)),
                false,
            )
        })
        .collect();
    let arrays: Vec<ArrayRef> = (0..columns)
        .map(|index| {
            let values: ArrayRef = Arc::new(StringArray::from(
                (0..50)
                    .map(|value| format!("{index}{value:04}{}", "x".repeat(width)))
                    .collect::<Vec<_>>(),
            ));
            let keys = Int32Array::from((0..rows).map(|row| (row % 50) as i32).collect::<Vec<_>>());
            Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values).unwrap()) as ArrayRef
        })
        .collect();
    RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays).unwrap()
}

fn convert_parquet(input: &Path) -> Result<PathBuf, iqleb_core::IqlebError> {
    let output = input.with_extension("out.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    iqleb_core::convert(input, &output, &options, |_| {}).map(|_| output)
}

#[test]
fn several_wide_dictionary_columns_convert_where_a_single_decode_always_did() {
    const NAME: &str = "columnar_dictionary_expansion::several_wide_dictionary_columns_convert_where_a_single_decode_always_did";
    if let Some(input) = child_input() {
        let output = convert_parquet(&input).expect("the file converts at this budget");
        let rows = parquet::file::reader::SerializedFileReader::new(File::open(output).unwrap())
            .map(|reader| {
                use parquet::file::reader::FileReader;
                reader.metadata().file_metadata().num_rows()
            })
            .unwrap();
        assert_eq!(rows, 8_193);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(
        dir.path(),
        &several_wide_dictionary_columns(8_193, 4_090, 3),
    );
    let output = pinned_child(NAME)
        .env(CHILD_ENV, &input)
        .env("IQLEB_MEMORY_BUDGET_MB", "350")
        .output()
        .unwrap();
    assert_passed(NAME, &output);
}

fn flat_wide_values(rows: usize, width: usize, distinct: usize) -> RecordBatch {
    let values: Vec<String> = (0..distinct)
        .map(|value| format!("{value:05}{}", "x".repeat(width - 5)))
        .collect();
    let column: ArrayRef = Arc::new(StringArray::from(
        (0..rows)
            .map(|row| values[row % distinct].as_str())
            .collect::<Vec<_>>(),
    ));
    let schema = Schema::new(vec![Field::new("c", DataType::Utf8, false)]);
    RecordBatch::try_new(Arc::new(schema), vec![column]).unwrap()
}

fn run_parquet_child(name: &str, input: &Path, budget_mb: &str) {
    let output = pinned_child(name)
        .env(CHILD_ENV, input)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
        .output()
        .unwrap();
    assert_passed(name, &output);
}

#[test]
fn many_rows_of_a_wide_value_convert_to_parquet_where_the_writer_limit_is_below_one_batch() {
    const NAME: &str =
        "columnar_dictionary_expansion::many_rows_of_a_wide_value_convert_to_parquet_where_the_writer_limit_is_below_one_batch";
    if let Some(input) = child_input() {
        let output = convert_parquet(&input).expect("the file converts at this budget");
        use parquet::file::reader::FileReader;
        let reader =
            parquet::file::reader::SerializedFileReader::new(File::open(output).unwrap()).unwrap();
        assert_eq!(reader.metadata().file_metadata().num_rows(), 1_000);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &flat_wide_values(1_000, 64 * 1024, 100));
    run_parquet_child(NAME, &input, "512");
}

#[test]
fn one_value_wider_than_the_writer_limit_is_refused_naming_its_size_when_writing_parquet() {
    const NAME: &str =
        "columnar_dictionary_expansion::one_value_wider_than_the_writer_limit_is_refused_naming_its_size_when_writing_parquet";
    if let Some(input) = child_input() {
        let error = convert_parquet(&input).expect_err("the file is refused");
        assert_eq!(error.kind(), "needs-memory", "{error}");
        assert!(error.to_string().contains("MiB"), "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &flat_wide_values(2, 90 * MIB, 1));
    run_parquet_child(NAME, &input, "512");
}

fn nested_wide_values(rows: usize, width: usize) -> RecordBatch {
    let text = |row: usize| match row {
        0 => "w".repeat(width),
        _ => format!("v{row}"),
    };
    let inner: ArrayRef = Arc::new(StringArray::from((0..rows).map(text).collect::<Vec<_>>()));
    let record = StructArray::from(vec![(
        Arc::new(Field::new("s", DataType::Utf8, false)),
        inner,
    )]);
    let mut list = ListBuilder::new(StringBuilder::new());
    let mut large_list = LargeListBuilder::new(LargeStringBuilder::new());
    let mut map = MapBuilder::new(None, StringBuilder::new(), StringBuilder::new());
    for row in 0..rows {
        list.values().append_value(text(row));
        list.append(true);
        large_list.values().append_value(text(row));
        large_list.append(true);
        map.keys().append_value("k");
        map.values().append_value(text(row));
        map.append(true).unwrap();
    }
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("record", Arc::new(record)),
        ("list", Arc::new(list.finish())),
        ("large_list", Arc::new(large_list.finish())),
        ("map", Arc::new(map.finish())),
    ];
    RecordBatch::try_from_iter(columns).unwrap()
}

#[test]
fn wide_text_inside_nested_columns_converts_to_plain_values() {
    const NAME: &str =
        "columnar_dictionary_expansion::wide_text_inside_nested_columns_converts_to_plain_values";
    const WIDTH: usize = 20 * 1024;
    if let Some(input) = child_input() {
        let output = convert_csv(&input).expect("the file converts at this budget");
        let csv = std::fs::read_to_string(output).unwrap();
        assert_eq!(csv.matches(&"w".repeat(WIDTH)).count(), 4);
        assert_eq!(csv.matches("v99").count(), 4);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_file(dir.path(), &nested_wide_values(100, WIDTH));
    run_parquet_child(NAME, &input, BUDGET_MB);
}

fn lists_repeating_one_wide_value(rows: usize, items: usize, large: bool) -> RecordBatch {
    let value = "a".repeat(WIDE);
    let mut list = ListBuilder::new(StringBuilder::new());
    let mut large_list = LargeListBuilder::new(StringBuilder::new());
    for _ in 0..rows {
        for _ in 0..items {
            if large {
                large_list.values().append_value(&value);
            } else {
                list.values().append_value(&value);
            }
        }
        list.append(true);
        large_list.append(true);
    }
    let column: ArrayRef = if large {
        Arc::new(large_list.finish())
    } else {
        Arc::new(list.finish())
    };
    RecordBatch::try_from_iter([("c", column)]).unwrap()
}

#[test]
fn a_list_repeating_one_wide_value_converts_in_bounded_batches() {
    run_converts_within_headroom(
        "columnar_dictionary_expansion::a_list_repeating_one_wide_value_converts_in_bounded_batches",
        |dir| parquet_file(dir, &lists_repeating_one_wide_value(512, 16, false)),
        512,
    );
}

#[test]
fn a_large_list_repeating_one_wide_value_converts_in_bounded_batches() {
    run_converts_within_headroom(
        "columnar_dictionary_expansion::a_large_list_repeating_one_wide_value_converts_in_bounded_batches",
        |dir| parquet_file(dir, &lists_repeating_one_wide_value(512, 16, true)),
        512,
    );
}
