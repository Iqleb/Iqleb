use super::views::check_plan_expansion;
use crate::read::guard::expanded_bytes;
use crate::IqlebError;
use arrow::array::{Array, ArrayRef, Int64Array, Int8Array, ListViewArray};
use arrow::buffer::ScalarBuffer;
use arrow::datatypes::{DataType, Field};
use std::path::Path;
use std::sync::Arc;

fn item(data_type: DataType) -> Arc<Field> {
    Arc::new(Field::new("item", data_type, true))
}

fn shared_view(slots: usize, values: ArrayRef) -> ArrayRef {
    let len = values.len() as i32;
    Arc::new(ListViewArray::new(
        item(values.data_type().clone()),
        ScalarBuffer::from(vec![0_i32; slots]),
        ScalarBuffer::from(vec![len; slots]),
        values,
        None,
    ))
}

fn expansion(array: &ArrayRef) -> Option<u128> {
    let mut seen = false;
    let bytes = expanded_bytes(array, 1, &mut seen);
    seen.then_some(bytes)
}

fn refusal(array: &ArrayRef, limit: usize) -> Result<(), IqlebError> {
    check_plan_expansion(Path::new("views.arrow"), &[("v", array)], &[], limit)
}

#[test]
fn the_charge_is_accepted_at_the_limit_and_refused_one_byte_below_it() {
    let view = shared_view(1000, Arc::new(Int64Array::from(vec![1_i64; 1000])));
    let bytes = expansion(&view).unwrap() as usize;
    refusal(&view, bytes).unwrap();
    let err = refusal(&view, bytes - 1).unwrap_err();
    assert_eq!(err.kind(), "needs-memory");
}

#[test]
fn the_refusal_suggests_a_budget_only_when_raising_it_can_help() {
    let small = shared_view(1000, Arc::new(Int64Array::from(vec![1_i64; 1000])));
    let message = refusal(&small, 1024).unwrap_err().to_string();
    assert!(
        message.contains("set IQLEB_MEMORY_BUDGET_MB to"),
        "{message}"
    );
    let huge = shared_view(100_000, Arc::new(Int8Array::from(vec![0_i8; 1_000_000])));
    let message = refusal(&huge, 1024).unwrap_err().to_string();
    assert!(!message.contains("set IQLEB_MEMORY_BUDGET_MB"), "{message}");
}

fn shared_range_column(slots: usize) -> ArrayRef {
    shared_view(slots, Arc::new(Int8Array::from(vec![0_i8; 100_000])))
}

fn together(columns: usize, limit: usize) -> Result<(), IqlebError> {
    let column = shared_range_column(38);
    let named: Vec<(String, &ArrayRef)> =
        (0..columns).map(|i| (format!("c{i}"), &column)).collect();
    let refs: Vec<(&str, &ArrayRef)> = named.iter().map(|(n, a)| (n.as_str(), *a)).collect();
    check_plan_expansion(Path::new("views.arrow"), &refs, &[], limit)
}

#[test]
fn columns_each_under_the_limit_are_refused_when_together_they_are_over_it() {
    let one = expansion(&shared_range_column(38)).unwrap() as usize;
    together(1, one).unwrap();
    for columns in [8, 16] {
        together(columns, one).unwrap_err();
        let err = together(columns, one * columns - 1).unwrap_err();
        assert_eq!(err.kind(), "needs-memory", "{columns}");
        assert!(err.to_string().contains("'c0'"), "{err}");
        together(columns, one * columns).unwrap();
    }
}

#[test]
fn the_refusal_names_the_column_that_expands_most() {
    let small = shared_range_column(2);
    let big = shared_range_column(40);
    let medium = shared_range_column(20);
    let columns = [("small", &small), ("big", &big), ("medium", &medium)];
    let err = check_plan_expansion(Path::new("views.arrow"), &columns, &[], 1024).unwrap_err();
    assert!(err.to_string().contains("'big'"), "{err}");
    let columns = [("big", &big), ("small", &small), ("medium", &medium)];
    let err = check_plan_expansion(Path::new("views.arrow"), &columns, &[], 1024).unwrap_err();
    assert!(err.to_string().contains("'big'"), "{err}");
}
