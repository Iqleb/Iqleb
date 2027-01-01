#[path = "common/group.rs"]
mod group;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use iqleb_core::{convert, map_conversions, ConvertOptions, ConvertReport, OutputFormat};

use corpus::measured::{
    counters, measure_convert, measure_inspect, reset_counters, MeasuredAllocator,
};
use corpus::{convert_to, file_size};
use group::configured;
use iqleb_bench as corpus;

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

fn run(input: &Path, output: &Path, options: &ConvertOptions) {
    let report = convert(input, output, options, |_| {}).expect("benchmark conversion succeeds");
    std::hint::black_box(report);
}

fn measure(label: &str, input: &Path, output: &Path, options: &ConvertOptions) -> ConvertReport {
    let input_bytes = file_size(input);

    let (_inspection, discover_ms, _) = measure_inspect(input);
    let run = measure_convert(input, output, options);

    eprintln!(
        "baseline fixture={label} input_bytes={input_bytes} output_bytes={} \
         discover_ms={discover_ms:.3} convert_ms={:.3} decode_write_proxy_ms={:.3} \
         first_progress_ms={} peak_rust_bytes={} allocations={} \
         allocated_bytes={}",
        run.report.output_bytes,
        run.elapsed_ms,
        (run.elapsed_ms - discover_ms).max(0.0),
        run.first_progress_ms,
        run.counters.peak,
        run.counters.allocations,
        run.counters.allocated,
    );

    run.report
}

fn baseline_fixtures(c: &mut Criterion) {
    let fixtures: Vec<(&str, PathBuf, usize)> = vec![
        ("wide_json", corpus::json_wide(), corpus::WIDE_JSON_ROWS),
        (
            "sqlite_wide",
            corpus::sqlite_wide(),
            corpus::SQLITE_WIDE_ROWS,
        ),
        ("long_csv", corpus::long_csv(), corpus::LONG_ROWS),
        ("json", corpus::json_records(), corpus::JSON_ROWS),
        ("xlsx", corpus::xlsx(), corpus::XLSX_ROWS),
        ("sparse_json", corpus::json_sparse(), corpus::SPARSE_ROWS),
        ("nested_json", corpus::json_nested(), corpus::NESTED_ROWS),
        ("skewed_json", corpus::json_skewed(), corpus::SKEWED_ROWS),
        ("json_gz", corpus::json_records_gz(), corpus::JSON_ROWS),
        (
            "jsonl_zst",
            corpus::json_records_jsonl_zst(),
            corpus::JSON_ROWS,
        ),
        (
            "xlsx_shared_repetitive",
            corpus::xlsx_shared_repetitive(),
            corpus::SHARED_STRING_ROWS,
        ),
        (
            "xlsx_shared_unique",
            corpus::xlsx_shared_unique(),
            corpus::SHARED_STRING_ROWS,
        ),
        (
            "sqlite_narrow",
            corpus::sqlite_narrow(),
            corpus::SQLITE_NARROW_ROWS,
        ),
    ];
    let out = corpus::scratch_dir().join("baseline-out.parquet");
    let options = ConvertOptions::default();

    let mut group = configured(c, "baseline_fixtures");
    for (label, input, expected_rows) in &fixtures {
        group.throughput(Throughput::Bytes(file_size(input)));
        let report = measure(label, input, &out, &options);
        assert_eq!(
            report.rows, *expected_rows as u64,
            "{label}: unexpected row count"
        );
        group.bench_function(*label, |b| b.iter(|| run(input, &out, &options)));
    }
    group.finish();
}

fn run_batch(inputs: &[PathBuf], outputs: &[PathBuf], jobs: usize) -> Vec<Duration> {
    let started = Instant::now();
    map_conversions(&(0..inputs.len()).collect::<Vec<_>>(), jobs, |&i| {
        let report = convert(&inputs[i], &outputs[i], &ConvertOptions::default(), |_| {}).unwrap();
        std::hint::black_box(report);
        started.elapsed()
    })
}

fn concurrent_files(c: &mut Criterion) {
    let directory = corpus::scratch_dir().join("baseline-concurrent");
    fs::create_dir_all(&directory).unwrap();
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get());

    let named: Vec<(&str, PathBuf, usize)> = vec![
        ("long_csv", corpus::long_csv(), corpus::LONG_ROWS),
        ("sparse_json", corpus::json_sparse(), corpus::SPARSE_ROWS),
        ("xlsx", corpus::xlsx(), corpus::XLSX_ROWS),
        (
            "sqlite_narrow",
            corpus::sqlite_narrow(),
            corpus::SQLITE_NARROW_ROWS,
        ),
        ("skewed_json", corpus::json_skewed(), corpus::SKEWED_ROWS),
    ];
    let inputs: Vec<PathBuf> = named.iter().map(|(_, p, _)| p.clone()).collect();
    let outputs: Vec<PathBuf> = named
        .iter()
        .map(|(label, _, _)| directory.join(format!("{label}.parquet")))
        .collect();
    let input_bytes: u64 = inputs.iter().map(|p| file_size(p)).sum();

    reset_counters();
    let started = Instant::now();
    let latencies = run_batch(&inputs, &outputs, jobs);
    let elapsed = started.elapsed();
    let peak = counters().peak;
    let resources = iqleb_core::process_resources();
    let (cpu_limit, memory_limit) = resources.limits();
    let usage = resources.usage();
    eprintln!(
        "baseline concurrent_files files={} jobs={jobs} input_bytes={input_bytes} \
         elapsed_ms={:.3} peak_rust_bytes={peak} peak_reserved_cpu_slots={} \
         peak_reserved_bytes={} first_done_ms={} last_done_ms={}",
        named.len(),
        elapsed.as_secs_f64() * 1000.0,
        usage.peak_cpu_slots,
        usage.peak_memory_bytes,
        latencies.iter().min().unwrap().as_millis(),
        latencies.iter().max().unwrap().as_millis(),
    );
    assert!(usage.peak_cpu_slots <= cpu_limit);
    assert!(usage.peak_memory_bytes <= memory_limit);

    for ((label, _input, expected_rows), output) in named.iter().zip(outputs.iter()) {
        let decoded = output.with_extension("csv");
        let rows = convert_to(output, &decoded, OutputFormat::Csv);
        assert_eq!(
            rows, *expected_rows as u64,
            "{label}: unexpected row count after concurrent batch"
        );
        fs::remove_file(decoded).unwrap();
    }

    let mut group = configured(c, "baseline_concurrent_files");
    group.throughput(Throughput::Bytes(input_bytes));
    group.bench_function("heterogeneous_batch", |b| {
        b.iter(|| std::hint::black_box(run_batch(&inputs, &outputs, jobs)))
    });
    group.finish();
}

criterion_group!(benches, baseline_fixtures, concurrent_files);
criterion_main!(benches);
