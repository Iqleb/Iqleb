use super::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, ListViewArray, RecordBatch};
use arrow::buffer::ScalarBuffer;
use arrow::compute::concat_batches;
use arrow::datatypes::{DataType, Field};
use arrow::ipc::reader::FileReader;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

pub fn item(data_type: DataType) -> Arc<Field> {
    Arc::new(Field::new("item", data_type, true))
}

pub fn view_of(values: ArrayRef) -> ArrayRef {
    Arc::new(ListViewArray::new(
        item(values.data_type().clone()),
        ScalarBuffer::from(vec![0_i32, 1]),
        ScalarBuffer::from(vec![2_i32, 1]),
        values,
        None,
    ))
}

pub fn parquet_batch(path: &Path) -> RecordBatch {
    let reader = ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    let batches: Vec<RecordBatch> = reader.map(Result::unwrap).collect();
    concat_batches(&batches[0].schema(), &batches).unwrap()
}

pub fn write_parquet(path: &Path, batch: &RecordBatch) {
    std::fs::write(path, parquet_bytes(batch, None)).unwrap();
}

pub fn metadata_of(arrow: &std::path::Path, column: &str) -> HashMap<String, String> {
    let reader = FileReader::try_new(File::open(arrow).unwrap(), None).unwrap();
    reader
        .schema()
        .field_with_name(column)
        .unwrap()
        .metadata()
        .clone()
}
