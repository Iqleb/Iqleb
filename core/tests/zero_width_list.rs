use crate::common;

use arrow::array::{
    Array, ArrayRef, Date64Array, FixedSizeListArray, Float32Array, Int32Array, Int64Array,
    Int8Array, LargeListArray, ListArray, MapArray, RecordBatch, StringArray, StructArray,
    UInt64Array, UInt8Array,
};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use common::{convert_to, inspect, write_file};
use iqleb_core::{convert, verify_output, ConvertOptions, CsvOptions, IqlebError, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn zero_width(values: ArrayRef, rows: usize, null_row: Option<usize>) -> (Field, ArrayRef) {
    let item = Arc::new(Field::new("item", values.data_type().clone(), true));
    let nulls =
        null_row.map(|row| NullBuffer::from((0..rows).map(|i| i != row).collect::<Vec<_>>()));
    let list = FixedSizeListArray::try_new_with_length(item.clone(), 0, values, nulls, rows)
        .expect("zero-width list");
    (
        Field::new("v", DataType::FixedSizeList(item, 0), true),
        Arc::new(list),
    )
}

fn empty(data_type: DataType) -> ArrayRef {
    arrow::array::new_empty_array(&data_type)
}

fn write_arrow(dir: &Path, name: &str, fields: Vec<Field>, batches: Vec<Vec<ArrayRef>>) -> PathBuf {
    let schema = Arc::new(Schema::new(fields));
    let path = dir.join(name);
    let mut writer = FileWriter::try_new(std::fs::File::create(&path).unwrap(), &schema).unwrap();
    for columns in batches {
        writer
            .write(&RecordBatch::try_new(schema.clone(), columns).unwrap())
            .unwrap();
    }
    writer.finish().unwrap();
    path
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn element_types() -> Vec<(&'static str, ArrayRef)> {
    vec![
        ("int8", Arc::new(Int8Array::from(Vec::<i8>::new()))),
        ("int32", Arc::new(Int32Array::from(Vec::<i32>::new()))),
        ("int64", Arc::new(Int64Array::from(Vec::<i64>::new()))),
        ("uint8", Arc::new(UInt8Array::from(Vec::<u8>::new()))),
        ("uint64", Arc::new(UInt64Array::from(Vec::<u64>::new()))),
        ("float32", Arc::new(Float32Array::from(Vec::<f32>::new()))),
        ("date64", Arc::new(Date64Array::from(Vec::<i64>::new()))),
        ("utf8", Arc::new(StringArray::from(Vec::<&str>::new()))),
    ]
}

fn assert_three_empty_lists(path: &Path) {
    assert_eq!(inspect(path).row_count, Some(3), "{path:?}");
    assert_eq!(inspect(path).stats_scope.rows, 3, "{path:?}");
    let jsonl = convert_to(path, OutputFormat::Jsonl);
    assert_eq!(lines(&jsonl), vec![r#"{"v":[]}"#; 3], "{path:?}");
    for to in [
        OutputFormat::Csv,
        OutputFormat::Json,
        OutputFormat::Parquet,
        OutputFormat::Xlsx,
    ] {
        assert_eq!(
            inspect(&convert_to(path, to)).row_count,
            Some(3),
            "{path:?} {to:?}"
        );
    }
    let parquet = convert_to(path, OutputFormat::Parquet);
    assert_eq!(
        inspect(&convert_to(&parquet, OutputFormat::Arrow)).row_count,
        Some(3)
    );
}

#[test]
fn a_zero_width_list_keeps_its_rows_for_every_element_type() {
    let dir = tempfile::tempdir().unwrap();
    for (name, values) in element_types() {
        let (field, column) = zero_width(values, 3, None);
        let path = write_arrow(
            dir.path(),
            &format!("{name}.arrow"),
            vec![field],
            vec![vec![column]],
        );
        assert_three_empty_lists(&path);
    }
}

#[test]
fn a_zero_width_list_keeps_null_rows_null() {
    let dir = tempfile::tempdir().unwrap();
    for (name, values) in element_types() {
        let (field, column) = zero_width(values, 3, Some(1));
        let path = write_arrow(
            dir.path(),
            &format!("{name}.arrow"),
            vec![field],
            vec![vec![column]],
        );
        let jsonl = convert_to(&path, OutputFormat::Jsonl);
        assert_eq!(
            lines(&jsonl),
            vec![r#"{"v":[]}"#, r#"{"v":null}"#, r#"{"v":[]}"#],
            "{name}"
        );
    }
}

#[test]
fn a_zero_width_list_beside_another_column_keeps_that_column() {
    let dir = tempfile::tempdir().unwrap();
    for (name, values) in element_types() {
        let (field, column) = zero_width(values, 3, None);
        let keys: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3]));
        let path = write_arrow(
            dir.path(),
            &format!("{name}.arrow"),
            vec![Field::new("k", DataType::Int64, true), field],
            vec![vec![keys, column]],
        );
        let csv = convert_to(&path, OutputFormat::Csv);
        assert_eq!(lines(&csv), vec!["k,v", "1,[]", "2,[]", "3,[]"], "{name}");
    }
}

#[test]
fn a_zero_width_list_keeps_its_rows_across_batches() {
    let dir = tempfile::tempdir().unwrap();
    let batch = |rows| {
        let (_, column) = zero_width(empty(DataType::Int32), rows, None);
        let keys: ArrayRef = Arc::new(Int64Array::from(vec![7; rows]));
        vec![keys, column]
    };
    let (field, _) = zero_width(empty(DataType::Int32), 0, None);
    let path = write_arrow(
        dir.path(),
        "batches.arrow",
        vec![Field::new("k", DataType::Int64, true), field],
        vec![batch(2), batch(1), batch(4)],
    );
    assert_eq!(inspect(&path).row_count, Some(7));
    let csv = convert_to(&path, OutputFormat::Csv);
    assert_eq!(lines(&csv).len(), 8);
}

#[test]
fn a_zero_width_list_inside_a_struct_a_list_or_a_fixed_size_list_keeps_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (inner_field, inner) = zero_width(empty(DataType::Int32), 3, None);
    let inner_field = inner_field.with_name("a");
    let structure =
        StructArray::try_new(vec![inner_field.clone()].into(), vec![inner], None).unwrap();
    let path = write_arrow(
        dir.path(),
        "struct.arrow",
        vec![Field::new("s", structure.data_type().clone(), true)],
        vec![vec![Arc::new(structure)]],
    );
    assert_eq!(
        lines(&convert_to(&path, OutputFormat::Jsonl)),
        vec![r#"{"s":{"a":[]}}"#; 3]
    );

    let (_, values) = zero_width(empty(DataType::Int32), 3, None);
    let item = Arc::new(Field::new("item", values.data_type().clone(), true));
    let list = ListArray::try_new(
        item.clone(),
        OffsetBuffer::from_lengths([2, 0, 1]),
        values,
        None,
    )
    .unwrap();
    let path = write_arrow(
        dir.path(),
        "list.arrow",
        vec![Field::new("v", list.data_type().clone(), true)],
        vec![vec![Arc::new(list)]],
    );
    assert_eq!(
        lines(&convert_to(&path, OutputFormat::Jsonl)),
        vec![r#"{"v":[[],[]]}"#, r#"{"v":[]}"#, r#"{"v":[[]]}"#]
    );

    let (_, inner) = zero_width(empty(DataType::Int32), 4, None);
    let item = Arc::new(Field::new("item", inner.data_type().clone(), true));
    let outer = FixedSizeListArray::try_new(item.clone(), 2, inner, None).unwrap();
    let path = write_arrow(
        dir.path(),
        "fsl.arrow",
        vec![Field::new("v", outer.data_type().clone(), true)],
        vec![vec![Arc::new(outer)]],
    );
    assert_eq!(
        lines(&convert_to(&path, OutputFormat::Jsonl)),
        vec![r#"{"v":[[],[]]}"#; 2]
    );
}

#[test]
fn a_zero_width_list_inside_a_large_list_or_a_map_keeps_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (_, values) = zero_width(empty(DataType::Int32), 3, None);
    let item = Arc::new(Field::new("item", values.data_type().clone(), true));
    let large =
        LargeListArray::try_new(item, OffsetBuffer::from_lengths([2, 0, 1]), values, None).unwrap();
    let path = write_arrow(
        dir.path(),
        "large.arrow",
        vec![Field::new("v", large.data_type().clone(), true)],
        vec![vec![Arc::new(large)]],
    );
    assert_eq!(inspect(&path).row_count, Some(3));
    assert_eq!(
        lines(&convert_to(&path, OutputFormat::Jsonl)),
        vec![r#"{"v":[[],[]]}"#, r#"{"v":[]}"#, r#"{"v":[[]]}"#]
    );

    let (value_field, values) = zero_width(empty(DataType::Int32), 3, None);
    let keys: ArrayRef = Arc::new(StringArray::from(vec!["a", "b", "c"]));
    let entries = StructArray::try_new(
        vec![
            Field::new("keys", DataType::Utf8, false),
            value_field.with_name("values"),
        ]
        .into(),
        vec![keys, values],
        None,
    )
    .unwrap();
    let entries_field = Arc::new(Field::new("entries", entries.data_type().clone(), false));
    let map = MapArray::try_new(
        entries_field,
        OffsetBuffer::from_lengths([2, 0, 1]),
        entries,
        None,
        false,
    )
    .unwrap();
    let path = write_arrow(
        dir.path(),
        "map.arrow",
        vec![Field::new("m", map.data_type().clone(), true)],
        vec![vec![Arc::new(map)]],
    );
    assert_eq!(inspect(&path).row_count, Some(3));
    assert_eq!(
        lines(&convert_to(&path, OutputFormat::Jsonl)),
        vec![
            r#"{"m":{"a":[],"b":[]}}"#,
            r#"{"m":{}}"#,
            r#"{"m":{"c":[]}}"#
        ]
    );
    assert_eq!(lines(&convert_to(&path, OutputFormat::Csv)).len(), 4);
}

fn stage_fixture(dir: &Path, name: &str) -> PathBuf {
    let staged = dir.join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/zero-width-list")
            .join(name),
        &staged,
    )
    .expect("copy fixture");
    staged
}

#[test]
fn a_parquet_zero_width_list_is_refused_with_its_column_name() {
    let dir = tempfile::tempdir().unwrap();
    for (name, column) in [
        ("one_column.parquet", "v"),
        ("two_columns.parquet", "v"),
        ("struct_column.parquet", "s"),
    ] {
        let input = stage_fixture(dir.path(), name);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let error = convert(&input, &dir.path().join("out.csv"), &options, |_| {})
            .expect_err("a width-0 list in Parquet must be refused");
        let message = error.to_string();
        assert!(message.contains(&format!("column '{column}'")), "{message}");
        assert!(!message.contains("misaligned"), "{message}");
    }
}

#[test]
fn verify_compares_the_output_with_the_source_row_count() {
    let dir = tempfile::tempdir().unwrap();
    let (field, column) = zero_width(empty(DataType::Int32), 3, None);
    let input = write_arrow(dir.path(), "src.arrow", vec![field], vec![vec![column]]);
    let output = write_file(dir.path(), "out.csv", "v\n");
    let error = verify_output(
        &input,
        &output,
        OutputFormat::Csv,
        0,
        None,
        &CsvOptions::default(),
        &Default::default(),
    )
    .expect_err("an output with fewer rows than the source must not verify");
    match error {
        IqlebError::VerifyMismatch {
            expected_rows,
            actual_rows,
            ..
        } => assert_eq!((expected_rows, actual_rows), (3, 0)),
        other => panic!("{other:?}"),
    }
}
