use super::*;
use arrow::array::{Int64Array, StringArray, TimestampMicrosecondArray};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use std::sync::mpsc;

fn schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("n", DataType::Int64, true),
        Field::new("s", DataType::Utf8, true),
        Field::new(
            "t",
            DataType::Timestamp(TimeUnit::Microsecond, Some("UTC".into())),
            true,
        ),
    ]))
}

fn batch(start: i64) -> RecordBatch {
    RecordBatch::try_new(
        schema(),
        vec![
            Arc::new(Int64Array::from(vec![Some(start), None, Some(start + 2)])),
            Arc::new(StringArray::from(vec![Some("a"), Some("é"), None])),
            Arc::new(
                TimestampMicrosecondArray::from(vec![Some(start), None, None]).with_timezone("UTC"),
            ),
        ],
    )
    .unwrap()
}

fn failure() -> IqlebError {
    IqlebError::read_ours(
        std::path::Path::new("x.db"),
        "stopped".to_string(),
        crate::Detail::read_interrupted,
    )
}

#[test]
fn spooled_batches_come_back_equal_and_in_order() {
    let sent = vec![batch(1), batch(10), batch(100)];
    let copy = sent.clone();
    let back: Vec<RecordBatch> = spooled(&schema(), |emit| {
        for batch in copy {
            assert!(emit(batch)?);
        }
        Ok(())
    })
    .unwrap()
    .collect::<Result<_, _>>()
    .unwrap();
    assert_eq!(back, sent);
}

#[test]
fn a_fill_that_fails_yields_its_batches_then_its_error() {
    let mut back = spooled(&schema(), |emit| {
        emit(batch(1))?;
        Err(failure())
    })
    .unwrap();
    assert_eq!(back.next().unwrap().unwrap(), batch(1));
    assert_eq!(
        back.next().unwrap().unwrap_err().to_string(),
        failure().to_string()
    );
    assert!(back.next().is_none());
}

#[test]
fn a_fill_that_emits_nothing_yields_nothing() {
    assert!(spooled(&schema(), |_| Ok(())).unwrap().next().is_none());
}

#[test]
fn a_worker_that_starts_runs_the_work_with_the_state() {
    let (tx, rx) = mpsc::channel();
    let worker = spawn_or_return(Builder::new(), 7, move |state| tx.send(state).unwrap()).unwrap();
    worker.join().unwrap();
    assert_eq!(rx.recv().unwrap(), 7);
}

#[test]
fn a_worker_that_cannot_start_returns_the_state_without_running_the_work() {
    let (tx, rx) = mpsc::channel::<u8>();
    let refused = Builder::new().stack_size(usize::MAX / 4);
    let state = spawn_or_return(refused, 7u8, move |state| tx.send(state).unwrap()).unwrap_err();
    assert_eq!(state, 7);
    assert!(rx.recv().is_err());
}
