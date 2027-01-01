#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::fs::File;
use std::path::Path;

use iqleb_core::{ConvertOptions, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

#[path = "parquet_page_buffers_charge/seeded.rs"]
mod seeded;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const MIB: usize = 1024 * 1024;
const COLUMNS: usize = 24;

fn decoder_peak(path: &Path) -> usize {
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap()).unwrap();
    peak_of(|| {
        let rows: usize = reader.build().unwrap().map(|b| b.unwrap().num_rows()).sum();
        assert_eq!(rows, 4);
    })
    .1
}

fn charged_bytes(path: &Path) -> usize {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = iqleb_core::convert(path, &path.with_extension("csv"), &options, |_| {})
        .expect_err("a budget below the charge refuses the file");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    let after = message
        .split(" Parquet columns of page buffers requires ")
        .nth(1)
        .unwrap_or_else(|| panic!("{message}"));
    let mib: usize = after
        .split(' ')
        .next()
        .unwrap()
        .replace(',', "")
        .parse()
        .unwrap();
    mib * MIB
}

#[test]
fn the_charged_figure_covers_the_decoders_peak_and_scales_with_the_columns() {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "128");
    let dir = tempfile::tempdir().unwrap();
    let small = seeded::one_page_per_column(dir.path(), COLUMNS, 2 * MIB);
    let large = seeded::one_page_per_column(dir.path(), 8 * COLUMNS, 2 * MIB);
    let (small_peak, large_peak) = (decoder_peak(&small), decoder_peak(&large));
    let (small_charge, large_charge) = (charged_bytes(&small), charged_bytes(&large));
    assert!(small_charge >= small_peak, "{small_charge} < {small_peak}");
    assert!(large_charge >= large_peak, "{large_charge} < {large_peak}");
    assert!(
        large_charge >= 7 * small_charge && large_charge <= 9 * small_charge,
        "{small_charge} against {large_charge}"
    );
}
