use crate::test_support::Xorshift;
use arrow::array::{ArrayRef, DictionaryArray, Int32Array, ListArray, RecordBatch, StringArray};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use arrow::ipc::writer::FileWriter;
use std::sync::Arc;

use super::accumulate::Accumulated;
use crate::read::guard::Budget;

fn nested_columns_file(columns: usize, batches: usize) -> Vec<u8> {
    let mut seed = Xorshift(5);
    let inner = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let item = Arc::new(Field::new("item", inner, true));
    let kind = DataType::Dictionary(
        Box::new(DataType::Int32),
        Box::new(DataType::List(item.clone())),
    );
    let fields: Vec<Field> = (0..columns)
        .map(|c| Field::new(format!("c{c}"), kind.clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &schema).unwrap();
    for _ in 0..batches {
        let arrays: Vec<ArrayRef> = (0..columns)
            .map(|_| {
                let words = StringArray::from_iter_values([format!("w{}", seed.next() % 7)]);
                let inner: ArrayRef = Arc::new(
                    DictionaryArray::<Int32Type>::try_new(
                        Int32Array::from(vec![0]),
                        Arc::new(words),
                    )
                    .unwrap(),
                );
                let list: ArrayRef = Arc::new(ListArray::new(
                    item.clone(),
                    OffsetBuffer::from_lengths([1]),
                    inner,
                    None,
                ));
                Arc::new(
                    DictionaryArray::<Int32Type>::try_new(Int32Array::from(vec![0]), list).unwrap(),
                ) as ArrayRef
            })
            .collect();
        let record = RecordBatch::try_new(schema.clone(), arrays).unwrap();
        writer.write(&record).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

fn nested_steps(columns: usize, batches: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested.arrow");
    std::fs::write(&path, nested_columns_file(columns, batches)).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    Accumulated::open_counted(&file, &Budget::new(&path, u64::MAX))
        .ok()
        .unwrap()
        .unwrap()
        .1
}

#[test]
fn accumulator_steps_grow_linearly_across_nested_dictionary_columns() {
    let at_n = nested_steps(10, 1);
    let at_8n = nested_steps(80, 1);
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}
