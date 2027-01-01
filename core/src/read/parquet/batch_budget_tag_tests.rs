use super::views::check_expansion;
use arrow::array::{ArrayRef, Int64Array, ListViewArray};
use arrow::buffer::ScalarBuffer;
use arrow::datatypes::{DataType, Field};
use std::path::Path;
use std::sync::Arc;

#[test]
fn the_view_expansion_refusal_is_tagged_as_ours() {
    let column: ArrayRef = Arc::new(ListViewArray::new(
        Arc::new(Field::new("item", DataType::Int64, true)),
        ScalarBuffer::from(vec![0, 0]),
        ScalarBuffer::from(vec![4, 4]),
        Arc::new(Int64Array::from(vec![7; 4])),
        None,
    ));
    let error = check_expansion(Path::new("v.parquet"), &[("v", &column)], 0).unwrap_err();
    let tag = error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value);
    assert_eq!(tag.as_deref(), Some("batch-over-budget"), "{error}");
}
