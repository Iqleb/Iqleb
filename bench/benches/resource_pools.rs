#[path = "common/group.rs"]
mod group;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use group::configured;
use iqleb_bench::measured::{counters, reset_counters, Counters, MeasuredAllocator};
use iqleb_bench::{convert_to, file_size};
use iqleb_core::{convert, map_conversions, ConvertOptions, OutputFormat};

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

fn fixture(directory: &Path, label: &str, rows: usize) -> PathBuf {
    let path = directory.join(format!("{label}.csv"));
    if !path.exists() {
        let mut out = std::io::BufWriter::new(fs::File::create(&path).unwrap());
        writeln!(out, "id,name,value").unwrap();
        for i in 0..rows {
            writeln!(
                out,
                "{i},value_{:08x},{}",
                i.wrapping_mul(2654435761),
                i % 997
            )
            .unwrap();
        }
    }
    path
}

fn run(inputs: &[PathBuf], outputs: &[PathBuf], jobs: usize) -> Vec<Duration> {
    let started = Instant::now();
    map_conversions(&(0..inputs.len()).collect::<Vec<_>>(), jobs, |&i| {
        let report = convert(
            &inputs[i],
            &outputs[i],
            &ConvertOptions {
                parquet_jobs: Some(jobs),
                ..Default::default()
            },
            |_| {},
        )
        .unwrap();
        std::hint::black_box(report);
        started.elapsed()
    })
}

fn resource_pools(c: &mut Criterion) {
    let directory = iqleb_bench::scratch_dir().join("resource-pools-v1");
    fs::create_dir_all(&directory).unwrap();
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get());
    let scenario = std::env::var("IQLEB_BENCH_SCENARIO").ok();
    for (label, count, rows) in [
        ("one-large", 1, 1_000_000),
        ("many-small", 32, 1_000),
        ("multi-large", 4, 1_000_000),
    ] {
        if scenario.as_ref().is_some_and(|selected| selected != label) {
            continue;
        }
        let input = fixture(&directory, label, rows);
        let inputs = vec![input.clone(); count];
        let outputs: Vec<_> = (0..count)
            .map(|i| directory.join(format!("{label}-{i}.parquet")))
            .collect();
        let input_bytes = file_size(&input) * count as u64;
        reset_counters();
        let started = Instant::now();
        let latencies = run(&inputs, &outputs, jobs);
        let elapsed = started.elapsed();
        let Counters {
            allocations,
            allocated,
            peak,
        } = counters();
        let resources = iqleb_core::process_resources();
        let (cpu_limit, memory_limit) = resources.limits();
        let usage = resources.usage();
        assert_eq!((usage.cpu_slots, usage.memory_bytes), (0, 0));
        assert!(usage.peak_cpu_slots <= cpu_limit);
        assert!(usage.peak_memory_bytes <= memory_limit);
        assert!(
            peak <= memory_limit,
            "measured Rust allocations exceed the aggregate memory budget"
        );
        eprintln!("admission cpu_limit={cpu_limit} memory_limit={memory_limit} peak_cpu_slots={} peak_reserved_bytes={}", usage.peak_cpu_slots, usage.peak_memory_bytes);
        eprintln!(
            "resources scenario={label} pid={} jobs={jobs} input_bytes={input_bytes} elapsed_ms={} peak_rust_bytes={peak} allocations={allocations} allocated_bytes={allocated} first_done_ms={} last_done_ms={}",
            std::process::id(), elapsed.as_millis(),
            latencies.iter().min().unwrap().as_millis(),
            latencies.iter().max().unwrap().as_millis(),
        );
        let expected = fs::read(&input).unwrap();
        for output in &outputs {
            let decoded = output.with_extension("csv");
            let decoded_rows = convert_to(output, &decoded, OutputFormat::Csv);
            assert_eq!(decoded_rows, rows as u64);
            assert_eq!(fs::read(&decoded).unwrap(), expected);
            fs::remove_file(decoded).unwrap();
        }
        let mut group = configured(c, "resource_pools");
        group.throughput(Throughput::Bytes(input_bytes));
        group.bench_function(label, |b| {
            b.iter(|| std::hint::black_box(run(&inputs, &outputs, jobs)))
        });
        group.finish();
    }
}

criterion_group!(benches, resource_pools);
criterion_main!(benches);
