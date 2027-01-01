use super::*;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const CHILD: &str = "IQLEB_LEGACY_SLOT_CHILD";
const TEST: &str = "read::guard::legacy_budget_slot::legacy_slot_child";
const THREADS: usize = 4;
const CAP_MIB: u64 = 300;

#[test]
fn legacy_slot_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    let cap = CAP_MIB * 1024 * 1024;
    let seen: Vec<u64> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    let held = acquire_legacy_memory_budget();
                    let now = IN_FLIGHT.fetch_add(1, Ordering::SeqCst) + 1;
                    PEAK.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(50));
                    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
                    held.bytes()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(seen, vec![cap; THREADS]);
    assert_eq!(PEAK.load(Ordering::SeqCst), 1);
}

#[test]
fn parallel_legacy_reads_each_see_the_whole_cap_one_at_a_time() {
    super::budget_source::run_child(TEST, CHILD, "1", &CAP_MIB.to_string());
}

#[test]
fn unreadable_host_is_bounded_for_legacy_readers_and_unbounded_for_the_arbiter() {
    assert_eq!(memory_budget_from(None, || None), 64 * 1024 * 1024);
    let arbiter = crate::convert::resources::memory_from_budget(None);
    assert_eq!(arbiter, usize::MAX);
    let budget = Budget::new(Path::new("a.xls"), u64::try_from(arbiter).unwrap());
    assert_eq!(budget.limit(), u64::MAX);
    assert!(budget.reserve("stage", 1 << 40).is_ok());
}
