use super::*;

#[test]
fn run_chunks_preserves_range_order_under_concurrency() {
    use arrow::array::Int64Array;
    use arrow::datatypes::{DataType, Field, Schema};
    use std::sync::atomic::AtomicI64;

    let schema = Arc::new(Schema::new(vec![Field::new("n", DataType::Int64, false)]));
    let ranges: Vec<(u64, u64, usize)> = (0..40).map(|i| (i * 10, i * 10 + 10, 0)).collect();
    let plan = ParallelPlan {
        path: PathBuf::from("input.csv"),
        file: Arc::new(tempfile::tempfile().unwrap()),
        ranges,
        jobs: 8,
    };
    let counter = Arc::new(AtomicI64::new(0));
    let schema_for_decode = schema.clone();
    let (iter, _bytes) = run_chunks(plan, move |(start, _, _), _| {
        let delay = 40 - (start / 10);
        std::thread::sleep(std::time::Duration::from_micros(delay));
        let seq = counter.fetch_add(1, Ordering::SeqCst);
        vec![Ok(RecordBatch::try_new(
            schema_for_decode.clone(),
            vec![Arc::new(Int64Array::from(vec![start as i64, seq]))],
        )
        .unwrap())]
    });
    let batches: Vec<RecordBatch> = iter.map(|b| b.unwrap()).collect();
    assert_eq!(batches.len(), 40);
    for (i, batch) in batches.iter().enumerate() {
        let col = batch
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        assert_eq!(
            col.value(0),
            (i as i64) * 10,
            "range order must be preserved"
        );
    }
}

#[test]
fn delayed_first_chunk_bounds_admission_under_saturated_results() {
    use arrow::array::Int64Array;
    use arrow::datatypes::{DataType, Field, Schema};
    use std::sync::{Condvar, Mutex};
    use std::time::Duration;

    for total in [64, 640] {
        let jobs = 2;
        let window = jobs + CHANNEL_HEADROOM + 2;
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let decode_gate = gate.clone();
        let (claimed_tx, claimed_rx) = mpsc::channel();
        let schema = Arc::new(Schema::new(vec![Field::new("n", DataType::Int64, false)]));
        let plan = ParallelPlan {
            path: PathBuf::from("delayed.csv"),
            file: Arc::new(tempfile::tempfile().unwrap()),
            ranges: (0..total)
                .map(|i| {
                    (
                        i as u64 * 10_000,
                        i as u64 * 10_000 + 1 + (i as u64 % 4) * 512,
                        0,
                    )
                })
                .collect(),
            jobs,
        };
        let (iter, _) = start_chunks(plan, move |(start, _, _), _| {
            let start = start / 10_000;
            claimed_tx.send(start as usize).unwrap();
            if start == 0 {
                let (lock, wake) = &*decode_gate;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = wake.wait(released).unwrap();
                }
            }
            vec![Ok(RecordBatch::try_new(
                schema.clone(),
                vec![Arc::new(Int64Array::from(vec![
                    start as i64;
                    1024 + start as usize % 4
                        * 1024
                ]))],
            )
            .unwrap())]
        });
        let credits = iter.credits.clone();
        let release = crate::convert::admission::ReleaseGate(gate);
        let mut claimed = Vec::new();
        while !claimed.contains(&(window - 1)) || !claimed.contains(&0) {
            claimed.push(claimed_rx.recv_timeout(Duration::from_secs(5)).unwrap());
        }
        let (done_tx, done_rx) = mpsc::channel();
        let consumer = std::thread::spawn(move || {
            let values = iter
                .map(|b| {
                    let batch = b.unwrap();
                    batch
                        .column(0)
                        .as_any()
                        .downcast_ref::<Int64Array>()
                        .unwrap()
                        .value(0)
                })
                .collect::<Vec<_>>();
            done_tx.send(values).unwrap();
        });
        let escaped = claimed_rx.recv_timeout(Duration::from_millis(200)).ok();
        let stalled = credits.snapshot();
        drop(release);
        let values = done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("ordered retirement stalled");
        consumer.join().unwrap();
        let expected_bytes = (0..window)
            .map(|i| chunk_charge(0, 1 + (i as u64 % 4) * 512).unwrap())
            .sum::<usize>();
        assert_eq!((stalled.0, stalled.1), (window, expected_bytes));
        let (live_count, live_bytes, peak_count, peak_bytes) = credits.snapshot();
        assert_eq!((live_count, live_bytes), (0, 0));
        assert!(peak_count <= window && peak_bytes <= TEXT_MEMORY_BYTES - PLAN_BYTES);
        assert_eq!(values, (0..total as i64).collect::<Vec<_>>());
        assert_eq!(
            escaped, None,
            "future work escaped the {window}-chunk window before range 0 retired"
        );
    }
}

#[test]
fn run_chunks_turns_a_worker_panic_into_a_read_error() {
    let plan = ParallelPlan {
        path: PathBuf::from("input.csv"),
        file: Arc::new(tempfile::tempfile().unwrap()),
        ranges: vec![(0, 10, 0), (10, 20, 0)],
        jobs: 2,
    };
    let (mut batches, _bytes) = run_chunks(plan, |(start, _, _), _| {
        if start == 0 {
            panic!("intentional text worker panic");
        }
        Vec::new()
    });

    let err = batches
        .next()
        .expect("worker failure")
        .expect_err("worker panic must not look like EOF");
    assert_eq!(err.kind(), "read-failed");
    assert!(err.to_string().contains("parallel text worker panicked"));
}
