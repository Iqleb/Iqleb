use super::map_parallel;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[test]
fn preserves_input_order() {
    let items: Vec<u64> = (0..100).collect();
    let doubled = map_parallel(&items, 8, |n| n * 2);
    assert_eq!(doubled, (0..100).map(|n| n * 2).collect::<Vec<_>>());
}

#[test]
fn handles_empty_input_and_degenerate_job_counts() {
    assert_eq!(map_parallel::<u64, u64>(&[], 4, |n| *n), Vec::<u64>::new());
    assert_eq!(map_parallel(&[7], 0, |n| n + 1), vec![8]);
    assert_eq!(map_parallel(&[1, 2], 100, |n| n * 10), vec![10, 20]);
}

#[test]
fn never_runs_more_items_at_once_than_the_job_count() {
    let running = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let items: Vec<u64> = (0..12).collect();
    map_parallel(&items, 3, |_| {
        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(25));
        running.fetch_sub(1, Ordering::SeqCst);
    });
    assert_eq!(peak.load(Ordering::SeqCst), 3);
}
