use super::*;

#[test]
fn aggregate_admission_waits_without_holding_partial_grants() {
    for (cpu, memory) in [(2, 2 * FILE_FLOOR), (32, FILE_FLOOR)] {
        wait_for_complete_allocation(cpu, memory);
    }
}

fn wait_for_complete_allocation(cpu: usize, memory: usize) {
    let resources = ResourceArbiter::new(cpu, memory);
    let first = acquire(&resources, "first.csv", OutputFormat::Parquet).unwrap();
    assert!(resources.usage().cpu_slots <= cpu);
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            started_tx.send(()).unwrap();
            let _permit = acquire(&resources, "second.csv", OutputFormat::Parquet).unwrap();
            done_tx.send(()).unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(done_rx.recv_timeout(Duration::from_millis(100)).is_err());
        drop(first);
        done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        worker.join().unwrap();
    });
    let usage = resources.usage();
    assert_eq!((usage.cpu_slots, usage.memory_bytes), (0, 0));
    assert!(usage.peak_cpu_slots <= cpu);
    assert!(usage.peak_memory_bytes <= memory);
}

#[test]
fn failed_memory_admission_and_panics_return_every_permit() {
    let resources = ResourceArbiter::new(1, READER_BYTES);
    let error = acquire(&resources, "large.csv", OutputFormat::Parquet)
        .err()
        .unwrap();
    assert_eq!(error.kind(), "needs-memory");
    assert_eq!(resources.usage(), ResourceUsage::default());
    let result = std::panic::catch_unwind(|| {
        let _permit = acquire(&resources, "small.csv", OutputFormat::Csv).unwrap();
        panic!("per-file failure");
    });
    assert!(result.is_err());
    let permit = acquire(&resources, "sibling.csv", OutputFormat::Csv).unwrap();
    drop(permit);
    assert_eq!(resources.usage().memory_bytes, 0);
    assert_eq!(resources.usage().cpu_slots, 0);
    assert!(current().is_none());
}

#[test]
fn cancelling_releases_a_file_queued_behind_the_process_budget() {
    let resources = ResourceArbiter::new(1, FILE_FLOOR);
    let held = acquire(&resources, "running.csv", OutputFormat::Parquet).unwrap();
    let cancellation = ConversionCancellation::new();
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            started_tx.send(()).unwrap();
            let outcome = resources.acquire(
                Path::new("queued.csv"),
                OutputFormat::Parquet,
                &cancellation,
            );
            done_tx
                .send(outcome.err().map(|error| error.kind()))
                .unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(done_rx.recv_timeout(Duration::from_millis(100)).is_err());
        cancellation.cancel();
        drop(held);
        assert_eq!(
            done_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Some("cancelled"),
            "the queued file must wake and stop instead of taking the released budget"
        );
        worker.join().unwrap();
    });
    assert_eq!(resources.usage().cpu_slots, 0);
    assert_eq!(resources.usage().memory_bytes, 0);
}
