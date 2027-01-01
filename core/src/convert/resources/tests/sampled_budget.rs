use super::*;

#[test]
fn a_refused_conversion_is_admitted_once_the_sampled_budget_rises() {
    static SOURCE: AtomicUsize = AtomicUsize::new(64 * MIB);
    let resources = ResourceArbiter::with_memory_source(1, || SOURCE.load(Ordering::SeqCst));
    assert!(matches!(
        acquire_csv(&resources),
        Err(IqlebError::NeedsMemory { .. })
    ));
    SOURCE.store(512 * MIB, Ordering::SeqCst);
    let permit = acquire_csv(&resources).unwrap();
    assert_eq!(permit.allocation.memory, 128 * MIB);
    assert_eq!(resources.limits().1, 512 * MIB);
    drop(permit);
    SOURCE.store(64 * MIB, Ordering::SeqCst);
    let refused = resources.map(&[0], 1, |_| acquire_csv(&resources).is_err());
    assert_eq!(refused, [true]);
}

#[test]
fn a_pinned_budget_ignores_the_sampler() {
    static SOURCE: AtomicUsize = AtomicUsize::new(512 * MIB);
    let resources =
        ResourceArbiter::with_parts(1, 64 * MIB, true, || SOURCE.load(Ordering::SeqCst));
    assert!(acquire_csv(&resources).is_err());
    assert_eq!(resources.limits().1, 64 * MIB);
    assert_eq!(resources.map(&[0], 1, |_| resources.limits().1), [64 * MIB]);
    assert!(ResourceArbiter::new(1, 64 * MIB).limits().1 == 64 * MIB);
}

#[test]
fn a_held_permit_survives_a_shrink_and_releases_without_underflow() {
    static SOURCE: AtomicUsize = AtomicUsize::new(512 * MIB);
    let resources = ResourceArbiter::with_memory_source(1, || SOURCE.load(Ordering::SeqCst));
    let permit = acquire_csv(&resources).unwrap();
    resources.memory.store(64 * MIB, Ordering::SeqCst);
    assert_eq!(resources.usage().memory_bytes, 128 * MIB);
    assert!(acquire_csv(&resources).is_err());
    assert_eq!(resources.usage().memory_bytes, 128 * MIB);
    drop(permit);
    assert_eq!(
        resources.usage(),
        ResourceUsage {
            peak_cpu_slots: 1,
            peak_memory_bytes: 128 * MIB,
            ..ResourceUsage::default()
        }
    );
}

#[test]
fn work_after_an_idle_shrink_is_judged_by_the_lower_budget() {
    static SOURCE: AtomicUsize = AtomicUsize::new(512 * MIB);
    let resources = ResourceArbiter::with_memory_source(1, || SOURCE.load(Ordering::SeqCst));
    drop(acquire_csv(&resources).unwrap());
    SOURCE.store(64 * MIB, Ordering::SeqCst);
    assert!(acquire_csv(&resources).is_err());
    assert_eq!(resources.limits().1, 64 * MIB);
    SOURCE.store(256 * MIB, Ordering::SeqCst);
    assert!(acquire_csv(&resources).is_ok());
}

#[test]
fn unreadable_host_memory_admits_a_small_parquet_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("small.csv");
    std::fs::write(&input, "id,name\n1,a\n").unwrap();
    let resources = ResourceArbiter::with_memory_source(1, || memory_from_budget(None));
    let permit = acquire(&resources, &input, OutputFormat::Parquet).unwrap();
    drop(permit);
}

#[test]
fn an_explicit_budget_overrides_unreadable_host_memory() {
    let resources = ResourceArbiter::new(1, 512 * MIB);
    assert_eq!(resources.limits(), (1, 512 * MIB));
    assert_eq!(resources.measure(), 512 * MIB);
}
