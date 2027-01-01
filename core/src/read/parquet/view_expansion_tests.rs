use super::normalize::{normalize_batch, Normalize};
use super::views::{check_expansion, limit_for};
use crate::IqlebError;
use arrow::array::{Array, ArrayRef, Int64Array, ListViewArray, RecordBatch, StructArray};
use arrow::buffer::{NullBuffer, ScalarBuffer};
use arrow::datatypes::{DataType, Field, Schema};
use std::path::Path;
use std::sync::Arc;

fn view(offsets: Vec<i32>, sizes: Vec<i32>, values: usize) -> ArrayRef {
    Arc::new(ListViewArray::new(
        Arc::new(Field::new("item", DataType::Int64, true)),
        ScalarBuffer::from(offsets),
        ScalarBuffer::from(sizes),
        Arc::new(Int64Array::from(vec![7; values])),
        None,
    ))
}

fn shared() -> ArrayRef {
    view(vec![0, 0], vec![4, 4], 4)
}

fn cast_to_list(column: ArrayRef) -> Result<RecordBatch, IqlebError> {
    let target = DataType::List(Arc::new(Field::new("item", column_item(&column), true)));
    let schema = Arc::new(Schema::new(vec![Field::new("v", target.clone(), true)]));
    let batch = RecordBatch::try_from_iter(vec![("v", column)]).unwrap();
    normalize_batch(
        Path::new("views.parquet"),
        &schema,
        &[Normalize::Cast(target)],
        false,
        batch,
    )
}

fn refused(result: Result<(), IqlebError>) -> bool {
    matches!(result, Err(IqlebError::NeedsMemory { .. }))
}

#[test]
fn the_expansion_is_refused_above_the_limit_and_allowed_at_it() {
    let path = Path::new("views.parquet");
    let column = shared();
    assert!(!refused(check_expansion(path, &[("v", &column)], 144)));
    assert!(refused(check_expansion(path, &[("v", &column)], 143)));
}

#[test]
fn the_charge_names_the_largest_view_column() {
    let path = Path::new("views.parquet");
    let small = view(vec![0], vec![1], 1);
    let large = shared();
    let error = check_expansion(path, &[("small", &small), ("large", &large)], 0).unwrap_err();
    assert!(error.to_string().contains("'large'"), "{error}");
}

#[test]
fn slots_that_share_a_huge_range_are_refused_before_the_cast() {
    let slots = 2000;
    let column = view(vec![0; slots], vec![1_000_000; slots], 1_000_000);
    let error = cast_to_list(column).unwrap_err();
    assert!(matches!(error, IqlebError::NeedsMemory { .. }), "{error}");
}

#[test]
fn a_view_of_structs_whose_required_child_is_null_under_a_null_struct_casts_to_a_list() {
    let x = Arc::new(Field::new("x", DataType::Int64, false));
    let structs: ArrayRef = Arc::new(StructArray::new(
        vec![x].into(),
        vec![Arc::new(Int64Array::from(vec![Some(1), None])) as ArrayRef],
        Some(NullBuffer::from(vec![true, false])),
    ));
    let field = Arc::new(Field::new("item", structs.data_type().clone(), true));
    let column: ArrayRef = Arc::new(ListViewArray::new(
        field,
        ScalarBuffer::from(vec![0_i32]),
        ScalarBuffer::from(vec![2_i32]),
        structs,
        None,
    ));
    let out = cast_to_list(column);
    assert!(out.is_ok(), "{out:?}");
}

fn column_item(column: &ArrayRef) -> DataType {
    let DataType::ListView(field) = column.data_type() else {
        panic!("not a view");
    };
    field.data_type().clone()
}

#[test]
fn the_expansion_limit_is_an_eighth_of_the_share_between_the_floor_and_the_ceiling() {
    let floor = crate::convert::admission::MAX_BATCH_BYTES;
    let ceiling = 1024 * crate::convert::admission::MIB;
    assert_eq!(limit_for(0), floor);
    assert_eq!(limit_for(8 * floor), floor);
    assert_eq!(limit_for(16 * floor), 2 * floor);
    assert_eq!(limit_for(8 * ceiling), ceiling);
    assert_eq!(limit_for(usize::MAX), ceiling);
}

#[test]
fn a_view_over_an_empty_child_casts_to_a_list() {
    let empty = view(vec![0, 0], vec![0, 0], 0);
    cast_to_list(empty).unwrap();
}

#[test]
fn the_refusal_reports_the_expansion_and_the_limit_in_whole_mebibytes() {
    let slots = 164;
    let view = view(vec![0; slots], vec![1000; slots], 1000);
    let limit = 2 * 1024 * 1024;
    let error = check_expansion(Path::new("views.parquet"), &[("v", &view)], limit).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("expand to 3 MiB together"), "{message}");
    assert!(message.contains("above the 2 MiB that"), "{message}");
}
