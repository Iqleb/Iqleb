use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::Cursor;
use std::path::Path;

thread_local! {
    static LARGEST: Cell<usize> = const { Cell::new(0) };
    static FAIL_FROM: Cell<usize> = const { Cell::new(usize::MAX) };
}

struct Probe;

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.with(|largest| largest.set(largest.get().max(layout.size())));
        if layout.size() >= FAIL_FROM.with(Cell::get) {
            return std::ptr::null_mut();
        }
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LARGEST.with(|largest| largest.set(largest.get().max(new_size)));
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static PROBE: Probe = Probe;

const HUGE: u64 = 1 << 40;

pub(in crate::read) fn largest_request_during(action: impl FnOnce()) -> usize {
    LARGEST.with(|largest| largest.set(0));
    action();
    LARGEST.with(Cell::get)
}

#[test]
fn a_refused_vec_never_asks_the_allocator_for_the_size() {
    let budget = Budget::new(Path::new("a.bin"), 1024);
    let largest = largest_request_during(|| {
        assert!(charged_vec::<u8>(&budget, "s", HUGE).is_err());
    });
    assert!(largest < 1 << 30, "allocator was asked for {largest} bytes");
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_refused_read_never_asks_the_allocator_for_the_size() {
    let budget = Budget::new(Path::new("a.bin"), 1024);
    let largest = largest_request_during(|| {
        assert!(charged_read_exact(&mut Cursor::new(b"abc"), &budget, "s", HUGE).is_err());
    });
    assert!(largest < 1 << 30, "allocator was asked for {largest} bytes");
}

#[test]
fn an_accepted_vec_asks_the_allocator_for_exactly_its_size() {
    let budget = Budget::new(Path::new("a.bin"), 1 << 20);
    let mut kept = None;
    let largest = largest_request_during(|| {
        kept = Some(charged_vec::<u8>(&budget, "s", 4096).unwrap());
    });
    assert!(largest >= 4096, "allocator was asked for {largest} bytes");
    assert_eq!(kept.unwrap().capacity(), 4096);
}

#[test]
fn an_allocation_failure_after_a_passing_charge_reports_the_bytes_asked_for() {
    let mib = 1024 * 1024usize;
    let budget = Budget::new(Path::new("a.bin"), 1024 * mib as u64);
    FAIL_FROM.with(|from| from.set(mib));
    let result = charged_vec::<u8>(&budget, "row group", 2 * mib as u64);
    FAIL_FROM.with(|from| from.set(usize::MAX));
    let (path, detail) = match result.err().unwrap() {
        crate::IqlebError::NeedsMemory { path, detail } => (path, detail),
        other => panic!("expected needs-memory, got {other:?}"),
    };
    assert_eq!(path, "a.bin");
    assert_eq!(
        detail.params(),
        vec![
            ("stage", "row group".to_string()),
            ("requiredMib", "2".to_string()),
            ("limitMib", "1024".to_string()),
        ]
    );
    assert_eq!(budget.used(), 0);
}
