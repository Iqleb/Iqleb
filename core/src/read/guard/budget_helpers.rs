use super::*;
use std::io::Cursor;
use std::path::Path;

fn budget(limit: u64) -> Budget {
    Budget::new(Path::new("a.bin"), limit)
}

fn kind<T>(result: Result<T, crate::IqlebError>) -> &'static str {
    result.err().map_or("ok", |error| error.kind())
}

#[test]
fn vec_at_the_limit_passes_and_one_over_is_refused() {
    let budget = budget(64);
    let buffer = charged_vec::<u64>(&budget, "s", 8).unwrap();
    assert!(buffer.capacity() >= 8);
    assert!(buffer.is_empty());
    assert_eq!(buffer.charge().bytes(), 64);
    assert_eq!(budget.used(), 64);
    assert_eq!(kind(charged_vec::<u8>(&budget, "s", 1)), "needs-memory");
    assert_eq!(
        kind(charged_vec::<u64>(&self::budget(64), "s", 9)),
        "needs-memory"
    );
    drop(buffer);
    assert_eq!(budget.used(), 0);
}

#[test]
fn vec_element_size_overflow_is_refused() {
    let budget = budget(u64::MAX);
    assert_eq!(
        kind(charged_vec::<u64>(&budget, "s", u64::MAX)),
        "needs-memory"
    );
    assert_eq!(
        kind(charged_vec::<u32>(&budget, "s", usize::MAX as u64)),
        "needs-memory"
    );
    assert_eq!(budget.used(), 0);
}

#[test]
fn vec_of_zero_sized_items_charges_nothing() {
    let budget = budget(0);
    let buffer = charged_vec::<()>(&budget, "s", u64::MAX).unwrap();
    assert_eq!(buffer.charge().bytes(), 0);
    assert_eq!(budget.used(), 0);
}

#[test]
fn allocation_failure_is_a_refusal_and_is_released() {
    let budget = budget(u64::MAX);
    assert_eq!(
        kind(charged_vec::<u8>(&budget, "s", i64::MAX as u64)),
        "needs-memory"
    );
    assert_eq!(budget.used(), 0);
}

#[test]
fn repeat_at_the_limit_passes_and_one_over_is_refused() {
    let budget = budget(100);
    let held = charged_repeat(&budget, "s", 10, 10).unwrap();
    assert_eq!(held.bytes(), 100);
    assert_eq!(kind(charged_repeat(&budget, "s", 1, 1)), "needs-memory");
    assert_eq!(
        kind(charged_repeat(&self::budget(100), "s", 10, 11)),
        "needs-memory"
    );
    drop(held);
    assert_eq!(budget.used(), 0);
}

#[test]
fn repeat_overflow_is_refused() {
    let budget = budget(u64::MAX);
    assert_eq!(
        kind(charged_repeat(&budget, "s", u64::MAX, 2)),
        "needs-memory"
    );
    assert_eq!(
        kind(charged_repeat(&budget, "s", 2, u64::MAX)),
        "needs-memory"
    );
    assert_eq!(
        kind(charged_repeat(
            &budget,
            "s",
            usize::MAX as u64,
            usize::MAX as u64
        )),
        "needs-memory"
    );
    assert_eq!(budget.used(), 0);
    let message = charged_repeat(&budget, "s", u64::MAX, 2)
        .err()
        .unwrap()
        .to_string();
    assert!(!message.contains("requires 0 MiB"), "{message}");
    assert_eq!(
        charged_repeat(&budget, "s", 0, u64::MAX).unwrap().bytes(),
        0
    );
}

#[test]
fn read_exact_at_the_limit_passes_and_one_over_is_refused() {
    let budget = budget(4);
    let data = charged_read_exact(&mut Cursor::new(b"abcdef"), &budget, "s", 4).unwrap();
    assert_eq!(&data[..], b"abcd");
    assert_eq!(budget.used(), 4);
    let mut reader = Cursor::new(b"abcdef");
    assert_eq!(
        kind(charged_read_exact(&mut reader, &budget, "s", 1)),
        "needs-memory"
    );
    assert_eq!(reader.position(), 0);
    assert_eq!(
        kind(charged_read_exact(
            &mut Cursor::new(b"abcdef"),
            &self::budget(4),
            "s",
            5
        )),
        "needs-memory"
    );
    drop(data);
    assert_eq!(budget.used(), 0);
}

#[test]
fn read_exact_with_huge_count_never_reads_or_allocates() {
    let budget = budget(1024);
    let mut reader = Cursor::new(b"abc");
    assert_eq!(
        kind(charged_read_exact(&mut reader, &budget, "s", u64::MAX)),
        "needs-memory"
    );
    assert_eq!(
        kind(charged_read_exact(
            &mut reader,
            &budget,
            "s",
            usize::MAX as u64
        )),
        "needs-memory"
    );
    assert_eq!(reader.position(), 0);
    assert_eq!(budget.used(), 0);
}

#[test]
fn read_exact_short_input_is_an_io_error_and_is_released() {
    let budget = budget(100);
    let error = charged_read_exact(&mut Cursor::new(b"abc"), &budget, "s", 4)
        .err()
        .unwrap();
    assert_eq!(error.kind(), "io");
    assert_eq!(budget.used(), 0);
}

#[test]
fn read_exact_of_zero_bytes_is_empty() {
    let budget = budget(0);
    let data = charged_read_exact(&mut Cursor::new(b""), &budget, "s", 0).unwrap();
    assert!(data.is_empty());
}

#[test]
fn a_thousand_dropped_batches_never_refuse_and_leave_nothing_charged() {
    let mib = 1024 * 1024;
    let budget = budget(256 * mib);
    for _ in 0..1000 {
        let mut batch = charged_vec::<u8>(&budget, "batch", mib).unwrap();
        batch.push(1);
        assert_eq!(budget.used(), mib);
    }
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_charged_value_moved_to_another_thread_releases_on_drop_there() {
    let budget = budget(64);
    let buffer = charged_vec::<u8>(&budget, "s", 64).unwrap();
    std::thread::spawn(move || {
        assert_eq!(buffer.charge().bytes(), 64);
        drop(buffer);
    })
    .join()
    .unwrap();
    assert_eq!(budget.used(), 0);
}

#[test]
fn keeping_a_charge_for_the_whole_conversion_leaves_it_charged() {
    let budget = budget(64);
    let mut buffer = charged_vec::<u8>(&budget, "s", 32)
        .unwrap()
        .keep_charged_for_the_whole_conversion();
    buffer.push(1);
    drop(buffer);
    assert_eq!(budget.used(), 32);
    assert!(charged_vec::<u8>(&budget, "s", 33).is_err());
    let clone = budget.clone();
    drop(budget);
    assert_eq!(clone.used(), 32);
}

#[test]
fn keeping_a_charge_does_not_keep_the_budget_alive() {
    let budget = budget(64);
    let weak = std::sync::Arc::downgrade(&budget.shared);
    let buffer = charged_vec::<u8>(&budget, "s", 32)
        .unwrap()
        .keep_charged_for_the_whole_conversion();
    assert_eq!(budget.used(), 32);
    drop(budget);
    assert!(weak.upgrade().is_none());
    drop(buffer);
}
