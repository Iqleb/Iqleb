use super::super::page_header::{read_page_header, PageHeaderLite};
use super::super::pages::{check_page_headers, plain_bytes_per_value};
use super::super::protocol::SliceProtocol;
use super::support::{metadata_of, page, PLAIN};
use arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, PageType};
use parquet::file::properties::WriterProperties;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

fn written(array: ArrayRef, dictionary: bool) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter([("c", array)]).unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(dictionary)
        .set_compression(Compression::UNCOMPRESSED)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    bytes
}

fn row_width(bytes: &[u8]) -> u64 {
    let metadata = metadata_of(bytes);
    check_page_headers(
        Path::new("t.parquet"),
        &mut Cursor::new(bytes.to_vec()),
        &metadata,
    )
    .unwrap()
    .1
}

fn first_data_page(bytes: &[u8]) -> PageHeaderLite {
    let at = metadata_of(bytes).row_group(0).column(0).data_page_offset() as usize;
    read_page_header(&mut SliceProtocol::new(&bytes[at..])).unwrap()
}

fn header(uncompressed_page_size: i32, num_values: Option<i32>) -> PageHeaderLite {
    PageHeaderLite {
        num_values,
        ..page(PageType::DATA_PAGE, 0, PLAIN, uncompressed_page_size)
    }
}

fn strings() -> ArrayRef {
    Arc::new(StringArray::from(vec!["x".repeat(100); 10]))
}

#[test]
fn a_plain_string_page_adds_its_bytes_per_value_to_the_row_width() {
    let bytes = written(strings(), false);
    let page = first_data_page(&bytes);
    let expected = (page.uncompressed_page_size as u64).div_ceil(page.num_values.unwrap() as u64);
    assert!(expected > 100);
    assert_eq!(row_width(&bytes), expected);
}

#[test]
fn dictionary_encoded_strings_and_plain_integers_add_no_row_width() {
    assert_eq!(row_width(&written(strings(), true)), 0);
    let integers: ArrayRef = Arc::new(Int64Array::from(vec![7; 10]));
    assert_eq!(row_width(&written(integers, false)), 0);
}

#[test]
fn bytes_per_value_round_up_and_treat_a_page_without_values_as_one() {
    assert_eq!(plain_bytes_per_value(&header(105, Some(10))), 11);
    assert_eq!(plain_bytes_per_value(&header(100, Some(10))), 10);
    assert_eq!(plain_bytes_per_value(&header(105, Some(0))), 105);
    assert_eq!(plain_bytes_per_value(&header(105, None)), 105);
}
