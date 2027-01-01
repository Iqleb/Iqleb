#[path = "common/group.rs"]
mod group;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

use corpus::measured::{measure_convert, measure_inspect, MeasuredAllocator};
use corpus::{convert_to, file_size};
use group::configured;
use iqleb_bench as corpus;

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

struct Fixture {
    label: &'static str,
    path: PathBuf,
    source_csv: String,
}

fn fixtures() -> Vec<Fixture> {
    vec![
        Fixture {
            label: "table_repetitive",
            path: corpus::xlsx_shared_table_repetitive(),
            source_csv: corpus::shared_repetitive_source_csv(),
        },
        Fixture {
            label: "table_moderate",
            path: corpus::xlsx_shared_table_moderate(),
            source_csv: corpus::shared_moderate_source_csv(),
        },
        Fixture {
            label: "table_unique",
            path: corpus::xlsx_shared_table_unique(),
            source_csv: corpus::shared_unique_source_csv(),
        },
        Fixture {
            label: "inline_control",
            path: corpus::xlsx_shared_repetitive(),
            source_csv: corpus::shared_repetitive_source_csv(),
        },
    ]
}

fn string_cells(csv: &str) -> Vec<&str> {
    csv.lines()
        .skip(1)
        .flat_map(|line| line.split(',').skip(1))
        .collect()
}

fn check_string_cells(fixture: &Fixture, scratch: &Path) -> (usize, usize) {
    let decoded = scratch.join(format!("shared-{}-decoded.csv", fixture.label));
    let rows = convert_to(&fixture.path, &decoded, OutputFormat::Csv);
    assert_eq!(
        rows,
        corpus::SHARED_STRING_ROWS as u64,
        "{}: unexpected row count",
        fixture.label
    );

    let produced = fs::read_to_string(&decoded).expect("read the decoded csv");
    let actual = string_cells(&produced);
    let expected = string_cells(&fixture.source_csv);
    assert_eq!(
        actual.len(),
        expected.len(),
        "{}: unexpected string-cell count",
        fixture.label
    );
    for (cell, (actual, expected)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(
            actual, expected,
            "{}: string cell {cell} resolved incorrectly",
            fixture.label
        );
    }
    fs::remove_file(&decoded).expect("remove the decoded csv");

    let distinct: BTreeSet<&str> = expected.iter().copied().collect();
    (distinct.len(), distinct.iter().map(|s| s.len()).sum())
}

fn measure(fixture: &Fixture, scratch: &Path) {
    let (distinct, distinct_bytes) = check_string_cells(fixture, scratch);
    let references = string_cells(&fixture.source_csv).len();
    let input_bytes = file_size(&fixture.path);
    let output = scratch.join("shared-strings-out.parquet");

    let (_inspection, discover_ms, discover) = measure_inspect(&fixture.path);
    let run = measure_convert(&fixture.path, &output, &ConvertOptions::default());

    eprintln!(
        "shared_strings fixture={} input_bytes={input_bytes} output_bytes={} \
         string_references={references} distinct_strings={distinct} \
         distinct_string_bytes={distinct_bytes} discover_ms={discover_ms:.3} \
         discover_allocations={} discover_allocated_bytes={} \
         discover_peak_rust_bytes={} convert_ms={:.3} \
         first_progress_ms={} convert_allocations={} \
         convert_allocated_bytes={} convert_peak_rust_bytes={}",
        fixture.label,
        run.report.output_bytes,
        discover.allocations,
        discover.allocated,
        discover.peak,
        run.elapsed_ms,
        run.first_progress_ms,
        run.counters.allocations,
        run.counters.allocated,
        run.counters.peak,
    );
}

fn shared_string_resolution(c: &mut Criterion) {
    let scratch = corpus::scratch_dir();
    let fixtures = fixtures();
    for fixture in &fixtures {
        measure(fixture, &scratch);
    }

    let mut discovery = configured(c, "shared_string_discovery");
    for fixture in &fixtures {
        discovery.throughput(Throughput::Bytes(file_size(&fixture.path)));
        discovery.bench_function(fixture.label, |b| {
            b.iter(|| std::hint::black_box(inspect(&fixture.path, None).expect("inspect succeeds")))
        });
    }
    discovery.finish();

    let output = scratch.join("shared-strings-out.parquet");
    let options = ConvertOptions::default();
    let mut pipeline = configured(c, "shared_string_convert");
    for fixture in &fixtures {
        pipeline.throughput(Throughput::Bytes(file_size(&fixture.path)));
        pipeline.bench_function(fixture.label, |b| {
            b.iter(|| {
                std::hint::black_box(
                    convert(&fixture.path, &output, &options, |_| {})
                        .expect("benchmark conversion succeeds"),
                )
            })
        });
    }
    pipeline.finish();
}

criterion_group!(benches, shared_string_resolution);
criterion_main!(benches);
