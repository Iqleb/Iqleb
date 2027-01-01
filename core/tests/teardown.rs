use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use arrow::array::Int32Array;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use arrow::record_batch::RecordBatch;
use iqleb_core::teardown::{pipelined, BatchSource, TempOutput, PIPELINE_DEPTH};
use iqleb_core::{ConversionCancellation, Detail, IqlebError};

fn test_schema() -> SchemaRef {
    Arc::new(Schema::new(vec![Field::new("id", DataType::Int32, false)]))
}

fn single_row_batch(schema: &SchemaRef) -> RecordBatch {
    RecordBatch::try_new(schema.clone(), vec![Arc::new(Int32Array::from(vec![1]))]).unwrap()
}

fn source(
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

fn temp_files_in(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .any(|entry| entry.file_name().to_string_lossy().contains("iqleb-tmp"))
}

struct DropFlag(Arc<AtomicBool>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn pipeline_refuses_oversized_arrow_backing_before_pulling_more_batches() {
    let schema = test_schema();
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(Int32Array::from(vec![0; 64 * 1024 * 1024 / 4]))],
    )
    .unwrap()
    .slice(0, 1);
    let pulls = Arc::new(AtomicUsize::new(0));
    let reader_pulls = pulls.clone();
    let source = source(
        schema,
        std::iter::from_fn(move || {
            reader_pulls.fetch_add(1, Ordering::SeqCst);
            Some(Ok(batch.clone()))
        }),
    );
    let error = pipelined(
        Path::new("oversized.arrow"),
        source,
        &ConversionCancellation::new(),
        |source| {
            for batch in source.batches {
                let _ = batch?;
            }
            Ok(())
        },
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::NeedsMemory { ref path, .. } if path == "oversized.arrow"));
    assert_eq!(pulls.load(Ordering::SeqCst), 1);
}

#[test]
fn reader_iterator_panic_returns_typed_error_and_cleans_up_temp() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output.parquet");
    let schema = test_schema();

    let panicking_batches = std::iter::from_fn(|| {
        panic!("synthetic reader batch iterator panic");
    });

    let source = source(schema, panicking_batches);

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let temp = TempOutput::reserve(&output).map_err(|e| IqlebError::WriteFailed {
            path: output.display().to_string(),
            detail: Detail::Foreign(e.to_string()),
        })?;
        pipelined(&output, source, &ConversionCancellation::new(), |source| {
            for batch in source.batches {
                let _ = batch?;
            }
            temp.commit(&output)?;
            Ok(())
        })
    }));

    assert!(
        !temp_files_in(dir.path()),
        "temporary file must be cleaned up on reader panic"
    );

    let conv_result = outcome.expect("conversion must not unwind into caller on reader panic");
    assert!(
        conv_result.is_err(),
        "expected typed IqlebError failure on reader panic"
    );
}

#[test]
fn early_writer_error_with_full_reader_queue_terminates_deterministically() {
    let schema = test_schema();
    let batch = single_row_batch(&schema);

    let batches = std::iter::repeat_n(batch, PIPELINE_DEPTH * 10).map(Ok);

    let source = source(schema, batches);

    let expected_message = "early writer failure";
    let (done_tx, done_rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let result = pipelined::<()>(
            Path::new("input.parquet"),
            source,
            &ConversionCancellation::new(),
            |_source| {
                Err(IqlebError::WriteFailed {
                    path: "output.parquet".to_string(),
                    detail: Detail::Foreign(expected_message.to_string()),
                })
            },
        );
        let _ = done_tx.send(result);
    });

    let result = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("pipeline teardown deadlocked or hung on early writer failure");

    assert!(
        result.is_err(),
        "expected early writer error to be returned"
    );
    let err = result.unwrap_err();
    assert!(
        err.to_string().contains(expected_message),
        "unexpected error message: {err}"
    );
}

#[test]
fn writer_that_retains_the_queue_still_terminates() {
    let schema = test_schema();
    let batch = single_row_batch(&schema);
    let batches = std::iter::repeat_n(batch, PIPELINE_DEPTH * 10).map(Ok);

    let source = source(schema, batches);

    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = pipelined(
            Path::new("input.parquet"),
            source,
            &ConversionCancellation::new(),
            |source| {
                let mut batches = source.batches;
                let _first = batches.next();
                Ok(batches)
            },
        );
        let _ = done_tx.send(result.map(|_| ()));
    });

    let result = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("pipeline teardown hung on a writer that stopped draining the queue");
    assert!(result.is_ok(), "unexpected failure: {:?}", result.err());
}

#[test]
fn reader_panic_fails_the_conversion_even_when_the_writer_ignores_batch_errors() {
    let schema = test_schema();
    let batch = single_row_batch(&schema);

    let count = Arc::new(AtomicUsize::new(0));
    let batches = std::iter::from_fn(move || {
        if count.fetch_add(1, Ordering::SeqCst) == 0 {
            Some(Ok(batch.clone()))
        } else {
            panic!("synthetic reader panic after one batch");
        }
    });

    let source = source(schema, batches);

    let result = pipelined(
        Path::new("input.parquet"),
        source,
        &ConversionCancellation::new(),
        |source| {
            let mut rows = 0usize;
            for batch in source.batches {
                rows += batch.map(|batch| batch.num_rows()).unwrap_or(0);
            }
            Ok(rows)
        },
    );

    let err = result.expect_err("a stream truncated by a reader panic must not report success");
    assert!(
        err.to_string().contains("panicked"),
        "unexpected error message: {err}"
    );
    assert!(
        err.to_string().contains("input.parquet"),
        "the source path must be preserved: {err}"
    );
}

#[test]
fn a_failed_attempt_releases_its_reader_and_temp_before_a_retry() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("output.parquet");
    let schema = test_schema();
    let batch = single_row_batch(&schema);

    let reader_dropped = Arc::new(AtomicBool::new(false));
    let flag = DropFlag(reader_dropped.clone());
    let batches = std::iter::repeat_n(batch.clone(), PIPELINE_DEPTH * 10).map(move |batch| {
        let _held = &flag;
        Ok(batch)
    });

    let temp = TempOutput::reserve(&output).unwrap();
    let failed = pipelined::<()>(
        Path::new("input.parquet"),
        source(schema.clone(), batches),
        &ConversionCancellation::new(),
        |_source| {
            Err(IqlebError::WriteFailed {
                path: output.display().to_string(),
                detail: Detail::Foreign("write failed".to_string()),
            })
        },
    );
    drop(temp);

    assert!(failed.is_err(), "expected the first attempt to fail");
    assert!(
        reader_dropped.load(Ordering::SeqCst),
        "the reader must be joined and released before the attempt returns"
    );
    assert!(
        !temp_files_in(dir.path()),
        "the failed attempt must not leave a temporary file behind"
    );

    let temp = TempOutput::reserve(&output).unwrap();
    let rows = pipelined(
        Path::new("input.parquet"),
        source(schema, std::iter::once(Ok(batch))),
        &ConversionCancellation::new(),
        |source| {
            let mut rows = 0usize;
            for batch in source.batches {
                rows += batch?.num_rows();
            }
            Ok(rows)
        },
    )
    .expect("the retry must not race the abandoned attempt");
    temp.commit(&output).unwrap();

    assert_eq!(rows, 1);
    assert!(output.exists(), "the retry must commit its output");
    assert!(!temp_files_in(dir.path()));
}
