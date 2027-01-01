mod common;
#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use std::path::{Path, PathBuf};

use common::xls_book::write_xls_sheets;
use common::xls_grid::{number, xls_records};
use peak_alloc::{peak_of, ReallocTrackingAllocator};

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

const MIB: usize = 1 << 20;
const FILES: usize = 4;
const BUDGET_MIB: usize = 2304;
const MARGIN: usize = 32 * MIB;
const ROWS: u32 = 60_000;

fn inputs(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let first = write_xls_sheets(dir, "book0.xls", &[("S", xls_records(ROWS, number))]);
    (0..FILES)
        .map(|index| {
            let book = dir.join(format!("book{index}.xls"));
            if index > 0 {
                std::fs::copy(&first, &book).unwrap();
            }
            (book, dir.join(format!("out{index}.csv")))
        })
        .collect()
}

fn run(items: &[(PathBuf, PathBuf)], jobs: usize) -> usize {
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    let ((), peak) = peak_of(|| {
        let results = iqleb_core::map_conversions(items, jobs, |(input, output)| {
            iqleb_core::convert(input, output, &options, |_| {})
        });
        for result in results {
            result.unwrap();
        }
    });
    peak
}

#[test]
fn concurrent_legacy_reads_hold_no_more_than_one_read_and_stay_within_the_budget() {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MIB.to_string());
    let dir = tempfile::tempdir().unwrap();
    let items = inputs(dir.path());
    let single = run(&items[..1], 1);
    let serial = run(&items[..2], 1);
    let batch = run(&items, 4);
    assert!(
        single > BUDGET_MIB * MIB / 2,
        "one read holds {single} bytes, too little to show an overlap against the budget"
    );
    assert!(
        serial <= single + MARGIN,
        "two reads one after the other hold {serial} bytes against {single} for one"
    );
    assert!(
        batch <= single + MARGIN,
        "four jobs hold {batch} bytes against {single} for one read"
    );
    assert!(
        batch <= BUDGET_MIB * MIB,
        "four jobs hold {batch} bytes above the budget"
    );
}
