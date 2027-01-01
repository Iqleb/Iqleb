use crate::common;
use crate::common::arrow_fixtures::{item, parquet_batch, view_of};
use crate::common::ipc_file::ipc_file;
use arrow::array::{
    Array, ArrayRef, Decimal128Array, Int64Array, LargeListArray, LargeListViewArray, ListArray,
    ListViewArray, RecordBatch, StringArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer, ScalarBuffer};
use arrow::datatypes::DataType;
use common::{convert_to, inspect};
use iqleb_core::{OutputFormat, UiType};
use std::path::Path;
use std::sync::Arc;

fn write_arrow(path: &Path, batch: &RecordBatch) {
    std::fs::write(path, ipc_file(batch)).unwrap();
}

const OFFSETS: [i32; 6] = [4, 0, 2, 0, 0, 6];
const SIZES: [i32; 6] = [2, 3, 3, 0, 0, 2];
const VALID: [bool; 6] = [true, true, true, true, false, true];

fn validity() -> Option<NullBuffer> {
    Some(NullBuffer::from(VALID.to_vec()))
}

fn int_values() -> ArrayRef {
    Arc::new(Int64Array::from(vec![1, 2, 3, 4, 5, 6, 7, 8]))
}

fn text_values() -> ArrayRef {
    Arc::new(StringArray::from(vec!["a", "b", "c", "d"]))
}

fn list_view_batch() -> RecordBatch {
    let lv = ListViewArray::new(
        item(DataType::Int64),
        ScalarBuffer::from(OFFSETS.to_vec()),
        ScalarBuffer::from(SIZES.to_vec()),
        int_values(),
        validity(),
    );
    let llv = LargeListViewArray::new(
        item(DataType::Utf8),
        ScalarBuffer::from(vec![1_i64, 0, 0, 2, 0, 0]),
        ScalarBuffer::from(vec![2_i64, 1, 0, 2, 0, 0]),
        text_values(),
        validity(),
    );
    RecordBatch::try_from_iter(vec![
        ("lv", Arc::new(lv) as ArrayRef),
        ("llv", Arc::new(llv) as ArrayRef),
    ])
    .unwrap()
}

fn list_batch() -> RecordBatch {
    let lv = ListArray::new(
        item(DataType::Int64),
        OffsetBuffer::from_lengths([2, 3, 3, 0, 0, 2]),
        Arc::new(Int64Array::from(vec![5, 6, 1, 2, 3, 3, 4, 5, 7, 8])),
        validity(),
    );
    let llv = LargeListArray::new(
        item(DataType::Utf8),
        OffsetBuffer::from_lengths([2, 1, 0, 2, 0, 0]),
        Arc::new(StringArray::from(vec!["b", "c", "a", "c", "d"])),
        validity(),
    );
    RecordBatch::try_from_iter(vec![
        ("lv", Arc::new(lv) as ArrayRef),
        ("llv", Arc::new(llv) as ArrayRef),
    ])
    .unwrap()
}

#[test]
fn list_view_and_large_list_view_columns_inspect_as_nested() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("views.arrow");
    write_arrow(&path, &list_view_batch());
    let info = inspect(&path);
    assert_eq!(info.columns[0].ui_type, UiType::Nested);
    assert_eq!(info.columns[1].ui_type, UiType::Nested);
}

#[test]
fn list_view_columns_convert_to_the_parquet_of_the_same_lists() {
    let dir = tempfile::tempdir().unwrap();
    let views = dir.path().join("views.arrow");
    let lists = dir.path().join("lists.arrow");
    write_arrow(&views, &list_view_batch());
    write_arrow(&lists, &list_batch());
    let from_views = parquet_batch(&convert_to(&views, OutputFormat::Parquet));
    let from_lists = parquet_batch(&convert_to(&lists, OutputFormat::Parquet));
    assert_eq!(from_views.schema(), from_lists.schema());
    assert_eq!(from_views, from_lists);
}

#[test]
fn a_list_view_of_decimals_keeps_the_json_text_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("decimals.arrow");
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
    write_arrow(
        &path,
        &RecordBatch::try_from_iter(vec![("d", Arc::new(view) as ArrayRef)]).unwrap(),
    );
    assert_eq!(inspect(&path).columns[0].ui_type, UiType::String);
    let parquet = parquet_batch(&convert_to(&path, OutputFormat::Parquet));
    assert_eq!(parquet.column(0).data_type(), &DataType::Utf8);
}

fn notes_of(column: ArrayRef) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noted.arrow");
    write_arrow(
        &path,
        &RecordBatch::try_from_iter(vec![("v", column)]).unwrap(),
    );
    inspect(&path).notes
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
