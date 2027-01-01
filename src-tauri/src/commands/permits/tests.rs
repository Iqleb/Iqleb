use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::Permits;

#[test]
fn never_more_holders_than_permits_and_every_caller_still_runs() {
    let permits = Permits::new(2);
    let holding = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..16 {
            scope.spawn(|| {
                permits.run(|| {
                    let now = holding.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                    holding.fetch_sub(1, Ordering::SeqCst);
                });
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
    });
    assert_eq!(peak.load(Ordering::SeqCst), 2);
    assert_eq!(done.load(Ordering::SeqCst), 16);
}

#[test]
fn the_permit_is_held_for_as_long_as_the_work_runs() {
    let permits = &Permits::new(1);
    let second_ran = &AtomicBool::new(false);
    let (started, first_started) = mpsc::channel();
    let (release, first_released) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            permits.run(|| {
                started.send(()).expect("started");
                first_released.recv().expect("release");
            });
        });
        first_started.recv().expect("first started");
        let second = scope.spawn(|| permits.run(|| second_ran.store(true, Ordering::SeqCst)));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!second_ran.load(Ordering::SeqCst));
        release.send(()).expect("release first");
        second.join().expect("second");
    });
    assert!(second_ran.load(Ordering::SeqCst));
}

#[test]
fn a_panic_in_the_work_still_releases_the_permit() {
    let permits = Permits::new(1);
    let outcome = catch_unwind(AssertUnwindSafe(|| permits.run(|| panic!("decode failed"))));
    assert!(outcome.is_err());
    let (done, finished) = mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            done.send(permits.run(|| 7)).expect("report");
        });
        assert_eq!(finished.recv_timeout(Duration::from_secs(10)), Ok(7));
    });
}

#[test]
fn a_tight_acquire_release_loop_never_exceeds_the_permits() {
    let permits = Permits::new(2);
    let holding = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..20000 {
                    permits.run(|| {
                        let now = holding.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        std::thread::yield_now();
                        holding.fetch_sub(1, Ordering::SeqCst);
                    });
                }
            });
        }
    });
    assert!(peak.load(Ordering::SeqCst) <= 2);
}
