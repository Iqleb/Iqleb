use super::super::encoding::{EncodedColumn, GroupEncoder, RowGroupJob};
use super::super::refusals::metadata_refusal;
use super::*;
use parquet::column::writer::ColumnCloseResult;
use parquet::errors::ParquetError;

fn encoder(
    writer: &SerializedFileWriter<BufWriter<File>>,
    schema: &SchemaRef,
    metadata: &Arc<pages::MetadataBudget>,
) -> GroupEncoder {
    GroupEncoder::new(
        writer,
        schema.clone(),
        None,
        &[pages::PageBudget::new(ENCODED_GROUP_BYTES)],
        metadata.clone(),
    )
}

fn encoded(
    encoder: &mut GroupEncoder,
    index: usize,
    batch: RecordBatch,
) -> Result<Vec<EncodedColumn>, ParquetError> {
    encoder
        .encode(&RowGroupJob::new(index, vec![batch], ENCODER_WORK_BYTES))
        .map(Option::unwrap)
}

fn closed(column: &EncodedColumn) -> &ColumnCloseResult {
    match column {
        EncodedColumn::Flat(chunk, _) => &chunk.close,
        EncodedColumn::Arrow(chunk) => chunk.close(),
    }
}

#[test]
fn metadata_counts_pages_instead_of_header_and_payload_blobs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("metadata.parquet");
    let schema = Arc::new(Schema::new(vec![Field::new("id", DataType::Int32, false)]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(Int32Array::from((0..100).collect::<Vec<_>>()))],
    )
    .unwrap();
    let writer = serialized_writer(&path, &schema, Codec::Snappy, 100);
    let metadata = pages::MetadataBudget::new(800);
    let chunks = encoded(&mut encoder(&writer, &schema, &metadata), 0, batch).unwrap();
    assert_eq!(
        closed(&chunks[0])
            .offset_index
            .as_ref()
            .unwrap()
            .page_locations()
            .len(),
        1
    );
    assert!(metadata.reserve_column(closed(&chunks[0])).is_err());
}

#[test]
fn metadata_accounts_for_binary_extrema_that_cannot_be_truncated() {
    use arrow::array::BinaryArray;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("untruncatable.parquet");
    let schema = Arc::new(Schema::new(vec![Field::new(
        "value",
        DataType::Binary,
        false,
    )]));
    let value = vec![255u8; 8192];
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(BinaryArray::from(vec![value.as_slice()]))],
    )
    .unwrap();
    let writer = serialized_writer(&path, &schema, Codec::Snappy, 1);
    let generous = pages::MetadataBudget::new(METADATA_BYTES);
    let chunks = encoded(&mut encoder(&writer, &schema, &generous), 0, batch).unwrap();
    let stats = closed(&chunks[0]).metadata.statistics().unwrap();
    assert_eq!(stats.max_bytes_opt().unwrap().len(), value.len());
    assert!(pages::MetadataBudget::new(4096)
        .reserve_column(closed(&chunks[0]))
        .is_err());
    drop(writer);
}

#[test]
fn many_column_chunks_fit_a_scaled_metadata_budget() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Arc::new(Schema::new(vec![Field::new("c0", DataType::Int64, false)]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(arrow::array::Int64Array::from(vec![1i64]))],
    )
    .unwrap();
    let writer = serialized_writer(&dir.path().join("chunks.parquet"), &schema, Codec::None, 1);
    let metadata = pages::MetadataBudget::new(METADATA_BYTES / 512);
    let mut encoder = encoder(&writer, &schema, &metadata);
    for index in 0..40 {
        encoded(&mut encoder, index, batch.clone())
            .unwrap_or_else(|error| panic!("row group {index}: {error}"));
    }
    drop(writer);
}

#[test]
fn a_thousand_column_table_with_sixty_row_groups_fits_the_metadata_budget() {
    let columns = 1000;
    let rows = 60;
    let schema = Arc::new(Schema::new(
        (0..columns)
            .map(|col| Field::new(format!("c{col}"), DataType::Int64, false))
            .collect::<Vec<_>>(),
    ));
    let batch = RecordBatch::try_new(
        schema.clone(),
        (0..columns)
            .map(|col| {
                Arc::new(arrow::array::Int64Array::from_iter_values(
                    (0..rows).map(|row| (row * columns + col) as i64),
                )) as _
            })
            .collect(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.parquet");
    let source = source_of(schema, std::iter::once(Ok(batch)));
    write_with_metadata(source, &path, Codec::None, 1, 1, METADATA_BYTES).unwrap();
    let builder = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(
        File::open(path).unwrap(),
    )
    .unwrap();
    assert_eq!(builder.metadata().num_row_groups(), rows);
    assert_eq!(builder.metadata().file_metadata().num_rows(), rows as i64);
    assert_eq!(builder.schema().fields().len(), columns);
}

#[test]
fn metadata_exhaustion_is_refused_in_plain_words_naming_columns_and_row_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("limit.parquet");
    let schema = Arc::new(Schema::new(vec![Field::new("c0", DataType::Int64, false)]));
    let batches = (0..4096)
        .map(|row| {
            RecordBatch::try_new(
                schema.clone(),
                vec![Arc::new(arrow::array::Int64Array::from(vec![row as i64]))],
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    let source = source_of(schema, batches.into_iter().map(Ok));
    let error = write_with_metadata(source, &path, Codec::None, 1, 1, 64 * 1024).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    assert!(message.contains("1 column"), "{message}");
    assert!(message.contains("row groups"), "{message}");
    assert!(message.contains("column chunks"), "{message}");
    assert!(message.contains("No memory setting"), "{message}");
    assert!(!message.contains("Parquet error"), "{message}");
}

#[test]
fn metadata_refusal_without_a_helpful_budget_names_chunks_and_says_no_setting_helps() {
    let error = metadata_refusal(
        std::path::Path::new("wide.csv"),
        ENCODE_MEMORY_BYTES,
        1000,
        83,
        65 * MIB,
        64 * MIB,
    );
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    assert!(message.contains("83,000 column chunks"), "{message}");
    assert!(
        message.contains("ran out at 1,000 columns across 83 row groups, 83,000 column chunks, and the table needs at least that many"),
        "{message}"
    );
    assert!(message.contains("about 81"), "{message}");
    assert!(message.contains("No memory setting"), "{message}");
    assert!(message.contains("subset of the columns"), "{message}");
    assert!(message.contains("split the rows"), "{message}");
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
}

#[test]
fn metadata_refusal_under_a_small_budget_names_the_ceiling_of_a_raised_budget() {
    let error = metadata_refusal(
        std::path::Path::new("wide.csv"),
        300 * MIB,
        1000,
        28,
        22 * MIB,
        21 * MIB,
    );
    let message = error.to_string();
    assert!(message.contains("28,000 column chunks"), "{message}");
    assert!(
        message.contains(". Set IQLEB_MEMORY_BUDGET_MB to 640 or more"),
        "{message}"
    );
    assert!(message.contains("about 81"), "{message}");
    assert!(!message.contains("No memory setting"), "{message}");
}
