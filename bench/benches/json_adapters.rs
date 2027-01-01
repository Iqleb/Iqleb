#[path = "common/group.rs"]
mod group;

use std::fs;
use std::path::{Path, PathBuf};

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use iqleb_core::{convert, inspect, ConvertOptions, Inspection, OutputFormat};

use corpus::measured::{measure_convert, measure_inspect, MeasuredAllocator};
use corpus::{convert_to, file_size};
use group::configured;
use iqleb_bench as corpus;

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

const SERIAL_TEXT_READ_CEILING: u64 = 8 * 1024 * 1024;

struct Fixture {
    label: &'static str,
    array: PathBuf,
    lines: PathBuf,
    rows: u64,
    columns: usize,
    flat: bool,
}

fn fixtures() -> Vec<Fixture> {
    vec![
        Fixture {
            label: "narrow",
            array: corpus::json_records(),
            lines: corpus::jsonl_records(),
            rows: corpus::JSON_ROWS as u64,
            columns: 6,
            flat: true,
        },
        Fixture {
            label: "wide",
            array: corpus::json_flat_wide(),
            lines: corpus::jsonl_flat_wide(),
            rows: corpus::FLAT_WIDE_ROWS as u64,
            columns: corpus::FLAT_WIDE_COLS + 1,
            flat: true,
        },
        Fixture {
            label: "sparse",
            array: corpus::json_sparse(),
            lines: corpus::jsonl_sparse(),
            rows: corpus::SPARSE_ROWS as u64,
            columns: 13,
            flat: true,
        },
        Fixture {
            label: "long_strings",
            array: corpus::json_long_strings(),
            lines: corpus::jsonl_long_strings(),
            rows: corpus::LONG_STRING_ROWS as u64,
            columns: 2,
            flat: true,
        },
        Fixture {
            label: "nested",
            array: corpus::json_nested(),
            lines: corpus::jsonl_nested(),
            rows: corpus::NESTED_ROWS as u64,
            columns: 2,
            flat: false,
        },
        Fixture {
            label: "skewed",
            array: corpus::json_skewed(),
            lines: corpus::jsonl_skewed(),
            rows: corpus::SKEWED_ROWS as u64,
            columns: 3,
            flat: false,
        },
    ]
}

fn to_parquet(input: &Path, output: &Path) -> u64 {
    convert(input, output, &ConvertOptions::default(), |_| {})
        .expect("benchmark conversion succeeds")
        .rows
}

fn shape(inspection: &Inspection) -> Vec<(String, String)> {
    inspection
        .columns
        .iter()
        .map(|c| (c.name.clone(), format!("{:?}", c.ui_type)))
        .collect()
}

fn assert_adapters_agree(fixture: &Fixture, scratch: &Path) {
    let array_out = scratch.join(format!("json-adapter-{}-array.parquet", fixture.label));
    let lines_out = scratch.join(format!("json-adapter-{}-lines.parquet", fixture.label));

    let array_rows = to_parquet(&fixture.array, &array_out);
    let lines_rows = to_parquet(&fixture.lines, &lines_out);
    assert_eq!(array_rows, fixture.rows, "{}: array rows", fixture.label);
    assert_eq!(lines_rows, fixture.rows, "{}: lines rows", fixture.label);

    let array_seen = inspect(&array_out, None).expect("inspect the array output");
    let lines_seen = inspect(&lines_out, None).expect("inspect the lines output");
    assert_eq!(
        shape(&array_seen),
        shape(&lines_seen),
        "{}: adapters disagree on the schema",
        fixture.label
    );
    assert_eq!(
        array_seen.columns.len(),
        fixture.columns,
        "{}: unexpected column count",
        fixture.label
    );
    assert_eq!(
        array_seen.sample, lines_seen.sample,
        "{}: adapters disagree on sampled values",
        fixture.label
    );

    if fixture.flat {
        let array_csv = array_out.with_extension("csv");
        let lines_csv = lines_out.with_extension("csv");
        convert_to(&array_out, &array_csv, OutputFormat::Csv);
        convert_to(&lines_out, &lines_csv, OutputFormat::Csv);
        assert_eq!(
            fs::read(&array_csv).expect("read array csv"),
            fs::read(&lines_csv).expect("read lines csv"),
            "{}: adapters disagree on rendered values",
            fixture.label
        );
        fs::remove_file(&array_csv).expect("remove array csv");
        fs::remove_file(&lines_csv).expect("remove lines csv");
    }

    fs::remove_file(&array_out).expect("remove array parquet");
    fs::remove_file(&lines_out).expect("remove lines parquet");
}

fn measure(fixture: &Fixture, framing: &str, input: &Path, output: &Path) {
    let input_bytes = file_size(input);
    assert!(
        input_bytes < SERIAL_TEXT_READ_CEILING,
        "{}/{framing}: {input_bytes} bytes would split across reader threads,          so the two framings would no longer be compared on equal terms",
        fixture.label
    );
    std::hint::black_box(inspect(input, None).expect("inspect succeeds"));
    std::hint::black_box(to_parquet(input, output));

    let (_inspection, discover_ms, discover) = measure_inspect(input);
    let run = measure_convert(input, output, &ConvertOptions::default());
    assert_eq!(
        run.report.rows, fixture.rows,
        "{}/{framing}: unexpected row count",
        fixture.label
    );

    eprintln!(
        "json_adapter fixture={}/{framing} input_bytes={input_bytes} output_bytes={} \
         columns={} rows={} discover_ms={:.3} discover_allocations={} \
         discover_allocated_bytes={} discover_peak_rust_bytes={} convert_ms={:.3} \
         decode_write_proxy_ms={:.3} first_progress_ms={} convert_allocations={} \
         convert_allocated_bytes={} convert_peak_rust_bytes={} \
         allocations_per_row={:.1} allocated_bytes_per_row={:.1}",
        fixture.label,
        run.report.output_bytes,
        fixture.columns,
        fixture.rows,
        discover_ms,
        discover.allocations,
        discover.allocated,
        discover.peak,
        run.elapsed_ms,
        (run.elapsed_ms - discover_ms).max(0.0),
        run.first_progress_ms,
        run.counters.allocations,
        run.counters.allocated,
        run.counters.peak,
        run.counters.allocations as f64 / fixture.rows as f64,
        run.counters.allocated as f64 / fixture.rows as f64,
    );
}

fn json_adapters(c: &mut Criterion) {
    let scratch = corpus::scratch_dir();
    let output = scratch.join("json-adapter-out.parquet");
    let fixtures = fixtures();

    for fixture in &fixtures {
        assert_adapters_agree(fixture, &scratch);
        measure(fixture, "array", &fixture.array, &output);
        measure(fixture, "lines", &fixture.lines, &output);
    }

    let mut discovery = configured(c, "json_adapter_discovery");
    for fixture in &fixtures {
        for (framing, input) in [("array", &fixture.array), ("lines", &fixture.lines)] {
            discovery.throughput(Throughput::Bytes(file_size(input)));
            discovery.bench_function(format!("{}/{framing}", fixture.label), |b| {
                b.iter(|| std::hint::black_box(inspect(input, None).expect("inspect succeeds")))
            });
        }
    }
    discovery.finish();

    let mut pipeline = configured(c, "json_adapter_convert");
    for fixture in &fixtures {
        for (framing, input) in [("array", &fixture.array), ("lines", &fixture.lines)] {
            pipeline.throughput(Throughput::Bytes(file_size(input)));
            pipeline.bench_function(format!("{}/{framing}", fixture.label), |b| {
                b.iter(|| std::hint::black_box(to_parquet(input, &output)))
            });
        }
    }
    pipeline.finish();
}

criterion_group!(benches, json_adapters);
criterion_main!(benches);
