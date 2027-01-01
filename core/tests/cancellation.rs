use crate::common::error_fields::field;
use crate::common::options::options_for as options;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use arrow::array::Int32Array;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use arrow::record_batch::RecordBatch;
use iqleb_core::teardown::{pipelined, BatchSource, PIPELINE_DEPTH};
use iqleb_core::{
    convert_with_cancellation, ConversionCancellation, ConvertOptions, Detail, IqlebError,
    OutputFormat, TableSplit,
};
use tempfile::TempDir;

const KEPT: &str = "the destination the user already had";

fn stage_of(error: &IqlebError) -> String {
    field(error, "stage")
        .unwrap_or_else(|| panic!("a cancellation error carries its stage: {error}"))
}

fn temp_files_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("read the output directory")
        .map(|entry| entry.expect("read a directory entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".iqleb-tmp"))
        .collect()
}

fn test_schema() -> SchemaRef {
    Arc::new(Schema::new(vec![Field::new("id", DataType::Int32, false)]))
}

fn endless_source(schema: &SchemaRef, decoded: Arc<AtomicUsize>) -> BatchSource {
    let batch =
        RecordBatch::try_new(schema.clone(), vec![Arc::new(Int32Array::from(vec![1]))]).unwrap();
    BatchSource {
        schema: schema.clone(),
        total_rows: None,
        bytes_read: None,
        batches: Box::new(std::iter::from_fn(move || {
            decoded.fetch_add(1, Ordering::SeqCst);
            Some(Ok(batch.clone()))
        })),
        note: None,
        metadata_stats: None,
    }
}

#[test]
fn cancelling_before_the_commit_keeps_the_destination_and_clears_the_temporary() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("orders.csv");
    std::fs::write(&input, "id,name\n1,ada\n2,grace\n").unwrap();
    let output = dir.path().join("orders.json");
    std::fs::write(&output, KEPT).unwrap();

    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Json),
        &cancellation,
        move |_| from_callback.cancel(),
    )
    .expect_err("a cancelled conversion must not report success");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(stage_of(&error), "commit");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn cancelling_a_sqlite_conversion_keeps_the_destination() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("catalog.sqlite");
    let connection = rusqlite::Connection::open(&input).unwrap();
    connection
        .execute_batch("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (1), (2), (3);")
        .unwrap();
    drop(connection);
    let output = dir.path().join("catalog.csv");
    std::fs::write(&output, KEPT).unwrap();

    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Csv),
        &cancellation,
        move |_| from_callback.cancel(),
    )
    .expect_err("a cancelled SQLite conversion must not report success");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn cancelling_a_json_schema_scan_stops_it_before_any_row_is_decoded() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("events.jsonl");
    let mut text = String::new();
    for index in 0..40_000 {
        text.push_str(&format!("{{\"id\":{index}}}\n"));
    }
    std::fs::write(&input, text).unwrap();
    let output = dir.path().join("events.json");
    std::fs::write(&output, KEPT).unwrap();

    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Json),
        &cancellation,
        move |progress| {
            assert_eq!(
                progress.rows, 0,
                "the scan cancels before any row is decoded"
            );
            from_callback.cancel();
        },
    )
    .expect_err("a cancelled schema scan must not report success");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(stage_of(&error), "planning");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn a_conversion_cancelled_before_it_starts_never_takes_process_budget() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("orders.csv");
    std::fs::write(&input, "id\n1\n").unwrap();
    let output = dir.path().join("orders.json");

    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Json),
        &cancellation,
        |_| {},
    )
    .expect_err("an already cancelled conversion must not start");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(stage_of(&error), "admission");
    assert!(
        !output.exists(),
        "nothing may be written to the destination"
    );
}

#[test]
fn cancelling_bounds_the_batches_the_reader_and_the_writer_still_touch() {
    let schema = test_schema();
    let decoded = Arc::new(AtomicUsize::new(0));
    let encoded = Arc::new(AtomicUsize::new(0));
    let cancellation = ConversionCancellation::new();
    let counted = encoded.clone();

    let error = pipelined(
        Path::new("endless.arrow"),
        endless_source(&schema, decoded.clone()),
        &cancellation,
        |source| -> Result<(), IqlebError> {
            for batch in source.batches {
                batch?;
                counted.fetch_add(1, Ordering::SeqCst);
                cancellation.cancel();
            }
            Ok(())
        },
    )
    .expect_err("a cancelled pipeline must not report success");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(
        encoded.load(Ordering::SeqCst),
        1,
        "no batch may reach the writer after the token is cancelled"
    );
    let decoded = decoded.load(Ordering::SeqCst);
    assert!(
        decoded <= PIPELINE_DEPTH + 3,
        "the reader kept decoding past the batches its credits already allowed: {decoded}"
    );
}

#[test]
fn a_queued_reader_failure_outranks_a_cancellation_that_lands_after_it() {
    let schema = test_schema();
    let batch =
        RecordBatch::try_new(schema.clone(), vec![Arc::new(Int32Array::from(vec![1]))]).unwrap();
    let cancellation = ConversionCancellation::new();
    let (produced, failure_is_queued) = std::sync::mpsc::channel();
    let mut items = vec![
        Ok(batch),
        Err(IqlebError::ReadFailed {
            path: "shard.arrow".to_string(),
            detail: Detail::Foreign("the row group is corrupt".to_string()),
        }),
    ]
    .into_iter();

    let error = pipelined(
        Path::new("shard.arrow"),
        BatchSource {
            schema,
            total_rows: None,
            bytes_read: None,
            batches: Box::new(std::iter::from_fn(move || {
                let item = items.next()?;
                if item.is_err() {
                    produced.send(()).unwrap();
                }
                Some(item)
            })),
            note: None,
            metadata_stats: None,
        },
        &cancellation,
        |source| -> Result<(), IqlebError> {
            let mut batches = source.batches;
            batches.next().expect("a first batch")?;
            failure_is_queued
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("the reader reached its failure");
            cancellation.cancel();
            Err(batches
                .next()
                .expect("the queued failure")
                .expect_err("the queued item is the reader failure"))
        },
    )
    .expect_err("the reader failure must surface");

    assert_eq!(error.kind(), "read-failed");
    assert!(
        error.to_string().contains("the row group is corrupt"),
        "the first real failure must survive a later cancellation: {error}"
    );
}

fn write_png(path: &Path) {
    let image = iqleb_image::DecodedImage::from_rgba8(4, 4, vec![255; 64]).unwrap();
    iqleb_image::encode_to_path(path, &image, iqleb_image::ImageOptions::default()).unwrap();
}

fn cancel_image_at_first_progress(dir: &Path, output: &Path) -> IqlebError {
    let input = dir.join("photo.png");
    write_png(&input);
    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    convert_with_cancellation(
        &input,
        output,
        &options(OutputFormat::Bmp),
        &cancellation,
        move |progress| {
            if progress.bytes_read == Some(0) {
                from_callback.cancel();
            }
        },
    )
    .expect_err("a cancelled image conversion must not report success")
}

#[test]
fn cancelling_an_image_conversion_leaves_an_absent_destination_absent() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("photo.bmp");

    let error = cancel_image_at_first_progress(dir.path(), &output);

    assert_eq!(error.kind(), "cancelled");
    assert!(!output.exists());
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn cancelling_an_image_conversion_keeps_an_existing_destination() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("photo.bmp");
    std::fs::write(&output, KEPT).unwrap();

    let error = cancel_image_at_first_progress(dir.path(), &output);

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn an_image_conversion_that_is_never_cancelled_still_publishes() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("photo.png");
    write_png(&input);
    let output = dir.path().join("photo.bmp");

    convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Bmp),
        &ConversionCancellation::new(),
        |_| {},
    )
    .expect("an uncancelled image conversion succeeds");

    assert!(output.exists());
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

fn rows_csv(path: &Path, rows: usize) {
    let mut text = String::from("id,name,val,note\n");
    for i in 0..rows {
        text.push_str(&format!("{i},name{i},{i}.5,some text value {}\n", i % 1000));
    }
    std::fs::write(path, text).unwrap();
}

fn cancel_xlsx_when_staged_file_has_bytes(
    dir: &Path,
    rows: usize,
    split: Option<TableSplit>,
) -> IqlebError {
    let input = dir.join("big.csv");
    rows_csv(&input, rows);
    let output = dir.join("big.xlsx");
    std::fs::write(&output, KEPT).unwrap();
    let cancellation = ConversionCancellation::new();
    let watcher = cancellation.clone();
    let watched = dir.to_path_buf();
    let handle = std::thread::spawn(move || {
        while !watcher.is_cancelled() {
            let writing = std::fs::read_dir(&watched).unwrap().flatten().any(|entry| {
                entry.file_name().to_string_lossy().ends_with(".iqleb-tmp")
                    && std::fs::metadata(entry.path()).is_ok_and(|meta| meta.len() > 0)
            });
            if writing {
                watcher.cancel();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    });
    let result = convert_with_cancellation(
        &input,
        &output,
        &ConvertOptions {
            split,
            ..options(OutputFormat::Xlsx)
        },
        &cancellation,
        |_| {},
    );
    cancellation.cancel();
    handle.join().unwrap();
    result.expect_err("a cancelled xlsx conversion must not report success")
}

#[test]
fn cancelling_while_the_workbook_is_saved_stops_at_the_encode_checkpoint() {
    for split in [None, NonZeroU32::new(5_000).map(TableSplit::Rows)] {
        let dir = TempDir::new().unwrap();

        let error = cancel_xlsx_when_staged_file_has_bytes(dir.path(), 100_000, split);

        assert_eq!(error.kind(), "cancelled");
        assert_eq!(stage_of(&error), "encode");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("big.xlsx")).unwrap(),
            KEPT
        );
        assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
    }
}

#[test]
fn cancelling_an_xlsx_write_after_the_first_batch_stops_before_the_last_batch() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("big.csv");
    rows_csv(&input, 100_000);
    let output = dir.path().join("big.xlsx");
    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let last_rows = Arc::new(AtomicUsize::new(0));
    let seen = last_rows.clone();

    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Xlsx),
        &cancellation,
        move |progress| {
            seen.store(progress.rows as usize, Ordering::SeqCst);
            from_callback.cancel();
        },
    )
    .expect_err("a cancelled xlsx conversion must not report success");

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(stage_of(&error), "encode");
    assert!(last_rows.load(Ordering::SeqCst) < 100_000);
    assert!(!output.exists());
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}
