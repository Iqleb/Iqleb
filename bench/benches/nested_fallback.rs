#[path = "common/group.rs"]
mod group;

use std::fs;
use std::path::{Path, PathBuf};

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use iqleb_core::{inspect, ConvertOptions, Inspection, OutputFormat};

use corpus::measured::{measure_convert, measure_inspect, MeasuredAllocator};
use corpus::{convert_to, file_size};
use group::configured;
use iqleb_bench as corpus;

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    ReaderFallback,
    WriterFlatten,
}

impl Route {
    fn label(self) -> &'static str {
        match self {
            Route::ReaderFallback => "reader_fallback",
            Route::WriterFlatten => "writer_flatten",
        }
    }

    fn discovered_type(self) -> &'static str {
        match self {
            Route::ReaderFallback => "string",
            Route::WriterFlatten => "nested",
        }
    }
}

struct Fixture {
    label: &'static str,
    input: PathBuf,
    rows: u64,
    taken: Route,
}

fn fixtures() -> Vec<Fixture> {
    vec![
        Fixture {
            label: "skewed_decimal",
            input: corpus::parquet_nested_decimal(),
            rows: corpus::NESTED_FALLBACK_ROWS as u64,
            taken: Route::ReaderFallback,
        },
        Fixture {
            label: "skewed_float",
            input: corpus::parquet_nested_float(),
            rows: corpus::NESTED_FALLBACK_ROWS as u64,
            taken: Route::WriterFlatten,
        },
        Fixture {
            label: "arrow_decimal",
            input: corpus::arrow_nested_decimal(),
            rows: corpus::NESTED_FALLBACK_ROWS as u64,
            taken: Route::ReaderFallback,
        },
        Fixture {
            label: "wide_cell_decimal",
            input: corpus::parquet_nested_wide_cell(),
            rows: corpus::NESTED_WIDE_CELL_ROWS as u64,
            taken: Route::ReaderFallback,
        },
        Fixture {
            label: "wide_cell_float",
            input: corpus::parquet_nested_wide_cell_float(),
            rows: corpus::NESTED_WIDE_CELL_ROWS as u64,
            taken: Route::WriterFlatten,
        },
    ]
}

const NESTED_COLUMN: usize = 2;

fn nested_type(inspection: &Inspection) -> String {
    inspection.columns[NESTED_COLUMN].ui_type.to_string()
}

fn fractional_prices(cell: &str) -> usize {
    cell.match_indices("\"\"unit_price\"\":")
        .filter(|(at, key)| {
            cell[at + key.len()..]
                .split(|c: char| c != '.' && !c.is_ascii_digit())
                .next()
                .is_some_and(|number| number.contains('.'))
        })
        .count()
}

fn assert_rendered_cells_survive(fixture: &Fixture, scratch: &Path) -> (usize, usize) {
    let output = scratch.join(format!("nested-fallback-{}.csv", fixture.label));
    let rows = convert_to(&fixture.input, &output, OutputFormat::Csv);
    assert_eq!(
        rows, fixture.rows,
        "{}: unexpected row count",
        fixture.label
    );

    let text = fs::read_to_string(&output).expect("read the rendered csv");
    let mut cells = 0usize;
    let mut bytes = 0usize;
    let mut objects = 0usize;
    for line in text.lines().skip(1) {
        let cell = line.splitn(3, ',').nth(2).unwrap_or_default();
        if cell.is_empty() {
            continue;
        }
        cells += 1;
        bytes += cell.len();
        if cell.contains("\"\"sku\"\"") {
            objects += 1;
            assert!(
                cell.contains("\"\"qty\"\"") && cell.contains("\"\"unit_price\"\""),
                "{}: a rendered cell dropped a struct field",
                fixture.label
            );
            assert!(
                fractional_prices(cell) > 0,
                "{}: every unit_price lost its fractional digits",
                fixture.label
            );
        }
    }
    assert!(
        objects > 0,
        "{}: no rendered cell carried a line item, so nothing was measured",
        fixture.label
    );
    fs::remove_file(&output).expect("remove the rendered csv");
    (cells, bytes)
}

fn measure(fixture: &Fixture, output: &Path, rendered: (usize, usize)) {
    let input_bytes = file_size(&fixture.input);
    std::hint::black_box(inspect(&fixture.input, None).expect("inspect succeeds"));
    std::hint::black_box(convert_to(&fixture.input, output, OutputFormat::Csv));

    let (inspection, discover_ms, discover) = measure_inspect(&fixture.input);
    assert_eq!(
        nested_type(&inspection),
        fixture.taken.discovered_type(),
        "{}: the fixture no longer selects the {} path",
        fixture.label,
        fixture.taken.label()
    );

    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let run = measure_convert(&fixture.input, output, &options);
    assert_eq!(
        run.report.rows, fixture.rows,
        "{}: unexpected row count",
        fixture.label
    );

    let (cells, rendered_bytes) = rendered;
    eprintln!(
        "nested_fallback fixture={} path={} input_bytes={input_bytes} output_bytes={} \
         rows={} rendered_cells={cells} rendered_cell_bytes={rendered_bytes} \
         widest_possible_cell_bytes={} discover_ms={:.3} discover_allocations={} \
         discover_allocated_bytes={} discover_peak_rust_bytes={} convert_ms={:.3} \
         first_progress_ms={} convert_allocations={} convert_allocated_bytes={} \
         convert_peak_rust_bytes={} allocations_per_row={:.1} \
         allocated_bytes_per_rendered_byte={:.1}",
        fixture.label,
        fixture.taken.label(),
        run.report.output_bytes,
        fixture.rows,
        rendered_bytes,
        discover_ms,
        discover.allocations,
        discover.allocated,
        discover.peak,
        run.elapsed_ms,
        run.first_progress_ms,
        run.counters.allocations,
        run.counters.allocated,
        run.counters.peak,
        run.counters.allocations as f64 / fixture.rows as f64,
        run.counters.allocated as f64 / rendered_bytes.max(1) as f64,
    );
}

fn nested_fallback(c: &mut Criterion) {
    let scratch = corpus::scratch_dir();
    let output = scratch.join("nested-fallback-out.csv");
    let fixtures = fixtures();

    for fixture in &fixtures {
        let rendered = assert_rendered_cells_survive(fixture, &scratch);
        measure(fixture, &output, rendered);
    }

    let mut discovery = configured(c, "nested_fallback_discovery");
    for fixture in &fixtures {
        let bytes = file_size(&fixture.input);
        discovery.throughput(Throughput::Bytes(bytes));
        discovery.bench_function(fixture.label, |b| {
            b.iter(|| {
                std::hint::black_box(inspect(&fixture.input, None).expect("inspect succeeds"))
            })
        });
    }
    discovery.finish();

    let mut conversion = configured(c, "nested_fallback_convert");
    for fixture in &fixtures {
        let bytes = file_size(&fixture.input);
        conversion.throughput(Throughput::Bytes(bytes));
        conversion.bench_function(fixture.label, |b| {
            b.iter(|| std::hint::black_box(convert_to(&fixture.input, &output, OutputFormat::Csv)))
        });
    }
    conversion.finish();

    let _ = fs::remove_file(&output);
}

criterion_group!(benches, nested_fallback);
criterion_main!(benches);
