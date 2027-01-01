use super::support::*;
use super::*;

#[test]
fn plan_storage_and_range_reservations_have_checked_byte_limits() {
    let max = ((PLAN_BYTES - SCAN_BUFFER_BYTES) / PLANNED_CHUNK_BYTES - 4) as u64;
    assert_eq!(bounded_chunk_count(max), Some(max as usize));
    assert_eq!(bounded_chunk_count(max + 1), None);
    assert_eq!(bounded_chunk_count(u64::MAX), None);
    assert_eq!(chunk_charge(1, 0), None);
    assert_eq!(chunk_charge(0, u64::MAX), None);
}

#[test]
fn chunk_storage_charges_arrow_backing_buffers_and_stops_the_decoder() {
    use arrow::array::Int64Array;
    use arrow::datatypes::{DataType, Field, Schema};
    let schema = Arc::new(Schema::new(vec![Field::new("n", DataType::Int64, false)]));
    let large = RecordBatch::try_new(
        schema,
        vec![Arc::new(Int64Array::from(vec![0; DECODED_CHUNK_BYTES / 8]))],
    )
    .unwrap();
    let mut called = 0;
    let batches = collect_chunk(
        Path::new("wide.csv"),
        std::iter::from_fn(|| {
            called += 1;
            Some(Ok(large.slice(0, 1)))
        }),
    );
    assert_eq!(called, 1);
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].as_ref().unwrap_err().kind(), "needs-memory");
}

#[test]
fn wide_text_chunk_decodes_under_the_limit() {
    use arrow::csv::ReaderBuilder;
    let columns = 10_001;
    let schema = Arc::new(schema_of(columns, DataType::Utf8));
    let record = vec!["AA"; columns].join(",");
    let content = vec![record; 40].join("\n");
    let reader = ReaderBuilder::new(schema.clone())
        .with_header(false)
        .with_batch_size(decode_chunk_rows(&schema))
        .build(std::io::Cursor::new(content.into_bytes()))
        .unwrap();
    let batches = collect_chunk(
        Path::new("wide.csv"),
        reader.map(|b| b.map_err(|e| IqlebError::read(Path::new("wide.csv"), e))),
    );
    let rows: usize = batches.iter().map(|b| b.as_ref().unwrap().num_rows()).sum();
    assert_eq!(rows, 40);
}

#[test]
fn json_chunk_records_shrinks_with_the_column_count() {
    let rows = |columns: usize| json_chunk_records(&schema_of(columns, DataType::Int64));
    assert_eq!(rows(1), 1_398_101);
    assert_eq!(rows(100), 13_981);
    assert_eq!(rows(2_001), 644);
    assert_eq!(rows(4_090), 256);
    assert_eq!(rows(100_000), 1);
    assert_eq!(rows(150_000), 0);
}
