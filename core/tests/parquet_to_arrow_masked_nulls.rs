use crate::common::options::options_for;
use arrow::array::{Array, ArrayRef, Int32Array, Int64Array, ListArray, RecordBatch, StructArray};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::reader::FileReader;
use iqleb_core::{convert, OutputFormat};
use parquet::arrow::ArrowWriter;
use std::fs::File;
use std::sync::Arc;

fn leaf_null_count_after_conversion(leaf_type: DataType) -> (usize, usize, DataType) {
    let leaf: ArrayRef = match leaf_type {
        DataType::Int64 => Arc::new(Int64Array::from(vec![1_i64, 0])),
        _ => Arc::new(Int32Array::from(vec![1_i32, 0])),
    };
    let child = Arc::new(Field::new("b", leaf_type, false));
    let element = StructArray::new(
        vec![child.clone()].into(),
        vec![leaf],
        Some(NullBuffer::from(vec![true, false])),
    );
    let column = ListArray::new(
        Arc::new(Field::new("item", element.data_type().clone(), true)),
        OffsetBuffer::new(vec![0, 2].into()),
        Arc::new(element),
        None,
    );
    let schema = Arc::new(Schema::new(vec![Field::new(
        "c",
        column.data_type().clone(),
        true,
    )]));
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(column)]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("masked.parquet");
    let mut writer = ArrowWriter::try_new(File::create(&parquet).unwrap(), schema, None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let arrow = dir.path().join("masked.arrow");
    let options = options_for(OutputFormat::Arrow);
    convert(&parquet, &arrow, &options, |_| {}).unwrap();
    let mut reader = FileReader::try_new(File::open(&arrow).unwrap(), None).unwrap();
    let batch = reader.next().unwrap().unwrap();
    let list = batch
        .column(0)
        .as_any()
        .downcast_ref::<ListArray>()
        .unwrap();
    let out = list
        .values()
        .as_any()
        .downcast_ref::<StructArray>()
        .unwrap();
    (
        out.null_count(),
        out.column(0).null_count(),
        out.column(0).data_type().clone(),
    )
}

#[test]
fn a_kept_column_keeps_the_null_its_struct_row_already_masks() {
    let (struct_nulls, leaf_nulls, leaf_type) = leaf_null_count_after_conversion(DataType::Int64);
    assert_eq!(
        (struct_nulls, leaf_nulls, leaf_type),
        (1, 1, DataType::Int64)
    );
}

#[test]
fn a_cast_column_clears_the_null_its_struct_row_masks() {
    let (struct_nulls, leaf_nulls, leaf_type) = leaf_null_count_after_conversion(DataType::Int32);
    assert_eq!(
        (struct_nulls, leaf_nulls, leaf_type),
        (1, 0, DataType::Int64)
    );
}
