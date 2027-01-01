use super::*;
use crate::read::guard::acquire_legacy_memory_budget;

static READINGS: AtomicUsize = AtomicUsize::new(0);
const SAMPLED: usize = 777 * MIB;

fn counting_sampler() -> usize {
    READINGS.fetch_add(1, Ordering::SeqCst);
    SAMPLED
}

fn readings_for(outputs: usize, jobs: usize) -> (usize, Vec<u64>) {
    READINGS.store(0, Ordering::SeqCst);
    let resources = ResourceArbiter::with_memory_source(jobs, counting_sampler);
    let before = READINGS.load(Ordering::SeqCst);
    let items: Vec<usize> = (0..outputs).collect();
    let seen = resources.map(&items, jobs, |_| {
        let permit = acquire_csv(&resources).unwrap();
        let legacy = acquire_legacy_memory_budget().bytes();
        drop(permit);
        legacy
    });
    (READINGS.load(Ordering::SeqCst) - before, seen)
}

#[test]
fn a_batch_takes_one_host_reading_however_many_outputs_it_has() {
    if std::env::var_os("IQLEB_MEMORY_BUDGET_MB").is_some() {
        return;
    }
    let (few, seen_few) = readings_for(8, 1);
    let (many, seen_many) = readings_for(32, 1);
    assert_eq!((few, many), (1, 1));
    assert!(seen_few
        .iter()
        .chain(&seen_many)
        .all(|&bytes| bytes == SAMPLED as u64));
}
