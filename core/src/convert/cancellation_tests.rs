use super::*;
use arrow::array::Int32Array;
use arrow::datatypes::{DataType, Field, Schema};
use std::sync::atomic::AtomicUsize;

fn one_row_source(decoded: Arc<AtomicUsize>) -> read::BatchSource {
    let schema: arrow::datatypes::SchemaRef =
        Arc::new(Schema::new(vec![Field::new("id", DataType::Int32, false)]));
    let batch =
        RecordBatch::try_new(schema.clone(), vec![Arc::new(Int32Array::from(vec![1]))]).unwrap();
    read::BatchSource {
        schema,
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
fn the_unpipelined_reader_stops_decoding_at_the_next_batch() {
    let resources = ResourceArbiter::new(1, 1024 * admission::MIB);
    let permit = resources
        .acquire(
            Path::new("inline.csv"),
            OutputFormat::Csv,
            &ConversionCancellation::new(),
        )
        .unwrap();
    assert_eq!(
        resources::current().map(|allocation| allocation.pipeline_depth),
        Some(0),
        "this test needs the inline path a single-core budget selects"
    );

    let decoded = Arc::new(AtomicUsize::new(0));
    let cancellation = ConversionCancellation::new();
    let source = one_row_source(decoded.clone());
    let error = pipelined(
        Path::new("inline.csv"),
        source,
        &cancellation,
        |source| -> Result<(), IqlebError> {
            for batch in source.batches {
                batch?;
                cancellation.cancel();
            }
            Ok(())
        },
    )
    .expect_err("a cancelled inline pipeline must not report success");

    drop(permit);
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(
        decoded.load(Ordering::SeqCst),
        1,
        "the inline reader must not decode a batch after the token is cancelled"
    );
}

#[test]
fn inline_cancellation_during_decode_stops_delivery_but_preserves_read_errors() {
    let path = Path::new("inline.csv");
    let resources = ResourceArbiter::new(1, 1024 * admission::MIB);
    let _permit = resources
        .acquire(path, OutputFormat::Csv, &ConversionCancellation::new())
        .unwrap();
    assert_eq!(resources::current().unwrap().pipeline_depth, 0);
    for fails in [false, true] {
        let cancellation = ConversionCancellation::new();
        let token = cancellation.clone();
        let mut source = one_row_source(Arc::new(AtomicUsize::new(0)));
        source.batches = Box::new(source.batches.map(move |batch| {
            token.cancel();
            if fails {
                Err(IqlebError::ReadFailed {
                    path: "inline.csv".into(),
                    detail: crate::Detail::Foreign("read failed".into()),
                })
            } else {
                batch
            }
        }));
        let error = pipelined(path, source, &cancellation, |mut source| {
            let error = source
                .batches
                .next()
                .unwrap()
                .expect_err("no batch may reach the encoder");
            assert!(source.batches.next().is_none());
            Err::<(), _>(error)
        })
        .unwrap_err();
        if fails {
            assert!(matches!(error, IqlebError::ReadFailed { .. }));
        } else {
            assert!(matches!(
                error,
                IqlebError::Cancelled {
                    stage: "encode",
                    ..
                }
            ));
        }
    }
}
