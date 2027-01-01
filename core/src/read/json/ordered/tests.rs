use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;

fn counting(blocks: usize, bytes: usize) -> impl FnMut() -> Option<(usize, usize)> + Send {
    let mut next = 0;
    move || {
        next += 1;
        (next <= blocks).then_some((next - 1, bytes))
    }
}

#[test]
fn results_keep_the_order_of_their_blocks_for_any_worker_count() {
    for workers in [1, 2, 4] {
        let results: Vec<usize> = Ordered::start(workers, counting(200, 1), |block| {
            if block % 7 == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
            block * 3
        })
        .collect();
        assert_eq!(results, (0..200).map(|n| n * 3).collect::<Vec<_>>());
    }
}

fn peak_held(bytes: usize) -> usize {
    let made = Arc::new(AtomicUsize::new(0));
    let counted = made.clone();
    let mut results = Ordered::start(4, counting(40, bytes), move |_| {
        counted.fetch_add(1, Ordering::SeqCst)
    });
    let mut peak = 0;
    let mut taken = 0;
    while results.next().is_some() {
        taken += 1;
        std::thread::sleep(Duration::from_millis(5));
        peak = peak.max(made.load(Ordering::SeqCst) + 1 - taken);
    }
    assert_eq!(taken, 40);
    peak
}

#[test]
fn finished_blocks_wait_within_a_count_and_a_byte_limit() {
    assert!((2..=4 + SPARE_BLOCKS).contains(&peak_held(1)));
    assert!(peak_held(IN_FLIGHT_BYTES / 2) <= 2);
    assert_eq!(peak_held(2 * IN_FLIGHT_BYTES), 1);
}

#[test]
fn a_panic_reaches_the_reader_in_order() {
    for workers in [1, 3] {
        let mut results = Ordered::start(workers, counting(20, 1), |block| {
            assert!(block != 5, "block five");
            block
        });
        for expected in 0..5 {
            assert_eq!(results.next(), Some(expected));
        }
        assert!(catch_unwind(AssertUnwindSafe(|| results.next())).is_err());
    }
}

#[test]
fn a_panic_while_producing_reaches_the_reader() {
    for workers in [1, 3] {
        let mut left = 3;
        let mut results = Ordered::start(
            workers,
            move || {
                left -= 1;
                assert!(left > 0, "no more input");
                Some(((), 1))
            },
            |()| (),
        );
        assert_eq!((results.next(), results.next()), (Some(()), Some(())));
        assert!(catch_unwind(AssertUnwindSafe(|| results.next())).is_err());
        assert_eq!(results.next(), None);
    }
}

#[test]
fn dropping_early_stops_every_worker() {
    let mut results = Ordered::start(4, counting(usize::MAX, 1), |block| block);
    assert_eq!(results.next(), Some(0));
    let shared = Arc::downgrade(&results.shared);
    drop(results);
    assert!(shared.upgrade().is_none());
}
