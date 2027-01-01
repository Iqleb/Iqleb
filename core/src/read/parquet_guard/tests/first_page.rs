use super::super::levels::MAX_CHECKED_PAGE_BYTES;
use super::super::page_header::read_page_header;
use super::super::pages::check_page_headers;
use super::super::protocol::SliceProtocol;
use super::support::{metadata_of, CountingReader};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::metadata::ParquetMetaData;
use parquet::file::properties::WriterProperties;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

fn two_row_groups() -> Vec<u8> {
    let values = Int64Array::from_iter((0..48).map(|i| (i % 5 != 3).then_some(i)));
    let batch =
        RecordBatch::try_from_iter_with_nullable(vec![("a", Arc::new(values) as ArrayRef, true)])
            .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_data_page_row_count_limit(16)
        .set_write_batch_size(16)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    for _ in 0..2 {
        writer.write(&batch).unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    bytes
}

fn page_bodies(bytes: &[u8], metadata: &ParquetMetaData, group: usize) -> Vec<usize> {
    let (start, length) = metadata.row_group(group).column(0).byte_range();
    let (mut at, end) = (start as usize, (start + length) as usize);
    let mut bodies = Vec::new();
    while at < end {
        let mut protocol = SliceProtocol::new(&bytes[at..]);
        let header = read_page_header(&mut protocol).unwrap();
        let body = end.min(at + (bytes.len() - at - protocol.buf.len()));
        bodies.push(body);
        at = body + header.compressed_page_size as usize;
    }
    bodies
}

fn check(bytes: Vec<u8>, metadata: &ParquetMetaData) -> Result<(), String> {
    check_page_headers(Path::new("t.parquet"), &mut Cursor::new(bytes), metadata)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn with_absurd_level_length(mut bytes: Vec<u8>, body: usize) -> Vec<u8> {
    bytes[body..body + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes
}

#[test]
fn the_first_data_page_of_a_column_is_compared_with_the_schema() {
    let bytes = two_row_groups();
    let metadata = metadata_of(&bytes);
    assert_eq!(check(bytes.clone(), &metadata), Ok(()));
    let bodies = page_bodies(&bytes, &metadata, 0);
    assert!(bodies.len() > 1);
    let error = check(with_absurd_level_length(bytes, bodies[0]), &metadata).unwrap_err();
    assert!(
        error.ends_with("expected Parquet: the footer is damaged"),
        "{error}"
    );
}

#[test]
fn later_pages_and_later_row_groups_of_a_column_are_not_compared() {
    let bytes = two_row_groups();
    let metadata = metadata_of(&bytes);
    let first = page_bodies(&bytes, &metadata, 0);
    let second = page_bodies(&bytes, &metadata, 1);
    assert!(first.len() > 1 && !second.is_empty());
    let later_page = with_absurd_level_length(bytes.clone(), first[1]);
    assert_eq!(check(later_page, &metadata), Ok(()));
    let later_group = with_absurd_level_length(bytes, second[0]);
    assert_eq!(check(later_group, &metadata), Ok(()));
}

#[test]
fn a_first_page_above_the_cap_leaves_the_rest_of_its_chunk_unchecked() {
    let values = Int64Array::from_iter((0..400_000).map(|i| (i % 50 != 3).then_some(i)));
    let batch =
        RecordBatch::try_from_iter_with_nullable(vec![("a", Arc::new(values) as ArrayRef, true)])
            .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_data_page_size_limit(64 * 1024 * 1024)
        .set_data_page_row_count_limit(300_000)
        .set_write_batch_size(300_000)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let metadata = metadata_of(&bytes);
    let bodies = page_bodies(&bytes, &metadata, 0);
    assert_eq!(bodies.len(), 2);
    assert!(bodies[1] - bodies[0] > MAX_CHECKED_PAGE_BYTES as usize);
    assert_eq!(check(bytes.clone(), &metadata), Ok(()));
    let later_page = with_absurd_level_length(bytes, bodies[1]);
    assert_eq!(check(later_page, &metadata), Ok(()));
}

fn row_groups_with_failing_first_pages(groups: usize) -> Vec<u8> {
    let values = Int64Array::from_iter_values(
        (0..20_000u64).map(|i| (i.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 1) as i64),
    );
    let batch =
        RecordBatch::try_from_iter_with_nullable(vec![("a", Arc::new(values) as ArrayRef, true)])
            .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .set_dictionary_enabled(false)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    for _ in 0..groups {
        writer.write(&batch).unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    let metadata = metadata_of(&bytes);
    for group in 0..groups {
        let body = page_bodies(&bytes, &metadata, group)[0];
        bytes[body + 3..body + 7].copy_from_slice(&[0xFF; 4]);
    }
    bytes
}

fn bytes_read_by_the_walk(groups: usize) -> u64 {
    let bytes = row_groups_with_failing_first_pages(groups);
    let metadata = metadata_of(&bytes);
    let mut reader = CountingReader {
        inner: Cursor::new(bytes),
        bytes: 0,
    };
    check_page_headers(Path::new("t.parquet"), &mut reader, &metadata).unwrap();
    reader.bytes
}

#[test]
fn a_failed_first_page_comparison_is_not_repeated_for_every_row_group() {
    let small = bytes_read_by_the_walk(4);
    let large = bytes_read_by_the_walk(32);
    assert!(large < small * 2, "{small} bytes at N, {large} at 8N");
}
