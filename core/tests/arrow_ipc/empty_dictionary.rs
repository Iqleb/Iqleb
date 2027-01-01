use crate::common::ipc_file::ipc_file;
use crate::common::{convert_to, write_file};
use arrow::array::{
    Array, ArrayRef, DictionaryArray, FixedSizeListArray, Int32Array, Int8Array, ListArray,
    RecordBatch, StringArray, StructArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{Field, Int8Type};
use iqleb_core::OutputFormat;
use std::sync::Arc;

fn no_categories(rows: usize) -> ArrayRef {
    Arc::new(
        DictionaryArray::<Int8Type>::try_new(
            Int8Array::from(vec![None; rows]),
            Arc::new(StringArray::from(Vec::<&str>::new())),
        )
        .unwrap(),
    )
}

fn item(array: &ArrayRef) -> Arc<Field> {
    Arc::new(Field::new("item", array.data_type().clone(), true))
}

fn jsonl_of(column: ArrayRef) -> String {
    let id: ArrayRef = Arc::new(Int32Array::from(vec![1, 2]));
    let batch = RecordBatch::try_from_iter([("id", id), ("c", column)]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "in.arrow", ipc_file(&batch));
    std::fs::read_to_string(convert_to(&path, OutputFormat::Jsonl)).unwrap()
}

#[test]
fn a_dictionary_column_with_no_categories_converts_to_nulls() {
    assert_eq!(
        jsonl_of(no_categories(2)),
        "{\"id\":1,\"c\":null}\n{\"id\":2,\"c\":null}\n"
    );
}

#[test]
fn a_struct_and_lists_of_a_dictionary_with_no_categories_convert_to_nulls() {
    let values = no_categories(2);
    let inside = Field::new("s", values.data_type().clone(), true);
    let record: ArrayRef = Arc::new(StructArray::from(vec![(Arc::new(inside), values)]));
    let values = no_categories(3);
    let list: ArrayRef = Arc::new(ListArray::new(
        item(&values),
        OffsetBuffer::from_lengths([2, 1]),
        values,
        None,
    ));
    let values = no_categories(2);
    let fixed: ArrayRef = Arc::new(FixedSizeListArray::new(item(&values), 1, values, None));
    for (column, first, second) in [
        (record, r#"{\"s\":null}"#, r#"{\"s\":null}"#),
        (list, "[null,null]", "[null]"),
        (fixed, "[null]", "[null]"),
    ] {
        assert_eq!(
            jsonl_of(column),
            format!("{{\"id\":1,\"c\":\"{first}\"}}\n{{\"id\":2,\"c\":\"{second}\"}}\n")
        );
    }
}
