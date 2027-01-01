#[path = "common/group.rs"]
mod group;

use std::hint::black_box;
use std::path::Path;

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use iqleb_core::{
    convert, convert_with_resources, Codec, ConvertOptions, OutputFormat, ResourceArbiter,
    DEFAULT_ZSTD_LEVEL,
};

use corpus::file_size;
use group::configured;
use iqleb_bench as corpus;

fn run(input: &Path, output: &Path, options: &ConvertOptions) {
    let report = convert(input, output, options, |_| {}).expect("benchmark conversion succeeds");
    black_box(report);
}

fn run_with(input: &Path, output: &Path, options: &ConvertOptions, resources: &ResourceArbiter) {
    let report = convert_with_resources(input, output, options, resources, |_| {})
        .expect("benchmark conversion succeeds");
    black_box(report);
}

fn to_parquet(c: &mut Criterion) {
    let inputs = [
        ("long_csv", corpus::long_csv()),
        ("wide_csv", corpus::wide_csv()),
        ("numeric_csv", corpus::numeric_csv()),
        ("string_csv", corpus::string_csv()),
        ("json", corpus::json_records()),
        ("xlsx", corpus::xlsx()),
    ];
    let out = corpus::scratch_dir().join("out.parquet");
    let options = ConvertOptions::default();

    let mut group = configured(c, "to_parquet");
    for (label, input) in inputs {
        group.throughput(Throughput::Bytes(file_size(&input)));
        group.bench_function(label, |b| b.iter(|| run(&input, &out, &options)));
    }
    group.finish();
}

fn parquet_codecs(c: &mut Criterion) {
    let codecs = [
        Codec::Snappy,
        Codec::Zstd {
            level: DEFAULT_ZSTD_LEVEL,
        },
        Codec::Gzip,
        Codec::Lz4,
        Codec::None,
    ];
    let inputs = [
        ("numeric_csv", corpus::numeric_csv()),
        ("string_csv", corpus::string_csv()),
    ];
    let out = corpus::scratch_dir().join("codec.parquet");

    let mut group = configured(c, "parquet_codec");
    for (label, input) in &inputs {
        group.throughput(Throughput::Bytes(file_size(input)));
        for codec in codecs {
            let options = ConvertOptions {
                codec,
                ..Default::default()
            };
            group.bench_with_input(BenchmarkId::new(*label, codec), &options, |b, options| {
                b.iter(|| run(input, &out, options))
            });
        }
    }
    group.finish();
}

fn parquet_row_groups(c: &mut Criterion) {
    let codecs = [
        Codec::Zstd {
            level: DEFAULT_ZSTD_LEVEL,
        },
        Codec::Gzip,
    ];
    let inputs = [
        ("numeric_csv", corpus::numeric_csv()),
        ("string_csv", corpus::string_csv()),
    ];
    let out = corpus::scratch_dir().join("rowgroups.parquet");

    let mut group = configured(c, "to_parquet_row_groups");
    for (label, input) in &inputs {
        group.throughput(Throughput::Bytes(file_size(input)));
        for codec in codecs {
            for parquet_jobs in [1, 4] {
                let options = ConvertOptions {
                    codec,
                    row_group_size: 8_192,
                    parquet_jobs: Some(parquet_jobs),
                    ..Default::default()
                };
                group.bench_with_input(
                    BenchmarkId::new(format!("{label}/{codec}"), format!("jobs-{parquet_jobs}")),
                    &options,
                    |b, options| b.iter(|| run(input, &out, options)),
                );
            }
        }
    }
    group.finish();
}

const TEXT_PARALLEL_MEMORY_MIB: usize = 2048;

fn text_parallel_jobs(c: &mut Criterion) {
    let input = corpus::huge_csv();
    let max_jobs = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let mut jobs_to_try: Vec<usize> = vec![1];
    for candidate in [2, 4, 8] {
        if candidate < max_jobs {
            jobs_to_try.push(candidate);
        }
    }
    jobs_to_try.push(max_jobs);
    jobs_to_try.dedup();

    let resources = ResourceArbiter::new(max_jobs, TEXT_PARALLEL_MEMORY_MIB * 1024 * 1024);
    let mut group = configured(c, "text_parallel_jobs");
    group.throughput(Throughput::Bytes(file_size(&input)));
    for to in [OutputFormat::Arrow, OutputFormat::Parquet] {
        let out = corpus::scratch_dir().join(format!("text_parallel.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", u64::MAX.to_string());
        group.bench_function(BenchmarkId::new(to.extension(), "sequential"), |b| {
            b.iter(|| run_with(&input, &out, &options, &resources))
        });
        std::env::remove_var("IQLEB_TEXT_PARALLEL_MIN_BYTES");
        for &jobs in &jobs_to_try {
            std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", jobs.to_string());
            group.bench_function(
                BenchmarkId::new(to.extension(), format!("jobs-{jobs}")),
                |b| b.iter(|| run_with(&input, &out, &options, &resources)),
            );
        }
        std::env::remove_var("IQLEB_TEXT_PARALLEL_JOBS");
    }
    group.finish();
}

fn from_parquet(c: &mut Criterion) {
    let input = corpus::long_parquet();
    let targets = [
        OutputFormat::Csv,
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Xlsx,
    ];

    let mut group = configured(c, "from_parquet");
    group.throughput(Throughput::Bytes(file_size(&input)));
    for to in targets {
        let out = corpus::scratch_dir().join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        group.bench_function(to.extension(), |b| b.iter(|| run(&input, &out, &options)));
    }
    group.finish();
}

fn inspect(c: &mut Criterion) {
    let inputs = [("long_csv", corpus::long_csv()), ("xlsx", corpus::xlsx())];

    let mut group = configured(c, "inspect");
    for (label, input) in inputs {
        group.throughput(Throughput::Bytes(file_size(&input)));
        group.bench_function(label, |b| {
            b.iter(|| black_box(iqleb_core::inspect(&input, None).expect("inspect succeeds")))
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    to_parquet,
    parquet_codecs,
    parquet_row_groups,
    text_parallel_jobs,
    from_parquet,
    inspect
);
criterion_main!(benches);
