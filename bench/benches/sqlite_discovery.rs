#[path = "common/group.rs"]
mod group;

use std::path::Path;
use std::time::Instant;

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use iqleb_core::{convert, ConvertOptions, IqlebError};

use corpus::file_size;
use corpus::measured::{counters, measure_inspect, reset_counters, Counters, MeasuredAllocator};
use group::configured;
use iqleb_bench as corpus;

const PROBE_CHUNK: usize = 400;

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

fn chunked_scan_count(columns: usize) -> usize {
    columns.div_ceil(PROBE_CHUNK) + 1
}

enum Outcome {
    Completed { rows: u64 },
    Rejected,
}

fn measure_point(
    label: &str,
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    columns: usize,
) -> Outcome {
    let input_bytes = file_size(input);

    let (_inspection, discover_ms, _) = measure_inspect(input);
    reset_counters();
    let started = Instant::now();
    match convert(input, output, options, |_| {}) {
        Ok(report) => {
            let elapsed = started.elapsed();
            let Counters {
                allocations,
                allocated,
                peak,
            } = counters();
            eprintln!(
                "sqlite_discovery fixture={label} columns={columns} chunked_scan_count={} \
                 input_bytes={input_bytes} discover_ms={discover_ms:.3} convert_ms={:.3} \
                 peak_rust_bytes={peak} allocations={allocations} allocated_bytes={allocated}",
                chunked_scan_count(columns),
                elapsed.as_secs_f64() * 1000.0,
            );
            Outcome::Completed { rows: report.rows }
        }
        Err(error) => {
            assert!(
                matches!(
                    error,
                    IqlebError::NeedsMemory { .. } | IqlebError::WriteFailed { .. }
                ),
                "{label}: unexpected error variant, got {error:?}"
            );
            eprintln!(
                "sqlite_discovery fixture={label} columns={columns} chunked_scan_count={} \
                 input_bytes={input_bytes} discover_ms={discover_ms:.3} conversion=rejected detail={error:?}",
                chunked_scan_count(columns),
            );
            Outcome::Rejected
        }
    }
}

fn sqlite_discovery_sweep(c: &mut Criterion) {
    let out = corpus::scratch_dir().join("sqlite-discovery-out.parquet");
    let options = ConvertOptions::default();

    let mut group = configured(c, "sqlite_discovery_sweep");

    for &cols in corpus::SQLITE_SWEEP_COLUMN_COUNTS {
        let input = corpus::sqlite_sweep(cols);
        let label = format!("cols_{cols:04}");
        group.throughput(Throughput::Bytes(file_size(&input)));

        match measure_point(&label, &input, &out, &options, cols) {
            Outcome::Completed { rows } => {
                assert_eq!(
                    rows,
                    corpus::SQLITE_WIDE_ROWS as u64,
                    "{label}: unexpected row count"
                );
                group.bench_function(&label, |b| {
                    b.iter(|| {
                        let report =
                            convert(&input, &out, &options, |_| {}).expect("conversion succeeds");
                        std::hint::black_box(report);
                    })
                });
            }
            Outcome::Rejected => {}
        }
    }
    group.finish();
}

criterion_group!(benches, sqlite_discovery_sweep);
criterion_main!(benches);
