use super::super::check_page_headers;
use super::support::CountingReader;
use arrow::array::{ArrayRef, RecordBatch, StringArray};
use parquet::arrow::ArrowWriter;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn many_pages_file(dir: &Path, values: ArrayRef, rows: usize) -> PathBuf {
    let path = dir.join("pages.parquet");
    let batch = RecordBatch::try_from_iter([("a", values)]).unwrap();
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_row_count(Some(rows))
        .set_data_page_size_limit(64)
        .set_write_batch_size(3)
        .set_dictionary_enabled(false)
        .set_statistics_enabled(parquet::file::properties::EnabledStatistics::Page)
        .set_statistics_truncate_length(None)
        .build();
    let mut writer =
        ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), Some(props)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    path
}

fn header_walk_cost(path: &Path) -> (u64, u64) {
    let metadata = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(
        File::open(path).unwrap(),
    )
    .unwrap()
    .metadata()
    .clone();
    let mut reader = CountingReader {
        inner: File::open(path).unwrap(),
        bytes: 0,
    };
    check_page_headers(path, &mut reader, &metadata).expect("must accept");
    (reader.bytes, std::fs::metadata(path).unwrap().len())
}

fn int_values(rows: usize) -> ArrayRef {
    Arc::new(arrow::array::Int64Array::from_iter_values(0..rows as i64))
}

#[test]
fn the_page_header_walk_reads_about_one_header_per_page() {
    let dir = tempfile::tempdir().unwrap();
    let path = many_pages_file(dir.path(), int_values(20_000), 20_000);
    let (bytes, file_len) = header_walk_cost(&path);
    assert!(bytes < file_len * 2, "{bytes} bytes read of {file_len}");
}

#[test]
fn the_page_header_walk_cost_grows_linearly_with_the_page_count() {
    let dir = tempfile::tempdir().unwrap();
    let small = many_pages_file(dir.path(), int_values(10_000), 10_000);
    let (small_bytes, _) = header_walk_cost(&small);
    let large = many_pages_file(dir.path(), int_values(40_000), 40_000);
    let (large_bytes, _) = header_walk_cost(&large);
    assert!(
        large_bytes < small_bytes * 6,
        "{small_bytes} bytes for 10,000 rows, {large_bytes} for 40,000"
    );
}

#[test]
fn page_headers_longer_than_the_first_read_are_still_accepted() {
    for width in [
        20, 40, 100, 125, 126, 127, 128, 129, 250, 600, 5_000, 70_000,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let strings: Vec<String> = (0..40)
            .map(|i| "x".repeat(width) + &i.to_string())
            .collect();
        let values: ArrayRef = Arc::new(StringArray::from(strings));
        let path = many_pages_file(dir.path(), values, 40);
        let (bytes, file_len) = header_walk_cost(&path);
        assert!(bytes <= file_len, "width {width}");
    }
}
