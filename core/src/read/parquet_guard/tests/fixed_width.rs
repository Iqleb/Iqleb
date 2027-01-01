use super::super::pages::check_page_headers;
use super::support::metadata_of;
use arrow::array::{ArrayRef, FixedSizeBinaryArray, Int64Array, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::data_type::FixedLenByteArrayType;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

fn walked_width(bytes: Vec<u8>) -> u64 {
    let metadata = metadata_of(&bytes);
    check_page_headers(Path::new("t.parquet"), &mut Cursor::new(bytes), &metadata)
        .unwrap()
        .1
}

fn row_width(columns: Vec<(&str, ArrayRef)>, dictionary: bool) -> u64 {
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(dictionary)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    walked_width(bytes)
}

fn one_empty_row_group() -> Vec<u8> {
    let schema =
        Arc::new(parse_message_type("message m { required fixed_len_byte_array(7) a; }").unwrap());
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, Default::default()).unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    column
        .typed::<FixedLenByteArrayType>()
        .write_batch(&[], None, None)
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn fixed(width: usize) -> ArrayRef {
    let values = (0..20u8).map(|value| vec![value; width]);
    Arc::new(
        FixedSizeBinaryArray::try_from_sparse_iter_with_size(values.map(Some), width as i32)
            .unwrap(),
    )
}

#[test]
fn each_fixed_length_column_adds_its_declared_length_to_the_row_width() {
    for dictionary in [false, true] {
        assert_eq!(row_width(vec![("a", fixed(7))], dictionary), 7);
        assert_eq!(
            row_width(vec![("a", fixed(7)), ("b", fixed(16))], dictionary),
            23
        );
    }
}

#[test]
fn integer_columns_add_no_row_width() {
    let integers: ArrayRef = Arc::new(Int64Array::from(vec![3; 20]));
    assert_eq!(row_width(vec![("i", integers)], false), 0);
}

#[test]
fn a_file_without_rows_adds_no_row_width() {
    assert_eq!(walked_width(one_empty_row_group()), 0);
}
