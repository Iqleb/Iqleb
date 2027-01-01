use super::*;
use std::path::Path;
use std::sync::{Arc, Barrier};

fn budget(limit: u64) -> Budget {
    Budget::new(Path::new("a.csv"), limit)
}

#[test]
fn exact_limit_passes_and_limit_plus_one_is_refused() {
    let budget = budget(100);
    let held = budget.reserve("stage", 100).unwrap();
    assert_eq!(held.bytes(), 100);
    assert_eq!(budget.used(), 100);
    let error = budget.reserve("stage", 1).err().unwrap();
    assert_eq!(error.kind(), "needs-memory");
    assert_eq!(budget.used(), 100);
}

#[test]
fn single_charge_of_limit_plus_one_is_refused() {
    let error = budget(100).reserve("stage", 101).err().unwrap();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn extreme_charges_are_refused_without_overflow() {
    let budget = budget(100);
    let held = budget.reserve("stage", 60).unwrap();
    assert!(budget.reserve("stage", u64::MAX).is_err());
    assert_eq!(budget.used(), 60);
    drop(held);
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_full_unbounded_budget_refuses_instead_of_wrapping() {
    let unbounded = Budget::new(Path::new("a.csv"), u64::MAX);
    let held = unbounded.reserve("stage", u64::MAX).unwrap();
    assert_eq!(unbounded.used(), u64::MAX);
    assert_eq!(
        unbounded.reserve("stage", 1).err().unwrap().kind(),
        "needs-memory"
    );
    assert_eq!(unbounded.used(), u64::MAX);
    drop(held);
    assert_eq!(unbounded.used(), 0);
}

fn detail_of(error: crate::IqlebError) -> (String, crate::Detail) {
    match error {
        crate::IqlebError::NeedsMemory { path, detail } => (path, detail),
        other => panic!("expected needs-memory, got {other:?}"),
    }
}

#[test]
fn refusal_names_the_file_the_stage_and_the_figures_in_order() {
    let (path, detail) = detail_of(
        budget(2 * 1024 * 1024)
            .reserve("row group", 5 * 1024 * 1024)
            .err()
            .unwrap(),
    );
    assert_eq!(path, "a.csv");
    assert_eq!(detail.tag(), Some("memory-requirement"));
    assert_eq!(
        detail.params(),
        vec![
            ("stage", "row group".to_string()),
            ("requiredMib", "5".to_string()),
            ("limitMib", "2".to_string()),
        ]
    );
    assert_eq!(
        detail.to_string(),
        "row group requires 5 MiB; limit is 2 MiB"
    );
}

#[test]
fn refusal_reports_the_cumulative_figure_not_the_last_charge() {
    let mib = 1024 * 1024;
    let budget = budget(10 * mib);
    let first = budget.reserve("first", 6 * mib).unwrap();
    let (_, detail) = detail_of(budget.reserve("second", 6 * mib).err().unwrap());
    assert_eq!(
        detail.params(),
        vec![
            ("stage", "second".to_string()),
            ("requiredMib", "12".to_string()),
            ("limitMib", "10".to_string()),
        ]
    );
    assert_eq!(budget.used(), 6 * mib);
    drop(first);
}

#[test]
fn clones_share_one_counter() {
    let first = budget(100);
    let second = first.clone();
    let _a = first.reserve("stage", 60).unwrap();
    assert!(second.reserve("stage", 41).is_err());
    let _b = second.reserve("stage", 40).unwrap();
    assert_eq!(first.used(), 100);
    assert_eq!(first.limit(), 100);
}

#[test]
fn concurrent_charges_cannot_exceed_the_limit() {
    let budget = budget(1000);
    let barrier = Arc::new(Barrier::new(8));
    let held: Vec<Vec<Charge>> = (0..8)
        .map(|_| {
            let budget = budget.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                (0..200)
                    .filter_map(|_| budget.reserve("stage", 1).ok())
                    .collect::<Vec<_>>()
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();
    assert_eq!(held.iter().map(Vec::len).sum::<usize>(), 1000);
    assert_eq!(budget.used(), 1000);
    drop(held);
    assert_eq!(budget.used(), 0);
}

#[test]
fn dropping_one_charge_releases_only_its_own_bytes() {
    let budget = budget(100);
    let first = budget.reserve("stage", 30).unwrap();
    let second = budget.reserve("stage", 40).unwrap();
    drop(first);
    assert_eq!(budget.used(), 40);
    assert!(budget.reserve("stage", 61).is_err());
    drop(second);
    assert_eq!(budget.used(), 0);
}
