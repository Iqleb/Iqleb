use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use iqleb_core::{convert, inspect, ConvertOptions, ConvertReport, Inspection};

pub struct MeasuredAllocator;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED: AtomicUsize = AtomicUsize::new(0);

fn allocated(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Relaxed) + bytes;
    PEAK.fetch_max(live, Relaxed);
    ALLOCATIONS.fetch_add(1, Relaxed);
    ALLOCATED.fetch_add(bytes, Relaxed);
}

unsafe impl GlobalAlloc for MeasuredAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            allocated(layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let replacement = unsafe { System.realloc(pointer, layout, size) };
        if !replacement.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            allocated(size);
        }
        replacement
    }
}

pub struct Counters {
    pub allocations: usize,
    pub allocated: usize,
    pub peak: usize,
}

pub fn reset_counters() {
    PEAK.store(LIVE.load(Relaxed), Relaxed);
    ALLOCATIONS.store(0, Relaxed);
    ALLOCATED.store(0, Relaxed);
}

pub fn counters() -> Counters {
    Counters {
        allocations: ALLOCATIONS.load(Relaxed),
        allocated: ALLOCATED.load(Relaxed),
        peak: PEAK.load(Relaxed),
    }
}

pub fn measure_inspect(input: &Path) -> (Inspection, f64, Counters) {
    reset_counters();
    let started = Instant::now();
    let inspection = inspect(input, None).expect("inspect succeeds");
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    (inspection, elapsed_ms, counters())
}

pub struct MeasuredConversion {
    pub report: ConvertReport,
    pub elapsed_ms: f64,
    pub first_progress_ms: String,
    pub counters: Counters,
}

pub fn measure_convert(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
) -> MeasuredConversion {
    reset_counters();
    let mut first_progress = None;
    let started = Instant::now();
    let report = convert(input, output, options, |_| {
        first_progress.get_or_insert_with(|| started.elapsed());
    })
    .expect("benchmark conversion succeeds");
    let elapsed = started.elapsed();
    let counters = counters();
    MeasuredConversion {
        report,
        elapsed_ms: elapsed.as_secs_f64() * 1000.0,
        first_progress_ms: first_progress
            .map_or_else(|| "none".to_string(), |d| d.as_millis().to_string()),
        counters,
    }
}
