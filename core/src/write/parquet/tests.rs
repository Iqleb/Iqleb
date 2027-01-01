use super::encoding::record_outcome;
use super::*;
use arrow::array::{Float32Array, Float64Array, Int32Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use parquet::file::writer::SerializedFileWriter;
use std::fs::File;
use std::sync::Arc;

fn test_schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int32, false),
        Field::new("name", DataType::Utf8, false),
        Field::new("score", DataType::Float64, true),
    ]))
}

fn test_batches(schema: &SchemaRef) -> Vec<RecordBatch> {
    let sizes = [37, 300, 900, 512, 128, 640];
    let mut all = Vec::new();
    let mut offset = 0i32;
    for &size in &sizes {
        let ids: Vec<i32> = (offset..offset + size).collect();
        let names: Vec<String> = (0..size)
            .map(|i| format!("name-{}", (offset + i) % 7))
            .collect();
        let scores: Vec<Option<f64>> = (0..size)
            .map(|i| {
                if i % 5 == 0 {
                    None
                } else {
                    Some(offset as f64 * 0.5 + i as f64)
                }
            })
            .collect();
        all.push(
            RecordBatch::try_new(
                schema.clone(),
                vec![
                    Arc::new(Int32Array::from(ids)),
                    Arc::new(StringArray::from(names)),
                    Arc::new(Float64Array::from(scores)),
                ],
            )
            .unwrap(),
        );
        offset += size;
    }
    all
}

fn source_of(
    schema: SchemaRef,
    batches: impl Iterator<Item = Result<RecordBatch, IqlebError>> + Send + 'static,
) -> BatchSource {
    BatchSource {
        schema,
        total_rows: None,
        bytes_read: None,
        batches: Box::new(batches),
        note: None,
        metadata_stats: None,
    }
}

fn write_plain(source: BatchSource, path: &std::path::Path, rows: usize) -> Result<(), IqlebError> {
    write_with_jobs(
        source,
        Destination {
            path,
            display: path,
        },
        Codec::None,
        rows,
        &mut ProgressThrottle::new(|_: Progress| {}, None, 0, None),
        1,
    )
}

fn write_with_metadata(
    source: BatchSource,
    path: &std::path::Path,
    codec: Codec,
    rows: usize,
    jobs: usize,
    metadata_bytes: usize,
) -> Result<(), IqlebError> {
    write_controlled(
        source,
        Destination {
            path,
            display: path,
        },
        codec,
        rows,
        &mut ProgressThrottle::new(|_: Progress| {}, None, 0, None),
        EncodeControl {
            jobs,
            result_capacity: jobs,
            before_encode: None,
            credits: None,
            metadata_bytes: Some(metadata_bytes),
        },
    )
}

fn serialized_writer(
    path: &std::path::Path,
    schema: &SchemaRef,
    codec: Codec,
    rows: usize,
) -> SerializedFileWriter<BufWriter<File>> {
    let file = BufWriter::new(File::create(path).unwrap());
    let props = writer_properties(codec, rows, 1, true);
    ArrowWriter::try_new(file, schema.clone(), Some(props))
        .unwrap()
        .into_serialized_writer()
        .unwrap()
        .0
}

fn write_jobs(
    path: &std::path::Path,
    source_batches: Vec<RecordBatch>,
    schema: SchemaRef,
    codec: Codec,
    row_group_size: usize,
    jobs: usize,
) {
    let mut progress = ProgressThrottle::new(|_: Progress| {}, None, 0, None);
    write_with_jobs(
        source_of(schema, source_batches.into_iter().map(Ok)),
        Destination {
            path,
            display: path,
        },
        codec,
        row_group_size,
        &mut progress,
        jobs,
    )
    .unwrap();
}

fn write_serial(
    path: &std::path::Path,
    schema: &SchemaRef,
    batches: &[RecordBatch],
    codec: Codec,
    row_group_size: usize,
) {
    let file = File::create(path).unwrap();
    let columns = ArrowSchemaConverter::new()
        .convert(schema)
        .unwrap()
        .num_columns();
    let props = writer_properties(codec, row_group_size, columns, true);
    let mut writer =
        ArrowWriter::try_new(BufWriter::new(file), schema.clone(), Some(props)).unwrap();
    for batch in batches {
        writer.write(batch).unwrap();
    }
    writer.close().unwrap();
}

mod admission;
mod flat;
mod metadata;

#[test]
fn a_table_needing_more_than_32767_row_groups_is_written_with_larger_groups() {
    use parquet::file::reader::{FileReader, SerializedFileReader};

    let schema: SchemaRef = Arc::new(Schema::new(vec![Field::new("id", DataType::Int32, false)]));
    let rows = 40_000;
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(Int32Array::from_iter_values(0..rows))],
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.parquet");
    write_jobs(&path, vec![batch], schema, Codec::None, 1, 2);
    let metadata = SerializedFileReader::new(File::open(&path).unwrap())
        .unwrap()
        .metadata()
        .clone();
    assert!(metadata.num_row_groups() <= 32_767);
    assert_eq!(metadata.file_metadata().num_rows(), i64::from(rows));
}

#[test]
fn group_rows_follow_the_known_row_count_and_double_near_the_limit() {
    assert_eq!(group_rows(1024, None, 0), 1024);
    assert_eq!(group_rows(1024, Some(34_000_000), 0), 1038);
    assert_eq!(group_rows(1024, Some(1_000), 0), 1024);
    assert_eq!(group_rows(1024, None, 16_383), 1024);
    assert_eq!(group_rows(1024, None, 16_384), 2048);
    assert_eq!(group_rows(1024, None, 32_766), 1024 << 14);
}

#[test]
fn a_destination_that_cannot_be_created_is_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("out.parquet");
    let source = source_of(test_schema(), std::iter::empty());
    let error = write_plain(source, &path, 1024).unwrap_err();

    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(!error.to_string().contains("Could not read"), "{error}");
}

#[test]
fn requested_encode_jobs_stay_within_the_bound() {
    assert_eq!(encode_jobs(Some(0)), 1);
    assert_eq!(encode_jobs(Some(1)), 1);
    assert_eq!(
        encode_jobs(Some(MAX_PARQUET_ENCODE_JOBS)),
        MAX_PARQUET_ENCODE_JOBS
    );
    assert_eq!(
        encode_jobs(Some(MAX_PARQUET_ENCODE_JOBS + 1)),
        MAX_PARQUET_ENCODE_JOBS
    );
}

#[test]
fn row_group_encoding_matches_arrow_writer_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let codecs = [
        Codec::Snappy,
        Codec::Zstd { level: 22 },
        Codec::Gzip,
        Codec::Lz4,
        Codec::None,
    ];
    for codec in codecs {
        let schema = test_schema();
        let batches = test_batches(&schema);
        let serial_path = dir.path().join("serial.parquet");
        write_serial(&serial_path, &schema, &batches, codec, 512);

        let serial_bytes = std::fs::read(&serial_path).unwrap();
        for jobs in 1..=4 {
            let out = dir.path().join(format!("parallel-{jobs}.parquet"));
            write_jobs(
                &out,
                test_batches(&schema),
                schema.clone(),
                codec,
                512,
                jobs,
            );
            let parallel_bytes = std::fs::read(&out).unwrap();
            assert_eq!(
                serial_bytes, parallel_bytes,
                "bytes differ at jobs={jobs} for codec={codec:?}"
            );
        }
    }
}

#[test]
fn record_outcome_rejects_duplicates_and_out_of_bounds() {
    let dest_path = std::path::Path::new("dummy.parquet");
    let dest = Destination {
        path: dest_path,
        display: dest_path,
    };
    let mut finished = HashMap::new();

    // Fresh outcome succeeds.
    assert!(record_outcome(&mut finished, 0, 2, 0, Ok(Vec::new()), dest).is_ok());

    // Duplicate pending outcome fails.
    let err = record_outcome(&mut finished, 0, 2, 0, Ok(Vec::new()), dest).unwrap_err();
    assert_eq!(err.kind(), "write-failed");
    assert!(err
        .to_string()
        .contains("encode workers terminated unexpectedly"));

    // Duplicate outcome for already-written row group fails.
    let err = record_outcome(&mut finished, 1, 2, 0, Ok(Vec::new()), dest).unwrap_err();
    assert_eq!(err.kind(), "write-failed");

    // Out-of-bounds row group fails.
    let err = record_outcome(&mut finished, 0, 2, 2, Ok(Vec::new()), dest).unwrap_err();
    assert_eq!(err.kind(), "write-failed");
}
