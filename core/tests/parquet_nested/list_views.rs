use super::support::*;
use crate::common::arrow_fixtures::{item, view_of};
use arrow::array::{
    Array, ArrayRef, Decimal128Array, Int64Array, LargeListArray, LargeListViewArray, ListArray,
    ListViewArray, RecordBatch, StringArray, StructArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer, ScalarBuffer};
use arrow::datatypes::{DataType, Field};
use iqleb_core::{inspect, OutputFormat, UiType};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::path::Path;
use std::sync::Arc;

fn validity() -> Option<NullBuffer> {
    Some(NullBuffer::from(vec![true, true, false, true]))
}

fn view_columns() -> Vec<(&'static str, ArrayRef)> {
    let ints: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3]));
    let texts: ArrayRef = Arc::new(StringArray::from(vec!["a", "b", "c"]));
    let list_view = ListViewArray::new(
        item(DataType::Int64),
        ScalarBuffer::from(vec![0_i32, 2, 0, 2]),
        ScalarBuffer::from(vec![2_i32, 0, 0, 1]),
        ints,
        validity(),
    );
    let large = LargeListViewArray::new(
        item(DataType::Utf8),
        ScalarBuffer::from(vec![0_i64, 2, 0, 2]),
        ScalarBuffer::from(vec![2_i64, 0, 0, 1]),
        texts,
        validity(),
    );
    vec![
        ("lv", Arc::new(list_view) as ArrayRef),
        ("llv", Arc::new(large) as ArrayRef),
    ]
}

fn list_columns() -> Vec<(&'static str, ArrayRef)> {
    let list = ListArray::new(
        item(DataType::Int64),
        OffsetBuffer::from_lengths([2, 0, 0, 1]),
        Arc::new(Int64Array::from(vec![1, 2, 3])),
        validity(),
    );
    let large = LargeListArray::new(
        item(DataType::Utf8),
        OffsetBuffer::from_lengths([2, 0, 0, 1]),
        Arc::new(StringArray::from(vec!["a", "b", "c"])),
        validity(),
    );
    vec![
        ("lv", Arc::new(list) as ArrayRef),
        ("llv", Arc::new(large) as ArrayRef),
    ]
}

fn parquet_batch(path: &Path) -> RecordBatch {
    ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap())
        .unwrap()
        .build()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
}

#[test]
fn list_view_columns_inspect_as_nested() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("views.parquet");
    write_parquet(&path, view_columns());
    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type, UiType::Nested);
    assert_eq!(info.columns[1].ui_type, UiType::Nested);
}

#[test]
fn list_view_columns_convert_to_the_parquet_of_the_same_lists() {
    let dir = tempfile::tempdir().unwrap();
    let views = dir.path().join("views.parquet");
    let lists = dir.path().join("lists.parquet");
    write_parquet(&views, view_columns());
    write_parquet(&lists, list_columns());
    let from_views = dir.path().join("from_views");
    let from_lists = dir.path().join("from_lists");
    std::fs::create_dir(&from_views).unwrap();
    std::fs::create_dir(&from_lists).unwrap();
    std::fs::copy(&views, from_views.join("in.parquet")).unwrap();
    std::fs::copy(&lists, from_lists.join("in.parquet")).unwrap();
    let from_views = parquet_batch(&converted(
        &from_views.join("in.parquet"),
        OutputFormat::Parquet,
    ));
    let from_lists = parquet_batch(&converted(
        &from_lists.join("in.parquet"),
        OutputFormat::Parquet,
    ));
    assert_eq!(from_views.schema(), from_lists.schema());
    assert_eq!(from_views, from_lists);
}

#[test]
fn list_view_columns_convert_to_every_text_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("views.parquet");
    write_parquet(&path, view_columns());
    for to in [OutputFormat::Csv, OutputFormat::Jsonl] {
        let output = converted(&path, to);
        assert_eq!(
            rendered_cells(&output, "lv"),
            owned(&[Some("[1,2]"), Some("[]"), None, Some("[3]")]),
            "{}",
            to.extension()
        );
        assert_eq!(
            rendered_cells(&output, "llv"),
            owned(&[Some("[\"a\",\"b\"]"), Some("[]"), None, Some("[\"c\"]")]),
            "{}",
            to.extension()
        );
    }
    converted(&path, OutputFormat::Xlsx);
}

#[test]
fn a_list_view_inside_a_struct_converts_as_a_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("struct.parquet");
    let (_, view) = view_columns().remove(0);
    let field = Arc::new(Field::new("inner", view.data_type().clone(), true));
    let wrapped = StructArray::from(vec![(field, view)]);
    write_parquet(&path, vec![("s", Arc::new(wrapped) as ArrayRef)]);
    let batch = parquet_batch(&converted(&path, OutputFormat::Parquet));
    let DataType::Struct(fields) = batch.column(0).data_type() else {
        panic!("not a struct");
    };
    assert!(matches!(fields[0].data_type(), DataType::List(_)));
}

#[test]
fn a_list_view_of_decimals_keeps_the_json_text_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("decimals.parquet");
    let values = Decimal128Array::from(vec![150, 275])
        .with_precision_and_scale(10, 2)
        .unwrap();
    let view = ListViewArray::new(
        item(values.data_type().clone()),
        ScalarBuffer::from(vec![0_i32, 1]),
        ScalarBuffer::from(vec![2_i32, 1]),
        Arc::new(values),
        None,
    );
    write_parquet(&path, vec![("d", Arc::new(view) as ArrayRef)]);
    assert_eq!(
        inspect(&path, None).unwrap().columns[0].ui_type,
        UiType::String
    );
    assert_eq!(
        rendered_cells(&converted(&path, OutputFormat::Jsonl), "d"),
        owned(&[Some("[1.50,2.75]"), Some("[2.75]")])
    );
}

fn notes_of(column: ArrayRef) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noted.parquet");
    write_parquet(&path, vec![("v", column)]);
    inspect(&path, None).unwrap().notes
}

#[test]
fn a_view_of_floats_names_the_widened_leaves_and_a_view_of_decimals_names_the_fallback() {
    let floats: ArrayRef = Arc::new(arrow::array::Float32Array::from(vec![0.5, 1.5]));
    assert_eq!(
        notes_of(view_of(floats)),
        ["Changed column types: v nested leaves float32 -> float64"]
    );
    let decimals: ArrayRef = Arc::new(
        Decimal128Array::from(vec![150, 275])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    );
    assert_eq!(
        notes_of(view_of(decimals)),
        ["Changed column types: v nested -> JSON text (list view, decimal128(10, 2))"]
    );
    let ints: ArrayRef = Arc::new(Int64Array::from(vec![1, 2]));
    assert!(notes_of(view_of(ints)).is_empty());
}

fn view_of_required_structs_under_a_null_element() -> ArrayRef {
    let g = Arc::new(Field::new("g", DataType::Int32, false));
    let h_field = Arc::new(Field::new(
        "h",
        DataType::Struct(vec![g.clone()].into()),
        false,
    ));
    let h = StructArray::new(
        vec![g].into(),
        vec![Arc::new(arrow::array::Int32Array::from(vec![5, 6])) as ArrayRef],
        None,
    );
    let element_type = DataType::Struct(vec![h_field.clone()].into());
    let element = Arc::new(StructArray::new(
        vec![h_field].into(),
        vec![Arc::new(h) as ArrayRef],
        Some(NullBuffer::from(vec![true, false])),
    )) as ArrayRef;
    Arc::new(ListViewArray::new(
        item(element_type),
        ScalarBuffer::from(vec![0_i32, 0, 0]),
        ScalarBuffer::from(vec![2_i32, 0, 1]),
        element,
        Some(NullBuffer::from(vec![true, false, true])),
    ))
}

#[test]
fn a_view_of_required_structs_under_a_null_element_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("required.parquet");
    write_parquet(
        &path,
        vec![("c", view_of_required_structs_under_a_null_element())],
    );
    let rows: Vec<serde_json::Value> =
        std::fs::read_to_string(converted(&path, OutputFormat::Jsonl))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
    let first = serde_json::json!({"h": {"g": 5}});
    assert_eq!(rows[0]["c"], serde_json::json!([first, null]));
    assert_eq!(rows[1]["c"], serde_json::Value::Null);
    assert_eq!(rows[2]["c"], serde_json::json!([first]));
    converted(&path, OutputFormat::Parquet);
    converted(&path, OutputFormat::Arrow);
}
