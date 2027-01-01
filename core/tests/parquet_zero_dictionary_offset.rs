use crate::common::parquet_footer::{csv_of, parquet_bytes, reframed, refusal_of};
use arrow::array::{Int32Array, RecordBatch};
use parquet::basic::Compression;
use parquet::file::metadata::ParquetMetaData;
use parquet::file::properties::WriterProperties;
use std::sync::Arc;

fn plain_bytes() -> Vec<u8> {
    let column = Int32Array::from_iter_values((0..39).map(|i| 1552 + i % 3));
    let batch = RecordBatch::try_from_iter(vec![
        ("l_partkey", Arc::new(column) as _),
        (
            "l_suppkey",
            Arc::new(Int32Array::from_iter_values((0..39).map(|i| 9000 - i))) as _,
        ),
    ])
    .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .set_dictionary_enabled(false)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn with_dictionary_offset(metadata: ParquetMetaData, offset: i64) -> ParquetMetaData {
    let mut groups = metadata.row_groups().to_vec();
    let columns = groups[0]
        .columns()
        .iter()
        .map(|column| {
            column
                .clone()
                .into_builder()
                .set_dictionary_page_offset(Some(offset))
                .build()
                .unwrap()
        })
        .collect();
    groups[0] = groups[0]
        .clone()
        .into_builder()
        .set_column_metadata(columns)
        .build()
        .unwrap();
    ParquetMetaData::new(metadata.file_metadata().clone(), groups)
}

#[test]
fn a_zero_dictionary_page_offset_means_the_chunk_has_no_dictionary_page() {
    let expected = csv_of(&plain_bytes()).unwrap();
    let bytes = reframed(&plain_bytes(), |m| with_dictionary_offset(m, 0));
    assert_eq!(csv_of(&bytes).unwrap(), expected);
}

#[test]
fn a_nonzero_dictionary_page_offset_that_is_not_a_page_is_still_refused() {
    let bytes = reframed(&plain_bytes(), |m| with_dictionary_offset(m, 9));
    assert!(refusal_of(&bytes).ends_with("expected Parquet: a page header is damaged"));
}
