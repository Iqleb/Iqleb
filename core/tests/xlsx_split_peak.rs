#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::io::{BufWriter, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, OutputFormat, TableSplit};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const PEAK_CEILING: usize = 32 * 1024 * 1024;

fn table(dir: &Path, rows: usize) -> PathBuf {
    let path = dir.join(format!("{rows}.csv"));
    let mut out = BufWriter::new(std::fs::File::create(&path).unwrap());
    writeln!(out, "id,name,amount").unwrap();
    for row in 0..rows {
        writeln!(out, "{row},customer {},{}.25", row % 1_000, row % 9_973).unwrap();
    }
    out.flush().unwrap();
    path
}

fn split_peak(rows: usize, rows_per_sheet: u32) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let input = table(dir.path(), rows);
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: NonZeroU32::new(rows_per_sheet).map(TableSplit::Rows),
        ..Default::default()
    };
    let output = input.with_extension("xlsx");
    let (report, peak) = peak_of(|| convert(&input, &output, &options, |_| {}).unwrap());
    assert_eq!(report.rows, rows as u64);
    println!("{rows} rows, {rows_per_sheet} per sheet: peak {peak} bytes");
    peak
}

#[test]
fn peak_memory_does_not_follow_the_rows() {
    let small = split_peak(400_000, 20_000);
    let large = split_peak(1_600_000, 80_000);
    assert!(
        large < small + small / 2,
        "peak grew from {small} to {large}"
    );
    assert!(large < PEAK_CEILING, "{large}");
}

#[test]
#[ignore = "writes ten million rows; run by hand in release"]
fn ten_million_rows_stay_under_the_ceiling() {
    let peak = split_peak(10_000_000, 1_048_575);
    assert!(peak < PEAK_CEILING, "{peak}");
}
